#!/bin/bash
# Runs inside the container with the virtual phone; started by local.sh.
P=aiditer.aid; D=/data/data/$P; bad=0
/opt/android/emulator/emulator -avd phone -no-window -no-audio -no-boot-anim -no-snapshot -no-metrics -memory 6144 -partition-size 12000 -cores 6 -accel on -gpu guest >/tmp/emulator.log 2>&1 &
adb start-server >/dev/null 2>&1
until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do sleep 1; [ $SECONDS -lt 120 ] || { echo "BAD  the virtual phone didn't start"; exit 1; }; done
adb root >/dev/null; sleep 1; adb wait-for-device; adb install -r /app.apk >/dev/null || exit 1
# The animations are drawn by the same cores that run the model here.
adb shell settings put global animator_duration_scale 0; adb shell settings put system screen_off_timeout 1800000
adb shell locksettings set-pin 1234 >/dev/null; adb push /tiny.gguf /sdcard/Download/tiny.gguf >/dev/null; echo nonsense > /tmp/x.gguf; adb push /tmp/x.gguf /sdcard/Download/broken.gguf >/dev/null

check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "BAD  $1: $2"; bad=1; fi; }
words() { adb shell uiautomator dump /sdcard/u.xml >/dev/null 2>&1; adb shell cat /sdcard/u.xml; }
sees() { local i; for i in $(seq "${3:-15}"); do words | grep -q "$2" && { echo "ok   $1"; return; }; sleep 1; done; echo "BAD  $1"; words | grep -oE 'text="[^"]+"'; bad=1; }
tap() { local b; words >/dev/null; b=$(adb shell cat /sdcard/u.xml | tr '>' '\n' | grep -E "(text|content-desc)=\"$1" | head -1 | grep -oE 'bounds="[^"]*"' | grep -oE '[0-9]+' | tr '\n' ' '); [ -n "$b" ] || { echo "BAD  nothing to tap: $1"; bad=1; return; }; set -- $b; adb shell input tap $((($1 + $3) / 2)) $((($2 + $4) / 2)); sleep 1.5; }
go() { adb shell am start -W -n $P/.MainActivity >/dev/null; sleep 2; }
pin() { sleep 1; adb shell input text 1234; adb shell input keyevent 66; sleep 3; }
shot() { adb exec-out screencap -p > "/out/$1.png"; }
write() { tap "Write a message"; adb shell input text "$1"; sleep 1; tap 'Send"'; }
done_() { local i; for i in $(seq "${1:-60}"); do words | grep -q 'content-desc="Send"' && return; sleep 1; done; echo "BAD  the answer never ended"; bad=1; }
chats() { adb shell ls $D/files/chats | wc -l; }
time_of() { adb shell ps -A -o NAME,TIME+ | grep engine | grep -oE '[0-9:.]+$'; }

go; pin; sees "asks where the AI should run" "Where Should Your AI Run"; shot 1-choose
tap "Run Models on This Device"; sees "looks at the phone" "This Phone Can Run AI Models"; shot 2-phone
tap 'Next"'; sees "offers three ways" "Select from Recommended Models"; tap 'Next"'; sees "doesn't go on without a model" "Select from Recommended Models" 2
tap "Choose a .gguf"; sleep 2; tap broken.gguf; sees "refuses a file that is no model" "No Model"
tap "Choose a .gguf"; sleep 2; tap tiny.gguf; sees "copies a file" "In Use" 40; shot 3-model
tap 'Next"'; sees "says what matters" "What You Write Stays Here"; shot 4-done; tap "Start Chatting"; sees "opens the chat" "on Your Mind"
case $PART in
chat)
  write 'What%sis%sthe%scapital%sof%sFrance?'; done_; sees "answers" "The capital of France.*Paris"; shot 5-answer; check "saves the chat" "$(chats)" 1
  check "encrypted" "$(adb shell "grep -rlE 'France|Paris' $D --exclude-dir=models" | wc -l)" 0
  # 4000: Android's sign for "begin sentences with a capital letter".
  tap "Write a message"; kind=$(adb shell dumpsys input_method | grep -oE 'inputType=0x[0-9a-f]+' | head -1); check "the keyboard begins sentences with a capital letter" "$((${kind#inputType=} & 0x4000))" 16384
  write 'And%sof%sItaly?'; done_; sees "keeps the chat in mind" "Rome"

  write 'Write%sa%svery%slong%sstory'; sleep 8; tap 'Stop"'; sleep 2; one=$(time_of); sleep 2; check "stops at once" "$(time_of)" "$one"; words | grep -q 'content-desc="Send"' || { echo "BAD  still busy"; bad=1; }
  write 'Another%slong%sstory'; sleep 6; adb shell pkill -9 -f $P:engine; sees "says so when Android takes the memory" "Ran Out of Memory"; shot 6-memory
  write 'What%sis%stwo%splus%stwo?'; done_ 90; sees "and answers again" "four\|4"

  tap 'New Chat"'; tap Incognito; sees "offers Incognito" "Just Between Us"; write 'My%ssecret%sis%sorange'; done_; shot 7-incognito; check "saves nothing of it" "$(chats)" 1
  ;;
hub)
  part() { adb shell "stat -c %s $D/files/models/*.part" 2>/dev/null; }
  tap 'Chats"'; tap 'Settings"'; tap 'Models"'; tap "Search on Hugging"; tap "Search models"; adb shell input text 'qwen2.5%s0.5b'; adb shell input keyevent 66; sees "finds models" "MB" 20; shot 10-hub
  tap 'Download"'; sees "warns about what nobody checked" "checked it"; b=$(adb shell cat /sdcard/u.xml | tr '>' '\n' | grep 'text="Download"' | tail -1 | grep -oE 'bounds="[^"]*"' | grep -oE '[0-9]+' | tr '\n' ' '); set -- $b; adb shell input tap $((($1 + $3) / 2)) $((($2 + $4) / 2)); sleep 2; tap ALLOW
  adb shell input keyevent 3; one=$(part); sleep 2; [ "$(part)" -gt "$one" ] && echo "ok   goes on in the background" || { echo "BAD  doesn't go on in the background"; bad=1; }
  adb shell svc wifi disable; sleep 4; one=$(part); sleep 2; check "never uses mobile data on its own" "$(part)" "$one"
  adb shell svc wifi enable; sleep 10; go; sees "and goes on by itself once there is Wi-Fi" "Pause\|On This Phone" 30; shot 13-goes-on
  ;;
keep)
  write 'What%sis%sthe%scapital%sof%sFrance?'; done_; sees "answers" "The capital of France.*Paris"; shot 5-answer; check "saves the chat" "$(chats)" 1
  check "encrypted" "$(adb shell "grep -rlE 'France|Paris' $D --exclude-dir=models" | wc -l)" 0
  adb shell am force-stop $P; go; sees "is locked after a restart" "Unlock AIDIter"; pin; sees "opens again" "on Your Mind"
  tap 'Chats"'; sees "lists the saved chat" "What is the capital"; check "and not the other one" "$(words | grep -c orange)" 0
  tap "Search chats"; adb shell input text Paris; sees "searches in it" "capital of France is"; shot 8-search; tap "What is the capital"; sees "opens it" "The capital of France is"
  tap 'Connection"'; sees "says why nothing gets out" "Nothing Leaves This Phone"; shot 9-inside; adb shell input keyevent 4; sleep 1
  tap 'Chats"'; tap 'Settings"'; shot 11-settings; tap 'Privacy and Security"'; shot 12-privacy
  tap "Require Verification"; sleep 1; tap 'Stop Asking"'; pin; adb shell am force-stop $P; go; sees "opens without asking if that is wanted" "on Your Mind"; tap 'Chats"'; sees "with its chats" "What is the capital"
  tap 'Settings"'; tap 'Privacy and Security"'; tap "Require Verification"; pin; adb shell am force-stop $P; go; sees "and asks again" "Unlock AIDIter"; pin
  tap 'Chats"'; sees "still with its chats" "What is the capital"; tap 'Settings"'; tap 'Privacy and Security"'; tap "Delete All Chats"; sees "asks before deleting" "All Chats on This Phone?"; tap 'Delete"'; sleep 1; check "deletes all chats" "$(chats)" 0
  adb shell input keyevent 4; sleep 1; tap 'Models"'; tap "Delete tiny"; sees "asks before deleting a model" "Delete tiny?"; tap 'Delete"'; sleep 1
  adb shell input keyevent 4; adb shell input keyevent 4; sleep 1; sees "without a model, the setup begins again" "This Phone Can Run"; check "its file is gone" "$(adb shell ls $D/files/models | wc -l)" 0
  # Without a screen lock Android destroys the key.
  adb shell locksettings clear --old 1234 >/dev/null; adb shell am force-stop $P; go; sees "wants a screen lock again" "Set a Screen Lock First"
  ;;
esac
check "never crashed" "$(adb logcat -d | grep -A2 'FATAL EXCEPTION' | grep -c $P)" 0
exit $bad
