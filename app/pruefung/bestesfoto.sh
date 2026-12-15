#!/usr/bin/env bash
# Fotos der Frage mit der Suche nach dem Besten, hell und dunkel (Xvfb, ImageMagick):
#   BESTESFOTO_SUCHE=1 BESTESFOTO_FALL='Sturm:q=15000' app/pruefung/bestesfoto.sh modelle/balken.wn Leichtester <ordner> [name]
# schreibt <ordner>/<thema>_<name>.png (name: frage).
set -u
datei=$1; frage=$2; ziel=$3; name=${4:-frage}
mkdir -p "$ziel"
cargo build -q -p app --example bestesfoto || exit 2
bin=target/debug/examples/bestesfoto
anzeige=:95
Xvfb $anzeige -screen 0 1600x1000x24 >/dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2>/dev/null' EXIT
export DISPLAY=$anzeige WEBKIT_DISABLE_COMPOSITING_MODE=1
sleep 1
for thema in hell dunkel; do
  platz=$(mktemp -d)
  aus="$platz/ausgabe.txt"
  THEMA=$thema XDG_CONFIG_HOME="$platz" timeout 240 "$bin" "$datei" "$frage" >"$aus" 2>"$platz/fehler.txt" &
  app=$!
  for _ in $(seq 1 3000); do
    if grep -q '^BILD' "$aus"; then
      sleep 0.5
      import -window root "$ziel/${thema}_${name}.png"
      break
    fi
    kill -0 $app 2>/dev/null || break
    sleep 0.1
  done
  wait $app
  [ -f "$ziel/${thema}_${name}.png" ] || { echo "kein Bild ($thema)"; tail -5 "$platz/fehler.txt"; cat "$aus"; }
  grep -q '^FEHLT' "$aus" && { cat "$aus"; tail -20 "$platz/fehler.txt"; }
  rm -rf "$platz"
done
ls "$ziel"
