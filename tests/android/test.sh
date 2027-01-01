#!/bin/bash
# Tries Tailscale inside the app against a private stand-in for Tailscale's server, without any account.
#   tests/android/test.sh link    the Go part alone, on Linux, about half a minute
#   tests/android/test.sh phone   the whole app on a virtual phone, about two minutes, against the real gateway. Build them first:
#                                 LINK_CONTROL=http://hs:8080 android/build.sh android/amd64
#                                 cargo build -p aidirectio-gateway --bins --example desk   (or name the folder in BUILT)
#                                 NEWS=<folder> tries an update to the new version in there instead of the rest: a newer
#                                 app in a folder such as aiditer-v0.7.1, SHA256SUMS and SHA256SUMS.sig.
#                                 The app then needs TEST_RELEASES=http://news:8000 and TEST_KEY. APP=<file> starts with
#                                 another version
#                                 NEARBY=no refuses the local network, CHATS=yes tries the saved chats instead of the rest,
#                                 SETTINGS=look the settings,
#                                 SETTINGS=keys switching verification off and on,
#                                 LANGUAGES=phone whether it finds the phone's language, LANGUAGES=app the list in it
#                                 (ONLY="de fr" takes only these)
# "phone" needs: podman build -t aidirectio-emulator tests/android
set -uo pipefail
here=$(dirname "$(realpath "$0")"); root=$here/../..; what=${1:-link}; n=aid-$what-$$
work=$(mktemp -d); mkdir "$work/run"
trap 'podman rm -f -t 1 $n-hs $n-ai $n-home $n-news $n-it >/dev/null 2>&1; podman network rm $n >/dev/null 2>&1; rm -rf "$work"' EXIT
hs() { podman exec $n-hs headscale "$@" 2>/dev/null; }
# Not an internal network: without a way out, Tailscale can't tell which interface to use.
podman network create $n >/dev/null
podman run -d --name $n-hs --network $n --network-alias hs --security-opt label=disable -v "$here/headscale.yaml:/etc/headscale/config.yaml:ro" --tmpfs /var/lib/headscale docker.io/headscale/headscale:0.29.9 serve >/dev/null
podman run -d --name $n-home --network $n --security-opt label=disable -v "$work/run:/run/aidirectio" --entrypoint tailscaled docker.io/tailscale/tailscale:v1.106.6 --tun=userspace-networking --state=mem: --socket=/tmp/s >/dev/null
sleep 3; hs users create me >/dev/null
key=$(hs preauthkeys create --user 1 | tail -1)
ts() { podman exec $n-home tailscale --socket=/tmp/s "$@"; }
ts up --login-server=http://hs:8080 --auth-key="$key" --accept-dns=false --hostname=home --timeout=20s || exit 1
if [ "$what" = link ]; then ts serve --bg --http 80 'text:<title>AIDirectio</title>'; else
  podman run -d --name $n-ai --network none --security-opt label=disable -v "$work/run:/run/aidirectio" -v "$here/home.py:/home.py:ro" -v "${BUILT:-$root/target/debug}/aidirectio-gateway:/gateway:ro" -v "${BUILT:-$root/target/debug}/examples/desk:/desk:ro" aidirectio-build python3 -I /home.py >/dev/null
  ts serve --bg --http 80 unix:/run/aidirectio/phone.sock
fi >/dev/null || exit 1
(for _ in $(seq 300); do [ -s "$work/id" ] && { sleep 1; hs auth register --auth-id "$(cat "$work/id")" --user me; break; }; sleep 0.5; done) &
if [ "$what" = link ]; then
  timeout 150 podman run --name $n-it --network $n --security-opt label=disable -e LINK_CONTROL=http://hs:8080 -v "$root:/src:ro" -v "$work:/work" -v aidirectio-android-cache:/root -w /src/android/link aidirectio-android go test -count=1 .
else
  if [ -n "${NEWS:-}" ]; then
    mkdir "$work/web"; cp -r "$NEWS"/* "$work/web/"
    podman run -d --name $n-news --network $n --network-alias news --security-opt label=disable -v "$work/web:/web:ro" aidirectio-build python3 -I -m http.server -d /web 8000 >/dev/null
  fi
  cp "${APP:-$root/android/app/build/outputs/apk/release/app-release.apk}" "$work/app.apk"
  timeout -k 5 560 podman run --name $n-it --network $n --device /dev/kvm --security-opt label=disable --cpus 10 --shm-size 2g -e NEARBY -e CHATS -e SETTINGS -e LANGUAGES -e ONLY -e NEWS -v "$work:/work" -v "$work/run:/run/aidirectio" -v "$here/phone.sh:/phone.sh:ro" -v "$root/android/app/src/main/res:/res:ro" aidirectio-emulator bash /phone.sh
  bad=$?; [ -z "${SHOTS:-}" ] || cp "$work"/shots/*.png "$SHOTS"; exit $bad
fi
