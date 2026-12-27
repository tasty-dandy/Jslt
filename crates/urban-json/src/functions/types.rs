//! Types, conditions et rattrapage d'erreur.

use super::prelude::*;

fn typeof_(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::from(args.get(0).type_name()))
}

fn isarray(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(args.get(0).as_array().is_some()))
}

fn isobject(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(args.get(0).as_object().is_some()))
}

fn isstring(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(args.get(0).as_str().is_some()))
}

fn isnumber(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(args.get(0).is_number()))
}

fn isboolean(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(args.get(0).as_bool().is_some()))
}

/// Seule la branche retenue est évaluée.
fn ifelse(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let taken = if to_bool(args.get(0)) { args.lazy(1) } else { args.lazy(2) };
    taken.map_or(Ok(Value::Null), |branch| ctx.force(branch))
}

fn trydefault(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let Some(expression) = args.lazy(0) else { return Ok(Value::Null) };
    match ctx.force(expression) {
        Err(error) if error.is_catchable() => args.lazy(1).map_or(Ok(Value::Null), |fallback| ctx.force(fallback)),
        result => result,
    }
}

fn parsejson(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        Value::String(text) => Value::parse(text),
        other => Err(Error::new(format!("parsejson attend un texte JSON, reçu : {}", other.repr()))),
    }
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("ifelse(condition, when_true, when_false)", ifelse).describe("Valeur de la 2e expression si la condition est vraie, sinon celle de la 3e (seule la branche retenue est évaluée)", "Value of the 2nd expression when the condition is true, otherwise that of the 3rd (only the chosen branch is evaluated)").lazy_args(&[1, 2]),
        FunctionInfo::new("isarray(token)", isarray).describe("Vrai si la valeur est un tableau JSON", "True when the value is a JSON array").returns("bool"),
        FunctionInfo::new("isboolean(token)", isboolean).describe("Vrai si la valeur est un booléen (true ou false)", "True when the value is a boolean (true or false)").returns("bool"),
        FunctionInfo::new("isnumber(token)", isnumber).describe("Vrai si la valeur est un nombre (un booléen n'en est pas un)", "True when the value is a number (a boolean is not one)").returns("bool"),
        FunctionInfo::new("isobject(token)", isobject).describe("Vrai si la valeur est un objet JSON", "True when the value is a JSON object").returns("bool"),
        FunctionInfo::new("isstring(token)", isstring).describe("Vrai si la valeur est une chaîne de caractères", "True when the value is a string").returns("bool"),
        FunctionInfo::new("parsejson(token)", parsejson).describe("Lit un texte JSON et rend la valeur correspondante (objet, tableau ou scalaire)", "Reads JSON text and returns the matching value (object, array or scalar)"),
        FunctionInfo::new("trydefault(expression, fallback)", trydefault).describe("Valeur de l'expression, ou celle du repli si l'expression lève une erreur", "Value of the expression, or that of the fallback when the expression raises an error").lazy_args(&[0, 1]),
        FunctionInfo::new("typeof(token)", typeof_).describe("Type JSON d'une valeur : null, boolean, number, string, array ou object", "JSON type of a value: null, boolean, number, string, array or object").returns("str"),
    ]
}
