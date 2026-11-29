#!/usr/bin/env bash
# Baut wirknetz (WASM, CSS und Server) und startet den Server mit den Modellen aus ./modelle.
# Weitere Argumente gehen an den Server, etwa: ./starten.sh --adresse 127.0.0.1:8080
set -euo pipefail
cd "$(dirname "$0")"

if ! cargo leptos --version 2>/dev/null | grep -q "0.3.12"; then
    echo "cargo-leptos 0.3.12 fehlt, wird einmalig installiert (dauert einige Minuten) …"
    cargo install cargo-leptos --version 0.3.12 --locked
fi
rustup target add wasm32-unknown-unknown >/dev/null

cargo leptos build --release --precompress
exec target/release/wirknetz-server --modelle modelle "$@"
