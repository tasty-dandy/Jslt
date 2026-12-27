# `fromentries`

*Français · [English](fromentries.en.md)*

Reconstruit un objet depuis un tableau de { key, value } ou de paires [clé, valeur]

```
fromentries(token)
```

**Exemple**

```jslt
{ "r": fromentries($.l) }
```

```json
{ "l": [{ "key": "a", "value": 1 }] }
```

```json
{ "r": { "a": 1 } }
```

| Paramètre | Attendu | Note |
|---|---|---|
| `token` | optionnel |  |

**Chapitre** : [Objets et structures profondes](../objets.md) · **Index** : [toutes les fonctions](sommaire.md)

---

[← Guide jslt](../guide.md)
