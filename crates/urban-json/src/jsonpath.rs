//! Moteur JSONPath.
//!
//! Le parcours est un simple enchaînement de rappels : aucune liste
//! intermédiaire n'est construite entre deux segments, et la position d'un nœud
//! n'est matérialisée que pour qui la demande ([`JsonPath::locate`]).

use std::cmp::Ordering;
use std::sync::Arc;

use crate::error::Result;
use crate::value::Value;

/// Chemin compilé.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JsonPath {
    segments: Vec<Segment>,
}

/// Étape d'un chemin.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    /// Ce que l'étape sélectionne.
    pub selector: Selector,
    /// Vrai pour `..` : l'étape s'applique au nœud et à tous ses descendants.
    pub recursive: bool,
}

/// Sélecteur d'une étape.
#[derive(Debug, Clone, PartialEq)]
pub enum Selector {
    /// `.nom` ou `["nom"]`.
    Name(Arc<str>),
    /// `[n]`, négatif depuis la fin.
    Index(i64),
    /// `*`.
    Wildcard,
    /// `[a:b]`.
    Slice {
        /// Premier indice, négatif depuis la fin.
        start: Option<i64>,
        /// Indice de fin, exclu.
        end: Option<i64>,
    },
    /// `[?( … )]`.
    Filter(Box<Filter>),
    /// `.length()` ou `.value()`.
    Function(PathFunction),
}

/// Fonction de chemin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathFunction {
    /// Taille d'un objet, d'un tableau ou d'un texte ; rien sinon.
    Length,
    /// Le nœud lui-même.
    Value,
}

/// Expression d'un filtre.
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    /// Constante.
    Literal(Value),
    /// Chemin depuis l'élément courant (`@`) ou la racine (`$`).
    Path {
        /// Chemin évalué.
        path: JsonPath,
        /// Vrai pour `@`.
        current: bool,
    },
    /// Négation.
    Not(Box<Filter>),
    /// Comparaison ou connecteur logique.
    Binary {
        /// Opérateur.
        operator: FilterOperator,
        /// Opérande gauche.
        left: Box<Filter>,
        /// Opérande droit.
        right: Box<Filter>,
    },
}

/// Opérateur d'un filtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum FilterOperator {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    In,
    And,
    Or,
}

impl FilterOperator {
    pub(crate) fn from_symbol(symbol: &str) -> Option<Self> {
        use FilterOperator::*;
        Some(match symbol {
            "==" => Equal,
            "!=" => NotEqual,
            "<" => Less,
            "<=" => LessOrEqual,
            ">" => Greater,
            ">=" => GreaterOrEqual,
            "in" => In,
            "&" => And,
            "|" => Or,
            _ => return None,
        })
    }

    pub(crate) fn precedence(self) -> u8 {
        match self {
            FilterOperator::Or => 0,
            FilterOperator::And => 1,
            _ => 2,
        }
    }
}

/// Clé d'un nœud dans son parent.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    /// Clé d'objet.
    Name(Arc<str>),
    /// Indice de tableau.
    Index(usize),
    /// Valeur calculée par `length()`, absente du document.
    Computed,
}

/// Position en cours de parcours : une liste chaînée sur la pile.
struct Trail<'a> {
    parent: Option<&'a Trail<'a>>,
    key: Step<'a>,
}

#[derive(Clone, Copy)]
enum Step<'a> {
    Name(&'a Arc<str>),
    Index(usize),
    Computed,
}

impl Trail<'_> {
    fn keys(trail: Option<&Trail<'_>>) -> Vec<Key> {
        let mut keys = Vec::new();
        let mut next = trail;
        while let Some(trail) = next {
            keys.push(match trail.key {
                Step::Name(name) => Key::Name(name.clone()),
                Step::Index(index) => Key::Index(index),
                Step::Computed => Key::Computed,
            });
            next = trail.parent;
        }
        keys.reverse();
        keys
    }
}

type Emit<'e> = &'e mut dyn FnMut(&Value, Option<&Trail<'_>>);

impl JsonPath {
    pub(crate) fn new(segments: Vec<Segment>) -> Self {
        JsonPath { segments }
    }

    /// Lit un chemin écrit en texte (`"$.a[0]"`).
    pub fn parse(text: &str) -> Result<Arc<JsonPath>> {
        crate::functions::support::parse_path(text)
    }

    /// Étapes du chemin.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// Vrai si le chemin désigne au plus une valeur.
    pub fn is_singular(&self) -> bool {
        self.segments.iter().all(|s| !s.recursive && matches!(s.selector, Selector::Name(_) | Selector::Index(_)))
    }

    /// Valeurs sélectionnées, dans l'ordre du document.
    pub fn select(&self, root: &Value) -> Vec<Value> {
        let mut found = Vec::new();
        walk(&self.segments, root, None, root, &mut |value, _| found.push(value.clone()));
        found
    }

    /// Valeurs sélectionnées avec leur position depuis la racine.
    pub fn locate(&self, root: &Value) -> Vec<(Vec<Key>, Value)> {
        let mut found = Vec::new();
        walk(&self.segments, root, None, root, &mut |value, trail| found.push((Trail::keys(trail), value.clone())));
        found
    }

    /// Valeur du chemin dans un template : `null` si rien ne correspond, la valeur
    /// s'il y en a une, la liste au-delà.
    pub fn evaluate(&self, root: &Value) -> Value {
        if self.is_singular() {
            return self.descend(root).cloned().unwrap_or_default();
        }
        let mut found = self.select(root);
        match found.len() {
            0 => Value::Null,
            1 => found.swap_remove(0),
            _ => Value::from(found),
        }
    }

    fn descend<'v>(&self, root: &'v Value) -> Option<&'v Value> {
        self.segments.iter().try_fold(root, |value, segment| match &segment.selector {
            Selector::Name(name) => value.get(name),
            Selector::Index(index) => {
                let items = value.as_array()?;
                items.get(resolve(*index, items.len())?)
            }
            _ => None,
        })
    }
}

/// Indice positif d'une position, `None` si elle précède le début.
fn resolve(index: i64, length: usize) -> Option<usize> {
    let index = if index < 0 { index.checked_add(length as i64)? } else { index };
    usize::try_from(index).ok()
}

fn walk(segments: &[Segment], value: &Value, trail: Option<&Trail<'_>>, root: &Value, emit: Emit<'_>) {
    let Some((segment, rest)) = segments.split_first() else {
        emit(value, trail);
        return;
    };
    select(&segment.selector, rest, value, trail, root, emit);
    if segment.recursive {
        each_child(value, trail, &mut |child, trail| walk(segments, child, trail, root, emit));
    }
}

fn each_child(value: &Value, parent: Option<&Trail<'_>>, visit: Emit<'_>) {
    match value {
        Value::Object(members) => {
            for (name, child) in members.iter() {
                visit(child, Some(&Trail { parent, key: Step::Name(name) }));
            }
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                visit(child, Some(&Trail { parent, key: Step::Index(index) }));
            }
        }
        _ => {}
    }
}

fn select(
    selector: &Selector,
    rest: &[Segment],
    value: &Value,
    parent: Option<&Trail<'_>>,
    root: &Value,
    emit: Emit<'_>,
) {
    let mut index_range = |items: &[Value], from: usize, to: usize| {
        for (index, child) in items.iter().enumerate().take(to).skip(from) {
            walk(rest, child, Some(&Trail { parent, key: Step::Index(index) }), root, emit);
        }
    };
    match selector {
        Selector::Name(name) => {
            if let Some((key, child)) = value.as_object().and_then(|members| members.get_key_value(name)) {
                walk(rest, child, Some(&Trail { parent, key: Step::Name(key) }), root, emit);
            }
        }
        Selector::Index(index) => {
            if let Some(items) = value.as_array()
                && let Some(index) = resolve(*index, items.len())
            {
                index_range(items, index, index.saturating_add(1));
            }
        }
        Selector::Slice { start, end } => {
            if let Some(items) = value.as_array() {
                let bound = |position: i64| resolve(position, items.len()).unwrap_or(0);
                index_range(items, start.map_or(0, bound), end.map_or(items.len(), bound));
            }
        }
        Selector::Wildcard => each_child(value, parent, &mut |child, trail| walk(rest, child, trail, root, emit)),
        Selector::Filter(filter) => each_child(value, parent, &mut |child, trail| {
            if truthy(&filter.evaluate(root, child)) {
                walk(rest, child, trail, root, emit);
            }
        }),
        Selector::Function(PathFunction::Value) => walk(rest, value, parent, root, emit),
        Selector::Function(PathFunction::Length) => {
            let length = match value {
                Value::Object(members) => members.len(),
                Value::Array(items) => items.len(),
                Value::String(text) => text.chars().count(),
                _ => return,
            };
            walk(rest, &Value::from(length), Some(&Trail { parent, key: Step::Computed }), root, emit);
        }
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::Array(items) => !items.is_empty(),
        _ => true,
    }
}

impl Filter {
    fn evaluate(&self, root: &Value, current: &Value) -> Value {
        match self {
            Filter::Literal(value) => value.clone(),
            Filter::Path { path, current: true } => path.evaluate(current),
            Filter::Path { path, current: false } => path.evaluate(root),
            Filter::Not(operand) => Value::Bool(!truthy(&operand.evaluate(root, current))),
            Filter::Binary { operator, left, right } => {
                Value::Bool(Self::compare(*operator, left, right, root, current))
            }
        }
    }

    fn compare(operator: FilterOperator, left: &Filter, right: &Filter, root: &Value, current: &Value) -> bool {
        let left = left.evaluate(root, current);
        match operator {
            FilterOperator::And => return truthy(&left) && truthy(&right.evaluate(root, current)),
            FilterOperator::Or => return truthy(&left) || truthy(&right.evaluate(root, current)),
            _ => {}
        }
        let right = right.evaluate(root, current);
        // Des valeurs qui ne se comparent pas (`null < 3`) ne passent aucun ordre.
        let order = || left.natural_cmp(&right);
        match operator {
            FilterOperator::Equal => left == right,
            FilterOperator::NotEqual => left != right,
            FilterOperator::Less => order() == Some(Ordering::Less),
            FilterOperator::Greater => order() == Some(Ordering::Greater),
            FilterOperator::LessOrEqual => order().is_some_and(Ordering::is_le),
            FilterOperator::GreaterOrEqual => order().is_some_and(Ordering::is_ge),
            FilterOperator::In => match &right {
                Value::Object(members) => members.values().any(|v| *v == left),
                Value::Array(items) => items.contains(&left),
                _ => false,
            },
            FilterOperator::And | FilterOperator::Or => unreachable!("traités plus haut"),
        }
    }
}
