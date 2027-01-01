#!/bin/bash
# Builds the app that measures models on real phones, in the container of build-image. "x86" builds it for the virtual phone.
# It ends up in target/trial-app.
set -euo pipefail
here=$(dirname "$(realpath "$0")"); what=${1:-arm64}; out=$here/../../target/trial-app; mkdir -p "$out"
podman run --rm --security-opt label=disable --cpus 24 -v "$here/..:/src" -v "$out:/out" -v aidirectio-android-cache:/root -e TRIAL_X86="$([ "$what" = x86 ] && echo 1)" -w /src aidirectio-android bash -c "
  set -euo pipefail
  engine/build.sh $what >/dev/null
  gradle -q --no-daemon --console=plain :trial:assembleRelease
  cp trial/build/outputs/apk/release/trial-release.apk /out/model-test-$what.apk; ls -l /out"
