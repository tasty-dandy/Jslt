# Playground

Page web pour essayer un template : éditeur avec coloration et complétion,
exemples, transformation automatique, partage par lien, débogage pas à pas.

```bash
cargo run -p urban-json-playground      # http://127.0.0.1:8000
docker compose up --build               # http://127.0.0.1:8080
```

La même page existe **sans serveur** (`apps/playground-web`) : le moteur y tourne en
WebAssembly dans le navigateur, et un calcul est interrompu après 10 secondes.
Elle est publiée sur <https://tasty-dandy.github.io/Jslt/> à chaque livraison sur `dev`.

```bash
cargo install wasm-bindgen-cli --version 0.2.131 --locked
apps/playground-web/build.sh            # résultat dans target/site
```

`PLAYGROUND_ADDR` change l'adresse d'écoute.

Seules les fonctions du cœur sont disponibles : un template ne peut lire ni
fichier, ni base, ni réseau. Côté serveur, le temps de calcul n'est pas borné : ajoutez une
limite avant d'exposer l'application au public.

| Méthode | Chemin | Rôle |
|---|---|---|
| `POST` | `/api/transform` | `{template, source}` → `{result}` ou `{error}` |
| `POST` | `/api/debug` | `{template, source, break_functions, break_lines}` → `{result, steps, error}` |
| `GET` | `/api/functions` | catalogue des fonctions, pour la complétion |
| `GET` | `/api/examples` | exemples prêts à charger |
| `GET` | `/healthz` | sonde de vie |
