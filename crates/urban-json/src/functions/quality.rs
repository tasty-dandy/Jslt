//! Contrôles : valeurs obligatoires, traces, formats usuels.

use std::sync::LazyLock;

use super::pattern::Pattern;
use super::prelude::*;

/// Message écrit par l'auteur du template, à défaut celui du moteur.
fn message(written: &Value, default: impl FnOnce() -> String) -> Error {
    let written = written.to_text();
    Error::new(if written.is_empty() { default() } else { written.to_string() })
}

fn require(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    match args.get(0) {
        Value::Null => Err(message(args.get(1), || "valeur obligatoire absente".into())),
        value => Ok(value.clone()),
    }
}

/// Seul le booléen `true` satisfait la condition.
fn requirethat(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    match args.get(0) {
        Value::Bool(true) => Ok(Value::Bool(true)),
        other => Err(message(args.get(1), || format!("condition non satisfaite : {}", other.repr()))),
    }
}

fn trace(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let value = args.get(0).clone();
    ctx.push_trace(Value::object([("label", Value::from(args.get(1).to_text())), ("value", value.clone())]));
    Ok(value)
}

fn traces(ctx: &mut Context<'_>, _: &Args<'_>) -> Result<Value> {
    Ok(Value::from(ctx.traces().to_vec()))
}

static EMAIL: LazyLock<Pattern> = LazyLock::new(|| Pattern::fixed(r#"^[^\s@,;<>"]+@[^\s@.,;<>"]+(\.[^\s@.,;<>"]+)+$"#));
static URL: LazyLock<Pattern> = LazyLock::new(|| Pattern::fixed(r"(?i)^[a-z][a-z0-9+.-]*://[^\s/?#]+\S*$"));
static UUID: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::fixed(r"(?i)^\{?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\}?$"));
static IBAN: LazyLock<Pattern> = LazyLock::new(|| Pattern::fixed(r"^[A-Z]{2}[0-9]{2}[A-Z0-9]{11,30}$"));

fn looks_like(token: &Value, pattern: &Pattern) -> Result<Value> {
    token.as_str().map_or(Ok(false), |text| pattern.is_match(text)).map(Value::Bool)
}

fn isemail(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    looks_like(args.get(0), &EMAIL)
}

fn isurl(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    looks_like(args.get(0), &URL)
}

fn isuuid(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    looks_like(args.get(0), &UUID)
}

fn isiban(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let Some(text) = args.get(0).as_str() else { return Ok(Value::Bool(false)) };
    let compact = text.replace([' ', '-'], "").to_uppercase();
    if !IBAN.is_match(&compact)? {
        return Ok(Value::Bool(false));
    }
    // Clé de contrôle : pays et clé en fin, lettres en nombres (A = 10), modulo 97.
    let rest = compact[4..].chars().chain(compact[..4].chars()).fold(0, |rest, c| {
        let digit = c.to_digit(36).unwrap_or(0);
        (rest * if digit > 9 { 100 } else { 10 } + digit) % 97
    });
    Ok(Value::Bool(rest == 1))
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("isemail(token)", isemail)
            .describe(
                "Vrai si le texte a la forme d'une adresse électronique",
                "True when the text has the shape of an email address",
            )
            .returns("bool"),
        FunctionInfo::new("isiban(token)", isiban)
            .describe(
                "Vrai si le texte est un IBAN dont la clé de contrôle (modulo 97) est juste",
                "True when the text is an IBAN whose check digits (modulo 97) are right",
            )
            .returns("bool"),
        FunctionInfo::new("isurl(token)", isurl)
            .describe(
                "Vrai si le texte a la forme d'une URL avec son schéma",
                "True when the text has the shape of a URL with its scheme",
            )
            .returns("bool"),
        FunctionInfo::new("isuuid(token)", isuuid)
            .describe(
                "Vrai si le texte a la forme d'un UUID (accolades tolérées)",
                "True when the text has the shape of a UUID (braces tolerated)",
            )
            .returns("bool"),
        FunctionInfo::new("require(value, message)", require).describe(
            "Rend la valeur si elle est présente, sinon lève avec le message donné",
            "Returns the value when it is present, otherwise raises with the given message",
        ),
        FunctionInfo::new("requirethat(condition, message)", requirethat)
            .describe(
                "Vérifie une condition et lève avec le message donné si elle n'est pas vraie",
                "Checks a condition and raises with the given message when it is not true",
            )
            .returns("bool"),
        FunctionInfo::new("trace(value, label)", trace).describe(
            "Rend la valeur inchangée et l'enregistre dans le journal, lisible par traces()",
            "Returns the value unchanged and records it in the journal, readable through traces()",
        ),
        FunctionInfo::new("traces()", traces)
            .describe(
                "Journal des valeurs observées par trace() dans cette exécution",
                "Journal of the values observed by trace() in this run",
            )
            .returns("list"),
    ]
}
