//! Directive de sortie `$directives.output`.
//!
//! ```text
//! "$directives": { "output": { "filter": $.datas, "mode": to_json(true) } }
//! ```
//!
//! La directive ne paraît jamais dans le résultat de `transform` ; `render`
//! l'applique pour produire un texte.

use std::sync::Arc;

use crate::ast::{CallNode, Node, NodeKind, ObjectNode};
use crate::error::{Error, Result};
use crate::jsonpath::JsonPath;
use crate::value::Value;

/// Directive de sortie d'un template.
#[derive(Debug, Clone)]
pub(crate) struct Output {
    /// Fonction de sortie, arguments non évalués.
    pub mode: CallNode,
    /// Chemin appliqué au résultat avant la sortie.
    pub filter: Option<Arc<JsonPath>>,
}

fn invalid(message: &str, node: &Node) -> Error {
    Error::Semantic { message: message.into(), location: Some(node.location) }
}

/// Lit la clé `output` ; les autres clés de `$directives` sont ignorées.
pub(crate) fn parse_directive(directives: &ObjectNode) -> Result<Option<Output>> {
    let Some((_, node)) = directives.properties.iter().find(|(name, _)| name.to_lowercase() == "output") else {
        return Ok(None);
    };
    let NodeKind::Object(output) = &node.kind else {
        return Err(invalid("'$directives.output' attend un objet", node));
    };
    let (mut mode, mut filter) = (None, None);
    for (name, node) in &output.properties {
        match name.to_lowercase().as_str() {
            "mode" => match &node.kind {
                NodeKind::Call(call) => mode = Some(call.clone()),
                _ => {
                    return Err(invalid("'mode' attend une fonction de sortie, p.ex. to_json() ou to_block()", node));
                }
            },
            "filter" => filter = Some(filter_path(node)?),
            "write" => {
                return Err(Error::NotImplemented(
                    "'$directives.output.write' : les fonctions d'écriture (to_file…) ne sont pas portées".into(),
                ));
            }
            _ => {}
        }
    }
    match mode {
        Some(mode) => Ok(Some(Output { mode, filter })),
        None => Err(invalid("'$directives.output' exige la propriété 'mode' (p.ex. to_json(), to_block())", node)),
    }
}

fn filter_path(node: &Node) -> Result<Arc<JsonPath>> {
    match &node.kind {
        NodeKind::Path(path) if path.variable.is_none() => Ok(path.path.clone()),
        NodeKind::Constant(Value::String(text)) => JsonPath::parse(text).map_err(|error| match error {
            Error::Jslt(message) => invalid(&message, node),
            other => other,
        }),
        _ => Err(invalid("'filter' attend un chemin JSONPath, p.ex. $.datas", node)),
    }
}
