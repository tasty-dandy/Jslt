//! Découpes et affixes d'un texte.

use super::ordering::graphemes;
use super::prelude::*;
use crate::pytext::is_space;

fn chars(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::array(if text.is_empty() { vec![] } else { graphemes(text) })))
}

fn lines(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::array(text.replace("\r\n", "\n").split(['\n', '\r']))))
}

fn words(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::array(text.split(is_space).filter(|word| !word.is_empty()))))
}

fn removeprefix(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::from(text.strip_prefix(&*args.get(1).to_text()).unwrap_or(text))))
}

fn removesuffix(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::from(text.strip_suffix(&*args.get(1).to_text()).unwrap_or(text))))
}

fn capitalize(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| {
        let mut chars = text.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        Ok(Value::from(first + chars.as_str()))
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("capitalize(token)", capitalize).describe(
            "Met en majuscule la première lettre seulement, sans toucher au reste",
            "Upper-cases the first letter only, leaving the rest untouched",
        ),
        FunctionInfo::new("chars(token)", chars).describe(
            "Découpe un texte en tableau de caractères (par graphème)",
            "Splits a text into an array of characters (by grapheme)",
        ),
        FunctionInfo::new("lines(token)", lines).describe(
            "Découpe un texte en lignes (\\n, \\r\\n ou \\r), lignes vides comprises",
            "Splits a text into lines (\\n, \\r\\n or \\r), empty lines included",
        ),
        FunctionInfo::new("removeprefix(token, prefix = \"\")", removeprefix).describe(
            "Retire un préfixe **entier** s'il est présent, sinon rend le texte inchangé",
            "Removes a whole prefix when present, otherwise returns the text unchanged",
        ),
        FunctionInfo::new("removesuffix(token, suffix = \"\")", removesuffix).describe(
            "Retire un suffixe **entier** s'il est présent, sinon rend le texte inchangé",
            "Removes a whole suffix when present, otherwise returns the text unchanged",
        ),
        FunctionInfo::new("words(token)", words).describe(
            "Découpe un texte en mots sur les espaces (les vides sont ignorés)",
            "Splits a text into words on whitespace (empty ones are dropped)",
        ),
    ]
}
