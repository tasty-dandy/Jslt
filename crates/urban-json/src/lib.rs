//! **urban-json** : moteur de templates JSLT, JSON → JSON.
//!
//! Un template est un document JSON dont les valeurs peuvent être des chemins
//! (`$.client.nom`), des opérations ou des appels de fonction.
//!
//! ```
//! use urban_json::{Template, Value};
//!
//! let template = Template::parse(r#"{ "nom": upper($.nom), "total": sum($.notes) }"#)?;
//! let source = Value::parse(r#"{ "nom": "Ada", "notes": [1, 2, 3] }"#)?;
//! assert_eq!(template.transform(&source)?.to_json(), r#"{"nom":"ADA","total":6}"#);
//! # Ok::<(), urban_json::Error>(())
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod ast;
mod debug;
mod error;
mod functions;
mod int;
pub mod json;
pub mod jsonpath;
mod lexer;
pub mod operators;
mod output;
mod parser;
mod pytext;
mod registry;
mod runtime;
mod source;
mod value;

use std::sync::Arc;

pub use debug::{DebugOptions, DebugResult, TraceStep};
pub use error::{Error, Location, Result};
pub use functions::support;
pub use int::Int;
pub use jsonpath::JsonPath;
pub use registry::{Callable, FunctionInfo, FunctionKind, FunctionRegistry, ParameterInfo};
pub use runtime::{Args, Context, Lazy};
pub use value::{MAX_DEPTH, Object, Value};

/// Version de la bibliothèque.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Réglages d'une exécution.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options<'a> {
    /// Fonctions disponibles ; par défaut celles du cœur.
    pub functions: Option<&'a FunctionRegistry>,
    /// Objet de réglages externes, lus par `param("nom")` : une date de référence
    /// ou un numéro de lot n'est pas une donnée du document.
    pub parameters: Option<&'a Value>,
}

/// Résultat d'une exécution, avec les valeurs observées par `trace()`.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// Document transformé.
    pub result: Value,
    /// Observations de `trace()`, dans l'ordre.
    pub traces: Vec<Value>,
}

/// Template analysé, prêt à transformer autant de documents qu'on veut.
///
/// Il est immuable et se partage entre fils d'exécution.
#[derive(Debug, Clone)]
pub struct Template {
    root: ast::Node,
    output: Option<output::Output>,
}

impl Template {
    /// Analyse un template.
    pub fn parse(text: &str) -> Result<Template> {
        let root = parser::parse(text)?;
        let output = match &root.kind {
            ast::NodeKind::Object(object) => match object.directives.as_ref().map(|node| &node.kind) {
                Some(ast::NodeKind::Object(directives)) => output::parse_directive(directives)?,
                _ => None,
            },
            _ => None,
        };
        Ok(Template { root, output })
    }

    /// Racine de l'arbre du template.
    pub fn ast(&self) -> &ast::Node {
        &self.root
    }

    /// Transforme un document avec les fonctions du cœur.
    pub fn transform(&self, source: &Value) -> Result<Value> {
        self.transform_with(source, Options::default())
    }

    /// Transforme un document avec des réglages.
    pub fn transform_with(&self, source: &Value, options: Options<'_>) -> Result<Value> {
        context(source, options)?.evaluate(&self.root)
    }

    /// Transforme un document et rend aussi les observations de `trace()`.
    pub fn run(&self, source: &Value, options: Options<'_>) -> Result<Outcome> {
        let mut context = context(source, options)?;
        let result = context.evaluate(&self.root)?;
        Ok(Outcome { result, traces: context.take_traces() })
    }

    /// Transforme un document puis produit du texte selon la directive
    /// `$directives.output` ; sans directive, le JSON indenté du résultat.
    pub fn render(&self, source: &Value) -> Result<String> {
        self.render_with(source, Options::default())
    }

    /// Comme [`Template::render`], avec des réglages.
    pub fn render_with(&self, source: &Value, options: Options<'_>) -> Result<String> {
        let mut context = context(source, options)?;
        let mut result = context.evaluate(&self.root)?;
        let Some(output) = &self.output else {
            return Ok(result.to_json_pretty());
        };
        if let Some(filter) = &output.filter {
            result = filter.evaluate(&result);
        }
        Ok(context.call_output(&output.mode, result)?.to_text().to_string())
    }

    /// Exécute le template en enregistrant chaque nœud évalué. Une erreur est
    /// rapportée dans le résultat, avec la trace qui y mène.
    pub fn debug(&self, source: &Value, options: Options<'_>, debug: &DebugOptions) -> DebugResult {
        let failed = |error: Error| Some(format!("{}: {error}", error.kind()));
        let mut context = match context(source, options) {
            Ok(context) => context,
            Err(error) => return DebugResult { error: failed(error), ..DebugResult::default() },
        };
        context.tracer = Some(debug::Tracer::new(debug));
        let (result, error) = match context.evaluate(&self.root) {
            Ok(result) => (result, None),
            Err(error) => (Value::Null, failed(error)),
        };
        DebugResult { result, steps: context.tracer.take().map(|t| t.steps).unwrap_or_default(), error }
    }

    /// Ré-écrit le template depuis son arbre : un texte valide, de même
    /// comportement que l'original.
    pub fn to_source(&self) -> String {
        source::write(&self.root)
    }
}

impl std::str::FromStr for Template {
    type Err = Error;

    fn from_str(text: &str) -> Result<Template> {
        Template::parse(text)
    }
}

fn context<'a>(source: &Value, options: Options<'a>) -> Result<Context<'a>> {
    let parameters = match options.parameters {
        None | Some(Value::Null) => Arc::default(),
        Some(Value::Object(members)) => members.clone(),
        Some(other) => {
            return Err(Error::new(format!("paramètres attendus sous forme d'objet, reçu : {}", other.repr())));
        }
    };
    Ok(Context::new(options.functions.unwrap_or(FunctionRegistry::builtin()), source.clone(), parameters))
}

/// Le code Rust de la documentation est compilé et exécuté avec les tests.
#[cfg(doctest)]
mod documentation {
    #[doc = include_str!("../../../docs/extensibilite.md")]
    struct Extensibility;
    #[doc = include_str!("../../../docs/extensibilite.en.md")]
    struct ExtensibilityEnglish;
    #[doc = include_str!("../../../docs/integration.md")]
    struct Embedding;
    #[doc = include_str!("../../../docs/integration.en.md")]
    struct EmbeddingEnglish;
    #[doc = include_str!("../../../README.md")]
    struct Readme;
    #[doc = include_str!("../../../README.en.md")]
    struct ReadmeEnglish;
}
