//! Routes HTTP du playground.

use axum::Router;
use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use urban_json_playground_core::handle;

pub fn router() -> Router {
    Router::new()
        .route("/", get(|| async { Html(include_str!("../static/index.html")) }))
        .route("/engine.js", get(|| async { file("text/javascript", include_str!("../static/engine.js")) }))
        .route("/jslt-editor/{name}", get(asset))
        .route("/healthz", get(|| async { json(StatusCode::OK, r#"{"status":"ok"}"#.into()) }))
        .route("/api/functions", get(|| evaluate("functions", String::new())))
        .route("/api/examples", get(|| evaluate("examples", String::new())))
        .route("/api/transform", post(|body: String| evaluate("transform", body)))
        .route("/api/debug", post(|body: String| evaluate("debug", body)))
}

fn file(content_type: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, content_type)], body).into_response()
}

fn json(status: StatusCode, body: String) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

async fn asset(Path(name): Path<String>) -> Response {
    match urban_json_editor::asset(&name) {
        Some(asset) => file(asset.content_type, asset.body),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Exécute un appel hors des fils du serveur : un template peut être long.
async fn evaluate(name: &'static str, body: String) -> Response {
    match tokio::task::spawn_blocking(move || handle(name, &body)).await {
        Ok(reply) => json(StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), reply.body),
        Err(_) => json(StatusCode::INTERNAL_SERVER_ERROR, r#"{"error":"évaluation interrompue"}"#.into()),
    }
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt;

    use super::*;

    async fn call(method: &str, path: &str, body: &str) -> (u16, String) {
        let request = axum::http::Request::builder().method(method).uri(path).body(Body::from(body.to_string()));
        let response = router().oneshot(request.unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn exposes_the_calls() {
        let body = r#"{"template": "{ \"n\": $.a + 1 }", "source": "{\"a\": 1}"}"#;
        assert_eq!(call("POST", "/api/transform", body).await, (200, r#"{"result":{"n":2}}"#.into()));
        let (status, trace) = call("POST", "/api/debug", body).await;
        assert!(status == 200 && trace.contains(r#""steps":["#));
        assert_eq!(call("POST", "/api/transform", "{").await.0, 422);
        assert!(call("GET", "/api/functions", "").await.1.starts_with(r#"{"functions":["#));
        assert!(call("GET", "/api/examples", "").await.1.starts_with(r#"{"examples":["#));
        assert_eq!(call("GET", "/healthz", "").await, (200, r#"{"status":"ok"}"#.into()));
    }

    #[tokio::test]
    async fn serves_the_page_and_the_editor() {
        assert!(call("GET", "/", "").await.1.contains("<jslt-editor"));
        assert!(call("GET", "/engine.js", "").await.1.contains("export async function call"));
        assert!(call("GET", "/jslt-editor/jslt-editor.js", "").await.1.contains("customElements.define"));
        assert_eq!(call("GET", "/jslt-editor/absent.js", "").await.0, 404);
    }
}
