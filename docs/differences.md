# Différences avec la version Python — guide jslt

*Français · [English](differences.en.md)*

[← Guide jslt](guide.md)

Ce moteur est le portage en Rust d'[urban-json](https://github.com/gaelgael5/Jslt)
0.9.0, écrit en Python. Le langage est le même : la suite de tests rejoue plus de
deux mille cas enregistrés sur la version d'origine. Les écarts qui restent sont
voulus, et listés ici.

| Sujet | Ici |
|---|---|
| **Moteur** |  |
| Chemin d'exécution | un seul ; `build()` et l'interpréteur séparé disparaissent |
| Plugins | inscrits dans un registre par `register`, au lieu d'être découverts à l'installation |
| Messages d'erreur de syntaxe | réécrits en français ; seules la nature et la position sont identiques |
| Clés `"$$source"`, `"$$type"` | donnent bien les clés littérales `$source` et `$type` |
| Arguments non textuels de `concat`, `padleft`, `padright`, `split`, `trim` | lus comme du texte, au lieu d'une erreur Python brute |
| Nombres décimaux | pas de limite à 28 chiffres significatifs |
| `format(0, "E")` | exposant `+000` |
| `dateendof` au 31/12/9999 | fonctionne |
| `limit(l, 0.5)` | le nombre est tronqué |
| `frombase64` d'un texte non ASCII | erreur rattrapable par `trydefault` |
| Expressions régulières | dialecte du crate `fancy-regex` ; travail borné |
| Profondeur | 128 niveaux de template, 512 de document |
| **Plugins** |  |
| Erreurs | toutes rattrapables par `trydefault` |
| `readsql` | base SQLite ouverte en **lecture seule** ; binaires rendus en Base64 |
| PostgreSQL, MySQL | à brancher avec le trait `SqlClient` ; aucun pilote fourni |
| `http` | garde les paramètres déjà présents dans l'adresse ; réponse limitée à 200 Mo |
| `loadhtml` d'une URL | un statut autre que 2xx est une erreur |
| Excel | un nombre entier s'écrit toujours sans décimale ; durées et heures seules en `hh:mm:ss` |
| XML avec `<!ENTITY` | refusé |
| CSV | séparateur, guillemet et échappement doivent être trois caractères distincts |
| `getrandom_iban("SE")` | vrai format suédois |
| `getrandom_*` | noms, villes et adresses viennent d'autres listes que celles de Faker |
| **Playground** |  |
| Requête mal formée | statut 422 avec `{"error": …}` |
