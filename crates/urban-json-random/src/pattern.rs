//! Texte aléatoire conforme à une expression régulière.

use rand::RngExt;
use rand::seq::IndexedRandom;
use regex_syntax::hir::{Class, ClassUnicode, ClassUnicodeRange, Hir, HirKind};
use urban_json::support::str_repr;
use urban_json::{Error, Result};

/// Répétitions au plus pour `*` et `+`, qui n'ont pas de borne.
const MAX_REPEAT: u32 = 100;

/// Longueur au-delà de laquelle le motif est refusé.
const MAX_LENGTH: usize = 1_000_000;

pub fn generate(pattern: &str) -> Result<String> {
    let invalid = |why: String| {
        Error::new(format!(
            "getrandom_string : motif regex invalide ou non pris en charge {} : {why}",
            str_repr(pattern)
        ))
    };
    let tree = regex_syntax::parse(pattern).map_err(|error| match error {
        regex_syntax::Error::Parse(error) => invalid(error.kind().to_string()),
        regex_syntax::Error::Translate(error) => invalid(error.kind().to_string()),
        other => invalid(other.to_string()),
    })?;
    let mut out = String::new();
    if write(&tree, &mut out) { Ok(out) } else { Err(invalid("aucun texte raisonnable ne lui correspond".into())) }
}

/// Écrit un texte conforme ; faux s'il n'en existe pas ou s'il est trop long.
fn write(tree: &Hir, out: &mut String) -> bool {
    match tree.kind() {
        // Les ancres délimitent le texte, qui est déjà produit en entier.
        HirKind::Empty | HirKind::Look(_) => true,
        HirKind::Literal(literal) => {
            out.push_str(&String::from_utf8_lossy(&literal.0));
            true
        }
        HirKind::Class(Class::Unicode(class)) => character(class).map(|c| out.push(c)).is_some(),
        HirKind::Class(Class::Bytes(_)) => false,
        HirKind::Capture(group) => write(&group.sub, out),
        HirKind::Concat(items) => items.iter().all(|item| write(item, out)),
        HirKind::Alternation(items) => items.choose(&mut rand::rng()).is_some_and(|item| write(item, out)),
        HirKind::Repetition(repetition) => {
            let most = repetition.max.unwrap_or(MAX_REPEAT.max(repetition.min));
            let count = rand::rng().random_range(repetition.min..=most);
            (0..count).all(|_| out.len() < MAX_LENGTH && write(&repetition.sub, out))
        }
    }
}

/// Caractère d'une classe. Une classe générale (`.`, `\d`, `[^x]`…) compte des
/// milliers de caractères Unicode : elle se réduit aux caractères ASCII visibles.
fn character(class: &ClassUnicode) -> Option<char> {
    let size = |class: &ClassUnicode| class.iter().map(ClassUnicodeRange::len).sum::<usize>();
    let general = size(class) > 256 || class.iter().any(|range| (range.start()..=range.end()).contains(&'\u{2028}'));
    let mut visible = class.clone();
    visible.intersect(&ClassUnicode::new([ClassUnicodeRange::new(' ', '~')]));
    let class = if general && size(&visible) > 0 { &visible } else { class };
    let mut rank = rand::rng().random_range(0..size(class).max(1));
    for range in class.iter() {
        if rank < range.len() {
            return (range.start()..=range.end()).nth(rank);
        }
        rank -= range.len();
    }
    None
}
