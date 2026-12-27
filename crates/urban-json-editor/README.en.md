# urban-json-editor

*[Français](README.md) · English*

The `<jslt-editor>` web component: **highlighting**, **completion** (functions and
source document paths) and **signature help** for writing a JSLT template in a page.
No dependency and no build step on the browser side.

The component is taken as is from the Python version; this crate embeds its four
files (`ASSETS`), to be served **side by side**: `jslt-editor.js` imports the other
two scripts.

## Integration (axum)

```rust
async fn editor(Path(name): Path<String>) -> Response {
    match urban_json_editor::asset(&name) {
        Some(asset) => ([(header::CONTENT_TYPE, asset.content_type)], asset.body).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

let functions = Value::object([("functions", FunctionRegistry::builtin().catalog())]).to_json();
let app = Router::new()
    .route("/jslt-editor/{name}", get(editor))
    .route("/api/functions", get(|| async { ([(header::CONTENT_TYPE, "application/json")], functions) }));
```

In the page:

```html
<link rel="stylesheet" href="/jslt-editor/jslt-editor.css">
<script type="module" src="/jslt-editor/jslt-editor.js"></script>

<jslt-editor id="ed" catalog-url="/api/functions"></jslt-editor>
<script>
  const ed = document.getElementById("ed");
  ed.value = '{ "n": $.x }';
  ed.source = '{ "x": 1 }';   // source document -> path completion
  ed.addEventListener("input", () => console.log(ed.value));
</script>
```

## Path completion

Two ways to feed the suggestions, one completion engine:

```js
ed.source = '{ "Account": [{ "Name": "ACME" }] }';   // a source document
// or, when the host computes the paths from its input model:
ed.setPaths([
  "$.Account[0].PickupReference",
  { path: "$.Account[0].Name", type: "string", description: "legal name" },
]);
// or, loaded by the component itself:
// <jslt-editor paths-url="/api/source-paths"></jslt-editor>   -> {paths:[…]} or [...]
```

The host's paths **take precedence** over the document when both are supplied
(they describe the model, where a document is only one instance of it). An
invalid source JSON, an empty or missing list: no path suggestions, functions
are still suggested. Triggers:

| Typing | Suggestions |
|---|---|
| `$`, `$.`, `$.user.` | keys of the object reached |
| `$.items.` | keys of the elements, **prefixed with `[*]`** (`$.items.name` is `null` in the engine) |
| `$.items[` | `[*]`, `[0]`, `[1]`… (or the keys, for an object) |
| `$..` | keys at any depth |
| `@.` inside a `[?(…)]` filter | keys of the filtered element |
| `$.` inside a `{ "$source": … }` loop | keys of the **iterated element**, not of the root |

Every suggestion shows the type and a preview of the value (`object · 3 keys`,
`text · "Alice"`…) — or the type **declared** by the host (`string · legal
name`), defaulting to `value`. Subscripts are never invented: a list containing
only `$.Account[0]` will not suggest `[1]`. A key that is not an identifier is
inserted in bracket form (`$.user["home town"]`). No function is suggested
inside a path, and no key is suggested when the path does not resolve: better
nothing than a wrong suggestion.

### Why nothing is suggested (diagnostic messages)

An empty list used to mean six different things: a syntax error, a non-existent
segment, a loop that designates nothing, a missing source document… and also
“you are in the right place, there is nothing below”. The component now tells
them apart, and can say so where the list would have opened.

**Opt-in**: without the attribute, the component stays as silent as in 0.2.x — a
component that suddenly starts talking in every project using it would be a
breaking change.

```html
<jslt-editor hints></jslt-editor>          <!-- or ed.hints = true -->
```

```js
// The texts are overridable by cause CODE (the component carries no i18n
// machinery); a code left alone keeps its shipped text.
ed.setMessages({
  "at-outside-filter": "@ only denotes an element inside a [?(…)] filter",
  "unknown-segment": "{segment} is not in the source document",
});
```

| Code | Situation |
|---|---|
| `no-source-doc` | no source document, or an unreadable one |
| `at-outside-filter` | `@` outside any filter (`{ "a": @. }`) |
| `at-filter-without-brackets` | `@` inside a `?(…)` **without brackets** (the engine rejects it) |
| `unknown-segment` | segment absent from the document (`$.Unknown.`) — data `{segment}` |
| `loop-source-incomplete` | the `$source` path is still being typed |
| `loop-source-empty` | `$source` designating no collection — data `{path}` |
| `filter-path-unknown` | filtered collection that cannot be resolved (`sum($.a)[?(@.`) |
| `filter-path-empty` | filtered collection not found — data `{path}` |
| `no-children` | leaf node: right place, nothing below |
| `no-match` | no key starts with what is typed — data `{prefix}` |

A message **never replaces a list**: it only shows up when no suggestion was
possible, and it does not show up outside a path (it answers a gesture, it does
not comment on typing). It disappears on the next keystroke and on `Escape`,
captures no key, and forbids nothing: the editor informs, it does not validate
the template — saying whether a template compiles remains the engine's job.

## Signature help

From the opening parenthesis on, the call surrounding the caret is recalled with
the **parameter being typed in bold**; it follows the commas, and the commas of
an array or an object **do not count** (`sort($.l, [$.a, $.b], …)` stays on the
2nd parameter while the keys are being written). The help answers the **caret's
position**, not the typing: clicking inside the parentheses of a call already
written reopens it, which is the gesture of someone coming back to fix an
argument.

The signature is a **link** to the function's reference page, opened in a new
tab:

```html
<jslt-editor lang="en" docs-base="https://github.com/gaelgael5/Jslt/blob/main/docs/"></jslt-editor>
```

| Attribute | Purpose |
|---|---|
| `lang` | language of the tooltip **and** of the page it points at; failing that, the document's (`<html lang>`), then the browser's |
| `docs-base` | root of the reference pages; failing that, the public repository |

The URL comes from the catalogue's `doc` field (`fonctions/<name>`), to which the
language appends `.md` or `.en.md` — it is **not** built from the name: a plugin
function has no page in this repository, and a built link would be dead. An entry
without `doc` is shown without a link; a plugin hosting its own documentation
passes the full URL (`FunctionInfo::doc`). The description
follows the same language (the catalogue's `description_en`), and falls back to
French when the translation is missing — an empty tooltip would teach nothing.

## Component API

- Property `value` (get/set) — the template text (source of truth).
- Property `source` (get/set) / `setSource(doc)` — source document (object,
  array or JSON text) the suggested paths are derived from.
- Property `paths` (get/set) / `setPaths(list)` — paths computed by the host:
  `"$.a[0].b"` or `{path, type, description}`. Take precedence over `source`.
- Attribute `paths-url` — URL to load those paths from (`{paths:[…]}` or `[…]`).
- `setCatalog(list)` — supplies the intellisense catalogue programmatically.
- Attribute `hints` / property `hints` (get/set) — enables the diagnostic
  messages (**default: off**, no message).
- `setMessages(dict)` — texts of the messages by cause code, merged with the
  defaults (`DEFAULT_HINT_MESSAGES`, exported by `jslt-paths.js`).
- Attribute `catalog-url` — URL to load the catalogue from (`{functions:[...]}`).
- Attributes `lang` and `docs-base` — the reader's language and the root of the
  reference pages linked from the signature help.
- Event `input` — emitted on every change.
- Keyboard: while the suggestion list is open, the editor **captures** `Tab`,
  `Enter`, `Escape` and ↑/↓ (`preventDefault`); a host wiring `Enter` or `Tab`
  should test `event.defaultPrevented`. With no list open, `Tab` indents by two
  spaces and other keys reach the host.
- CSS variables `--jslt-ed-*` are overridable (colours, font, height).
