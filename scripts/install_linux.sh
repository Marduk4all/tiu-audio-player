#!/bin/sh
# Trägt den TIU Audio Player im Anwendungsmenü ein (nur für den aktuellen Benutzer, ohne root).
# Aufruf im entpackten Ordner:  sh install.sh        Entfernen:  sh install.sh --remove
# Das Programm bleibt, wo es liegt; der Menüeintrag zeigt auf diesen Ordner. Ordner danach nicht verschieben
# (sonst das Skript noch einmal ausführen).
set -e

DIR=$(cd "$(dirname "$0")" && pwd)
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS="$DATA/applications"
ICONS="$DATA/icons/hicolor/256x256/apps"

if [ "$1" = "--remove" ]; then
  rm -f "$APPS/tiu-audio-player.desktop" "$ICONS/tiu-audio-player.png"
  echo "Menüeintrag entfernt. / Menu entry removed."
  exit 0
fi

[ -x "$DIR/tiu-audio-player" ] || { echo "tiu-audio-player nicht gefunden in $DIR"; exit 1; }

mkdir -p "$APPS" "$ICONS"
cp "$DIR/tiu-audio-player.png" "$ICONS/tiu-audio-player.png"
sed "s|^Exec=.*|Exec=\"$DIR/tiu-audio-player\" %f|" "$DIR/tiu-audio-player.desktop" > "$APPS/tiu-audio-player.desktop"

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$DATA/icons/hicolor" 2>/dev/null || true

echo "Eingetragen: $APPS/tiu-audio-player.desktop"
echo "Installed:   $APPS/tiu-audio-player.desktop"
