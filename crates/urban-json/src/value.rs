//! Valeur JSON manipulée par le moteur.
//!
//! Tableaux et objets sont partagés (`Arc`) : une boucle qui empile chaque
//! élément comme source courante, ou une variable relue dix fois, ne copie rien.
//! Ils sont immuables du point de vue du langage ; une fonction qui en dérive un
//! nouveau passe par `Arc::make_mut`, donc par une copie si la valeur est partagée.

use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;

use crate::error::{Error, Result};
use crate::int::Int;
use crate::json;
use crate::pytext;

/// Objet JSON, dans l'ordre d'écriture du document.
pub type Object = IndexMap<Arc<str>, Value>;

/// Profondeur d'imbrication au-delà de laquelle le moteur refuse une valeur.
///
/// Toutes les opérations profondes (égalité, sérialisation, libération…) sont
/// récursives : sans cette borne, une donnée hostile épuiserait la pile, ce qui
/// en Rust arrête le processus au lieu de lever une erreur.
pub const MAX_DEPTH: usize = 512;

/// Valeur JSON.
#[derive(Clone, Default)]
pub enum Value {
    /// `null`.
    #[default]
    Null,
    /// Booléen.
    Bool(bool),
    /// Entier, sans limite de taille.
    Int(Int),
    /// Nombre à virgule. `1.0` reste distinct de `1`.
    Float(f64),
    /// Chaîne de caractères.
    String(Arc<str>),
    /// Tableau.
    Array(Arc<Vec<Value>>),
    /// Objet, clés dans l'ordre du document.
    Object(Arc<Object>),
}

impl Value {
    /// Lit un texte JSON.
    pub fn parse(text: &str) -> Result<Value> {
        json::parse(text).map_err(|e| Error::new(format!("JSON invalide : {e}")))
    }

    /// Construit un objet à partir de paires.
    pub fn object<K: Into<Arc<str>>, V: Into<Value>>(pairs: impl IntoIterator<Item = (K, V)>) -> Value {
        Value::from(pairs.into_iter().map(|(k, v)| (k.into(), v.into())).collect::<Object>())
    }

    /// Construit un tableau.
    pub fn array<V: Into<Value>>(items: impl IntoIterator<Item = V>) -> Value {
        Value::from(items.into_iter().map(Into::into).collect::<Vec<_>>())
    }

    /// Vrai pour `null`.
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    /// Vrai pour un entier ou un flottant ; un booléen n'est pas un nombre.
    pub fn is_number(&self) -> bool {
        matches!(self, Value::Int(_) | Value::Float(_))
    }

    /// Vrai pour un tableau ou un objet.
    pub fn is_container(&self) -> bool {
        matches!(self, Value::Array(_) | Value::Object(_))
    }

    /// Contenu d'une chaîne.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    /// Contenu d'un booléen.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(flag) => Some(*flag),
            _ => None,
        }
    }

    /// Éléments d'un tableau.
    pub fn as_array(&self) -> Option<&Arc<Vec<Value>>> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    /// Membres d'un objet.
    pub fn as_object(&self) -> Option<&Arc<Object>> {
        match self {
            Value::Object(members) => Some(members),
            _ => None,
        }
    }

    /// Entier `i64`, si la valeur en est un.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(value) => value.to_i64(),
            _ => None,
        }
    }

    /// Nombre en `f64` (entiers compris).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(value) => value.to_f64(),
            Value::Float(value) => Some(*value),
            _ => None,
        }
    }

    /// Membre d'un objet par sa clé.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_object()?.get(key)
    }

    /// Nom JSON du type (vocabulaire de JSON Schema).
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Int(_) | Value::Float(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        }
    }

    /// Texte de la valeur dans le langage : `null` rend la chaîne vide, les
    /// booléens `True` / `False`, un conteneur son JSON compact.
    pub fn to_text(&self) -> Arc<str> {
        match self {
            Value::Null => Arc::from(""),
            Value::Bool(true) => Arc::from("True"),
            Value::Bool(false) => Arc::from("False"),
            Value::Int(value) => Arc::from(value.to_string()),
            Value::Float(value) => Arc::from(pytext::float_repr(*value)),
            Value::String(text) => text.clone(),
            Value::Array(_) | Value::Object(_) => Arc::from(json::compact(self)),
        }
    }

    /// JSON compact, caractères non ASCII conservés.
    pub fn to_json(&self) -> String {
        json::compact(self)
    }

    /// JSON indenté de deux espaces.
    pub fn to_json_pretty(&self) -> String {
        json::pretty(self)
    }

    /// Forme citée dans les messages d'erreur (`'texte'`, `None`, `[1, 2]`…).
    pub fn repr(&self) -> String {
        let mut out = String::new();
        pytext::write_repr(&mut out, self);
        out
    }

    /// Vrai si la valeur est imbriquée sur plus de `limit` niveaux.
    pub(crate) fn deeper_than(&self, limit: usize) -> bool {
        match self {
            Value::Array(items) => limit == 0 || items.iter().any(|v| v.deeper_than(limit - 1)),
            Value::Object(members) => limit == 0 || members.values().any(|v| v.deeper_than(limit - 1)),
            _ => false,
        }
    }

    /// Ordre naturel entre valeurs de même nature ; `None` si elles ne se
    /// comparent pas. Un booléen vaut ici 0 ou 1, comme dans l'égalité.
    pub(crate) fn natural_cmp(&self, other: &Value) -> Option<Ordering> {
        match (self, other) {
            (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
            (Value::Array(a), Value::Array(b)) => {
                for (x, y) in a.iter().zip(b.iter()) {
                    if x != y {
                        return x.natural_cmp(y);
                    }
                }
                Some(a.len().cmp(&b.len()))
            }
            _ => match (self.numeric()?, other.numeric()?) {
                (Value::Int(a), Value::Int(b)) => Some(a.cmp(&b)),
                (Value::Int(a), Value::Float(b)) => a.partial_cmp_f64(b),
                (Value::Float(a), Value::Int(b)) => b.partial_cmp_f64(a).map(Ordering::reverse),
                (Value::Float(a), Value::Float(b)) => a.partial_cmp(&b),
                _ => None,
            },
        }
    }

    fn numeric(&self) -> Option<Value> {
        match self {
            Value::Bool(flag) => Some(Value::from(*flag as i64)),
            Value::Int(_) | Value::Float(_) => Some(self.clone()),
            _ => None,
        }
    }
}

/// Égalité **stricte par type JSON**, à ceci près que `1 == 1.0` et `true == 1`.
///
/// C'est celle des filtres JSONPath et de `enum` ; l'opérateur `==` du langage a
/// ses propres conversions, cf. [`crate::operators`].
impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Array(a), Value::Array(b)) => Arc::ptr_eq(a, b) || a == b,
            (Value::Object(a), Value::Object(b)) => Arc::ptr_eq(a, b) || a == b,
            (Value::Null | Value::String(_) | Value::Array(_) | Value::Object(_), _)
            | (_, Value::Null | Value::String(_) | Value::Array(_) | Value::Object(_)) => false,
            _ => self.natural_cmp(other) == Some(Ordering::Equal),
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&json::compact(self))
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&json::compact(self))
    }
}

impl std::str::FromStr for Value {
    type Err = Error;

    fn from_str(text: &str) -> Result<Value> {
        Value::parse(text)
    }
}

macro_rules! from {
    ($($source:ty => $name:ident $build:expr;)*) => {$(
        impl From<$source> for Value {
            fn from($name: $source) -> Value { $build }
        }
    )*};
}

from! {
    bool => v Value::Bool(v);
    i32 => v Value::Int(Int::from(v as i64));
    u32 => v Value::Int(Int::from(v as i64));
    i64 => v Value::Int(Int::from(v));
    usize => v Value::Int(Int::from_big(v.into()));
    u64 => v Value::Int(Int::from_big(v.into()));
    f64 => v Value::Float(v);
    Int => v Value::Int(v);
    &str => v Value::String(Arc::from(v));
    String => v Value::String(Arc::from(v));
    char => v Value::String(Arc::from(v.to_string()));
    Arc<str> => v Value::String(v);
    Object => v Value::Object(Arc::new(v));
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(items: Vec<T>) -> Value {
        Value::Array(Arc::new(items.into_iter().map(Into::into).collect()))
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Value {
        value.map_or(Value::Null, Into::into)
    }
}

#[cfg(feature = "serde_json")]
mod serde_interop {
    use super::*;

    impl From<serde_json::Value> for Value {
        fn from(value: serde_json::Value) -> Value {
            match value {
                serde_json::Value::Null => Value::Null,
                serde_json::Value::Bool(flag) => Value::Bool(flag),
                serde_json::Value::Number(number) => {
                    let text = number.to_string();
                    match Int::parse_radix(&text, 10) {
                        Some(int) => Value::Int(int),
                        None => Value::Float(number.as_f64().unwrap_or(f64::NAN)),
                    }
                }
                serde_json::Value::String(text) => Value::from(text),
                serde_json::Value::Array(items) => Value::from(items),
                serde_json::Value::Object(members) => Value::object(members),
            }
        }
    }

    impl From<&Value> for serde_json::Value {
        /// Un entier au-delà de 64 bits devient un flottant ; `NaN` et l'infini,
        /// que JSON ne sait pas écrire, deviennent `null`.
        fn from(value: &Value) -> serde_json::Value {
            match value {
                Value::Null => serde_json::Value::Null,
                Value::Bool(flag) => (*flag).into(),
                Value::Int(int) => match (int.to_i64(), int.to_string().parse::<u64>()) {
                    (Some(small), _) => small.into(),
                    (None, Ok(unsigned)) => unsigned.into(),
                    (None, Err(_)) => int.to_f64().into(),
                },
                Value::Float(float) => (*float).into(),
                Value::String(text) => serde_json::Value::String(text.to_string()),
                Value::Array(items) => items.iter().map(serde_json::Value::from).collect(),
                Value::Object(members) => {
                    members.iter().map(|(k, v)| (k.to_string(), serde_json::Value::from(v))).collect()
                }
            }
        }
    }
}
