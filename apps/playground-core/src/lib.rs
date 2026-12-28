//! Traitements du playground, sans réseau : le serveur les expose en HTTP, la
//! page statique les appelle en WebAssembly.
//!
//! Seules les fonctions du cœur sont disponibles : aucun plugin n'est lié à ce
//! crate, un template ne peut donc lire ni fichier, ni base, ni réseau.

mod examples;

use urban_json::{DebugOptions, FunctionRegistry, Options, Template, Value};

use crate::examples::EXAMPLES;

/// Longueur maximale de chaque texte saisi, en caractères.
const MAX_INPUT: usize = 100_000;

/// Réponse à un appel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// Statut, au sens de HTTP.
    pub status: u16,
    /// Corps, en JSON : le résultat, ou `{"error": …}`.
    pub body: String,
}

/// Traite un appel : `functions`, `examples`, `transform` ou `debug`.
pub fn handle(name: &str, body: &str) -> Reply {
    let result = match name {
        "functions" => Ok(Value::object([("functions", FunctionRegistry::builtin().catalog())])),
        "examples" => Ok(Value::object([("examples", examples())])),
        "transform" => Request::read(body).and_then(|request| transform(&request)),
        "debug" => Request::read(body).and_then(|request| debug(&request)),
        _ => Err((404, format!("appel inconnu : {name}"))),
    };
    let result = match result {
        Ok(value) if !is_finite(&value) => {
            Err(bad_request("le résultat contient NaN ou l'infini, que JSON ne sait pas écrire"))
        }
        result => result,
    };
    match result {
        Ok(value) => Reply { status: 200, body: value.to_json() },
        Err((status, message)) => Reply { status, body: Value::object([("error", message)]).to_json() },
    }
}

/// Refus d'une requête : statut et message.
type Refusal = (u16, String);

fn bad_request(message: impl ToString) -> Refusal {
    (400, message.to_string())
}

fn examples() -> Value {
    Value::array(EXAMPLES.iter().map(|example| {
        Value::object([("name", example.name), ("template", example.template), ("source", example.source)])
    }))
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
        let invalid = |message: String| (422, message);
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
    use super::*;

    fn send(name: &str, template: &str, source: &str) -> (u16, Value) {
        let body = Value::object([("template", template), ("source", source)]).to_json();
        let reply = handle(name, &body);
        (reply.status, Value::parse(&reply.body).unwrap())
    }

    #[test]
    fn transforms_a_document() {
        let template = r#"{ "n": $.user.name, "y": $.user.age + 1 }"#;
        let (status, body) = send("transform", template, r#"{"user": {"name": "Alice", "age": 30}}"#);
        assert_eq!((status, body.to_json().as_str()), (200, r#"{"result":{"n":"Alice","y":31}}"#));
    }

    #[test]
    fn refuses_what_it_cannot_run() {
        for (template, source, message) in [
            ("{ \"n\": ~ }", "null", "ligne 1"),
            ("{}", "{not json", "JSON source invalide"),
            ("{ \"x\": loadcsv(\"x\") }", "null", "fonction inconnue"),
            ("{ \"x\": $.x }", "{\"x\": NaN}", "NaN"),
        ] {
            let (status, body) = send("transform", template, source);
            assert_eq!(status, 400, "{template}");
            assert!(body.get("error").unwrap().to_text().contains(message), "{body:?}");
        }
        assert_eq!(send("transform", &" ".repeat(MAX_INPUT + 1), "null").0, 422);
        assert_eq!(handle("debug", "[").status, 422);
        assert_eq!(handle("debug", "{\"template\": 1}").status, 422);
        assert_eq!(handle("autre", "").status, 404);
    }

    #[test]
    fn debugs_step_by_step() {
        let body = r#"{"template": "{ \"t\": sum($.n) }", "source": "{\"n\": [1, 2, 3]}", "break_functions": ["sum"]}"#;
        let reply = handle("debug", body);
        assert_eq!(reply.status, 200);
        let body = Value::parse(&reply.body).unwrap();
        assert_eq!(body.get("result").unwrap().to_json(), r#"{"t":6}"#);
        let steps = body.get("steps").unwrap().as_array().unwrap();
        let sum = steps.iter().find(|step| step.get("function").unwrap().as_str() == Some("sum")).unwrap();
        assert_eq!(sum.get("breakpoint"), Some(&Value::Bool(true)));

        let (status, body) = send("debug", "{ \"x\": nope() }", "null");
        assert_eq!(status, 200);
        assert!(body.get("error").unwrap().as_str().is_some());
    }

    #[test]
    fn every_example_runs() {
        let listed = Value::parse(&handle("examples", "").body).unwrap();
        assert_eq!(listed.get("examples").unwrap().as_array().unwrap().len(), EXAMPLES.len());
        for example in EXAMPLES {
            let (status, body) = send("transform", example.template, example.source);
            assert_eq!(status, 200, "{} : {body:?}", example.name);
        }
    }

    #[test]
    fn lists_core_functions_only() {
        let functions = handle("functions", "").body;
        assert!(functions.contains(r#""name":"sum""#) && !functions.contains("loadcsv"));
    }
}
