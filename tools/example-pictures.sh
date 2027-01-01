#!/bin/bash
# The worked examples' pictures on File › Home (0.11.14): the debug program opens and solves each
# example on a virtual display and draws its result; this script takes that part of the screen and
# saves it, small, as src-tauri/pictures/<id>.webp (installed beside the program, not in the
# window's code). Needs Xvfb, xdotool, ImageMagick (import, convert with WebP) and Gmsh.
#   cargo build -p datum-mesh && tools/example-pictures.sh            # every example
#   tools/example-pictures.sh lug bracket                             # only these
# SIZE (default 480x300) and QUALITY (default 78) set the pictures.
set -e
cd "$(dirname "$0")/.."
OUT=src-tauri/pictures; mkdir -p "$OUT"
WORK=$(mktemp -d); TMPHOME=$(mktemp -d)           # fresh options every time: no hints kept closed, no recent files
export DISPLAY=:97
Xvfb :97 -screen 0 1440x900x24 >/dev/null 2>&1 & XV=$!
sleep 1
HOME=$TMPHOME DATUM_PICTURES=$WORK DATUM_PICTURES_IDS="$*" WEBKIT_DISABLE_COMPOSITING_MODE=1 ./target/debug/datum-mesh >"$WORK/app.log" 2>&1 & APP=$!
trap 'kill $APP $XV 2>/dev/null; rm -rf "$TMPHOME"' EXIT
WIN=$(timeout 120 xdotool search --sync --name "Datum Mesh" | head -1)
made=0; start=$(date +%s)
while kill -0 $APP 2>/dev/null; do
  [ -f "$WORK/done.rect" ] && break
  for f in "$WORK"/*.rect; do
    [ -e "$f" ] || continue
    id=$(basename "$f" .rect); r=$(cat "$f")
    if [ -n "$r" ]; then
      eval "$(xdotool getwindowgeometry --shell "$WIN")"   # X, Y: where the window is
      w=${r%%x*}; rest=${r#*x}; h=${rest%%+*}; rest=${rest#*+}; x=${rest%%+*}; y=${rest#*+}
      [ -n "$FULL" ] && import -window root "$FULL/$id.png"       # FULL=dir: the whole screen too, to check
      import -window root -crop "${w}x${h}+$((X + x))+$((Y + y))" +repage "$WORK/$id.png"
      convert "$WORK/$id.png" -resize "${SIZE:-480x300}^" -gravity center -extent "${SIZE:-480x300}" -quality "${QUALITY:-78}" -define webp:method=6 "$OUT/$id.webp"
      echo "$id: $(stat -c %s "$OUT/$id.webp") bytes"; made=$((made + 1))
    else
      echo "$id: not solved, no picture (Home draws its outline)"
    fi
    rm -f "$f"
  done
  [ $(( $(date +%s) - start )) -gt ${TIMEOUT:-5400} ] && { echo "Stopped after ${TIMEOUT:-5400} s"; break; }
  sleep 0.5
done
echo "$made pictures in $OUT, $(du -cb "$OUT"/*.webp 2>/dev/null | tail -1 | cut -f1) bytes in all"
