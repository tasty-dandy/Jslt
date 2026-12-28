//! Fonctions d'origine du moteur : `sum`, `concat`, `distinct`, `convert`.

use std::collections::HashSet;

use super::prelude::*;
use crate::operators::sum as add;

fn sum(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    match args.get(0) {
        Value::Null => Ok(Value::from(0i64)),
        Value::Array(items) => items.iter().try_fold(Value::from(0i64), |total, item| {
            if item.is_number() {
                add(&total, item)
            } else {
                Err(Error::new("sum attend des entiers ou des flottants"))
            }
        }),
        number if number.is_number() => Ok(number.clone()),
        _ => Err(Error::new("sum attend un tableau")),
    }
}

fn concat(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(match args.get(0) {
        Value::Array(items) => {
            let separator = format!("{}{}", args.get(1).to_text(), args.get(2).to_text());
            let texts: Vec<_> = items.iter().map(Value::to_text).collect();
            Value::from(texts.join(&separator))
        }
        token => Value::from(token.to_text()),
    })
}

fn distinct(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let (Some(path), source @ Value::Array(_)) = (args.path(1)?, args.get(0)) else {
        return Ok(Value::from(Vec::<Value>::new()));
    };
    let mut seen = HashSet::new();
    let mut found = path.select(source);
    // `1` et `1.0` restent distincts : leurs écritures diffèrent, comme leurs types.
    found.retain(|token| !token.is_null() && token.as_object().is_none() && seen.insert(token.repr()));
    Ok(Value::from(found))
}

/// Cible des casts `#type` du langage.
fn convert(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let token = args.get(0);
    let target = args.get(1).as_str().unwrap_or_default();
    Ok(match (token, target) {
        (Value::Null, "integer") => Value::from(0i64),
        (Value::Null, "decimal") => Value::Float(0.0),
        (Value::Null, "string") => Value::from(""),
        (Value::Null, "boolean") => Value::Bool(false),
        (Value::Null, _) => Value::Null,
        (Value::Array(_) | Value::Object(_), _) => Value::from(token.to_json()),
        (_, "integer") => Value::Int(to_int(token)?),
        (_, "decimal") => Value::Float(to_f64(token)?),
        (_, "boolean") => Value::Bool(to_bool(token)),
        _ => Value::from(token.to_text()),
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("concat(token, split_char: str | None, delimit_char: str | None)", concat).describe("Joint les éléments d'un tableau en un texte, séparés par split_char suivi de delimit_char (c'est le « join » des textes ; join, lui, est la jointure)", "Joins the elements of an array into text, separated by split_char then delimit_char (this is the string \"join\"; join itself is the SQL-style join)").returns("str"),
        FunctionInfo::new("convert(token, target_type: str = \"string\")", convert).describe("Convertit une valeur vers un type : integer, decimal, string, boolean (uri, uuid, datetime, time en texte)", "Converts a value to a type: integer, decimal, string, boolean (uri, uuid, datetime, time as text)"),
        FunctionInfo::new("distinct(source, path)", distinct).describe("Valeurs uniques sélectionnées par un chemin JSONPath dans un tableau, dans l'ordre d'apparition", "Unique values selected by a JSONPath path in an array, in order of appearance").returns("list").path_args(&[1]),
        FunctionInfo::new("sum(token)", sum).describe("Somme des nombres d'un tableau (0 pour un tableau vide ou null)", "Sum of the numbers in an array (0 for an empty array or null)"),
    ]
}
