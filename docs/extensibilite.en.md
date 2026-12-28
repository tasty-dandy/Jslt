# Extensibility, debugging and re-serialization — jslt guide

*[Français](extensibilite.md) · English*

[← jslt guide](guide.en.md) · the Rust code on this page is **compiled and run by the test suite**.

---

## Extensibility: functions and plugins

You can **add** your own functions, **isolate** them, **discover** them, and plug
in **plugins**. Everything goes through a `FunctionRegistry` handed to the run:
there is no global registry to mutate.

### Adding a function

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

The text **signature** says everything about the parameters: `f(a!, b: str = "x", ...rest)`
declares `a` as required, `b` with a type and a default value, then as many
arguments as wanted. An omitted argument takes its default, or `null`.

`.path_args(&[1])` marks an argument received as a compiled, unevaluated JSONPath
(`args.path(1)`), as in `distinct`. `.lazy_args(&[1])` marks an expression that
the function evaluates itself (`args.lazy(1)`), as in `sort`.

### Isolating a set of functions

The registry handed to the run **is** the list of available functions: it is the
sandbox.

```rust
use urban_json::FunctionRegistry;

let empty = FunctionRegistry::new();
assert!(empty.is_empty());

let mut restricted = FunctionRegistry::builtin().clone();
assert!(restricted.remove("uuid"));
assert!(FunctionRegistry::builtin().contains("uuid"));   // the original is untouched
```

### Discovering the available functions

```rust
use urban_json::FunctionRegistry;

let functions = FunctionRegistry::builtin();
assert_eq!(functions.names()[0], "abs");
let distinct = functions.describe("distinct").unwrap();
assert_eq!(distinct.signature(), "distinct(source, path)");
assert_eq!(distinct.path_args, [1]);
let catalog = functions.catalog().to_json();   // ready for an editor
assert!(catalog.starts_with("["));
```

`catalog()` describes each function (name, descriptions, parameters, return type,
signature, documentation page). It is what feeds the `<jslt-editor>` component.

### Plugins

A plugin is a crate that exposes a `register` function:

```rust
use urban_json::{FunctionInfo, FunctionRegistry, Value};

pub fn register(registry: &mut FunctionRegistry) {
    registry.register(FunctionInfo::new("shout(s: str)", |_, args| {
        Ok(Value::from(format!("{}!", args.get(0).to_text().to_uppercase())))
    }));
}
```

The [official plugins](plugins.en.md) follow this contract. `urban-json-plugins`
gathers them: `urban_json_plugins::registry()` returns a registry holding them all.

---

## Debugging (step by step)

`Template::debug` evaluates the template while collecting a **trace**: one step per
evaluated node, with its position, the current source and the value produced.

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

**Breakpoints**: `break_functions` and `break_lines` mark the steps of a function
or of a line. If the evaluation fails, `error` carries the message and the partial
trace stays available. The playground (`apps/playground`) offers a visual
step-by-step view.

---

## Re-serialization `to_source()`

`Template::to_source` rewrites a **valid** template from its tree. The text is
equivalent in **behaviour**, not necessarily character for character; a `#type`
cast takes the form `convert(x, "type")`.

```rust
use urban_json::{Error, Template};

fn main() -> Result<(), Error> {
    let template = Template::parse(r#"{ "sum": $.a + $.b }"#)?;
    assert_eq!(Template::parse(&template.to_source())?.to_source(), template.to_source());
    Ok(())
}
```

---

[← jslt guide](guide.en.md)
