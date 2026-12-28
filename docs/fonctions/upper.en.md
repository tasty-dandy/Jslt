# `upper`

*[Français](upper.md) · English*

Text in upper case (null stays null, a non-string gives false)

```
upper(token)
```

**Example**

```jslt
{ "r": upper($.t) }
```

```json
{ "t": "acme" }
```

```json
{ "r": "ACME" }
```

| Parameter | Expected | Note |
|---|---|---|
| `token` | optional |  |

**Chapter**: [Text, regular expressions and formatting](../texte.en.md) · **Index**: [all functions](sommaire.en.md)

---

[← jslt guide](../guide.en.md)
