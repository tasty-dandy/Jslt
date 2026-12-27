//! Tri et ordre d'un tableau.

use std::cmp::Ordering;

use unicode_normalization::char::canonical_combining_class;

use super::prelude::*;

fn sort(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut rows = Vec::with_capacity(items.len());
        match args.get(2) {
            Value::Array(directions) => {
                let directions = directions.iter().map(|flag| {
                    flag.as_bool().ok_or_else(|| {
                        Error::new(format!("sort attend des booléens comme sens de tri, reçu : {}", flag.repr()))
                    })
                });
                let directions: Vec<bool> = directions.collect::<Result<_>>()?;
                for item in items.iter() {
                    let parts = match ctx.evaluate_for(item, args.lazy(1))? {
                        Value::Array(parts) => parts,
                        other => {
                            return Err(Error::new(format!(
                                "sort avec un sens par clef attend une clef en tableau, reçue : {}",
                                other.repr()
                            )));
                        }
                    };
                    if directions.len() > parts.len() {
                        return Err(Error::new(format!(
                            "sort : {} sens de tri pour {} clef(s)",
                            directions.len(),
                            parts.len()
                        )));
                    }
                    rows.push((parts, item.clone()));
                }
                rows.sort_by(|a, b| compare_parts(&a.0, &b.0, &directions));
                Ok(Value::array(rows.into_iter().map(|(_, item)| item)))
            }
            descending @ (Value::Null | Value::Bool(_)) => {
                let mut rows = Vec::with_capacity(items.len());
                for item in items.iter() {
                    rows.push((ctx.evaluate_for(item, args.lazy(1))?, item.clone()));
                }
                // Tri stable dans les deux sens : à clé égale, l'ordre d'origine reste.
                if matches!(descending, Value::Bool(true)) {
                    rows.sort_by(|a, b| compare(&b.0, &a.0));
                } else {
                    rows.sort_by(|a, b| compare(&a.0, &b.0));
                }
                Ok(Value::array(rows.into_iter().map(|(_, item)| item)))
            }
            other => Err(Error::new(format!("descending attend un booléen, reçu : {}", other.repr()))),
        }
    })
}

fn compare_parts(left: &[Value], right: &[Value], descending: &[bool]) -> Ordering {
    let direct = |order: Ordering, index: usize| {
        if descending.get(index).copied().unwrap_or(false) { order.reverse() } else { order }
    };
    for (index, (a, b)) in left.iter().zip(right).enumerate() {
        let order = compare(a, b);
        if order.is_ne() {
            return direct(order, index);
        }
    }
    direct(left.len().cmp(&right.len()), left.len().min(right.len()))
}

fn reverse(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(match args.get(0) {
        Value::String(text) => Value::from(graphemes(text).into_iter().rev().collect::<String>()),
        Value::Array(items) => Value::array(items.iter().rev().cloned()),
        _ => Value::Null,
    })
}

/// Caractères d'un texte, chacun avec les signes combinants qui le suivent.
pub(super) fn graphemes(text: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = text
        .char_indices()
        .filter(|(at, c)| *at == 0 || canonical_combining_class(*c) == 0)
        .map(|(at, _)| at)
        .collect();
    starts.push(text.len());
    starts.windows(2).map(|bounds| &text[bounds[0]..bounds[1]]).collect()
}

fn first_item(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(args.get(0).as_array().and_then(|items| items.first().cloned()).unwrap_or_default())
}

fn last(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(args.get(0).as_array().and_then(|items| items.last().cloned()).unwrap_or_default())
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("first(source)", first_item).describe("Premier élément d'un tableau, ou null s'il est vide", "First element of an array, or null when it is empty"),
        FunctionInfo::new("last(source)", last).describe("Dernier élément d'un tableau, ou null s'il est vide", "Last element of an array, or null when it is empty"),
        FunctionInfo::new("reverse(source)", reverse).describe("Inverse l'ordre d'un tableau ou d'un texte, sans modifier la source", "Reverses the order of an array or of a text, without modifying the source"),
        FunctionInfo::new("sort(source, key, descending)", sort).describe("Trie un tableau : sur les éléments, ou sur une clef calculée par élément, du plus petit au plus grand (descending à true, ou un sens par clef, pour l'inverse)", "Sorts an array: on the elements, or on a key computed per element, smallest first (descending true, or one direction per key, for the reverse)").lazy_args(&[1]),
    ]
}
