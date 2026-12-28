//! Fonctions de tableau.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::prelude::*;
use crate::operators::equal;

fn limit(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let end = match args.get(1) {
            Value::Null => items.len(),
            maximum => clamp_position(to_i64(maximum)?, items.len()),
        };
        Ok(Value::from(items[..end].to_vec()))
    })
}

fn union(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::from(args.get(0).as_array().map(|items| flat(items, 1)).unwrap_or_default()))
}

fn select(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(args.path(1)?.map(|path| first(&path, args.get(0))).unwrap_or_default())
}

fn selectmany(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let path = args.path(1)?.filter(|_| !args.get(0).is_null());
    Ok(Value::from(path.map(|path| path.select(args.get(0))).unwrap_or_default()))
}

fn any(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(args.get(0).as_array().is_some_and(|items| !items.is_empty())))
}

fn contains(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    for item in args.get(0).as_array().into_iter().flat_map(|items| items.iter()) {
        if equal(item, args.get(1))? {
            return Ok(Value::Bool(true));
        }
    }
    Ok(Value::Bool(false))
}

fn selectany(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let path = args.path(1)?.filter(|_| !args.get(0).is_null());
    Ok(Value::Bool(path.is_some_and(|path| !path.select(args.get(0)).is_empty())))
}

fn skip(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let start = clamp_position(to_i64(args.get(1))?.max(0), items.len());
        Ok(Value::from(items[start..].to_vec()))
    })
}

fn flatten(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let depth = args.get(1);
        let levels = if depth.is_null() { i64::MAX } else { to_i64(depth)? };
        if levels < 0 {
            return Err(Error::new(format!("profondeur négative interdite pour flatten : {}", depth.repr())));
        }
        Ok(Value::from(flat(items, levels)))
    })
}

fn flat(items: &[Value], levels: i64) -> Vec<Value> {
    let mut result = Vec::new();
    for item in items {
        match item {
            Value::Array(inner) if levels > 0 => result.extend(flat(inner, levels - 1)),
            _ => result.push(item.clone()),
        }
    }
    result
}

fn zip(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let (Value::Array(left), Value::Array(right)) = (args.get(0), args.get(1)) else { return Ok(Value::Null) };
    Ok(Value::array(left.iter().zip(right.iter()).map(|(a, b)| vec![a.clone(), b.clone()])))
}

fn unzip(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let rows: Result<Vec<&Arc<Vec<Value>>>> = items
            .iter()
            .map(|row| {
                row.as_array()
                    .ok_or_else(|| Error::new(format!("unzip attend un tableau de tableaux, reçu : {}", row.repr())))
            })
            .collect();
        let rows = rows?;
        let width = rows.iter().map(|row| row.len()).min().unwrap_or(0);
        Ok(Value::array((0..width).map(|index| rows.iter().map(|row| row[index].clone()).collect::<Vec<_>>())))
    })
}

fn chunk(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let width = width(args.get(1), "chunk")?;
    on_array(args.get(0), |items| Ok(Value::array(items.chunks(width).map(<[Value]>::to_vec))))
}

fn window(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let width = width(args.get(1), "window")?;
    on_array(args.get(0), |items| Ok(Value::array(items.windows(width).map(<[Value]>::to_vec))))
}

fn width(size: &Value, name: &str) -> Result<usize> {
    match usize::try_from(to_i64(size)?) {
        Ok(width) if width > 0 => Ok(width),
        _ => Err(Error::new(format!("taille de tranche invalide pour {name} : {} (attendu : > 0)", size.repr()))),
    }
}

fn partition(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let (mut kept, mut dropped) = (Vec::new(), Vec::new());
        for item in items.iter() {
            let side = if to_bool(&ctx.evaluate_for(item, args.lazy(1))?) { &mut kept } else { &mut dropped };
            side.push(item.clone());
        }
        Ok(Value::object([("true", kept), ("false", dropped)]))
    })
}

fn distinctby(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut seen = BTreeSet::new();
        let mut result = Vec::new();
        for item in items.iter() {
            if seen.insert(Ordered(ctx.evaluate_for(item, args.lazy(1))?)) {
                result.push(item.clone());
            }
        }
        Ok(Value::from(result))
    })
}

fn intersect(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    set_operation(args, true)
}

fn difference(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    set_operation(args, false)
}

fn set_operation(args: &Args<'_>, keep: bool) -> Result<Value> {
    let (Value::Array(left), Value::Array(right)) = (args.get(0), args.get(1)) else { return Ok(Value::Null) };
    let other: BTreeSet<Ordered> = right.iter().cloned().map(Ordered).collect();
    let mut seen = BTreeSet::new();
    let kept = left.iter().filter(|item| {
        let marker = Ordered((*item).clone());
        other.contains(&marker) == keep && seen.insert(marker)
    });
    Ok(Value::array(kept.cloned()))
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("any(source)", any)
            .describe(
                "Vrai si la source est un tableau non vide (avec un prédicat, c'est some)",
                "True when the source is a non-empty array (with a predicate, that is some)",
            )
            .returns("bool"),
        FunctionInfo::new("chunk(source, size = 0)", chunk).describe(
            "Découpe un tableau en tranches consécutives de size éléments",
            "Cuts an array into consecutive slices of size elements",
        ),
        FunctionInfo::new("contains(source, to_match)", contains)
            .describe(
                "Vrai si le tableau contient un élément égal à la valeur",
                "True when the array holds an element equal to the value",
            )
            .returns("bool"),
        FunctionInfo::new("difference(left, right)", difference).describe(
            "Éléments du tableau de gauche absents du tableau de droite, dédupliqués",
            "Elements of the left array absent from the right one, deduplicated",
        ),
        FunctionInfo::new("distinctby(source, key)", distinctby)
            .describe(
                "Déduplique un tableau sur une clef calculée par élément, en gardant le premier",
                "Deduplicates an array on a key computed per element, keeping the first",
            )
            .lazy_args(&[1]),
        FunctionInfo::new("flatten(source, depth)", flatten).describe(
            "Aplatit un tableau de tableaux, à fond par défaut ou sur depth niveaux",
            "Flattens an array of arrays, all the way down by default or over depth levels",
        ),
        FunctionInfo::new("intersect(left, right)", intersect).describe(
            "Éléments du tableau de gauche présents aussi à droite, dédupliqués",
            "Elements of the left array also present on the right, deduplicated",
        ),
        FunctionInfo::new("limit(source, max_items: int = 0)", limit)
            .describe("Les max_items premiers éléments d'un tableau", "The first max_items elements of an array"),
        FunctionInfo::new("partition(source, predicate)", partition)
            .describe(
                "Sépare un tableau en { true, false } selon un prédicat évalué par élément",
                "Splits an array into { true, false } according to a predicate evaluated per element",
            )
            .lazy_args(&[1]),
        FunctionInfo::new("select(source, path)", select)
            .describe(
                "Première valeur sélectionnée par un chemin JSONPath dans la source, ou null",
                "First value selected by a JSONPath path in the source, or null",
            )
            .path_args(&[1]),
        FunctionInfo::new("selectany(source, path)", selectany)
            .describe(
                "Vrai si le chemin JSONPath sélectionne au moins une valeur dans la source",
                "True when the JSONPath path selects at least one value in the source",
            )
            .returns("bool")
            .path_args(&[1]),
        FunctionInfo::new("selectmany(source, path)", selectmany)
            .describe(
                "Toutes les valeurs sélectionnées par un chemin JSONPath dans la source",
                "All the values selected by a JSONPath path in the source",
            )
            .returns("list")
            .path_args(&[1]),
        FunctionInfo::new("skip(source, count = 0)", skip).describe(
            "Ignore les n premiers éléments d'un tableau (complément de limit)",
            "Drops the first n elements of an array (the complement of limit)",
        ),
        FunctionInfo::new("union(source)", union)
            .describe("Aplatit d'un niveau un tableau de tableaux", "Flattens an array of arrays by one level")
            .returns("list"),
        FunctionInfo::new("unzip(source)", unzip).describe(
            "Inverse de zip : d'un tableau de rangées, rend un tableau par position",
            "Converse of zip: from an array of rows, returns one array per position",
        ),
        FunctionInfo::new("window(source, size = 0)", window).describe(
            "Fenêtres glissantes de size éléments consécutifs (vide si le tableau est plus court)",
            "Sliding windows of size consecutive elements (empty when the array is shorter)",
        ),
        FunctionInfo::new("zip(left, right)", zip).describe(
            "Apparie deux tableaux élément par élément, en s'arrêtant au plus court",
            "Pairs two arrays element by element, stopping at the shorter one",
        ),
    ]
}
