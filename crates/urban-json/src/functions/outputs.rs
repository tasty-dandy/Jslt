//! Fonctions de sortie : elles rendent en texte le résultat d'un template.

use super::prelude::*;
use super::writers::{csv, xml, yaml};

/// Retire les membres nuls ou vides ; dans un tableau, un texte vide devient `null`.
fn without_empty(value: &Value) -> Value {
    let is_empty = |value: &Value| value.as_str() == Some("");
    match value {
        Value::Object(members) => {
            let kept = members.iter().filter(|(_, child)| !child.is_null() && !is_empty(child));
            Value::from(kept.map(|(key, child)| (key.clone(), without_empty(child))).collect::<Object>())
        }
        Value::Array(items) => Value::array(items.iter().map(without_empty)),
        value if is_empty(value) => Value::Null,
        scalar => scalar.clone(),
    }
}

fn to_json(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let result = ctx.token_result();
    let pruned = is_present(args.get(1)).then(|| without_empty(result));
    let value = pruned.as_ref().unwrap_or(result);
    let text = if is_present(args.get(0)) { value.to_json_pretty() } else { value.to_json() };
    Ok(Value::from(text + "\n"))
}

/// Une ligne JSON par élément (NDJSON).
fn to_block(ctx: &mut Context<'_>, _: &Args<'_>) -> Result<Value> {
    let result = ctx.token_result();
    let lines = match result {
        Value::Array(items) => items.as_slice(),
        Value::Object(_) => std::slice::from_ref(result),
        _ => &[],
    };
    Ok(Value::from(lines.iter().map(|line| line.to_json() + "\n").collect::<String>()))
}

fn to_csv(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let separator = args.get(0).to_text().chars().next().unwrap_or(';');
    csv(ctx.token_result(), separator, is_present(args.get(1))).map(Value::from)
}

fn to_xml(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    xml(ctx.token_result(), &args.get(0).to_text()).map(Value::from)
}

fn to_yaml(ctx: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let result = ctx.token_result();
    // Tout JSON est du YAML : le style JSON est une sortie valide.
    Ok(Value::from(if is_present(args.get(0)) { result.to_json_pretty() + "\n" } else { yaml(result) }))
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("to_block()", to_block).describe("Sortie : une ligne JSON compacte par élément du tableau résultat (JSON Lines), ou l'objet résultat sur une ligne", "Output: one compact JSON line per element of the resulting array (JSON Lines), or the resulting object on one line").returns("str").output(),
        FunctionInfo::new("to_csv(separator: str = \";\", header: bool = true)", to_csv).describe("Sortie : le tableau résultat en CSV (séparateur et ligne d'en-tête réglables)", "Output: the resulting array as CSV (separator and header row adjustable)").returns("str").output(),
        FunctionInfo::new("to_json(indented: bool = false, ignore_null_and_empty_value: bool = false)", to_json).describe("Sortie : sérialise le résultat en JSON, indenté si indented vaut true ; ignore_null_and_empty_value retire les propriétés nulles ou vides", "Output: serialises the result as JSON, indented when indented is true; ignore_null_and_empty_value drops the null or empty properties").returns("str").output(),
        FunctionInfo::new("to_xml(root: str = \"root\")", to_xml).describe("Sortie : le résultat en XML sous l'élément racine donné (@clef = attribut, #text = contenu)", "Output: the result as XML under the given root element (@key = attribute, #text = content)").returns("str").output(),
        FunctionInfo::new("to_yaml(json_style: bool = false)", to_yaml).describe("Sortie : le résultat en YAML, en style bloc ou en style JSON si json_style vaut true", "Output: the result as YAML, in block style or in JSON style when json_style is true").returns("str").output(),
    ]
}
