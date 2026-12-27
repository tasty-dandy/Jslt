# `urldecode`

*Français · [English](urldecode.en.md)*

Décode une valeur venue d'une URL (%20, %C3%A9…)

```
urldecode(token)
```

**Exemple**

```jslt
{ "r": urldecode($.t) }
```

```json
{ "t": "caf%C3%A9%20noir" }
```

```json
{ "r": "café noir" }
```

| Paramètre | Attendu | Note |
|---|---|---|
| `token` | optionnel |  |

**Chapitre** : [Encodage, empreintes et échappement](../encodage.md) · **Index** : [toutes les fonctions](sommaire.md)

---

[← Guide jslt](../guide.md)
