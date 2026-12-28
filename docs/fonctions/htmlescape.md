# `htmlescape`

*Français · [English](htmlescape.en.md)*

Échappe les caractères qui ont un sens en HTML (< > & " ')

```
htmlescape(token)
```

**Exemple**

```jslt
{ "r": htmlescape($.t) }
```

```json
{ "t": "<b>ok</b>" }
```

```json
{ "r": "&lt;b&gt;ok&lt;/b&gt;" }
```

| Paramètre | Attendu | Note |
|---|---|---|
| `token` | optionnel |  |

**Chapitre** : [Encodage, empreintes et échappement](../encodage.md) · **Index** : [toutes les fonctions](sommaire.md)

---

[← Guide jslt](../guide.md)
