//! Identifiants, horloge, présence, réglages externes.

use super::calendar::Moment;
use super::prelude::*;
use crate::pytext::strip;

fn uuid(_: &mut Context<'_>, _: &Args<'_>) -> Result<Value> {
    Ok(Value::from(uuid::Uuid::new_v4().to_string()))
}

fn now(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::from(Moment::now(is_present(args.get(0))).to_iso()))
}

fn isnull(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(args.get(0).is_null()))
}

fn isnotnull(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(!args.get(0).is_null()))
}

fn param(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let name = args.get(0).to_text();
    let name = strip(&name);
    if name.is_empty() {
        return Err(Error::new("param attend le nom du paramètre"));
    }
    Ok(ctx.parameters().get(name).unwrap_or(args.get(1)).clone())
}

fn params(ctx: &mut Context<'_>, _: &Args<'_>) -> Result<Value> {
    Ok(Value::Object(ctx.parameters().clone()))
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("isnotnull(token)", isnotnull)
            .describe("Vrai si la valeur n'est ni null ni absente", "True when the value is neither null nor absent")
            .returns("bool"),
        FunctionInfo::new("isnull(token)", isnull)
            .describe("Vrai si la valeur est null ou absente", "True when the value is null or absent")
            .returns("bool"),
        FunctionInfo::new("now(utc: bool = false)", now)
            .describe(
                "Date et heure courantes en ISO 8601 : locales, ou UTC si utc vaut true",
                "Current date and time in ISO 8601: local, or UTC when utc is true",
            )
            .returns("str"),
        FunctionInfo::new("param(name, default)", param).describe(
            "Valeur d'un paramètre externe passé à transform, ou la valeur de repli",
            "Value of an external parameter passed to transform, or the fallback value",
        ),
        FunctionInfo::new("params()", params)
            .describe(
                "Tous les paramètres externes de l'exécution, sous forme d'objet",
                "All the external parameters of the run, as an object",
            )
            .returns("dict"),
        FunctionInfo::new("uuid()", uuid)
            .describe(
                "Nouvel identifiant unique aléatoire (UUID v4) à chaque appel",
                "A new random unique identifier (UUID v4) on each call",
            )
            .returns("str"),
    ]
}
