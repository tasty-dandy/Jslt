//! Fonctions d'expressions régulières.

use std::sync::{Arc, LazyLock};

use super::pattern::Pattern;
use super::prelude::*;

/// Sujet d'une recherche : tout scalaire est pris en texte.
fn on_subject(args: &Args<'_>, body: impl FnOnce(&str, &Pattern) -> Result<Value>) -> Result<Value> {
    let token = args.get(0);
    if token.is_null() || token.is_container() {
        return Ok(Value::Null);
    }
    let subject = token.to_text();
    let pattern = Pattern::compile(args.get(1), &subject)?;
    body(&subject, &pattern)
}

fn regexismatch(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_subject(args, |subject, pattern| pattern.is_match(subject).map(Value::Bool))
}

fn regexmatches(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_subject(args, |subject, pattern| {
        Ok(Value::array(pattern.find_all(subject)?.iter().map(|captures| captures[0].to_string())))
    })
}

static SUBSTITUTION: LazyLock<Pattern> = LazyLock::new(|| Pattern::fixed(r"\$(\$|&|[0-9]+|\{\w+\})"));

/// Morceau d'un texte de remplacement.
enum Piece {
    Literal(Arc<str>),
    Group(String),
}

/// Découpe `$1`, `${nom}`, `$&` et `$$`.
fn pieces(replacement: &str) -> Result<Vec<Piece>> {
    let mut pieces = Vec::new();
    let mut at = 0;
    for found in SUBSTITUTION.find_all(replacement)? {
        let Some(whole) = found.get(0) else { continue };
        pieces.push(Piece::Literal(replacement[at..whole.start()].into()));
        pieces.push(match &found[1] {
            "$" => Piece::Literal("$".into()),
            "&" => Piece::Group("0".into()),
            name => Piece::Group(name.trim_matches(['{', '}']).into()),
        });
        at = whole.end();
    }
    pieces.push(Piece::Literal(replacement[at..].into()));
    Ok(pieces)
}

fn regexreplace(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_subject(args, |subject, pattern| {
        let pieces = pieces(&args.get(2).to_text())?;
        let mut out = String::with_capacity(subject.len());
        let mut at = 0;
        for captures in pattern.find_all(subject)? {
            let Some(whole) = captures.get(0) else { continue };
            out.push_str(&subject[at..whole.start()]);
            for piece in &pieces {
                match piece {
                    Piece::Literal(text) => out.push_str(text),
                    Piece::Group(name) => {
                        let index = name.parse::<usize>().ok();
                        let group = index.map_or_else(|| captures.name(name), |index| captures.get(index));
                        if index.is_some_and(|index| index >= captures.len()) {
                            return Err(Error::new(format!("regexreplace : le motif n'a pas de groupe {name}")));
                        }
                        out.push_str(group.map_or("", |group| group.as_str()));
                    }
                }
            }
            at = whole.end();
        }
        out.push_str(&subject[at..]);
        Ok(Value::from(out))
    })
}

/// Découpe selon un motif ; les groupes capturés font partie du résultat.
fn splitregex(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_subject(args, |subject, pattern| {
        let cuts = match to_i64(args.get(2))? {
            0 => usize::MAX,
            limit => usize::try_from(limit).unwrap_or(0),
        };
        let mut parts = Vec::new();
        let mut at = 0;
        for captures in pattern.find_all(subject)?.into_iter().take(cuts) {
            let Some(whole) = captures.get(0) else { continue };
            parts.push(Value::from(&subject[at..whole.start()]));
            parts.extend(captures.iter().skip(1).map(|group| Value::from(group.map(|g| g.as_str()))));
            at = whole.end();
        }
        parts.push(Value::from(&subject[at..]));
        Ok(Value::from(parts))
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("regexismatch(token, pattern: str = \"\")", regexismatch).describe(
            "Vrai si le texte contient une correspondance du motif regex",
            "True when the text holds a match of the regex pattern",
        ),
        FunctionInfo::new("regexmatches(token, pattern: str = \"\")", regexmatches).describe(
            "Liste des correspondances du motif regex dans le texte",
            "List of the matches of the regex pattern in the text",
        ),
        FunctionInfo::new("regexreplace(token, pattern, replacement)", regexreplace).describe(
            "Remplace les correspondances d'un motif regex ($1, ${nom}, $& pour les groupes)",
            "Replaces the matches of a regex pattern ($1, ${name}, $& for the groups)",
        ),
        FunctionInfo::new("splitregex(token, pattern, limit)", splitregex).describe(
            "Découpe un texte sur les correspondances d'un motif regex",
            "Cuts a text on the matches of a regex pattern",
        ),
    ]
}
