//! Composant web `<jslt-editor>` : coloration, complétion et aide à la
//! signature pour écrire un template dans une page.
//!
//! Le composant est en JavaScript, sans dépendance ni étape de construction. Ce
//! crate en embarque les fichiers ; servez-les côte à côte, avec leur type :
//!
//! ```
//! let script = urban_json_editor::asset("jslt-editor.js").unwrap();
//! assert_eq!(script.content_type, "text/javascript; charset=utf-8");
//! ```
//!
//! La complétion des fonctions se nourrit du catalogue du registre,
//! [`FunctionRegistry::catalog`](https://docs.rs/urban-json).

/// Fichier du composant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    /// Nom sous lequel le servir.
    pub name: &'static str,
    /// Type à annoncer dans l'en-tête `Content-Type`.
    pub content_type: &'static str,
    /// Contenu.
    pub body: &'static str,
}

const JAVASCRIPT: &str = "text/javascript; charset=utf-8";

macro_rules! asset {
    ($name:literal, $content_type:expr) => {
        Asset { name: $name, content_type: $content_type, body: include_str!(concat!("../static/", $name)) }
    };
}

/// Tous les fichiers : `jslt-editor.js` importe les deux autres scripts, ils
/// doivent donc être servis dans le même dossier.
pub const ASSETS: [Asset; 4] = [
    asset!("jslt-editor.js", JAVASCRIPT),
    asset!("jslt-paths.js", JAVASCRIPT),
    asset!("jslt-signature.js", JAVASCRIPT),
    asset!("jslt-editor.css", "text/css; charset=utf-8"),
];

/// Fichier de ce nom, s'il fait partie du composant.
pub fn asset(name: &str) -> Option<&'static Asset> {
    ASSETS.iter().find(|asset| asset.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(name: &str) -> &'static str {
        asset(name).unwrap().body
    }

    #[test]
    fn the_component_and_its_imports_are_shipped() {
        let editor = body("jslt-editor.js");
        assert!(editor.contains(r#"customElements.define("jslt-editor""#));
        for line in editor.lines().filter_map(|line| line.split_once("from \"./")) {
            assert!(asset(line.1.trim_end_matches("\";")).is_some(), "{line:?}");
        }
        assert!(asset("absent.js").is_none());
    }

    #[test]
    fn hints_are_opt_in() {
        let editor = body("jslt-editor.js");
        assert!(editor.contains(r#"hasAttribute("hints")"#) && editor.contains("this._hints = false;"));
        assert!(body("jslt-paths.js").contains("export const DEFAULT_HINT_MESSAGES"));
    }

    #[test]
    fn the_signature_follows_the_caret_and_survives_a_click() {
        let editor = body("jslt-editor.js");
        for expected in [
            r#"addEventListener("click", () => this._maybeOpenSig())"#,
            r#"e.key.startsWith("Arrow")"#,
            r#"this._sigEl.addEventListener("mousedown", (e) => e.preventDefault());"#,
            r#"rel="noopener noreferrer""#,
        ] {
            assert!(editor.contains(expected), "{expected}");
        }
    }

    /// `display: …` sur une boîte l'emporte sur le `[hidden]` du navigateur :
    /// sans règle dédiée, la boîte ne se refermerait plus.
    #[test]
    fn a_box_that_sets_display_can_still_be_hidden() {
        let rules: Vec<(&str, &str)> = body("jslt-editor.css")
            .split('}')
            .filter_map(|rule| rule.split_once('{'))
            .map(|(selector, declarations)| (selector.trim(), declarations))
            .collect();
        for name in [".jslt-ac", ".jslt-sig", ".jslt-hint"] {
            let shown = rules.iter().any(|(s, d)| s.ends_with(name) && d.contains("display:"));
            let hidden = format!("{name}[hidden]");
            let hides = rules.iter().any(|(s, d)| s.contains(&hidden) && d.contains("display: none"));
            assert!(!shown || hides, "{name}");
        }
    }
}
