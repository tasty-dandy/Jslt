//! Plugin urban-json : lecture de classeurs Excel (`loadxls`, `loadxlssheet`),
//! formats `.xlsx` et `.xls`.
//!
//! La configuration est un objet (clés sans égard à la casse) :
//! `FirstRowHasColumnName`, `HeaderLine`, `Tablename`, `AddRowNumber`,
//! `ByPassEmptyObject` et `Columns`, chaque colonne ayant `Index`, `Name`,
//! `Type`, `Trimmed` et `BypassEmptyValue`.

use std::collections::HashSet;
use std::path::Path;

use calamine::{Data, ExcelDateTime, Range, Reader, open_workbook_auto};
use urban_json::support::{column_label, parse_float, read_text, str_repr, strip, to_bool, to_f64, to_i64, to_int};
use urban_json::{Args, Context, Error, FunctionInfo, FunctionRegistry, Object, Result, Value};

/// Réglage d'un objet de configuration, sans égard à la casse de sa clé.
fn setting<'v>(config: &'v Value, name: &str) -> Option<&'v Value> {
    let members = config.as_object()?;
    members.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value)
}

fn flag(config: &Value, name: &str, default: bool) -> bool {
    setting(config, name).map_or(default, to_bool)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Integer,
    Number,
    Boolean,
    DateTime,
    /// Selon le contenu de la cellule.
    Auto,
}

impl Kind {
    fn parse(name: &str) -> Result<Kind> {
        let name = strip(name).to_lowercase();
        Ok(match name.strip_prefix("system.").unwrap_or(&name) {
            "string" | "text" => Kind::Text,
            "integer" | "int" | "long" | "int32" | "int64" => Kind::Integer,
            "decimal" | "double" | "float" | "number" | "single" => Kind::Number,
            "boolean" | "bool" => Kind::Boolean,
            "datetime" | "date" => Kind::DateTime,
            "auto" => Kind::Auto,
            _ => return Err(Error::new(format!("loadxls : type de colonne inconnu {}", str_repr(&name)))),
        })
    }
}

struct Column {
    index: usize,
    name: String,
    kind: Kind,
    trimmed: bool,
    skip_empty: bool,
}

impl Column {
    fn automatic(index: usize, name: String, kind: Kind) -> Column {
        Column { index, name, kind, trimmed: true, skip_empty: true }
    }

    fn configured(config: &Value) -> Result<Column> {
        let index = setting(config, "Index").and_then(|index| usize::try_from(to_i64(index).ok()?).ok());
        let name = setting(config, "Name").map(Value::to_text).filter(|name| !name.is_empty());
        let (Some(index), Some(name)) = (index, name) else {
            return Err(Error::new(format!(
                "loadxls : colonne de configuration invalide {} (Index et Name requis)",
                config.repr()
            )));
        };
        Ok(Column {
            index,
            name: name.to_string(),
            kind: setting(config, "Type").map_or(Ok(Kind::Text), |kind| Kind::parse(&kind.to_text()))?,
            trimmed: flag(config, "Trimmed", true),
            skip_empty: flag(config, "BypassEmptyValue", true),
        })
    }

    /// Valeur typée d'une cellule, `None` pour l'omettre.
    fn convert(&self, cell: Value) -> Option<Value> {
        let text = match &cell {
            Value::Null => return None,
            Value::String(text) => Some(text.clone()),
            _ => None,
        };
        if self.kind == Kind::Text || (self.kind == Kind::Auto && text.is_some()) {
            let text = text.unwrap_or_else(|| cell.to_text());
            let text = if self.trimmed { strip(&text) } else { &text };
            return (!self.skip_empty || !text.is_empty()).then(|| Value::from(text));
        }
        if text.as_ref().is_some_and(|text| strip(text).is_empty()) {
            return None;
        }
        // Une conversion impossible garde la valeur d'origine.
        let number = || match &text {
            Some(text) => parse_float(text).map(Value::Float),
            None => Some(cell.clone()),
        };
        let converted = match self.kind {
            Kind::Integer => number().and_then(|value| to_int(&value).ok()).map(Value::Int),
            Kind::Number => number().and_then(|value| to_f64(&value).ok()).map(Value::Float),
            Kind::Boolean => Some(Value::Bool(match cell {
                Value::Bool(flag) => flag,
                _ => matches!(strip(&cell.to_text()).to_lowercase().as_str(), "true" | "1" | "vrai" | "yes"),
            })),
            Kind::Text | Kind::DateTime | Kind::Auto => None,
        };
        Some(converted.unwrap_or(cell))
    }
}

/// Feuille d'un classeur, en coordonnées absolues : la bibliothèque ne livre que
/// la zone remplie, qui peut commencer loin de `A1`.
struct Sheet {
    cells: Range<Data>,
    height: usize,
    width: usize,
}

impl Sheet {
    fn new(cells: Range<Data>) -> Sheet {
        let (height, width) = cells.end().map_or((0, 0), |(row, column)| (row as usize + 1, column as usize + 1));
        Sheet { cells, height, width }
    }

    fn cell(&self, row: usize, column: usize) -> Value {
        let position = u32::try_from(row).ok().zip(u32::try_from(column).ok());
        match position.and_then(|position| self.cells.get_value(position)) {
            None | Some(Data::Empty) => Value::Null,
            Some(Data::Bool(flag)) => Value::Bool(*flag),
            Some(Data::Int(int)) => Value::from(*int),
            // Excel ne distingue pas 2 de 2.0.
            Some(Data::Float(float)) if float.fract() == 0.0 && float.abs() < 1e15 => Value::from(*float as i64),
            Some(Data::Float(float)) => Value::Float(*float),
            Some(Data::DateTime(moment)) => Value::from(iso(moment)),
            Some(Data::Error(error)) => Value::from(error.to_string()),
            Some(Data::String(text) | Data::DateTimeIso(text) | Data::DurationIso(text)) => Value::from(text.as_str()),
        }
    }

    /// Vrai si une colonne n'a que des nombres entiers, à partir d'une ligne.
    fn is_integral(&self, column: usize, from: usize) -> bool {
        let mut values =
            (from..self.height).map(|row| self.cell(row, column)).filter(|value| !value.is_null()).peekable();
        values.peek().is_some() && values.all(|value| matches!(value, Value::Int(_)))
    }
}

/// Date en ISO 8601 ; une heure seule ou une durée s'écrit `hh:mm:ss`.
fn iso(moment: &ExcelDateTime) -> String {
    let serial = moment.as_f64();
    let fraction = |millis: i64| if millis == 0 { String::new() } else { format!(".{millis:03}000") };
    if moment.is_duration() || (0.0..1.0).contains(&serial) {
        let millis = (serial * 86_400_000.0).round() as i64;
        let sign = if millis < 0 { "-" } else { "" };
        let (seconds, millis) = (millis.abs() / 1000, millis.abs() % 1000);
        let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
        return format!("{sign}{hours:02}:{minutes:02}:{:02}{}", seconds % 60, fraction(millis));
    }
    let (year, month, day, hour, minute, second, millis) = moment.to_ymd_hms_milli();
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{}", fraction(millis as i64))
}

fn label(name: &str) -> String {
    let mut label = column_label(&name.replace('_', " "));
    while label.contains("__") {
        label = label.replace("__", "_");
    }
    label
}

/// Colonnes nommées par une ligne d'en-tête placée sous d'autres lignes ; une
/// colonne sans en-tête est ignorée.
fn columns_from_line(sheet: &Sheet, line: usize) -> Vec<Column> {
    let mut columns: Vec<Column> = Vec::new();
    for index in 0..sheet.width {
        let name = match sheet.cell(line, index) {
            Value::Null => continue,
            Value::String(text) if !strip(&text).is_empty() => label(strip(&text)),
            _ => format!("renamed_{}", columns.len()),
        };
        columns.push(Column::automatic(index, name, Kind::Auto));
    }
    columns
}

/// Toutes les colonnes, nommées par la première ligne ou par leur rang.
fn all_columns(sheet: &Sheet, named: bool) -> Vec<Column> {
    let mut seen = HashSet::new();
    let column = |index: usize| {
        let raw = if named { sheet.cell(0, index).to_text() } else { "".into() };
        let mut name = label(&raw);
        if name.is_empty() {
            name = format!("Column{index}");
        }
        if !seen.insert(name.clone()) {
            name = format!("{name}_renamed_{index}");
            seen.insert(name.clone());
        }
        let kind = if sheet.is_integral(index, named as usize) { Kind::Integer } else { Kind::Auto };
        Column::automatic(index, name, kind)
    };
    (0..sheet.width).map(column).collect()
}

fn open_sheet(path: &str, name: &str) -> Result<Sheet> {
    if !Path::new(path).is_file() {
        return Err(Error::new(format!("loadxls : classeur introuvable {}", str_repr(path))));
    }
    let unreadable =
        |error: calamine::Error| Error::new(format!("loadxls : classeur illisible {} ({error})", str_repr(path)));
    let mut workbook = open_workbook_auto(path).map_err(unreadable)?;
    let sheets = workbook.sheet_names().to_vec();
    let name = match sheets.as_slice() {
        [only] if name.is_empty() => only.as_str(),
        _ if name.is_empty() => {
            return Err(Error::new("loadxls : Tablename non précisé alors que le classeur a plusieurs feuilles"));
        }
        _ if sheets.iter().any(|sheet| sheet == name) => name,
        _ => {
            return Err(Error::new(format!(
                "loadxls : feuille {} introuvable (feuilles : {})",
                str_repr(name),
                sheets.join(", ")
            )));
        }
    };
    Ok(Sheet::new(workbook.worksheet_range(name).map_err(unreadable)?))
}

fn read(path: &str, config: &Value) -> Result<Value> {
    let name = setting(config, "Tablename").map(Value::to_text).unwrap_or_default();
    let sheet = open_sheet(path, &name)?;
    let named = flag(config, "FirstRowHasColumnName", false);
    let first_row = named as usize;
    // Rang de la ligne d'en-tête parmi les lignes de données ; 0 : aucune.
    let header_line = setting(config, "HeaderLine").map_or(Ok(0), to_i64)?.max(0) as usize;
    let columns = match setting(config, "Columns").filter(|columns| to_bool(columns)) {
        Some(Value::Array(columns)) => columns.iter().map(Column::configured).collect::<Result<Vec<_>>>()?,
        Some(_) => return Err(Error::new("loadxls : Columns doit être un tableau")),
        None if header_line > 0 => columns_from_line(&sheet, header_line.saturating_add(first_row)),
        None => all_columns(&sheet, named),
    };
    let add_row_number = flag(config, "AddRowNumber", true);
    let skip_empty_rows = flag(config, "ByPassEmptyObject", true);
    let skipped = if header_line > 0 { header_line.saturating_add(1) } else { 0 };
    let mut result = Vec::new();
    for line in skipped..sheet.height.saturating_sub(first_row) {
        let mut members = Object::new();
        for column in &columns {
            if let Some(value) = column.convert(sheet.cell(line + first_row, column.index)) {
                members.insert(column.name.as_str().into(), value);
            }
        }
        if !members.is_empty() || !skip_empty_rows {
            if add_row_number {
                members.insert("$row".into(), Value::from(line as i64));
            }
            result.push(Value::from(members));
        }
    }
    Ok(Value::array(result))
}

fn workbook_path(function: &str, args: &Args<'_>) -> Result<std::sync::Arc<str>> {
    let path = args.get(0).to_text();
    if path.is_empty() {
        return Err(Error::new(format!("{function} : le chemin du classeur est requis")));
    }
    Ok(path)
}

fn loadxlssheet(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let path = workbook_path("loadxlssheet", args)?;
    match args.get(1) {
        config @ (Value::Null | Value::Object(_)) => read(&path, config),
        _ => Err(Error::new("loadxlssheet : la configuration doit être un objet JSON")),
    }
}

fn loadxls(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let path = workbook_path("loadxls", args)?;
    let config_path = args.get(1).to_text();
    if !Path::new(&*config_path).is_file() {
        return Err(Error::new(format!("loadxls : fichier de configuration introuvable {}", str_repr(&config_path))));
    }
    let config = Value::parse(&read_text("loadxls", &config_path)?)
        .map_err(|error| Error::new(format!("loadxls : fichier de configuration JSON invalide ({error})")))?;
    if config.as_object().is_none() {
        return Err(Error::new("loadxls : la configuration doit être un objet JSON"));
    }
    read(&path, &config)
}

/// Ajoute `loadxls` et `loadxlssheet` à un registre.
pub fn register(registry: &mut FunctionRegistry) {
    registry.register(FunctionInfo::new("loadxls(source_path, config_path)", loadxls).returns("list").describe(
        "Lit une feuille Excel en tableau d'objets, selon un fichier de configuration JSON",
        "Reads an Excel sheet as an array of objects, following a JSON configuration file",
    ));
    registry.register(FunctionInfo::new("loadxlssheet(source_path, config)", loadxlssheet).returns("list").describe(
        "Lit une feuille Excel en tableau d'objets, selon un objet de configuration",
        "Reads an Excel sheet as an array of objects, following a configuration object",
    ));
}
