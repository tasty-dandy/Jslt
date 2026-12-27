//! Exemples prêts à charger. Ils n'utilisent que les fonctions du cœur, et un
//! test vérifie qu'ils s'exécutent tous.

/// Exemple proposé dans la page.
pub struct Example {
    pub name: &'static str,
    pub template: &'static str,
    pub source: &'static str,
}

pub const EXAMPLES: &[Example] = &[
    Example {
        name: "Champs & calcul",
        template: r#"{
  "name": $.user.name,
  "year": $.user.age + 1
}"#,
        source: r#"{ "user": { "name": "Alice", "age": 30 } }"#,
    },
    Example {
        name: "Descente récursive",
        template: r#"{ "ids": $..id }"#,
        source: r#"{ "a": { "id": 1 }, "b": { "nested": { "id": 2 } }, "c": { "id": 3 } }"#,
    },
    Example {
        name: "Variables & projection",
        template: r#"{ "u:": $.user, "nom": u:$.name, "ville": u:$.city }"#,
        source: r#"{ "user": { "name": "Bob", "city": "Lyon" } }"#,
    },
    Example {
        name: "Coalescence (valeur par défaut)",
        template: r#"{ "ville": $.user.city ?? "inconnue" }"#,
        source: r#"{ "user": { "name": "Z" } }"#,
    },
    Example {
        name: "Fonctions",
        template: r#"{ "total": sum($.n), "maj": upper($.s) }"#,
        source: r#"{ "n": [1, 2, 3], "s": "hi" }"#,
    },
    Example {
        name: "Expressions régulières",
        template: r#"{
  "valide": regexismatch($.mail, "^[\\w.]+@[\\w.]+\\.[a-z]+$"),
  "nombres": regexmatches($.s, "\\d+")
}"#,
        source: r#"{ "mail": "bob@ex.fr", "s": "lot 12, ref 345" }"#,
    },
    Example {
        name: "when / switch",
        template: r#"{ "statut": when($.code) { "200": "ok", "404": "introuvable", "default": "autre" } }"#,
        source: r#"{ "code": 404 }"#,
    },
    Example {
        name: "Boucle + filtre",
        template: r#"[ { "$source": $.items[?(@.ok == true)], "v": $.n } ]"#,
        source: r#"{ "items": [ { "n": 1, "ok": true }, { "n": 2, "ok": false }, { "n": 3, "ok": true } ] }"#,
    },
    Example { name: "Cast #integer", template: r#"{ "i": $.s #integer }"#, source: r#"{ "s": "42" }"# },
];
