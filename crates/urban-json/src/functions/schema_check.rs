//! Validation d'un document contre un schéma JSON.
//!
//! Mots-clés pris en charge : `$ref` (local), `type`, `enum`, `properties`,
//! `additionalProperties`, `required`, `items`, `minItems`, `maxItems`,
//! `uniqueItems`, `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`,
//! `minLength`, `maxLength`, `pattern`, `format`. Les autres sont ignorés.

use std::cmp::Ordering;

use super::calendar::Moment;
use super::pattern::Pattern;
use super::prelude::*;
use crate::int::Int;
use crate::pytext::{all_digits, char_len, str_repr};

/// Écarts du document, chacun préfixé de son chemin.
pub(super) fn errors(document: &Value, schema: &Value) -> Vec<String> {
    let mut checker = Checker { root: schema, errors: Vec::new() };
    checker.check(document, schema, "$");
    checker.errors
}

struct Checker<'s> {
    root: &'s Value,
    errors: Vec<String>,
}

/// Borne numérique d'un schéma.
fn bound<'s>(schema: &'s Object, name: &str) -> Option<&'s Value> {
    schema.get(name).filter(|value| value.is_number())
}

/// Borne de longueur d'un schéma.
fn count<'s>(schema: &'s Object, name: &str) -> Option<&'s Int> {
    match schema.get(name) {
        Some(Value::Int(count)) => Some(count),
        _ => None,
    }
}

impl<'s> Checker<'s> {
    fn report(&mut self, path: &str, message: String) {
        self.errors.push(format!("{path} : {message}"));
    }

    /// Suit une référence locale `#/…` ; irrésoluble, le schéma reste lui-même.
    fn resolve(&self, schema: &'s Object) -> &'s Object {
        let reference = schema.get("$ref").and_then(Value::as_str).and_then(|text| text.strip_prefix("#/"));
        let target = reference.and_then(|steps| steps.split('/').try_fold(self.root, |target, step| target.get(step)));
        target.and_then(Value::as_object).map_or(schema, |members| members)
    }

    fn check(&mut self, value: &Value, schema: &'s Value, path: &str) {
        let Value::Object(schema) = schema else { return };
        let schema = self.resolve(schema);
        if let Some(expected) = schema.get("type").filter(|expected| !expected.is_null()) {
            let names: Vec<_> = match expected {
                Value::Array(names) => names.iter().map(Value::to_text).collect(),
                single => vec![single.to_text()],
            };
            if !names.iter().any(|name| has_type(value, name)) {
                let names: Vec<&str> = names.iter().map(|name| french(name)).collect();
                let message = format!("attendu {}, reçu {}", names.join(", "), french(value.type_name()));
                return self.report(path, message);
            }
        }
        if let Some(Value::Array(allowed)) = schema.get("enum")
            && !allowed.contains(value)
        {
            let allowed = Value::Array(allowed.clone()).repr();
            self.report(path, format!("valeur hors enum {allowed} (reçu {})", value.repr()));
        }
        match value {
            Value::Object(members) => self.object(members, schema, path),
            Value::Array(items) => self.array(items, schema, path),
            Value::Int(_) | Value::Float(_) => self.number(value, schema, path),
            Value::String(text) => self.string(text, schema, path),
            Value::Null | Value::Bool(_) => {}
        }
    }

    fn object(&mut self, members: &Object, schema: &'s Object, path: &str) {
        let required = schema.get("required").and_then(Value::as_array);
        for name in required.into_iter().flat_map(|names| names.iter()).map(Value::to_text) {
            if !members.contains_key(&name) {
                self.report(path, format!("propriété requise absente : {name}"));
            }
        }
        for (name, child) in members {
            if let Some(property) = schema.get("properties").and_then(|properties| properties.get(name)) {
                self.check(child, property, &format!("{path}.{name}"));
            } else if matches!(schema.get("additionalProperties"), Some(Value::Bool(false))) {
                self.report(path, format!("propriété non autorisée : {name}"));
            }
        }
    }

    fn array(&mut self, items: &[Value], schema: &'s Object, path: &str) {
        let length = Int::from(items.len() as i64);
        if let Some(minimum) = count(schema, "minItems").filter(|minimum| length < **minimum) {
            self.report(path, format!("minItems {minimum} non atteint ({length} élément(s))"));
        }
        if let Some(maximum) = count(schema, "maxItems").filter(|maximum| length > **maximum) {
            self.report(path, format!("maxItems {maximum} dépassé ({length} élément(s))"));
        }
        let unique = matches!(schema.get("uniqueItems"), Some(Value::Bool(true)));
        if unique && items.iter().enumerate().any(|(index, item)| items[..index].contains(item)) {
            self.report(path, "uniqueItems, le tableau contient des doublons".into());
        }
        match schema.get("items") {
            Some(single @ Value::Object(_)) => {
                for (index, item) in items.iter().enumerate() {
                    self.check(item, single, &format!("{path}[{index}]"));
                }
            }
            Some(Value::Array(schemas)) => {
                for (index, (item, schema)) in items.iter().zip(schemas.iter()).enumerate() {
                    self.check(item, schema, &format!("{path}[{index}]"));
                }
            }
            _ => {}
        }
    }

    fn number(&mut self, value: &Value, schema: &'s Object, path: &str) {
        let order = |bound: &Value| value.natural_cmp(bound);
        // Au brouillon 4, `exclusiveMinimum` est un drapeau ; ensuite, une borne.
        let strict = |name: &str| matches!(schema.get(name), Some(Value::Bool(true)));
        let mut found = Vec::new();
        for (name, exclusive, outside, verdict) in [
            ("minimum", "exclusiveMinimum", Ordering::Less, "non respecté"),
            ("maximum", "exclusiveMaximum", Ordering::Greater, "dépassé"),
        ] {
            if let Some(limit) = bound(schema, name)
                && (order(limit) == Some(outside) || (strict(exclusive) && order(limit) == Some(Ordering::Equal)))
            {
                found.push((name, limit, verdict));
            }
        }
        for (name, outside, verdict) in
            [("exclusiveMinimum", Ordering::Less, "non respecté"), ("exclusiveMaximum", Ordering::Greater, "dépassé")]
        {
            if let Some(limit) = bound(schema, name)
                && order(limit).is_some_and(|order| order == outside || order.is_eq())
            {
                found.push((name, limit, verdict));
            }
        }
        for (name, limit, verdict) in found {
            self.report(path, format!("{name} {} {verdict} (reçu {})", limit.repr(), value.repr()));
        }
    }

    fn string(&mut self, text: &str, schema: &'s Object, path: &str) {
        let length = Int::from(char_len(text) as i64);
        if let Some(minimum) = count(schema, "minLength").filter(|minimum| length < **minimum) {
            self.report(path, format!("minLength {minimum} non atteint ({length} caractère(s))"));
        }
        if let Some(maximum) = count(schema, "maxLength").filter(|maximum| length > **maximum) {
            self.report(path, format!("maxLength {maximum} dépassé ({length} caractère(s))"));
        }
        if let Some(pattern @ Value::String(_)) = schema.get("pattern") {
            // Un motif illisible ne condamne pas le document.
            let matched = Pattern::compile(pattern, text).and_then(|compiled| compiled.is_match(text));
            if !matched.unwrap_or(true) {
                self.report(path, format!("pattern {} non respecté (reçu {})", pattern.repr(), str_repr(text)));
            }
        }
        let format = schema.get("format").and_then(Value::as_str).unwrap_or_default();
        let conforms = match format {
            "date-time" => Moment::parse_iso(text).is_some(),
            "date" => shaped(text, "dddd-dd-dd"),
            "duration" => shaped(text, "dd:dd") || shaped(text, "dd:dd:dd"),
            _ => true,
        };
        if !conforms {
            self.report(path, format!("format {format} attendu (reçu {})", str_repr(text)));
        }
    }
}

/// Vrai si le texte a la forme donnée, `d` tenant la place d'un chiffre.
fn shaped(text: &str, shape: &str) -> bool {
    text.chars().count() == shape.len()
        && text
            .chars()
            .zip(shape.chars())
            .all(|(c, wanted)| if wanted == 'd' { all_digits(c.encode_utf8(&mut [0; 4])) } else { c == wanted })
}

fn has_type(value: &Value, name: &str) -> bool {
    match (name, value) {
        ("integer", Value::Int(_)) => true,
        ("integer", Value::Float(float)) => float.is_finite() && float.fract() == 0.0,
        _ => name == value.type_name(),
    }
}

fn french(name: &str) -> &str {
    match name {
        "boolean" => "un booléen",
        "number" => "un nombre",
        "integer" => "un entier",
        "string" => "une chaîne",
        "array" => "un tableau",
        "object" => "un objet",
        other => other,
    }
}
