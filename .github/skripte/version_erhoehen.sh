#!/usr/bin/env bash
# Erhöht die Version des Arbeitsbereichs ([workspace.package] in Cargo.toml) um
# patch, minor oder major, zieht Cargo.lock nach und gibt die neue Version aus.
# Aufruf: .github/skripte/version_erhoehen.sh patch|minor|major
set -euo pipefail
cd "$(dirname "$0")/../.."

alt=$(sed -n '/^\[workspace.package\]/,/^\[/{s/^version = "\(.*\)"$/\1/p}' Cargo.toml)
if ! [[ "$alt" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]]; then
    echo "Version \"$alt\" in Cargo.toml ist nicht x.y.z" >&2
    exit 1
fi
major=${BASH_REMATCH[1]} minor=${BASH_REMATCH[2]} patch=${BASH_REMATCH[3]}
case "${1:-patch}" in
    patch) patch=$((patch + 1)) ;;
    minor) minor=$((minor + 1)) patch=0 ;;
    major) major=$((major + 1)) minor=0 patch=0 ;;
    *) echo "Unbekannte Stufe \"$1\" (patch, minor oder major)" >&2; exit 1 ;;
esac
neu="$major.$minor.$patch"

sed -i "/^\[workspace.package\]/,/^\[/s/^version = \"$alt\"$/version = \"$neu\"/" Cargo.toml
# Nur die eigenen Pakete im Lockfile, keine Abhängigkeit ändert sich.
cargo update --workspace --quiet
echo "$neu"
