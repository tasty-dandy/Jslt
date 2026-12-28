//! CSV multi-enregistrements (`loadmcsv`).
//!
//! Chaque ligne commence par le type de l'enregistrement ; `#DEF;…:NOM;col1;…`
//! nomme les colonnes d'un type, `#CLE;valeur` pose une métadonnée et `#END`
//! termine le fichier. Les règles `"PARENT:ENF1|ENF2; …"` disent quel type
//! s'imbrique dans quel autre.

use std::collections::{HashMap, HashSet};

use encoding_rs::Encoding;
use urban_json::support::{read_bytes, str_repr, strip, to_bool};
use urban_json::{Args, Context, Error, MAX_DEPTH, Object, Result, Value};

struct Record {
    name: String,
    fields: Vec<(String, String)>,
    children: Vec<usize>,
}

type Rules = HashMap<String, HashSet<String>>;

fn parse_rules(text: &str) -> Rules {
    let mut rules = Rules::new();
    for (parent, children) in text.split(';').filter_map(|rule| rule.split_once(':')) {
        let children = children.split('|').map(|c| strip(c).to_uppercase()).filter(|c| !c.is_empty());
        rules.entry(strip(parent).to_uppercase()).or_default().extend(children);
    }
    rules
}

fn read_records(text: &str) -> (Vec<Record>, Vec<(String, String)>) {
    let mut headers: HashMap<String, Vec<String>> = HashMap::new();
    let mut metadata = Vec::new();
    let mut records = Vec::new();
    for line in text.split(['\n', '\r']).filter(|line| !line.is_empty()) {
        let mut fields = line.split(';');
        let tag = fields.next().unwrap_or_default();
        let fields: Vec<&str> = fields.collect();
        match tag.strip_prefix('#') {
            Some("END") => break,
            Some("DEF") => {
                let (definition, columns) = fields.split_first().map_or(("", &[][..]), |(d, c)| (*d, c));
                let name = strip(definition.rsplit(':').next().unwrap_or_default()).to_uppercase();
                let columns = columns.iter().map(|c| strip(c).to_string()).filter(|c| !c.is_empty());
                headers.insert(name, columns.collect());
            }
            Some(key) => metadata.push((key.to_string(), fields.join(";").trim_matches(';').to_string())),
            None => {
                let name = strip(tag).to_uppercase();
                let columns = headers.get(&name).map(Vec::as_slice).unwrap_or_default();
                let value = |index: usize| fields.get(index).copied().unwrap_or_default().to_string();
                let fields = columns.iter().enumerate().map(|(index, column)| (column.clone(), value(index))).collect();
                records.push(Record { name, fields, children: Vec::new() });
            }
        }
    }
    (records, metadata)
}

/// Range chaque enregistrement sous le plus proche parent que les règles
/// admettent, à défaut sous le premier du fichier : l'arbre a une seule racine.
fn build_tree(records: &mut [Record], rules: &Rules) -> Result<()> {
    let mut stack: Vec<usize> = Vec::new();
    for current in 0..records.len() {
        if !stack.is_empty() {
            let name = records[current].name.clone();
            let accepts = |&parent: &usize| rules.get(&records[parent].name).is_some_and(|kids| kids.contains(&name));
            stack.truncate(stack.iter().rposition(accepts).unwrap_or(0) + 1);
            records[stack[stack.len() - 1]].children.push(current);
        }
        stack.push(current);
        if stack.len() * 2 >= MAX_DEPTH {
            return Err(Error::new("loadmcsv : enregistrements imbriqués trop profondément"));
        }
    }
    Ok(())
}

fn to_object(records: &[Record], index: usize, ignore_empty: bool) -> Object {
    let record = &records[index];
    let mut groups: Vec<(&str, Vec<Value>)> = Vec::new();
    let mut positions: HashMap<&str, usize> = HashMap::new();
    for &child in &record.children {
        let name = records[child].name.as_str();
        let position = *positions.entry(name).or_insert_with(|| {
            groups.push((name, Vec::new()));
            groups.len() - 1
        });
        groups[position].1.push(Value::from(to_object(records, child, ignore_empty)));
    }
    let mut members: Object = groups.into_iter().map(|(name, items)| (name.into(), Value::array(items))).collect();
    for (column, value) in &record.fields {
        if !ignore_empty || !value.is_empty() {
            members.insert(column.as_str().into(), Value::from(value.as_str()));
        }
    }
    members
}

/// Texte d'un fichier dans l'encodage nommé ; une marque d'ordre l'emporte.
fn decode(bytes: &[u8], name: &str) -> Result<String> {
    let label = name.to_lowercase().replace('_', "-");
    let label = label.strip_suffix("-sig").unwrap_or(&label);
    let encoding = Encoding::for_label(label.as_bytes())
        .or_else(|| Encoding::for_label(label.replace('-', "").as_bytes()))
        .ok_or_else(|| Error::new(format!("loadmcsv : encodage inconnu {}", str_repr(name))))?;
    let (text, _, malformed) = encoding.decode(bytes);
    if malformed {
        return Err(Error::new(format!("loadmcsv : le fichier n'est pas encodé en {}", encoding.name())));
    }
    Ok(text.into_owned())
}

pub fn load(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let path = args.get(0).to_text();
    if path.is_empty() {
        return Err(Error::new("loadmcsv : source_path est requis"));
    }
    let (mut records, metadata) = read_records(&decode(&read_bytes("loadmcsv", &path)?, &args.get(2).to_text())?);
    if records.is_empty() {
        return Ok(Value::Null);
    }
    build_tree(&mut records, &parse_rules(&args.get(1).to_text()))?;
    let full_path = std::path::absolute(&*path).map_or_else(|_| path.to_string(), |p| p.display().to_string());
    let mut described = Object::new();
    described.insert("_filename".into(), Value::from(full_path));
    described.insert("_encodingFile".into(), Value::from("utf-8"));
    described.insert("_encodingFileBody".into(), Value::from("utf-8"));
    described.extend(metadata.into_iter().map(|(key, value)| (key.into(), Value::from(value))));
    let mut root = to_object(&records, 0, to_bool(args.get(3)));
    root.insert("_metadatas".into(), Value::from(described));
    Ok(Value::from(root))
}
