//! Plugin urban-json : fichiers JSON et chemins (`loadjson`, `iteratejsonfile`,
//! `concatpath`).

use std::path::{Path, PathBuf};

use urban_json::support::{read_text, str_repr};
use urban_json::{Args, Context, Error, FunctionInfo, FunctionRegistry, Result, Value};

fn read_json(function: &str, path: &str) -> Result<Value> {
    Value::parse(&read_text(function, path)?)
        .map_err(|error| Error::new(format!("{function} : JSON invalide dans {} ({error})", str_repr(path))))
}

fn path_argument(function: &str, args: &Args<'_>) -> Result<std::sync::Arc<str>> {
    let path = args.get(0).to_text();
    if path.is_empty() {
        return Err(Error::new(format!("{function} : le chemin du fichier est requis")));
    }
    Ok(path)
}

fn loadjson(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let path = path_argument("loadjson", args)?;
    if Path::new(&*path).is_file() { read_json("loadjson", &path) } else { Ok(Value::Null) }
}

fn iteratejsonfile(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let path = path_argument("iteratejsonfile", args)?;
    let Some(slicer) = args.path(1)? else {
        return Err(Error::new("iteratejsonfile : le chemin JSONPath de découpe est requis"));
    };
    if !Path::new(&*path).is_file() {
        return Err(Error::new(format!("iteratejsonfile : fichier introuvable {}", str_repr(&path))));
    }
    Ok(Value::array(slicer.select(&read_json("iteratejsonfile", &path)?)))
}

fn concatpath(_: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
    let Some(segments) = args.get(0).as_array() else {
        return Ok(Value::Null);
    };
    let mut path = PathBuf::new();
    for segment in segments.iter().filter(|segment| !segment.is_null()) {
        path.push(&*segment.to_text());
    }
    Ok(Value::from(path.display().to_string()))
}

/// Ajoute `loadjson`, `iteratejsonfile` et `concatpath` à un registre.
pub fn register(registry: &mut FunctionRegistry) {
    registry.register(FunctionInfo::new("loadjson(source_path)", loadjson).describe(
        "Lit un fichier JSON et renvoie son contenu (null si le fichier n'existe pas)",
        "Reads a JSON file and returns its content (null when the file does not exist)",
    ));
    registry.register(
        FunctionInfo::new("iteratejsonfile(file_source, slicer)", iteratejsonfile)
            .returns("list")
            .path_args(&[1])
            .describe(
                "Lit un fichier JSON et renvoie le tableau des éléments sélectionnés par un chemin JSONPath",
                "Reads a JSON file and returns the array of elements selected by a JSONPath",
            ),
    );
    registry.register(FunctionInfo::new("concatpath(path)", concatpath).describe(
        "Assemble un chemin de fichier à partir d'un tableau de segments (null ignorés)",
        "Builds a file path from an array of segments (nulls are skipped)",
    ));
}
