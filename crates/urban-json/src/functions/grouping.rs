//! Regroupement et jointure par chemins : `group`, `join`, `createindex`, `index`.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;

use super::prelude::*;
use crate::jsonpath::{JsonPath, Key};

/// Clé textuelle désignée par un chemin ; `None` si elle est absente ou composée.
fn key_of(path: &JsonPath, item: &Value) -> Option<Arc<str>> {
    let value = first(path, item);
    if value.is_null() || value.is_container() { None } else { Some(value.to_text()) }
}

fn group_level(items: &[Value], paths: &[Arc<JsonPath>]) -> Value {
    let Some((path, rest)) = paths.split_first() else { return Value::from(items.to_vec()) };
    let mut groups: IndexMap<Arc<str>, Vec<Value>> = IndexMap::new();
    for item in items {
        if let Some(key) = key_of(path, item) {
            groups.entry(key).or_default().push(item.clone());
        }
    }
    Value::array(
        groups.into_iter().map(|(label, members)| {
            Value::object([("Label", Value::from(label)), ("Items", group_level(&members, rest))])
        }),
    )
}

fn group(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let nothing = Value::from(Vec::<Value>::new());
    let (Value::Array(items), true) = (args.get(0), is_present(args.get(1))) else { return Ok(nothing) };
    let paths: Result<Vec<_>> = match args.get(1) {
        Value::Array(paths) => paths.iter().filter(|p| !p.is_null()).map(|p| JsonPath::parse(&p.to_text())).collect(),
        single => JsonPath::parse(&single.to_text()).map(|path| vec![path]),
    };
    let paths = paths?;
    Ok(if paths.is_empty() { nothing } else { group_level(items, &paths) })
}

/// Règle de droite d'une jointure.
struct Rule {
    name: Arc<str>,
    key: Arc<JsonPath>,
    source: Arc<Vec<Value>>,
}

fn right_rule(rule: &Value) -> Result<Rule> {
    let field = |name: &str| rule.get(name).filter(|value| is_present(value));
    let (Some(name), Some(key)) = (field("Name"), field("Key")) else {
        return Err(Error::new(format!(
            "join : règle de droite invalide {} — attendu {{ \"Name\": …, \"Key\": \"$.chemin\", \"Source\": [...] }}",
            rule.repr()
        )));
    };
    Ok(Rule {
        name: name.to_text(),
        key: JsonPath::parse(&key.to_text())?,
        source: rule.get("Source").and_then(Value::as_array).cloned().unwrap_or_default(),
    })
}

fn join(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    on_array(args.get(0), |items| {
        let rules: Vec<Rule> = match args.get(3) {
            Value::Array(rules) => rules.iter().map(right_rule).collect::<Result<_>>()?,
            other if is_present(other) => vec![right_rule(other)?],
            _ => Vec::new(),
        };
        let mut left = items.to_vec();
        if rules.is_empty() {
            return Ok(Value::from(left));
        }
        let key = args.path(1)?.ok_or_else(|| Error::new("join attend le chemin de la clé de gauche"))?;
        for rule in rules {
            let mut by_key: HashMap<Arc<str>, Vec<Value>> = HashMap::new();
            for item in rule.source.iter() {
                if let Some(found) = key_of(&rule.key, item) {
                    by_key.entry(found).or_default().push(without_key(item, &rule.key));
                }
            }
            for item in &mut left {
                let found = key_of(&key, item).unwrap_or_default();
                if let (Some(matches), Value::Object(members)) = (by_key.get(&found), item) {
                    Arc::make_mut(members).insert(rule.name.clone(), Value::from(matches.clone()));
                }
            }
        }
        Ok(Value::from(left))
    })
}

/// Copie d'un élément joint sans la clé qui a servi à le retrouver.
fn without_key(item: &Value, path: &JsonPath) -> Value {
    let mut clone = item.clone();
    for (location, _) in path.locate(item) {
        remove(&mut clone, &location);
    }
    clone
}

fn remove(target: &mut Value, location: &[Key]) {
    match (target, location) {
        (Value::Object(members), [Key::Name(name)]) => {
            Arc::make_mut(members).shift_remove(name);
        }
        (Value::Object(members), [Key::Name(name), rest @ ..]) => {
            if let Some(child) = Arc::make_mut(members).get_mut(name) {
                remove(child, rest);
            }
        }
        (Value::Array(items), [Key::Index(index), rest @ ..]) if !rest.is_empty() => {
            if let Some(child) = Arc::make_mut(items).get_mut(*index) {
                remove(child, rest);
            }
        }
        _ => {}
    }
}

fn createindex(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let source = args.get(0);
    let mut index = Object::new();
    let empty = source.as_array().is_some_and(|i| i.is_empty()) || source.as_object().is_some_and(|m| m.is_empty());
    if source.is_null() || empty {
        return Ok(Value::from(index));
    }
    let items = match args.get(1) {
        path if !path.to_text().is_empty() => JsonPath::parse(&path.to_text())?.select(source),
        _ => source.as_array().map_or_else(|| vec![source.clone()], |items| items.to_vec()),
    };
    if let Some(key) = args.path(2)? {
        for item in items {
            if let Some(value) = key_of(&key, &item) {
                index.entry(value).or_insert(item);
            }
        }
    }
    Ok(Value::from(index))
}

fn index(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let key = args.get(1);
    if key.is_null() {
        return Ok(Value::Null);
    }
    Ok(args.get(0).get(&key.to_text()).cloned().unwrap_or_default())
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("createindex(source, object_path, key)", createindex).describe("Construit un index {clé: élément} à partir d'une source, d'un chemin de découpe et d'un chemin de clé", "Builds an index {key: element} from a source, a splitting path and a key path").returns("dict"),
        FunctionInfo::new("group(source, group_paths)", group).describe("Regroupe un tableau par chemins JSONPath successifs en {Label, Items} imbriqués", "Groups an array by successive JSONPath paths into nested {Label, Items}").returns("list"),
        FunctionInfo::new("index(index, key)", index).describe("Élément d'un index (créé par createindex) pour une clé, ou null (pour une clef calculée dans un objet quelconque, c'est get)", "Element of an index (built by createindex) for a key, or null (for a computed key in any object, that is get)"),
        FunctionInfo::new("join(source_left, key_left, clean_source, rights)", join).describe("Jointure gauche entre deux tableaux : rattache aux objets de gauche les éléments de droite de même clé (joindre des textes, c'est concat)", "Left join between two arrays: attaches to the left objects the right elements sharing the key (joining text is concat)").path_args(&[1]),
    ]
}
