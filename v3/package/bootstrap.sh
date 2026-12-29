#!/bin/bash
# Starts Clash Rekt Bot on macOS and Linux.
cd "$(dirname "$0")" || exit 1
[ -d launcher ] || cd ..
SYSTEM=linux; [ "$(uname)" = Darwin ] && SYSTEM=macos
case "$(uname -m)" in arm64|aarch64) CHIP=aarch64 ;; *) CHIP=x86_64 ;; esac
PROGRAM="launcher/bin/$SYSTEM-$CHIP/ClashRektBot"
[ -f "$PROGRAM" ] || PROGRAM="launcher/bin/$SYSTEM-x86_64/ClashRektBot"
[ -f "$PROGRAM" ] || { echo "Clash Rekt Bot has no program for $SYSTEM on $(uname -m)."; exit 1; }
[ -x "$PROGRAM" ] || chmod +x "$PROGRAM"
exec "./$PROGRAM" "$@"
