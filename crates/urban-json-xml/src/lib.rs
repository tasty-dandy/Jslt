//! Plugin urban-json : conversion XML vers JSON (`loadxml`, `parsexml`).
//!
//! Conventions Newtonsoft : un attribut devient `@nom`, le texte d'un élément
//! mixte va dans `#text`, un élément sans attribut ni enfant vaut son texte (ou
//! `null`), des frères de même nom forment un tableau, et les valeurs restent
//! des chaînes.
//!
//! Un document qui déclare des entités est refusé : elles permettraient de lire
//! un fichier local (XXE) ou d'épuiser la mémoire.

use std::borrow::Cow;
use std::collections::HashMap;

use encoding_rs::{Encoding, UTF_8};
use roxmltree::{Document, Node, ParsingOptions};
use urban_json::support::{read_bytes, strip, to_bool};
use urban_json::{Args, Context, Error, FunctionInfo, FunctionRegistry, MAX_DEPTH, Object, Result, Value};

struct Conventions {
    attribute_prefix: String,
    text_key: String,
    strip_namespaces: bool,
}

impl Conventions {
    fn read(args: &Args<'_>) -> Conventions {
        Conventions {
            attribute_prefix: args.get(1).to_text().to_string(),
            text_key: args.get(2).to_text().to_string(),
            strip_namespaces: to_bool(args.get(3)),
        }
    }

    fn name(&self, namespace: Option<&str>, local: &str) -> String {
        match namespace {
            Some(uri) if !self.strip_namespaces => format!("{{{uri}}}{local}"),
            _ => local.to_string(),
        }
    }

    fn element(&self, node: Node<'_, '_>, depth: usize) -> Result<Value> {
        // Un élément répété ajoute deux niveaux : son tableau et son objet.
        if depth * 2 >= MAX_DEPTH {
            return Err(Error::new("XML imbriqué trop profondément"));
        }
        let mut text = String::new();
        for child in node.children().take_while(|child| !child.is_element()) {
            text.push_str(child.text().filter(|_| child.is_text()).unwrap_or_default());
        }
        let text = strip(&text);
        if node.attributes().len() == 0 && !node.children().any(|child| child.is_element()) {
            return Ok(if text.is_empty() { Value::Null } else { Value::from(text) });
        }
        let mut members = Object::new();
        for attribute in node.attributes() {
            let name = self.name(attribute.namespace(), attribute.name());
            members.insert(format!("{}{name}", self.attribute_prefix).into(), Value::from(attribute.value()));
        }
        let mut groups: Vec<(String, Vec<Value>)> = Vec::new();
        let mut positions: HashMap<String, usize> = HashMap::new();
        for child in node.children().filter(|child| child.is_element()) {
            let name = self.name(child.tag_name().namespace(), child.tag_name().name());
            let position = *positions.entry(name).or_insert_with_key(|name| {
                groups.push((name.clone(), Vec::new()));
                groups.len() - 1
            });
            groups[position].1.push(self.element(child, depth + 1)?);
        }
        for (name, mut items) in groups {
            let value = if items.len() == 1 { items.remove(0) } else { Value::array(items) };
            members.insert(name.into(), value);
        }
        if !text.is_empty() {
            members.insert(self.text_key.as_str().into(), Value::from(text));
        }
        Ok(Value::from(members))
    }
}

fn convert(text: &str, conventions: &Conventions) -> Result<Value> {
    let invalid = |why: String| Error::new(format!("XML invalide : {why}"));
    let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    let document = Document::parse_with_options(text, options).map_err(|error| invalid(error.to_string()))?;
    let root = document.root_element();
    // Les déclarations d'entités ne peuvent figurer qu'avant l'élément racine.
    if text[..root.range().start].contains("<!ENTITY") {
        return Err(invalid("les déclarations d'entités sont refusées".into()));
    }
    let name = conventions.name(root.tag_name().namespace(), root.tag_name().name());
    Ok(Value::object([(name, conventions.element(root, 1)?)]))
}

/// Texte d'un fichier XML, selon sa marque d'ordre ou l'encodage qu'il déclare.
fn decode(bytes: &[u8]) -> Result<Cow<'_, str>> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]);
    let declaration = head.strip_prefix("<?xml").and_then(|rest| rest.split_once("?>")).map(|(inside, _)| inside);
    let label = declaration.and_then(|inside| {
        let value = inside.split_once("encoding")?.1.trim_start().strip_prefix('=')?.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        value[1..].split(quote).next()
    });
    let encoding = match label {
        None => UTF_8,
        Some(label) => Encoding::for_label(label.as_bytes())
            .ok_or_else(|| Error::new(format!("XML invalide : encodage inconnu {label}")))?,
    };
    let (text, used, malformed) = encoding.decode(bytes);
    if malformed {
        return Err(Error::new(format!("XML invalide : le fichier n'est pas encodé en {}", used.name())));
    }
    Ok(text)
}

fn loadxml(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let path = args.get(0).to_text();
    if path.is_empty() {
        return Err(Error::new("loadxml : source_path est requis"));
    }
    convert(&decode(&read_bytes("loadxml", &path)?)?, &Conventions::read(args))
}

fn parsexml(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        Value::String(text) => convert(text, &Conventions::read(args)),
        other => Err(Error::new(format!("parsexml attend un texte XML, reçu : {}", other.repr()))),
    }
}

const OPTIONS: &str = r##"attribute_prefix: str = "@", text_key: str = "#text", strip_namespaces: bool = true"##;

/// Ajoute `loadxml` et `parsexml` à un registre.
pub fn register(registry: &mut FunctionRegistry) {
    registry.register(
        FunctionInfo::new(&format!("loadxml(source_path: str, {OPTIONS})"), loadxml).returns("dict").describe(
            "Lit un fichier XML et le convertit en JSON (conventions Newtonsoft).",
            "Reads an XML file and converts it to JSON (Newtonsoft conventions).",
        ),
    );
    registry.register(FunctionInfo::new(&format!("parsexml(token, {OPTIONS})"), parsexml).describe(
        "Convertit un texte XML en JSON (mêmes conventions que loadxml).",
        "Converts XML text to JSON (same conventions as loadxml).",
    ));
}
