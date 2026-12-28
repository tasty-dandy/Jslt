# `parsejson`

*[Français](parsejson.md) · English*

Reads JSON text and returns the matching value (object, array or scalar)

```
parsejson(token)
```

**Example**

```jslt
{ "r": select(parsejson($.t), $.ville) }
```

```json
{ "t": "{\"ville\": \"Lyon\"}" }
```

```json
{ "r": "Lyon" }
```

| Parameter | Expected | Note |
|---|---|---|
| `token` | optional |  |

**Good to know**

- Unreadable text **raises** rather than giving `null`: the fault shows where it is.

**Chapter**: [Types, error fallback and validation](../types.en.md) · **Index**: [all functions](sommaire.en.md)

---

[← jslt guide](../guide.en.md)
