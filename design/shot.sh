#!/bin/sh
# shot.sh seite.html bild.png breite hoehe
"/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" --headless=new --disable-gpu --hide-scrollbars --virtual-time-budget=8000 --user-data-dir="$TEMP/cruedge" --screenshot="$(cygpath -w "$(realpath -m "$2")")" --window-size=$3,$4 "file:///$(cygpath -m "$(realpath "$1")")" 2>/dev/null
