//! Expressions régulières : la syntaxe usuelle, sur un moteur à budget borné.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use fancy_regex::{Captures, Regex, RegexBuilder};

use super::prelude::*;

/// Retours sur trace permis à une recherche avant de l'abandonner.
const BACKTRACK_LIMIT: usize = 1_000_000;

/// Motifs gardés compilés : une expression évaluée par élément ne se recompile pas.
const CACHED: usize = 512;

/// Motif compilé.
#[derive(Debug, Clone)]
pub(super) struct Pattern {
    regex: Regex,
}

/// Motifs compilés, par texte et prise en compte d'un saut de ligne final.
type Cache = HashMap<(String, bool), Arc<Pattern>>;

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

impl Pattern {
    /// Motif du moteur lui-même.
    ///
    /// # Panics
    ///
    /// Si le motif est mal formé : c'est une faute dans le programme.
    pub(super) fn fixed(pattern: &str) -> Self {
        Pattern { regex: Regex::new(pattern).unwrap_or_else(|e| panic!("motif {pattern} : {e}")) }
    }

    /// Motif d'un template, à appliquer à `subject`.
    pub(super) fn compile(pattern: &Value, subject: &str) -> Result<Arc<Self>> {
        // `$` vaut aussi avant un saut de ligne final ; inutile d'alourdir le motif sinon.
        let key = (pattern.to_text().to_string(), subject.ends_with('\n'));
        if let Some(known) = CACHE.lock().unwrap_or_else(PoisonError::into_inner).get(&key) {
            return Ok(known.clone());
        }
        let regex = RegexBuilder::new(&translate(&key.0, key.1))
            .backtrack_limit(BACKTRACK_LIMIT)
            .build()
            .map_err(|e| Error::new(format!("motif regex invalide {} : {e}", pattern.repr())))?;
        let compiled = Arc::new(Pattern { regex });
        let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= CACHED {
            cache.clear();
        }
        cache.insert(key, compiled.clone());
        Ok(compiled)
    }

    pub(super) fn is_match(&self, text: &str) -> Result<bool> {
        self.regex.is_match(text).map_err(too_costly)
    }

    pub(super) fn captures<'t>(&self, text: &'t str) -> Result<Option<Captures<'t, str>>> {
        self.regex.captures(text).map_err(too_costly)
    }

    /// Toutes les correspondances, y compris vides juste après une autre.
    pub(super) fn find_all<'t>(&self, text: &'t str) -> Result<Vec<Captures<'t, str>>> {
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(captures) = self.regex.captures_from_pos(text, at).map_err(too_costly)? {
            let Some(whole) = captures.get(0) else { break };
            let (empty, end) = (whole.start() == whole.end(), whole.end());
            found.push(captures);
            at = end;
            if empty {
                match text[end..].chars().next() {
                    Some(next) => at += next.len_utf8(),
                    None => break,
                }
            }
        }
        Ok(found)
    }
}

fn too_costly(error: fancy_regex::Error) -> Error {
    Error::new(format!("motif regex trop coûteux ou inapplicable : {error}"))
}

/// Réécrit un motif dans la syntaxe du moteur, là où elle s'écarte de l'usage
/// (.NET, Python, PCRE).
fn translate(pattern: &str, final_newline: bool) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut class = false;
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        at += 1;
        match c {
            '\\' => {
                let Some(&next) = chars.get(at) else {
                    out.push('\\');
                    break;
                };
                at += 1;
                match next {
                    'Z' if !class => out.push_str(r"\z"),
                    // Ailleurs `\<` est un caractère, ici une limite de mot.
                    '<' | '>' => out.push(next),
                    ' ' => out.push_str(r"\x20"),
                    next => out.extend(['\\', next]),
                }
            }
            '[' if class => out.push_str(r"\["),
            '&' | '~' if class => out.extend(['\\', c]),
            '[' => {
                class = true;
                out.push('[');
                if chars.get(at) == Some(&'^') {
                    out.push('^');
                    at += 1;
                }
                // Un crochet fermant en tête d'ensemble est un caractère.
                if chars.get(at) == Some(&']') {
                    out.push_str(r"\]");
                    at += 1;
                }
            }
            ']' if class => {
                class = false;
                out.push(']');
            }
            '{' if !class => match repetition(&chars[at..]) {
                Some(Repetition::Kept) => out.push('{'),
                Some(Repetition::FromZero) => out.push_str("{0"),
                None => out.push_str(r"\{"),
            },
            '$' if !class && final_newline => out.push_str(r"(?:$|(?=\n\z))"),
            c => out.push(c),
        }
    }
    out
}

enum Repetition {
    Kept,
    FromZero,
}

/// Ce que suit une accolade : `{2}`, `{2,}`, `{2,5}`, `{,5}`, ou rien de tel.
fn repetition(rest: &[char]) -> Option<Repetition> {
    let end = rest.iter().position(|c| *c == '}')?;
    let body: String = rest[..end].iter().collect();
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    match body.split_once(',') {
        None if !body.is_empty() && digits(&body) => Some(Repetition::Kept),
        Some((low, high)) if digits(low) && digits(high) => {
            if low.is_empty() {
                (!high.is_empty()).then_some(Repetition::FromZero)
            } else {
                Some(Repetition::Kept)
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(pattern: &str, text: &str) -> Vec<String> {
        let compiled = Pattern::compile(&Value::from(pattern), text).unwrap();
        compiled.find_all(text).unwrap().iter().map(|c| c[0].to_string()).collect()
    }

    #[test]
    fn follows_the_usual_syntax() {
        assert_eq!(found("x*", "abxd"), ["", "", "x", "", ""]);
        assert_eq!(found("a$", "a\n"), ["a"]);
        assert_eq!(found(r"a\Z", "a\n"), [""; 0]);
        assert_eq!(found(r"[[&~]+", "a[&~b"), ["[&~"]);
        assert_eq!(found("[]a]+", "]a"), ["]a"]);
        assert_eq!(found("{x}", "{x}"), ["{x}"]);
        assert_eq!(found("a{,2}b", "aab"), ["aab"]);
        assert_eq!(found(r"\<b\>", "<b>"), ["<b>"]);
        assert_eq!(found(r"(?<=a)b(?!c)", "abcab"), ["b"]);
    }

    #[test]
    fn gives_up_on_a_costly_pattern() {
        let text = "a".repeat(40);
        let pattern = Pattern::compile(&Value::from(r"^(?:(a+)+)(?!a)b$"), &text).unwrap();
        assert!(pattern.is_match(&text).is_err() || !pattern.is_match(&text).unwrap());
    }
}
