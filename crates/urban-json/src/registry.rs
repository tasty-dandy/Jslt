//! Registre des fonctions appelables dans un template.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, LazyLock};

use crate::error::{Error, Result};
use crate::functions;
use crate::runtime::{Args, Context};
use crate::value::Value;

/// Corps d'une fonction.
pub type Callable = Arc<dyn Fn(&mut Context<'_>, &Args<'_>) -> Result<Value> + Send + Sync>;

/// Famille d'une fonction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionKind {
    /// Appelable dans le corps d'un template.
    Function,
    /// Fonction de sortie, déclarée dans `$directives.output.mode`.
    Output,
}

/// Paramètre d'une fonction.
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterInfo {
    /// Nom, tel que l'aide l'affiche.
    pub name: String,
    /// Type attendu, à titre indicatif.
    pub type_name: String,
    /// Vrai si l'appel ne peut pas l'omettre.
    pub required: bool,
    /// Valeur prise quand l'argument est omis.
    pub default: Option<Value>,
    /// Vrai si le paramètre reçoit tous les arguments restants.
    pub variadic: bool,
}

/// Fonction enregistrée, avec de quoi la documenter.
#[derive(Clone)]
pub struct FunctionInfo {
    /// Nom d'appel (la casse est ignorée).
    pub name: String,
    /// Paramètres, dans l'ordre.
    pub parameters: Vec<ParameterInfo>,
    /// Type rendu, à titre indicatif.
    pub returns: String,
    /// Description en français.
    pub description: String,
    /// Description en anglais.
    pub description_en: String,
    /// Page de référence, relative à `docs/` ou URL absolue.
    pub doc: Option<String>,
    /// Positions des arguments reçus comme chemin JSONPath non évalué.
    pub path_args: Vec<usize>,
    /// Positions des arguments reçus non évalués.
    pub lazy_args: Vec<usize>,
    /// Famille.
    pub kind: FunctionKind,
    pub(crate) function: Callable,
}

impl fmt::Debug for FunctionInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FunctionInfo({})", self.signature())
    }
}

impl FunctionInfo {
    /// Déclare une fonction par sa signature.
    ///
    /// Un paramètre s'écrit `nom`, suivi au besoin de `!` (obligatoire), de
    /// `: type` et de `= défaut` (en JSON) ; `...nom` reçoit tous les arguments
    /// restants.
    ///
    /// ```
    /// use urban_json::{FunctionInfo, FunctionRegistry, Value};
    ///
    /// let mut functions = FunctionRegistry::builtin().clone();
    /// functions.register(
    ///     FunctionInfo::new("shout(text!, mark: str = \"!\")", |_, args| {
    ///         Ok(Value::from(format!("{}{}", args.get(0).to_text().to_uppercase(), args.get(1).to_text())))
    ///     })
    ///     .describe("Crie un texte", "Shouts a text"),
    /// );
    /// ```
    ///
    /// # Panics
    ///
    /// Si la signature est mal formée : c'est une faute dans le programme.
    pub fn new(
        signature: &str,
        function: impl Fn(&mut Context<'_>, &Args<'_>) -> Result<Value> + Send + Sync + 'static,
    ) -> Self {
        let (name, parameters) =
            parse_signature(signature).unwrap_or_else(|| panic!("signature de fonction invalide : {signature}"));
        FunctionInfo {
            name,
            parameters,
            returns: "Any".into(),
            description: String::new(),
            description_en: String::new(),
            doc: None,
            path_args: Vec::new(),
            lazy_args: Vec::new(),
            kind: FunctionKind::Function,
            function: Arc::new(function),
        }
    }

    /// Décrit la fonction, en français et en anglais.
    pub fn describe(mut self, french: &str, english: &str) -> Self {
        self.description = french.into();
        self.description_en = english.into();
        self
    }

    /// Indique le type rendu.
    pub fn returns(mut self, type_name: &str) -> Self {
        self.returns = type_name.into();
        self
    }

    /// Désigne les arguments reçus comme chemin JSONPath non évalué.
    pub fn path_args(mut self, positions: &[usize]) -> Self {
        self.path_args = positions.to_vec();
        self
    }

    /// Désigne les arguments reçus non évalués.
    pub fn lazy_args(mut self, positions: &[usize]) -> Self {
        self.lazy_args = positions.to_vec();
        self
    }

    /// Désigne la page de référence.
    pub fn doc(mut self, page: &str) -> Self {
        self.doc = Some(page.into());
        self
    }

    /// Fait de la fonction une fonction de sortie.
    pub fn output(mut self) -> Self {
        self.kind = FunctionKind::Output;
        self
    }

    /// Vrai si le nombre d'arguments est libre.
    pub fn accepts_varargs(&self) -> bool {
        self.parameters.iter().any(|p| p.variadic)
    }

    /// Signature lisible, p.ex. `distinct(source, path)`.
    pub fn signature(&self) -> String {
        let names: Vec<&str> = self.parameters.iter().map(|p| if p.variadic { "..." } else { &p.name }).collect();
        format!("{}({})", self.name, names.join(", "))
    }

    /// Forme JSON destinée à un éditeur de templates.
    pub fn to_value(&self) -> Value {
        let parameters = self.parameters.iter().enumerate().map(|(index, parameter)| {
            let mut members = vec![
                ("name", Value::from(parameter.name.as_str())),
                ("type", Value::from(parameter.type_name.as_str())),
                ("required", Value::from(parameter.required)),
                ("is_path", Value::from(self.path_args.contains(&index))),
                ("variadic", Value::from(parameter.variadic)),
            ];
            members.extend(parameter.default.clone().map(|default| ("default", default)));
            Value::object(members)
        });
        Value::object([
            ("name", Value::from(self.name.as_str())),
            ("description", Value::from(self.description.as_str())),
            ("description_en", Value::from(self.description_en.as_str())),
            ("doc", Value::from(self.doc.clone())),
            ("parameters", Value::array(parameters)),
            ("returns", Value::from(self.returns.as_str())),
            ("signature", Value::from(self.signature())),
            ("path_args", Value::array(self.path_args.iter().copied())),
            ("lazy_args", Value::array(self.lazy_args.iter().copied())),
            ("kind", Value::from(if self.kind == FunctionKind::Output { "output" } else { "function" })),
        ])
    }
}

fn parse_signature(signature: &str) -> Option<(String, Vec<ParameterInfo>)> {
    let (name, rest) = signature.split_once('(')?;
    let rest = rest.strip_suffix(')')?;
    if name.is_empty() {
        return None;
    }
    // Découpe sur les virgules hors guillemets (un défaut peut en contenir une).
    let mut parts = vec![String::new()];
    let (mut quoted, mut escaped) = (false, false);
    for c in rest.chars() {
        quoted ^= c == '"' && !escaped;
        escaped = c == '\\' && !escaped;
        if c == ',' && !quoted {
            parts.push(String::new());
        } else {
            parts.last_mut()?.push(c);
        }
    }
    let parts = parts.iter().map(|p| p.trim()).filter(|p| !p.is_empty());
    let parameters = parts.map(|part| {
        let (head, default) = match part.split_once('=') {
            Some((head, default)) => (head.trim(), Some(Value::parse(default.trim()).ok()?)),
            None => (part, None),
        };
        let (name, type_name) = match head.split_once(':') {
            Some((name, type_name)) => (name.trim(), type_name.trim()),
            None => (head, "Any"),
        };
        let (name, variadic) = name.strip_prefix("...").map_or((name, false), |name| (name, true));
        let (name, required) = name.strip_suffix('!').map_or((name, false), |name| (name, true));
        Some(ParameterInfo {
            name: name.into(),
            type_name: type_name.into(),
            required,
            default: default.or((!required && !variadic).then_some(Value::Null)),
            variadic,
        })
    });
    Some((name.into(), parameters.collect::<Option<_>>()?))
}

/// Table des fonctions disponibles pendant une exécution.
///
/// Un registre se clone à peu de frais : c'est la façon d'en dériver un plus
/// riche (plugins) ou plus restreint (bac à sable) sans toucher à l'original.
#[derive(Debug, Clone, Default)]
pub struct FunctionRegistry {
    functions: HashMap<Arc<str>, Arc<FunctionInfo>>,
}

static BUILTIN: LazyLock<FunctionRegistry> = LazyLock::new(|| {
    let mut registry = FunctionRegistry::new();
    functions::register(&mut registry);
    registry
});

impl FunctionRegistry {
    /// Registre vide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Fonctions du cœur, celles qu'un template utilise par défaut.
    pub fn builtin() -> &'static FunctionRegistry {
        &BUILTIN
    }

    /// Enregistre une fonction, en remplaçant celle qui porterait le même nom.
    pub fn register(&mut self, function: FunctionInfo) {
        self.functions.insert(Arc::from(function.name.to_lowercase()), Arc::new(function));
    }

    /// Retire une fonction ; dit si elle y était.
    pub fn remove(&mut self, name: &str) -> bool {
        self.functions.remove(name.to_lowercase().as_str()).is_some()
    }

    /// Vrai si la fonction est enregistrée (casse ignorée).
    pub fn contains(&self, name: &str) -> bool {
        self.describe(name).is_some()
    }

    /// Description d'une fonction.
    pub fn describe(&self, name: &str) -> Option<&FunctionInfo> {
        self.functions.get(name.to_lowercase().as_str()).map(Arc::as_ref)
    }

    /// Nombre de fonctions.
    pub fn len(&self) -> usize {
        self.functions.len()
    }

    /// Vrai si le registre est vide.
    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    /// Toutes les fonctions, triées par nom.
    pub fn iter(&self) -> impl Iterator<Item = &FunctionInfo> {
        let mut entries: Vec<_> = self.functions.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        entries.into_iter().map(|(_, info)| info.as_ref())
    }

    /// Noms des fonctions, triés.
    pub fn names(&self) -> Vec<&str> {
        self.iter().map(|info| info.name.as_str()).collect()
    }

    /// Catalogue JSON de toutes les fonctions, pour un éditeur de templates.
    pub fn catalog(&self) -> Value {
        Value::array(self.iter().map(FunctionInfo::to_value))
    }

    /// Fonction appelée dans le corps d'un template ; `key` est son nom en minuscules.
    pub(crate) fn callable(&self, name: &str, key: &str) -> Result<&FunctionInfo> {
        let info = self.functions.get(key).ok_or_else(|| Error::new(format!("fonction inconnue : {name}")))?;
        if info.kind == FunctionKind::Output {
            return Err(Error::new(format!(
                "{0} est une fonction de sortie : elle se déclare dans \
                 \"$directives\": {{\"output\": {{\"mode\": {0}(...)}}}}, pas dans le corps du template",
                info.name
            )));
        }
        Ok(info)
    }

    /// Fonction de sortie nommée par `$directives.output.mode`.
    pub(crate) fn output(&self, name: &str) -> Result<&FunctionInfo> {
        let info = self.describe(name).ok_or_else(|| Error::new(format!("fonction de sortie inconnue : {name}")))?;
        if info.kind != FunctionKind::Output {
            let outputs: Vec<&str> =
                self.iter().filter(|i| i.kind == FunctionKind::Output).map(|i| i.name.as_str()).collect();
            return Err(Error::new(format!(
                "{} n'est pas une fonction de sortie (disponibles : {})",
                info.name,
                outputs.join(", ")
            )));
        }
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_accept_any_default() {
        let info =
            FunctionInfo::new(r#"f(a!, b: str = "\"", c: str = "\\", d: str = ",", ...rest)"#, |_, _| Ok(Value::Null));
        let defaults: Vec<_> = info.parameters.iter().map(|p| p.default.clone()).collect();
        let text = |text: &str| Some(Value::from(text));
        assert_eq!(defaults, [None, text("\""), text("\\"), text(","), None]);
        assert!(info.parameters[0].required && info.accepts_varargs());
    }
}
