#!/usr/bin/env bash
# Rauchtest der App mit Fenster: startet, öffnet ein Modell, zeigt die Ebene und eine
# Antwort, beendet sich. Braucht Xvfb. Aufruf aus dem Arbeitsbereich:
#   app/pruefung/rauchtest.sh [--release] [bild.png]
# Mit bild.png entsteht ein Bildschirmfoto, sobald die Antwort da ist. Endet mit 0, wenn
# die Antwort stimmt (b = 2*a mit a = 3, also 6).
set -u
profil=debug; flag=
if [ "${1:-}" = "--release" ]; then profil=release; flag=--release; shift; fi
bild=${1:-}
cargo build -q -p app --example rauchprobe $flag || exit 2
bin=target/$profil/examples/rauchprobe
platz=$(mktemp -d)
mkdir -p "$platz/modell" "$platz/konfiguration"
printf 'quantity a [m] "Eingang"\nquantity b [m] "Ausgang"\nblock Verdoppeln: b = 2*a\n' >"$platz/modell/modell.wn"
anzeige=:96
Xvfb $anzeige -screen 0 1400x900x24 >/dev/null 2>&1 &
xvfb=$!
# Eigene Einstellungen: Die Probe merkt den Ordner nicht in denen des Nutzers.
export DISPLAY=$anzeige WEBKIT_DISABLE_COMPOSITING_MODE=1 XDG_CONFIG_HOME="$platz/konfiguration"
aus="$platz/ausgabe.txt"
sleep 1
timeout 240 "$bin" "$platz/modell" 3 >"$aus" 2>"$platz/fehler.txt" &
app=$!
trap 'kill $app $xvfb 2>/dev/null; rm -rf "$platz"' EXIT
if [ -n "$bild" ]; then
  for _ in $(seq 1 2400); do
    grep -q '^ANTWORT' "$aus" && { import -window root "$bild"; break; }
    kill -0 $app 2>/dev/null || break
    sleep 0.1
  done
fi
wait $app; code=$?
cat "$aus"
ok=0
[ $code -eq 0 ] || { echo "FEHLER: Probe endete mit $code"; tail -20 "$platz/fehler.txt"; ok=1; }
grep -q '^EBENE [1-9]' "$aus" || { echo "FEHLER: keine Ebene gezeichnet"; ok=1; }
grep -qx 'ANTWORT b = 6' "$aus" || { echo "FEHLER: Antwort fehlt oder falsch"; ok=1; }
exit $ok
