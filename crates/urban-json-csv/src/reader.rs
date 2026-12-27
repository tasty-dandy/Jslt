//! Découpage d'un texte CSV en champs.
//!
//! Automate du module `csv` de Python (mode non strict) : un guillemet doublé
//! vaut un guillemet, un retour à la ligne est admis entre guillemets, et une
//! citation mal fermée se lit au mieux plutôt que d'échouer. Une ligne vide
//! donne un enregistrement sans champ, que les autres lecteurs sautent.

use urban_json::{Error, Result};

#[derive(Debug, Clone, Copy)]
pub struct Dialect {
    pub delimiter: char,
    pub quote: char,
    pub escape: Option<char>,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    StartRecord,
    StartField,
    Escaped,
    InField,
    InQuotes,
    EscapedInQuotes,
    QuoteInQuotes,
}

pub fn read(text: &str, dialect: Dialect) -> Result<Vec<Vec<String>>> {
    let Dialect { delimiter, quote, escape } = dialect;
    let special = [Some(delimiter), Some(quote), escape];
    let line_break = special.iter().flatten().any(|c| matches!(c, '\r' | '\n'));
    if line_break || delimiter == quote || escape == Some(delimiter) || escape == Some(quote) {
        return Err(Error::new("CSV : separator, quote et escape doivent être trois caractères distincts"));
    }
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut state = State::StartRecord;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let newline = matches!(c, '\r' | '\n');
        match state {
            State::InQuotes if Some(c) == escape => state = State::EscapedInQuotes,
            State::InQuotes if c == quote => state = State::QuoteInQuotes,
            State::InQuotes => field.push(c),
            State::EscapedInQuotes => {
                field.push(c);
                state = State::InQuotes;
            }
            State::Escaped => {
                field.push(c);
                state = State::InField;
            }
            State::QuoteInQuotes if c == quote => {
                field.push(c);
                state = State::InQuotes;
            }
            _ if newline => {
                if c == '\r' {
                    chars.next_if_eq(&'\n');
                }
                if state != State::StartRecord {
                    row.push(std::mem::take(&mut field));
                }
                rows.push(std::mem::take(&mut row));
                state = State::StartRecord;
            }
            State::StartRecord | State::StartField if c == quote => state = State::InQuotes,
            State::StartRecord | State::StartField | State::InField if Some(c) == escape => state = State::Escaped,
            _ if c == delimiter => {
                row.push(std::mem::take(&mut field));
                state = State::StartField;
            }
            _ => {
                field.push(c);
                state = State::InField;
            }
        }
    }
    if state != State::StartRecord {
        if matches!(state, State::Escaped | State::EscapedInQuotes) {
            field.push('\n');
        }
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}
