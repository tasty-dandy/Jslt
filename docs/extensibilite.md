# Extensibilité, débogage et re-sérialisation — guide jslt

*Français · [English](extensibilite.en.md)*

[← Guide jslt](guide.md) · le code Rust de cette page est **compilé et exécuté par la suite de tests**.

---

## Extensibilité : fonctions et plugins

On peut **ajouter** ses propres fonctions, les **isoler**, les **découvrir**, et
brancher des **plugins**. Tout passe par un `FunctionRegistry`, que l'on donne à
l'exécution : il n'y a pas de registre global à modifier.

### Ajouter une fonction

```rust
use urban_json::support::to_i64;
use urban_json::{Error, FunctionInfo, FunctionRegistry, Options, Template, Value};

fn main() -> Result<(), Error> {
    let mut functions = FunctionRegistry::builtin().clone();
    let double = |_: &mut urban_json::Context<'_>, args: &urban_json::Args<'_>| Ok(Value::from(to_i64(args.get(0))? * 2));
    functions.register(FunctionInfo::new("double(x)", double).describe("Double un nombre", "Doubles a number"));

    let template = Template::parse(r#"{ "r": double($.n) }"#)?;
    let options = Options { functions: Some(&functions), ..Options::default() };
    let result = template.transform_with(&Value::object([("n", 21)]), options)?;
    assert_eq!(result.to_json(), r#"{"r":42}"#);
    Ok(())
}
```

La **signature** en texte dit tout des paramètres : `f(a!, b: str = "x", ...reste)`
déclare `a` requis, `b` avec un type et une valeur par défaut, puis autant
d'arguments que voulu. Un argument omis vaut son défaut, ou `null`.

`.path_args(&[1])` marque un argument reçu comme chemin JSONPath compilé, non
évalué (`args.path(1)`), comme pour `distinct`. `.lazy_args(&[1])` marque une
expression que la fonction évalue elle-même (`args.lazy(1)`), comme pour `sort`.

### Isoler un jeu de fonctions

Le registre donné à l'exécution **est** la liste des fonctions disponibles : c'est
le bac à sable.

```rust
use urban_json::FunctionRegistry;

let empty = FunctionRegistry::new();
assert!(empty.is_empty());

let mut restricted = FunctionRegistry::builtin().clone();
assert!(restricted.remove("uuid"));
assert!(FunctionRegistry::builtin().contains("uuid"));   // l'original est intact
```

### Découvrir les fonctions disponibles

```rust
use urban_json::FunctionRegistry;

let functions = FunctionRegistry::builtin();
assert_eq!(functions.names()[0], "abs");
let distinct = functions.describe("distinct").unwrap();
assert_eq!(distinct.signature(), "distinct(source, path)");
assert_eq!(distinct.path_args, [1]);
let catalog = functions.catalog().to_json();   // prêt pour un éditeur
assert!(catalog.starts_with("["));
```

`catalog()` décrit chaque fonction (nom, descriptions, paramètres, type rendu,
signature, page de documentation). C'est ce dont se nourrit le composant
`<jslt-editor>`.

### Plugins

Un plugin est un crate qui expose une fonction `register` :

```rust
use urban_json::{FunctionInfo, FunctionRegistry, Value};

pub fn register(registry: &mut FunctionRegistry) {
    registry.register(FunctionInfo::new("shout(s: str)", |_, args| {
        Ok(Value::from(format!("{}!", args.get(0).to_text().to_uppercase())))
    }));
}
```

Les [plugins officiels](plugins.md) suivent ce contrat. `urban-json-plugins` les
réunit : `urban_json_plugins::registry()` rend un registre qui les contient tous.

---

## Débogage (pas à pas)

`Template::debug` évalue le template en collectant une **trace** : une étape par
nœud évalué, avec sa position, la source courante et la valeur produite.

```rust
use urban_json::{DebugOptions, Error, Options, Template, Value};

fn main() -> Result<(), Error> {
    let template = Template::parse(r#"{ "t": sum($.n) }"#)?;
    let debug = DebugOptions { break_functions: vec!["sum".into()], ..DebugOptions::default() };
    let trace = template.debug(&Value::parse(r#"{ "n": [1, 2, 3] }"#)?, Options::default(), &debug);
    assert_eq!(trace.result.to_json(), r#"{"t":6}"#);
    let kinds: Vec<&str> = trace.steps.iter().map(|step| step.kind).collect();
    assert_eq!(kinds, ["JsltPath", "JsltFunctionCall", "JsltObject"]);
    assert!(trace.steps[1].breakpoint);
    Ok(())
}
```

**Points d'arrêt** : `break_functions` et `break_lines` marquent les étapes d'une
fonction ou d'une ligne. Si l'évaluation échoue, `error` porte le message et la
trace partielle reste disponible. Le playground (`apps/playground`) en offre un
pas à pas visuel.

---

## Re-sérialisation `to_source()`

`Template::to_source` ré-écrit un template **valide** depuis son arbre. Le texte est
équivalent en **comportement**, pas forcément identique au caractère près ; un
cast `#type` y prend la forme `convert(x, "type")`.

```rust
use urban_json::{Error, Template};

fn main() -> Result<(), Error> {
    let template = Template::parse(r#"{ "sum": $.a + $.b }"#)?;
    assert_eq!(Template::parse(&template.to_source())?.to_source(), template.to_source());
    Ok(())
}
```

---

[← Guide jslt](guide.md)
