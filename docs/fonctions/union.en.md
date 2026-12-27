# `union`

*[Français](union.md) · English*

Flattens an array of arrays by one level

```
union(source)
```

**Example**

```jslt
{ "r": union($.l) }
```

```json
{ "l": [[1, 2], [3]] }
```

```json
{ "r": [1, 2, 3] }
```

| Parameter | Expected | Note |
|---|---|---|
| `source` | optional |  |

**Chapter**: [Data and collections](../collections.en.md) · **Index**: [all functions](sommaire.en.md)

---

[← jslt guide](../guide.en.md)
