//! La documentation ne peut pas diverger du moteur : ses exemples sont exécutés,
//! ses liens suivis, et chaque fonction a sa page dans les deux langues.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use urban_json::{FunctionRegistry, Template, Value};

fn docs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs")
}

/// Toutes les pages, avec leur chemin relatif à `docs/`.
fn pages() -> Vec<(String, String)> {
    let mut pages = Vec::new();
    for folder in ["", "fonctions/"] {
        for entry in std::fs::read_dir(docs().join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|extension| extension == "md") {
                let name = path.file_name().unwrap().to_str().unwrap();
                pages.push((format!("{folder}{name}"), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    pages.sort();
    pages
}

/// Blocs de code d'une page : langage et contenu.
fn blocks(page: &str) -> Vec<(&str, &str)> {
    let fences = page.split("```").skip(1).step_by(2);
    fences.filter_map(|block| block.split_once('\n')).map(|(lang, code)| (lang.trim(), code.trim())).collect()
}

/// Page sans ses blocs de code.
fn prose(page: &str) -> String {
    page.split("```").step_by(2).collect::<Vec<_>>().join("\n")
}

#[test]
fn every_example_gives_its_output() {
    let (mut french, mut english, mut failures) = (0, 0, Vec::new());
    for (name, page) in pages() {
        for window in blocks(&page).windows(3) {
            let [("jslt", template), ("json", source), (shown, expected)] = window else { continue };
            let source = Value::parse(source).unwrap();
            let actual = match *shown {
                "json" => Template::parse(template).and_then(|t| t.transform(&source)),
                "text" => Template::parse(template).and_then(|t| t.render(&source)).map(Value::from),
                _ => continue,
            };
            *if name.ends_with(".en.md") { &mut english } else { &mut french } += 1;
            let same = actual.as_ref().is_ok_and(|actual| match *shown {
                "json" => *actual == Value::parse(expected).unwrap(),
                _ => actual.to_text().replace("\r\n", "\n").trim() == *expected,
            });
            if !same {
                failures.push(format!("{name}\n{template}\n  attendu : {expected}\n  obtenu : {actual:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{} exemples faux\n{}", failures.len(), failures.join("\n\n"));
    assert!(french > 300, "{french} exemples seulement");
    assert_eq!(french, english, "un exemple n'existe que dans une langue");
}

#[test]
fn every_function_has_its_two_pages() {
    let pages = pages();
    let page = |name: &str| pages.iter().find(|(path, _)| path == name).map(|(_, text)| text.as_str());
    let summaries = [page("fonctions/sommaire.md").unwrap(), page("fonctions/sommaire.en.md").unwrap()];
    let mut expected = HashSet::from(["sommaire.md".to_string(), "sommaire.en.md".to_string()]);
    for function in FunctionRegistry::builtin().iter() {
        let name = function.name.to_lowercase();
        assert_eq!(function.doc.as_deref(), Some(format!("fonctions/{name}").as_str()));
        for ((suffix, description), summary) in
            [(".md", &function.description), (".en.md", &function.description_en)].into_iter().zip(summaries)
        {
            let file = format!("{name}{suffix}");
            let text = page(&format!("fonctions/{file}")).unwrap_or_else(|| panic!("page absente : {file}"));
            let head = format!("\n{description}\n\n```\n{}\n```\n", function.signature());
            assert!(text.contains(&head), "{file} ne dit pas la même chose que le registre :\n{head}");
            let row = format!("| [`{}`]({file}) | {} |", function.name, description.replace('|', "\\|"));
            assert!(summary.contains(&row), "sommaire à mettre à jour : {row}");
            expected.insert(file);
        }
    }
    let present = pages.iter().filter_map(|(path, _)| path.strip_prefix("fonctions/")).map(String::from);
    assert_eq!(present.collect::<HashSet<_>>(), expected);
}

#[test]
fn every_page_is_bilingual() {
    let names: HashSet<String> = pages().into_iter().map(|(name, _)| name).collect();
    for name in names.iter().filter(|name| !name.ends_with(".en.md")) {
        assert!(names.contains(&name.replace(".md", ".en.md")), "{name} n'a pas de version anglaise");
    }
}

/// Ancres des titres, à la façon de GitHub.
fn anchors(page: &str) -> HashSet<String> {
    let titles = prose(page);
    let titles = titles.lines().filter(|line| line.starts_with('#')).map(|line| line.trim_start_matches('#').trim());
    let kept = |c: &char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_');
    titles.map(|title| title.to_lowercase().chars().filter(kept).collect::<String>().replace(' ', "-")).collect()
}

#[test]
fn every_link_resolves() {
    let mut broken = Vec::new();
    for (name, page) in pages() {
        let folder = docs().join(&name).parent().unwrap().to_path_buf();
        let text = prose(&page);
        for link in text.split("](").skip(1).filter_map(|rest| rest.split_once(')')).map(|(link, _)| link) {
            if link.contains("://") {
                continue;
            }
            let (target, anchor) = link.split_once('#').unwrap_or((link, ""));
            let path = if target.is_empty() { docs().join(&name) } else { folder.join(target) };
            let found = std::fs::read_to_string(path).is_ok_and(|t| anchor.is_empty() || anchors(&t).contains(anchor));
            if !found {
                broken.push(format!("{name} -> {link}"));
            }
        }
    }
    assert!(broken.is_empty(), "liens cassés :\n{}", broken.join("\n"));
}
