# Differences with the Python version — jslt guide

*[Français](differences.md) · English*

[← jslt guide](guide.en.md)

This engine is the Rust port of [urban-json](https://github.com/gaelgael5/Jslt)
0.9.0, written in Python. The language is the same: the test suite replays more than
two thousand cases recorded on the original version. The remaining differences are
deliberate, and listed here.

| Topic | Here |
|---|---|
| **Engine** |  |
| Execution path | a single one; `build()` and the separate interpreter are gone |
| Plugins | added to a registry with `register`, instead of being discovered when installed |
| Syntax error messages | rewritten in French; only the kind and position are identical |
| `"$$source"`, `"$$type"` keys | do give the literal keys `$source` and `$type` |
| Non-text arguments of `concat`, `padleft`, `padright`, `split`, `trim` | read as text, instead of a raw Python error |
| Decimal numbers | no 28 significant digit limit |
| `format(0, "E")` | `+000` exponent |
| `dateendof` on 9999-12-31 | works |
| `limit(l, 0.5)` | the number is truncated |
| `frombase64` of a non-ASCII text | error that `trydefault` catches |
| Regular expressions | dialect of the `fancy-regex` crate; bounded work |
| Depth | 128 template levels, 512 document levels |
| **Plugins** |  |
| Errors | all caught by `trydefault` |
| `readsql` | SQLite database opened **read-only**; blobs returned as Base64 |
| PostgreSQL, MySQL | to be plugged in through the `SqlClient` trait; no driver supplied |
| `http` | keeps the parameters already in the address; response limited to 200 MB |
| `loadhtml` of a URL | a status other than 2xx is an error |
| Excel | an integral number is always written without decimals; durations and bare times as `hh:mm:ss` |
| XML with `<!ENTITY` | refused |
| CSV | separator, quote and escape must be three distinct characters |
| `getrandom_iban("SE")` | actual Swedish format |
| `getrandom_*` | names, cities and addresses come from other lists than Faker's |
| **Playground** |  |
| Malformed request | 422 status with `{"error": …}` |
