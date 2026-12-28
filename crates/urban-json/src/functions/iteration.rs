//! Fonctions qui évaluent une expression par élément.

use std::cmp::Ordering;

use super::prelude::*;
use crate::operators::sum as add;

fn map(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mapped: Result<Vec<Value>> = items.iter().map(|item| ctx.evaluate_for(item, args.lazy(1))).collect();
        mapped.map(Value::from)
    })
}

fn filter(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut kept = Vec::new();
        for item in items.iter() {
            if to_bool(&ctx.evaluate_for(item, args.lazy(1))?) {
                kept.push(item.clone());
            }
        }
        Ok(Value::from(kept))
    })
}

/// Rang du premier élément dont le prédicat vaut `wanted`.
fn position(ctx: &mut Context<'_>, args: &Args<'_>, items: &[Value], wanted: bool) -> Result<Option<usize>> {
    for (index, item) in items.iter().enumerate() {
        if to_bool(&ctx.evaluate_for(item, args.lazy(1))?) == wanted {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

fn find(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        Ok(position(ctx, args, items, true)?.map(|index| items[index].clone()).unwrap_or_default())
    })
}

fn findindex(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| Ok(position(ctx, args, items, true)?.map_or(Value::from(-1i64), Value::from)))
}

fn every(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| Ok(Value::Bool(position(ctx, args, items, false)?.is_none())))
}

fn some(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| Ok(Value::Bool(position(ctx, args, items, true)?.is_some())))
}

fn reduce(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        // Sans valeur initiale, le premier élément en tient lieu.
        let (mut accumulator, start) = match args.get(2) {
            Value::Null => match items.first() {
                None | Some(Value::Null) => return Ok(Value::Null),
                Some(first) => (first.clone(), 1),
            },
            initial => (initial.clone(), 0),
        };
        for (index, item) in items.iter().enumerate().skip(start) {
            let state = Value::object([("acc", accumulator), ("value", item.clone()), ("index", Value::from(index))]);
            accumulator = ctx.evaluate_for(&state, args.lazy(1))?;
            check_depth(&accumulator)?;
        }
        Ok(accumulator)
    })
}

fn extremum(ctx: &mut Context<'_>, args: &Args<'_>, wanted: Ordering) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut best: Option<(Value, &Value)> = None;
        for item in items.iter() {
            let key = ctx.evaluate_for(item, args.lazy(1))?;
            if best.as_ref().is_none_or(|(current, _)| compare(&key, current) == wanted) {
                best = Some((key, item));
            }
        }
        Ok(best.map(|(_, item)| item.clone()).unwrap_or_default())
    })
}

fn minby(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    extremum(ctx, args, Ordering::Less)
}

fn maxby(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    extremum(ctx, args, Ordering::Greater)
}

fn cumsum(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut total = Value::from(0i64);
        let mut running = Vec::with_capacity(items.len());
        for item in items.iter() {
            if !item.is_number() {
                return Err(Error::new(format!("cumsum attend des nombres, reçu : {}", item.repr())));
            }
            total = add(&total, item)?;
            running.push(total.clone());
        }
        Ok(Value::from(running))
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("cumsum(source)", cumsum).describe("Totaux courants d'un tableau de nombres ([1,2,3] -> [1,3,6])", "Running totals of an array of numbers ([1,2,3] -> [1,3,6])"),
        FunctionInfo::new("every(source, predicate)", every).describe("Vrai si le prédicat est vrai pour tous les éléments (vrai pour un tableau vide)", "True when the predicate holds for every element (true for an empty array)").lazy_args(&[1]),
        FunctionInfo::new("filter(source, predicate)", filter).describe("Garde les éléments d'un tableau pour lesquels le prédicat est vrai", "Keeps the elements of an array for which the predicate is true").lazy_args(&[1]),
        FunctionInfo::new("find(source, predicate)", find).describe("Premier élément d'un tableau pour lequel le prédicat est vrai, sinon null", "First element of an array for which the predicate is true, otherwise null").lazy_args(&[1]),
        FunctionInfo::new("findindex(source, predicate)", findindex).describe("Position du premier élément qui satisfait le prédicat, -1 si aucun", "Position of the first element satisfying the predicate, -1 when there is none").lazy_args(&[1]),
        FunctionInfo::new("map(source, expression)", map).describe("Applique une expression à chaque élément d'un tableau et rend les résultats", "Applies an expression to each element of an array and returns the results").lazy_args(&[1]),
        FunctionInfo::new("maxby(source, key)", maxby).describe("Élément d'un tableau dont la clef calculée est la plus grande (null si vide)", "Element of an array whose computed key is the largest (null when empty)").lazy_args(&[1]),
        FunctionInfo::new("minby(source, key)", minby).describe("Élément d'un tableau dont la clef calculée est la plus petite (null si vide)", "Element of an array whose computed key is the smallest (null when empty)").lazy_args(&[1]),
        FunctionInfo::new("reduce(source, expression, initial)", reduce).describe("Replie un tableau en une seule valeur ; l'expression voit { acc, value, index } et rend le nouvel accumulateur", "Folds an array into a single value; the expression sees { acc, value, index } and returns the new accumulator").lazy_args(&[1]),
        FunctionInfo::new("some(source, predicate)", some).describe("Vrai si le prédicat est vrai pour au moins un élément (faux pour un tableau vide)", "True when the predicate holds for at least one element (false for an empty array)").lazy_args(&[1]),
    ]
}
