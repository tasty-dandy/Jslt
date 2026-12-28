//! Lecture et écriture de JSON.
//!
//! Module propre au moteur plutôt qu'une bibliothèque générique pour trois
//! raisons : les entiers y sont exacts quelle que soit leur taille, `1` et `1.0`
//! restent distincts, et l'ordre des clés est celui du document.

use std::fmt::{self, Write};
use std::sync::Arc;

use crate::int::Int;
use crate::pytext;
use crate::value::{MAX_DEPTH, Object, Value};

/// Erreur de lecture, localisée.
#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    /// Description de l'erreur.
    pub message: String,
    /// Ligne, à partir de 1.
    pub line: usize,
    /// Colonne, à partir de 1.
    pub column: usize,
    /// Position en caractères, à partir de 0.
    pub position: usize,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: line {} column {} (char {})", self.message, self.line, self.column, self.position)
    }
}

impl std::error::Error for ParseError {}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
}

type Read<T> = Result<T, ParseError>;

/// Lit un document JSON complet.
pub fn parse(text: &str) -> Read<Value> {
    let mut reader = Reader { text, at: 0, depth: 0 };
    if text.starts_with('\u{feff}') {
        return Err(reader.error("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0));
    }
    reader.spaces();
    let value = reader.value()?;
    reader.spaces();
    if reader.at < text.len() {
        return Err(reader.error("Extra data", reader.at));
    }
    Ok(value)
}

impl Reader<'_> {
    fn error(&self, message: &str, at: usize) -> ParseError {
        let before = &self.text[..at];
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        ParseError {
            message: message.into(),
            line: before.matches('\n').count() + 1,
            column: before[line_start..].chars().count() + 1,
            position: before.chars().count(),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Read<Value> {
        let start = self.at;
        match self.peek() {
            Some(b'"') => {
                self.at += 1;
                Ok(Value::String(self.string()?))
            }
            Some(open @ (b'{' | b'[')) => {
                if self.depth >= MAX_DEPTH {
                    return Err(self.error("Too many nested levels", start));
                }
                self.depth += 1;
                self.at += 1;
                let value = if open == b'{' { self.object()? } else { self.array()? };
                self.depth -= 1;
                Ok(value)
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => {
                for (word, value) in [
                    ("null", Value::Null),
                    ("true", Value::Bool(true)),
                    ("false", Value::Bool(false)),
                    ("NaN", Value::Float(f64::NAN)),
                    ("Infinity", Value::Float(f64::INFINITY)),
                ] {
                    if self.text[start..].starts_with(word) {
                        self.at += word.len();
                        return Ok(value);
                    }
                }
                Err(self.error("Expecting value", start))
            }
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        self.at - start
    }

    fn number(&mut self) -> Read<Value> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
            if self.text[self.at..].starts_with("Infinity") {
                self.at += "Infinity".len();
                return Ok(Value::Float(f64::NEG_INFINITY));
            }
        }
        if self.peek() == Some(b'0') {
            self.at += 1;
        } else if self.digits() == 0 {
            self.at = start;
            return Err(self.error("Expecting value", start));
        }
        let mut float = false;
        let whole = self.at;
        if self.peek() == Some(b'.') {
            self.at += 1;
            if self.digits() == 0 {
                self.at = whole;
            } else {
                float = true;
            }
        }
        let mark = self.at;
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if self.digits() == 0 {
                self.at = mark;
            } else {
                float = true;
            }
        }
        let text = &self.text[start..self.at];
        let value =
            if float { text.parse().ok().map(Value::Float) } else { Int::parse_radix(text, 10).map(Value::Int) };
        value.ok_or_else(|| self.error("Expecting value", start))
    }

    fn array(&mut self) -> Read<Value> {
        let mut items: Vec<Value> = Vec::new();
        self.spaces();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Value::from(items));
        }
        loop {
            self.spaces();
            items.push(self.value()?);
            self.spaces();
            match self.peek() {
                Some(b',') => {
                    let comma = self.at;
                    self.at += 1;
                    self.spaces();
                    if self.peek() == Some(b']') {
                        return Err(self.error("Illegal trailing comma before end of array", comma));
                    }
                }
                Some(b']') => {
                    self.at += 1;
                    return Ok(Value::from(items));
                }
                _ => return Err(self.error("Expecting ',' delimiter", self.at)),
            }
        }
    }

    fn object(&mut self) -> Read<Value> {
        let mut members = Object::new();
        self.spaces();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Value::from(members));
        }
        loop {
            if self.peek() != Some(b'"') {
                let message = "Expecting property name enclosed in double quotes";
                return Err(self.error(message, self.at));
            }
            self.at += 1;
            let key = self.string()?;
            self.spaces();
            if self.peek() != Some(b':') {
                return Err(self.error("Expecting ':' delimiter", self.at));
            }
            self.at += 1;
            self.spaces();
            let value = self.value()?;
            members.insert(key, value);
            self.spaces();
            match self.peek() {
                Some(b',') => {
                    let comma = self.at;
                    self.at += 1;
                    self.spaces();
                    if self.peek() == Some(b'}') {
                        return Err(self.error("Illegal trailing comma before end of object", comma));
                    }
                }
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Value::from(members));
                }
                _ => return Err(self.error("Expecting ',' delimiter", self.at)),
            }
        }
    }

    /// Contenu d'une chaîne, guillemet ouvrant déjà consommé.
    fn string(&mut self) -> Read<Arc<str>> {
        let open = self.at - 1;
        let mut out = String::new();
        loop {
            let start = self.at;
            while self.peek().is_some_and(|b| b != b'"' && b != b'\\' && b >= 0x20) {
                self.at += 1;
            }
            out.push_str(&self.text[start..self.at]);
            match self.peek() {
                None => return Err(self.error("Unterminated string starting at", open)),
                Some(b'"') => {
                    self.at += 1;
                    return Ok(Arc::from(out));
                }
                Some(b'\\') => {
                    let escape = self.at;
                    self.at += 1;
                    let Some(kind) = self.peek() else {
                        return Err(self.error("Unterminated string starting at", open));
                    };
                    if kind == b'u' {
                        self.at += 1;
                        out.push(self.unicode(escape)?);
                        continue;
                    }
                    out.push(match kind {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        _ => return Err(self.error("Invalid \\escape", escape)),
                    });
                    self.at += 1;
                }
                Some(_) => return Err(self.error("Invalid control character at", self.at)),
            }
        }
    }

    fn hex4(&mut self, escape: usize) -> Read<u32> {
        let digits = self.text.get(self.at..self.at + 4);
        match digits.filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit())) {
            Some(digits) => {
                self.at += 4;
                Ok(u32::from_str_radix(digits, 16).unwrap_or(0))
            }
            None => Err(self.error("Invalid \\uXXXX escape", escape + 1)),
        }
    }

    /// Un demi-codet isolé n'a pas de représentation en UTF-8 : il devient `U+FFFD`.
    fn unicode(&mut self, escape: usize) -> Read<char> {
        let high = self.hex4(escape)?;
        if (0xd800..0xdc00).contains(&high) && self.text[self.at..].starts_with("\\u") {
            let mark = self.at;
            self.at += 2;
            let low = self.hex4(mark)?;
            if (0xdc00..0xe000).contains(&low) {
                let code = 0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00);
                return Ok(char::from_u32(code).unwrap_or('\u{fffd}'));
            }
            self.at = mark;
        }
        Ok(char::from_u32(high).unwrap_or('\u{fffd}'))
    }
}

/// Style d'écriture.
struct Style {
    key: &'static str,
    indent: Option<usize>,
}

/// JSON compact (`{"a":1}`), caractères non ASCII conservés.
pub fn compact(value: &Value) -> String {
    render(value, &Style { key: ":", indent: None })
}

/// JSON indenté de deux espaces.
pub fn pretty(value: &Value) -> String {
    render(value, &Style { key: ": ", indent: Some(2) })
}

/// Chaîne JSON, caractères non ASCII conservés.
pub(crate) fn quote(text: &str) -> String {
    let mut out = String::new();
    write_string(&mut out, text);
    out
}

fn render(value: &Value, style: &Style) -> String {
    let mut out = String::new();
    write_value(&mut out, value, style, 0);
    out
}

fn newline(out: &mut String, style: &Style, depth: usize) {
    if let Some(size) = style.indent {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', size * depth));
    }
}

fn write_value(out: &mut String, value: &Value, style: &Style, depth: usize) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Int(int) => {
            let _ = write!(out, "{int}");
        }
        Value::Float(float) => out.push_str(&match *float {
            f if f.is_nan() => "NaN".into(),
            f64::INFINITY => "Infinity".into(),
            f64::NEG_INFINITY => "-Infinity".into(),
            f => pytext::float_repr(f),
        }),
        Value::String(text) => write_string(out, text),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                newline(out, style, depth + 1);
                write_value(out, item, style, depth + 1);
            }
            newline(out, style, depth);
            out.push(']');
        }
        Value::Object(members) if members.is_empty() => out.push_str("{}"),
        Value::Object(members) => {
            out.push('{');
            for (index, (key, item)) in members.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                newline(out, style, depth + 1);
                write_string(out, key);
                out.push_str(style.key);
                write_value(out, item, style, depth + 1);
            }
            newline(out, style, depth);
            out.push('}');
        }
    }
}

fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_order_and_number_kind() {
        let text = r#"{"b":1,"a":[1.0,-2,123456789012345678901234567890],"é":"\n\"x"}"#;
        assert_eq!(compact(&parse(text).unwrap()), text);
    }

    #[test]
    fn errors_are_located() {
        for (text, message) in [
            ("", "Expecting value: line 1 column 1 (char 0)"),
            ("{\n \"a\" 1}", "Expecting ':' delimiter: line 2 column 6 (char 7)"),
            ("[1,]", "Illegal trailing comma before end of array: line 1 column 3 (char 2)"),
            ("1 2", "Extra data: line 1 column 3 (char 2)"),
            ("\"é", "Unterminated string starting at: line 1 column 1 (char 0)"),
        ] {
            assert_eq!(parse(text).unwrap_err().to_string(), message);
        }
    }

    #[test]
    fn hostile_nesting_is_refused() {
        assert!(parse(&"[".repeat(100_000)).is_err());
    }

    #[test]
    fn surrogates() {
        assert_eq!(parse(r#""\ud83d\ude00\ud800""#).unwrap(), Value::from("😀\u{fffd}"));
    }
}
