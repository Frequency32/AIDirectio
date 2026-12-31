#!/bin/bash
# Updates one version of a package to the next, the way a user does: it opens the window, clicks Update, and expects the
# new version to start. On clean systems in containers, with throwaway keys and a stand-in for GitHub. Needs podman.
#   tests/update.sh <old> <new>    two folders with packages, built by packages/build.sh with
#                                  TEST_KEY=<the throwaway key> TEST_RELEASES=http://127.0.0.1:8099
# Which versions they are doesn't matter. <new> also has SHA256SUMS and SHA256SUMS.sig, made with that key. SHOTS=<folder> keeps pictures of the window, and
# ONLY=debian tries one system.
set -uo pipefail
old=$(realpath "$1") new=$(realpath "$2") here=$(dirname "$(realpath "$0")")
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
try() {
  local name=$1 image=$2
  [ "${ONLY:-$name}" = "$name" ] || return 0
  mkdir "$work/$name"
  # The tools stay in an image of their own, so that the next run is quick.
  printf 'FROM %s\nCOPY update-inside.sh /test.sh\nRUN bash /test.sh tools\n' "$image" | podman build -q -t "aidirectio-update-$name" -f - "$work/tools" >/dev/null || { touch "$work/failed"; return; }
  timeout 420 podman run --rm --init --security-opt label=disable --shm-size 1g -v "$old:/old:ro" -v "$new:/new:ro" -v "$here/update-inside.sh:/test.sh:ro" \
    -v "$work/$name:/shots" "aidirectio-update-$name" bash /test.sh > "$work/$name.txt" 2>&1 || touch "$work/failed"
  cat "$work/$name.txt"
  [ -z "${SHOTS:-}" ] || cp -r "$work/$name" "$SHOTS/"
}
mkdir "$work/tools"; sed "/^# End of the tools/q" "$here/update-inside.sh" > "$work/tools/update-inside.sh"
try fedora registry.fedoraproject.org/fedora:45 &
try debian docker.io/library/debian:trixie &
try ubuntu docker.io/library/ubuntu:24.04 &
try arch docker.io/library/archlinux:latest &
wait
[ ! -e "$work/failed" ]
