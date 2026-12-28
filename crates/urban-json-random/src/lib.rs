//! Plugin urban-json : données aléatoires (les 25 fonctions `getrandom_*`).
//!
//! Le tirage vient du générateur du système, cryptographique : il convient aux
//! mots de passe. Les noms de fonction d'origine sont conservés, y compris
//! `getrandom_datatime`.

mod bank;
mod naughty;
mod pattern;

use std::net::{Ipv4Addr, Ipv6Addr};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use fake::Fake;
use fake::faker::{address::en as address, internet::en as internet, lorem::en as lorem, name::en as name};
use jiff::ToSpan;
use jiff::civil::date;
pub use naughty::NAUGHTY_STRINGS;
use rand::seq::IndexedRandom;
use rand::{Rng, RngExt};
use urban_json::support::{str_repr, to_f64, to_i64, to_int};
use urban_json::{Args, Context, Error, FunctionInfo, FunctionRegistry, Result, Value};

/// Longueur au-delà de laquelle un texte ou un tirage binaire est refusé.
const MAX_LENGTH: i64 = 10_000_000;

/// Drapeau explicite : `true`, ou le texte « true ».
fn is_true(value: &Value) -> bool {
    value.as_bool().unwrap_or_else(|| value.as_str().is_some_and(|text| text.trim().eq_ignore_ascii_case("true")))
}

fn or_default(value: &Value, default: i64) -> Result<i64> {
    if value.is_null() { Ok(default) } else { to_i64(value) }
}

fn integer(function: &str, args: &Args<'_>, (lowest, highest): (i64, i64)) -> Result<Value> {
    let outside = || Error::new(format!("{function} : bornes hors de l'étendue du type [{lowest}, {highest}]"));
    let bound = |index: usize, default: i64, shift: i64| {
        let value = args.get(index);
        let bound = if value.is_null() { Some(default) } else { to_int(value)?.to_i64() };
        let shift = if is_true(args.get(index + 1)) { shift } else { 0 };
        bound.and_then(|bound| bound.checked_add(shift)).filter(|b| (lowest..=highest).contains(b)).ok_or_else(outside)
    };
    let (low, high) = (bound(0, 0, 1)?, bound(2, highest, -1)?);
    if low > high {
        return Err(Error::new(format!("{function} : intervalle vide (minimum {low} > maximum {high})")));
    }
    Ok(Value::from(rand::rng().random_range(low..=high)))
}

fn real(function: &str, args: &Args<'_>, single: bool) -> Result<Value> {
    let bound =
        |index: usize, default: f64| if args.get(index).is_null() { Ok(default) } else { to_f64(args.get(index)) };
    let (low, high) = (bound(0, 0.0)?, bound(2, 1.0)?);
    let (low_excluded, high_excluded) = (is_true(args.get(1)), is_true(args.get(3)));
    let empty = || Error::new(format!("{function} : intervalle vide (minimum {low}, maximum {high})"));
    if !(low <= high && (high - low).is_finite()) {
        return Err(empty());
    }
    // Un intervalle peut n'avoir aucun nombre représentable entre ses bornes
    // exclues : le tirage est borné pour ne pas tourner sans fin.
    for _ in 0..1000 {
        let mut value = low + (high - low) * rand::rng().random::<f64>();
        if single {
            value = format!("{value:.6e}").parse().unwrap_or(value);
        }
        let inside = if low_excluded { value > low } else { value >= low };
        if inside && if high_excluded { value < high } else { value <= high } {
            return Ok(Value::Float(value));
        }
    }
    if low_excluded || high_excluded { Err(empty()) } else { Ok(Value::Float(low)) }
}

/// Longueur tirée entre deux bornes ; par défaut de `low` à `low + 5`.
fn length(function: &str, low: i64, high: &Value) -> Result<usize> {
    let high = or_default(high, low.saturating_add(5))?;
    if low < 0 || low > high || high > MAX_LENGTH {
        return Err(Error::new(format!("{function} : intervalle de longueur invalide ({low}, {high})")));
    }
    Ok(rand::rng().random_range(low..=high) as usize)
}

fn pick(characters: &[char]) -> char {
    characters.choose(&mut rand::rng()).copied().unwrap_or_default()
}

fn text(args: &Args<'_>) -> Result<Value> {
    let pattern = args.get(2).to_text();
    if !pattern.is_empty() {
        return pattern::generate(&pattern).map(Value::from);
    }
    // 0 vaut « non précisé ».
    let given = |value: &Value| Ok(if to_i64(value)? == 0 { Value::Null } else { value.clone() });
    let low = or_default(&given(args.get(0))?, 1)?;
    let length = length("getrandom_string", low, &given(args.get(1))?)?;
    let letters: Vec<char> = ('a'..='z').chain('A'..='Z').chain('0'..='9').collect();
    let with_space: Vec<char> = letters.iter().copied().chain([' ']).collect();
    // Pas d'espace en tête ni en fin : la longueur reste exacte une fois rogné.
    let character = |i: usize| pick(if i == 0 || i + 1 == length { &letters } else { &with_space });
    Ok(Value::from((0..length).map(character).collect::<String>()))
}

fn date_time() -> String {
    let start = date(1970, 1, 1).at(0, 0, 0, 0);
    let seconds =
        start.until((jiff::Unit::Second, date(2050, 12, 31).at(23, 59, 59, 0))).map_or(0, |s| s.get_seconds());
    let moment = start.checked_add(rand::rng().random_range(0..=seconds).seconds()).unwrap_or(start);
    moment.strftime("%Y-%m-%dT%H:%M:%S").to_string()
}

fn time_span() -> String {
    let millis = rand::rng().random_range(0..86_400_000u32);
    let seconds = millis / 1000;
    format!("{:02}:{:02}:{:02}.{:03}", seconds / 3600, seconds / 60 % 60, seconds % 60, millis % 1000)
}

fn binary(args: &Args<'_>) -> Result<Value> {
    let mut bytes = vec![0; length("getrandom_binary", or_default(args.get(0), 1)?, args.get(1))?];
    rand::rng().fill_bytes(&mut bytes);
    Ok(Value::from(STANDARD.encode(bytes)))
}

fn mac_number(value: &Value, default: u64) -> Result<u64> {
    let text = value.to_text();
    if text.is_empty() {
        return Ok(default);
    }
    let digits = text.replace([':', '-'], "");
    let valid = digits.len() == 12 && digits.bytes().all(|b| b.is_ascii_hexdigit());
    let number = valid.then(|| u64::from_str_radix(&digits, 16).ok()).flatten();
    number.ok_or_else(|| Error::new(format!("getrandom_macaddress : adresse MAC invalide {}", str_repr(&text))))
}

fn mac_address(args: &Args<'_>) -> Result<Value> {
    let (low, high) = (mac_number(args.get(0), 0)?, mac_number(args.get(1), (1 << 48) - 1)?);
    if low > high {
        return Err(Error::new("getrandom_macaddress : intervalle vide (minimum > maximum)"));
    }
    let bytes = rand::rng().random_range(low..=high).to_be_bytes();
    let pairs: Vec<String> = bytes[2..].iter().map(|byte| format!("{byte:02X}")).collect();
    Ok(Value::from(pairs.join(":")))
}

fn lorem_ipsum(args: &Args<'_>) -> Result<Value> {
    let count = to_i64(args.get(0))?.max(1);
    if count > 100_000 {
        return Err(Error::new(format!("getrandom_lipsum : trop de paragraphes ({count})")));
    }
    let paragraph = |_| {
        let sentences: Vec<String> = lorem::Sentences(3..6).fake();
        sentences.join(" ")
    };
    Ok(Value::from((0..count).map(paragraph).collect::<Vec<_>>().join("\n")))
}

fn password(args: &Args<'_>) -> Result<Value> {
    const ALPHABET: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890&é'(-è_çà)=$ù%*µ,?;:/.?'";
    let length = match to_i64(args.get(1))? {
        0 => 12,
        length if (1..=MAX_LENGTH).contains(&length) => length,
        length => return Err(Error::new(format!("getrandom_password : longueur invalide ({length})"))),
    };
    let alphabet: Vec<char> = ALPHABET.chars().collect();
    Ok(Value::from((0..length).map(|_| pick(&alphabet)).collect::<String>()))
}

fn in_list(args: &Args<'_>) -> Value {
    args.get(0).as_array().and_then(|items| items.choose(&mut rand::rng()).cloned()).unwrap_or_default()
}

fn full_name() -> String {
    format!("{} {}", name::FirstName().fake::<String>(), name::LastName().fake::<String>())
}

type Generator = fn(&mut Context<'_>, &Args<'_>) -> Result<Value>;

/// Signature, générateur, description en français et en anglais.
const FUNCTIONS: [(&str, &str, Generator, &str, &str); 25] = [
    (
        "getrandom_integer(minimum, exclusive_minimum, maximum, exclusive_maximum)",
        "int",
        |_, args| integer("getrandom_integer", args, (i32::MIN as i64, i32::MAX as i64)),
        "Entier aléatoire 32 bits (minimum, exclusiveMinimum, maximum, exclusiveMaximum ; bornes exclues si les drapeaux valent true)",
        "Random 32-bit integer (minimum, exclusiveMinimum, maximum, exclusiveMaximum; bounds excluded when the flags are true)",
    ),
    (
        "getrandom_long(minimum, exclusive_minimum, maximum, exclusive_maximum)",
        "int",
        |_, args| integer("getrandom_long", args, (i64::MIN, i64::MAX)),
        "Entier aléatoire 64 bits (minimum, exclusiveMinimum, maximum, exclusiveMaximum ; bornes exclues si les drapeaux valent true)",
        "Random 64-bit integer (minimum, exclusiveMinimum, maximum, exclusiveMaximum; bounds excluded when the flags are true)",
    ),
    (
        "getrandom_short(minimum, exclusive_minimum, maximum, exclusive_maximum)",
        "int",
        |_, args| integer("getrandom_short", args, (i16::MIN as i64, i16::MAX as i64)),
        "Entier aléatoire 16 bits (minimum, exclusiveMinimum, maximum, exclusiveMaximum ; bornes exclues si les drapeaux valent true)",
        "Random 16-bit integer (minimum, exclusiveMinimum, maximum, exclusiveMaximum; bounds excluded when the flags are true)",
    ),
    (
        "getrandom_byte(minimum, exclusive_minimum, maximum, exclusive_maximum)",
        "int",
        |_, args| integer("getrandom_byte", args, (0, 255)),
        "Entier aléatoire de 0 à 255 (minimum, exclusiveMinimum, maximum, exclusiveMaximum ; bornes exclues si les drapeaux valent true)",
        "Random integer from 0 to 255 (minimum, exclusiveMinimum, maximum, exclusiveMaximum; bounds excluded when the flags are true)",
    ),
    (
        "getrandom_double(minimum, exclusive_minimum, maximum, exclusive_maximum)",
        "float",
        |_, args| real("getrandom_double", args, false),
        "Décimal aléatoire, [0, 1) par défaut (minimum, exclusiveMinimum, maximum, exclusiveMaximum ; bornes exclues si les drapeaux valent true)",
        "Random decimal, [0, 1) by default (minimum, exclusiveMinimum, maximum, exclusiveMaximum; bounds excluded when the flags are true)",
    ),
    (
        "getrandom_float(minimum, exclusive_minimum, maximum, exclusive_maximum)",
        "float",
        |_, args| real("getrandom_float", args, true),
        "Décimal aléatoire en simple précision (minimum, exclusiveMinimum, maximum, exclusiveMaximum ; bornes exclues si les drapeaux valent true)",
        "Random single-precision decimal (minimum, exclusiveMinimum, maximum, exclusiveMaximum; bounds excluded when the flags are true)",
    ),
    (
        "getrandom_string(min_length, max_length, pattern)",
        "str",
        |_, args| text(args),
        "Texte aléatoire (lettres, chiffres, espaces) de min_length à max_length caractères, ou conforme au motif regex",
        "Random text (letters, digits, spaces) of min_length to max_length characters, or matching the regex pattern",
    ),
    (
        "getrandom_datatime()",
        "str",
        |_, _| Ok(Value::from(date_time())),
        "Date et heure aléatoires entre 1970 et 2050, en ISO 8601",
        "Random date and time between 1970 and 2050, in ISO 8601",
    ),
    (
        "getrandom_timespan()",
        "str",
        |_, _| Ok(Value::from(time_span())),
        "Durée aléatoire de moins d'un jour, au format hh:mm:ss.fff",
        "Random duration of less than a day, as hh:mm:ss.fff",
    ),
    (
        "getrandom_email()",
        "str",
        |_, _| Ok(Value::from(internet::SafeEmail().fake::<String>())),
        "Adresse e-mail aléatoire",
        "Random email address",
    ),
    (
        "getrandom_ipv4()",
        "str",
        |_, _| Ok(Value::from(Ipv4Addr::from_bits(rand::rng().random()).to_string())),
        "Adresse IPv4 aléatoire",
        "Random IPv4 address",
    ),
    (
        "getrandom_ipv6()",
        "str",
        |_, _| Ok(Value::from(Ipv6Addr::from_bits(rand::rng().random()).to_string().to_uppercase())),
        "Adresse IPv6 aléatoire, en majuscules",
        "Random IPv6 address, in uppercase",
    ),
    (
        "getrandom_binary(min_length, max_length)",
        "str",
        |_, args| binary(args),
        "Octets aléatoires de min_length à max_length, encodés en Base64",
        "Random bytes, min_length to max_length of them, Base64-encoded",
    ),
    (
        "getrandom_boolean()",
        "bool",
        |_, _| Ok(Value::Bool(rand::rng().random())),
        "Booléen aléatoire, true ou false",
        "Random boolean, true or false",
    ),
    (
        "getrandom_city()",
        "str",
        |_, _| Ok(Value::from(address::CityName().fake::<String>())),
        "Nom de ville aléatoire",
        "Random city name",
    ),
    (
        "getrandom_country()",
        "str",
        |_, _| Ok(Value::from(address::CountryName().fake::<String>())),
        "Nom de pays aléatoire",
        "Random country name",
    ),
    (
        "getrandom_lastname()",
        "str",
        |_, _| Ok(Value::from(name::LastName().fake::<String>())),
        "Nom de famille aléatoire",
        "Random last name",
    ),
    (
        "getrandom_firstname()",
        "str",
        |_, _| Ok(Value::from(name::FirstName().fake::<String>())),
        "Prénom aléatoire",
        "Random first name",
    ),
    (
        "getrandom_fullname()",
        "str",
        |_, _| Ok(Value::from(full_name())),
        "Prénom et nom aléatoires",
        "Random first and last name",
    ),
    (
        "getrandom_iban(country_code_iso2, include_iban, include_bban)",
        "str",
        |_, args| bank::iban(args),
        "IBAN valide aléatoire pour un pays ISO (FR, DE, GB…) ; BBAN si include_bban vaut true et include_iban false",
        "Random valid IBAN for an ISO country (FR, DE, GB…); BBAN when include_bban is true and include_iban false",
    ),
    (
        "getrandom_macaddress(minimum, maximum)",
        "str",
        |_, args| mac_address(args),
        "Adresse MAC aléatoire (AA:BB:…), éventuellement entre deux adresses minimum et maximum",
        "Random MAC address (AA:BB:…), optionally between a minimum and a maximum address",
    ),
    (
        "getrandom_lipsum(paragraphs)",
        "str",
        |_, args| lorem_ipsum(args),
        "Texte lorem ipsum de n paragraphes (1 par défaut)",
        "Lorem ipsum text of n paragraphs (1 by default)",
    ),
    (
        "getrandom_naughtystrings()",
        "str",
        |_, _| Ok(Value::from(NAUGHTY_STRINGS.choose(&mut rand::rng()).copied())),
        "Chaîne piégeuse pour les tests (Unicode, injection, formats limites)",
        "Tricky string for tests (Unicode, injection, edge formats)",
    ),
    (
        "getrandom_in_list(items)",
        "Any",
        |_, args| Ok(in_list(args)),
        "Élément tiré au hasard dans un tableau (null s'il est vide)",
        "Element drawn at random from an array (null when empty)",
    ),
    (
        "getrandom_password(token, length)",
        "str",
        |_, args| password(args),
        "Mot de passe aléatoire de length caractères (12 par défaut) ; le 1er argument est ignoré",
        "Random password of length characters (12 by default); the 1st argument is ignored",
    ),
];

/// Ajoute les 25 fonctions `getrandom_*` à un registre.
pub fn register(registry: &mut FunctionRegistry) {
    for (signature, returns, generator, french, english) in FUNCTIONS {
        registry.register(FunctionInfo::new(signature, generator).returns(returns).describe(french, english));
    }
}
