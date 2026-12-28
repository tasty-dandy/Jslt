//! Plugin urban-json : appels HTTP (`http`, `httpget`, `loadhttpgetjson`).
//!
//! Ces fonctions font de vraies requêtes : méfiez-vous d'une adresse tirée de
//! données non fiables (SSRF).

mod client;

pub use client::{Request, Response};

use std::time::Duration;

use urban_json::support::{str_repr, to_f64};
use urban_json::{Args, Context, Error, FunctionInfo, FunctionRegistry, Object, Result, Value};
use url::Url;

/// Corps d'une réponse : du JSON si elle s'annonce comme tel, sinon son texte.
fn body(response: &Response) -> Value {
    let text = response.text();
    let is_json = response.header("content-type").unwrap_or_default().to_lowercase().contains("json");
    is_json.then(|| Value::parse(&text).ok()).flatten().unwrap_or_else(|| Value::from(text))
}

/// Paramètres d'adresse : un tableau répète le paramètre.
fn query_pairs(query: &Object) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for (name, value) in query {
        match value {
            Value::Array(items) => pairs.extend(items.iter().map(|v| (name.to_string(), v.to_text().to_string()))),
            single => pairs.push((name.to_string(), single.to_text().to_string())),
        }
    }
    pairs
}

fn members(function: &str, request: &Value, name: &str) -> Result<Object> {
    match request.get(name) {
        None | Some(Value::Null) => Ok(Object::new()),
        Some(Value::Object(members)) => Ok((**members).clone()),
        Some(other) => Err(Error::new(format!("{function} : {name} doit être un objet, reçu : {}", other.repr()))),
    }
}

fn execute(function: &str, description: &Value) -> Result<Value> {
    if description.as_object().is_none() {
        return Err(Error::new(format!("{function} : request doit être un objet {{method, url, ...}}")));
    }
    let text = |name: &str| description.get(name).map(Value::to_text).filter(|text| !text.is_empty());
    let Some(url) = text("url") else {
        return Err(Error::new(format!("{function} : 'url' est requis")));
    };
    let mut request = Request::new(&url);
    if let Some(method) = text("method") {
        request.method = method.to_uppercase();
    }
    request.query = query_pairs(&members(function, description, "query")?);
    match description.get("body") {
        None | Some(Value::Null) => {}
        Some(content) if content.is_container() => {
            request.headers.push(("content-type".into(), "application/json".into()));
            request.body = Some(content.to_json().into_bytes());
        }
        Some(content) => request.body = Some(content.to_text().as_bytes().to_vec()),
    }
    let headers = members(function, description, "headers")?;
    request.headers.extend(headers.iter().map(|(name, value)| (name.to_string(), value.to_text().to_string())));
    request.timeout = match description.get("timeout") {
        None => request.timeout,
        Some(Value::Null) => None,
        Some(seconds) => Some(
            Duration::try_from_secs_f64(to_f64(seconds)?)
                .map_err(|_| Error::new(format!("{function} : timeout invalide {}", seconds.repr())))?,
        ),
    };
    let response = request.send(function)?;
    let headers = response.headers.iter().map(|(name, value)| (name.as_str(), value.as_str()));
    Ok(Value::object([
        ("status", Value::from(response.status as i64)),
        ("headers", Value::object(headers)),
        ("body", body(&response)),
    ]))
}

fn http(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    execute("http", args.get(0))
}

fn httpget(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let request = Value::object([("url", args.get(0).clone()), ("headers", args.get(1).clone())]);
    Ok(execute("httpget", &request)?.get("body").cloned().unwrap_or_default())
}

fn loadhttpgetjson(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let root = args.get(0).to_text();
    if root.is_empty() {
        return Err(Error::new("loadhttpgetjson : l'URL de base (root_path) est requise"));
    }
    let url = Url::parse(&root)
        .and_then(|root| root.join(&args.get(1).to_text()))
        .map_err(|error| Error::new(format!("loadhttpgetjson : adresse invalide {} ({error})", str_repr(&root))))?;
    let mut request = Request::new(url.as_str());
    request.headers.push(("accept".into(), "application/json".into()));
    let response = request.send("loadhttpgetjson")?;
    if !(200..300).contains(&response.status) {
        return Ok(Value::Null);
    }
    Ok(Value::parse(&response.text()).unwrap_or_default())
}

/// Ajoute `http`, `httpget` et `loadhttpgetjson` à un registre.
pub fn register(registry: &mut FunctionRegistry) {
    registry.register(FunctionInfo::new("http(request)", http).returns("dict").describe(
        "Appel HTTP (objet Fetch {method,url,headers,query,body}) -> {status,headers,body}.",
        "HTTP call (Fetch object {method,url,headers,query,body}) -> {status,headers,body}.",
    ));
    registry.register(FunctionInfo::new("httpget(url: str, headers)", httpget).describe(
        "GET HTTP renvoyant directement le corps (JSON parsé ou texte).",
        "HTTP GET returning the body directly (parsed JSON or text).",
    ));
    registry.register(FunctionInfo::new("loadhttpgetjson(root_path, method_name)", loadhttpgetjson).describe(
        "GET JSON sur une URL de base + un chemin (compatibilité .NET) ; null en cas d'échec.",
        "JSON GET on a base URL + a path (.NET compatibility); null on failure.",
    ));
}
