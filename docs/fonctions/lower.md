# `lower`

*Français · [English](lower.en.md)*

Texte en minuscules (null reste null, une non-chaîne donne false)

```
lower(token)
```

**Exemple**

```jslt
{ "r": lower($.t) }
```

```json
{ "t": "ACME SA" }
```

```json
{ "r": "acme sa" }
```

| Paramètre | Attendu | Note |
|---|---|---|
| `token` | optionnel |  |

**Chapitre** : [Texte, expressions régulières et formatage](../texte.md) · **Index** : [toutes les fonctions](sommaire.md)

---

[← Guide jslt](../guide.md)
