# Plugins — guide jslt

*Français · [English](plugins.en.md)*

[← Guide jslt](guide.md) · les fonctions qui lisent des fichiers, une base ou le réseau, ou qui tirent au hasard, vivent hors du cœur.

---

## Les activer

```toml
[dependencies]
urban-json = { git = "https://github.com/tasty-dandy/Jslt" }
urban-json-plugins = { git = "https://github.com/tasty-dandy/Jslt", default-features = false, features = ["csv", "xml"] }
```

```rust
let functions = urban_json_plugins::registry();
let options = Options { functions: Some(&functions), ..Options::default() };
template.transform_with(&document, options)?;
```

Sans `default-features = false`, tous les plugins sont actifs. Chacun est aussi un
crate utilisable seul : `urban_json_csv::register(&mut functions)`.

> **Sécurité.** Un template à qui l'on donne ces fonctions peut lire vos fichiers,
> vos bases et votre réseau. Réservez-les aux templates de confiance, et ne
> construisez ni adresse ni requête SQL à partir de données qui ne le sont pas.

## CSV

```text
loadcsv(source_path, has_header=true, separator=";", quote="\"", escape="\\", excluded_columns, exclude_null_and_empty=false)
parsecsv(text, …)
loadmcsv(source_path, rule_payload, encoding="utf-8-sig", ignore_empty=false)
```

`loadcsv` rend un tableau d'objets, un par ligne ; `parsecsv` fait de même sur un
texte déjà en main. Les cellules sont typées (`true`, `12`, `1.5`), les entêtes
assainis (accents retirés, espaces en `_`). Sans entête, les colonnes s'appellent
`Column0`, `Column1`…

`loadmcsv` lit un fichier où chaque ligne commence par un **type
d'enregistrement**, déclaré par une ligne `#DEF`. Les règles `"CATALOG:BOOK|DVD"`
disent quel type s'imbrique dans quel autre :

```text
#DEF;CATALOG;id;name
#DEF;BOOK;code;title
CATALOG;1;Librairie
BOOK;a;Alpha
BOOK;b;Beta
#END
```

## XML

```text
loadxml(source_path, attribute_prefix="@", text_key="#text", strip_namespaces=true)
parsexml(text, …)
```

| XML | JSON |
|---|---|
| `<a>v</a>` | `{"a": "v"}` |
| `<a x="1">v</a>` | `{"a": {"@x": "1", "#text": "v"}}` |
| `<a/>` | `{"a": null}` |
| `<a><b>1</b><b>2</b></a>` | `{"a": {"b": ["1", "2"]}}` |

Les valeurs restent des textes. Un document qui déclare des entités est refusé.

## Fichiers JSON et chemins

| Fonction | Rôle |
|---|---|
| `loadjson(path)` | contenu d'un fichier JSON (`null` s'il n'existe pas) |
| `iteratejsonfile(path, $.items[*].id)` | éléments d'un fichier JSON choisis par un chemin |
| `concatpath(["data", "a.json"])` | chemin assemblé ; un segment absolu repart de la racine |

## HTML

`loadhtml(chemin_ou_url)` rend la page sous la forme :

```json
{ "#id": "#document", "content": { "#id": "p", "class": "x", "content": "#text: Bonjour" } }
```

## Excel

`loadxlssheet(classeur, { … })` lit une feuille `.xlsx` ou `.xls` ;
`loadxls(classeur, "config.json")` prend sa configuration dans un fichier.

```json
{ "FirstRowHasColumnName": true, "HeaderLine": 0, "Tablename": "Feuil1",
  "AddRowNumber": true, "ByPassEmptyObject": true,
  "Columns": [ { "Index": 0, "Name": "id", "Type": "integer", "Trimmed": true, "BypassEmptyValue": true } ] }
```

Sans `Columns`, toutes les colonnes sont lues. Sans `Tablename`, le classeur ne doit
avoir qu'une feuille.

## SQL

```jslt
{ "cx:": connectsql("sqlite", "app.db"),
  "users": [ { "$source": readsql(cx:, "SELECT id, name FROM users"), "id": $.id } ] }
```

Chaque ligne est un objet, numéroté par `$_line`. SQLite est fourni, en lecture
seule. Une autre base se branche avec le trait `SqlClient` :

```rust
let query = |connection: &str, sql: &str| -> urban_json::Result<Table> { /* … */ };
Clients::default().with("postgresql", query).register(&mut functions);
```

## HTTP

```jslt
{ "r:": http({ "method": "GET", "url": "https://api.example.com/users",
               "headers": { "Authorization": $.token }, "query": { "page": 1 }, "timeout": 10 }),
  "code": r:$.status, "users": r:$.body.items }
```

- `http(requête)` rend `{ status, headers, body }`, quel que soit le statut ; le corps
  est analysé s'il est en JSON. Délai par défaut : 30 s. Les redirections ne sont
  pas suivies.
- `httpget(url, entêtes)` rend directement le corps.
- `loadhttpgetjson(hôte, chemin)` rend le JSON, ou `null` si le statut n'est pas 2xx.

## Elasticsearch

```jslt
{ "es:": esconnect("https://localhost:9200", $.api_key),
  "docs": essearch(es:, "products", { "match": { "category": "book" } }, 50) }
```

`esconnect(hosts, api_key, username, password, verify_certs)` ; si `hosts` est une
liste, les nœuds sont essayés dans l'ordre. `essearch` rend le `_source` de chaque
document trouvé.

## Téléphone

`phoneisvalid("+33 6 12 34 56 78")` → `true` ; `phoneisvalid("06 12 34 56 78", "FR")` →
`true` ; un numéro national sans région → `false`.

## Données aléatoires

| Famille | Fonctions |
|---|---|
| Nombres | `getrandom_integer`, `_long`, `_short`, `_byte`, `_double`, `_float` — `(minimum, exclusiveMinimum, maximum, exclusiveMaximum)` |
| Texte | `getrandom_string(min_length, max_length, pattern)`, `_lipsum(paragraphs)`, `_password(token, length)`, `_naughtystrings()` |
| Personnes, lieux | `getrandom_firstname`, `_lastname`, `_fullname`, `_email`, `_city`, `_country` |
| Réseau | `getrandom_ipv4`, `_ipv6`, `_macaddress(minimum, maximum)` |
| Banque | `getrandom_iban(country, include_iban, include_bban)` |
| Temps | `getrandom_datatime`, `_timespan` |
| Divers | `getrandom_boolean`, `_binary(min_length, max_length)`, `_in_list(items)` |

Le tirage est cryptographique. Un intervalle impossible est une erreur explicite.

---

[← Guide jslt](guide.md)
