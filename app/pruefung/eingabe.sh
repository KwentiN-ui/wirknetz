#!/usr/bin/env bash
# Beweis: Das gemeinsame Eingabefeld (app::feld) übersteht schnelles Tippen.
# Braucht Xvfb und xdotool. Aufruf aus dem Arbeitsbereich: app/pruefung/eingabe.sh [--release]
# Tippt ohne Verzögerung in beide Felder der Probe (app/examples/eingabeprobe.rs) und
# vergleicht den zuletzt gemeldeten Text. Endet mit 0, wenn das neue Feld alles behält.
set -u
profil=debug; flag=
if [ "${1:-}" = "--release" ]; then profil=release; flag=--release; fi
cargo build -q -p app --example eingabeprobe $flag || exit 2
bin=target/$profil/examples/eingabeprobe
anzeige=:97
Xvfb $anzeige -screen 0 1400x900x24 >/dev/null 2>&1 &
xvfb=$!
export DISPLAY=$anzeige WEBKIT_DISABLE_COMPOSITING_MODE=1
aus=$(mktemp)
"$bin" >"$aus" 2>/dev/null &
app=$!
trap 'kill $app $xvfb 2>/dev/null; rm -f "$aus"' EXIT
sleep 6
fenster=$(xdotool search --sync --onlyvisible --pid $app | head -1)
xdotool windowactivate --sync "$fenster" 2>/dev/null; xdotool windowfocus --sync "$fenster"
text="Grenze abc def 0123456789 tau_zul*2.5 Langer Text zum schnellen Tippen"
letzter() { grep "^FELD $1 " "$aus" | tail -1 | cut -d' ' -f3-; }
tippe() { # $1 = x-Lage des Felds
  xdotool mousemove --window "$fenster" "$1" 43 click 1; sleep 0.5
  xdotool type --delay 0 "$text"; sleep 3
}
tippe 200; alt=$(letzter alt)
tippe 540; neu=$(letzter neu)
# Wert von außen (Esc), dann sofort weitertippen: Fokus muss bleiben.
xdotool key Escape; sleep 1; xdotool type --delay 0 "xyz"; sleep 2; aussen=$(letzter neu)
echo "erwartet:     $text"
echo "altes Muster: $alt"
echo "Eingabefeld:  $neu"
echo "nach Esc:     $aussen"
ok=0
[ "$neu" = "$text" ] || { echo "FEHLER: Eingabefeld hat Zeichen verloren"; ok=1; }
[ "$aussen" = "neu:xyz" ] || { echo "FEHLER: Wert von außen oder Fokus danach falsch"; ok=1; }
[ "$alt" = "$text" ] && echo "Hinweis: altes Muster diesmal ohne Verlust"
exit $ok
