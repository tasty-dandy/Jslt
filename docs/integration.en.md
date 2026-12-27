# Embedding the engine — jslt guide

*[Français](integration.md) · English*

[← jslt guide](guide.en.md) · how to call the engine from a Rust application. The code on this page is **compiled and run by the test suite**.

---

## The usual path

```rust
use urban_json::{Error, Template, Value};

fn main() -> Result<(), Error> {
    let template = Template::parse(r#"{ "nom": upper($.nom) }"#)?;
    let document = Value::parse(r#"{ "nom": "Ada" }"#)?;
    let result: Value = template.transform(&document)?;
    assert_eq!(result.to_json(), r#"{"nom":"ADA"}"#);
    let text: String = template.render(&document)?;   // text, following $directives.output
    assert!(text.contains("ADA"));
    Ok(())
}
```

- A `Template` is parsed once and reused as often as wanted; it is immutable and can
  be shared between threads.
- `transform_with(&document, Options { functions, parameters })`: `functions` picks
  the set of functions, `parameters` the settings read by `param("name")`.
- `run(…)` also returns what `trace()` observed, `debug(…)` a step-by-step trace.
- The `serde_json` Cargo feature adds the conversions between `Value` and
  `serde_json::Value`.

## Errors

| `Error` | Meaning | `trydefault` |
|---|---|---|
| `Syntax` | badly written template, with line and column | — |
| `Semantic` | well-formed but inconsistent template (duplicate key…) | — |
| `Jslt` | data or usage refused by a function | catches |
| `NotImplemented` | construct recognized but not executed by the engine | lets through |
| `Runtime` | computation error (square root of a negative, argument type…) | lets through |

## Tooling a template without running it

The tree is visited with `walk`. To list the functions a template calls:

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

**To allow or deny functions, do not stop there.** An inventory **explains** a
refusal; the registry handed to the run is what **enforces** it, since it is the
only one the engine consults (see
[Isolating a set of functions](extensibilite.en.md#isolating-a-set-of-functions)).

## Untrusted templates

- Hand over a registry without plugins: the core reads no file, database or network.
- The depth of templates and documents, the work of regular expressions and the size
  of produced texts are bounded: exceeding them is an error, not a crash.
- Total **computing time** is not bounded. An application exposed to the public must
  add its own limit (a separate process that can be stopped).

---

**See also** : [Extensibility](extensibilite.en.md), [Differences with the Python version](differences.en.md).

---

[← jslt guide](guide.en.md)
