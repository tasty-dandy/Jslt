# Plugins — jslt guide

*[Français](plugins.md) · English*

[← jslt guide](guide.en.md) · the functions that read files, a database or the network, or draw at random, live outside the core.

---

## Enabling them

```toml
[dependencies]
urban-json = { git = "https://github.com/tasty-dandy/Jslt" }
urban-json-plugins = { git = "https://github.com/tasty-dandy/Jslt", default-features = false, features = ["csv", "xml"] }
```

```rust
let functions = urban_json_plugins::registry();
let options = Options { functions: Some(&functions), ..Options::default() };
template.transform_with(&document, options)?;
```

Without `default-features = false`, every plugin is active. Each one is also a crate
usable on its own: `urban_json_csv::register(&mut functions)`.

> **Security.** A template given these functions can read your files, databases and
> network. Keep them for trusted templates, and build neither an address nor an SQL
> query from data that is not trusted.

## CSV

```text
loadcsv(source_path, has_header=true, separator=";", quote="\"", escape="\\", excluded_columns, exclude_null_and_empty=false)
parsecsv(text, …)
loadmcsv(source_path, rule_payload, encoding="utf-8-sig", ignore_empty=false)
```

`loadcsv` returns an array of objects, one per line; `parsecsv` does the same on a
text already at hand. Cells are typed (`true`, `12`, `1.5`), headers cleaned up
(accents removed, spaces as `_`). Without a header, columns are named `Column0`,
`Column1`…

`loadmcsv` reads a file where each line starts with a **record type**, declared by a
`#DEF` line. The `"CATALOG:BOOK|DVD"` rules say which type nests into which:

```text
#DEF;CATALOG;id;name
#DEF;BOOK;code;title
CATALOG;1;Librairie
BOOK;a;Alpha
BOOK;b;Beta
#END
```

## XML

```text
loadxml(source_path, attribute_prefix="@", text_key="#text", strip_namespaces=true)
parsexml(text, …)
```

| XML | JSON |
|---|---|
| `<a>v</a>` | `{"a": "v"}` |
| `<a x="1">v</a>` | `{"a": {"@x": "1", "#text": "v"}}` |
| `<a/>` | `{"a": null}` |
| `<a><b>1</b><b>2</b></a>` | `{"a": {"b": ["1", "2"]}}` |

Values stay texts. A document that declares entities is refused.

## JSON files and paths

| Function | Role |
|---|---|
| `loadjson(path)` | content of a JSON file (`null` when it does not exist) |
| `iteratejsonfile(path, $.items[*].id)` | elements of a JSON file selected by a path |
| `concatpath(["data", "a.json"])` | joined path; an absolute segment restarts from the root |

## HTML

`loadhtml(path_or_url)` returns the page as:

```json
{ "#id": "#document", "content": { "#id": "p", "class": "x", "content": "#text: Bonjour" } }
```

## Excel

`loadxlssheet(workbook, { … })` reads an `.xlsx` or `.xls` sheet;
`loadxls(workbook, "config.json")` takes its configuration from a file.

```json
{ "FirstRowHasColumnName": true, "HeaderLine": 0, "Tablename": "Feuil1",
  "AddRowNumber": true, "ByPassEmptyObject": true,
  "Columns": [ { "Index": 0, "Name": "id", "Type": "integer", "Trimmed": true, "BypassEmptyValue": true } ] }
```

Without `Columns`, every column is read. Without `Tablename`, the workbook must have
a single sheet.

## SQL

```jslt
{ "cx:": connectsql("sqlite", "app.db"),
  "users": [ { "$source": readsql(cx:, "SELECT id, name FROM users"), "id": $.id } ] }
```

Each row is an object, numbered by `$_line`. SQLite is supplied, read-only. Another
database is plugged in through the `SqlClient` trait:

```rust
let query = |connection: &str, sql: &str| -> urban_json::Result<Table> { /* … */ };
Clients::default().with("postgresql", query).register(&mut functions);
```

## HTTP

```jslt
{ "r:": http({ "method": "GET", "url": "https://api.example.com/users",
               "headers": { "Authorization": $.token }, "query": { "page": 1 }, "timeout": 10 }),
  "code": r:$.status, "users": r:$.body.items }
```

- `http(request)` returns `{ status, headers, body }`, whatever the status; the body is
  parsed when it is JSON. Default timeout: 30 s. Redirects are not followed.
- `httpget(url, headers)` returns the body directly.
- `loadhttpgetjson(host, path)` returns the JSON, or `null` when the status is not 2xx.

## Elasticsearch

```jslt
{ "es:": esconnect("https://localhost:9200", $.api_key),
  "docs": essearch(es:, "products", { "match": { "category": "book" } }, 50) }
```

`esconnect(hosts, api_key, username, password, verify_certs)`; when `hosts` is a
list, nodes are tried in order. `essearch` returns the `_source` of each document
found.

## Phone

`phoneisvalid("+33 6 12 34 56 78")` → `true`; `phoneisvalid("06 12 34 56 78", "FR")` →
`true`; a national number without a region → `false`.

## Random data

| Family | Functions |
|---|---|
| Numbers | `getrandom_integer`, `_long`, `_short`, `_byte`, `_double`, `_float` — `(minimum, exclusiveMinimum, maximum, exclusiveMaximum)` |
| Text | `getrandom_string(min_length, max_length, pattern)`, `_lipsum(paragraphs)`, `_password(token, length)`, `_naughtystrings()` |
| People, places | `getrandom_firstname`, `_lastname`, `_fullname`, `_email`, `_city`, `_country` |
| Network | `getrandom_ipv4`, `_ipv6`, `_macaddress(minimum, maximum)` |
| Bank | `getrandom_iban(country, include_iban, include_bban)` |
| Time | `getrandom_datatime`, `_timespan` |
| Other | `getrandom_boolean`, `_binary(min_length, max_length)`, `_in_list(items)` |

Draws are cryptographic. An impossible interval is an explicit error.

---

[← jslt guide](guide.en.md)
