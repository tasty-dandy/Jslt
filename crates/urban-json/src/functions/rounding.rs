//! Arrondis commerciaux, faits sur l'écriture décimale du nombre.

use super::decimal::{Decimal, Half};
use super::prelude::*;

/// Un négatif arrondi à zéro reste `-0.0`, comme le veut la norme des flottants.
fn signed(rounded: Decimal, number: &Value) -> Result<Value> {
    Ok(Value::Float(rounded.to_f64().copysign(to_f64(number)?)))
}

fn roundhalfup(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let places = to_i64(args.get(1))?;
    on_number(args.get(0), |number| signed(Decimal::written(number)?.round(places, Half::Up), number))
}

fn roundto(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_number(args.get(0), |number| {
        let step = args.get(1);
        if step.is_null() {
            return Err(Error::new("roundto attend un pas d'arrondi (roundto($.n, 0.05))"));
        }
        let size = Decimal::written(&to_number(step)?)?;
        if size.is_zero() || size.is_negative() {
            return Err(Error::new(format!("le pas d'arrondi doit être strictement positif, reçu : {}", step.repr())));
        }
        signed(Decimal::written(number)?.round_to_multiple(&size), number)
    })
}

fn toprecision(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_number(args.get(0), |number| {
        if args.get(1).is_null() {
            return Err(Error::new("toprecision attend un nombre de chiffres significatifs"));
        }
        let count = to_int(args.get(1))?;
        if count < crate::int::Int::from(1) {
            return Err(Error::new(format!(
                "le nombre de chiffres significatifs doit valoir au moins 1, reçu : {count}"
            )));
        }
        Ok(Value::Float(Decimal::written(number)?.round_significant(count.clamp_i64(), Half::Up).to_f64()))
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("roundhalfup(token, digits)", roundhalfup).describe(
            "Arrondi commercial : les demis s'éloignent de zéro (0.125 -> 0.13), à l'entier ou à digits décimales",
            "Commercial rounding: halves go away from zero (0.125 -> 0.13), to the integer or to digits decimals",
        ),
        FunctionInfo::new("roundto(token, step)", roundto).describe(
            "Arrondi au multiple le plus proche (roundto(2.34, 0.05) -> 2.35), demi en s'éloignant de zéro",
            "Rounds to the nearest multiple (roundto(2.34, 0.05) -> 2.35), halves away from zero",
        ),
        FunctionInfo::new("toprecision(token, digits)", toprecision).describe(
            "Arrondi à un nombre de chiffres significatifs (toprecision(1234.5, 3) -> 1230)",
            "Rounds to a number of significant digits (toprecision(1234.5, 3) -> 1230)",
        ),
    ]
}
