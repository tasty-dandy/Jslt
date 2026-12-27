//! Ré-écriture d'un arbre en texte de template.
//!
//! Le texte produit se ré-analyse et se comporte comme l'original ; sa mise en
//! forme peut différer, et un cast `x #type` y devient `convert(x, "type")`.

use crate::ast::{Node, NodeKind, Operator};
use crate::json;
use crate::value::Value;

/// Texte d'un nœud.
pub(crate) fn write(node: &Node) -> String {
    match &node.kind {
        NodeKind::Object(object) => {
            let special = |name: &str, node: &Option<Node>| node.as_ref().map(|n| format!("\"{name}\": {}", write(n)));
            let mut parts: Vec<String> = Vec::new();
            parts.extend(special("$directives", &object.directives));
            parts.extend(special("$source", &object.source));
            parts.extend(special("$where", &object.condition));
            parts.extend(object.variables.iter().map(|(name, node)| format!("\"{}:\": {}", key(name), write(node))));
            parts.extend(object.properties.iter().map(|(name, node)| format!("\"{}\": {}", key(name), write(node))));
            if parts.is_empty() { "{}".into() } else { format!("{{ {} }}", parts.join(", ")) }
        }
        NodeKind::Array(items) if items.is_empty() => "[]".into(),
        NodeKind::Array(items) => format!("[ {} ]", join(items)),
        NodeKind::Constant(Value::String(text)) => constant(text),
        NodeKind::Constant(value) => json::compact(value),
        NodeKind::Path(path) => match &path.variable {
            Some(variable) => format!("{variable}:{}", path.text),
            None => path.text.to_string(),
        },
        NodeKind::Variable(name) => format!("{name}:"),
        NodeKind::Binary { operator, left, right } => {
            let precedence = operator.precedence();
            // À gauche, une négation se parenthèse : en tête, `!a == b` nierait tout.
            let left = if matches!(left.kind, NodeKind::Not(_)) {
                format!("({})", write(left))
            } else {
                operand(left, |inner| inner.precedence() < precedence)
            };
            // À droite, une précédence égale aussi : `10 - (3 - 2)`.
            let right = operand(right, |inner| inner.precedence() <= precedence);
            format!("{left} {operator} {right}")
        }
        NodeKind::Not(inner) => format!("!{}", operand(inner, |_| true)),
        NodeKind::Call(call) => format!("{}({})", call.name, join(&call.arguments)),
        NodeKind::Switch(switch) => {
            let mut cases: Vec<String> =
                switch.cases.iter().map(|(name, block)| format!("\"{name}\": {}", write(block))).collect();
            cases.extend(switch.default.as_ref().map(|block| format!("\"default\": {}", write(block))));
            format!("when({}) {{ {} }}", write(&switch.expression), cases.join(", "))
        }
    }
}

fn join(nodes: &[Node]) -> String {
    nodes.iter().map(write).collect::<Vec<_>>().join(", ")
}

fn operand(node: &Node, needs_parentheses: impl Fn(Operator) -> bool) -> String {
    let text = write(node);
    match node.kind {
        NodeKind::Binary { operator, .. } if needs_parentheses(operator) => format!("({text})"),
        _ => text,
    }
}

/// Un nom de propriété garde ses échappements d'origine ; seul un `$` de tête se
/// double, sans quoi il redeviendrait une clé spéciale.
fn key(name: &str) -> String {
    if name.starts_with('$') { format!("${name}") } else { name.to_string() }
}

/// L'analyse ne défait que `\\` et `\"` : ce sont les deux seuls échappements à écrire.
fn constant(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
