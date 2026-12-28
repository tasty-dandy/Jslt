# `hexdecode`

*[Français](hexdecode.md) · English*

Reads hexadecimal text back into a UTF-8 string

```
hexdecode(token)
```

**Example**

```jslt
{ "r": hexdecode($.t) }
```

```json
{ "t": "616263" }
```

```json
{ "r": "abc" }
```

| Parameter | Expected | Note |
|---|---|---|
| `token` | optional |  |

**Chapter**: [Encoding, digests and escaping](../encodage.en.md) · **Index**: [all functions](sommaire.en.md)

---

[← jslt guide](../guide.en.md)
