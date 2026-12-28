//! Plugins qui parlent au réseau, face à un vrai serveur HTTP local.

#![allow(clippy::unwrap_used)]
#![cfg(all(feature = "http", feature = "elastic", feature = "html"))]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};

use urban_json::{Error, Options, Template, Value};

/// Requête vue par le serveur.
struct Seen {
    line: String,
    headers: Vec<String>,
    body: String,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find_map(|h| h.split_once(": ").filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|h| h.1))
    }
}

/// Serveur qui rend la réponse prévue pour chaque chemin.
fn serve() -> (String, Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut lines = Vec::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim_end().is_empty() {
                    break;
                }
                lines.push(line.trim_end().to_string());
            }
            let mut seen = Seen { line: lines.remove(0), headers: lines, body: String::new() };
            let length = seen.header("content-length").map_or(0, |length| length.parse().unwrap());
            reader.take(length).read_to_string(&mut seen.body).unwrap();
            let path = seen.line.split([' ', '?']).nth(1).unwrap().to_string();
            let json = "Content-Type: application/json; charset=utf-8";
            let (status, headers, body): (_, _, &[u8]) = match path.as_str() {
                "/texte" => ("200 OK", "Content-Type: text/plain; charset=iso-8859-1", b"\xe9t\xe9"),
                "/panne" => ("500 Oups", json, br#"{"error":"non"}"#),
                "/page" => ("200 OK", "Content-Type: text/html", b"<em>web</em>"),
                "/ailleurs" => ("302 Found", "Location: /page", b""),
                "/absent/_search" => ("404 Not Found", json, br#"{"error":"index_not_found"}"#),
                "/livres/_search" => {
                    ("200 OK", json, br#"{"hits":{"hits":[{"_source":{"t":"A"}},{"_source":{"t":"B"}}]}}"#)
                }
                _ => ("200 OK", "Content-Type: application/json\r\nX-Demo: 1\r\nX-Demo: 2", br#"{"ok":true}"#),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\n{headers}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(&[head.as_bytes(), body].concat()).unwrap();
            let _ = sender.send(seen);
        }
    });
    (address, receiver)
}

fn run(expression: &str, url: &str) -> Result<String, Error> {
    let functions = urban_json_plugins::registry();
    let options = Options { functions: Some(&functions), ..Options::default() };
    let template = Template::parse(&format!("{{ \"r\": {expression} }}"))?;
    let result = template.transform_with(&Value::object([("u", url)]), options)?;
    Ok(result.get("r").unwrap().to_json())
}

#[test]
fn http_sends_the_described_request() {
    let (url, seen) = serve();
    let call = r#"http({ "method": "post", "url": concat([$.u, "/x?a=1"]), "headers": { "X-Cle": "z" },
                        "query": { "page": 1, "tag": ["b c", "d"] }, "body": { "a": ["é"] } })"#;
    let response = run(call, &url).unwrap();
    assert!(response.starts_with(r#"{"status":200,"headers":{"content-type":"application/json","x-demo":"1, 2","#));
    assert!(response.ends_with(r#""body":{"ok":true}}"#));
    let seen = seen.recv().unwrap();
    assert_eq!(seen.line, "POST /x?a=1&page=1&tag=b+c&tag=d HTTP/1.1");
    assert_eq!(seen.header("x-cle"), Some("z"));
    assert_eq!(seen.header("content-type"), Some("application/json"));
    assert_eq!(seen.body, r#"{"a":["é"]}"#);
}

#[test]
fn http_returns_any_status_and_does_not_follow_redirects() {
    let (url, _) = serve();
    assert_eq!(run(r#"httpget(concat([$.u, "/panne"]))"#, &url).unwrap(), r#"{"error":"non"}"#);
    assert_eq!(run(r#"httpget(concat([$.u, "/texte"]))"#, &url).unwrap(), r#""été""#);
    assert!(run(r#"http({ "url": concat([$.u, "/ailleurs"]) })"#, &url).unwrap().starts_with(r#"{"status":302"#));
}

#[test]
fn http_uses_the_credentials_of_the_address() {
    let (url, seen) = serve();
    run("httpget($.u)", &url.replace("//", "//ana:p%40ss@")).unwrap();
    assert_eq!(seen.recv().unwrap().header("authorization"), Some("Basic YW5hOnBAc3M="));
}

#[test]
fn http_refuses_a_bad_request() {
    for (call, message) in [
        ("http(\"texte\")", "doit être un objet"),
        ("http({ \"method\": \"GET\" })", "'url' est requis"),
        ("http({ \"url\": \"ftp://exemple.test/\" })", "protocole non pris en charge"),
        ("http({ \"url\": \"pas une adresse\" })", "requête invalide"),
        ("http({ \"url\": $.u, \"timeout\": -1 })", "timeout invalide"),
        ("http({ \"url\": $.u, \"headers\": { \"X Y\": \"a\" } })", "en-tête 'X Y'"),
    ] {
        let error = run(call, "http://127.0.0.1:9/").unwrap_err();
        assert!(error.to_string().contains(message), "{call} : {error}");
        assert!(error.is_catchable());
    }
}

#[test]
fn loadhttpgetjson_gives_null_on_failure() {
    let (url, seen) = serve();
    let get = |method: &str| run(&format!("loadhttpgetJson(concat([$.u, \"/v1/\"]), \"{method}\")"), &url).unwrap();
    assert_eq!(get("users"), r#"{"ok":true}"#);
    let request = seen.recv().unwrap();
    assert_eq!(request.line, "GET /v1/users HTTP/1.1");
    assert_eq!(request.header("accept"), Some("application/json"));
    assert_eq!(get("/panne"), "null");
    assert_eq!(get("/texte"), "null");
}

#[test]
fn an_unreachable_host_is_a_readable_error() {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let error = run("loadhttpgetjson($.u, \"x\")", &format!("http://127.0.0.1:{port}/")).unwrap_err();
    assert!(error.to_string().starts_with("loadhttpgetjson : appel impossible vers"), "{error}");
}

#[test]
fn loadhtml_follows_redirects() {
    let (url, _) = serve();
    let page = run(r#"loadhtml(concat([$.u, "/ailleurs"]))"#, &url).unwrap();
    assert_eq!(page, r##"{"#id":"#document","content":{"#id":"em","content":"#text: web"}}"##);
    assert!(run(r#"loadhtml(concat([$.u, "/panne"]))"#, &url).unwrap_err().to_string().contains("statut 500"));
}

#[test]
fn essearch_returns_the_documents() {
    let (url, seen) = serve();
    let search = r#"essearch(esconnect($.u, null, "ana", "secret"), "livres", { "match": { "t": "x" } }, 50)"#;
    assert_eq!(run(search, &url).unwrap(), r#"[{"t":"A"},{"t":"B"}]"#);
    let request = seen.recv().unwrap();
    assert_eq!(request.line, "POST /livres/_search HTTP/1.1");
    assert_eq!(request.header("authorization"), Some("Basic YW5hOnNlY3JldA=="));
    assert_eq!(request.body, r#"{"query":{"match":{"t":"x"}},"size":50}"#);

    // Le premier nœud ne répond pas : le suivant est interrogé.
    let search = r#"essearch(esconnect(["http://127.0.0.1:1", $.u], "cle"), "livres")"#;
    assert_eq!(run(search, &url).unwrap(), r#"[{"t":"A"},{"t":"B"}]"#);
    let request = seen.recv().unwrap();
    assert_eq!(request.header("authorization"), Some("ApiKey cle"));
    assert_eq!(request.body, r#"{"query":{"match_all":{}}}"#);
}

#[test]
fn elastic_errors_are_readable() {
    let (url, _) = serve();
    for (call, message) in [
        ("esconnect(null)", "hosts est requis"),
        ("essearch(\"non\", \"livres\")", "descripteur de esconnect"),
        ("essearch(esconnect($.u))", "index est requis"),
        ("essearch(esconnect($.u), \"absent\")", "le serveur a répondu 404"),
    ] {
        let error = run(call, &url).unwrap_err().to_string();
        assert!(error.contains(message), "{call} : {error}");
    }
}
