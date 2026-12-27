//! Accès à une clé ou un chemin calculés.

use super::deep::{child, separator};
use super::prelude::*;

fn get(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let key = args.get(1);
    Ok(match args.get(0) {
        Value::Object(members) => members.get(&*key.to_text()).cloned().unwrap_or_default(),
        Value::Array(items) if key.is_number() => {
            element_position(to_i64(key)?, items.len()).map(|p| items[p].clone()).unwrap_or_default()
        }
        _ => Value::Null,
    })
}

fn getpath(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let mut current = args.get(0).clone();
    if !current.is_container() {
        return Ok(Value::Null);
    }
    let separator = separator(args.get(2))?;
    for step in args.get(1).to_text().split(&*separator) {
        current = child(&current, step);
    }
    Ok(current)
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("get(token, key)", get).describe(
            "Valeur d'une clef d'objet ou d'un indice de tableau calculés (null si absente)",
            "Value of a computed object key or array index (null when absent)",
        ),
        FunctionInfo::new("getpath(token, path, separator)", getpath).describe(
            "Valeur au bout d'un chemin pointé calculé (null si une étape manque)",
            "Value at the end of a computed dotted path (null when a step is missing)",
        ),
    ]
}
