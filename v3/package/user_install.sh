#!/bin/bash
# Start from a read-only place (the .app on macOS, /opt on Linux): user_install.sh <program folder> <folder of the user> [options]
#
# The program keeps its settings next to itself, so it is copied into the user's folder. That happens again only when a
# different .app or .deb was installed, because the program also updates itself there. Settings, logs, own attack scripts
# and pictures the bot learned again stay as they are.
set -euo pipefail
FROM="$1"; TO="$2"; shift 2
NEW="$(cat "$FROM/VERSION")"
MARK="$TO/.crb/payload_version"
if [ ! -f "$TO/VERSION" ] || [ "$(cat "$MARK" 2>/dev/null || true)" != "$NEW" ]; then
  mkdir -p "$TO/.crb"
  rm -rf "$TO/launcher/bin" "$TO/source"       # source: version 2
  (cd "$FROM" && find . -type f -print0) | while IFS= read -r -d '' FILE; do
    case "$FILE" in
      ./runtime/templates/*|./runtime/CSV/*)
        # changed on this computer since the last version: keep it, unless it is older than what comes now
        [ -f "$TO/$FILE" ] && [ "$TO/$FILE" -nt "$MARK" ] && [ -f "$MARK" ] && continue ;;
    esac
    mkdir -p "$TO/$(dirname "$FILE")"
    cp -f "$FROM/$FILE" "$TO/$FILE"
  done
  printf '%s\n' "$NEW" > "$MARK"
fi
exec bash "$TO/launcher/bootstrap.sh" "$@"
