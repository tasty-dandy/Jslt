//! Analyse d'un template : texte → arbre.
//!
//! Descente récursive sur la grammaire du langage (`grammar/`). Les erreurs de
//! *sens* (propriété en double, construction non portée) sont retenues et ne
//! sortent qu'en fin d'analyse : un texte mal formé se signale d'abord comme tel.

use std::sync::Arc;

use crate::ast::{CHAIN_PRECEDENCE, CallNode, Node, NodeKind, ObjectNode, Operator, PathNode, SwitchNode};
use crate::error::{Error, Location, Result};
use crate::int::Int;
use crate::jsonpath::{Filter, FilterOperator, JsonPath, PathFunction, Segment, Selector};
use crate::lexer::{Kind, Token, tokenize};
use crate::output;
use crate::value::{Object, Value};

/// Imbrication maximale d'un template : analyse et évaluation sont récursives.
const MAX_NESTING: usize = 128;
/// Hauteur maximale de l'arbre : une longue chaîne `a + b + c…` l'allonge aussi.
const MAX_HEIGHT: usize = 400;

/// Analyse un template complet.
pub(crate) fn parse(text: &str) -> Result<Node> {
    let mut parser = Parser { tokens: tokenize(text), at: 0, nesting: 0, deferred: None };
    let node = parser.value()?;
    if parser.peek().kind != Kind::End {
        return Err(parser.unexpected("la fin du template"));
    }
    match parser.deferred {
        Some(error) => Err(error),
        None => Ok(node),
    }
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    at: usize,
    nesting: usize,
    /// Première erreur de sens rencontrée.
    deferred: Option<Error>,
}

/// Opérateur entre deux opérandes.
enum Link {
    Chain,
    Operator(Operator),
}

impl Link {
    fn precedence(&self) -> u8 {
        match self {
            Link::Chain => CHAIN_PRECEDENCE,
            Link::Operator(operator) => operator.precedence(),
        }
    }
}

impl<'a> Parser<'a> {
    // --- jetons -----------------------------------------------------------

    fn peek(&self) -> &Token<'a> {
        &self.tokens[self.at]
    }

    fn peek_second(&self) -> &Token<'a> {
        &self.tokens[(self.at + 1).min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> Token<'a> {
        let token = self.tokens[self.at].clone();
        if token.kind != Kind::End {
            self.at += 1;
        }
        token
    }

    fn accept(&mut self, symbol: &str) -> bool {
        let found = self.peek().is(symbol);
        if found {
            self.at += 1;
        }
        found
    }

    fn expect(&mut self, symbol: &str) -> Result<()> {
        if self.accept(symbol) { Ok(()) } else { Err(self.unexpected(&format!("'{symbol}'"))) }
    }

    fn unexpected(&self, expected: &str) -> Error {
        let token = self.peek();
        token.error(match token.kind {
            Kind::End => format!("fin du template inattendue, attendu : {expected}"),
            Kind::Invalid if token.text.starts_with('"') => "chaîne mal formée ou non terminée".into(),
            Kind::Invalid => format!("caractère non reconnu : {}", token.text),
            _ => format!("'{}' inattendu, attendu : {expected}", token.text),
        })
    }

    /// Étendue du texte entre un jeton de départ et le dernier jeton consommé.
    fn since(&self, start: Location) -> Location {
        Location { stop: self.tokens[self.at.saturating_sub(1)].location.stop, ..start }
    }

    fn here(&self) -> Location {
        self.peek().location
    }

    // --- erreurs de sens --------------------------------------------------

    fn defer(&mut self, error: Error) {
        self.deferred.get_or_insert(error);
    }

    fn semantic(&mut self, message: impl Into<String>, location: Location) {
        self.defer(Error::Semantic { message: message.into(), location: Some(location) });
    }

    fn not_implemented(&mut self, message: impl Into<String>) {
        self.defer(Error::NotImplemented(message.into()));
    }

    fn nested<T>(&mut self, inner: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.nesting >= MAX_NESTING {
            return Err(self.peek().error(format!("template imbriqué sur plus de {MAX_NESTING} niveaux")));
        }
        self.nesting += 1;
        let result = inner(self);
        self.nesting -= 1;
        result
    }

    fn node(&self, kind: NodeKind, location: Location) -> Result<Node> {
        let node = Node::new(kind, location);
        if node.height() > MAX_HEIGHT {
            return Err(Error::Syntax {
                message: "expression trop longue : la découper avec des variables".into(),
                line: location.line,
                column: location.column,
                offending: None,
            });
        }
        Ok(node)
    }

    // --- valeurs ----------------------------------------------------------

    fn value(&mut self) -> Result<Node> {
        self.nested(|p| match &p.peek().kind {
            Kind::Symbol("{") => p.object(),
            Kind::Symbol("[") => p.array(),
            _ => p.operations(),
        })
    }

    fn object(&mut self) -> Result<Node> {
        let start = self.here();
        self.expect("{")?;
        let mut object = ObjectNode::default();
        if !self.accept("}") {
            loop {
                self.pair(&mut object)?;
                if !self.accept(",") {
                    break;
                }
            }
            self.expect("}")?;
        }
        self.node(NodeKind::Object(Box::new(object)), self.since(start))
    }

    fn pair(&mut self, object: &mut ObjectNode) -> Result<()> {
        let start = self.here();
        if self.peek().kind != Kind::String {
            return Err(self.unexpected("un nom de propriété entre guillemets"));
        }
        let text = self.advance().text;
        self.expect(":")?;
        let value = self.value()?;
        let location = self.since(start);

        let raw = &text[1..text.len() - 1];
        // Une clé finissant par ':' déclare une variable.
        let (name, variable) = match raw.strip_suffix(':') {
            Some(name) => (name, true),
            None => (raw, false),
        };
        let name = if let Some(escaped) = name.strip_prefix('$') {
            match name.to_lowercase().as_str() {
                "$directives" => {
                    if let NodeKind::Object(directives) = &value.kind {
                        if let Err(error) = output::parse_directive(directives) {
                            self.defer(error);
                        }
                    } else {
                        self.semantic("'$directives' attend un objet", location);
                    }
                    object.directives = Some(value);
                    return Ok(());
                }
                "$" | "$source" => {
                    object.source = Some(value);
                    return Ok(());
                }
                "$where" => {
                    object.condition = Some(value);
                    return Ok(());
                }
                // "$$x" est la propriété littérale "$x" ; toute autre clé $x est ignorée.
                _ if !escaped.starts_with('$') => return Ok(()),
                _ => escaped,
            }
        } else {
            name
        };
        if variable {
            object.variables.insert(Arc::from(name), value);
        } else if object.properties.contains_key(name) {
            self.semantic(format!("la propriété '{name}' existe déjà"), location);
        } else {
            object.properties.insert(Arc::from(name), value);
        }
        Ok(())
    }

    fn array(&mut self) -> Result<Node> {
        let start = self.here();
        self.expect("[")?;
        let mut items = Vec::new();
        if !self.accept("]") {
            items = self.list()?;
            self.expect("]")?;
        }
        self.node(NodeKind::Array(items), self.since(start))
    }

    fn list(&mut self) -> Result<Vec<Node>> {
        let mut items = vec![self.value()?];
        while self.accept(",") {
            items.push(self.value()?);
        }
        Ok(items)
    }

    // --- opérations -------------------------------------------------------

    fn operations(&mut self) -> Result<Node> {
        let start = self.here();
        // En tête, `!` nie toute l'expression : `!a == b` est `!(a == b)`.
        let negated = self.accept("!");
        let mut operands = vec![self.operation()?];
        let mut links = Vec::new();
        while let Some(link) = self.link() {
            links.push(link);
            operands.push(self.operation()?);
        }
        let location = self.since(start);
        let node = self.fold(operands, links, location)?;
        if negated { self.node(NodeKind::Not(Box::new(node)), location) } else { Ok(node) }
    }

    fn link(&mut self) -> Option<Link> {
        let Kind::Symbol(symbol) = self.peek().kind else { return None };
        let link = if symbol == "->" { Link::Chain } else { Link::Operator(Operator::from_symbol(symbol)?) };
        self.at += 1;
        Some(link)
    }

    /// Assemble les opérandes par précédence, à gauche à précédence égale.
    fn fold(&mut self, operands: Vec<Node>, links: Vec<Link>, location: Location) -> Result<Node> {
        let mut operands = operands.into_iter();
        let mut done: Vec<Node> = operands.next().into_iter().collect();
        let mut waiting: Vec<Link> = Vec::new();
        for (link, operand) in links.into_iter().zip(operands) {
            while waiting.last().is_some_and(|top| top.precedence() >= link.precedence()) {
                self.reduce(&mut done, &mut waiting, location)?;
            }
            waiting.push(link);
            done.push(operand);
        }
        while !waiting.is_empty() {
            self.reduce(&mut done, &mut waiting, location)?;
        }
        done.pop().ok_or_else(|| self.unexpected("une valeur"))
    }

    fn reduce(&mut self, done: &mut Vec<Node>, waiting: &mut Vec<Link>, location: Location) -> Result<()> {
        let (Some(right), Some(left), Some(link)) = (done.pop(), done.pop(), waiting.pop()) else {
            return Err(self.unexpected("une valeur"));
        };
        let node = match link {
            Link::Operator(operator) => {
                let kind = NodeKind::Binary { operator, left: Box::new(left), right: Box::new(right) };
                self.node(kind, location)?
            }
            // `a -> f(b)` est `f(a, b)`.
            Link::Chain => match right.kind {
                NodeKind::Call(mut call) => {
                    call.arguments.insert(0, left);
                    self.node(NodeKind::Call(call), right.location)?
                }
                _ => {
                    self.semantic("l'opérande droit de '->' doit être un appel de fonction", location);
                    left
                }
            },
        };
        done.push(node);
        Ok(())
    }

    fn operation(&mut self) -> Result<Node> {
        let start = self.here();
        if self.accept("!") {
            let operand = self.nested(Self::operation)?;
            return self.node(NodeKind::Not(Box::new(operand)), self.since(start));
        }
        if self.accept("(") {
            let inner = self.nested(Self::operations)?;
            self.expect(")")?;
            return self.cast(inner);
        }
        self.item()
    }

    /// Applique un éventuel suffixe `#type`, qui est un appel à `convert`.
    fn cast(&mut self, node: Node) -> Result<Node> {
        let Kind::Cast(name) = self.peek().kind else { return Ok(node) };
        let location = self.advance().location;
        let target = self.node(NodeKind::Constant(Value::from(name)), location)?;
        self.node(NodeKind::Call(CallNode::new("convert", vec![node, target])), location)
    }

    fn item(&mut self) -> Result<Node> {
        let token = self.peek().clone();
        let constant = match &token.kind {
            Kind::Keyword("null") => {
                self.at += 1;
                return self.node(NodeKind::Constant(Value::Null), token.location);
            }
            Kind::Keyword("contains") | Kind::Ident => return self.call(),
            Kind::Keyword("true") => Value::Bool(true),
            Kind::Keyword("false") => Value::Bool(false),
            Kind::String => Value::from(unescape(&token.text[1..token.text.len() - 1])),
            Kind::Number | Kind::SignedNumber => number(token.text),
            Kind::VariableName => return self.variable(),
            Kind::Symbol("$") => return self.path(None, token.location),
            _ => return Err(self.unexpected("une valeur")),
        };
        self.at += 1;
        let node = self.node(NodeKind::Constant(constant), token.location)?;
        self.cast(node)
    }

    fn variable(&mut self) -> Result<Node> {
        let token = self.advance();
        let name: Arc<str> = Arc::from(token.text.trim_end_matches(':'));
        if self.peek().is("$") {
            return self.path(Some(name), token.location);
        }
        let node = self.node(NodeKind::Variable(name), token.location)?;
        self.cast(node)
    }

    fn call(&mut self) -> Result<Node> {
        let start = self.here();
        let name = self.advance().text;
        self.expect("(")?;
        let mut arguments = Vec::new();
        if !self.accept(")") {
            arguments = self.list()?;
            self.expect(")")?;
        }
        let call = CallNode::new(name, arguments);
        let location = self.since(start);
        let node = self.cast_later();
        if self.peek().is("{") {
            let block = self.nested(Self::object)?;
            return self.switch(call, block, self.since(start));
        }
        if let Some(position) = node {
            self.at = position;
        }
        let node = self.node(NodeKind::Call(call), location)?;
        self.cast(node)
    }

    /// Saute un suffixe `#type` pour regarder si un bloc suit ; rend sa position.
    fn cast_later(&mut self) -> Option<usize> {
        let position = self.at;
        matches!(self.peek().kind, Kind::Cast(_)).then(|| {
            self.at += 1;
            position
        })
    }

    /// `when(x) { "cas": … }` : un bloc suit l'appel.
    fn switch(&mut self, mut call: CallNode, block: Node, location: Location) -> Result<Node> {
        if !matches!(&*call.key, "when" | "switch") {
            self.semantic(format!("argument objet invalide pour la fonction {}", call.name), location);
            return Ok(block);
        }
        let (Some(expression), true, NodeKind::Object(block)) =
            (call.arguments.pop(), call.arguments.is_empty(), block.kind)
        else {
            self.semantic("when / switch n'accepte qu'un seul argument", location);
            return self.node(NodeKind::Constant(Value::Null), location);
        };
        let mut switch = SwitchNode { expression, cases: Default::default(), default: None };
        for (name, node) in block.properties {
            if name.to_lowercase() == "default" {
                switch.default = Some(node);
            } else {
                switch.cases.insert(name, node);
            }
        }
        self.node(NodeKind::Switch(Box::new(switch)), location)
    }

    // --- chemins ----------------------------------------------------------

    fn path(&mut self, variable: Option<Arc<str>>, start: Location) -> Result<Node> {
        let first = self.at;
        self.expect("$")?;
        let segments = self.segments()?;
        let text: String = self.tokens[first..self.at].iter().map(|t| t.text).collect();
        let path = PathNode { text: Arc::from(text), path: Arc::new(JsonPath::new(segments)), variable };
        let node = self.node(NodeKind::Path(path), self.since(start))?;
        self.cast(node)
    }

    fn segments(&mut self) -> Result<Vec<Segment>> {
        let mut segments = Vec::new();
        loop {
            let recursive = self.peek().is("..");
            let selector = if recursive || self.peek().is(".") {
                self.at += 1;
                if recursive && self.peek().is("[") { self.bracket()? } else { self.bareword()? }
            } else if self.peek().is("[") {
                self.bracket()?
            } else {
                return Ok(segments);
            };
            segments.push(Segment { selector, recursive });
        }
    }

    fn bareword(&mut self) -> Result<Selector> {
        if self.accept("*") {
            return Ok(Selector::Wildcard);
        }
        let word = matches!(self.peek().kind, Kind::Ident | Kind::Keyword(_))
            && !self.peek().is_keyword("null")
            && !self.peek().is_keyword("default");
        if !word {
            return Err(self.unexpected("un nom de propriété"));
        }
        let name = self.advance().text;
        if !self.peek().is("(") {
            return Ok(Selector::Name(Arc::from(name)));
        }
        if self.path_arguments()? {
            self.not_implemented(format!("fonction de chemin '{name}' avec arguments : non portée"));
        }
        Ok(Selector::Function(match name {
            "length" => PathFunction::Length,
            "value" => PathFunction::Value,
            _ => {
                self.not_implemented(format!("fonction de chemin '{name}' : non portée"));
                PathFunction::Value
            }
        }))
    }

    /// Lit `( … )` après une fonction de chemin ; dit s'il y a des arguments.
    fn path_arguments(&mut self) -> Result<bool> {
        self.expect("(")?;
        if self.accept(")") {
            return Ok(false);
        }
        loop {
            self.nested(Self::filter_operand)?;
            if !self.accept(",") {
                break;
            }
        }
        self.expect(")")?;
        Ok(true)
    }

    fn bracket(&mut self) -> Result<Selector> {
        self.expect("[")?;
        let token = self.peek().clone();
        let selector = match &token.kind {
            Kind::String => {
                self.at += 1;
                Selector::Name(Arc::from(unescape(&token.text[1..token.text.len() - 1])))
            }
            Kind::QuotedIdent => {
                self.at += 1;
                if self.peek().is("(") {
                    self.path_arguments()?;
                }
                Selector::Name(Arc::from(token.text.trim_matches('\'')))
            }
            Kind::Symbol("*") => {
                self.at += 1;
                Selector::Wildcard
            }
            Kind::Symbol("?") => {
                self.at += 1;
                self.expect("(")?;
                let filter = self.nested(Self::filter)?;
                self.expect(")")?;
                Selector::Filter(Box::new(filter))
            }
            Kind::Symbol("$" | "@") => {
                self.at += 1;
                self.nested(Self::segments)?;
                if self.peek_second().kind == Kind::Number && (self.peek().is("+") || self.peek().is("-")) {
                    self.at += 1;
                }
                if self.peek().kind == Kind::Number {
                    self.at += 1;
                }
                self.not_implemented("sélecteur de chemin non pris en charge");
                Selector::Wildcard
            }
            Kind::Symbol(":") => {
                self.at += 1;
                let end = self.position()?;
                Selector::Slice { start: None, end: Some(end) }
            }
            Kind::Number | Kind::SignedNumber => {
                let start = self.position()?;
                if self.accept(":") {
                    let bounded = matches!(self.peek().kind, Kind::Number | Kind::SignedNumber);
                    let end = if bounded { Some(self.position()?) } else { None };
                    Selector::Slice { start: Some(start), end }
                } else {
                    Selector::Index(start)
                }
            }
            _ => return Err(self.unexpected("un sélecteur de chemin")),
        };
        self.expect("]")?;
        Ok(selector)
    }

    fn position(&mut self) -> Result<i64> {
        if !matches!(self.peek().kind, Kind::Number | Kind::SignedNumber) {
            return Err(self.unexpected("un nombre"));
        }
        let token = self.advance();
        Ok(match number(token.text) {
            Value::Int(position) => position.clamp_i64(),
            _ => {
                self.semantic(
                    format!("position entière attendue dans un chemin, reçu : {}", token.text),
                    token.location,
                );
                0
            }
        })
    }

    // --- filtres ?( … ) ---------------------------------------------------

    /// `!? a (op b)+` ou une expression seule **entre parenthèses**.
    fn filter(&mut self) -> Result<Filter> {
        let negated = self.accept("!");
        let parenthesised = self.peek().is("(");
        let mut operands = vec![self.filter_expression()?];
        let mut operators: Vec<FilterOperator> = Vec::new();
        let mut unsupported = Vec::new();
        while let Some(symbol) = self.filter_operator() {
            match FilterOperator::from_symbol(symbol) {
                Some(operator) => operators.push(operator),
                None => {
                    unsupported.push(symbol);
                    operators.push(FilterOperator::Equal);
                }
            }
            operands.push(self.filter_expression()?);
        }
        if operators.is_empty() && (negated || !parenthesised) {
            return Err(self.unexpected("un opérateur de filtre"));
        }
        if !unsupported.is_empty() {
            let names = unsupported.join(", ");
            self.not_implemented(format!("opérateur(s) de filtre non pris en charge : {names}"));
        }
        let filter = fold_filter(operands, operators);
        Ok(if negated { Filter::Not(Box::new(filter)) } else { filter })
    }

    fn filter_operator(&mut self) -> Option<&'static str> {
        let symbol = match self.peek().kind {
            Kind::Symbol(s @ ("&" | "|" | "==" | "!=" | "<" | "<=" | ">" | ">=")) => s,
            Kind::Keyword(w @ ("in" | "nin" | "subsetof" | "contains" | "size" | "empty")) => w,
            _ => return None,
        };
        self.at += 1;
        Some(symbol)
    }

    fn filter_expression(&mut self) -> Result<Filter> {
        if self.accept("!") {
            return Ok(Filter::Not(Box::new(self.nested(Self::filter_expression)?)));
        }
        if self.accept("(") {
            let inner = self.nested(Self::filter_expression)?;
            self.expect(")")?;
            return Ok(inner);
        }
        self.filter_operand()
    }

    fn filter_operand(&mut self) -> Result<Filter> {
        let token = self.peek().clone();
        let literal = match &token.kind {
            Kind::Symbol(scope @ ("$" | "@")) => {
                self.at += 1;
                let path = JsonPath::new(self.nested(Self::segments)?);
                return Ok(Filter::Path { path, current: *scope == "@" });
            }
            Kind::Symbol("[" | "{") => {
                let node = self.value()?;
                match constant(&node) {
                    Some(value) => return Ok(Filter::Literal(value)),
                    None => {
                        self.not_implemented("littéral de filtre non constant non pris en charge");
                        return Ok(Filter::Literal(Value::Null));
                    }
                }
            }
            Kind::VariableName => {
                self.not_implemented("littéral de filtre non pris en charge (variable)");
                Value::Null
            }
            Kind::String => Value::from(unescape(&token.text[1..token.text.len() - 1])),
            Kind::QuotedIdent => Value::from(token.text.trim_matches('\'')),
            Kind::Number | Kind::SignedNumber => number(token.text),
            Kind::Keyword("true") => Value::Bool(true),
            Kind::Keyword("false") => Value::Bool(false),
            Kind::Keyword("null") => Value::Null,
            _ => return Err(self.unexpected("un chemin ou une valeur")),
        };
        self.at += 1;
        Ok(Filter::Literal(literal))
    }
}

fn fold_filter(mut operands: Vec<Filter>, mut operators: Vec<FilterOperator>) -> Filter {
    for level in (0..=2).rev() {
        let mut index = 0;
        while index < operators.len() {
            if operators[index].precedence() == level {
                let right = operands.remove(index + 1);
                let left = std::mem::replace(&mut operands[index], Filter::Literal(Value::Null));
                let operator = operators.remove(index);
                operands[index] = Filter::Binary { operator, left: Box::new(left), right: Box::new(right) };
            } else {
                index += 1;
            }
        }
    }
    operands.swap_remove(0)
}

/// Valeur d'un sous-arbre fait uniquement de constantes.
fn constant(node: &Node) -> Option<Value> {
    match &node.kind {
        NodeKind::Constant(value) => Some(value.clone()),
        NodeKind::Array(items) => items.iter().map(constant).collect::<Option<Vec<_>>>().map(Value::from),
        NodeKind::Object(object) => {
            let members = object.properties.iter().map(|(name, value)| Some((name.clone(), constant(value)?)));
            members.collect::<Option<Object>>().map(Value::from)
        }
        _ => None,
    }
}

/// Nombre tel qu'écrit : entier sans point ni exposant, flottant sinon.
fn number(text: &str) -> Value {
    match Int::parse_radix(text, 10) {
        Some(int) => Value::Int(int),
        None => Value::Float(text.parse().unwrap_or(f64::NAN)),
    }
}

/// Déséchappe une chaîne à la manière du langage : après une barre oblique
/// inverse, `\`, `"`, `t`, `n` et `r` se gardent **eux-mêmes** ; les autres
/// séquences restent telles quelles.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(&next @ ('\\' | '"' | 't' | 'n' | 'r'))) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}
