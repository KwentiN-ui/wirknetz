#!/usr/bin/env bash
# Bildschirmfotos der Hauptansichten hell und dunkel, für Kontrast- und Vorher/Nachher-
# Vergleiche. Braucht Xvfb und ImageMagick. Aufruf aus dem Arbeitsbereich:
#   (THEMAFOTO_HOEHE=1500 macht das Fenster höher, THEMAFOTO_FRAGE=Name wählt die gespeicherte Frage)
#   THEMAFOTO_SKIZZE=Rohr THEMAFOTO_VERLAUF=L app/pruefung/themafoto.sh modelle/kragarm_formen.wn <ordner>
# schreibt <ordner>/<thema>_<ansicht>.png (ebene, code, skizze, fragen, verlauf).
set -u
datei=$1; ziel=$2
mkdir -p "$ziel"
cargo build -q --release -p app --example themafoto || exit 2
bin=target/release/examples/themafoto
anzeige=:96
Xvfb $anzeige -screen 0 1600x${THEMAFOTO_HOEHE:-1000}x24 >/dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2>/dev/null' EXIT
export DISPLAY=$anzeige WEBKIT_DISABLE_COMPOSITING_MODE=1
sleep 1
for thema in hell dunkel; do
  platz=$(mktemp -d)
  aus="$platz/ausgabe.txt"
  THEMA=$thema XDG_CONFIG_HOME="$platz" timeout 180 "$bin" "$datei" >"$aus" 2>"$platz/fehler.txt" &
  app=$!
  gemacht=0
  for _ in $(seq 1 1800); do
    n=$(grep -c '^BILD' "$aus")
    if [ "$n" -gt "$gemacht" ]; then
      name=$(grep '^BILD' "$aus" | sed -n "${n}p" | cut -d' ' -f2)
      sleep 0.3
      import -window root "$ziel/${thema}_${name}.png"
      gemacht=$n
    fi
    kill -0 $app 2>/dev/null || break
    sleep 0.1
  done
  wait $app
  grep -q '^FEHLT' "$aus" && { cat "$aus"; tail -20 "$platz/fehler.txt"; }
  rm -rf "$platz"
done
ls "$ziel"
