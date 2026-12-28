//! Plugin urban-json : lecture de bases SQL (`connectsql`, `readsql`).
//!
//! SQLite est fourni ; une autre base s'ajoute en implémentant [`SqlClient`] :
//!
//! ```
//! use urban_json::{FunctionRegistry, Result, Value};
//! use urban_json_db::{Clients, Table};
//!
//! let demo = |_connection: &str, _sql: &str| -> Result<Table> {
//!     Ok(Table { columns: vec!["id".into()], rows: vec![vec![Value::from(1i64)]] })
//! };
//! let mut functions = FunctionRegistry::builtin().clone();
//! Clients::default().with("demo", demo).register(&mut functions);
//! ```
//!
//! La requête s'exécute telle quelle : ne la construisez pas à partir de
//! données non fiables.

use std::collections::BTreeMap;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use urban_json::support::column_label;
use urban_json::{Args, Context, Error, FunctionInfo, FunctionRegistry, Object, Result, Value};

/// Jeu de résultats d'une requête.
#[derive(Debug, Clone, Default)]
pub struct Table {
    /// Noms des colonnes.
    pub columns: Vec<String>,
    /// Lignes, chacune dans l'ordre des colonnes.
    pub rows: Vec<Vec<Value>>,
}

/// Accès à une famille de bases de données.
pub trait SqlClient: Send + Sync {
    /// Exécute une requête sur la base que désigne la chaîne de connexion.
    fn query(&self, connection: &str, sql: &str) -> Result<Table>;
}

impl<F: Fn(&str, &str) -> Result<Table> + Send + Sync> SqlClient for F {
    fn query(&self, connection: &str, sql: &str) -> Result<Table> {
        self(connection, sql)
    }
}

/// Client SQLite ; la chaîne de connexion est le chemin du fichier, ouvert en
/// lecture seule.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sqlite;

impl SqlClient for Sqlite {
    fn query(&self, connection: &str, sql: &str) -> Result<Table> {
        sqlite(connection, sql).map_err(|error| Error::new(format!("readsql : {error}")))
    }
}

fn sqlite(path: &str, sql: &str) -> rusqlite::Result<Table> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut statement = connection.prepare(sql)?;
    let columns: Vec<String> = statement.column_names().map(str::to_string).collect();
    let mut rows = Vec::new();
    let mut cursor = statement.query([])?;
    while let Some(row) = cursor.next()? {
        let cells: rusqlite::Result<Vec<Value>> = (0..columns.len()).map(|i| row.get_ref(i).map(cell)).collect();
        rows.push(cells?);
    }
    Ok(Table { columns, rows })
}

fn cell(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(int) => Value::from(int),
        ValueRef::Real(real) => Value::Float(real),
        ValueRef::Text(bytes) => Value::from(String::from_utf8_lossy(bytes).into_owned()),
        // Le JSON n'a pas de type binaire.
        ValueRef::Blob(bytes) => Value::from(STANDARD.encode(bytes)),
    }
}

/// Clients connus de `connectsql`, par nom (la casse est ignorée).
#[derive(Clone)]
pub struct Clients(BTreeMap<String, Arc<dyn SqlClient>>);

impl Default for Clients {
    /// SQLite, sous ses noms usuels.
    fn default() -> Self {
        let clients = Clients(BTreeMap::new());
        ["sqlite", "sqlite3", "system.data.sqlite"].iter().fold(clients, |clients, name| clients.with(name, Sqlite))
    }
}

impl Clients {
    /// Ajoute un client, ou remplace celui du même nom.
    pub fn with(mut self, name: &str, client: impl SqlClient + 'static) -> Self {
        self.0.insert(name.to_lowercase(), Arc::new(client));
        self
    }

    /// Ajoute `connectsql` et `readsql` à un registre, avec ces clients.
    pub fn register(self, registry: &mut FunctionRegistry) {
        let clients = Arc::new(self);
        let known = clients.clone();
        registry.register(
            FunctionInfo::new("connectsql(client: str, connection: str)", move |_, args| known.connect(args))
                .returns("dict")
                .describe(
                    "Crée un descripteur de connexion SQL (client + chaîne de connexion).",
                    "Creates a SQL connection descriptor (client + connection string).",
                ),
        );
        registry.register(
            FunctionInfo::new("readsql(connection, sql: str)", move |context, args| clients.read(context, args))
                .returns("list")
                .describe(
                    "Exécute une requête SQL et renvoie les lignes (tableau d'objets).",
                    "Runs a SQL query and returns the rows (array of objects).",
                ),
        );
    }

    fn find(&self, function: &str, name: &str) -> Result<&dyn SqlClient> {
        self.0.get(&name.to_lowercase()).map(|client| &**client).ok_or_else(|| {
            let known: Vec<&str> = self.0.keys().map(String::as_str).collect();
            Error::new(format!("{function} : client '{name}' inconnu. Clients disponibles : {}", known.join(", ")))
        })
    }

    fn connect(&self, args: &Args<'_>) -> Result<Value> {
        let client = args.get(0).to_text();
        if client.is_empty() {
            return Err(Error::new("connectsql : client est requis"));
        }
        self.find("connectsql", &client)?;
        Ok(Value::object([("client", Value::from(client)), ("connection", args.get(1).clone())]))
    }

    fn read(&self, _: &mut Context<'_>, args: &Args<'_>) -> Result<Value> {
        let Some(client) = args.get(0).get("client") else {
            return Err(Error::new("readsql : connection doit être le descripteur de connectsql"));
        };
        let sql = args.get(1).to_text();
        if sql.is_empty() {
            return Err(Error::new("readsql : sql est requis"));
        }
        let connection = args.get(0).get("connection").cloned().unwrap_or_default().to_text();
        if connection.is_empty() {
            return Err(Error::new("readsql : la chaîne de connexion est vide"));
        }
        let table = self.find("readsql", &client.to_text())?.query(&connection, &sql)?;
        let labels: Vec<Arc<str>> = table.columns.iter().map(|name| column_label(name).into()).collect();
        let rows = table.rows.into_iter().enumerate().map(|(index, cells)| {
            let mut members = Object::new();
            members.insert("$_line".into(), Value::from(index as i64 + 1));
            members.extend(labels.iter().cloned().zip(cells));
            Value::from(members)
        });
        Ok(Value::array(rows))
    }
}

/// Ajoute `connectsql` et `readsql` à un registre, avec le client SQLite.
pub fn register(registry: &mut FunctionRegistry) {
    Clients::default().register(registry);
}
