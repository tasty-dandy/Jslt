# urban-json (Rust)

*[Français](README.md) · English*

Engine for **JSLT — JSON Stylesheet Language Transformations**: a template-driven
JSON → JSON transformation language. It is the Rust port of the Python version
[gaelgael5/Jslt](https://github.com/gaelgael5/Jslt), itself derived from
[Black-Beard-Sdk/jslt](https://github.com/Black-Beard-Sdk/jslt) (.NET).

A template describes the **shape of the wanted JSON**; its values read the document:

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

## At a glance

| Feature | Template | Source | Result |
|---|---|---|---|
| JSONPath | `{ "n": $.user.name }` | `{"user":{"name":"A"}}` | `{"n":"A"}` |
| Recursive descent | `{ "ids": $..id }` | `{"a":{"id":1},"b":{"id":2}}` | `{"ids":[1,2]}` |
| Variables | `{ "u:": $.user, "n": u:$.name }` | `{"user":{"name":"B"}}` | `{"n":"B"}` |
| Default value | `{ "v": $.x ?? "def" }` | `{}` | `{"v":"def"}` |
| Functions | `{ "t": sum($.n) }` | `{"n":[1,2,3]}` | `{"t":6}` |
| Casts | `{ "i": $.s #integer }` | `{"s":"42"}` | `{"i":42}` |
| Conditions | `{ "r": when($.x) { "a": 1, "default": 0 } }` | `{"x":"a"}` | `{"r":1}` |
| Loops | `[ { "$source": $.u, "n": $.name } ]` | `{"u":[{"name":"A"}]}` | `[{"n":"A"}]` |
| Filters | `{ "g": $.l[?(@.n > 1)] }` | `{"l":[{"n":1},{"n":2}]}` | `{"g":{"n":2}}` |

## Documentation

The [guide](docs/guide.en.md) walks through every construct; its examples are run by the test suite.

[JSONPath paths](docs/chemins.en.md) · [Expressions](docs/expressions.en.md) · [Conditions and loops](docs/conditions-et-boucles.en.md) · [Data and collections](docs/collections.en.md) · [Numbers](docs/nombres.en.md) · [Text, regex and formatting](docs/texte.en.md) · [Dates and times](docs/dates.en.md) · [Objects](docs/objets.en.md) · [Types and validation](docs/types.en.md) · [Encoding and hashes](docs/encodage.en.md) · [Text output (CSV, XML, YAML…)](docs/sortie.en.md) · [Quality and diagnosis](docs/qualite.en.md) · [The 210 functions](docs/fonctions/sommaire.en.md) · [Plugins](docs/plugins.en.md) · [Embedding the engine](docs/integration.en.md) · [Extensibility and debugging](docs/extensibilite.en.md) · [Differences with the Python version](docs/differences.en.md)

## The repository

| Folder | Content |
|---|---|
| `crates/urban-json` | the engine: parsing, evaluation, JSONPath, 210 functions |
| `crates/urban-json-{csv,db,elastic,excel,files,html,http,phone,random,xml}` | the ten plugins |
| `crates/urban-json-plugins` | the plugins gathered, one Cargo feature each |
| `crates/urban-json-editor` | the `<jslt-editor>` web component: highlighting and completion |
| `apps` | a web page to try a template: `playground` with a server, `playground-web` without (WebAssembly), [online](https://tasty-dandy.github.io/Jslt/) |
| `grammar` | the reference grammar of the language (ANTLR), followed by the hand-written parser |

## Development

Rust 1.89 or later.

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
node --test crates/urban-json-editor/tests/*.mjs
cargo bench -p urban-json
cargo run -p urban-json-playground      # http://127.0.0.1:8000
```

The `golden/*.jsonl` test files hold cases recorded on the Python version: they
guarantee that the port gives the same results.

## License

MIT. See [NOTICE](NOTICE) for the attribution of the original works.
