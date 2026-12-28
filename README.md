# urban-json (Rust)

*Français · [English](README.en.md)*

Moteur de **JSLT — JSON Stylesheet Language Transformations** : un langage de
transformation JSON → JSON piloté par template. C'est le portage en Rust de la
version Python [gaelgael5/Jslt](https://github.com/gaelgael5/Jslt), elle-même issue
de [Black-Beard-Sdk/jslt](https://github.com/Black-Beard-Sdk/jslt) (.NET).

Un template décrit la **forme du JSON voulu** ; ses valeurs lisent le document :

```rust
use urban_json::{Error, Template, Value};

fn main() -> Result<(), Error> {
    let template = Template::parse(r#"{ "name": $.user.name, "year": $.user.age + 1 }"#)?;
    let source = Value::parse(r#"{ "user": { "name": "Alice", "age": 30 } }"#)?;
    assert_eq!(template.transform(&source)?.to_json(), r#"{"name":"Alice","year":31}"#);
    Ok(())
}
```

```toml
[dependencies]
urban-json = { git = "https://github.com/tasty-dandy/Jslt" }
```

## En un coup d'œil

| Capacité | Template | Source | Résultat |
|---|---|---|---|
| JSONPath | `{ "n": $.user.name }` | `{"user":{"name":"A"}}` | `{"n":"A"}` |
| Descente récursive | `{ "ids": $..id }` | `{"a":{"id":1},"b":{"id":2}}` | `{"ids":[1,2]}` |
| Variables | `{ "u:": $.user, "n": u:$.name }` | `{"user":{"name":"B"}}` | `{"n":"B"}` |
| Valeur par défaut | `{ "v": $.x ?? "def" }` | `{}` | `{"v":"def"}` |
| Fonctions | `{ "t": sum($.n) }` | `{"n":[1,2,3]}` | `{"t":6}` |
| Conversions | `{ "i": $.s #integer }` | `{"s":"42"}` | `{"i":42}` |
| Conditions | `{ "r": when($.x) { "a": 1, "default": 0 } }` | `{"x":"a"}` | `{"r":1}` |
| Boucles | `[ { "$source": $.u, "n": $.name } ]` | `{"u":[{"name":"A"}]}` | `[{"n":"A"}]` |
| Filtres | `{ "g": $.l[?(@.n > 1)] }` | `{"l":[{"n":1},{"n":2}]}` | `{"g":{"n":2}}` |

## Documentation

Le [guide](docs/guide.md) présente chaque construction ; ses exemples sont exécutés par la suite de tests.

[Chemins JSONPath](docs/chemins.md) · [Expressions](docs/expressions.md) · [Conditions et boucles](docs/conditions-et-boucles.md) · [Données et collections](docs/collections.md) · [Nombres](docs/nombres.md) · [Texte, regex et formatage](docs/texte.md) · [Dates et heures](docs/dates.md) · [Objets](docs/objets.md) · [Types et validation](docs/types.md) · [Encodage et empreintes](docs/encodage.md) · [Sortie texte (CSV, XML, YAML…)](docs/sortie.md) · [Qualité et diagnostic](docs/qualite.md) · [Les 210 fonctions](docs/fonctions/sommaire.md) · [Plugins](docs/plugins.md) · [Intégrer le moteur](docs/integration.md) · [Extensibilité et débogage](docs/extensibilite.md) · [Différences avec la version Python](docs/differences.md)

## Le dépôt

| Dossier | Contenu |
|---|---|
| `crates/urban-json` | le moteur : analyse, exécution, JSONPath, 210 fonctions |
| `crates/urban-json-{csv,db,elastic,excel,files,html,http,phone,random,xml}` | les dix plugins |
| `crates/urban-json-plugins` | les plugins réunis, un drapeau Cargo chacun |
| `crates/urban-json-editor` | le composant web `<jslt-editor>` : coloration et complétion |
| `apps` | une page web pour essayer un template : `playground` avec serveur, `playground-web` sans (WebAssembly), [en ligne](https://tasty-dandy.github.io/Jslt/) |
| `grammar` | la grammaire de référence du langage (ANTLR), que l'analyseur suit à la main |

## Développement

Rust 1.89 au minimum.

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
node --test crates/urban-json-editor/tests/*.mjs
cargo bench -p urban-json
cargo run -p urban-json-playground      # http://127.0.0.1:8000
```

Les fichiers `golden/*.jsonl` des tests portent des cas enregistrés sur la version
Python : ils garantissent que le portage donne les mêmes résultats.

## Licence

MIT. Voir [NOTICE](NOTICE) pour l'attribution des œuvres d'origine.
