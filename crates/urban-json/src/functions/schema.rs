//! Schéma JSON déduit d'un document (brouillon 4), et validation.

use std::sync::{Arc, LazyLock};

use indexmap::IndexMap;

use super::calendar::Moment;
use super::pattern::Pattern;
use super::prelude::*;
use super::schema_check;

const DRAFT4: &str = "http://json-schema.org/draft-04/schema#";

/// Rang d'un schéma dans l'atelier du générateur.
type Index = usize;

#[derive(Default)]
struct Schema {
    kind: Option<&'static str>,
    format: Option<&'static str>,
    properties: IndexMap<Arc<str>, Index>,
    item: Option<Index>,
    reference: Option<Index>,
}

/// Construit les schémas ; la racine a le rang 0.
struct Generator {
    schemas: Vec<Schema>,
    definitions: IndexMap<String, Index>,
}

const ROOT: Index = 0;

impl Generator {
    fn create(&mut self) -> Index {
        self.schemas.push(Schema::default());
        self.schemas.len() - 1
    }

    /// Un objet imbriqué passe par une définition, partagée si elle a déjà ses clés.
    fn generate(&mut self, value: &Value, target: Index, hint: &str) {
        let Value::Object(members) = value else { return self.describe(value, target, hint) };
        if target == ROOT {
            return self.describe(value, target, hint);
        }
        let known = self.definitions.values().copied().find(|index| {
            let schema = &self.schemas[*index];
            schema.kind == Some("object") && members.keys().all(|name| schema.properties.contains_key(name))
        });
        let referenced = known.unwrap_or_else(|| {
            let created = self.create();
            self.define(created, hint);
            created
        });
        self.schemas[target].reference = Some(referenced);
        self.describe(value, referenced, hint);
    }

    fn describe(&mut self, value: &Value, target: Index, hint: &str) {
        let schema = &mut self.schemas[target];
        match value {
            Value::Null => {}
            Value::Bool(_) => schema.kind = Some("boolean"),
            Value::Int(_) => schema.kind = Some("integer"),
            Value::Float(_) => schema.kind = Some("number"),
            Value::String(text) => {
                schema.kind = Some("string");
                schema.format = text_format(text).or(schema.format);
            }
            Value::Array(items) => self.array(items, target, hint),
            Value::Object(members) => {
                schema.kind = Some("object");
                for (name, value) in members.iter() {
                    let property = self.create();
                    let base = if value.as_array().is_some() { singular(name) } else { name };
                    self.generate(value, property, &upper_camel_case(base));
                    self.schemas[target].properties.insert(name.clone(), property);
                }
            }
        }
    }

    fn array(&mut self, values: &[Value], target: Index, hint: &str) {
        self.schemas[target].kind = Some("array");
        let items: Vec<Index> = values
            .iter()
            .map(|value| {
                let item = self.create();
                self.describe(value, item, hint);
                item
            })
            .collect();
        let Some(&first) = items.first() else {
            self.schemas[target].item = Some(self.create());
            return;
        };
        let kind = self.schemas[first].kind;
        if items.iter().any(|item| self.schemas[*item].kind != kind) {
            self.schemas[target].item = Some(first);
            return;
        }
        // Éléments de même type : un seul schéma, réunion de leurs propriétés.
        let merged = self.create();
        self.schemas[merged].kind = kind;
        if kind == Some("object") {
            for item in items {
                for (name, property) in self.schemas[item].properties.clone() {
                    self.schemas[merged].properties.entry(name).or_insert(property);
                }
            }
        }
        self.define(merged, hint);
        let holder = self.create();
        self.schemas[holder].reference = Some(merged);
        self.schemas[target].item = Some(holder);
    }

    fn define(&mut self, schema: Index, hint: &str) {
        let name = if hint.is_empty() || self.definitions.contains_key(hint) {
            format!("Anonymous{}", self.definitions.len() + 1)
        } else {
            hint.to_string()
        };
        self.definitions.insert(name, schema);
    }

    fn write(&self, index: Index) -> Object {
        let schema = &self.schemas[index];
        let mut out = Object::new();
        if let Some(reference) = schema.reference {
            let name = self.definitions.iter().find(|(_, index)| **index == reference).map_or("", |(name, _)| name);
            out.insert("$ref".into(), Value::from(format!("#/definitions/{name}")));
            return out;
        }
        if let Some(kind) = schema.kind {
            out.insert("type".into(), Value::from(kind));
        }
        if let Some(format) = schema.format {
            out.insert("format".into(), Value::from(format));
        }
        if !schema.properties.is_empty() {
            let properties = schema.properties.iter().map(|(name, property)| (name.clone(), self.write(*property)));
            out.insert("properties".into(), Value::object(properties));
        }
        if let Some(item) = schema.item {
            out.insert("items".into(), Value::from(self.write(item)));
        }
        out
    }
}

static ISO_DATETIME: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::fixed(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2})?$"));
static DATE: LazyLock<Pattern> = LazyLock::new(|| Pattern::fixed("^[0-2][0-9]{3}-[0-9]{2}-[0-9]{2}$"));
static DATE_TIME: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::fixed("^[0-2][0-9]{3}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}(:[0-9]{2})?$"));
static DURATION: LazyLock<Pattern> = LazyLock::new(|| Pattern::fixed("^[0-9]{2}:[0-9]{2}(:[0-9]{2})?$"));

fn text_format(text: &str) -> Option<&'static str> {
    let matches = |pattern: &Pattern| pattern.is_match(text).unwrap_or(false);
    if matches(&ISO_DATETIME) {
        let fields = Moment::parse_iso(text)?.fields();
        let midnight = (fields.hour, fields.minute, fields.second, fields.micro) == (0, 0, 0, 0);
        return Some(if midnight { "date" } else { "date-time" });
    }
    if matches(&DATE) {
        Some("date")
    } else if matches(&DATE_TIME) {
        Some("date-time")
    } else if matches(&DURATION) {
        Some("duration")
    } else {
        None
    }
}

fn singular(word: &str) -> &str {
    if word == "people" { "Person" } else { word.strip_suffix('s').unwrap_or(word) }
}

fn upper_camel_case(text: &str) -> String {
    let upper = |part: &str| {
        let mut chars = part.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        first + chars.as_str()
    };
    let name: String = upper(text).replace([' ', '/'], "_").split('-').map(upper).collect();
    if name.starts_with(char::is_numeric) { format!("_{name}") } else { name }
}

fn schema(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let mut generator = Generator { schemas: vec![Schema::default()], definitions: IndexMap::new() };
    generator.generate(args.get(0), ROOT, "Anonymous");
    let mut result = Object::from_iter([(Arc::from("$schema"), Value::from(DRAFT4))]);
    result.extend(generator.write(ROOT));
    if !generator.definitions.is_empty() {
        let definitions = generator.definitions.iter().map(|(name, index)| (name.as_str(), generator.write(*index)));
        result.insert("definitions".into(), Value::object(definitions));
    }
    Ok(Value::from(result))
}

fn errors(args: &Args<'_>) -> Result<Vec<String>> {
    if args.get(1).as_object().is_none() {
        return Err(Error::new(format!("schéma JSON attendu (objet), reçu : {}", args.get(1).repr())));
    }
    Ok(schema_check::errors(args.get(0), args.get(1)))
}

fn schemaerrors(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::from(errors(args)?))
}

fn schemaisvalid(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    Ok(Value::Bool(errors(args)?.is_empty()))
}

pub(super) fn functions() -> Vec<FunctionInfo> {
    vec![
        FunctionInfo::new("schema(fragment)", schema)
            .describe(
                "JSON Schema (draft-04) déduit d'un fragment JSON d'exemple",
                "JSON Schema (draft-04) inferred from a sample JSON fragment",
            )
            .returns("dict"),
        FunctionInfo::new("schemaerrors(fragment, schema_document)", schemaerrors)
            .describe(
                "Liste des erreurs de validation d'un document contre un JSON Schema (vide si conforme)",
                "List of the validation errors of a document against a JSON Schema (empty when it conforms)",
            )
            .returns("list"),
        FunctionInfo::new("schemaisvalid(fragment, schema_document)", schemaisvalid)
            .describe(
                "Vrai si le document respecte le JSON Schema donné (sous-ensemble géré)",
                "True when the document satisfies the given JSON Schema (supported subset)",
            )
            .returns("bool"),
    ]
}
