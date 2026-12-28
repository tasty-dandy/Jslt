#!/usr/bin/env bash
# Assemble les paquets d'une livraison dans target/dist ; la page statique doit
# déjà être construite. Argument : le numéro de la livraison.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo metadata --format-version 1 --locked --no-deps \
  | jq -r '.packages[] | select(.name == "urban-json") | .version')
tag="v$version-build.$1"
dist=target/dist
rm -rf "$dist"
mkdir -p "$dist"

# musl : un exécutable sans dépendance, pour toute distribution Linux.
target=x86_64-unknown-linux-musl
rustup target add "$target"
cargo build --release --locked --target "$target" -p urban-json-playground
name="urban-json-playground-$tag-linux-x86_64"
mkdir "$dist/$name"
cp "target/$target/release/urban-json-playground" LICENSE NOTICE apps/playground/README.md "$dist/$name"
tar -C "$dist" -czf "$dist/$name.tar.gz" "$name"
rm -r "${dist:?}/$name"

cp LICENSE NOTICE target/site
tar -C target/site -czf "$dist/urban-json-page-$tag.tar.gz" .
(cd "$dist" && sha256sum ./*.tar.gz > SHA256SUMS)
echo "$tag" > "$dist/TAG"
