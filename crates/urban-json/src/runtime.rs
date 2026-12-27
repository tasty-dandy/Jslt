//! Exécution d'un arbre : contexte et évaluateur.

use std::sync::Arc;

use crate::ast::{CallNode, Node, NodeKind, ObjectNode, Operator, PathNode, SwitchNode};
use crate::debug::Tracer;
use crate::error::{Error, Result};
use crate::jsonpath::JsonPath;
use crate::operators;
use crate::registry::{FunctionInfo, FunctionRegistry};
use crate::value::{MAX_DEPTH, Object, Value};

/// État d'une exécution, reçu en premier argument par chaque fonction.
pub struct Context<'a> {
    functions: &'a FunctionRegistry,
    /// Pile de la source courante ; jamais vide.
    sources: Vec<Value>,
    /// Variables visibles, de la portée la plus large à la plus proche.
    variables: Vec<(Arc<str>, Value)>,
    parameters: Arc<Object>,
    traces: Vec<Value>,
    pub(crate) token_result: Value,
    pub(crate) tracer: Option<Tracer>,
}

/// Argument non évalué : la fonction décide quand le calculer, et contre quoi.
#[derive(Clone, Copy)]
pub struct Lazy<'a>(&'a Node);

enum Argument<'a> {
    Value(Value),
    Path(Arc<JsonPath>),
    Lazy(Lazy<'a>),
}

/// Arguments d'un appel de fonction.
pub struct Args<'a> {
    info: &'a FunctionInfo,
    items: Vec<Argument<'a>>,
}

static NULL: Value = Value::Null;

impl<'a> Args<'a> {
    fn new(info: &'a FunctionInfo, items: Vec<Argument<'a>>) -> Result<Self> {
        let maximum = info.parameters.len();
        if items.len() > maximum && !info.accepts_varargs() {
            let names: Vec<&str> = info.parameters.iter().map(|p| p.name.as_str()).collect();
            return Err(Error::new(format!(
                "{} attend au plus {maximum} argument(s), {} fourni(s) : {}({})",
                info.name,
                items.len(),
                info.name,
                names.join(", ")
            )));
        }
        if let Some(missing) = info.parameters.iter().skip(items.len()).find(|p| p.required) {
            return Err(Error::new(format!("{} : argument '{}' manquant", info.name, missing.name)));
        }
        Ok(Args { info, items })
    }

    /// Nombre d'arguments écrits dans l'appel.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Vrai si l'appel n'a pas d'argument.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Valeur d'un argument ; omis, sa valeur par défaut déclarée (sinon `null`).
    pub fn get(&self, index: usize) -> &Value {
        match self.items.get(index) {
            Some(Argument::Value(value)) => value,
            Some(_) => &NULL,
            None => self.info.parameters.get(index).and_then(|p| p.default.as_ref()).unwrap_or(&NULL),
        }
    }

    /// Valeurs à partir d'une position, pour une fonction à arguments libres.
    pub fn rest(&self, from: usize) -> impl Iterator<Item = &Value> {
        (from..self.items.len()).map(|index| self.get(index))
    }

    /// Chemin d'un argument déclaré « chemin » : écrit `$.x`, ou en texte `"$.x"`.
    pub fn path(&self, index: usize) -> Result<Option<Arc<JsonPath>>> {
        match self.items.get(index) {
            Some(Argument::Path(path)) => Ok(Some(path.clone())),
            Some(Argument::Value(value)) if !value.is_null() => JsonPath::parse(&value.to_text()).map(Some),
            _ => Ok(None),
        }
    }

    /// Argument déclaré « paresseux », `None` s'il est omis.
    pub fn lazy(&self, index: usize) -> Option<Lazy<'a>> {
        match self.items.get(index) {
            Some(Argument::Lazy(lazy)) => Some(*lazy),
            _ => None,
        }
    }
}

impl<'a> Context<'a> {
    pub(crate) fn new(functions: &'a FunctionRegistry, source: Value, parameters: Arc<Object>) -> Self {
        Context {
            functions,
            sources: vec![source],
            variables: Vec::new(),
            parameters,
            traces: Vec::new(),
            token_result: Value::Null,
            tracer: None,
        }
    }

    /// Source contre laquelle les chemins `$…` se résolvent.
    pub fn source(&self) -> &Value {
        self.sources.last().unwrap_or(&NULL)
    }

    /// Réglages passés à l'exécution, lus par `param()` / `params()`.
    pub fn parameters(&self) -> &Arc<Object> {
        &self.parameters
    }

    /// Valeurs observées par `trace()` pendant cette exécution.
    pub fn traces(&self) -> &[Value] {
        &self.traces
    }

    pub(crate) fn push_trace(&mut self, trace: Value) {
        self.traces.push(trace);
    }

    pub(crate) fn take_traces(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.traces)
    }

    /// Résultat soumis à une fonction de sortie.
    pub fn token_result(&self) -> &Value {
        &self.token_result
    }

    /// Calcule un argument paresseux contre la source courante.
    pub fn force(&mut self, lazy: Lazy<'_>) -> Result<Value> {
        self.evaluate(lazy.0)
    }

    /// Calcule un argument paresseux avec `item` pour source courante. Sans
    /// expression, l'élément lui-même fait office de valeur.
    pub fn evaluate_for(&mut self, item: &Value, expression: Option<Lazy<'_>>) -> Result<Value> {
        match expression {
            None => Ok(item.clone()),
            Some(lazy) => self.with_source(item.clone(), |ctx| ctx.evaluate(lazy.0)),
        }
    }

    fn with_source<T>(&mut self, source: Value, body: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.sources.push(source);
        let result = body(self);
        self.sources.pop();
        result
    }

    // --- évaluateur -------------------------------------------------------

    pub(crate) fn evaluate(&mut self, node: &Node) -> Result<Value> {
        if self.tracer.is_none() {
            return self.evaluate_node(node);
        }
        self.trace(Some(node), |ctx| ctx.evaluate_node(node))
    }

    fn trace(&mut self, node: Option<&Node>, body: impl FnOnce(&mut Self) -> Result<Value>) -> Result<Value> {
        if let Some(tracer) = &mut self.tracer {
            tracer.enter();
        }
        let result = body(self);
        let source = self.source().clone();
        if let Some(tracer) = &mut self.tracer {
            tracer.exit(node, &source, result.as_ref().ok());
        }
        result
    }

    fn evaluate_node(&mut self, node: &Node) -> Result<Value> {
        match &node.kind {
            NodeKind::Constant(value) => Ok(value.clone()),
            NodeKind::Path(path) => Ok(self.path(path)),
            NodeKind::Variable(name) => Ok(self.variable(name)),
            NodeKind::Object(object) => match &object.source {
                None => self.object_body(object),
                Some(source) => {
                    let source = self.evaluate(source)?;
                    self.with_source(source, |ctx| ctx.object_body(object))
                }
            },
            NodeKind::Array(items) => self.array(items),
            NodeKind::Binary { operator, left, right } => self.binary(*operator, left, right),
            NodeKind::Not(operand) => Ok(operators::not(&self.evaluate(operand)?)),
            NodeKind::Call(call) => self.call(call),
            NodeKind::Switch(switch) => self.switch(switch),
        }
    }

    fn path(&self, node: &PathNode) -> Value {
        match &node.variable {
            None => node.path.evaluate(self.source()),
            Some(name) => node.path.evaluate(&self.variable(name)),
        }
    }

    /// Une variable inconnue vaut `null`.
    fn variable(&self, name: &str) -> Value {
        self.variables.iter().rev().find(|(n, _)| **n == *name).map(|(_, v)| v.clone()).unwrap_or_default()
    }

    /// Variables d'abord, dans une portée propre à l'objet, puis propriétés :
    /// l'ordre entre déclaration et usage est donc indifférent.
    fn object_body(&mut self, object: &ObjectNode) -> Result<Value> {
        let outer = self.variables.len();
        let result = self.object_members(object);
        self.variables.truncate(outer);
        result
    }

    fn object_members(&mut self, object: &ObjectNode) -> Result<Value> {
        for (name, node) in &object.variables {
            let value = self.evaluate(node)?;
            self.variables.push((name.clone(), value));
        }
        let mut members = Object::with_capacity(object.properties.len());
        for (name, node) in &object.properties {
            members.insert(name.clone(), self.evaluate(node)?);
        }
        Ok(Value::from(members))
    }

    /// Un item porteur d'un `$source` est une boucle : une entrée par élément.
    fn array(&mut self, items: &[Node]) -> Result<Value> {
        let mut result = Vec::with_capacity(items.len());
        for item in items {
            let NodeKind::Object(object) = &item.kind else {
                result.push(self.evaluate(item)?);
                continue;
            };
            let Some(source) = &object.source else {
                if self.passes(object)? {
                    result.push(self.evaluate(item)?);
                }
                continue;
            };
            match self.evaluate(source)? {
                Value::Null => {}
                Value::Array(elements) => {
                    for element in elements.iter() {
                        self.iteration(object, element.clone(), &mut result)?;
                    }
                }
                single => self.iteration(object, single, &mut result)?,
            }
        }
        Ok(Value::from(result))
    }

    fn iteration(&mut self, object: &ObjectNode, element: Value, result: &mut Vec<Value>) -> Result<()> {
        self.with_source(element, |ctx| {
            if ctx.passes(object)? {
                result.push(ctx.object_body(object)?);
            }
            Ok(())
        })
    }

    /// Seul le booléen `true` passe un `$where`.
    fn passes(&mut self, object: &ObjectNode) -> Result<bool> {
        match &object.condition {
            None => Ok(true),
            Some(condition) => Ok(matches!(self.evaluate(condition)?, Value::Bool(true))),
        }
    }

    fn binary(&mut self, operator: Operator, left: &Node, right: &Node) -> Result<Value> {
        let left = self.evaluate(left)?;
        if operator == Operator::Coalesce && !left.is_null() {
            return Ok(left);
        }
        let right = self.evaluate(right)?;
        operators::apply(operator, &left, &right)
    }

    fn call(&mut self, call: &CallNode) -> Result<Value> {
        let functions = self.functions;
        let info = functions.callable(&call.name, &call.key)?;
        let mut items = Vec::with_capacity(call.arguments.len());
        for (index, argument) in call.arguments.iter().enumerate() {
            items.push(match &argument.kind {
                NodeKind::Path(node) if info.path_args.contains(&index) => Argument::Path(node.path.clone()),
                _ if info.lazy_args.contains(&index) => Argument::Lazy(Lazy(argument)),
                _ => Argument::Value(self.evaluate(argument)?),
            });
        }
        let args = Args::new(info, items)?;
        (info.function)(self, &args)
    }

    /// Appelle une fonction de sortie avec des arguments déjà connus.
    pub(crate) fn call_output(&mut self, call: &CallNode, result: Value) -> Result<Value> {
        let info = self.functions.output(&call.name)?;
        let arguments: Result<Vec<_>> =
            call.arguments.iter().map(|node| self.evaluate(node).map(Argument::Value)).collect();
        self.token_result = result;
        let args = Args::new(info, arguments?)?;
        (info.function)(self, &args)
    }

    fn switch(&mut self, switch: &SwitchNode) -> Result<Value> {
        let value = self.evaluate(&switch.expression)?;
        for (name, block) in &switch.cases {
            if operators::equal(&value, &Value::String(name.clone()))? {
                if self.tracer.is_none() {
                    return self.evaluate(block);
                }
                return self.trace(None, |ctx| ctx.evaluate(block));
            }
        }
        match &switch.default {
            Some(block) => self.evaluate(block),
            None => Ok(Value::Null),
        }
    }
}

/// Refuse une valeur dont l'imbrication dépasse la limite du moteur.
pub(crate) fn check_depth(value: &Value) -> Result<()> {
    if value.deeper_than(MAX_DEPTH) {
        return Err(Error::new(format!("valeur imbriquée sur plus de {MAX_DEPTH} niveaux")));
    }
    Ok(())
}
