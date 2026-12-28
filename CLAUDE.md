# urban-json — guide pour contribuer

Portage Rust d'urban-json (Python). Le comportement de référence est celui de la
version 0.9.0 ; les écarts voulus sont dans `docs/differences.md`.

## Chaîne d'exécution

`lexer` → `parser` → `ast` → `runtime` (évalue l'arbre) avec `jsonpath` pour les
chemins, `operators` pour les opérateurs et `functions/` pour les fonctions.
`output` traite `$directives.output`, `source` ré-écrit un template, `debug`
enregistre la trace. La grammaire de référence est dans `grammar/`.

## Règles

- Une fonction se déclare avec `FunctionInfo::new("nom(param!, autre: str = \"x\")", …)`
  et une description **française et anglaise**. Elle a sa page dans
  `docs/fonctions/`, dans les deux langues, et sa ligne dans les deux sommaires :
  `crates/urban-json/tests/docs.rs` le vérifie.
- Un exemple de la documentation est un triplet `jslt` → `json` → `json` ; il est
  exécuté. Toute page existe en `.md` et `.en.md`.
- Les fichiers `golden/*.jsonl` viennent de la version Python. Ne pas les modifier
  pour faire passer un test : un écart se corrige, ou se justifie et se documente.
- Une erreur de données est `Error::new`, que `trydefault` rattrape. Aucune entrée
  ne doit faire paniquer le moteur : `unwrap` et `expect` sont refusés hors tests.
- Les plugins ne sont jamais accessibles par défaut, ni liés au playground.

## Livraisons

- Une livraison sur `dev` publie la page statique (`pages.yml`).
- Une livraison sur `main` crée une release GitHub (`release.yml`).
- Elle publie aussi sur crates.io les crates de `crates/` dont la version n'y est
  pas encore (`crates.yml`). Une version publiée ne se remplace pas : pour livrer
  un changement, augmenter `version` dans `Cargo.toml`, y compris dans
  `[workspace.dependencies]`.
