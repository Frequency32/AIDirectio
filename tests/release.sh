#!/bin/bash
# Makes throwaway keys, signs what is built with them, and lets each system check it with its own tools. It never
# touches the owner's keys. Needs podman, and what packages/build.sh and android/build.sh have built.
set -uo pipefail
cd "$(dirname "$(realpath "$0")")/.."
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir -p "$work/project/target" "$work/project/android/app/build/outputs/apk/release" "$work/stick"
cp -r release "$work/project/"; rm -f "$work"/project/release/{linux.asc,android.sha256}
cp -r target/packages "$work/project/target/"
cp android/app/build.gradle.kts "$work/project/android/app/"
cp android/app/build/outputs/apk/release/app-release.apk "$work/project/android/app/build/outputs/apk/release/"
git init -q "$work/project"
export KEYS=$work/keys; unset PUBLIC
pass='throwaway $x "q" for tests only'
tools=$work/project/release
good() { if "${@:2}" >"$work/out.$BASHPID" 2>&1; then echo "  ok    $1"; else echo "  FAIL  $1"; tail -8 "$work/out.$BASHPID"; touch "$work/failed"; fi; }
bad() { if "${@:2}" >"$work/out.$BASHPID" 2>&1; then echo "  FAIL  $1"; tail -8 "$work/out.$BASHPID"; touch "$work/failed"; else echo "  ok    $1"; fi; }
say() { local text=$1; shift; printf "$text" | "$@"; }
twice="${pass//%/%%}\n${pass//%/%%}\n"
bad "a short passphrase is refused" say 'short\nshort\n' "$tools/keys.sh" make
bad "so are two that differ" say "$pass\nanother one that is long\n" "$tools/keys.sh" make
bad "and nothing is left" test -e "$KEYS"
good "makes the keys" say "$twice" "$tools/keys.sh" make
bad "but only once" say "$twice" "$tools/keys.sh" make
good "only the owner can read them" test "$(stat -c %a "$KEYS" "$KEYS"/* | sort -u | tr '\n' ' ')" = "600 700 "
good "copies them to a stick" say "$twice" "$tools/keys.sh" backup "$work/stick"
bad "never into the project" say "$twice" "$tools/keys.sh" backup "$work/project/target"
good "the copy opens" say "$twice" "$tools/keys.sh" check "$work/stick/AIDirectio-Keys"
bad "another passphrase doesn't open them" say 'not the right one at all\n' "$tools/keys.sh" check
good "signs both apps" say "$twice" "$tools/sign.sh"
cp "$work/out.$BASHPID" "$work/said"
bad "without a warning" grep -i warning "$work/said"
bad "but not with another passphrase" say 'not the right one at all\n' "$tools/sign.sh"
printf x >> "$(ls "$work"/project/target/packages/*.deb)"
bad "nor packages that were changed" say "$twice" "$tools/sign.sh"
cp -r "$work/project/target/release" "$work/both"
good "but still signs the Android app alone" say "$twice" "$tools/sign.sh" aiditer
good "and leaves the other one as it was" diff -r "$work/both/aidirectio" "$work/project/target/release/aidirectio"
bad "nothing else can be signed" say "$twice" "$tools/sign.sh" everything

out=$work/project/target/release/aidirectio aid=$work/project/target/release/aiditer
# The one form that the apps read: one packet, version 4, over a file, Ed25519 with SHA-512.
form() { python3 -I -c 'import sys; b = open(sys.argv[1], "rb").read(); sys.exit(not (b[0] == 0x88 and b[1] == len(b) - 2 and b[2:6] == bytes([4, 0, 22, 10])))' "$1/SHA256SUMS.sig"; }
good "the desktop app can read its signature" form "$out"
good "and the Android app its own" form "$aid"
good "the Android app has a list of its own" sh -c "[ \$(wc -l < $aid/SHA256SUMS) = 1 ] && grep -qE '^[0-9a-f]{64}  AIDIter-[0-9.]+\.apk\$' $aid/SHA256SUMS && cd $aid && sha256sum -c SHA256SUMS"
good "and finds its files in the list" sh -c "[ \$(grep -cE '^[0-9a-f]{64}  (aidirectio-[0-9.]+-1\.x86_64\.rpm|aidirectio_[0-9.]+_amd64\.deb|aidirectio-[0-9.]+-1-x86_64\.pkg\.tar\.zst)\$' $out/SHA256SUMS) = 3 ] && ! grep -q apk $out/SHA256SUMS"
mkdir "$work/files"; cp "$out"/* "$aid"/*.apk "$tools/linux.asc" "$work/files/"
# The same files, each changed in one place near the end.
cp -r "$work/files" "$work/changed"
for one in "$work"/changed/*.{rpm,deb,zst,apk}; do printf '\x5a\xa5' | dd of="$one" bs=1 seek=$(($(stat -c %s "$one") * 9 / 10)) conv=notrunc status=none; done
in_system() { podman run --rm --security-opt label=disable -v "$2:/f:ro" "$1" bash -euc "$3"; }
fedora='rpm --import /f/linux.asc; rpm -K /f/*.rpm; [ "$(rpm -K /f/*.rpm | grep -c "digests signatures OK")" = 1 ]'
arch='pacman-key --init; pacman-key --add /f/linux.asc; pacman-key --lsign-key "AIDirectio Releases"; printf "[options]\nArchitecture=auto\nSigLevel=Required\nLocalFileSigLevel=Required\n" > /p; pacman --config /p -Udd --noconfirm --dbonly --noscriptlet /f/*.pkg.tar.zst'
sums='export GNUPGHOME=$(mktemp -d); command -v gpg >/dev/null || { apt-get update; apt-get install -y gpg; } >/dev/null 2>&1; gpg -q --import /f/linux.asc; gpg --verify /f/SHA256SUMS.asc /f/SHA256SUMS; gpg --verify /f/SHA256SUMS.sig /f/SHA256SUMS; cd /f; sha256sum -c SHA256SUMS'
phone='java -jar /opt/android/build-tools/37.0.0/lib/apksigner.jar verify --min-sdk-version 30 /f/*.apk'
try() { good "$1 accepts the real one" in_system "$2" "$work/files" "$3"; bad "$1 refuses a changed one" in_system "$2" "$work/changed" "$3"; }
try Fedora registry.fedoraproject.org/fedora:45 "$fedora" &
try Arch docker.io/library/archlinux:latest "$arch" &
try Debian docker.io/library/debian:trixie "$sums" &
try Ubuntu docker.io/library/ubuntu:24.04 "$sums" &
try Android aidirectio-android "$phone" &
wait
[ ! -e "$work/failed" ]
