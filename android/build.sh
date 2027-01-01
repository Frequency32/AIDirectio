#!/bin/bash
# Builds the Android app in the container of build-image, which has to be built once:
#   podman build -t aidirectio-android android/build-image
# Then: android/build.sh [targets, usually android/arm64]
# LINK_CONTROL=http://… uses a stand-in for Tailscale's server, for tests only.
# With it, TEST_RELEASES=http://… and TEST_KEY=… do the same for new versions of the app.
# Every library is checked against gradle/verification-metadata.xml and link/go.sum. After choosing a new version, run
# this in the container, look at what changed in the file, and commit it together with the new version:
#   gradle --write-verification-metadata sha256 testReleaseUnitTest assembleRelease
# The engine for models on the phone is built by engine/build.sh. ENGINE="arm64 x86" also builds it for the virtual phone.
# The app ends up in android/app/build/outputs/apk.
set -euo pipefail
here=$(dirname "$(realpath "$0")")
targets=${1:-android/arm64}
# The key that signs test versions stays in the volume, so that a newer one can replace an older one on the phone.
podman run --rm --security-opt label=disable -e LINK_CONTROL="${LINK_CONTROL:-}" -e TEST_RELEASES="${LINK_CONTROL:+${TEST_RELEASES:-}}" -e TEST_KEY="${TEST_KEY:-}" -e ENGINE -e CHECK --cpus "${CPUS:-12}" -v "$here:/src" -v "$here/../tools/notices.py:/notices.py:ro" -v aidirectio-android-cache:/root -w /src/link aidirectio-android bash -c '
  set -euo pipefail
  go install golang.org/x/mobile/cmd/gomobile golang.org/x/mobile/cmd/gobind
  mkdir -p ../app/libs
  version=$(go list -m -f "{{.Version}}" tailscale.com); version=${version#v}
  other=""; [ -z "$TEST_RELEASES" ] || other="-X aidirectio/link.list=$TEST_RELEASES -X aidirectio/link.releases=$TEST_RELEASES -X aidirectio/link.owner=$TEST_KEY"
  # Left out: parts of Tailscale that the app never uses.
  tags=ts_omit_aws,ts_omit_kube,ts_omit_ssh,ts_omit_taildrop,ts_omit_webclient,ts_omit_systray,ts_omit_tap,ts_omit_completion,ts_omit_bird
  gomobile bind -target "'"$targets"'" -androidapi 30 -tags "$tags" \
    -trimpath -ldflags "-s -w -X tailscale.com/version.shortStamp=$version -X tailscale.com/version.longStamp=$version -X aidirectio/link.control=$LINK_CONTROL $other" -o ../app/libs/link.aar .
  GOOS=android GOARCH=arm64 CGO_ENABLED=1 go list -deps -json=Dir,Root,Standard,Module -tags "$tags" . golang.org/x/mobile/bind > /tmp/go.json
  cd .. && engine/build.sh ${ENGINE:-arm64} >/dev/null
  # The licences of everything inside, for the page Licenses.
  gradle -q --no-daemon --console=plain :app:dependencies --configuration releaseRuntimeClasspath > /tmp/gradle.txt
  llama=$(sed -n "s/^version=//p" engine/build.sh)
  python3 /notices.py android /tmp/go.json /tmp/gradle.txt "/root/llama/llama.cpp-$llama" /root/.gradle/caches/modules-2/files-2.1 app/src/main/assets/licenses/Marcellus.txt app/libs/notices/licenses/All.txt
  gradle -q --no-daemon --console=plain ${CHECK-:app:testReleaseUnitTest} :app:assembleRelease
  ls -la app/build/outputs/apk/release/'
