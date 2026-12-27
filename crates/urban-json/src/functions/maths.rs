//! Fonctions mathématiques. Hors `abs`, `min` et `max` sur un tableau, elles
//! rendent toujours un flottant.

use super::aggregate::numbers_of;
use super::decimal::{Decimal, Half};
use super::prelude::*;
use crate::int::Int;
use crate::operators::{divide, float, multiply};
use crate::pytext::float_to_int;

fn abs(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(match args.get(0) {
        Value::Int(value) => Value::Int(value.abs()),
        Value::Float(value) => Value::Float(value.abs()),
        _ => Value::Null,
    })
}

/// Arrondi dirigé, au besoin à `digits` décimales.
fn directed(args: &Args<'_>, operation: fn(f64) -> f64) -> Result<Value> {
    let whole = |number: &Value| match number {
        Value::Float(value) => float_to_int(operation(*value)).map(Value::Int),
        other => Ok(other.clone()),
    };
    if args.get(1).is_null() {
        return on_number(args.get(0), |number| float(&whole(number)?).map(Value::Float));
    }
    let digits = to_i64(args.get(1))?;
    on_number(args.get(0), |number| {
        if digits > 400 {
            // Plus de décimales qu'un flottant n'en porte : rien à arrondir.
            return float(number).map(Value::Float);
        }
        let factor = if digits >= 0 {
            Value::Int(Int::pow10(digits as u32))
        } else {
            Value::Float(10f64.powi(digits.max(-400) as i32))
        };
        divide(&whole(&multiply(number, &factor)?)?, &factor).map(Value::Float)
    })
}

fn floor(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    directed(args, f64::floor)
}

fn ceil(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    directed(args, f64::ceil)
}

fn truncate(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    directed(args, f64::trunc)
}

/// Arrondi au plus proche ; à mi-chemin, au chiffre pair.
fn round(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    if args.get(1).is_null() {
        return directed(args, f64::round_ties_even);
    }
    let places = to_i64(args.get(1))?;
    on_number(args.get(0), |number| {
        let value = float(number)?;
        if !value.is_finite() {
            return Ok(Value::Float(value));
        }
        let rounded = Decimal::exact(value).round(places, Half::Even).to_f64();
        if rounded.is_infinite() {
            return Err(Error::overflow("rounded value too large to represent"));
        }
        Ok(Value::Float(rounded.copysign(value)))
    })
}

/// Applique une fonction réelle, en distinguant un résultat hors domaine d'un débordement.
fn real(arguments: &[f64], compute: impl FnOnce() -> f64, overflows: bool) -> Result<Value> {
    let result = compute();
    if result.is_nan() && !arguments.iter().any(|a| a.is_nan()) {
        return Err(Error::value("math domain error"));
    }
    if result.is_infinite() && arguments.iter().all(|a| a.is_finite()) {
        return Err(if overflows { Error::overflow("math range error") } else { Error::value("math domain error") });
    }
    Ok(Value::Float(result))
}

fn unary(args: &Args<'_>, function: fn(f64) -> f64, overflows: bool) -> Result<Value> {
    on_number(args.get(0), |number| {
        let value = float(number)?;
        real(&[value], || function(value), overflows)
    })
}

macro_rules! unary {
    ($($name:ident = $function:expr, $overflows:expr;)*) => {
        $(fn $name(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
            unary(args, $function, $overflows)
        })*
    };
}

unary! {
    sqrt = f64::sqrt, false;
    exp = f64::exp, true;
    logarithm = f64::ln, false;
    logarithm10 = f64::log10, false;
    logarithm2 = f64::log2, false;
    sin = f64::sin, false;
    cos = f64::cos, false;
    tan = f64::tan, false;
    asin = f64::asin, false;
    acos = f64::acos, false;
    atan = f64::atan, false;
    sinh = f64::sinh, true;
    cosh = f64::cosh, true;
    tanh = f64::tanh, false;
    asinh = libm::asinh, false;
    acosh = f64::acosh, false;
    atanh = libm::atanh, false;
}

fn atan2(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_number(args.get(0), |left| Ok(Value::Float(float(left)?.atan2(to_f64(args.get(1))?))))
}

fn pow(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_number(args.get(0), |base| {
        let (base, exponent) = (float(base)?, to_f64(args.get(1))?);
        real(&[base, exponent], || base.powf(exponent), base != 0.0)
    })
}

/// Plus petit ou plus grand, de deux nombres ou d'un tableau entier.
fn extreme(args: &Args<'_>, name: &str, wanted: std::cmp::Ordering) -> Result<Value> {
    let better = |a: &Value, b: &Value| a.natural_cmp(b) == Some(wanted);
    let (left, right) = (args.get(0), args.get(1));
    if left.as_array().is_none() {
        return on_number(left, |left| {
            let right = to_number(right)?;
            float(if better(&right, left) { &right } else { left }).map(Value::Float)
        });
    }
    if !right.is_null() {
        return Err(Error::new(format!("{name} sur un tableau n'attend pas de second argument : {}", right.repr())));
    }
    let numbers = numbers_of(left, name)?.unwrap_or_default();
    let best = numbers.iter().reduce(|best, value| if better(value, best) { value } else { best });
    Ok(best.cloned().unwrap_or_default())
}

fn min(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    extreme(args, "min", std::cmp::Ordering::Less)
}

fn max(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    extreme(args, "max", std::cmp::Ordering::Greater)
}

fn pi(_: &mut Context<'_>, _: &Args<'_>) -> Result<Value> {
    Ok(Value::Float(std::f64::consts::PI))
}

fn e(_: &mut Context<'_>, _: &Args<'_>) -> Result<Value> {
    Ok(Value::Float(std::f64::consts::E))
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("abs(token)", abs).describe("Valeur absolue d'un nombre (null si ce n'est pas un nombre)", "Absolute value of a number (null when it is not a number)"),
        FunctionInfo::new("acos(token)", acos).describe("Arc cosinus, en radians", "Arc cosine, in radians"),
        FunctionInfo::new("acosh(token)", acosh).describe("Arc cosinus hyperbolique", "Hyperbolic arc cosine"),
        FunctionInfo::new("asin(token)", asin).describe("Arc sinus, en radians", "Arc sine, in radians"),
        FunctionInfo::new("asinh(token)", asinh).describe("Arc sinus hyperbolique", "Hyperbolic arc sine"),
        FunctionInfo::new("atan(token)", atan).describe("Arc tangente, en radians", "Arc tangent, in radians"),
        FunctionInfo::new("atan2(left, right)", atan2).describe("Angle en radians du point (x = right, y = left) : atan2(y, x)", "Angle in radians of the point (x = right, y = left): atan2(y, x)"),
        FunctionInfo::new("atanh(token)", atanh).describe("Arc tangente hyperbolique", "Hyperbolic arc tangent"),
        FunctionInfo::new("ceil(token, digits)", ceil).describe("Arrondi vers le haut, à l'entier (2.1 -> 3.0) ou à digits décimales", "Rounds up, to the integer (2.1 -> 3.0) or to digits decimals"),
        FunctionInfo::new("cos(token)", cos).describe("Cosinus d'un angle en radians", "Cosine of an angle in radians"),
        FunctionInfo::new("cosh(token)", cosh).describe("Cosinus hyperbolique", "Hyperbolic cosine"),
        FunctionInfo::new("e()", e).describe("Constante e, base du logarithme népérien (2.71828…)", "The constant e, base of the natural logarithm (2.71828…)").returns("float"),
        FunctionInfo::new("exp(token)", exp).describe("Exponentielle : e élevé à la puissance du nombre", "Exponential: e raised to the power of the number"),
        FunctionInfo::new("floor(token, digits)", floor).describe("Arrondi vers le bas, à l'entier (2.7 -> 2.0) ou à digits décimales", "Rounds down, to the integer (2.7 -> 2.0) or to digits decimals"),
        FunctionInfo::new("logarithm(token)", logarithm).describe("Logarithme népérien (base e) d'un nombre", "Natural logarithm (base e) of a number"),
        FunctionInfo::new("logarithm10(token)", logarithm10).describe("Logarithme décimal (base 10) d'un nombre", "Common logarithm (base 10) of a number"),
        FunctionInfo::new("logarithm2(token)", logarithm2).describe("Logarithme binaire (base 2) d'un nombre", "Binary logarithm (base 2) of a number"),
        FunctionInfo::new("max(left, right)", max).describe("Plus grand de deux nombres, ou du tableau donné (décimal pour deux nombres)", "Larger of two numbers, or of the given array (decimal for two numbers)"),
        FunctionInfo::new("min(left, right)", min).describe("Plus petit de deux nombres, ou du tableau donné (décimal pour deux nombres)", "Smaller of two numbers, or of the given array (decimal for two numbers)"),
        FunctionInfo::new("pi()", pi).describe("Constante pi (3.14159…)", "The constant pi (3.14159…)").returns("float"),
        FunctionInfo::new("pow(base, exponent)", pow).describe("Puissance : base élevée à l'exposant, rendue en décimal", "Power: base raised to the exponent, returned as a decimal"),
        FunctionInfo::new("round(token, digits)", round).describe("Arrondi à l'entier le plus proche, demi vers le pair (2.5 -> 2.0, 3.5 -> 4.0), rendu en décimal (arrondi commercial : roundhalfup)", "Rounds to the nearest integer, halves to even (2.5 -> 2.0, 3.5 -> 4.0), returned as a decimal (commercial rounding: roundhalfup)"),
        FunctionInfo::new("sin(token)", sin).describe("Sinus d'un angle en radians", "Sine of an angle in radians"),
        FunctionInfo::new("sinh(token)", sinh).describe("Sinus hyperbolique", "Hyperbolic sine"),
        FunctionInfo::new("sqrt(token)", sqrt).describe("Racine carrée d'un nombre", "Square root of a number"),
        FunctionInfo::new("tan(token)", tan).describe("Tangente d'un angle en radians", "Tangent of an angle in radians"),
        FunctionInfo::new("tanh(token)", tanh).describe("Tangente hyperbolique", "Hyperbolic tangent"),
        FunctionInfo::new("truncate(token, digits)", truncate).describe("Coupe vers zéro (-2.7 -> -2.0), à l'entier ou à digits décimales", "Cuts towards zero (-2.7 -> -2.0), to the integer or to digits decimals"),
    ]
}
