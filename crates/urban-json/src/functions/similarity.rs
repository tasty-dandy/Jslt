//! Distance d'édition entre deux textes.

use super::prelude::*;

/// Distance de Levenshtein et longueur du plus long, en caractères.
fn distance(left: &str, right: &str) -> (usize, usize) {
    let (left, right): (Vec<char>, Vec<char>) = (left.chars().collect(), right.chars().collect());
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, a) in left.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut row[0], i + 1);
        for (j, b) in right.iter().enumerate() {
            let substituted = diagonal + usize::from(a != b);
            diagonal = row[j + 1];
            row[j + 1] = substituted.min(diagonal + 1).min(row[j] + 1);
        }
    }
    (row[right.len()], left.len().max(right.len()))
}

fn on_texts(args: &Args<'_>, body: fn(usize, usize) -> Value) -> Result<Value> {
    let (left, right) = (args.get(0), args.get(1));
    if left.is_null() || right.is_null() {
        return Ok(Value::Null);
    }
    let (distance, longest) = distance(&left.to_text(), &right.to_text());
    Ok(body(distance, longest))
}

fn levenshtein(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_texts(args, |distance, _| Value::from(distance))
}

fn similarity(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_texts(args, |distance, longest| {
        Value::Float(if longest == 0 { 1.0 } else { 1.0 - distance as f64 / longest as f64 })
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("levenshtein(left, right)", levenshtein).describe(
            "Nombre de caractères à insérer, supprimer ou remplacer pour passer d'un texte à l'autre",
            "Number of characters to insert, delete or replace to go from one text to the other",
        ),
        FunctionInfo::new("similarity(left, right)", similarity).describe(
            "Proximité de deux textes entre 0 (tout diffère) et 1 (identiques)",
            "Closeness of two texts between 0 (all differs) and 1 (identical)",
        ),
    ]
}
