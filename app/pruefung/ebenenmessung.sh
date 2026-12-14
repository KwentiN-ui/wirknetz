#!/usr/bin/env bash
# Misst Zoomen und Schwenken im Ebenenbild einer Datei (siehe app/examples/ebenenmessung.rs).
# Braucht Xvfb. Aufruf aus dem Arbeitsbereich:
#   app/pruefung/ebenenmessung.sh <datei.wn>
set -u -o pipefail
datei=${1:?Aufruf: app/pruefung/ebenenmessung.sh <datei.wn>}
cargo build -q --release -p app --example ebenenmessung || exit 2
bin=target/release/examples/ebenenmessung
platz=$(mktemp -d)
anzeige=:96
Xvfb $anzeige -screen 0 1600x1000x24 >/dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2>/dev/null; rm -rf "$platz"' EXIT
export DISPLAY=$anzeige XDG_CONFIG_HOME="$platz"
sleep 1
timeout 180 "$bin" "$datei" 2>"$platz/fehler.txt" | grep -E '^(MESSUNG|FEHLT|FEHLER|FERTIG)'
