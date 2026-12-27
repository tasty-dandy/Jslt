//! Routes HTTP du playground.

use axum::Router;
use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use urban_json::{DebugOptions, FunctionRegistry, Options, Template, Value};

use crate::examples::EXAMPLES;

/// Longueur maximale de chaque texte saisi, en caractères.
const MAX_INPUT: usize = 100_000;

pub fn router() -> Router {
    Router::new()
        .route("/", get(|| async { Html(include_str!("../static/index.html")) }))
        .route("/healthz", get(|| async { json(StatusCode::OK, &Value::object([("status", "ok")])) }))
        .route("/api/functions", get(|| async { wrap("functions", FunctionRegistry::builtin().catalog()) }))
        .route("/api/examples", get(|| async { wrap("examples", examples()) }))
        .route("/api/transform", post(|body: String| evaluate(body, transform)))
        .route("/api/debug", post(|body: String| evaluate(body, debug)))
        .route("/jslt-editor/{name}", get(asset))
}

/// Refus d'une requête : statut et message.
type Refusal = (StatusCode, String);

fn bad_request(message: impl ToString) -> Refusal {
    (StatusCode::BAD_REQUEST, message.to_string())
}

fn json(status: StatusCode, value: &Value) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], value.to_json()).into_response()
}

fn wrap(name: &str, value: Value) -> Response {
    json(StatusCode::OK, &Value::object([(name, value)]))
}

fn examples() -> Value {
    Value::array(EXAMPLES.iter().map(|example| {
        Value::object([("name", example.name), ("template", example.template), ("source", example.source)])
    }))
}

async fn asset(Path(name): Path<String>) -> Response {
    match urban_json_editor::asset(&name) {
        Some(asset) => ([(header::CONTENT_TYPE, asset.content_type)], asset.body).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Exécute un traitement hors des fils du serveur : un template peut être long.
async fn evaluate(body: String, run: fn(&Request) -> Result<Value, Refusal>) -> Response {
    let work = move || run(&Request::read(&body)?);
    let interrupted = |_| Err((StatusCode::INTERNAL_SERVER_ERROR, "évaluation interrompue".to_string()));
    match tokio::task::spawn_blocking(work).await.unwrap_or_else(interrupted) {
        Ok(value) if is_finite(&value) => json(StatusCode::OK, &value),
        Ok(_) => refuse(bad_request("le résultat contient NaN ou l'infini, que JSON ne sait pas écrire")),
        Err(refusal) => refuse(refusal),
    }
}

fn refuse((status, message): Refusal) -> Response {
    json(status, &Value::object([("error", message)]))
}

fn is_finite(value: &Value) -> bool {
    match value {
        Value::Float(number) => number.is_finite(),
        Value::Array(items) => items.iter().all(is_finite),
        Value::Object(object) => object.values().all(is_finite),
        _ => true,
    }
}

/// Requête de transformation ou de débogage.
struct Request {
    template: Template,
    source: Value,
    debug: DebugOptions,
}

impl Request {
    fn read(body: &str) -> Result<Request, Refusal> {
        let invalid = |message: String| (StatusCode::UNPROCESSABLE_ENTITY, message);
        let body = Value::parse(body).map_err(|error| invalid(format!("requête invalide : {error}")))?;
        let text = |name: &str, default: &'static str| match body.get(name) {
            None => Ok(default.to_string()),
            Some(value) => match value.as_str() {
                Some(text) if text.chars().count() <= MAX_INPUT => Ok(text.to_string()),
                Some(_) => Err(invalid(format!("'{name}' dépasse {MAX_INPUT} caractères"))),
                None => Err(invalid(format!("'{name}' doit être un texte"))),
            },
        };
        let list = |name: &str| match body.get(name) {
            None => Ok(Vec::new()),
            Some(Value::Array(items)) => Ok(items.to_vec()),
            Some(_) => Err(invalid(format!("'{name}' doit être une liste"))),
        };
        let (template, source) = (text("template", "")?, text("source", "null")?);
        let debug = DebugOptions {
            break_functions: list("break_functions")?.iter().map(|name| name.to_text().to_string()).collect(),
            break_lines: list("break_lines")?
                .iter()
                .filter_map(|line| line.as_i64().and_then(|line| usize::try_from(line).ok()))
                .collect(),
            ..DebugOptions::default()
        };
        let source = if source.trim().is_empty() {
            Value::Null
        } else {
            Value::parse(&source).map_err(|error| bad_request(format!("JSON source invalide : {error}")))?
        };
        Ok(Request { template: Template::parse(&template).map_err(bad_request)?, source, debug })
    }
}

fn transform(request: &Request) -> Result<Value, Refusal> {
    let result = request.template.transform(&request.source).map_err(bad_request)?;
    Ok(Value::object([("result", result)]))
}

fn debug(request: &Request) -> Result<Value, Refusal> {
    Ok(request.template.debug(&request.source, Options::default(), &request.debug).to_value())
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt;

    use super::*;

    async fn call(method: &str, path: &str, body: String) -> (StatusCode, String) {
        let request = axum::http::Request::builder().method(method).uri(path).body(Body::from(body)).unwrap();
        let response = router().oneshot(request).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn get(path: &str) -> String {
        let (status, body) = call("GET", path, String::new()).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        body
    }

    async fn send(path: &str, template: &str, source: &str) -> (StatusCode, Value) {
        let body = Value::object([("template", template), ("source", source)]).to_json();
        let (status, body) = call("POST", path, body).await;
        (status, Value::parse(&body).unwrap())
    }

    #[tokio::test]
    async fn transforms_a_document() {
        let template = r#"{ "n": $.user.name, "y": $.user.age + 1 }"#;
        let (status, body) = send("/api/transform", template, r#"{"user": {"name": "Alice", "age": 30}}"#).await;
        assert_eq!((status, body.to_json().as_str()), (StatusCode::OK, r#"{"result":{"n":"Alice","y":31}}"#));
    }

    #[tokio::test]
    async fn refuses_what_it_cannot_run() {
        for (template, source, message) in [
            ("{ \"n\": ~ }", "null", "ligne 1"),
            ("{}", "{not json", "JSON source invalide"),
            ("{ \"x\": loadcsv(\"x\") }", "null", "fonction inconnue"),
            ("{ \"x\": $.x }", "{\"x\": NaN}", "NaN"),
        ] {
            let (status, body) = send("/api/transform", template, source).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{template}");
            assert!(body.get("error").unwrap().to_text().contains(message), "{body:?}");
        }
        let long = " ".repeat(MAX_INPUT + 1);
        assert_eq!(send("/api/transform", &long, "null").await.0, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(call("POST", "/api/debug", "[".into()).await.0, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(call("POST", "/api/debug", "{\"template\": 1}".into()).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn debugs_step_by_step() {
        let body = r#"{"template": "{ \"t\": sum($.n) }", "source": "{\"n\": [1, 2, 3]}", "break_functions": ["sum"]}"#;
        let (status, body) = call("POST", "/api/debug", body.into()).await;
        assert_eq!(status, StatusCode::OK);
        let body = Value::parse(&body).unwrap();
        assert_eq!(body.get("result").unwrap().to_json(), r#"{"t":6}"#);
        let steps = body.get("steps").unwrap().as_array().unwrap();
        let sum = steps.iter().find(|step| step.get("function").unwrap().as_str() == Some("sum")).unwrap();
        assert_eq!(sum.get("breakpoint"), Some(&Value::Bool(true)));

        let (status, body) = send("/api/debug", "{ \"x\": nope() }", "null").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.get("error").unwrap().as_str().is_some());
    }

    #[tokio::test]
    async fn every_example_runs() {
        let listed = Value::parse(&get("/api/examples").await).unwrap();
        assert_eq!(listed.get("examples").unwrap().as_array().unwrap().len(), EXAMPLES.len());
        for example in EXAMPLES {
            let (status, body) = send("/api/transform", example.template, example.source).await;
            assert_eq!(status, StatusCode::OK, "{} : {body:?}", example.name);
        }
    }

    #[tokio::test]
    async fn serves_the_page_and_the_editor() {
        assert!(get("/").await.contains("<jslt-editor"));
        assert!(get("/jslt-editor/jslt-editor.js").await.contains("customElements.define"));
        assert_eq!(call("GET", "/jslt-editor/absent.js", String::new()).await.0, StatusCode::NOT_FOUND);
        assert_eq!(get("/healthz").await, r#"{"status":"ok"}"#);
        let functions = get("/api/functions").await;
        assert!(functions.contains(r#""name":"sum""#) && !functions.contains("loadcsv"));
    }
}
