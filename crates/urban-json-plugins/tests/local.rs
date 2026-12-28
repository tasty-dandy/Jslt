//! Plugins de fichiers et de base de données, sur des fichiers temporaires.

#![allow(clippy::unwrap_used)]
#![cfg(all(feature = "files", feature = "db", feature = "html"))]

use std::path::Path;

use urban_json::{Error, FunctionRegistry, Options, Template, Value};

fn run_with(functions: &FunctionRegistry, template: &str, source: &Value) -> Result<String, Error> {
    let options = Options { functions: Some(functions), ..Options::default() };
    Ok(Template::parse(template)?.transform_with(source, options)?.to_json())
}

fn run(expression: &str, path: &Path) -> Result<String, Error> {
    let source = Value::object([("p", path.display().to_string())]);
    run_with(&urban_json_plugins::registry(), &format!("[{expression}]"), &source)
}

#[test]
fn json_files() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("a.json");
    std::fs::write(&path, "\u{feff}{\"root\": {\"a\": {\"id\": 1}, \"b\": {\"id\": 2}}}").unwrap();
    assert_eq!(run("loadjson($.p)", &path).unwrap(), r#"[{"root":{"a":{"id":1},"b":{"id":2}}}]"#);
    assert_eq!(run("iteratejsonfile($.p, \"$.root.*\")", &path).unwrap(), r#"[[{"id":1},{"id":2}]]"#);
    assert_eq!(run("iteratejsonfile($.p, $.root.*.id)", &path).unwrap(), "[[1,2]]");
    assert_eq!(run("loadjson($.p)", &directory.path().join("absent.json")).unwrap(), "[null]");
    std::fs::write(&path, "{oups").unwrap();
    assert!(run("loadjson($.p)", &path).unwrap_err().to_string().contains("JSON invalide dans"));
    for call in ["loadjson(null)", "iteratejsonfile($.p, null)", "iteratejsonfile(\"/absent.json\", $.x)"] {
        assert!(run(call, &path).unwrap_err().is_catchable(), "{call}");
    }
}

#[test]
#[cfg(unix)]
fn paths() {
    let nowhere = Path::new("");
    assert_eq!(run("concatpath([\"a\", null, 3, \"b.json\"])", nowhere).unwrap(), r#"["a/3/b.json"]"#);
    assert_eq!(run("concatpath([\"a\", \"/etc\", \"x\"])", nowhere).unwrap(), r#"["/etc/x"]"#);
    assert_eq!(run("concatpath([]), concatpath(\"a\")", nowhere).unwrap(), r#"["",null]"#);
}

#[test]
fn html_pages() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("une page.html");
    std::fs::write(&path, "<i>x</i>").unwrap();
    let expected = r##"[{"#id":"#document","content":{"#id":"i","content":"#text: x"}}]"##;
    assert_eq!(run("loadhtml($.p)", &path).unwrap(), expected);
    let uri = format!("file://{}", path.display()).replace(' ', "%20");
    assert_eq!(run("loadhtml($.p)", Path::new(&uri)).unwrap(), expected);
    assert!(run("loadhtml(null)", &path).is_err());
    assert!(run("loadhtml(\"/absent.html\")", &path).unwrap_err().to_string().contains("introuvable"));
    // Des balises jamais fermées ne doivent pas épuiser la pile.
    std::fs::write(&path, "<p>".repeat(100_000)).unwrap();
    assert!(run("loadhtml($.p)", &path).unwrap_err().to_string().contains("trop profondément"));
}

fn database(directory: &Path) -> std::path::PathBuf {
    let path = directory.join("app.db");
    let connection = rusqlite::Connection::open(&path).unwrap();
    let setup = "CREATE TABLE gens (id INTEGER, nom TEXT, note REAL, photo BLOB);
                 INSERT INTO gens VALUES (1, 'Ana', 1.5, x'00ff'), (2, 'Bob', NULL, NULL);";
    connection.execute_batch(setup).unwrap();
    path
}

#[test]
fn sql_rows() {
    let directory = tempfile::tempdir().unwrap();
    let path = database(directory.path());
    let read = |sql: &str| run(&format!("readsql(connectsql(\"SQLite\", $.p), \"{sql}\")"), &path);
    assert_eq!(
        read("SELECT *, nom AS 'Prénom usuel' FROM gens ORDER BY id").unwrap(),
        r#"[[{"$_line":1,"id":1,"nom":"Ana","note":1.5,"photo":"AP8=","Prenom_usuel":"Ana"},"#.to_string()
            + r#"{"$_line":2,"id":2,"nom":"Bob","note":null,"photo":null,"Prenom_usuel":"Bob"}]]"#
    );
    assert_eq!(read("SELECT 1 WHERE 0").unwrap(), "[[]]");
    // La base est ouverte en lecture seule : une écriture échoue au lieu de se perdre.
    assert!(read("DELETE FROM gens").unwrap_err().to_string().contains("readonly"));
    assert!(read("SELECT * FROM absente").unwrap_err().is_catchable());
}

#[test]
fn sql_errors() {
    for (call, message) in [
        ("connectsql(\"oracle\", \"x\")", "client 'oracle' inconnu"),
        ("connectsql(null, \"x\")", "client est requis"),
        ("readsql(\"non\", \"SELECT 1\")", "descripteur de connectsql"),
        ("readsql(connectsql(\"sqlite\", \"/absent.db\"), \"SELECT 1\")", "readsql"),
        ("readsql(connectsql(\"sqlite\", \"/absent.db\"), null)", "sql est requis"),
    ] {
        let error = run(call, Path::new("")).unwrap_err().to_string();
        assert!(error.contains(message), "{call} : {error}");
    }
}

#[test]
fn sql_clients_can_be_added() {
    let client = |connection: &str, sql: &str| {
        let row = vec![Value::from(connection), Value::from(sql)];
        Ok(urban_json_db::Table { columns: vec!["base".into(), "requête".into()], rows: vec![row] })
    };
    let mut functions = FunctionRegistry::builtin().clone();
    urban_json_db::Clients::default().with("Demo", client).register(&mut functions);
    let result = run_with(&functions, "readsql(connectsql(\"demo\", \"b\"), \"q\")", &Value::Null).unwrap();
    assert_eq!(result, r#"[{"$_line":1,"base":"b","requete":"q"}]"#);
}
