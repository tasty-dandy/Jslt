//! Écriture d'une valeur en CSV, XML ou YAML.

use std::sync::{Arc, LazyLock};

use indexmap::IndexSet;

use super::deep::flatten;
use super::pattern::Pattern;
use super::prelude::*;
use crate::json::quote;
use crate::pytext::{str_repr, strip};

/// CSV d'un tableau d'objets ; les objets imbriqués donnent des colonnes `a.b`.
pub(super) fn csv(value: &Value, separator: char, header: bool) -> Result<String> {
    let rows = value.as_array().filter(|rows| rows.iter().all(|row| row.as_object().is_some()));
    let Some(rows) = rows else {
        return Err(Error::new(format!(
            "to_csv attend un tableau d'objets (une ligne par objet), reçu : {}",
            value.type_name()
        )));
    };
    let rows: Vec<Object> = rows
        .iter()
        .map(|row| {
            let empty = row.as_object().is_none_or(|members| members.is_empty());
            if empty { Object::new() } else { flatten(row, ".") }
        })
        .collect();
    let columns: IndexSet<&Arc<str>> = rows.iter().flat_map(|row| row.keys()).collect();
    let mut out = String::new();
    if header {
        csv_row(&mut out, columns.iter().map(|column| Arc::clone(column)), separator);
    }
    for row in &rows {
        csv_row(&mut out, columns.iter().map(|c| row.get(*c).map(Value::to_text).unwrap_or_default()), separator);
    }
    Ok(out)
}

fn csv_row(out: &mut String, cells: impl ExactSizeIterator<Item = Arc<str>>, separator: char) {
    let alone = cells.len() == 1;
    for (index, cell) in cells.enumerate() {
        if index > 0 {
            out.push(separator);
        }
        // Une ligne d'une seule cellule vide se confondrait avec une ligne vide.
        if cell.contains([separator, '"', '\r', '\n']) || (alone && cell.is_empty()) {
            out.push('"');
            out.push_str(&cell.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(&cell);
        }
    }
    out.push_str("\r\n");
}

/// Document XML : `@nom` est un attribut, `#text` le texte de l'élément, un
/// tableau répète l'élément.
pub(super) fn xml(value: &Value, root: &str) -> Result<String> {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    let name = checked(if root.is_empty() { "root" } else { root })?;
    match value {
        Value::Object(members) => xml_object(&mut out, name, members)?,
        scalar => out.push_str(&format!("<{name}>{}</{name}>", escape(&scalar.to_text()))),
    }
    out.push('\n');
    Ok(out)
}

fn xml_object(out: &mut String, name: &str, members: &Object) -> Result<()> {
    out.push('<');
    out.push_str(name);
    for (key, child) in members {
        if let Some(attribute) = key.strip_prefix('@') {
            out.push_str(&format!(" {}={}", checked(attribute)?, quoted(&child.to_text())));
        }
    }
    out.push('>');
    if let Some(text) = members.get("#text") {
        out.push_str(&escape(&text.to_text()));
    }
    for (key, child) in members {
        if !key.starts_with('@') && &**key != "#text" {
            xml_element(out, key, child)?;
        }
    }
    out.push_str(&format!("</{name}>"));
    Ok(())
}

fn xml_element(out: &mut String, key: &str, value: &Value) -> Result<()> {
    let name = checked(key)?;
    match value {
        Value::Array(items) => {
            for item in items.iter() {
                xml_element(out, key, item)?;
            }
        }
        Value::Object(members) => xml_object(out, name, members)?,
        Value::Null => out.push_str(&format!("<{name} />")),
        scalar => out.push_str(&format!("<{name}>{}</{name}>", escape(&scalar.to_text()))),
    }
    Ok(())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('>', "&gt;").replace('<', "&lt;")
}

fn quoted(text: &str) -> String {
    let text = escape(text).replace('\n', "&#10;").replace('\r', "&#13;").replace('\t', "&#9;");
    match (text.contains('"'), text.contains('\'')) {
        (false, _) => format!("\"{text}\""),
        (true, false) => format!("'{text}'"),
        (true, true) => format!("\"{}\"", text.replace('"', "&quot;")),
    }
}

/// Un nom invalide donnerait un document illisible : il est refusé.
fn checked(name: &str) -> Result<&str> {
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || "_.-".contains(c));
    if valid {
        return Ok(name);
    }
    Err(Error::new(format!(
        "nom d'élément XML invalide : {} (lettre ou _ en tête, puis lettres, chiffres, point, tiret)",
        str_repr(name)
    )))
}

/// Document YAML en style bloc.
pub(super) fn yaml(value: &Value) -> String {
    let mut out = String::new();
    yaml_node(&mut out, value, 0);
    out
}

fn yaml_node(out: &mut String, value: &Value, depth: usize) {
    let pad = "  ".repeat(depth);
    match value {
        Value::Object(members) if !members.is_empty() => {
            for (key, child) in members.iter() {
                yaml_member(out, &format!("{pad}{}:", yaml_text(key)), child, depth);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for item in items.iter() {
                yaml_member(out, &format!("{pad}-"), item, depth);
            }
        }
        single => out.push_str(&format!("{pad}{}\n", yaml_inline(single))),
    }
}

fn yaml_member(out: &mut String, prefix: &str, child: &Value, depth: usize) {
    out.push_str(prefix);
    let nested = match child {
        Value::Object(members) => !members.is_empty(),
        Value::Array(items) => !items.is_empty(),
        _ => false,
    };
    if nested {
        out.push('\n');
        yaml_node(out, child, depth + 1);
    } else {
        out.push_str(&format!(" {}\n", yaml_inline(child)));
    }
}

/// Scalaire ou conteneur vide.
fn yaml_inline(value: &Value) -> String {
    match value {
        Value::String(text) => yaml_text(text),
        other => other.to_json(),
    }
}

/// Textes qu'un lecteur YAML prendrait pour autre chose qu'un texte.
static AMBIGUOUS: LazyLock<Pattern> = LazyLock::new(|| {
    Pattern::fixed(
        r"^(?:~|null|Null|NULL|true|True|TRUE|false|False|FALSE|[-+]?\d+|[-+]?\d*\.\d+(?:[eE][-+]?\d+)?|0[xXoObB][0-9a-fA-F_]+|\d{4}-\d{2}-\d{2}.*)$",
    )
});

fn yaml_text(text: &str) -> String {
    let needs_quotes = text.is_empty()
        || text.starts_with(|c| "-?:,[]{}#&*!|>'\"%@` \t".contains(c))
        || strip(text) != text
        || text.contains(['"', '\'', '\n', '\r', '\t'])
        || text.contains(": ")
        || text.contains(" #")
        || text.ends_with(':')
        || AMBIGUOUS.is_match(text).unwrap_or(true);
    if needs_quotes { quote(text) } else { text.to_string() }
}
