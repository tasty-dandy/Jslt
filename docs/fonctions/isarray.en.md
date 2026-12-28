# `isarray`

*[Français](isarray.md) · English*

True when the value is a JSON array

```
isarray(token)
```

**Example**

```jslt
{ "tableau": isarray($.l), "objet": isarray($.o) }
```

```json
{ "l": [], "o": {} }
```

```json
{ "tableau": true, "objet": false }
```

| Parameter | Expected | Note |
|---|---|---|
| `token` | optional |  |

**Chapter**: [Types, error fallback and validation](../types.en.md) · **Index**: [all functions](sommaire.en.md)

---

[← jslt guide](../guide.en.md)
