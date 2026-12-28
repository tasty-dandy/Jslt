//! Pliage Unicode : formes normales, accents, casse, identifiants d'URL.

use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization;

use super::prelude::*;
use crate::pytext::{str_repr, strip};

fn normalize(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let form = args.get(1);
    let text = form.to_text();
    let name = if form.is_null() { "C".to_string() } else { strip(&text).to_uppercase() };
    let apply: fn(&str) -> String = match name.strip_prefix("NF").unwrap_or(&name) {
        "C" => |s| s.nfc().collect(),
        "D" => |s| s.nfd().collect(),
        "KC" => |s| s.nfkc().collect(),
        "KD" => |s| s.nfkd().collect(),
        _ => {
            return Err(Error::new(format!("forme Unicode inconnue : {} (attendu : C, D, KC, KD)", str_repr(&text))));
        }
    };
    on_string(args.get(0), |s| Ok(Value::from(apply(s))))
}

fn without_accents(text: &str) -> String {
    text.nfd().filter(|c| get_general_category(*c) != GeneralCategory::NonspacingMark).nfc().collect()
}

fn deaccent(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_string(args.get(0), |text| Ok(Value::from(without_accents(text))))
}

fn foldtext(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let options = option_name(args.get(1));
    let (mut case, mut accents) = (false, false);
    for option in options.split(|c: char| c == ',' || c == '+' || crate::pytext::is_space(c)) {
        match option {
            "" => {}
            "case" => case = true,
            "accents" => accents = true,
            other => {
                return Err(Error::new(format!(
                    "option de pliage inconnue : {} (attendu : case, accents)",
                    str_repr(other)
                )));
            }
        }
    }
    // Sans option, les deux pliages.
    let both = !case && !accents;
    on_string(args.get(0), |text| {
        let text = if accents || both { without_accents(text) } else { text.to_string() };
        Ok(Value::from(if case || both { text.to_lowercase() } else { text }))
    })
}

/// Lettres latines que la décomposition Unicode ne ramène pas à l'ASCII.
fn transliterate(c: char) -> Option<&'static str> {
    Some(match c {
        'œ' => "oe",
        'æ' => "ae",
        'ß' => "ss",
        'ø' => "o",
        'ł' => "l",
        'đ' | 'ð' => "d",
        'þ' => "th",
        'ħ' => "h",
        'ŧ' => "t",
        'ŋ' => "n",
        'ı' => "i",
        'ĸ' => "k",
        _ => return None,
    })
}

fn slugify(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let separator = if args.get(1).is_null() { "-".into() } else { args.get(1).to_text() };
    on_string(args.get(0), |text| {
        let mut slug = String::new();
        let mut gap = false;
        for c in without_accents(text).to_lowercase().chars() {
            let mut buffer = [0; 4];
            let piece = transliterate(c).unwrap_or_else(|| c.encode_utf8(&mut buffer));
            if piece.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
                if std::mem::take(&mut gap) {
                    slug.push_str(&separator);
                }
                slug.push_str(piece);
            } else {
                gap = true;
            }
        }
        if gap {
            slug.push_str(&separator);
        }
        Ok(Value::from(slug.trim_matches(|c| separator.contains(c))))
    })
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("deaccent(token)", deaccent).describe(
            "Retire les diacritiques (accents, cédilles) sans toucher à la casse",
            "Removes diacritics (accents, cedillas) without touching the case",
        ),
        FunctionInfo::new("foldtext(token, options)", foldtext).describe(
            "Clef de comparaison d'un texte : minuscules sans accents par défaut, ou seulement case / accents",
            "Comparison key for a text: lowercase without accents by default, or case / accents only",
        ),
        FunctionInfo::new("normalize(token, form)", normalize).describe(
            "Normalise une chaîne Unicode : forme C (défaut), D, KC ou KD",
            "Normalizes a Unicode string: form C (default), D, KC or KD",
        ),
        FunctionInfo::new("slugify(token, separator)", slugify).describe(
            "Transforme un texte en identifiant d'URL : sans accent, en minuscules, mots joints par un tiret",
            "Turns a text into a URL identifier: no accents, lower case, words joined by a dash",
        ),
    ]
}
