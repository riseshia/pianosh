#!/usr/bin/env bash
# Print the version, and fail if the files, or the tag that may be given, disagree about it, or if it is not made of three
# numbers. The app finds no other version, see app/src/update.rs.
set -euo pipefail
cd "$(dirname "$0")/.."

crates=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
app=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' app/tauri.conf.json)
tag=${1:-v$crates}
if [ -z "$crates" ] || [ "$app" != "$crates" ] || [ "$tag" != "v$crates" ]; then
  echo "::error::The versions differ: '$crates' in Cargo.toml, '$app' in app/tauri.conf.json, tag '$tag'." >&2
  exit 1
fi
if ! [[ $crates =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
  echo "::error::'$crates' is not a version like 1.2.3." >&2
  exit 1
fi
echo "$crates"
