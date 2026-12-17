#!/usr/bin/env bash
# Bessert die von `dx bundle` gebaute AppImage nach: Sie bringt libwebkit2gtk mit, aber nicht
# die WebKit-Hilfsprozesse (WebKitNetworkProcess, WebKitWebProcess), und WebKit sucht diese
# unter dem beim Bauen festgelegten Pfad /usr/lib/x86_64-linux-gnu/webkit2gtk-4.1. Auf
# Arch/CachyOS & Co. gibt es ihn nicht: „Unable to spawn a new child process“.
#
# Hier: Hilfsprozesse vom Bauserver in die AppImage kopieren (gleiche Version wie die
# mitgelieferte Bibliothek), ihre Bibliothekssuche auf das Abbild richten und den Pfad in
# der mitgelieferten Bibliothek durch einen gleich langen relativen ersetzen ("/usr" ->
# "././"); er gilt, wenn das Arbeitsverzeichnis usr/ des Abbilds ist, dafür startet sich die
# App in app/src/lib.rs (appimage_wurzel) in der AppImage selbst neu.
#
# Aufruf: appimage_nachbessern.sh <Datei.AppImage>   (ersetzt die Datei)
set -euo pipefail

bild=$(realpath "$1")
alt=/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1
neu='././/lib/x86_64-linux-gnu/webkit2gtk-4.1'
[ ${#neu} -eq ${#alt} ] || { echo "Pfadlängen verschieden" >&2; exit 1; }
quelle=${WEBKIT_QUELLE:-$alt}   # nur zum Ausprobieren anders
[ -d "$quelle" ] || { echo "$quelle fehlt (libwebkit2gtk-4.1-0 installieren)" >&2; exit 1; }

arbeit=$(mktemp -d)
trap 'rm -rf "$arbeit"' EXIT
cd "$arbeit"

chmod +x "$bild"
"$bild" --appimage-extract >/dev/null
abbild=squashfs-root
lib=$abbild/usr/lib

# Hilfsprozesse samt Einhängepunkt für das Einbettungsmodul kopieren.
ziel=$lib/x86_64-linux-gnu/webkit2gtk-4.1
mkdir -p "$ziel"
cp -a "$quelle"/WebKit*Process "$ziel"/
[ -d "$quelle/injected-bundle" ] && cp -a "$quelle/injected-bundle" "$ziel"/
# Hilfsprozesse finden die mitgelieferten Bibliotheken über $ORIGIN (usr/lib).
for f in "$ziel"/WebKit*Process "$ziel"/injected-bundle/*.so; do
  patchelf --set-rpath '$ORIGIN/../..' "$f"
done

# Bibliotheken, die die Hilfsprozesse brauchen und nicht dabei sind (keine Systembasis).
for f in "$ziel"/WebKit*Process; do
  ldd "$f" | awk '/=> \//{print $1, $3}' | while read -r name pfad; do
    case "$name" in
      libc.so*|libm.so*|libdl.so*|libpthread.so*|librt.so*|libresolv.so*|ld-linux*|libstdc++*|libgcc_s*) continue ;;
    esac
    [ -e "$lib/$name" ] || { echo "ergänze $name"; cp -L "$pfad" "$lib/$name"; }
  done
done

# Pfad in der mitgelieferten WebKit-Bibliothek umschreiben (gleiche Länge).
LC_ALL=C sed -i "s|$alt|$neu|g" "$lib"/libwebkit2gtk-4.1.so.0
if grep -aq "$alt" "$lib"/libwebkit2gtk-4.1.so.0; then
  echo "Pfad in libwebkit2gtk nicht ersetzt" >&2; exit 1
fi

# Neu packen (Rechte für andere Benutzer lesbar).
chmod -R a+rX "$abbild"
werkzeug=$arbeit/appimagetool
curl -fsSL -o "$werkzeug" \
  https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x "$werkzeug"
ARCH=x86_64 "$werkzeug" --appimage-extract-and-run --no-appstream "$abbild" "$arbeit/neu.AppImage"
mv "$arbeit/neu.AppImage" "$bild"
chmod +x "$bild"
