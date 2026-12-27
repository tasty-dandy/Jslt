# `padleft`

*[Français](padleft.md) · English*

Pads the text on the left up to length with the 1st character of charset (space by default)

```
padleft(token, length, charset)
```

**Example**

```jslt
{ "r": padleft($.t, 6, "0") }
```

```json
{ "t": "42" }
```

```json
{ "r": "000042" }
```

| Parameter | Expected | Note |
|---|---|---|
| `token` | optional |  |
| `length` | optional |  |
| `charset` | optional |  |

**Chapter**: [Text, regular expressions and formatting](../texte.en.md) · **Index**: [all functions](sommaire.en.md)

---

[← jslt guide](../guide.en.md)
