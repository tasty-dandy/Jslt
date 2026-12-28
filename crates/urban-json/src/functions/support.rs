//! Conversions et conventions communes aux fonctions, utiles aussi aux plugins.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::ast::NodeKind;
use crate::error::{Error, Result};
use crate::int::Int;
use crate::jsonpath::JsonPath;
use crate::operators;
use crate::parser;
use crate::value::{Object, Value};

pub use crate::operators::to_bool;
pub use crate::pytext::{is_space, parse_float, parse_int, strip};
pub use crate::runtime::check_depth;

/// Longueur au-delà de laquelle une fonction refuse de fabriquer un texte : un
/// `repeat("x", 1e15)` doit rendre une erreur, pas épuiser la mémoire.
const MAX_TEXT: usize = 100_000_000;

/// Nombre d'une valeur : `null` vaut 0, un texte se lit, un conteneur est refusé.
pub fn to_number(value: &Value) -> Result<Value> {
    operators::number_of(value).ok_or_else(|| Error::new(format!("conversion numérique impossible : {}", value.repr())))
}

/// Entier d'une valeur, tronqué vers zéro.
pub fn to_int(value: &Value) -> Result<Int> {
    operators::integer(&to_number(value)?)
}

/// Entier d'une valeur ramené aux bornes d'un `i64` (positions, longueurs).
pub fn to_i64(value: &Value) -> Result<i64> {
    Ok(to_int(value)?.clamp_i64())
}

/// Flottant d'une valeur.
pub fn to_f64(value: &Value) -> Result<f64> {
    operators::float(&to_number(value)?)
}

/// Convention des fonctions de texte : `null` reste `null`, une non-chaîne rend `false`.
pub fn on_string(value: &Value, body: impl FnOnce(&str) -> Result<Value>) -> Result<Value> {
    match value {
        Value::Null => Ok(Value::Null),
        Value::String(text) => body(text),
        _ => Ok(Value::Bool(false)),
    }
}

/// Convention des fonctions numériques : un non-nombre rend `null`.
pub fn on_number(value: &Value, body: impl FnOnce(&Value) -> Result<Value>) -> Result<Value> {
    if value.is_number() { body(value) } else { Ok(Value::Null) }
}

/// Convention des fonctions de tableau : autre chose qu'un tableau rend `null`.
pub fn on_array(value: &Value, body: impl FnOnce(&Arc<Vec<Value>>) -> Result<Value>) -> Result<Value> {
    value.as_array().map_or(Ok(Value::Null), body)
}

/// Convention des fonctions d'objet : autre chose qu'un objet rend `null`.
pub fn on_object(value: &Value, body: impl FnOnce(&Arc<Object>) -> Result<Value>) -> Result<Value> {
    value.as_object().map_or(Ok(Value::Null), body)
}

/// Présence d'une valeur : ni nulle, ni fausse, ni zéro, ni vide.
pub fn is_present(value: &Value) -> bool {
    match value {
        Value::String(text) => !text.is_empty(),
        other => to_bool(other),
    }
}

/// Option écrite en texte : espaces rognés, minuscules.
pub(crate) fn option_name(value: &Value) -> String {
    crate::pytext::strip(&value.to_text()).to_lowercase()
}

/// Lit un chemin JSONPath écrit en texte.
pub(crate) fn parse_path(text: &str) -> Result<Arc<JsonPath>> {
    let invalid =
        |why: String| Error::new(format!("chemin JSONPath invalide {} : {why}", crate::pytext::str_repr(text)));
    match parser::parse(text) {
        Ok(node) => match node.kind {
            NodeKind::Path(path) => Ok(path.path),
            _ => Err(invalid("ce n'est pas un chemin".into())),
        },
        Err(error) if error.is_catchable() => Err(invalid(error.to_string())),
        Err(error) => Err(error),
    }
}

/// Première valeur désignée par un chemin.
pub(crate) fn first(path: &JsonPath, value: &Value) -> Value {
    path.select(value).into_iter().next().unwrap_or_default()
}

/// Ordre total des valeurs : `null` < booléens < nombres < textes < tableaux <
/// objets, récursivement ; les objets se comparent clés triées.
pub fn compare(left: &Value, right: &Value) -> Ordering {
    fn rank(value: &Value) -> u8 {
        match value {
            Value::Null => 0,
            Value::Bool(_) => 1,
            Value::Int(_) | Value::Float(_) => 2,
            Value::String(_) => 3,
            Value::Array(_) => 4,
            Value::Object(_) => 5,
        }
    }
    match (left, right) {
        (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
        (Value::String(a), Value::String(b)) => a.cmp(b),
        (Value::Array(a), Value::Array(b)) => {
            let differing = a.iter().zip(b.iter()).map(|(x, y)| compare(x, y)).find(|order| order.is_ne());
            differing.unwrap_or_else(|| a.len().cmp(&b.len()))
        }
        (Value::Object(a), Value::Object(b)) => {
            let sorted = |members: &Arc<Object>| {
                let mut entries: Vec<_> = members.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                entries.sort_by(|x, y| x.0.cmp(&y.0));
                entries
            };
            let (a, b) = (sorted(a), sorted(b));
            let pairs = a.iter().zip(&b).map(|(x, y)| x.0.cmp(&y.0).then_with(|| compare(&x.1, &y.1)));
            pairs.into_iter().find(|order| order.is_ne()).unwrap_or_else(|| a.len().cmp(&b.len()))
        }
        _ if left.is_number() && right.is_number() => left.natural_cmp(right).unwrap_or_else(|| {
            // `NaN` n'a pas d'ordre ; le placer après tous les nombres garde le tri total.
            let is_nan = |value: &Value| matches!(value, Value::Float(f) if f.is_nan());
            is_nan(left).cmp(&is_nan(right))
        }),
        _ => rank(left).cmp(&rank(right)),
    }
}

/// Valeur rangée par [`compare`], pour servir de clé d'ensemble.
#[derive(Clone, Debug)]
pub(crate) struct Ordered(pub Value);

impl PartialEq for Ordered {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Ordered {}

impl PartialOrd for Ordered {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ordered {
    fn cmp(&self, other: &Self) -> Ordering {
        compare(&self.0, &other.0)
    }
}

/// Position dans une suite : négative depuis la fin, ramenée aux bornes.
pub(crate) fn clamp_position(position: i64, length: usize) -> usize {
    if position < 0 {
        length.saturating_sub(usize::try_from(position.unsigned_abs()).unwrap_or(usize::MAX))
    } else {
        usize::try_from(position).unwrap_or(usize::MAX).min(length)
    }
}

/// Position d'un élément existant, `None` hors bornes.
pub(crate) fn element_position(position: i64, length: usize) -> Option<usize> {
    let position = if position < 0 { position.checked_add(length as i64)? } else { position };
    usize::try_from(position).ok().filter(|p| *p < length)
}

/// Longueur demandée par un template, refusée si elle est démesurée.
pub(crate) fn text_size(size: i64) -> Result<usize> {
    let size = usize::try_from(size).unwrap_or(0);
    if size > MAX_TEXT {
        return Err(Error::new(format!("texte trop long : {size} caractères demandés (maximum {MAX_TEXT})")));
    }
    Ok(size)
}

/// Complète un texte à gauche jusqu'à `size` caractères.
pub(crate) fn pad_left(text: &str, size: usize, fill: char) -> String {
    let missing = size.saturating_sub(text.chars().count());
    std::iter::repeat_n(fill, missing).chain(text.chars()).collect()
}

/// Contenu d'un fichier texte en UTF-8, sans l'éventuelle marque d'ordre (BOM).
///
/// `function` nomme la fonction appelante dans le message d'erreur.
pub fn read_text(function: &str, path: &str) -> Result<String> {
    let failed = |why: String| Error::new(format!("{function} : lecture impossible de {} ({why})", str_repr(path)));
    let mut text = String::from_utf8(read_bytes(function, path)?).map_err(|error| failed(error.to_string()))?;
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    Ok(text)
}

/// Contenu brut d'un fichier.
pub fn read_bytes(function: &str, path: &str) -> Result<Vec<u8>> {
    std::fs::read(path)
        .map_err(|error| Error::new(format!("{function} : lecture impossible de {} ({error})", str_repr(path))))
}

/// Texte entre apostrophes, pour les messages d'erreur.
pub fn str_repr(text: &str) -> String {
    crate::pytext::str_repr(text)
}

/// Nom de propriété tiré d'un nom de colonne : accents retirés, espaces et
/// guillemets changés en `_`, autres caractères supprimés.
pub fn column_label(name: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};
    let mut label = String::new();
    for c in name.nfkd() {
        match c {
            ' ' | '\'' | '"' => label.push('_'),
            _ if canonical_combining_class(c) == 0 && c.is_ascii_alphanumeric() => label.push(c),
            _ => {}
        }
    }
    while label.contains("___") {
        label = label.replace("___", "_");
    }
    label.replace("__", "_")
}
