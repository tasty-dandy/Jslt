//! Trace d'exécution pas à pas.
//!
//! Une étape par nœud évalué, enregistrée quand sa valeur est connue : les
//! enfants précèdent donc leur parent.

use std::collections::HashSet;

use crate::ast::{Node, NodeKind};
use crate::value::Value;

/// Réglages d'une exécution tracée.
#[derive(Debug, Clone)]
pub struct DebugOptions {
    /// Fonctions dont l'appel est marqué comme point d'arrêt.
    pub break_functions: Vec<String>,
    /// Lignes du template marquées comme points d'arrêt.
    pub break_lines: Vec<usize>,
    /// Nombre maximal d'étapes conservées.
    pub max_steps: usize,
}

impl Default for DebugOptions {
    fn default() -> Self {
        DebugOptions { break_functions: Vec::new(), break_lines: Vec::new(), max_steps: 10_000 }
    }
}

/// Une étape : un nœud évalué.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceStep {
    /// Rang de l'étape.
    pub index: usize,
    /// Imbrication du nœud dans le template.
    pub depth: usize,
    /// Nature du nœud.
    pub kind: &'static str,
    /// Ligne, à partir de 1.
    pub line: Option<usize>,
    /// Colonne, à partir de 0.
    pub column: Option<usize>,
    /// Texte court du nœud (`$.a`, `sum(…)`).
    pub expression: Option<String>,
    /// Fonction appelée.
    pub function: Option<String>,
    /// Source courante au moment de l'évaluation.
    pub source: Value,
    /// Valeur produite.
    pub result: Value,
    /// Vrai si l'étape correspond à un point d'arrêt demandé.
    pub breakpoint: bool,
}

/// Résultat d'une exécution tracée. Une erreur est rapportée ici et non levée :
/// la trace partielle est justement ce qui aide à la comprendre.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DebugResult {
    /// Valeur finale (`null` en cas d'erreur).
    pub result: Value,
    /// Étapes, dans l'ordre d'évaluation.
    pub steps: Vec<TraceStep>,
    /// Erreur, sous la forme `Famille: message`.
    pub error: Option<String>,
}

impl TraceStep {
    /// Forme JSON de l'étape.
    pub fn to_value(&self) -> Value {
        Value::object([
            ("index", Value::from(self.index)),
            ("depth", Value::from(self.depth)),
            ("kind", Value::from(self.kind)),
            ("line", Value::from(self.line)),
            ("column", Value::from(self.column)),
            ("expression", Value::from(self.expression.clone())),
            ("function", Value::from(self.function.clone())),
            ("source", self.source.clone()),
            ("result", self.result.clone()),
            ("breakpoint", Value::from(self.breakpoint)),
        ])
    }
}

impl DebugResult {
    /// Forme JSON du résultat, pour un outil.
    pub fn to_value(&self) -> Value {
        Value::object([
            ("result", self.result.clone()),
            ("steps", Value::array(self.steps.iter().map(TraceStep::to_value))),
            ("error", Value::from(self.error.clone())),
        ])
    }
}

/// Collecteur d'étapes branché sur l'évaluateur.
pub(crate) struct Tracer {
    pub steps: Vec<TraceStep>,
    depth: usize,
    break_functions: HashSet<String>,
    break_lines: HashSet<usize>,
    max_steps: usize,
}

impl Tracer {
    pub fn new(options: &DebugOptions) -> Self {
        Tracer {
            steps: Vec::new(),
            depth: 0,
            break_functions: options.break_functions.iter().map(|f| f.to_lowercase()).collect(),
            break_lines: options.break_lines.iter().copied().collect(),
            max_steps: options.max_steps,
        }
    }

    pub fn enter(&mut self) {
        self.depth += 1;
    }

    /// Fin d'évaluation d'un nœud (`None` : le cas retenu d'un `when`). Un nœud en
    /// erreur n'a pas de valeur, donc pas d'étape.
    pub fn exit(&mut self, node: Option<&Node>, source: &Value, result: Option<&Value>) {
        self.depth -= 1;
        let Some(result) = result else { return };
        if self.steps.len() >= self.max_steps {
            return;
        }
        let function = node.and_then(|node| match &node.kind {
            NodeKind::Call(call) => Some(call.name.to_string()),
            _ => None,
        });
        let line = node.map(|node| node.location.line);
        let breakpoint = function.as_ref().is_some_and(|f| self.break_functions.contains(&f.to_lowercase()))
            || line.is_some_and(|line| self.break_lines.contains(&line));
        self.steps.push(TraceStep {
            index: self.steps.len(),
            depth: self.depth,
            kind: node.map_or("JsltSwitchCase", Node::kind_name),
            line,
            column: node.map(|node| node.location.column),
            expression: node.and_then(label),
            function,
            source: source.clone(),
            result: result.clone(),
            breakpoint,
        });
    }
}

fn label(node: &Node) -> Option<String> {
    Some(match &node.kind {
        NodeKind::Call(call) if call.arguments.is_empty() => format!("{}()", call.name),
        NodeKind::Call(call) => format!("{}(…)", call.name),
        NodeKind::Path(path) => match &path.variable {
            Some(variable) => format!("{variable}:{}", path.text),
            None => path.text.to_string(),
        },
        NodeKind::Variable(name) => format!("{name}:"),
        NodeKind::Constant(value) => value.repr(),
        _ => return None,
    })
}
