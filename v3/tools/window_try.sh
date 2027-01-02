#!/bin/bash
# The real window on this system: opens, changes its pages with the keyboard, and is photographed.
#     tools/window_try.sh <program folder made by package.py folder> <system> <folder for the pictures>
# It fails when the program ends by itself, when its page does not answer, when two pages look the same, or when the
# window does not fit on the small screen.
set -e
HERE="$1"; DIR="$1/runtime"; OUT="$3"; mkdir -p "$OUT"
export CRB_APP_DIR="$DIR" CRB_SITE=
mkdir -p "$DIR/profiles"
echo '{"welcomed": true, "language": "en"}' > "$DIR/window.json"
echo '{"SMART_WEB_ENABLED": true}' > "$DIR/profiles/config.json"
if [ "$RUNNER_OS" = Linux ] && [ -z "$DISPLAY" ]; then
  export DISPLAY=:77
  Xvfb :77 -screen 0 1024x768x24 > /dev/null 2>&1 &
  sleep 1; openbox > /dev/null 2>&1 &
  sleep 1
fi
"$HERE"/launcher/bin/"$2"/ClashRektBot* --web-port 8792 > "$OUT/said.txt" 2>&1 &
P=$!
for i in $(seq 40); do curl -fs http://127.0.0.1:8792/ -o /dev/null && break; sleep 1; done
curl -fs http://127.0.0.1:8792/ -o /dev/null || { echo "::error::no page"; cat "$OUT/said.txt"; exit 1; }
sleep 4
if [ "$RUNNER_OS" = Windows ]; then
  powershell -NoProfile -ExecutionPolicy Bypass -File "$(dirname "$0")/window_try.ps1" -Out "$(cygpath -w "$OUT")"
else
  W="$(xdotool search --onlyvisible --name 'Clash Rekt Bot' | head -1)"
  [ -n "$W" ] || { echo "::error::no window"; cp "$DIR"/logs/log-*.txt "$OUT"/ || true; cat "$OUT"/*.txt; exit 1; }
  eval "$(xdotool getwindowgeometry --shell "$W")"
  echo "window: $X,$Y $WIDTH x $HEIGHT"
  [ "$X" -ge 0 ] && [ "$Y" -ge 0 ] && [ $((X + WIDTH)) -le 1024 ] && [ $((Y + HEIGHT)) -le 768 ] || { echo "::error::the window does not fit on the screen: $X,$Y $WIDTH x $HEIGHT"; exit 1; }
  xdotool windowactivate --sync "$W" || xdotool windowfocus "$W"
  for n in 1 2 3 4 5; do xdotool key --clearmodifiers ctrl+$n; sleep 1.5; import -window root "$OUT/page$n.png"; done
fi
kill -0 $P || { echo "::error::the program ended"; cat "$OUT/said.txt"; exit 1; }
kill $P || true
[ "$(cd "$OUT" && md5sum page*.png | cut -d' ' -f1 | sort -u | wc -l)" -ge 5 ] || { echo "::error::the pages do not change"; exit 1; }
