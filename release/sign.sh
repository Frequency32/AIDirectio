#!/bin/bash
# Signs what packages/build.sh and android/build.sh have built. AIDirectio and its Android app AIDIter are released
# apart from each other, each with a list of its own:
#   release/sign.sh              both
#   release/sign.sh aidirectio   the packages for Linux, into target/release/aidirectio
#   release/sign.sh aiditer      the Android app, into target/release/aiditer
# Asks for the passphrase of the keys, once. See keys.sh.
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$here/.."
keys=${KEYS:-$HOME/AIDirectio-Keys} public=${PUBLIC:-$here}
app=android/app/build/outputs/apk/release/app-release.apk
stop() { echo "$1" >&2; exit 1; }
case "${*:-both}" in both) parts="aiditer aidirectio" ;; aidirectio | aiditer) parts=$1 ;; *) stop "Use it with aidirectio, with aiditer, or with nothing for both." ;; esac
[ -d "$keys" ] || stop "There are no keys in $keys. See release/keys.sh."
[ -e "$public/linux.asc" ] && [ -e "$public/android.sha256" ] || stop "The public halves of the keys are missing in $public."
[[ "$parts" != *aiditer* ]] || [ -e "$app" ] || stop "Build the Android app first: android/build.sh"
[[ "$parts" != *aidirectio* ]] || (cd target/packages && sha256sum --quiet --strict -c SHA256SUMS) || stop "Build the packages first: packages/build.sh"
if [ -n "$(git status --porcelain)" ]; then echo "Note: the project has changes that aren't committed."; fi
IFS= read -rsp "Passphrase: " passphrase; echo
new=$(mktemp -d "$PWD/target/release.XXXXXX"); trap 'rm -rf "$new"' EXIT
key() { # what to do, the image with the tools for it, the folder
  printf '%s\n' "$passphrase" | podman run --rm -i --network none --security-opt label=disable -v "$here:/release:ro" -v "$keys:/keys:ro" \
    -v "$public:/public:ro" -v "$new/$3:/out" -e PART="$1" --entrypoint bash "$2" /release/inside.sh || stop "Signing failed; nothing was released."
}
for part in $parts; do
  mkdir "$new/$part"
  if [ "$part" = aiditer ]; then
    version=$(sed -n 's/.*versionName = "\(.*\)"/\1/p' android/app/build.gradle.kts)
    cp "$app" "$new/aiditer/AIDIter-$version.apk"
    key sign-android aidirectio-android aiditer
  else
    cp target/packages/*.{rpm,deb,pkg.tar.zst} "$new/aidirectio/"
  fi
  key sign-linux aidirectio-packages "$part"
done
mkdir -p target/release
for part in $parts; do rm -rf "target/release/$part"; mv "$new/$part" target/release/; chmod 755 "target/release/$part"; done
echo "Everything is signed:"
for part in $parts; do
  echo; echo "target/release/$part"
  (
    cd "target/release/$part"; shopt -s nullglob
    for one in *; do
      case "$one" in
        *.rpm) echo "  Fedora          $one" ;;
        *.deb) echo "  Debian, Ubuntu  $one" ;;
        *.zst) echo "  Arch            $one  (its signature: the same name with .sig)" ;;
        *.apk) echo "  Android         $one" ;;
      esac
    done
    echo "  All of them     SHA256SUMS, the list of fingerprints  (its signatures: SHA256SUMS.asc for people, SHA256SUMS.sig for the app)"
  )
done
