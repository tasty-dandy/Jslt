//! Fonctions sur des documents imbriqués : aplatir, parcourir, poser un chemin.

use std::sync::Arc;

use super::prelude::*;
use crate::pytext::{all_digits, parse_int, str_repr};
use crate::value::MAX_DEPTH;

/// Séparateur d'un chemin en texte, `.` par défaut.
pub(super) fn separator(value: &Value) -> Result<Arc<str>> {
    let text = if value.is_null() { Arc::from(".") } else { value.to_text() };
    if text.is_empty() {
        return Err(Error::new("séparateur de chemin vide : impossible de découper une clef"));
    }
    Ok(text)
}

fn steps<'t>(path: &'t str, separator: &str) -> Result<Vec<&'t str>> {
    let steps: Vec<&str> = path.split(separator).collect();
    if steps.len() > MAX_DEPTH {
        return Err(Error::new(format!("chemin de plus de {MAX_DEPTH} niveaux")));
    }
    Ok(steps)
}

fn flattenobject(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let token = args.get(0);
    if !token.is_container() {
        return Ok(Value::Null);
    }
    Ok(Value::from(flatten(token, &separator(args.get(1))?)))
}

/// Un objet à un seul niveau, dont chaque clé est le chemin d'une feuille.
pub(super) fn flatten(value: &Value, separator: &str) -> Object {
    let mut flat = Object::new();
    flatten_into(value, "", separator, &mut flat);
    flat
}

fn flatten_into(value: &Value, prefix: &str, separator: &str, flat: &mut Object) {
    let path = |step: &str| if prefix.is_empty() { step.to_string() } else { format!("{prefix}{separator}{step}") };
    match value {
        Value::Object(members) if !members.is_empty() => {
            for (key, child) in members.iter() {
                flatten_into(child, &path(key), separator, flat);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for (index, child) in items.iter().enumerate() {
                flatten_into(child, &path(&index.to_string()), separator, flat);
            }
        }
        _ => {
            flat.insert(Arc::from(prefix), value.clone());
        }
    }
}

fn unflatten(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_object(args.get(0), |members| {
        let separator = separator(args.get(1))?;
        let mut nested = Object::new();
        for (key, value) in members.iter() {
            place(&mut nested, &steps(key, &separator)?, 0, value, key)?;
        }
        let nested = Value::from(nested);
        Ok(if matches!(args.get(2), Value::Bool(true)) { indexed(nested) } else { nested })
    })
}

/// Pose une valeur au bout d'un chemin, en créant les objets intermédiaires.
fn place(target: &mut Object, steps: &[&str], position: usize, value: &Value, origin: &str) -> Result<()> {
    let step = steps[position];
    let slot = target.entry(Arc::from(step)).or_default();
    if position + 1 == steps.len() {
        if slot.as_object().is_some_and(|members| !members.is_empty()) {
            return Err(Error::new(format!(
                "conflit de chemin pour la clef {} : un objet occupe déjà ce nom",
                str_repr(origin)
            )));
        }
        *slot = value.clone();
        return Ok(());
    }
    if slot.is_null() {
        *slot = Value::from(Object::new());
    }
    match slot {
        Value::Object(child) => place(Arc::make_mut(child), steps, position + 1, value, origin),
        _ => Err(Error::new(format!(
            "conflit de chemin à {} (clef {}) : une valeur occupe déjà ce niveau",
            str_repr(&steps[..=position].join(".")),
            str_repr(origin)
        ))),
    }
}

/// Refait des tableaux des objets dont les clés sont exactement `0, 1, 2…`.
fn indexed(value: Value) -> Value {
    let Value::Object(members) = value else { return value };
    let members: Object = members.iter().map(|(key, child)| (key.clone(), indexed(child.clone()))).collect();
    let position = |key: &str| all_digits(key).then(|| parse_int(key)?.to_i64()).flatten();
    let positions: Option<Vec<i64>> = members.keys().map(|key| position(key)).collect();
    let Some(positions) = positions.filter(|p| !p.is_empty()) else { return Value::from(members) };
    let mut order: Vec<(i64, &Value)> = positions.into_iter().zip(members.values()).collect();
    order.sort_by_key(|(position, _)| *position);
    if order.iter().enumerate().all(|(index, (position, _))| index as i64 == *position) {
        return Value::array(order.into_iter().map(|(_, child)| child.clone()));
    }
    Value::from(members)
}

fn walk(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    match args.lazy(1) {
        None => Ok(args.get(0).clone()),
        Some(expression) => walk_value(ctx, args.get(0), expression),
    }
}

/// Des feuilles vers la racine : l'expression voit des enfants déjà transformés.
fn walk_value(ctx: &mut Context<'_>, value: &Value, expression: crate::runtime::Lazy<'_>) -> Result<Value> {
    let value = match value {
        Value::Object(members) => {
            let members: Result<Object> =
                members.iter().map(|(key, child)| Ok((key.clone(), walk_value(ctx, child, expression)?))).collect();
            Value::from(members?)
        }
        Value::Array(items) => {
            let items: Result<Vec<Value>> = items.iter().map(|child| walk_value(ctx, child, expression)).collect();
            Value::from(items?)
        }
        scalar => scalar.clone(),
    };
    let value = ctx.evaluate_for(&value, Some(expression))?;
    check_depth(&value)?;
    Ok(value)
}

fn prune(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let options = args.get(1);
    let empty = match &*option_name(options) {
        "null" => false,
        "" if options.is_null() => false,
        "empty" => true,
        _ => {
            return Err(Error::new(format!("option de prune inconnue : {} (attendu : null, empty)", options.repr())));
        }
    };
    Ok(prune_value(args.get(0), empty))
}

fn prune_value(value: &Value, drop_empty: bool) -> Value {
    let keep = |value: &Value| match value {
        Value::Null => false,
        Value::String(text) => !(drop_empty && text.is_empty()),
        Value::Array(items) => !(drop_empty && items.is_empty()),
        Value::Object(members) => !(drop_empty && members.is_empty()),
        _ => true,
    };
    match value {
        Value::Object(members) => {
            let pruned = members.iter().map(|(key, child)| (key.clone(), prune_value(child, drop_empty)));
            Value::from(pruned.filter(|(_, child)| keep(child)).collect::<Object>())
        }
        Value::Array(items) => Value::array(items.iter().map(|child| prune_value(child, drop_empty)).filter(keep)),
        scalar => scalar.clone(),
    }
}

/// Enfant désigné par une étape de chemin, `null` s'il n'existe pas.
pub(super) fn child(target: &Value, step: &str) -> Value {
    match target {
        Value::Object(members) => members.get(step).cloned().unwrap_or_default(),
        Value::Array(items) => position(step, items.len()).map(|p| items[p].clone()).unwrap_or_default(),
        _ => Value::Null,
    }
}

fn position(step: &str, length: usize) -> Option<usize> {
    if !all_digits(step.strip_prefix('-').unwrap_or(step)) {
        return None;
    }
    element_position(parse_int(step)?.clamp_i64(), length)
}

fn setpath(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let mut result = args.get(0).clone();
    if !result.is_container() {
        return Ok(Value::Null);
    }
    let path = args.get(1).to_text();
    let separator = separator(args.get(3))?;
    assign(&mut result, &steps(&path, &separator)?, 0, args.get(2))?;
    check_depth(&result)?;
    Ok(result)
}

fn assign(target: &mut Value, steps: &[&str], at: usize, value: &Value) -> Result<()> {
    let step = steps[at];
    let slot = match target {
        Value::Object(members) => Arc::make_mut(members).entry(Arc::from(step)).or_default(),
        Value::Array(items) => match position(step, items.len()) {
            Some(position) => &mut Arc::make_mut(items)[position],
            None => {
                return Err(Error::new(format!(
                    "indice hors bornes ou non numérique dans un tableau : {}",
                    str_repr(step)
                )));
            }
        },
        occupied => {
            return Err(Error::new(format!(
                "conflit de chemin à {} : une valeur ({}) occupe déjà ce niveau",
                str_repr(&steps[..at].join(".")),
                occupied.repr()
            )));
        }
    };
    if at + 1 == steps.len() {
        *slot = value.clone();
        return Ok(());
    }
    if slot.is_null() {
        *slot = Value::from(Object::new());
    }
    assign(slot, steps, at + 1, value)
}

fn unsetpath(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let mut result = args.get(0).clone();
    if !result.is_container() {
        return Ok(Value::Null);
    }
    let path = args.get(1).to_text();
    let separator = separator(args.get(2))?;
    unset(&mut result, &path.split(&*separator).collect::<Vec<_>>());
    Ok(result)
}

/// Retire la valeur au bout d'un chemin ; un chemin absent ne change rien.
fn unset(target: &mut Value, steps: &[&str]) {
    let Some((step, rest)) = steps.split_first() else { return };
    match target {
        Value::Object(members) if members.contains_key(*step) => {
            let members = Arc::make_mut(members);
            if rest.is_empty() {
                members.shift_remove(*step);
            } else if let Some(child) = members.get_mut(*step) {
                unset(child, rest);
            }
        }
        Value::Array(items) => {
            if let Some(position) = position(step, items.len()) {
                let items = Arc::make_mut(items);
                if rest.is_empty() {
                    items.remove(position);
                } else {
                    unset(&mut items[position], rest);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("flattenobject(token, separator)", flattenobject).describe(
            "Aplatit un objet en clés pointées (a.b.c), tableaux indexés par leur position",
            "Flattens an object into dotted keys (a.b.c), arrays indexed by their position",
        ),
        FunctionInfo::new("prune(token, options)", prune).describe(
            "Retire récursivement les null d'une structure, et le vide avec l'option empty",
            "Recursively removes the nulls of a structure, and the empties with the empty option",
        ),
        FunctionInfo::new("setpath(token, path, value, separator)", setpath).describe(
            "Copie de l'objet avec une valeur posée au bout d'un chemin pointé (niveaux créés au besoin)",
            "Copy of the object with a value placed at the end of a dotted path (levels created as needed)",
        ),
        FunctionInfo::new("unflatten(token, separator, arrays)", unflatten).describe(
            "Reconstruit un objet imbriqué depuis des clés pointées (arrays à true pour les indices)",
            "Rebuilds a nested object from dotted keys (arrays true for the indices)",
        ),
        FunctionInfo::new("unsetpath(token, path, separator)", unsetpath).describe(
            "Copie de l'objet privée du chemin pointé (sans erreur s'il est absent)",
            "Copy of the object without the dotted path (no error when it is absent)",
        ),
        FunctionInfo::new("walk(token, expression)", walk)
            .describe(
                "Applique une expression à chaque nœud d'une structure, des feuilles vers la racine",
                "Applies an expression to every node of a structure, from the leaves to the root",
            )
            .lazy_args(&[1]),
    ]
}
