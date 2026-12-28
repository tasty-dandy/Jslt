//! Fonctions d'objet.

use std::collections::HashSet;
use std::sync::Arc;

use super::prelude::*;

fn keys(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_object(args.get(0), |members| Ok(Value::array(members.keys().cloned())))
}

fn values(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_object(args.get(0), |members| Ok(Value::array(members.values().cloned())))
}

fn entries(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_object(args.get(0), |members| {
        Ok(Value::array(
            members
                .iter()
                .map(|(key, value)| Value::object([("key", Value::from(key.clone())), ("value", value.clone())])),
        ))
    })
}

fn fromentries(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let entries = match args.get(0) {
        Value::Null => return Ok(Value::Null),
        Value::Array(entries) => entries,
        other => {
            return Err(Error::new(format!("fromentries attend un tableau d'entrées, reçu : {}", other.repr())));
        }
    };
    let mut result = Object::new();
    for entry in entries.iter() {
        let (key, value) = match entry {
            Value::Object(members) if members.contains_key("key") => {
                (&members["key"], members.get("value").cloned().unwrap_or_default())
            }
            Value::Array(pair) if pair.len() == 2 => (&pair[0], pair[1].clone()),
            _ => {
                return Err(Error::new(format!(
                    "entrée invalide pour fromentries (attendu {{ key, value }} ou [clé, valeur]) : {}",
                    entry.repr()
                )));
            }
        };
        result.insert(key.to_text(), value);
    }
    Ok(Value::from(result))
}

fn merge(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let (left, right) = (args.get(0), args.get(1));
    if let Some(other) = [left, right].into_iter().find(|side| !side.is_null() && side.as_object().is_none()) {
        return Err(Error::new(format!("merge attend des objets, reçu : {}", other.repr())));
    }
    Ok(match (left, right) {
        (Value::Object(left), Value::Object(right)) => {
            Value::from(merge_objects(left, right, to_bool(args.get(2)), to_bool(args.get(3))))
        }
        (Value::Null, other) | (other, _) => other.clone(),
    })
}

fn merge_objects(left: &Object, right: &Object, deep: bool, arrays: bool) -> Object {
    let mut merged = left.clone();
    for (key, value) in right {
        let value = match (merged.get(key), value) {
            (Some(Value::Object(a)), Value::Object(b)) if deep => Value::from(merge_objects(a, b, deep, arrays)),
            (Some(Value::Array(a)), Value::Array(b)) if arrays => Value::array(a.iter().chain(b.iter()).cloned()),
            _ => value.clone(),
        };
        merged.insert(key.clone(), value);
    }
    merged
}

fn key_set(keys: &Value) -> HashSet<Arc<str>> {
    match keys {
        Value::Null => HashSet::new(),
        Value::Array(keys) => keys.iter().map(Value::to_text).collect(),
        single => HashSet::from([single.to_text()]),
    }
}

fn restrict(args: &Args<'_>, keep: bool) -> Result<Value> {
    on_object(args.get(0), |members| {
        let names = key_set(args.get(1));
        let kept = members.iter().filter(|(key, _)| names.contains(*key) == keep);
        Ok(Value::from(kept.map(|(key, value)| (key.clone(), value.clone())).collect::<Object>()))
    })
}

fn pick(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    restrict(args, true)
}

fn omit(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    restrict(args, false)
}

fn has(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(args.get(0).get(&args.get(1).to_text()).is_some()))
}

fn renamekeys(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_object(args.get(0), |members| {
        let renamed = members.iter().map(|(key, value)| {
            let name = args.get(1).get(key).map_or_else(|| key.clone(), Value::to_text);
            (name, value.clone())
        });
        Ok(Value::from(renamed.collect::<Object>()))
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("entries(token)", entries).describe("Paires d'un objet en tableau de { key, value }, dans l'ordre du document", "Pairs of an object as an array of { key, value }, in document order"),
        FunctionInfo::new("fromentries(token)", fromentries).describe("Reconstruit un objet depuis un tableau de { key, value } ou de paires [clé, valeur]", "Rebuilds an object from an array of { key, value } or of [key, value] pairs"),
        FunctionInfo::new("has(token, key)", has).describe("Vrai si l'objet porte cette clé, même avec une valeur nulle", "True when the object carries that key, even with a null value").returns("bool"),
        FunctionInfo::new("keys(token)", keys).describe("Clés d'un objet, dans l'ordre du document (null si ce n'est pas un objet)", "Keys of an object, in document order (null when it is not an object)"),
        FunctionInfo::new("merge(left, right, deep, arrays)", merge).describe("Fusionne deux objets, la droite gagnant les clés communes (deep pour les sous-objets, arrays pour concaténer les tableaux)", "Merges two objects, the right one winning the shared keys (deep for sub-objects, arrays to concatenate arrays)"),
        FunctionInfo::new("omit(token, keys)", omit).describe("Objet privé des clés demandées (une clé ou un tableau de clés)", "Object without the requested keys (one key or an array of keys)"),
        FunctionInfo::new("pick(token, keys)", pick).describe("Sous-objet limité aux clés demandées (une clé ou un tableau de clés)", "Sub-object limited to the requested keys (one key or an array of keys)"),
        FunctionInfo::new("renamekeys(token, mapping)", renamekeys).describe("Renomme les clés d'un objet selon un mapping { ancien: nouveau }", "Renames the keys of an object according to a { old: new } mapping"),
        FunctionInfo::new("values(token)", values).describe("Valeurs d'un objet, dans l'ordre du document (null si ce n'est pas un objet)", "Values of an object, in document order (null when it is not an object)"),
    ]
}
