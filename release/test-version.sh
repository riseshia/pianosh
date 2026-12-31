#!/usr/bin/env bash
# Check that version.sh lets the good versions through and no others.
set -euo pipefail
cd "$(dirname "$0")"

copy=$(mktemp -d)
trap 'rm -r "$copy"' EXIT
mkdir "$copy/release" "$copy/app"
cp version.sh "$copy/release"
while read -r kind version; do
  if [ "$kind" = "#" ]; then continue; fi
  printf 'version = "%s"\n' "$version" > "$copy/Cargo.toml"
  printf '  "version": "%s",\n' "$version" > "$copy/app/tauri.conf.json"
  found=bad
  if "$copy/release/version.sh" "v$version" > /dev/null 2>&1; then found=good; fi
  if [ "$found" != "$kind" ]; then
    echo "version.sh takes $version for $found." >&2
    exit 1
  fi
done < versions.txt
