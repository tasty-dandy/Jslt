//! Sémantique des opérateurs.
//!
//! Le **type de l'opérande gauche** décide de la conversion du droit :
//! `"a" + 1` rend `"a1"`, `1 + "2"` rend `3`.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::ast::Operator;
use crate::error::{Error, Result};
use crate::int::Int;
use crate::pytext;
use crate::value::Value;

/// Nombre d'une valeur : `null` vaut 0, un booléen 0 ou 1, un texte se lit.
/// `None` si la valeur n'en est pas un.
pub(crate) fn number_of(value: &Value) -> Option<Value> {
    match value {
        Value::Null => Some(Value::Int(Int::ZERO)),
        Value::Bool(flag) => Some(Value::from(*flag as i64)),
        Value::Int(_) | Value::Float(_) => Some(value.clone()),
        Value::String(text) => {
            pytext::parse_int(text).map(Value::Int).or_else(|| pytext::parse_float(text).map(Value::Float))
        }
        Value::Array(_) | Value::Object(_) => None,
    }
}

fn to_number(value: &Value) -> Result<Value> {
    number_of(value).ok_or_else(|| {
        let what =
            if value.is_container() { "valeur non convertible en nombre" } else { "conversion numérique impossible" };
        Error::new(format!("{what} : {}", value.repr()))
    })
}

/// Booléen d'une valeur : `"true"` / `"false"` se lisent, le reste vaut par sa
/// présence (texte ou conteneur non vide, nombre non nul).
pub fn to_bool(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Int(int) => !int.is_zero(),
        Value::Float(float) => *float != 0.0,
        Value::String(text) => match pytext::strip(text).to_lowercase().as_str() {
            "true" => true,
            "false" => false,
            _ => !text.is_empty(),
        },
        Value::Array(items) => !items.is_empty(),
        Value::Object(members) => !members.is_empty(),
    }
}

/// Négation.
pub(crate) fn not(value: &Value) -> Value {
    Value::Bool(!to_bool(value))
}

/// Égalité du langage (`==`), pilotée par le type de gauche.
pub fn equal(left: &Value, right: &Value) -> Result<bool> {
    Ok(match left {
        Value::Null => right.is_null(),
        Value::Bool(flag) => *flag == to_bool(right),
        Value::String(text) => **text == *right.to_text(),
        Value::Int(_) | Value::Float(_) => *left == to_number(right)?,
        Value::Array(a) => match right {
            Value::Array(b) if a.len() == b.len() => all_equal(a.iter().zip(b.iter()))?,
            _ => false,
        },
        Value::Object(a) => match right {
            Value::Object(b) if a.len() == b.len() && a.keys().all(|k| b.contains_key(k)) => {
                all_equal(a.iter().map(|(k, v)| (v, &b[k])))?
            }
            _ => false,
        },
    })
}

fn all_equal<'v>(pairs: impl Iterator<Item = (&'v Value, &'v Value)>) -> Result<bool> {
    for (a, b) in pairs {
        if !equal(a, b)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Applique un opérateur. `??` n'évalue sa droite qu'au besoin : l'évaluateur
/// s'en charge, ici elle est déjà connue.
pub fn apply(operator: Operator, left: &Value, right: &Value) -> Result<Value> {
    compute(operator, left, right).map_err(|error| match error {
        // Une opération impossible doit rester lisible et rattrapable par `trydefault`.
        Error::Runtime { kind: "ZeroDivisionError", .. } => {
            Error::new(format!("division par zéro : {} {} {}", left.repr(), operator.name(), right.repr()))
        }
        Error::Runtime { kind: "ValueError" | "TypeError", message } => Error::new(format!(
            "opération impossible : {} {} {} ({message})",
            left.repr(),
            operator.name(),
            right.repr()
        )),
        other => other,
    })
}

fn compute(operator: Operator, left: &Value, right: &Value) -> Result<Value> {
    use Operator::*;
    match operator {
        Coalesce => Ok(if left.is_null() { right.clone() } else { left.clone() }),
        Equal => equal(left, right).map(Value::Bool),
        NotEqual => equal(left, right).map(|same| Value::Bool(!same)),
        And => Ok(Value::Bool(to_bool(left) && to_bool(right))),
        Or => Ok(Value::Bool(to_bool(left) || to_bool(right))),
        Add => add(left, right),
        Greater | GreaterOrEqual | Less | LessOrEqual => {
            refuse_container(
                operator,
                left,
                right,
                Some("l'ordre entre conteneurs est celui de sort(), pas celui des opérateurs"),
            )?;
            if !left.is_number() {
                return Ok(Value::Bool(false));
            }
            let order = left.natural_cmp(&to_number(right)?);
            Ok(Value::Bool(order.is_some_and(|order| match operator {
                Greater => order == Ordering::Greater,
                GreaterOrEqual => order.is_ge(),
                Less => order == Ordering::Less,
                _ => order.is_le(),
            })))
        }
        Subtract | Multiply | Divide | Modulo | Xor | BitAnd | BitOr => {
            refuse_container(operator, left, right, None)?;
            if !left.is_number() {
                return Ok(Value::Bool(false));
            }
            let right = to_number(right)?;
            match operator {
                Subtract => subtract(left, &right),
                Multiply => multiply(left, &right),
                Divide => match (left, &right) {
                    // Entre entiers, le quotient est tronqué vers zéro.
                    (Value::Int(_), Value::Int(_)) => pytext::float_to_int(divide(left, &right)?).map(Value::Int),
                    _ => divide(left, &right).map(Value::Float),
                },
                Modulo => modulo(left, &right),
                _ => {
                    let (a, b) = (integer(left)?, integer(&right)?);
                    Ok(Value::Int(match operator {
                        Xor => a.bitxor(&b),
                        BitAnd => a.bitand(&b),
                        _ => a.bitor(&b),
                    }))
                }
            }
        }
    }
}

/// Un opérateur sans réponse juste sur un conteneur le refuse : rendre `false`
/// serait une réponse, donc une erreur invisible.
fn refuse_container(operator: Operator, left: &Value, right: &Value, hint: Option<&str>) -> Result<()> {
    let kind = match (left, right) {
        (Value::Array(_), _) => "tableau",
        (Value::Object(_), _) => "objet",
        (_, Value::Array(_)) => "tableau",
        (_, Value::Object(_)) => "objet",
        _ => return Ok(()),
    };
    let message = format!("opérateur {operator} inapplicable à un {kind}");
    Err(Error::new(match hint {
        Some(hint) => format!("{message} : {hint}"),
        None => message,
    }))
}

fn add(left: &Value, right: &Value) -> Result<Value> {
    match left {
        Value::String(text) => Ok(Value::from(format!("{text}{}", right.to_text()))),
        Value::Int(_) | Value::Float(_) => sum(left, &to_number(right)?),
        Value::Array(items) => match right {
            Value::Array(others) => {
                let mut all = items.clone();
                Arc::make_mut(&mut all).extend(others.iter().cloned());
                Ok(Value::Array(all))
            }
            _ => Err(Error::new(
                "opérateur + entre un tableau et une valeur : pour ajouter un élément, union([tableau, [valeur]])",
            )),
        },
        Value::Object(_) => Err(Error::new("opérateur + entre deux objets : utiliser merge(gauche, droite)")),
        Value::Null | Value::Bool(_) => Ok(Value::Bool(false)),
    }
}

// --- arithmétique sur des nombres, partagée avec les fonctions -------------

fn floats(left: &Value, right: &Value) -> Result<(f64, f64)> {
    Ok((float(left)?, float(right)?))
}

/// Flottant d'un nombre.
pub(crate) fn float(value: &Value) -> Result<f64> {
    match value {
        Value::Int(int) => pytext::int_to_float(int),
        Value::Float(float) => Ok(*float),
        other => Err(Error::type_error(format!("nombre attendu, reçu : {}", other.repr()))),
    }
}

/// Entier d'un nombre, tronqué vers zéro.
pub(crate) fn integer(value: &Value) -> Result<Int> {
    match value {
        Value::Int(int) => Ok(int.clone()),
        Value::Float(float) => pytext::float_to_int(*float),
        other => Err(Error::type_error(format!("nombre attendu, reçu : {}", other.repr()))),
    }
}

pub(crate) fn sum(left: &Value, right: &Value) -> Result<Value> {
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => Ok(Value::Int(a.add(b))),
        _ => floats(left, right).map(|(a, b)| Value::Float(a + b)),
    }
}

pub(crate) fn subtract(left: &Value, right: &Value) -> Result<Value> {
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => Ok(Value::Int(a.sub(b))),
        _ => floats(left, right).map(|(a, b)| Value::Float(a - b)),
    }
}

pub(crate) fn multiply(left: &Value, right: &Value) -> Result<Value> {
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => Ok(Value::Int(a.mul(b))),
        _ => floats(left, right).map(|(a, b)| Value::Float(a * b)),
    }
}

/// Quotient réel.
pub(crate) fn divide(left: &Value, right: &Value) -> Result<f64> {
    if let (Value::Int(a), Value::Int(b)) = (left, right)
        && !b.is_zero()
    {
        return a.true_div(b).ok_or_else(|| Error::overflow("integer division result too large for a float"));
    }
    let (a, b) = floats(left, right)?;
    if b == 0.0 { Err(zero_division()) } else { Ok(a / b) }
}

/// Reste du signe du diviseur.
pub(crate) fn modulo(left: &Value, right: &Value) -> Result<Value> {
    if let (Value::Int(a), Value::Int(b)) = (left, right) {
        return a.modulo(b).map(Value::Int).ok_or_else(zero_division);
    }
    let (a, b) = floats(left, right)?;
    if b == 0.0 {
        return Err(zero_division());
    }
    let rest = a % b;
    Ok(Value::Float(if rest == 0.0 {
        0f64.copysign(b)
    } else if (rest < 0.0) != (b < 0.0) {
        rest + b
    } else {
        rest
    }))
}

fn zero_division() -> Error {
    Error::runtime("ZeroDivisionError", "division by zero")
}
