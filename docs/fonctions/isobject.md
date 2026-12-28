# `isobject`

*Français · [English](isobject.en.md)*

Vrai si la valeur est un objet JSON

```
isobject(token)
```

**Exemple**

```jslt
{ "objet": isobject($.o), "tableau": isobject($.l) }
```

```json
{ "o": {}, "l": [] }
```

```json
{ "objet": true, "tableau": false }
```

| Paramètre | Attendu | Note |
|---|---|---|
| `token` | optionnel |  |

**Chapitre** : [Types, repli sur erreur et validation](../types.md) · **Index** : [toutes les fonctions](sommaire.md)

---

[← Guide jslt](../guide.md)
