//! Rejoue les cas enregistrés sur l'implémentation d'origine, en Python.
//!
//! Chaque ligne de `golden/core.jsonl` porte un template, une source et ce que
//! le moteur d'origine en a fait : résultat, ou nature et message de l'erreur.

use urban_json::{DebugOptions, Error, Options, Template, Value};

fn text<'v>(case: &'v Value, name: &str) -> &'v str {
    case.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn debug_options(case: &Value) -> DebugOptions {
    let items = |name: &str| case.get(name).and_then(Value::as_array).cloned().unwrap_or_default();
    let max_steps = case.get("max_steps").and_then(Value::as_i64);
    DebugOptions {
        break_functions: items("break_functions").iter().map(|name| name.to_text().to_string()).collect(),
        break_lines: items("break_lines").iter().filter_map(|line| Some(line.as_i64()? as usize)).collect(),
        max_steps: max_steps.map_or(DebugOptions::default().max_steps, |steps| steps as usize),
    }
}

fn run(case: &Value) -> Result<Value, Error> {
    let source = case.get("source").cloned().unwrap_or_default();
    let options = Options { parameters: case.get("parameters"), ..Options::default() };
    let template = Template::parse(text(case, "template"))?;
    match text(case, "kind") {
        "transform" => template.transform_with(&source, options),
        "render" => template.render_with(&source, options).map(Value::from),
        "to_source" => Ok(Value::from(template.to_source())),
        "debug" => Ok(template.debug(&source, options, &debug_options(case)).to_value()),
        other => panic!("cas de nature inconnue : {other}"),
    }
}

/// Message sans la fin que l'original emprunte à une bibliothèque Python.
fn own_part(message: &str) -> &str {
    const BORROWED: [(&str, &str); 4] = [
        ("motif regex invalide", "' : "),
        ("chemin JSONPath invalide", "' : "),
        ("date invalide", "' ("),
        ("to_csv attend", " reçu : "),
    ];
    let found = BORROWED.iter().find(|(start, _)| message.starts_with(start));
    found.and_then(|(_, end)| message.split_once(end)).map_or(message, |(own, _)| own)
}

/// Écart entre l'attendu et l'obtenu, `None` s'ils concordent.
fn mismatch(case: &Value) -> Option<String> {
    let obtained = run(case);
    let expected = case.get("result");
    let same = match (&obtained, expected) {
        (Ok(value), Some(expected)) => value.to_json() == expected.to_json(),
        (Err(error), None) if error.kind() == text(case, "error") => {
            // Le détail d'une erreur de syntaxe est propre à chaque analyseur.
            error.kind() == "JsltSyntaxError" || own_part(&error.to_string()) == own_part(text(case, "message"))
        }
        _ => false,
    };
    (!same).then(|| {
        let expected =
            expected.map_or_else(|| format!("{} : {}", text(case, "error"), text(case, "message")), Value::to_json);
        let obtained = obtained.map_or_else(|error| format!("{} : {error}", error.kind()), |value| value.to_json());
        format!("{} {}\n  attendu : {expected}\n  obtenu  : {obtained}", text(case, "kind"), text(case, "template"))
    })
}

#[test]
fn behaves_like_the_original() {
    let cases = include_str!("golden/core.jsonl");
    let mismatches: Vec<String> = cases.lines().filter_map(|line| mismatch(&Value::parse(line).unwrap())).collect();
    assert!(mismatches.is_empty(), "{} écart(s) :\n{}", mismatches.len(), mismatches.join("\n"));
}

/// `today` dépend du jour : elle ne peut pas être enregistrée avec les autres cas.
#[test]
fn today_is_the_current_day_at_midnight() {
    let template = Template::parse(r#"{ "now": now(), "today": today(), "utc": [now(true), today(true)] }"#).unwrap();
    // Minuit peut passer entre deux appels : le second essai tranche.
    let holds = || {
        let result = template.transform(&Value::Null).unwrap();
        let read = |value: &Value| value.as_str().unwrap().to_string();
        let utc = result.get("utc").unwrap().as_array().unwrap();
        let day = |now: String| format!("{}T00:00:00", &now[..10]);
        read(result.get("today").unwrap()) == day(read(result.get("now").unwrap()))
            && read(&utc[1]) == day(read(&utc[0])) + "+00:00"
    };
    assert!(holds() || holds());
}

#[test]
fn describes_the_same_functions() {
    let expected = Value::parse(include_str!("golden/catalog.json")).unwrap();
    let catalog = urban_json::FunctionRegistry::builtin().catalog();
    let expected = expected.as_array().unwrap();
    let catalog = catalog.as_array().unwrap();
    for (function, expected) in catalog.iter().zip(expected.iter()) {
        assert_eq!(function.to_json(), expected.to_json());
    }
    assert_eq!(catalog.len(), expected.len());
}
