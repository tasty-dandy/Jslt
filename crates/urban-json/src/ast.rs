//! Arbre d'un template analysé.
//!
//! L'arbre est public : un outil peut inventorier les fonctions appelées, les
//! chemins lus… [`Node::walk`] visite tous les nœuds.

use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;

use crate::error::Location;
use crate::jsonpath::JsonPath;
use crate::value::Value;

/// Nœud de l'arbre, avec sa position dans le template.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Contenu du nœud.
    pub kind: NodeKind,
    /// Position dans le texte du template.
    pub location: Location,
    height: usize,
}

/// Contenu d'un nœud.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    /// Objet `{ … }`.
    Object(Box<ObjectNode>),
    /// Tableau `[ … ]`.
    Array(Vec<Node>),
    /// Constante.
    Constant(Value),
    /// Chemin `$.a.b`, éventuellement depuis une variable (`nom:$.a`).
    Path(PathNode),
    /// Lecture d'une variable (`nom:`).
    Variable(Arc<str>),
    /// Opération à deux opérandes.
    Binary {
        /// Opérateur.
        operator: Operator,
        /// Opérande gauche.
        left: Box<Node>,
        /// Opérande droit.
        right: Box<Node>,
    },
    /// Négation `!x`.
    Not(Box<Node>),
    /// Appel de fonction ; un cast `x #type` est un appel à `convert`.
    Call(CallNode),
    /// `when(x) { "cas": …, "default": … }`.
    Switch(Box<SwitchNode>),
}

/// Contenu d'un objet.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ObjectNode {
    /// `$source` : ce qui devient la source courante dans l'objet.
    pub source: Option<Node>,
    /// `$where` : condition d'émission dans un tableau.
    pub condition: Option<Node>,
    /// Variables déclarées (`"nom:": …`).
    pub variables: IndexMap<Arc<str>, Node>,
    /// Propriétés émises.
    pub properties: IndexMap<Arc<str>, Node>,
    /// `$directives`, jamais émis dans le résultat.
    pub directives: Option<Node>,
}

/// Chemin JSONPath compilé à l'analyse.
#[derive(Debug, Clone, PartialEq)]
pub struct PathNode {
    /// Texte du chemin, sans espaces.
    pub text: Arc<str>,
    /// Chemin compilé.
    pub path: Arc<JsonPath>,
    /// Variable dont part le chemin ; la source courante sinon.
    pub variable: Option<Arc<str>>,
}

/// Appel de fonction.
#[derive(Debug, Clone, PartialEq)]
pub struct CallNode {
    /// Nom tel qu'écrit dans le template.
    pub name: Arc<str>,
    /// Nom en minuscules, clé du registre.
    pub(crate) key: Arc<str>,
    /// Arguments, dans l'ordre.
    pub arguments: Vec<Node>,
}

impl CallNode {
    pub(crate) fn new(name: &str, arguments: Vec<Node>) -> Self {
        CallNode { name: Arc::from(name), key: Arc::from(name.to_lowercase()), arguments }
    }
}

/// Aiguillage `when` / `switch`.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchNode {
    /// Valeur comparée à chaque cas.
    pub expression: Node,
    /// Cas, dans l'ordre : valeur attendue et bloc rendu.
    pub cases: IndexMap<Arc<str>, Node>,
    /// Bloc rendu si aucun cas ne convient.
    pub default: Option<Node>,
}

/// Opérateur binaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operator {
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `%`
    Modulo,
    /// `^` : OU exclusif entier, pas une puissance.
    Xor,
    /// `&` : ET bit à bit.
    BitAnd,
    /// `|` : OU bit à bit.
    BitOr,
    /// `&&`
    And,
    /// `||`
    Or,
    /// `??`
    Coalesce,
}

impl Operator {
    pub(crate) fn from_symbol(symbol: &str) -> Option<Self> {
        use Operator::*;
        Some(match symbol {
            "==" => Equal,
            "!=" => NotEqual,
            ">" => Greater,
            ">=" => GreaterOrEqual,
            "<" => Less,
            "<=" => LessOrEqual,
            "+" => Add,
            "-" => Subtract,
            "*" => Multiply,
            "/" => Divide,
            "%" => Modulo,
            "^" => Xor,
            "&" => BitAnd,
            "|" => BitOr,
            "&&" => And,
            "||" => Or,
            "??" => Coalesce,
            _ => return None,
        })
    }

    /// Symbole dans un template.
    pub fn symbol(self) -> &'static str {
        use Operator::*;
        match self {
            Equal => "==",
            NotEqual => "!=",
            Greater => ">",
            GreaterOrEqual => ">=",
            Less => "<",
            LessOrEqual => "<=",
            Add => "+",
            Subtract => "-",
            Multiply => "*",
            Divide => "/",
            Modulo => "%",
            Xor => "^",
            BitAnd => "&",
            BitOr => "|",
            And => "&&",
            Or => "||",
            Coalesce => "??",
        }
    }

    /// Nom cité dans les messages d'erreur.
    pub(crate) fn name(self) -> &'static str {
        use Operator::*;
        match self {
            Equal => "EQUAL",
            NotEqual => "NOT_EQUAL",
            Greater => "GREATER_THAN",
            GreaterOrEqual => "GREATER_THAN_OR_EQUAL",
            Less => "LESS_THAN",
            LessOrEqual => "LESS_THAN_OR_EQUAL",
            Add => "ADD",
            Subtract => "SUBTRACT",
            Multiply => "MULTIPLY",
            Divide => "DIVIDE",
            Modulo => "MODULO",
            Xor => "POWER",
            BitAnd => "AND",
            BitOr => "OR",
            And => "AND_EXCLUSIVE",
            Or => "OR_EXCLUSIVE",
            Coalesce => "COALESCE",
        }
    }

    /// Précédence : plus haut lie plus fort. Tous associent à gauche.
    ///
    /// `??` passe avant les comparaisons (comme en Swift et Kotlin, pas comme en
    /// C#) : sinon `$.x ?? "d" == "v"` se lirait `$.x ?? ("d" == "v")`.
    pub fn precedence(self) -> u8 {
        use Operator::*;
        match self {
            Multiply | Divide | Modulo | Xor => 8,
            Add | Subtract => 7,
            Coalesce => 6,
            Less | LessOrEqual | Greater | GreaterOrEqual => 5,
            Equal | NotEqual => 4,
            BitAnd | BitOr => 3,
            And => 2,
            Or => 1,
        }
    }
}

/// Précédence du chaînage `->`, au-dessus de tous les opérateurs.
pub(crate) const CHAIN_PRECEDENCE: u8 = 9;

impl fmt::Display for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

impl Node {
    pub(crate) fn new(kind: NodeKind, location: Location) -> Self {
        let mut node = Node { kind, location, height: 0 };
        node.height = 1 + node.children().iter().map(|child| child.height).max().unwrap_or(0);
        node
    }

    /// Nombre de niveaux de l'arbre sous ce nœud, lui compris.
    pub(crate) fn height(&self) -> usize {
        self.height
    }

    /// Nœuds directement contenus, dans l'ordre d'évaluation.
    pub fn children(&self) -> Vec<&Node> {
        match &self.kind {
            NodeKind::Object(object) => object
                .source
                .iter()
                .chain(&object.condition)
                .chain(object.variables.values())
                .chain(object.properties.values())
                .chain(&object.directives)
                .collect(),
            NodeKind::Array(items) => items.iter().collect(),
            NodeKind::Constant(_) | NodeKind::Path(_) | NodeKind::Variable(_) => Vec::new(),
            NodeKind::Binary { left, right, .. } => vec![left, right],
            NodeKind::Not(operand) => vec![operand],
            NodeKind::Call(call) => call.arguments.iter().collect(),
            NodeKind::Switch(switch) => {
                std::iter::once(&switch.expression).chain(switch.cases.values()).chain(&switch.default).collect()
            }
        }
    }

    /// Visite ce nœud puis tous ceux qu'il contient.
    pub fn walk<'a>(&'a self, visit: &mut dyn FnMut(&'a Node)) {
        visit(self);
        for child in self.children() {
            child.walk(visit);
        }
    }

    /// Nom de la nature du nœud, celui des étapes de débogage.
    pub fn kind_name(&self) -> &'static str {
        match &self.kind {
            NodeKind::Object(_) => "JsltObject",
            NodeKind::Array(_) => "JsltArray",
            NodeKind::Constant(_) => "JsltConstant",
            NodeKind::Path(_) => "JsltPath",
            NodeKind::Variable(_) => "JsltVariable",
            NodeKind::Binary { .. } => "JsltBinaryOperator",
            NodeKind::Not(_) => "JsltOperator",
            NodeKind::Call(_) => "JsltFunctionCall",
            NodeKind::Switch(_) => "JsltSwitch",
        }
    }
}
