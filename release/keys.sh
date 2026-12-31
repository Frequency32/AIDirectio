#!/bin/bash
# The keys that sign AIDirectio. They are never in this project, only in a folder of the owner's, locked by a passphrase.
#
#   release/keys.sh make             creates both keys, once
#   release/keys.sh backup <folder>  copies them, for example to a USB stick, and opens the copy to try it
#   release/keys.sh check [folder]   tries whether the keys open with the passphrase
#
# The keys are in ~/AIDirectio-Keys, or in $KEYS. Whoever handles them sits in a container without a network.
set -euo pipefail
here=$(dirname "$(realpath "$0")")
keys=${KEYS:-$HOME/AIDirectio-Keys}
public=${PUBLIC:-$here}
files=(linux.key linux-revoke.asc android.p12)
stop() { echo "$1" >&2; exit 1; }
ask() { IFS= read -rsp "$1: " answer; echo >&2; }
# in_container <image> <part> <options>
in_container() { podman run --rm -i --network none --security-opt label=disable -v "$here:/release:ro" -e PART="$2" "${@:3}" --entrypoint bash "$1" /release/inside.sh; }

check() {
  for file in "${files[@]}"; do [ -s "$1/$file" ] || stop "$1/$file is missing."; done
  printf '%s\n' "$passphrase" | in_container aidirectio-packages check-linux -v "$1:/keys:ro" -v "$public:/public:ro" || stop "The key for Linux doesn't open. Is the passphrase right?"
  printf '%s\n' "$passphrase" | in_container aidirectio-android check-android -v "$1:/keys:ro" -v "$public:/public:ro" || stop "The key for Android doesn't open. Is the passphrase right?"
  echo "Both keys in $1 open, and they are the ones this project knows."
}

case "${1:-}" in
  make)
    [ ! -e "$keys" ] || stop "$keys exists already. Keys are made only once, so nothing was changed."
    case "$(realpath -m "$keys")/" in "$(realpath "$here/..")"/*) stop "The keys must not be inside the project." ;; esac
    echo "Choose a passphrase of at least 20 letters, for example six random words. Nobody can recover it."
    ask "Passphrase"; passphrase=$answer
    [ "${#passphrase}" -ge 20 ] || stop "This is shorter than 20 letters. Nothing was made."
    [ -z "$(printf %s "$passphrase" | LC_ALL=C tr -d '\040-\176')" ] || stop "Use only plain English letters, digits, spaces and signs. Nothing was made."
    ask "The same again"; [ "$answer" = "$passphrase" ] || stop "They differ. Nothing was made."
    new=$(mktemp -d "$keys.XXXXXX"); trap 'rm -rf "$new"' EXIT
    mkdir "$new/keys" "$new/public"
    printf '%s\n' "$passphrase" | in_container aidirectio-packages make-linux -v "$new/keys:/keys" -v "$new/public:/public"
    printf '%s\n' "$passphrase" | in_container aidirectio-android make-android -v "$new/keys:/keys" -v "$new/public:/public"
    public_later=$public public=$new/public
    check "$new/keys" >/dev/null
    chmod 700 "$new/keys"; chmod 600 "$new"/keys/*
    mv "$new/keys" "$keys"
    chmod 644 "$new"/public/*; cp "$new"/public/* "$public_later/"
    echo "Done. The keys are in $keys."
    echo "Next: release/keys.sh backup <folder on a USB stick>, for two sticks." ;;
  backup)
    [ -d "${2:-}" ] || stop "Name a folder that exists, for example one on a USB stick."
    target=$(realpath "$2")/AIDirectio-Keys
    [ ! -e "$target" ] || stop "$target exists already. Nothing was changed."
    case "$target/" in "$(realpath "$here/..")"/*) stop "The keys must not be inside the project." ;; esac
    ask "Passphrase"; passphrase=$answer
    check "$keys" >/dev/null
    mkdir "$target"
    for file in "${files[@]}"; do cp "$keys/$file" "$target/"; done
    sync -f "$target"
    for file in "${files[@]}"; do cmp "$keys/$file" "$target/$file" || stop "The copy is damaged. Use another stick."; done
    check "$target"
    echo "Now remove the stick through your system, and keep it somewhere else than the other one." ;;
  check)
    ask "Passphrase"; passphrase=$answer
    check "$(realpath "${2:-$keys}")" ;;
  *) sed -n '2,8s/^# \?//p' "$0"; exit 2 ;;
esac
