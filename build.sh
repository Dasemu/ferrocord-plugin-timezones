#!/bin/sh
# Builds the plugin and packages dist/<id>-<version>.ferroplug (+ .sha256).
# Needs: rustup target add wasm32-unknown-unknown, and `zip`.
set -eu
cd "$(dirname "$0")"

id=$(sed -n 's/^id = "\(.*\)"/\1/p' plugin.toml | head -n1)
# Cargo.toml holds the version (version.yml bumps only that file); the packaged
# plugin.toml gets it stamped in below.
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)

cargo build --release --target wasm32-unknown-unknown
target_dir=${CARGO_TARGET_DIR:-target}

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
sed "s/^version = \".*\"/version = \"$version\"/" plugin.toml >"$stage/plugin.toml"
cp "$target_dir/wasm32-unknown-unknown/release/timezones.wasm" "$stage/plugin.wasm"
cp README.md "$stage/README.md"

mkdir -p dist
out="dist/$id-$version.ferroplug"
rm -f "$out"
# -X: no extra file attributes, so the archive is reproducible per content.
(cd "$stage" && zip -q -X -9 "$OLDPWD/$out" plugin.toml plugin.wasm README.md)
(cd dist && sha256sum "$id-$version.ferroplug" > "$id-$version.ferroplug.sha256")
ls -l "$out"
cat "$out.sha256"
