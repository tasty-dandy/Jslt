# `hexdecode`

*Français · [English](hexdecode.en.md)*

Relit un texte hexadécimal en chaîne UTF-8

```
hexdecode(token)
```

**Exemple**

```jslt
{ "r": hexdecode($.t) }
```

```json
{ "t": "616263" }
```

```json
{ "r": "abc" }
```

| Paramètre | Attendu | Note |
|---|---|---|
| `token` | optionnel |  |

**Chapitre** : [Encodage, empreintes et échappement](../encodage.md) · **Index** : [toutes les fonctions](sommaire.md)

---

[← Guide jslt](../guide.md)
