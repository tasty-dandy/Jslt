# `urldecode`

*[Français](urldecode.md) · English*

Decodes a value coming from a URL (%20, %C3%A9…)

```
urldecode(token)
```

**Example**

```jslt
{ "r": urldecode($.t) }
```

```json
{ "t": "caf%C3%A9%20noir" }
```

```json
{ "r": "café noir" }
```

| Parameter | Expected | Note |
|---|---|---|
| `token` | optional |  |

**Chapter**: [Encoding, digests and escaping](../encodage.en.md) · **Index**: [all functions](sommaire.en.md)

---

[← jslt guide](../guide.en.md)
