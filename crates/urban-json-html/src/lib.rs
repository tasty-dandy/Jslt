//! Plugin urban-json : conversion HTML vers JSON (`loadhtml`).
//!
//! Un élément devient `{"#id": balise, attributs…, "content": enfant(s)}`, un
//! texte `"#text: …"` (les blancs seuls sont ignorés), un commentaire ou un
//! `<!DOCTYPE>` `"#comment: …"`, et la racine a pour `#id` `#document`. Les
//! entités du texte et la casse des balises sont conservées.

mod tokenizer;

use std::path::Path;

use encoding_rs::UTF_8;
use tokenizer::{Token, tokenize};
use urban_json::support::{read_bytes, str_repr, strip};
use urban_json::{Args, Context, Error, FunctionInfo, FunctionRegistry, MAX_DEPTH, Object, Result, Value};
use urban_json_http::Request;
use url::Url;

/// Éléments sans contenu ni balise fermante.
const VOID: [&str; 14] =
    ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

/// Élément en cours de lecture.
struct Element {
    name: String,
    members: Object,
    children: Vec<Value>,
    /// Texte en attente : ses morceaux se suivent parfois sans balise entre eux.
    text: String,
}

impl Element {
    fn new(name: &str, attributes: Vec<(String, String)>) -> Element {
        let mut members = Object::new();
        members.insert("#id".into(), Value::from(name));
        for (key, value) in attributes {
            members.entry(key.into()).or_insert_with(|| Value::from(value));
        }
        Element { name: name.to_lowercase(), members, children: Vec::new(), text: String::new() }
    }

    fn push(&mut self, child: Value) {
        self.flush();
        self.children.push(child);
    }

    fn flush(&mut self) {
        let text = std::mem::take(&mut self.text);
        if !strip(&text).is_empty() {
            self.children.push(Value::from(format!("#text: {text}")));
        }
    }

    fn finish(mut self) -> Value {
        self.flush();
        if self.children.len() > 1 {
            self.members.insert("content".into(), Value::array(self.children));
        } else if let Some(only) = self.children.pop() {
            self.members.insert("content".into(), only);
        }
        Value::from(self.members)
    }
}

/// Convertit un texte HTML en JSON.
pub fn html_to_json(html: &str) -> Result<Value> {
    // Le dernier élément est le courant ; la racine n'est jamais retirée.
    let mut root = Element::new("#document", Vec::new());
    let mut open: Vec<Element> = Vec::new();
    for token in tokenize(html) {
        let current = open.last_mut().unwrap_or(&mut root);
        match token {
            Token::Text(text) => current.text.push_str(&text),
            Token::Comment(text) => current.push(Value::from(format!("#comment: {text}"))),
            Token::Start { name, attributes, closed } => {
                let element = Element::new(name, attributes);
                if closed || VOID.contains(&element.name.as_str()) {
                    current.push(element.finish());
                } else if (open.len() + 2) * 2 >= MAX_DEPTH {
                    return Err(Error::new("HTML imbriqué trop profondément"));
                } else {
                    open.push(element);
                }
            }
            // Ferme jusqu'à la balise ouverte correspondante, sinon rien.
            Token::End(name) => {
                if let Some(depth) = open.iter().rposition(|element| element.name == name) {
                    close(&mut root, &mut open, depth);
                }
            }
        }
    }
    close(&mut root, &mut open, 0);
    Ok(root.finish())
}

fn close(root: &mut Element, open: &mut Vec<Element>, depth: usize) {
    while open.len() > depth {
        if let Some(element) = open.pop() {
            open.last_mut().unwrap_or(root).push(element.finish());
        }
    }
}

fn load_page(location: &str) -> Result<String> {
    let url = Url::parse(location).ok();
    let path = match url.as_ref().map(|url| (url.scheme(), url)) {
        Some(("http" | "https", _)) => {
            let mut request = Request::new(location);
            request.redirects = 10;
            let response = request.send("loadhtml")?;
            if !(200..300).contains(&response.status) {
                return Err(Error::new(format!(
                    "loadhtml : {} a répondu avec le statut {}",
                    str_repr(location),
                    response.status
                )));
            }
            return Ok(response.text());
        }
        Some(("file", url)) => url.to_file_path().map(|path| path.display().to_string()).unwrap_or_default(),
        _ => location.to_string(),
    };
    if !Path::new(&path).is_file() {
        return Err(Error::new(format!("loadhtml : page HTML introuvable {}", str_repr(&path))));
    }
    let text = UTF_8.decode(&read_bytes("loadhtml", &path)?).0.into_owned();
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn loadhtml(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let location = args.get(0).to_text();
    if location.is_empty() {
        return Err(Error::new("loadhtml : le chemin ou l'URL de la page est requis"));
    }
    html_to_json(&load_page(&location)?)
}

/// Ajoute `loadhtml` à un registre.
pub fn register(registry: &mut FunctionRegistry) {
    registry.register(FunctionInfo::new("loadhtml(path)", loadhtml).returns("dict").describe(
        "Charge une page HTML (fichier ou URL http/https) et la convertit en JSON {#id, attributs, content}",
        "Loads an HTML page (file or http/https URL) and converts it to JSON {#id, attributes, content}",
    ));
}
