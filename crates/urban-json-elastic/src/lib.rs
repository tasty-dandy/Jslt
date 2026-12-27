//! Plugin urban-json : recherche Elasticsearch (`esconnect`, `essearch`).

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use urban_json::support::{to_bool, to_int};
use urban_json::{Args, Context, Error, FunctionInfo, FunctionRegistry, Object, Result, Value};
use urban_json_http::{Request, Response};
use url::Url;

fn esconnect(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let hosts = args.get(0);
    if !to_bool(hosts) {
        return Err(Error::new("esconnect : hosts est requis"));
    }
    let mut descriptor = Object::new();
    descriptor.insert("hosts".into(), hosts.clone());
    descriptor.insert("verify_certs".into(), args.get(4).clone());
    if !args.get(1).to_text().is_empty() {
        descriptor.insert("api_key".into(), args.get(1).clone());
    }
    if !args.get(2).is_null() && !args.get(3).is_null() {
        descriptor.insert("basic_auth".into(), Value::array([args.get(2).clone(), args.get(3).clone()]));
    }
    Ok(Value::from(descriptor))
}

fn authorization(connection: &Value) -> Option<String> {
    let api_key = connection.get("api_key").map(Value::to_text).filter(|key| !key.is_empty());
    if let Some(key) = api_key {
        return Some(format!("ApiKey {key}"));
    }
    match connection.get("basic_auth")?.as_array()?.as_slice() {
        [user, password] => {
            Some(format!("Basic {}", STANDARD.encode(format!("{}:{}", user.to_text(), password.to_text()))))
        }
        _ => None,
    }
}

/// Adresse de la recherche sur un nœud.
fn search_url(host: &str, index: &str) -> Result<String> {
    let invalid = || Error::new(format!("essearch : adresse de nœud invalide '{host}'"));
    let mut url = Url::parse(host).map_err(|_| invalid())?;
    url.path_segments_mut().map_err(|()| invalid())?.pop_if_empty().push(index).push("_search");
    Ok(url.into())
}

/// Envoie la recherche au premier nœud joignable.
fn search(connection: &Value, index: &str, body: &Value) -> Result<Response> {
    let hosts = match connection.get("hosts") {
        Some(Value::Array(hosts)) => hosts.to_vec(),
        Some(host) => vec![host.clone()],
        None => Vec::new(),
    };
    let mut failure = Error::new("essearch : aucun nœud dans hosts");
    for host in hosts {
        let mut request = Request::new(&search_url(&host.to_text(), index)?);
        request.method = "POST".into();
        request.verify_certs = connection.get("verify_certs").is_none_or(to_bool);
        request.headers.push(("content-type".into(), "application/json".into()));
        request.headers.push(("accept".into(), "application/json".into()));
        request.headers.extend(authorization(connection).map(|value| ("authorization".into(), value)));
        request.body = Some(body.to_json().into_bytes());
        match request.send("essearch") {
            Ok(response) => return Ok(response),
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

fn essearch(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let connection = args.get(0);
    if connection.get("hosts").is_none() {
        return Err(Error::new("essearch : connection doit être le descripteur de esconnect"));
    }
    let index = args.get(1).to_text();
    if index.is_empty() {
        return Err(Error::new("essearch : index est requis"));
    }
    let query = args.get(2);
    let query = if to_bool(query) { query.clone() } else { Value::object([("match_all", Value::from(Object::new()))]) };
    let mut body = Object::new();
    body.insert("query".into(), query);
    if !args.get(3).is_null() {
        body.insert("size".into(), Value::Int(to_int(args.get(3))?));
    }
    let response = search(connection, &index, &Value::from(body))?;
    let text = response.text();
    if !(200..300).contains(&response.status) {
        let detail: String = text.chars().take(500).collect();
        return Err(Error::new(format!("essearch : le serveur a répondu {} : {detail}", response.status)));
    }
    let answer = Value::parse(&text)?;
    let Some(hits) = answer.get("hits").and_then(|hits| hits.get("hits")).and_then(Value::as_array) else {
        return Err(Error::new("essearch : réponse inattendue, sans hits.hits"));
    };
    Ok(Value::array(hits.iter().map(|hit| hit.get("_source").cloned().unwrap_or_default())))
}

/// Ajoute `esconnect` et `essearch` à un registre.
pub fn register(registry: &mut FunctionRegistry) {
    registry.register(
        FunctionInfo::new(
            "esconnect(hosts, api_key: str, username: str, password: str, verify_certs: bool = true)",
            esconnect,
        )
        .returns("dict")
        .describe("Crée un descripteur de connexion Elasticsearch.", "Creates an Elasticsearch connection descriptor."),
    );
    registry.register(
        FunctionInfo::new("essearch(connection, index: str, query, size: int)", essearch).returns("list").describe(
            "Recherche Elasticsearch -> liste des documents (_source des hits).",
            "Elasticsearch search -> list of documents (_source of the hits).",
        ),
    );
}
