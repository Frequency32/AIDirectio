#!/bin/bash
# Models that run on the phone itself, on virtual phones: tests/android/local.sh <small model.gguf> [chat|keep|hub ...]
#   chat: answers, stopping, an engine without memory, Incognito      keep: saved chats, the lock, deleting
#   hub:  searches Hugging Face and downloads for a moment
# All at once if none is named; about three minutes and 6 GB of memory for each. Needs the image aidirectio-emulator and,
# for the processor of the virtual phone: LINK_CONTROL=http://hs:8080 ENGINE=x86 android/build.sh android/amd64
# SHOTS=<folder> keeps the pictures.
set -uo pipefail
here=$(dirname "$(realpath "$0")"); root=$here/../..; model=$(realpath "$1"); shift; out=${SHOTS:-$(mktemp -d)}; rm -f "$out/failed"
[ $# -gt 0 ] || set -- chat keep hub
for part; do
  (timeout -k 5 400 podman run --rm --device /dev/kvm --security-opt label=disable --cpus 9 --shm-size 2g -e PART="$part" -v "$model:/tiny.gguf:ro" -v "${APP:-$root/android/app/build/outputs/apk/release/app-release.apk}:/app.apk:ro" -v "$here/local-phone.sh:/phone.sh:ro" -v "$out:/out" aidirectio-emulator bash /phone.sh 2>&1 || touch "$out/failed") | sed -u "s/^/$part: /" &
done
wait; echo "pictures: $out"; [ ! -e "$out/failed" ]
