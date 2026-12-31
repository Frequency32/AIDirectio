#!/bin/bash
# Signs what packages/build.sh and android/build.sh have built. The result is in target/release.
# Asks for the passphrase of the keys, once. See keys.sh.
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$here/.."
keys=${KEYS:-$HOME/AIDirectio-Keys} public=${PUBLIC:-$here}
app=android/app/build/outputs/apk/release/app-release.apk
stop() { echo "$1" >&2; exit 1; }
[ -d "$keys" ] || stop "There are no keys in $keys. See release/keys.sh."
[ -e "$public/linux.asc" ] && [ -e "$public/android.sha256" ] || stop "The public halves of the keys are missing in $public."
[ -e "$app" ] || stop "Build the Android app first: android/build.sh"
(cd target/packages && sha256sum --quiet --strict -c SHA256SUMS) || stop "Build the packages first: packages/build.sh"
if [ -n "$(git status --porcelain)" ]; then echo "Note: the project has changes that aren't committed."; fi
IFS= read -rsp "Passphrase: " passphrase; echo
new=$(mktemp -d "$PWD/target/release.XXXXXX"); trap 'rm -rf "$new"' EXIT
cp target/packages/*.{rpm,deb,pkg.tar.zst} "$new/"
version=$(sed -n 's/.*versionName = "\(.*\)"/\1/p' android/app/build.gradle.kts)
cp "$app" "$new/AIDirectio-$version.apk"
for part in android:aidirectio-android linux:aidirectio-packages; do
  printf '%s\n' "$passphrase" | podman run --rm -i --network none --security-opt label=disable -v "$here:/release:ro" -v "$keys:/keys:ro" \
    -v "$public:/public:ro" -v "$new:/out" -e PART="sign-${part%%:*}" --entrypoint bash "${part#*:}" /release/inside.sh || stop "Signing failed; nothing was released."
done
rm -rf target/release; mv "$new" target/release; chmod 755 target/release; trap - EXIT
echo "Everything is signed, in target/release:"
cd target/release
echo "  Fedora          $(ls ./*.rpm | cut -c3-)"
echo "  Debian, Ubuntu  $(ls ./*.deb | cut -c3-)"
echo "  Arch            $(ls ./*.pkg.tar.zst | cut -c3-)  (its signature: the same name with .sig)"
echo "  Android         $(ls ./*.apk | cut -c3-)"
echo "  All of them     SHA256SUMS, the list of fingerprints  (its signatures: SHA256SUMS.asc for people, SHA256SUMS.sig for the app)"
