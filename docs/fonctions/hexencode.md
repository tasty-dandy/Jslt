# `hexencode`

*Français · [English](hexencode.en.md)*

Écrit les octets UTF-8 d'une valeur en hexadécimal

```
hexencode(token)
```

**Exemple**

```jslt
{ "r": hexencode($.t) }
```

```json
{ "t": "abc" }
```

```json
{ "r": "616263" }
```

| Paramètre | Attendu | Note |
|---|---|---|
| `token` | optionnel |  |

**Chapitre** : [Encodage, empreintes et échappement](../encodage.md) · **Index** : [toutes les fonctions](sommaire.md)

---

[← Guide jslt](../guide.md)
