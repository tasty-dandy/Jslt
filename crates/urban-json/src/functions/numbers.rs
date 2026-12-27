//! Lecture, bases et bornes des nombres.

use std::cmp::Ordering;

use super::culture::culture;
use super::prelude::*;
use crate::int::Int;
use crate::operators::float;
use crate::pytext::{is_digit, is_space, parse_float, parse_int, parse_int_radix, strip};

/// Décalage maximal, en bits : au-delà, le nombre n'est plus une donnée.
const MAX_SHIFT: i64 = 1_000_000;

fn parsenumber(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let token = args.get(0);
    let text = match token {
        Value::Null | Value::Int(_) | Value::Float(_) => return Ok(token.clone()),
        Value::String(text) => text,
        other => return Err(Error::new(format!("parsenumber attend un texte, reçu : {}", other.repr()))),
    };
    let rules = culture(args.get(1))?;
    // Devises, unités et lettres sautent ; restent chiffres, signes et séparateurs.
    let numeric: String = text.chars().filter(|c| is_digit(*c) || "+-.,".contains(*c) || is_space(*c)).collect();
    let cleaned =
        strip(&numeric).replace(rules.group, "").replace([' ', '\u{a0}', '\u{202f}'], "").replace(rules.decimal, ".");
    if let Some(value) = parse_int(&cleaned) {
        return Ok(Value::Int(value));
    }
    parse_float(&cleaned)
        .map(Value::Float)
        .ok_or_else(|| Error::new(format!("nombre illisible dans {} (culture {})", token.repr(), args.get(1).repr())))
}

fn order(left: &Value, right: &Value) -> Option<Ordering> {
    left.natural_cmp(right)
}

fn sign(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_number(args.get(0), |number| {
        Ok(Value::from(match order(number, &Value::from(0i64)) {
            Some(Ordering::Greater) => 1i64,
            Some(Ordering::Less) => -1,
            _ => 0,
        }))
    })
}

fn clamp(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let (lower, upper) = (args.get(1), args.get(2));
    if !lower.is_number() || !upper.is_number() {
        return Err(Error::new(format!(
            "clamp attend deux bornes numériques, reçu : {}, {}",
            lower.repr(),
            upper.repr()
        )));
    }
    if order(lower, upper) == Some(Ordering::Greater) {
        return Err(Error::new(format!("bornes inversées pour clamp : {} > {}", lower.repr(), upper.repr())));
    }
    on_number(args.get(0), |number| {
        let raised = if order(lower, number) == Some(Ordering::Greater) { lower } else { number };
        Ok(if order(upper, raised) == Some(Ordering::Less) { upper } else { raised }.clone())
    })
}

/// Entier exact ; `2.5` ou un texte est refusé plutôt que tronqué.
fn whole(value: &Value, name: &str) -> Result<Int> {
    let int = match value {
        Value::Int(int) => Some(int.clone()),
        Value::Float(float) if float.fract() == 0.0 => Int::from_f64(*float),
        _ => None,
    };
    int.ok_or_else(|| Error::new(format!("{name} attend un entier, reçu : {}", value.repr())))
}

fn gcd(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Int(whole(args.get(0), "gcd")?.gcd(&whole(args.get(1), "gcd")?)))
}

fn shift(args: &Args<'_>, name: &str, apply: fn(&Int, u64) -> Int) -> Result<Value> {
    let value = whole(args.get(0), name)?;
    let bits = whole(args.get(1), name)?;
    if bits.is_negative() || (name == "shiftleft" && bits > Int::from(MAX_SHIFT)) {
        return Err(Error::new(format!("{name} : décalage attendu entre 0 et {MAX_SHIFT}, reçu : {bits}")));
    }
    let bits = bits.clamp_i64();
    Ok(Value::Int(apply(&value, bits as u64)))
}

fn shiftleft(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    shift(args, "shiftleft", Int::shl)
}

fn shiftright(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    shift(args, "shiftright", Int::shr)
}

/// Écriture dans une base, complétée de zéros à gauche.
fn digits(token: &Value, radix: u32, width: &Value, name: &str) -> Result<Value> {
    on_number(token, |token| {
        let value = whole(token, name)?;
        let size = if is_present(width) { text_size(whole(width, name)?.clamp_i64())? } else { 0 };
        let sign = if value.is_negative() { "-" } else { "" };
        Ok(Value::from(format!("{sign}{}", pad_left(&value.abs_radix(radix), size, '0'))))
    })
}

fn tohex(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    digits(args.get(0), 16, args.get(1), "tohex")
}

fn tobase(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    digits(args.get(0), base(args.get(1))?, args.get(2), "tobase")
}

fn base(base: &Value) -> Result<u32> {
    let radix = if base.is_number() { to_i64(base)? } else { 0 };
    match u32::try_from(radix) {
        Ok(radix @ 2..=36) => Ok(radix),
        _ => Err(Error::new(format!("base invalide : {} (attendu : de 2 à 36)", base.repr()))),
    }
}

fn read(token: &Value, radix: u32) -> Option<Value> {
    let text = option_name(token);
    let digits = text.trim_start_matches('-');
    // `+` ou un second signe après le `-` ne serait plus un nombre.
    let value = parse_int_radix(digits, radix)?;
    Some(Value::Int(if text.starts_with('-') { value.neg() } else { value }))
}

fn fromhex(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let token = args.get(0);
    if token.is_null() {
        return Ok(Value::Null);
    }
    read(token, 16).ok_or_else(|| Error::new(format!("hexadécimal illisible : {}", token.repr())))
}

fn frombase(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let (token, radix) = (args.get(0), base(args.get(1))?);
    if token.is_null() {
        return Ok(Value::Null);
    }
    read(token, radix).ok_or_else(|| Error::new(format!("illisible en base {radix} : {}", token.repr())))
}

fn log(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let base = args.get(1);
    let radix = if base.is_number() { float(base)? } else { 0.0 };
    if radix <= 0.0 || radix == 1.0 {
        return Err(Error::new(format!("base de logarithme invalide : {} (attendu : > 0 et ≠ 1)", base.repr())));
    }
    on_number(args.get(0), |token| {
        let value = float(token)?;
        if value <= 0.0 {
            return Err(Error::new(format!("logarithme d'une valeur non positive : {}", token.repr())));
        }
        Ok(Value::Float(match radix {
            10.0 => value.log10(),
            2.0 => value.log2(),
            _ => value.ln() / radix.ln(),
        }))
    })
}

fn isfinite(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(match args.get(0) {
        Value::Int(_) => true,
        Value::Float(value) => value.is_finite(),
        _ => false,
    }))
}

fn isnan(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(matches!(args.get(0), Value::Float(value) if value.is_nan())))
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("clamp(token, lower, upper)", clamp).describe(
            "Ramène un nombre dans l'intervalle [lower, upper]",
            "Brings a number back into the [lower, upper] range",
        ),
        FunctionInfo::new("frombase(token, base)", frombase)
            .describe("Lit un entier écrit dans une base de 2 à 36", "Reads an integer written in a base from 2 to 36"),
        FunctionInfo::new("fromhex(token)", fromhex).describe(
            "Lit un entier écrit en hexadécimal (avec ou sans préfixe 0x)",
            "Reads an integer written in hexadecimal (with or without the 0x prefix)",
        ),
        FunctionInfo::new("gcd(left, right)", gcd)
            .describe("Plus grand commun diviseur de deux entiers", "Greatest common divisor of two integers"),
        FunctionInfo::new("isfinite(token)", isfinite)
            .describe(
                "Vrai si la valeur est un nombre fini (ni infini, ni NaN)",
                "True when the value is a finite number (neither infinite nor NaN)",
            )
            .returns("bool"),
        FunctionInfo::new("isnan(token)", isnan)
            .describe(
                "Vrai si la valeur est le résultat indéfini d'un calcul (NaN)",
                "True when the value is the undefined result of a computation (NaN)",
            )
            .returns("bool"),
        FunctionInfo::new("log(token, base)", log)
            .describe("Logarithme d'un nombre dans la base donnée", "Logarithm of a number in the given base"),
        FunctionInfo::new("parsenumber(token, culture)", parsenumber).describe(
            "Lit un nombre écrit en texte selon une culture (1 234,56 en fr-FR)",
            "Reads a number written as text according to a culture (1 234,56 in fr-FR)",
        ),
        FunctionInfo::new("shiftleft(token, bits = 0)", shiftleft).describe(
            "Décale les bits d'un entier vers la gauche (multiplie par 2^bits)",
            "Shifts the bits of an integer to the left (multiplies by 2^bits)",
        ),
        FunctionInfo::new("shiftright(token, bits = 0)", shiftright).describe(
            "Décale les bits d'un entier vers la droite (divise par 2^bits)",
            "Shifts the bits of an integer to the right (divides by 2^bits)",
        ),
        FunctionInfo::new("sign(token)", sign)
            .describe("Signe d'un nombre : -1, 0 ou 1", "Sign of a number: -1, 0 or 1"),
        FunctionInfo::new("tobase(token, base, width = 0)", tobase).describe(
            "Écrit un entier dans une base de 2 à 36, complété à width chiffres",
            "Writes an integer in a base from 2 to 36, padded to width digits",
        ),
        FunctionInfo::new("tohex(token, width = 0)", tohex).describe(
            "Écrit un entier en hexadécimal minuscule, complété à width chiffres",
            "Writes an integer in lower-case hexadecimal, padded to width digits",
        ),
    ]
}
