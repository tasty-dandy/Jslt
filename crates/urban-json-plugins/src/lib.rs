//! Tous les plugins urban-json en une dépendance.
//!
//! Chaque plugin a son drapeau Cargo, tous actifs par défaut ; `default-features
//! = false` permet de ne garder que les utiles.
//!
//! ```
//! use urban_json::{Options, Template, Value};
//!
//! let functions = urban_json_plugins::registry();
//! let template = Template::parse(r#"{ "gens": parsecsv($.texte) }"#)?;
//! let source = Value::object([("texte", "nom;age\nAna;30\n")]);
//! let options = Options { functions: Some(&functions), ..Options::default() };
//! let result = template.transform_with(&source, options)?;
//! # #[cfg(feature = "csv")]
//! assert_eq!(result.to_json(), r#"{"gens":[{"nom":"Ana","age":30}]}"#);
//! # Ok::<(), urban_json::Error>(())
//! ```
//!
//! Ces fonctions lisent le disque, une base ou le réseau : ne les donnez pas à
//! des templates auxquels vous ne faites pas confiance.

use urban_json::FunctionRegistry;

/// Fonctions du cœur et de tous les plugins actifs.
pub fn registry() -> FunctionRegistry {
    let mut registry = FunctionRegistry::builtin().clone();
    register(&mut registry);
    registry
}

/// Ajoute à un registre les fonctions de tous les plugins actifs.
#[allow(unused_variables)]
pub fn register(registry: &mut FunctionRegistry) {
    #[cfg(feature = "csv")]
    urban_json_csv::register(registry);
    #[cfg(feature = "db")]
    urban_json_db::register(registry);
    #[cfg(feature = "elastic")]
    urban_json_elastic::register(registry);
    #[cfg(feature = "excel")]
    urban_json_excel::register(registry);
    #[cfg(feature = "files")]
    urban_json_files::register(registry);
    #[cfg(feature = "html")]
    urban_json_html::register(registry);
    #[cfg(feature = "http")]
    urban_json_http::register(registry);
    #[cfg(feature = "phone")]
    urban_json_phone::register(registry);
    #[cfg(feature = "random")]
    urban_json_random::register(registry);
    #[cfg(feature = "xml")]
    urban_json_xml::register(registry);
}
