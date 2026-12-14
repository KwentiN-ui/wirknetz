#!/usr/bin/env bash
# Bildschirmfoto des Ebenenbilds einer Datei, für Vorher/Nachher-Vergleiche. Braucht Xvfb
# und ImageMagick. Aufruf aus dem Arbeitsbereich:
#   app/pruefung/ebenenfoto.sh <datei.wn> <bild.png>
set -u
datei=$1; bild=$2
cargo build -q --release -p app --example ebenenfoto || exit 2
bin=target/release/examples/ebenenfoto
platz=$(mktemp -d)
anzeige=:97
Xvfb $anzeige -screen 0 1800x1100x24 >/dev/null 2>&1 &
xvfb=$!
export DISPLAY=$anzeige WEBKIT_DISABLE_COMPOSITING_MODE=1 XDG_CONFIG_HOME="$platz"
sleep 1
aus="$platz/ausgabe.txt"
timeout 120 "$bin" "$datei" >"$aus" 2>"$platz/fehler.txt" &
app=$!
trap 'kill $app $xvfb 2>/dev/null; rm -rf "$platz"' EXIT
for _ in $(seq 1 1200); do
  grep -q '^BILD' "$aus" && { import -window root "$bild"; break; }
  kill -0 $app 2>/dev/null || break
  sleep 0.1
done
wait $app
[ -f "$bild" ] || { echo "FEHLER: kein Bild"; cat "$aus"; tail -20 "$platz/fehler.txt"; exit 1; }
