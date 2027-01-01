#!/bin/bash
# Opens the packaged window in every language of a system, and changes the language by hand. Needs podman and the image
# aidirectio-update-fedora, which tests/update.sh makes.
#   tests/languages.sh <package.rpm> <folder for the pictures>     about a minute
set -uo pipefail
package=$(realpath "$1"); mkdir -p "$2"; shots=$(realpath "$2") here=$(dirname "$(realpath "$0")")
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
try() { # the system's language, the one that is expected
  timeout 100 podman run --rm --init --network none --security-opt label=disable --shm-size 1g -v "$package:/new.rpm:ro" -v /usr/share/fonts:/usr/share/fonts:ro \
    -v "$here/languages-inside.sh:/test.sh:ro" -v "$shots:/shots" aidirectio-update-fedora bash /test.sh "$@" > "$work/$1" 2>&1 || touch "$work/failed"
  sed "s/^/$1: /" "$work/$1"
}
try pt_PT.UTF-8 pt-PT & try pt_BR.UTF-8 pt-BR & try zh_TW.UTF-8 zh-Hant & try zh_CN.UTF-8 zh-Hans & wait
try es_MX.UTF-8 es-419 & try es_ES.UTF-8 es-ES & try de_AT.UTF-8 de & try fr_CA.UTF-8 fr & try ja_JP.UTF-8 en & wait
[ ! -e "$work/failed" ]
