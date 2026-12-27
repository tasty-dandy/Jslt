//! Agrégats d'un tableau de nombres.
//!
//! Un élément non numérique **lève** au lieu d'être ignoré : un agrégat qui
//! saute les intrus rend un résultat plausible et faux.

use std::collections::BTreeMap;

use super::prelude::*;
use crate::operators::{divide, float, multiply, subtract, sum as add};

/// Nombres d'un tableau, `None` pour `null`.
pub(super) fn numbers_of<'v>(token: &'v Value, name: &str) -> Result<Option<&'v [Value]>> {
    let items = match token {
        Value::Null => return Ok(None),
        Value::Array(items) => items,
        other => return Err(Error::new(format!("{name} attend un tableau, reçu : {}", other.repr()))),
    };
    match items.iter().find(|item| !item.is_number()) {
        Some(intruder) => {
            Err(Error::new(format!("{name} attend des entiers ou des flottants, reçu : {}", intruder.repr())))
        }
        None => Ok(Some(items)),
    }
}

/// Somme exacte sur les entiers, compensée (Neumaier) dès qu'un flottant paraît :
/// dix fois `0.1` font `1.0`.
pub(super) fn total(values: &[Value]) -> Result<Value> {
    let mut sum = Value::from(0i64);
    let mut compensation = 0.0;
    for value in values {
        sum = match (&sum, value) {
            (Value::Float(sum), Value::Float(value)) => {
                let next = sum + value;
                compensation += if sum.abs() >= value.abs() { (sum - next) + value } else { (value - next) + sum };
                Value::Float(next)
            }
            (sum, value) => add(sum, value)?,
        };
    }
    Ok(match sum {
        Value::Float(sum) if compensation != 0.0 && compensation.is_finite() => Value::Float(sum + compensation),
        sum => sum,
    })
}

/// Moyenne d'une liste non vide.
pub(super) fn mean(values: &[Value]) -> Result<Value> {
    divide(&total(values)?, &Value::from(values.len())).map(Value::Float)
}

fn sorted(values: &[Value]) -> Vec<Value> {
    let mut ordered = values.to_vec();
    ordered.sort_by(compare);
    ordered
}

fn count(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::from(match args.get(0) {
        Value::Null => 0,
        Value::Array(items) => items.len(),
        Value::Object(members) => members.len(),
        Value::String(text) => text.chars().count(),
        // Un scalaire compte pour une valeur ; 0 laisserait croire à une absence.
        _ => 1,
    }))
}

fn avg(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    match numbers_of(args.get(0), "avg")? {
        None | Some([]) => Ok(Value::Null),
        Some(values) => mean(values),
    }
}

fn median(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let ordered = match numbers_of(args.get(0), "median")? {
        None | Some([]) => return Ok(Value::Null),
        Some(values) => sorted(values),
    };
    let middle = ordered.len() / 2;
    if ordered.len() % 2 == 1 {
        return Ok(ordered[middle].clone());
    }
    divide(&add(&ordered[middle - 1], &ordered[middle])?, &Value::from(2i64)).map(Value::Float)
}

fn product(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    match numbers_of(args.get(0), "product")? {
        None => Ok(Value::Null),
        Some(values) => values.iter().try_fold(Value::from(1i64), |product, value| multiply(&product, value)),
    }
}

fn variance_of(values: Option<&[Value]>, sample: bool) -> Result<Option<f64>> {
    let Some(values) = values else { return Ok(None) };
    // Variance d'échantillon d'une seule valeur : la question n'a pas de réponse.
    let divisor = if sample { values.len().saturating_sub(1) } else { values.len() };
    if divisor == 0 {
        return Ok(None);
    }
    let mean = mean(values)?;
    let squares: Result<Vec<Value>> = values
        .iter()
        .map(|value| {
            let gap = float(&subtract(value, &mean)?)?;
            Ok(Value::Float(gap * gap))
        })
        .collect();
    let variance = divide(&total(&squares?)?, &Value::from(divisor))?;
    if variance.is_infinite() {
        return Err(Error::overflow("variance too large to represent"));
    }
    Ok(Some(variance))
}

fn variance(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    variance_of(numbers_of(args.get(0), "variance")?, to_bool(args.get(1))).map(Value::from)
}

fn stddev(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let variance = variance_of(numbers_of(args.get(0), "stddev")?, to_bool(args.get(1)))?;
    Ok(Value::from(variance.map(f64::sqrt)))
}

/// Centile par interpolation linéaire entre les deux rangs encadrants : il en
/// existe neuf définitions, celle-ci fait coïncider `percentile(v, 50)` et `median`.
fn percentile(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let p = args.get(1);
    let position = if p.is_number() { to_f64(p)? } else { f64::NAN };
    if !(0.0..=100.0).contains(&position) {
        return Err(Error::new(format!("centile attendu entre 0 et 100, reçu : {}", p.repr())));
    }
    let ordered = match numbers_of(args.get(0), "percentile")? {
        None | Some([]) => return Ok(Value::Null),
        Some(values) => sorted(values),
    };
    let rank = position / 100.0 * (ordered.len() - 1) as f64;
    let (low, high) = (rank.floor(), rank.ceil());
    let (below, above) = (&ordered[low as usize], &ordered[high as usize]);
    if low == high {
        return Ok(below.clone());
    }
    add(below, &multiply(&subtract(above, below)?, &Value::Float(rank - low))?)
}

/// Valeur la plus fréquente, de n'importe quel type ; la première apparue gagne.
fn mode(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let mut counts: BTreeMap<Ordered, (usize, usize)> = BTreeMap::new();
        for (index, item) in items.iter().enumerate() {
            counts.entry(Ordered(item.clone())).or_insert((0, index)).0 += 1;
        }
        let best = counts.values().max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        Ok(best.map(|(_, index)| items[*index].clone()).unwrap_or_default())
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("avg(token)", avg).describe(
            "Moyenne des nombres d'un tableau (null pour un tableau vide)",
            "Mean of the numbers in an array (null for an empty array)",
        ),
        FunctionInfo::new("count(token)", count)
            .describe(
                "Nombre d'éléments : éléments d'un tableau, clés d'un objet, caractères d'un texte, 0 pour null",
                "Number of items: elements of an array, keys of an object, characters of a text, 0 for null",
            )
            .returns("int"),
        FunctionInfo::new("median(token)", median).describe(
            "Valeur médiane des nombres d'un tableau (null pour un tableau vide)",
            "Median value of the numbers in an array (null for an empty array)",
        ),
        FunctionInfo::new("mode(token)", mode).describe(
            "Valeur la plus fréquente d'un tableau (la première apparue en cas d'égalité)",
            "Most frequent value of an array (the first one seen in case of a tie)",
        ),
        FunctionInfo::new("percentile(token, p)", percentile).describe(
            "Centile p (0 à 100) des nombres d'un tableau, par interpolation linéaire",
            "Percentile p (0 to 100) of the numbers in an array, by linear interpolation",
        ),
        FunctionInfo::new("product(token)", product).describe(
            "Produit des nombres d'un tableau (1 pour un tableau vide)",
            "Product of the numbers in an array (1 for an empty array)",
        ),
        FunctionInfo::new("stddev(token, sample)", stddev).describe(
            "Écart-type des nombres d'un tableau : de population par défaut, d'échantillon si sample vaut true",
            "Standard deviation of the numbers in an array: of population by default, of sample when sample is true",
        ),
        FunctionInfo::new("variance(token, sample)", variance).describe(
            "Variance des nombres d'un tableau : de population par défaut, d'échantillon si sample vaut true",
            "Variance of the numbers in an array: of population by default, of sample when sample is true",
        ),
    ]
}
