//! Plugin urban-json : lecture de CSV (`loadcsv`, `parsecsv`, `loadmcsv`).

mod multi;
mod reader;

use std::collections::HashSet;

use reader::Dialect;
use urban_json::support::{column_label, parse_float, parse_int, read_text, strip, to_bool};
use urban_json::{Args, Context, Error, FunctionInfo, FunctionRegistry, Object, Result, Value};

/// Valeur typée d'une cellule : booléen, entier, décimal ou texte rogné.
///
/// Un entier n'est reconnu que s'il se réécrit à l'identique : `007` reste un
/// texte. `None` : la cellule doit être omise.
fn cell_value(cell: Option<&str>, skip_empty: bool) -> Option<Value> {
    let Some(text) = cell.map(strip) else {
        return (!skip_empty).then_some(Value::Null);
    };
    if text.is_empty() {
        return (!skip_empty).then(|| Value::from(""));
    }
    if text.eq_ignore_ascii_case("true") {
        return Some(Value::Bool(true));
    }
    if text.eq_ignore_ascii_case("false") {
        return Some(Value::Bool(false));
    }
    Some(number(text).unwrap_or_else(|| Value::from(text)))
}

fn number(text: &str) -> Option<Value> {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let digits = unsigned.trim_start_matches(char::is_numeric);
    if digits.len() == unsigned.len() {
        return None;
    }
    if digits.starts_with('.') {
        return parse_float(text).map(Value::Float);
    }
    parse_int(text).filter(|int| int.to_string() == text).map(Value::Int)
}

/// Options communes à `loadcsv` et `parsecsv`, à partir du deuxième argument.
struct Settings {
    dialect: Dialect,
    has_header: bool,
    excluded: HashSet<String>,
    skip_empty: bool,
}

impl Settings {
    fn read(args: &Args<'_>) -> Settings {
        let first = |index: usize| args.get(index).to_text().chars().next();
        let delimiter = first(2).unwrap_or(';');
        Settings {
            dialect: Dialect { delimiter, quote: first(3).unwrap_or('"'), escape: first(4) },
            has_header: to_bool(args.get(1)),
            excluded: args.get(5).to_text().split(delimiter).filter(|c| !c.is_empty()).map(str::to_string).collect(),
            skip_empty: to_bool(args.get(6)),
        }
    }
}

fn to_objects(text: &str, settings: &Settings) -> Result<Value> {
    let mut rows = reader::read(text, settings.dialect)?.into_iter().peekable();
    let Some(first) = rows.peek() else {
        return Ok(Value::array(Vec::<Value>::new()));
    };
    let columns: Vec<(String, String)> = if settings.has_header {
        let names = rows.next().unwrap_or_default();
        names.into_iter().map(|name| (column_label(&name), name)).collect()
    } else {
        (0..first.len()).map(|index| (format!("Column{index}"), format!("Column{index}"))).collect()
    };
    let mut result = Vec::new();
    for row in rows {
        let mut members = Object::new();
        for (index, (label, name)) in columns.iter().enumerate() {
            if settings.excluded.contains(name) {
                continue;
            }
            if let Some(value) = cell_value(row.get(index).map(String::as_str), settings.skip_empty) {
                members.insert(label.as_str().into(), value);
            }
        }
        if !members.is_empty() || !settings.skip_empty {
            result.push(Value::from(members));
        }
    }
    Ok(Value::array(result))
}

fn loadcsv(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let path = args.get(0).to_text();
    if path.is_empty() {
        return Err(Error::new("loadcsv : source_path est requis"));
    }
    to_objects(&read_text("loadcsv", &path)?, &Settings::read(args))
}

fn parsecsv(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        Value::String(text) => to_objects(text, &Settings::read(args)),
        other => Err(Error::new(format!("parsecsv attend un texte CSV, reçu : {}", other.repr()))),
    }
}

const OPTIONS: &str = r#"has_header: bool = true, separator: str = ";", quote: str = "\"", escape: str = "\\", excluded_columns: str, exclude_null_and_empty: bool = false"#;

/// Ajoute `loadcsv`, `parsecsv` et `loadmcsv` à un registre.
pub fn register(registry: &mut FunctionRegistry) {
    registry.register(
        FunctionInfo::new(&format!("loadcsv(source_path: str, {OPTIONS})"), loadcsv).returns("list").describe(
            "Lit un fichier CSV et renvoie un tableau d'objets.",
            "Reads a CSV file and returns an array of objects.",
        ),
    );
    registry.register(FunctionInfo::new(&format!("parsecsv(token, {OPTIONS})"), parsecsv).describe(
        "Convertit un texte CSV en tableau d'objets (mêmes options que loadcsv).",
        "Converts CSV text to an array of objects (same options as loadcsv).",
    ));
    registry.register(
        FunctionInfo::new(
            "loadmcsv(source_path: str, rule_payload: str, encoding: str = \"utf-8-sig\", ignore_empty: bool = false)",
            multi::load,
        )
        .describe(
            "Lit un CSV multi-enregistrements hiérarchique et le convertit en arbre JSON.",
            "Reads a hierarchical multi-record CSV and converts it to a JSON tree.",
        ),
    );
}
