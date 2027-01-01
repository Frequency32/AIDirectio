#!/bin/bash
# Tries the website for devices in real browsers, against the real gateway: adding a device, chatting, saved chats, the
# offline shell, new versions, and every language (in Chromium). Needs podman, and first
#   podman build -t aidirectio-web tests/web
#   cargo build -p aidirectio-gateway --bins --example desk
#   tests/web/test.sh [chromium|firefox|webkit|languages ...]      all at once if none is named; about a minute
# SHOTS=<folder> keeps the pictures.
set -uo pipefail
here=$(dirname "$(realpath "$0")") root=$(realpath "$(dirname "$(realpath "$0")")/../..")
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
try() {
  mkdir "$work/$1"
  timeout 170 podman run --rm --init --network none --add-host home.test:127.0.0.1 --shm-size 1g --security-opt label=disable \
    -v "$here:/web:ro" -v "$here/../android/home.py:/home.py:ro" -v "$root/target/debug/aidirectio-gateway:/gateway:ro" -v "$root/target/debug/examples/desk:/desk:ro" \
    -v "$work/$1:/shots" aidirectio-web bash /web/inside.sh "$1" > "$work/$1.txt" 2>&1 || touch "$work/failed"
  sed "s/^/$1: /" "$work/$1.txt"
  [ -z "${SHOTS:-}" ] || { mkdir -p "$SHOTS"; cp -r "$work/$1" "$SHOTS/"; }
}
[ $# -gt 0 ] || set -- chromium firefox webkit languages
for browser; do try "$browser" & done
wait
[ ! -e "$work/failed" ]
