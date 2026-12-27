//! Suites et modifications par position. L'original n'est jamais modifié.

use num_integer::Integer;
use num_traits::{ToPrimitive, Zero};

use super::prelude::*;
use crate::int::Int;

/// Longueur maximale d'une série.
const MAX_RANGE: i64 = 1_000_000;

fn range(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let integer = |value: &Value| to_int(value).map(|int| int.to_big());
    let (start, end) = (args.get(0), args.get(1));
    let (first, last) = if end.is_null() { (0.into(), integer(start)?) } else { (integer(start)?, integer(end)?) };
    let step = if args.get(2).is_null() { 1.into() } else { integer(args.get(2))? };
    if step.is_zero() {
        return Err(Error::new("range : le pas ne peut pas être nul"));
    }
    // Quotient arrondi vers le haut : le dernier pas peut être incomplet.
    let length = Integer::div_ceil(&(last - &first), &step);
    if length > MAX_RANGE.into() {
        return Err(Error::new(format!("range : série trop grande ({length} éléments, maximum {MAX_RANGE})")));
    }
    let length = length.to_i64().unwrap_or(0);
    Ok(Value::array((0..length).map(|index| Value::Int(Int::from_big(&first + &step * index)))))
}

fn slice(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let start = clamp_position(to_i64(args.get(1))?, items.len());
        let end = match args.get(2) {
            Value::Null => items.len(),
            end => clamp_position(to_i64(end)?, items.len()),
        };
        Ok(Value::from(items.get(start..end).unwrap_or_default().to_vec()))
    })
}

fn append(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| Ok(Value::array(items.iter().chain([args.get(1)]).cloned())))
}

fn insert(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut result = items.to_vec();
        result.insert(clamp_position(to_i64(args.get(1))?, items.len()), args.get(2).clone());
        Ok(Value::from(result))
    })
}

fn removeat(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut result = items.to_vec();
        if let Some(position) = element_position(to_i64(args.get(1))?, items.len()) {
            result.remove(position);
        }
        Ok(Value::from(result))
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("append(source, value)", append).describe(
            "Copie du tableau avec une valeur ajoutée à la fin",
            "Copy of the array with a value added at the end",
        ),
        FunctionInfo::new("insert(source, index = 0, value)", insert).describe(
            "Copie du tableau avec une valeur insérée à l'indice donné (négatif depuis la fin)",
            "Copy of the array with a value inserted at the given index (negative from the end)",
        ),
        FunctionInfo::new("range(start, end, step)", range).describe(
            "Série d'entiers : range(fin), range(début, fin) ou range(début, fin, pas) ; la fin est exclue",
            "A series of integers: range(end), range(start, end) or range(start, end, step); the end is excluded",
        ),
        FunctionInfo::new("removeat(source, index = 0)", removeat).describe(
            "Copie du tableau privée de l'élément à l'indice donné (négatif depuis la fin)",
            "Copy of the array without the element at the given index (negative from the end)",
        ),
        FunctionInfo::new("slice(source, start = 0, end)", slice).describe(
            "Tranche d'un tableau de start à end exclu (indices négatifs depuis la fin)",
            "Slice of an array from start to end excluded (negative indices from the end)",
        ),
    ]
}
