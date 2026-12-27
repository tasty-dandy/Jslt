//! Comptes bancaires : IBAN à clé de contrôle valide.

use rand::RngExt;
use urban_json::{Args, Error, Result, Value};

use super::is_true;

/// Forme du numéro de compte (BBAN) de chaque pays : `?` une lettre, `#` un chiffre.
const FORMATS: [(&str, &str); 18] = [
    ("AT", "################"),
    ("BE", "############"),
    ("CH", "#################"),
    ("CZ", "####################"),
    ("DE", "##################"),
    ("DK", "##############"),
    ("ES", "####################"),
    ("FI", "##############"),
    ("FR", "#######################"),
    ("GB", "????##############"),
    ("GR", "#######################"),
    ("IE", "????##############"),
    ("IT", "?######################"),
    ("NL", "????##########"),
    ("NO", "###########"),
    ("PL", "########################"),
    ("PT", "#####################"),
    ("SE", "####################"),
];

fn random_account(format: &str) -> String {
    let mut rng = rand::rng();
    let character = |symbol| if symbol == '?' { rng.random_range(b'A'..=b'Z') } else { rng.random_range(b'0'..=b'9') };
    format.chars().map(character).map(char::from).collect()
}

/// Reste de la division par 97 du nombre qu'épelle un compte, lettres comptées
/// de 10 (A) à 35 (Z).
pub fn checksum(text: &str) -> u32 {
    text.chars()
        .filter_map(|c| c.to_digit(36))
        .fold(0, |rest, digit| (rest * if digit < 10 { 10 } else { 100 } + digit) % 97)
}

pub fn iban(args: &Args<'_>) -> Result<Value> {
    let given = args.get(0).to_text();
    let country = if given.is_empty() { "GB".to_string() } else { given.trim().to_uppercase() };
    let Some((_, format)) = FORMATS.iter().find(|(code, _)| *code == country) else {
        let known: Vec<&str> = FORMATS.iter().map(|(code, _)| *code).collect();
        return Err(Error::new(format!(
            "getrandom_iban : pays non pris en charge {} (codes : {})",
            args.get(0).repr(),
            known.join(", ")
        )));
    };
    let account = random_account(format);
    let (include_iban, include_bban) = (args.get(1), is_true(args.get(2)));
    // L'IBAN explicitement exclu laisse le BBAN seul, sinon l'un ou l'autre.
    let excluded = !include_iban.is_null() && !is_true(include_iban);
    if include_bban && (excluded || rand::rng().random()) {
        return Ok(Value::from(account));
    }
    let key = 98 - checksum(&format!("{account}{country}00"));
    Ok(Value::from(format!("{country}{key:02}{account}")))
}
