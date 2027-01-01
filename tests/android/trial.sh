#!/bin/bash
# The app that measures models, on the virtual phone: tests/android/trial.sh <model.gguf> [minutes]
# Needs android/trial/build.sh x86 and the image aidirectio-emulator. The speeds mean nothing here; only that it works.
set -uo pipefail
here=$(dirname "$(realpath "$0")"); root=$here/../..; model=$(realpath "$1"); out=${SHOTS:-$(mktemp -d)}
timeout -k 5 400 podman run --rm --device /dev/kvm --security-opt label=disable --cpus 10 --shm-size 2g -v "$model:/model/$(basename "$model"):ro" -v "$root/target/trial-app/model-test-x86.apk:/app.apk:ro" -v "$out:/out" aidirectio-emulator bash -c '
  f=$(basename /model/*)
  /opt/android/emulator/emulator -avd phone -no-window -no-audio -no-boot-anim -no-snapshot -no-metrics -memory 6144 -partition-size 12000 -cores 6 -accel on -gpu guest >/tmp/emulator.log 2>&1 &
  adb start-server >/dev/null 2>&1
  until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d "\r")" = 1 ]; do sleep 1; [ $SECONDS -lt 120 ] || { tail -5 /tmp/emulator.log; exit 1; }; done
  adb root >/dev/null; sleep 1; adb wait-for-device; adb install -r /app.apk >/dev/null || exit 1
  D=/data/data/aiditer.trial/files; U=$(adb shell stat -c %u /data/data/aiditer.trial)
  adb shell mkdir -p $D; adb push /model/$f $D/$f >/dev/null; adb shell "chown -R $U:$U $D; restorecon -R $D"
  adb logcat -c; adb shell am start -W -n aiditer.trial/.TrialActivity --ef minutes '"${2:-0.3}"' >/dev/null; sleep 3
  adb exec-out screencap -p > /out/trial-start.png
  adb shell uiautomator dump /sdcard/u.xml >/dev/null; b=$(adb shell cat /sdcard/u.xml | tr ">" "\n" | grep "text=\"Measure\"" | grep -oE "bounds=\"[^\"]*\"" | grep -oE "[0-9]+" | tr "\n" " "); set -- $b
  adb shell input tap $((($1+$3)/2)) $((($2+$4)/2))
  for _ in $(seq 240); do adb logcat -d -s trial | grep -q Finished && break; sleep 1; done
  adb exec-out screencap -p > /out/trial-end.png
  adb logcat -d -v raw -s trial; adb logcat -d -s engine AndroidRuntime DEBUG | tail -40; adb logcat -d | grep -i "avc.*isolated" | tail -5'
echo "pictures: $out"
