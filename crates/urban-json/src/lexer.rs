//! Découpage d'un template en jetons.
//!
//! La grammaire d'origine applique deux règles qu'on garde ici : le plus long
//! jeton gagne, et un nom collé à `:` est un nom de variable, mot-clé compris.

use crate::error::{Error, Location};

/// Nature d'un jeton.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Kind {
    /// Ponctuation ou opérateur.
    Symbol(&'static str),
    /// Mot réservé (`true`, `null`, `contains`…).
    Keyword(&'static str),
    /// Suffixe de conversion (`#integer`), sans le dièse.
    Cast(&'static str),
    /// Chaîne entre guillemets doubles.
    String,
    /// Nombre non signé.
    Number,
    /// Nombre précédé de son signe, sans espace.
    SignedNumber,
    Ident,
    /// Nom entre apostrophes (`'nom'`).
    QuotedIdent,
    /// `nom:`.
    VariableName,
    /// Texte qu'aucune règle ne reconnaît ; signalé quand l'analyse l'atteint.
    Invalid,
    End,
}

#[derive(Debug, Clone)]
pub(crate) struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
    pub location: Location,
}

impl Token<'_> {
    pub fn is(&self, symbol: &str) -> bool {
        matches!(&self.kind, Kind::Symbol(s) if *s == symbol)
    }

    pub fn is_keyword(&self, word: &str) -> bool {
        matches!(&self.kind, Kind::Keyword(w) if *w == word)
    }

    pub fn error(&self, message: String) -> Error {
        Error::Syntax {
            message,
            line: self.location.line,
            column: self.location.column,
            offending: (self.kind != Kind::End).then(|| self.text.to_string()),
        }
    }
}

/// Symboles, du plus long au plus court.
const SYMBOLS: &[&str] = &[
    "..", "==", "!=", "<=", ">=", "&&", "||", "??", "->", ".", "*", "@", ":", "#", ">", "<", "!", "+", "-", "/", "%",
    "^", "&", "|", "{", "}", "[", "]", ",", "(", ")", "$", "?", "'",
];

const KEYWORDS: &[&str] = &["in", "nin", "subsetof", "contains", "size", "empty", "true", "false", "default", "null"];

const CASTS: &[&str] = &["uri", "time", "datetime", "string", "boolean", "uuid", "integer", "decimal"];

/// Découpe tout le texte ; le dernier jeton est toujours [`Kind::End`].
pub(crate) fn tokenize(text: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut location = Location { line: 1, ..Location::default() };
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let (kind, length) = next(rest);
        let lexeme = &rest[..length];
        let chars = lexeme.chars().count();
        if let Some(kind) = kind {
            let location = Location { stop: location.start + chars - 1, ..location };
            tokens.push(Token { kind, text: lexeme, location });
        }
        for c in lexeme.chars() {
            if c == '\n' {
                location.line += 1;
                location.column = 0;
            } else {
                location.column += 1;
            }
        }
        location.start += chars;
        at += length;
    }
    location.stop = location.start;
    tokens.push(Token { kind: Kind::End, text: "<EOF>", location });
    tokens
}

/// Premier jeton d'un texte non vide : sa nature (`None` = à ignorer) et sa
/// longueur en octets.
fn next(rest: &str) -> (Option<Kind>, usize) {
    let bytes = rest.as_bytes();
    let first = bytes[0];
    if matches!(first, b' ' | b'\t' | b'\n' | b'\r') {
        let length = bytes.iter().take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r')).count();
        return (None, length);
    }
    if rest.starts_with("/*")
        && let Some(end) = rest[2..].find("*/")
    {
        return (None, end + 4);
    }
    if first == b'"' {
        return match string_length(bytes) {
            Some(length) => (Some(Kind::String), length),
            None => (Some(Kind::Invalid), rest.len()),
        };
    }
    if first == b'\'' {
        let name = ident_length(&bytes[1..]);
        if name > 0 && bytes.get(name + 1) == Some(&b'\'') {
            return (Some(Kind::QuotedIdent), name + 2);
        }
    }
    let name = ident_length(bytes);
    if name > 0 {
        if bytes.get(name) == Some(&b':') {
            return (Some(Kind::VariableName), name + 1);
        }
        let kind = KEYWORDS.iter().find(|k| **k == &rest[..name]).map_or(Kind::Ident, |k| Kind::Keyword(k));
        return (Some(kind), name);
    }
    if first.is_ascii_digit() {
        return (Some(Kind::Number), number_length(bytes));
    }
    if matches!(first, b'+' | b'-') && bytes.get(1).is_some_and(u8::is_ascii_digit) {
        return (Some(Kind::SignedNumber), 1 + number_length(&bytes[1..]));
    }
    if first == b'#'
        && let Some(cast) = CASTS.iter().find(|cast| rest[1..].starts_with(**cast))
    {
        return (Some(Kind::Cast(cast)), 1 + cast.len());
    }
    match SYMBOLS.iter().find(|s| rest.starts_with(**s)) {
        Some(symbol) => (Some(Kind::Symbol(symbol)), symbol.len()),
        None => (Some(Kind::Invalid), rest.chars().next().map_or(1, char::len_utf8)),
    }
}

fn ident_length(bytes: &[u8]) -> usize {
    match bytes.first() {
        Some(b) if b.is_ascii_alphabetic() || *b == b'_' => {
            bytes.iter().take_while(|b| b.is_ascii_alphanumeric() || **b == b'_').count()
        }
        _ => 0,
    }
}

fn integer_length(bytes: &[u8]) -> usize {
    match bytes.first() {
        Some(b'0') => 1,
        _ => digits(bytes),
    }
}

fn digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|b| b.is_ascii_digit()).count()
}

fn number_length(bytes: &[u8]) -> usize {
    let mut length = integer_length(bytes);
    if bytes.get(length) == Some(&b'.') {
        let decimals = digits(&bytes[length + 1..]);
        if decimals > 0 {
            length += 1 + decimals;
        }
    }
    if matches!(bytes.get(length), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(length + 1), Some(b'+' | b'-')));
        let exponent = integer_length(&bytes[length + 1 + sign..]);
        if exponent > 0 {
            length += 1 + sign + exponent;
        }
    }
    length
}

fn string_length(bytes: &[u8]) -> Option<usize> {
    let mut at = 1;
    loop {
        match *bytes.get(at)? {
            b'"' => return Some(at + 1),
            b'\\' => match *bytes.get(at + 1)? {
                b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => at += 2,
                b'u' if bytes.get(at + 2..at + 6)?.iter().all(u8::is_ascii_hexdigit) => at += 6,
                _ => return None,
            },
            0..=0x1f => return None,
            _ => at += 1,
        }
    }
}
