//! Suites et modifications par position. L'original n'est jamais modifié.

use super::prelude::*;

/// Longueur maximale d'une série.
const MAX_RANGE: i128 = 1_000_000;

fn range(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let (start, end) = (args.get(0), args.get(1));
    let (first, last) = if end.is_null() { (0, to_i64(start)?) } else { (to_i64(start)?, to_i64(end)?) };
    let step = if args.get(2).is_null() { 1 } else { to_i64(args.get(2))? };
    if step == 0 {
        return Err(Error::new("range : le pas ne peut pas être nul"));
    }
    let (first, step) = (i128::from(first), i128::from(step));
    let gap = i128::from(last) - first;
    // Quotient arrondi vers le haut : le dernier pas peut être incomplet.
    let length = if (gap > 0) == (step > 0) { (gap.abs() + step.abs() - 1) / step.abs() } else { 0 };
    if length > MAX_RANGE {
        return Err(Error::new(format!("range : série trop grande ({length} éléments, maximum {MAX_RANGE})")));
    }
    Ok(Value::array((0..length).map(|index| (first + index * step) as i64)))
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
