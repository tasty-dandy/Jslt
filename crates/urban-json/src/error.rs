//! Erreurs publiques du moteur.

use std::fmt;

/// Résultat d'une opération du moteur.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Position d'un nœud dans le texte du template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Location {
    /// Ligne, à partir de 1.
    pub line: usize,
    /// Colonne en caractères, à partir de 0.
    pub column: usize,
    /// Indice (en caractères) du premier caractère du nœud.
    pub start: usize,
    /// Indice (en caractères) du dernier caractère du nœud, inclus.
    pub stop: usize,
}

/// Toutes les erreurs que le moteur peut rendre.
///
/// `trydefault` ne rattrape que la « famille jslt » ([`Error::is_catchable`]) :
/// une construction non portée ou une erreur d'exécution brute signale un
/// défaut du template ou du moteur, pas un cas limite de données.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// Erreur de données ou d'usage d'une fonction.
    Jslt(String),
    /// Texte de template syntaxiquement invalide.
    Syntax {
        /// Description de l'erreur, sans la position.
        message: String,
        /// Ligne fautive, à partir de 1.
        line: usize,
        /// Colonne fautive, à partir de 0.
        column: usize,
        /// Texte fautif, s'il est connu.
        offending: Option<String>,
    },
    /// Template bien formé mais incohérent (propriété en double…).
    Semantic {
        /// Description de l'erreur.
        message: String,
        /// Position du nœud fautif.
        location: Option<Location>,
    },
    /// Construction reconnue par la grammaire mais que le moteur n'exécute pas.
    NotImplemented(String),
    /// Erreur d'exécution hors de la famille jslt (domaine mathématique, type
    /// d'argument…), que `trydefault` laisse passer.
    Runtime {
        /// Nom de la famille d'erreur (`ValueError`, `TypeError`, `OSError`…).
        kind: &'static str,
        /// Description de l'erreur.
        message: String,
    },
}

impl Error {
    /// Erreur jslt ordinaire.
    pub fn new(message: impl Into<String>) -> Self {
        Error::Jslt(message.into())
    }

    /// Erreur d'exécution hors de la famille jslt.
    pub fn runtime(kind: &'static str, message: impl Into<String>) -> Self {
        Error::Runtime { kind, message: message.into() }
    }

    pub(crate) fn value(message: impl Into<String>) -> Self {
        Self::runtime("ValueError", message)
    }

    pub(crate) fn type_error(message: impl Into<String>) -> Self {
        Self::runtime("TypeError", message)
    }

    pub(crate) fn overflow(message: impl Into<String>) -> Self {
        Self::runtime("OverflowError", message)
    }

    /// Vrai si l'erreur appartient à la famille jslt, donc rattrapable par
    /// `trydefault`.
    pub fn is_catchable(&self) -> bool {
        matches!(self, Error::Jslt(_) | Error::Syntax { .. } | Error::Semantic { .. })
    }

    /// Nom court de la famille d'erreur, celui qu'affiche la trace de débogage.
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Jslt(_) => "JsltError",
            Error::Syntax { .. } => "JsltSyntaxError",
            Error::Semantic { .. } => "JsltSemanticError",
            Error::NotImplemented(_) => "NotImplementedError",
            Error::Runtime { kind, .. } => kind,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Jslt(message)
            | Error::NotImplemented(message)
            | Error::Semantic { message, .. }
            | Error::Runtime { message, .. } => f.write_str(message),
            Error::Syntax { message, line, column, .. } => {
                write!(f, "{message} (ligne {line}, colonne {column})")
            }
        }
    }
}

impl std::error::Error for Error {}
