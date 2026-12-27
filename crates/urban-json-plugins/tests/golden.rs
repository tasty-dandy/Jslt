//! Rejoue les cas enregistrés sur les plugins d'origine, en Python.
//!
//! `file` est le contenu d'un fichier à créer, `fixture` un fichier présent dans
//! `golden/` ; dans les deux cas `$.p` en donne le chemin.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use urban_json::{Object, Options, Template, Value};

fn replay(cases: &str) {
    let functions = urban_json_plugins::registry();
    let directory = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (number, line) in cases.lines().enumerate() {
        let case = Value::parse(line).unwrap();
        let text = |name: &str| case.get(name).and_then(Value::as_str);
        let mut source: Object = (**case.get("source").unwrap().as_object().unwrap()).clone();
        if let Some(content) = text("file") {
            let path = directory.path().join(number.to_string());
            std::fs::write(&path, content).unwrap();
            source.insert("p".into(), Value::from(path.display().to_string()));
        } else if let Some(name) = text("fixture") {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name);
            source.insert("p".into(), Value::from(path.display().to_string()));
        }
        let options = Options { functions: Some(&functions), ..Options::default() };
        let template = Template::parse(text("template").unwrap()).unwrap();
        let actual = template.transform_with(&Value::from(source), options);
        let matches = match (&actual, case.get("result"), text("error")) {
            (Ok(actual), Some(expected), _) => without_paths(actual.get("r").unwrap()).to_json() == expected.to_json(),
            (Err(actual), None, Some(expected)) => actual.to_string().starts_with(expected),
            _ => false,
        };
        if !matches {
            failures.push(format!("cas {} : {line}\n  obtenu : {actual:?}", number + 1));
        }
    }
    assert!(failures.is_empty(), "{} cas en échec\n{}", failures.len(), failures.join("\n"));
}

/// Retire le chemin absolu du fichier lu, qui dépend de la machine.
fn without_paths(value: &Value) -> Value {
    let (Some(root), Some(metadata)) = (value.as_object(), value.get("_metadatas").and_then(Value::as_object)) else {
        return value.clone();
    };
    let (mut root, mut metadata) = ((**root).clone(), (**metadata).clone());
    assert!(metadata.shift_remove("_filename").is_some());
    root.insert("_metadatas".into(), Value::from(metadata));
    Value::from(root)
}

#[test]
#[cfg(feature = "csv")]
fn csv() {
    replay(include_str!("golden/csv.jsonl"));
}

#[test]
#[cfg(feature = "excel")]
fn excel() {
    replay(include_str!("golden/excel.jsonl"));
}

#[test]
#[cfg(feature = "html")]
fn html() {
    replay(include_str!("golden/html.jsonl"));
}

#[test]
#[cfg(feature = "phone")]
fn phone() {
    replay(include_str!("golden/phone.jsonl"));
}

#[test]
#[cfg(feature = "xml")]
fn xml() {
    replay(include_str!("golden/xml.jsonl"));
}
