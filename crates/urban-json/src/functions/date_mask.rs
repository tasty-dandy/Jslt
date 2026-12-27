//! Masques de date (`dd/MM/yyyy HH:mm`), en écriture et en lecture.

use super::calendar::{Fields, Moment};
use super::culture::{Culture, culture};
use super::prelude::*;
use crate::pytext::{is_digit, parse_int, str_repr};

/// Morceau d'un masque.
enum Piece {
    Literal(String),
    /// Lettre et nombre de répétitions.
    Token(char, usize),
}

pub(super) fn unsupported(mask: &str, why: &str) -> Error {
    Error::new(format!("masque de format non pris en charge : {} ({why})", str_repr(mask)))
}

/// Sépare les textes entre guillemets ou échappés (`true`) des autres caractères.
pub(super) fn split_literals(mask: &str) -> Result<Vec<(bool, String)>> {
    let mut parts = Vec::new();
    let mut rest = mask.chars();
    while let Some(c) = rest.next() {
        match c {
            '\'' | '"' => {
                let (literal, after) =
                    rest.as_str().split_once(c).ok_or_else(|| unsupported(mask, "guillemet non fermé"))?;
                parts.push((true, literal.to_string()));
                rest = after.chars();
            }
            '\\' => match rest.next() {
                Some(next) => parts.push((true, next.to_string())),
                None => parts.push((false, c.to_string())),
            },
            c => parts.push((false, c.to_string())),
        }
    }
    Ok(parts)
}

/// Répétitions admises d'une lettre de masque.
fn longest(letter: char) -> usize {
    match letter {
        'd' | 'M' => 4,
        'f' | 'F' => 7,
        'h' | 'H' | 'm' | 's' | 't' => 2,
        'y' => 5,
        'z' => 3,
        'K' => 1,
        _ => 0,
    }
}

/// Un masque d'une seule lettre désigne un format standard de la culture.
fn standard(letter: &str, culture: &Culture) -> Option<String> {
    let Culture { short_date, long_date, short_time, long_time, .. } = culture;
    Some(match letter {
        "d" => short_date.to_string(),
        "D" => long_date.to_string(),
        "t" => short_time.to_string(),
        "T" => long_time.to_string(),
        "f" => format!("{long_date} {short_time}"),
        "F" => format!("{long_date} {long_time}"),
        "g" => format!("{short_date} {short_time}"),
        "G" => format!("{short_date} {long_time}"),
        "s" => "yyyy'-'MM'-'dd'T'HH':'mm':'ss".into(),
        "u" => "yyyy'-'MM'-'dd' 'HH':'mm':'ss'Z'".into(),
        "o" | "O" => "yyyy'-'MM'-'dd'T'HH':'mm':'ss'.'fffffff".into(),
        _ => return None,
    })
}

fn pieces(pattern: &str, culture: &Culture) -> Result<Vec<Piece>> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut open = false;
    for (literal, text) in split_literals(pattern)? {
        let letter = text.chars().next().unwrap_or(' ');
        if literal || longest(letter) == 0 {
            pieces.push(Piece::Literal(if text == "/" && !literal { culture.date_separator.into() } else { text }));
            open = false;
            continue;
        }
        match pieces.last_mut() {
            Some(Piece::Token(last, size)) if open && *last == letter && *size < longest(letter) => *size += 1,
            _ => pieces.push(Piece::Token(letter, 1)),
        }
        open = true;
    }
    Ok(pieces)
}

/// Écrit une date selon un masque.
pub(super) fn format_with_mask(moment: &Moment, mask: &str, culture: &Culture) -> Result<String> {
    let pattern = if mask.chars().count() == 1 {
        standard(mask, culture).ok_or_else(|| unsupported(mask, "format de date standard inconnu"))?
    } else {
        mask.to_string()
    };
    let fields = moment.fields();
    let mut out = String::new();
    for piece in pieces(&pattern, culture)? {
        match piece {
            Piece::Literal(text) => out.push_str(&text),
            Piece::Token(letter, size) => out.push_str(&token(moment, &fields, letter, size, culture)),
        }
    }
    Ok(out)
}

fn token(moment: &Moment, fields: &Fields, letter: char, size: usize, culture: &Culture) -> String {
    let padded = |value: i64| format!("{value:0size$}");
    match (letter, size) {
        ('y', 1 | 2) => padded(fields.year % 100),
        ('y', _) => padded(fields.year),
        ('M', 4) => culture.months[fields.month as usize - 1].into(),
        ('M', 3) => culture.months_abbr[fields.month as usize - 1].into(),
        ('M', _) => padded(fields.month),
        ('d', 4) => culture.days[moment.weekday() as usize].into(),
        ('d', 3) => culture.days_abbr[moment.weekday() as usize].into(),
        ('d', _) => padded(fields.day),
        ('H', _) => padded(fields.hour),
        ('h', _) => padded((fields.hour + 11) % 12 + 1),
        ('m', _) => padded(fields.minute),
        ('s', _) => padded(fields.second),
        ('f', _) => format!("{:06}0", fields.micro)[..size].into(),
        ('F', _) => format!("{:06}0", fields.micro)[..size].trim_end_matches('0').into(),
        ('t', _) => {
            let designator = if fields.hour < 12 { culture.am } else { culture.pm };
            if size == 1 { designator.chars().take(1).collect() } else { designator.into() }
        }
        ('K', _) => match moment.offset() {
            None => String::new(),
            Some(0) => "Z".into(),
            Some(offset) => offset_text(offset, 3),
        },
        _ => offset_text(moment.offset().unwrap_or(0), size),
    }
}

fn offset_text(offset: i32, size: usize) -> String {
    let minutes = offset.div_euclid(60);
    let sign = if minutes < 0 { '-' } else { '+' };
    let (hours, minutes) = (minutes.abs() / 60, minutes.abs() % 60);
    if size >= 3 { format!("{sign}{hours:02}:{minutes:02}") } else { format!("{sign}{hours:0size$}") }
}

/// Année d'une écriture à un ou deux chiffres : 00–49 sont 2000–2049.
pub(super) fn full_year(year: i64, digits: usize) -> i64 {
    match (digits, year) {
        (3.., _) => year,
        (_, ..=49) => 2000 + year,
        _ => 1900 + year,
    }
}

/// Lit une date écrite selon un masque.
pub(super) fn parse_with_mask(text: &str, mask: &str, culture_name: &Value) -> Result<Moment> {
    let culture = culture(culture_name)?;
    let unknown = |why: &str| Error::new(format!("masque de date non pris en charge : {} ({why})", str_repr(mask)));
    let pattern = if mask.chars().count() == 1 {
        standard(mask, culture).ok_or_else(|| unknown("standard inconnu"))?
    } else {
        mask.to_string()
    };
    let pieces = pieces(&pattern, culture)?;
    let has = |wanted: char| pieces.iter().any(|piece| matches!(piece, Piece::Token(letter, _) if *letter == wanted));
    if has('t') && culture.am.is_empty() && culture.pm.is_empty() {
        return Err(Error::new(format!(
            "masque {} : la culture ne connaît pas AM/PM, utiliser 'HH' plutôt que 'h'/'tt'",
            str_repr(mask)
        )));
    }
    let mut read = Reading::default();
    if !read.pieces(text, &pieces, culture) {
        return Err(Error::new(format!("date {} non conforme au masque {}", str_repr(text), str_repr(mask))));
    }
    if read.half {
        let Some(afternoon) = read.afternoon else {
            return Err(Error::new(format!("masque {} : 'h' (12 h) sans désignateur 't'/'tt'", str_repr(mask))));
        };
        read.fields.hour = match (read.fields.hour, afternoon) {
            (12, false) => 0,
            (hour, true) if hour != 12 => hour + 12,
            (hour, _) => hour,
        };
    }
    read.fields.moment(read.offset).map_err(|why| Error::new(format!("date invalide : {} ({why})", str_repr(text))))
}

/// Date en cours de lecture.
#[derive(Clone, Copy)]
struct Reading {
    fields: Fields,
    /// L'heure lue est sur douze heures.
    half: bool,
    afternoon: Option<bool>,
    offset: Option<i32>,
}

impl Default for Reading {
    fn default() -> Self {
        Reading {
            fields: Fields { year: 1970, month: 1, day: 1, hour: 0, minute: 0, second: 0, micro: 0 },
            half: false,
            afternoon: None,
            offset: None,
        }
    }
}

impl Reading {
    /// Lit les morceaux un à un ; revient sur une lecture trop gourmande.
    fn pieces(&mut self, text: &str, pieces: &[Piece], culture: &Culture) -> bool {
        let Some((piece, rest)) = pieces.split_first() else { return text.is_empty() };
        let before = *self;
        match piece {
            Piece::Literal(literal) => {
                without_prefix(text, literal).is_some_and(|text| self.pieces(text, rest, culture))
            }
            Piece::Token(letter, size) => candidates(*letter, *size, text, culture).into_iter().any(|length| {
                *self = before;
                let (raw, after) = text.split_at(length);
                self.set(*letter, *size, raw, culture) && self.pieces(after, rest, culture)
            }),
        }
    }

    fn set(&mut self, letter: char, size: usize, raw: &str, culture: &Culture) -> bool {
        let number = || parse_int(raw).and_then(|n| n.to_i64()).unwrap_or(0);
        let fields = &mut self.fields;
        match (letter, size) {
            ('y', _) => fields.year = full_year(number(), size),
            ('M', 3 | 4) => {
                let same = |name: &&str| name.to_lowercase() == raw.to_lowercase();
                let position =
                    culture.months.iter().position(same).or_else(|| culture.months_abbr.iter().position(same));
                fields.month = position.map_or(0, |position| position as i64 + 1);
            }
            ('M', _) => fields.month = number(),
            ('d', 1 | 2) => fields.day = number(),
            ('H', _) => fields.hour = number(),
            ('h', _) => {
                fields.hour = number();
                self.half = true;
            }
            ('m', _) => fields.minute = number(),
            ('s', _) => fields.second = number(),
            ('f' | 'F', _) => {
                let digits: String = raw.chars().chain("000000".chars()).take(6).collect();
                fields.micro = parse_int(&digits).and_then(|n| n.to_i64()).unwrap_or(0);
            }
            ('t', _) => self.afternoon = Some(without_prefix(culture.pm, raw).is_some()),
            ('z' | 'K', _) if raw.is_empty() => {}
            ('z' | 'K', _) if raw.eq_ignore_ascii_case("z") => self.offset = Some(0),
            ('z' | 'K', _) => {
                let (hours, minutes) = raw[1..].split_once(':').unwrap_or((&raw[1..], "0"));
                let part = |text: &str| parse_int(text).and_then(|n| n.to_i64()).unwrap_or(0) as i32;
                let seconds = (part(hours) * 60 + part(minutes)) * 60;
                self.offset = Some(if raw.starts_with('-') { -seconds } else { seconds });
            }
            _ => {}
        }
        true
    }
}

/// Reste d'un texte après un préfixe, sans égard à la casse.
fn without_prefix<'t>(text: &'t str, prefix: &str) -> Option<&'t str> {
    let mut rest = text.chars();
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    prefix.chars().all(|wanted| rest.next().is_some_and(|c| same(c, wanted))).then_some(rest.as_str())
}

/// Longueurs, en octets, que peut occuper un jeton en tête de `text`, les plus
/// longues d'abord.
fn candidates(letter: char, size: usize, text: &str, culture: &Culture) -> Vec<usize> {
    let digits = |counts: std::ops::RangeInclusive<usize>, from: usize| -> Vec<usize> {
        let mut ends = vec![from];
        ends.extend(
            text[from..].char_indices().take_while(|(_, c)| is_digit(*c)).map(|(at, c)| from + at + c.len_utf8()),
        );
        counts.rev().filter_map(|count| ends.get(count).copied()).collect()
    };
    let names = |names: &[&str]| -> Vec<usize> {
        let mut names = names.to_vec();
        names.sort_by_key(|name| std::cmp::Reverse(name.chars().count()));
        names.iter().filter_map(|name| Some(text.len() - without_prefix(text, name)?.len())).collect()
    };
    let signed = text.starts_with(['+', '-']);
    let offset = || {
        let hours = digits(2..=2, 1);
        let colon = hours.first().copied().filter(|at| text[*at..].starts_with(':'));
        colon.map(|at| digits(2..=2, at + 1)).unwrap_or_default()
    };
    match (letter, size) {
        ('y', 1) => digits(1..=2, 0),
        ('y' | 'f', _) => digits(size..=size, 0),
        ('F', _) => digits(0..=size, 0),
        ('M', 4) => names(&culture.months),
        ('M', 3) => names(&culture.months_abbr),
        ('d', 4) => names(&culture.days),
        ('d', 3) => names(&culture.days_abbr),
        ('M' | 'd' | 'H' | 'h' | 'm' | 's', 2) => digits(2..=2, 0),
        ('M' | 'd' | 'H' | 'h' | 'm' | 's', _) => digits(1..=2, 0),
        ('t', 1) => {
            let first = |name: &'static str| &name[..name.chars().next().map_or(0, char::len_utf8)];
            names(&[first(culture.am), first(culture.pm)])
        }
        ('t', _) => names(&[culture.am, culture.pm]),
        ('z', 3) if signed => offset(),
        ('z', size) if signed => digits(size..=2, 1),
        ('z', _) => Vec::new(),
        ('K', _) => {
            let mut lengths = if text.starts_with(['Z', 'z']) { vec![1] } else { Vec::new() };
            if signed {
                lengths.extend(offset());
            }
            lengths.push(0);
            lengths
        }
        _ => Vec::new(),
    }
}
