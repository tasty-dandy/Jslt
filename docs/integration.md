# Intégrer le moteur — guide jslt

*Français · [English](integration.en.md)*

[← Guide jslt](guide.md) · comment appeler le moteur depuis une application Rust. Le code de cette page est **compilé et exécuté par la suite de tests**.

---

## Le chemin courant

```rust
use urban_json::{Error, Template, Value};

fn main() -> Result<(), Error> {
    let template = Template::parse(r#"{ "nom": upper($.nom) }"#)?;
    let document = Value::parse(r#"{ "nom": "Ada" }"#)?;
    let result: Value = template.transform(&document)?;
    assert_eq!(result.to_json(), r#"{"nom":"ADA"}"#);
    let text: String = template.render(&document)?;   // texte, selon $directives.output
    assert!(text.contains("ADA"));
    Ok(())
}
```

- Un `Template` s'analyse une fois et sert autant qu'on veut ; il est immuable et se
  partage entre fils d'exécution.
- `transform_with(&document, Options { functions, parameters })` : `functions` choisit
  le jeu de fonctions, `parameters` les réglages lus par `param("nom")`.
- `run(…)` rend en plus les observations de `trace()`, `debug(…)` une trace pas à pas.
- La feature Cargo `serde_json` ajoute les conversions entre `Value` et
  `serde_json::Value`.

## Les erreurs

| `Error` | Sens | `trydefault` |
|---|---|---|
| `Syntax` | template mal écrit, avec ligne et colonne | — |
| `Semantic` | template bien formé mais incohérent (clé en double…) | — |
| `Jslt` | donnée ou usage refusé par une fonction | rattrape |
| `NotImplemented` | construction reconnue mais que le moteur n'exécute pas | laisse passer |
| `Runtime` | erreur de calcul (racine d'un négatif, type d'argument…) | laisse passer |

## Outiller un template sans l'exécuter

L'arbre se parcourt avec `walk`. Pour inventorier les fonctions qu'un template appelle :

```rust
use urban_json::ast::NodeKind;
use urban_json::{Error, Template};

fn main() -> Result<(), Error> {
    let template = Template::parse(r#"{ "a": upper($.x), "b": sort($.l, foldtext($)) }"#)?;
    let mut names = Vec::new();
    template.ast().walk(&mut |node| {
        if let NodeKind::Call(call) = &node.kind {
            names.push(call.name.to_string());
        }
    });
    names.sort();
    assert_eq!(names, ["foldtext", "sort", "upper"]);
    Ok(())
}
```

**Pour autoriser ou refuser des fonctions, ne vous arrêtez pas là.** Un inventaire
**explique** un refus ; c'est le registre donné à l'exécution qui le **tient**,
puisque le moteur ne consulte que lui (voir
[Isoler un jeu de fonctions](extensibilite.md#isoler-un-jeu-de-fonctions)).

## Templates non fiables

- Donnez un registre sans plugin : le cœur ne lit ni fichier, ni base, ni réseau.
- La profondeur des templates et des documents, le travail des expressions
  régulières et la taille des textes produits sont bornés : un dépassement est une
  erreur, pas un arrêt du programme.
- Le **temps de calcul** total n'est pas borné. Une application exposée au public
  doit ajouter sa propre limite (un processus à part que l'on peut arrêter).

---

**Voir aussi** : [Extensibilité](extensibilite.md), [Différences avec la version Python](differences.md).

---

[← Guide jslt](guide.md)
