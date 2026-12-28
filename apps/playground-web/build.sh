#!/usr/bin/env bash
# Construit la page statique dans target/site.
# Prérequis : la cible wasm32-unknown-unknown et wasm-bindgen-cli, dans la version
# du crate wasm-bindgen inscrite au Cargo.lock.
set -euo pipefail
cd "$(dirname "$0")/../.."

site=target/site
module=urban_json_playground_web
cargo build --release --locked --target wasm32-unknown-unknown -p urban-json-playground-web
rm -rf "$site"
mkdir -p "$site/jslt-editor"
wasm-bindgen --target web --no-typescript --out-dir "$site" \
  "target/wasm32-unknown-unknown/release/$module.wasm"
cp apps/playground/static/index.html apps/playground-web/static/*.js "$site"
cp crates/urban-json-editor/static/* "$site/jslt-editor"
echo "Page construite dans $site"
