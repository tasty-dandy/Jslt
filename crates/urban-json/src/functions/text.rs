//! Fonctions de texte. Longueurs et positions se comptent en caractères.

use super::prelude::*;
use crate::pytext::{char_len, char_slice, is_digit, is_space, str_repr, strip};

/// Texte d'un argument déclaré `str` : autre chose est une faute d'appel.
fn text_argument<'v>(args: &'v Args<'_>, index: usize, name: &str) -> Result<&'v str> {
    let value = args.get(index);
    value.as_str().ok_or_else(|| Error::new(format!("{name} attend un texte, reçu : {}", value.repr())))
}

fn upper(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::from(text.to_uppercase())))
}

fn lower(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::from(text.to_lowercase())))
}

/// Rogne un texte : les blancs, ou tout caractère de `characters` s'il est donné.
fn trimmed(args: &Args<'_>, start: bool, end: bool) -> Result<Value> {
    let characters = args.get(1).to_text();
    let drop = |c: char| if characters.is_empty() { is_space(c) } else { characters.contains(c) };
    on_string(args.get(0), |mut text| {
        if start {
            text = text.trim_start_matches(drop);
        }
        if end {
            text = text.trim_end_matches(drop);
        }
        Ok(Value::from(text))
    })
}

fn trim(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    trimmed(args, true, true)
}

fn trimstart(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    trimmed(args, true, false)
}

fn trimend(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    trimmed(args, false, true)
}

/// Seul le premier caractère du séparateur compte ; `splitstring` prend le texte entier.
fn split(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(match args.get(0) {
        Value::Null => Value::Null,
        Value::String(text) => match args.get(1).to_text().chars().next() {
            Some(separator) => Value::array(text.split(separator)),
            None => Value::array([text.clone()]),
        },
        _ => Value::from(Vec::<Value>::new()),
    })
}

fn splitstring(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let cuts = if args.get(2).is_null() { -1 } else { to_i64(args.get(2))? };
    let separator = args.get(1).to_text();
    on_string(args.get(0), |text| {
        Ok(match usize::try_from(cuts) {
            _ if separator.is_empty() => Value::array([text]),
            Ok(cuts) => Value::array(text.splitn(cuts.saturating_add(1), &*separator)),
            Err(_) => Value::array(text.split(&*separator)),
        })
    })
}

fn startswith(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::Bool(text.starts_with(text_argument(args, 1, "startswith")?))))
}

fn endswith(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::Bool(text.ends_with(text_argument(args, 1, "endswith")?))))
}

fn stringcontains(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::Bool(text.contains(text_argument(args, 1, "stringcontains")?))))
}

/// Rang rendu à un template : `-1` si rien n'a été trouvé.
fn rank(position: Option<usize>) -> Value {
    position.map_or(Value::from(-1i64), Value::from)
}

fn indexof(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let start = to_i64(args.get(2))?;
    if let Value::Array(items) = args.get(0) {
        let from = clamp_position(start, items.len());
        let found = items[from..].iter().position(|item| compare(item, args.get(1)).is_eq());
        return Ok(rank(found.map(|position| from + position)));
    }
    on_string(args.get(0), |text| {
        let length = char_len(text);
        if start > length as i64 {
            return Ok(rank(None));
        }
        let from = clamp_position(start, length);
        let tail = char_slice(text, from, length);
        Ok(rank(tail.find(&*args.get(1).to_text()).map(|at| from + char_len(&tail[..at]))))
    })
}

fn lastindexof(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    if let Value::Array(items) = args.get(0) {
        return Ok(rank(items.iter().rposition(|item| compare(item, args.get(1)).is_eq())));
    }
    on_string(args.get(0), |text| Ok(rank(text.rfind(&*args.get(1).to_text()).map(|at| char_len(&text[..at])))))
}

/// Remplissage jusqu'à la longueur voulue, avec le premier caractère donné.
fn padding(args: &Args<'_>, text: &str) -> Result<String> {
    let missing = text_size(to_i64(args.get(1))?)?.saturating_sub(char_len(text));
    let fill = args.get(2).to_text().chars().next().unwrap_or(' ');
    Ok(std::iter::repeat_n(fill, missing).collect())
}

fn padleft(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::from(padding(args, text)? + text)))
}

fn padright(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::from(text.to_string() + &padding(args, text)?)))
}

fn stringlength(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::from(args.get(0).as_str().map_or(0, char_len)))
}

fn substring(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let start = to_i64(args.get(1))?;
    let size = match args.get(2) {
        Value::Null => usize::MAX,
        length => usize::try_from(to_i64(length)?)
            .map_err(|_| Error::new(format!("longueur négative interdite pour substring : {}", length.repr())))?,
    };
    on_string(args.get(0), |text| {
        let first = clamp_position(start, char_len(text));
        Ok(Value::from(char_slice(text, first, first.saturating_add(size))))
    })
}

fn replace(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let needle = args.get(1).to_text();
    on_string(args.get(0), |text| {
        if needle.is_empty() {
            return Ok(Value::from(text));
        }
        Ok(Value::from(text.replace(&*needle, &args.get(2).to_text())))
    })
}

fn repeat(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let times = to_i64(args.get(1))?.max(0);
    on_string(args.get(0), |text| {
        text_size(times.saturating_mul(text.len() as i64))?;
        Ok(Value::from(if text.is_empty() { String::new() } else { text.repeat(times as usize) }))
    })
}

/// Majuscule à chaque lettre que n'en précède aucune autre.
fn titlecase(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| {
        let mut out = String::with_capacity(text.len());
        let mut inside = false;
        for c in text.chars() {
            let letter = c.is_alphanumeric() && !is_digit(c);
            if letter && !inside {
                out.extend(c.to_uppercase());
            } else {
                out.push(c);
            }
            inside = letter;
        }
        Ok(Value::from(out))
    })
}

/// Tronque à `length` caractères suffixe compris, sans couper un mot si possible.
fn shorten(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let suffix = if args.get(2).is_null() { "…".into() } else { args.get(2).to_text() };
    let size = usize::try_from(to_i64(args.get(1))?).unwrap_or(0);
    let room = size.checked_sub(char_len(&suffix)).filter(|room| *room > 0).ok_or_else(|| {
        Error::new(format!(
            "longueur insuffisante pour shorten : {} (doit dépasser le suffixe {})",
            args.get(1).repr(),
            str_repr(&suffix)
        ))
    })?;
    on_string(args.get(0), |text| {
        if char_len(text) <= size {
            return Ok(Value::from(text));
        }
        let mut kept = char_slice(text, 0, room);
        let cuts_word = text[kept.len()..].chars().next().is_some_and(|c| !is_space(c));
        if cuts_word && strip(kept).contains(' ') {
            let end = kept.trim_end_matches(is_space).rfind(' ').unwrap_or(kept.len());
            kept = &kept[..end];
        }
        Ok(Value::from(format!("{}{suffix}", kept.trim_end_matches(is_space))))
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("endswith(token, txt: str = \"\")", endswith).describe("Vrai si le texte se termine par txt", "True when the text ends with txt"),
        FunctionInfo::new("indexof(token, txt = \"\", start = 0)", indexof).describe("Position (à partir de 0) de la première occurrence dans un texte ou un tableau, -1 si absent ; start cherche à partir de cette position", "Position (from 0) of the first occurrence in a text or an array, -1 when absent; start searches from that position"),
        FunctionInfo::new("lastindexof(token, txt = \"\")", lastindexof).describe("Position (à partir de 0) de la dernière occurrence dans un texte ou un tableau, -1 si absent", "Position (from 0) of the last occurrence in a text or an array, -1 when absent"),
        FunctionInfo::new("lower(token)", lower).describe("Texte en minuscules (null reste null, une non-chaîne donne false)", "Text in lower case (null stays null, a non-string gives false)"),
        FunctionInfo::new("padleft(token, length: int = 0, charset: str = \" \")", padleft).describe("Complète le texte à gauche jusqu'à length avec le 1er caractère de charset (espace par défaut)", "Pads the text on the left up to length with the 1st character of charset (space by default)"),
        FunctionInfo::new("padright(token, length: int = 0, charset: str = \" \")", padright).describe("Complète le texte à droite jusqu'à length avec le 1er caractère de charset (espace par défaut)", "Pads the text on the right up to length with the 1st character of charset (space by default)"),
        FunctionInfo::new("repeat(token, count = 0)", repeat).describe("Répète le texte count fois (0 ou négatif : chaîne vide)", "Repeats the text count times (0 or negative: empty string)"),
        FunctionInfo::new("replace(token, search, replacement)", replace).describe("Remplace toutes les occurrences de search par replacement", "Replaces every occurrence of search with replacement"),
        FunctionInfo::new("shorten(token, length, suffix)", shorten).describe("Raccourcit un texte à length caractères au plus, suffixe compris (… par défaut)", "Shortens a text to length characters at most, suffix included (… by default)"),
        FunctionInfo::new("split(token, charset: str = \"\")", split).describe("Découpe un texte en tableau sur le premier caractère de charset (séparateur entier : splitstring)", "Cuts a text into an array on the first character of charset (whole separator: splitstring)"),
        FunctionInfo::new("splitstring(token, separator, limit)", splitstring).describe("Découpe un texte sur un séparateur complet (plusieurs caractères), au plus limit fois", "Cuts a text on a whole separator (several characters), at most limit times"),
        FunctionInfo::new("startswith(token, txt: str = \"\")", startswith).describe("Vrai si le texte commence par txt", "True when the text starts with txt"),
        FunctionInfo::new("stringcontains(token, contain_str: str = \"\")", stringcontains).describe("Vrai si le texte contient contain_str", "True when the text holds contain_str"),
        FunctionInfo::new("stringlenght(token)", stringlength).describe("Nombre de caractères d'un texte — orthographe d'origine, fautive, conservée : voir stringlength", "Number of characters of a text — original, misspelled name kept: see stringlength").returns("int"),
        FunctionInfo::new("stringlength(token)", stringlength).describe("Nombre de caractères d'un texte (0 pour null ou une non-chaîne)", "Number of characters of a text (0 for null or a non-string)").returns("int"),
        FunctionInfo::new("substring(token, start = 0, length)", substring).describe("Extrait length caractères à partir de start (start négatif = depuis la fin, length absente = jusqu'au bout)", "Extracts length characters from start (negative start = from the end, length absent = to the end)"),
        FunctionInfo::new("titlecase(token)", titlecase).describe("Met en majuscule la première lettre de chaque mot, sans toucher au reste", "Upper-cases the first letter of every word, leaving the rest alone"),
        FunctionInfo::new("trim(token, txt: str | None)", trim).describe("Retire les espaces en début et fin, ou les caractères de txt s'il est donné", "Removes the spaces at both ends, or the characters of txt when it is given"),
        FunctionInfo::new("trimend(token, txt)", trimend).describe("Retire les espaces en fin, ou les caractères de txt", "Removes the trailing spaces, or the characters of txt"),
        FunctionInfo::new("trimstart(token, txt)", trimstart).describe("Retire les espaces en début, ou les caractères de txt", "Removes the leading spaces, or the characters of txt"),
        FunctionInfo::new("upper(token)", upper).describe("Texte en majuscules (null reste null, une non-chaîne donne false)", "Text in upper case (null stays null, a non-string gives false)"),
    ]
}
