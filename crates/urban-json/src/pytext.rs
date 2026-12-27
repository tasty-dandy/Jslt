//! Texte des nombres et des valeurs, règles de découpe et de casse.
//!
//! Le langage définit ces textes au caractère près (`0.1 + 0.2` rend
//! `0.30000000000000004`, un message cite `'Lyon'`) : ils ressortent dans les
//! documents produits, donc ils ne dépendent pas des choix d'affichage de Rust.

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::error::{Error, Result};
use crate::int::Int;
use crate::value::Value;

/// Écriture la plus courte d'un flottant qui se relit à l'identique.
pub fn float_repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if (-4..16).contains(&exponent) {
        let plain = format!("{value}");
        return if plain.contains('.') { plain } else { plain + ".0" };
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.abs())
}

/// Forme citée d'une valeur, pour les messages.
pub fn write_repr(out: &mut String, value: &Value) {
    match value {
        Value::Null => out.push_str("None"),
        Value::Bool(_) | Value::Int(_) | Value::Float(_) => out.push_str(&value.to_text()),
        Value::String(text) => out.push_str(&str_repr(text)),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_repr(out, item);
            }
            out.push(']');
        }
        Value::Object(members) => {
            out.push('{');
            for (index, (key, item)) in members.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                out.push_str(&str_repr(key));
                out.push_str(": ");
                write_repr(out, item);
            }
            out.push('}');
        }
    }
}

/// Chaîne citée : guillemets simples, sauf si le texte n'en porte que de simples.
pub fn str_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if is_printable(c) => out.push(c),
            c => {
                let code = c as u32;
                out.push_str(&match code {
                    0..=0xff => format!("\\x{code:02x}"),
                    0x100..=0xffff => format!("\\u{code:04x}"),
                    _ => format!("\\U{code:08x}"),
                });
            }
        }
    }
    out.push(quote);
    out
}

fn is_printable(c: char) -> bool {
    if c.is_ascii() {
        return (' '..='~').contains(&c);
    }
    use GeneralCategory::*;
    !matches!(
        get_general_category(c),
        Control | Format | Surrogate | PrivateUse | Unassigned | LineSeparator | ParagraphSeparator | SpaceSeparator
    )
}

/// Espace au sens du langage : celui d'Unicode, plus les séparateurs `\x1c`–`\x1f`.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// Rogne les espaces aux deux bouts.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// Chiffre décimal d'un caractère, toutes écritures confondues (`٣` vaut 3).
fn decimal_digit(c: char) -> Option<u32> {
    if c.is_ascii() {
        return c.to_digit(10);
    }
    if get_general_category(c) != GeneralCategory::DecimalNumber {
        return None;
    }
    // Les chiffres d'une écriture forment des blocs de dix qui commencent à zéro.
    let mut value = 0;
    let mut code = c as u32;
    while value < 9 {
        match char::from_u32(code - 1) {
            Some(previous) if get_general_category(previous) == GeneralCategory::DecimalNumber => {
                code -= 1;
                value += 1;
            }
            _ => break,
        }
    }
    Some(value)
}

/// Vrai pour un chiffre décimal, quelle que soit l'écriture.
pub fn is_digit(c: char) -> bool {
    decimal_digit(c).is_some()
}

/// Vrai si le texte est non vide et fait uniquement de chiffres.
pub fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(is_digit)
}

/// Normalise un nombre écrit en texte : espaces rognés, `1_000` accepté, chiffres
/// ramenés à l'ASCII.
fn normalize_number(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut previous_digit = false;
    let mut chars = strip(text).chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            // Un souligné n'est admis qu'entre deux chiffres.
            if !previous_digit || !chars.peek().is_some_and(|n| n.is_ascii_hexdigit() || is_digit(*n)) {
                return None;
            }
            previous_digit = false;
            continue;
        }
        match decimal_digit(c) {
            Some(digit) => out.push(char::from_digit(digit, 10)?),
            None => out.push(c),
        }
        previous_digit = c.is_ascii_hexdigit() || is_digit(c);
    }
    Some(out)
}

/// Lit un entier décimal.
pub fn parse_int(text: &str) -> Option<Int> {
    Int::parse_radix(&normalize_number(text)?, 10)
}

/// Lit un entier dans une base de 2 à 36 ; le préfixe `0x`, `0b` ou `0o` est admis.
pub fn parse_int_radix(text: &str, radix: u32) -> Option<Int> {
    let text = normalize_number(text)?;
    let body = match radix {
        16 => text.strip_prefix("0x"),
        2 => text.strip_prefix("0b"),
        8 => text.strip_prefix("0o"),
        _ => None,
    };
    Int::parse_radix(body.unwrap_or(&text), radix)
}

/// Lit un flottant (`1e3`, `.5`, `inf`, `nan` compris).
pub fn parse_float(text: &str) -> Option<f64> {
    normalize_number(text)?.parse().ok()
}

/// Entier d'un flottant déjà arrondi, ou l'erreur qui nomme l'impossibilité.
pub fn float_to_int(value: f64) -> Result<Int> {
    if value.is_nan() {
        return Err(Error::value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::overflow("cannot convert float infinity to integer"));
    }
    Ok(Int::from_f64(value).unwrap_or(Int::ZERO))
}

/// Flottant d'un entier, ou l'erreur de dépassement.
pub fn int_to_float(value: &Int) -> Result<f64> {
    value.to_f64().ok_or_else(|| Error::overflow("int too large to convert to float"))
}

/// Sous-chaîne par positions de caractères, bornes tolérantes.
pub fn char_slice(text: &str, start: usize, end: usize) -> &str {
    if start >= end {
        return "";
    }
    let from = text.char_indices().nth(start).map_or(text.len(), |(i, _)| i);
    let rest = &text[from..];
    let to = rest.char_indices().nth(end - start).map_or(rest.len(), |(i, _)| i);
    &rest[..to]
}

/// Nombre de caractères d'un texte.
pub fn char_len(text: &str) -> usize {
    text.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_print_like_the_reference() {
        for (value, text) in [
            (1.0, "1.0"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e16, "1e+16"),
            (123456789012345680.0, "1.2345678901234568e+17"),
            (9999999999999998.0, "9999999999999998.0"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (-0.0, "-0.0"),
            (1.5e300, "1.5e+300"),
        ] {
            assert_eq!(float_repr(value), text);
        }
    }

    #[test]
    fn numbers_read_from_text() {
        assert_eq!(parse_int(" 1_000 ").unwrap().to_i64(), Some(1000));
        assert_eq!(parse_int("٣٤").unwrap().to_i64(), Some(34));
        assert!(parse_int("1__0").is_none());
        assert!(parse_int("12.5").is_none());
        assert_eq!(parse_float(".5"), Some(0.5));
        assert!(parse_float("").is_none());
    }

    #[test]
    fn strings_are_quoted() {
        assert_eq!(str_repr("a"), "'a'");
        assert_eq!(str_repr("l'an"), "\"l'an\"");
        assert_eq!(str_repr("'\"\n\u{a0}"), "'\\'\"\\n\\xa0'");
    }
}
