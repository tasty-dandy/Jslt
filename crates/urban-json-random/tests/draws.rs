//! Les valeurs sont aléatoires : on vérifie formats, types et bornes, sur assez
//! de tirages pour rendre visible une borne fausse.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use fancy_regex::Regex;
use urban_json::{Error, FunctionRegistry, Options, Template, Value};
use urban_json_random::NAUGHTY_STRINGS;

fn run(expression: &str) -> Result<Value, Error> {
    let mut functions = FunctionRegistry::new();
    urban_json_random::register(&mut functions);
    let options = Options { functions: Some(&functions), ..Options::default() };
    let source = Value::parse(r#"{ "l": ["a", 1, { "k": 2 }], "vide": [] }"#)?;
    Ok(Template::parse(&format!("{{ \"r\": {expression} }}"))?
        .transform_with(&source, options)?
        .get("r")
        .unwrap()
        .clone())
}

fn draws(expression: &str) -> Vec<Value> {
    (0..200).map(|_| run(expression).unwrap()).collect()
}

fn texts(expression: &str) -> Vec<String> {
    draws(expression).iter().map(|value| value.as_str().unwrap().to_string()).collect()
}

fn assert_shape(expression: &str, pattern: &str) {
    let pattern = Regex::new(&format!("^(?:{pattern})$")).unwrap();
    for text in texts(expression) {
        assert!(pattern.is_match(&text).unwrap(), "{expression} : {text:?}");
    }
}

#[test]
fn integers_cover_their_range() {
    for (expression, low, high) in [
        ("getrandom_integer(1, false, 6, false)", 1, 6),
        ("getrandom_integer(1, true, 6, true)", 2, 5),
        ("getrandom_long(-5, false, 5, false)", -5, 5),
        ("getrandom_short(10, false, 12, false)", 10, 12),
        ("getrandom_byte(250, false, 255, false)", 250, 255),
    ] {
        let values: HashSet<i64> = draws(expression).iter().map(|value| value.as_i64().unwrap()).collect();
        assert_eq!(values, (low..=high).collect(), "{expression}");
    }
    for (name, high) in
        [("integer", i32::MAX as i64), ("long", i64::MAX), ("short", i16::MAX as i64), ("byte", u8::MAX as i64)]
    {
        let values = draws(&format!("getrandom_{name}()"));
        assert!(values.iter().all(|value| (0..=high).contains(&value.as_i64().unwrap())), "{name}");
    }
}

#[test]
fn reals_respect_their_bounds() {
    let inside = |expression: &str, accept: fn(f64) -> bool| {
        assert!(draws(expression).iter().all(|value| accept(value.as_f64().unwrap())), "{expression}");
    };
    inside("getrandom_double(0.5, false, 0.75, false)", |v| (0.5..=0.75).contains(&v));
    inside("getrandom_float(-1, false, 1, false)", |v| (-1.0..=1.0).contains(&v));
    inside("getrandom_double(0, true, 1, true)", |v| 0.0 < v && v < 1.0);
    assert_eq!(run("getrandom_double(2, false, 2, false)").unwrap(), Value::Float(2.0));
}

#[test]
fn impossible_requests_are_refused() {
    for expression in [
        "getrandom_integer(10, false, 1, false)",
        "getrandom_integer(3, true, 4, true)",
        "getrandom_byte(300)",
        "getrandom_long(1e30)",
        "getrandom_double(1, true, 1, false)",
        "getrandom_string(1, 2, \"(\")",
        "getrandom_string(1, 2, \"(?=a)\")",
        "getrandom_string(0, 0, \"((a{1000}){1000}){1000}\")",
        "getrandom_string(5, 2)",
        "getrandom_binary(-1, 2)",
        "getrandom_password(null, 1e15)",
        "getrandom_lipsum(1e15)",
        "getrandom_iban(\"ZZ\")",
        "getrandom_macaddress(\"xx\")",
        "getrandom_macaddress(\"00:00:00:00:00:12\", \"00:00:00:00:00:10\")",
    ] {
        let error = run(expression).unwrap_err();
        assert!(error.is_catchable() && error.to_string().starts_with("getrandom_"), "{expression} : {error}");
    }
}

#[test]
fn texts_have_the_expected_shape() {
    assert_shape("getrandom_string(3, 8)", "[A-Za-z0-9 ]{3,8}");
    assert_shape("getrandom_string()", "[A-Za-z0-9 ]{1,6}");
    assert_shape(r#"getrandom_string(0, 0, "^[A-Z]{3}-\\d{4}$")"#, "[A-Z]{3}-[0-9]{4}");
    assert_shape(r#"getrandom_string(0, 0, "(ab|c)+[é-ü]?\\w[^a-z]\\s.")"#, "(ab|c)+[é-ü]?[A-Za-z0-9_][ -`{-~] [ -~]");
    assert_shape("getrandom_password(null, 20)", ".{20}");
    assert_shape("getrandom_password(null, 0)", ".{12}");
    assert_shape("getrandom_email()", r"[^@\s]+@[^@\s]+\.[a-z]{2,}");
    assert_shape("getrandom_ipv4()", r"(\d{1,3}\.){3}\d{1,3}");
    assert_shape("getrandom_ipv6()", "[0-9A-F:.]+");
    assert_shape("getrandom_macaddress()", "([0-9A-F]{2}:){5}[0-9A-F]{2}");
    assert_shape(r#"getrandom_macaddress("00:00:00:00:00:10", "00-00-00-00-00-12")"#, "(00:){5}1[0-2]");
    assert_shape("getrandom_datatime()", r"(19[7-9]\d|20[0-5]\d)-\d\d-\d\dT\d\d:\d\d:\d\d");
    assert_shape("getrandom_timespan()", r"([01]\d|2[0-3]):[0-5]\d:[0-5]\d\.\d{3}");
    assert_shape("getrandom_lipsum(3)", r"[^\n]+\n[^\n]+\n[^\n]+");
    assert_shape("getrandom_lipsum(0)", r"[^\n]+");
    assert_shape("getrandom_fullname()", r"\S.* .*\S");
    assert_shape("getrandom_binary(1, 3)", "[A-Za-z0-9+/=]{4}");
    for name in ["firstname", "lastname", "city", "country"] {
        let values: HashSet<String> = texts(&format!("getrandom_{name}()")).into_iter().collect();
        assert!(values.len() > 3 && values.iter().all(|value| !value.trim().is_empty()), "{name}");
    }
}

#[test]
fn ibans_have_a_valid_key() {
    let countries = "AT BE CH CZ DE DK ES FI FR GB GR IE IT NL NO PL PT SE";
    for country in countries.split(' ') {
        for _ in 0..20 {
            let iban = run(&format!("getrandom_iban(\"{country}\")")).unwrap().to_text();
            assert!(iban.starts_with(country));
            let digits: String =
                iban[4..].chars().chain(iban[..4].chars()).map(|c| c.to_digit(36).unwrap().to_string()).collect();
            let rest = digits.bytes().fold(0, |rest, digit| (rest * 10 + (digit - b'0') as u32) % 97);
            assert_eq!(rest, 1, "{iban}");
        }
    }
    assert_shape("getrandom_iban(\"FR\", false, true)", r"\d{23}");
}

#[test]
fn choices() {
    assert_eq!(draws("getrandom_boolean()").iter().map(|v| v.to_json()).collect::<HashSet<_>>().len(), 2);
    let items: HashSet<String> = draws("getrandom_in_list($.l)").iter().map(|v| v.to_json()).collect();
    assert_eq!(items, ["\"a\"", "1", "{\"k\":2}"].map(String::from).into());
    for expression in ["getrandom_in_list($.vide)", "getrandom_in_list(null)", "getrandom_in_list(\"abc\")"] {
        assert!(run(expression).unwrap().is_null());
    }
    assert!(texts("getrandom_naughtystrings()").iter().all(|text| NAUGHTY_STRINGS.contains(&text.as_str())));
}
