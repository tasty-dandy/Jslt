#!/usr/bin/env bash
# Publie sur crates.io les crates du dépôt dont la version n'y est pas encore.
# Peut être relancé : ce qui est déjà publié est passé.
#
# crates.io n'accepte que cinq nouveaux crates d'affilée, puis un toutes les dix
# minutes : le script attend et reprend.
set -euo pipefail
cd "$(dirname "$0")/.."

metadata=$(cargo metadata --format-version 1 --locked --no-deps)
version=$(jq -r '.packages[] | select(.name == "urban-json") | .version' <<< "$metadata")

# Les crates publiables, chacun après ceux dont il dépend.
mapfile -t crates < <(jq -r '
  [.packages[] | select(.publish != [])] as $packages
  | ($packages | map(.name)) as $names
  | $packages[] | .name as $name
  | "\($name) \($name)", (.dependencies[].name | select(IN($names[])) | "\(.) \($name)")
' <<< "$metadata" | tsort)

published() {
  local index status
  index=$(mktemp)
  status=$(curl --silent --show-error --retry 5 --output "$index" --write-out '%{http_code}' \
    "https://index.crates.io/${1:0:2}/${1:2:2}/$1")
  case "$status" in
    200) jq -e --arg version "$version" 'select(.vers == $version)' "$index" > /dev/null ;;
    404) return 1 ;;
    *) echo "index de crates.io : réponse $status pour $1" >&2; exit 1 ;;
  esac
}

log=$(mktemp)
for name in "${crates[@]}"; do
  if published "$name"; then
    echo "$name $version : déjà publié"
    continue
  fi
  for attempt in 1 2 3 4; do
    if cargo publish --locked -p "$name" 2>&1 | tee "$log"; then
      break
    fi
    if ! grep -q '429 Too Many Requests' "$log" || [ "$attempt" = 4 ]; then
      echo "$name $version : échec de la publication" >&2
      exit 1
    fi
    echo "Limite de crates.io atteinte : nouvel essai dans dix minutes"
    sleep 610
  done
done
