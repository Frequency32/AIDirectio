#!/bin/bash
# Runs inside the container with the virtual phone; started by test.sh.
export ANDROID_SERIAL=emulator-5554
P=aiditer.aid
bad=0
# What the camera sees: a code from somebody else. It lies beside the middle, because the virtual camera shifts
# and turns every picture, in Android's own camera app too.
qrencode -s 8 -m 4 -o /tmp/qr.png https://example.com/menu
magick /tmp/qr.png -background white -gravity center -extent 640x480 -roll -130+0 /tmp/code.png
# -gpu guest: with others the camera stays black, or the emulator crashes.
/opt/android/emulator/emulator -avd phone -no-window -no-audio -no-boot-anim -no-snapshot -no-metrics -memory 3072 -cores 4 -accel on -gpu guest -camera-back imagefile:/tmp/code.png >/tmp/emulator.log 2>&1 &
E=$!
adb start-server >/dev/null 2>&1
until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
  sleep 1
  if ! kill -0 $E 2>/dev/null || [ $SECONDS -gt 110 ]; then echo "BAD  the virtual phone didn't start"; tail -5 /tmp/emulator.log; exit 1; fi
done
adb root >/dev/null; sleep 1; adb wait-for-device; adb install -r /work/app.apk >/dev/null || exit 1

check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "BAD  $1: $2"; bad=1; fi; }
words() { adb shell uiautomator dump /sdcard/u.xml >/dev/null 2>&1; adb shell cat /sdcard/u.xml; }
sees() { local i; for i in $(seq "${3:-20}"); do words | grep -q "$2" && { echo "ok   $1"; return; }; sleep 1; done; echo "BAD  $1"; words | grep -oE 'text="[^"]+"'; bad=1; }
tap() { local b; b=$(adb shell cat /sdcard/u.xml | tr '>' '\n' | grep -iE "(text|content-desc)=\"$1" | grep -oE 'bounds="[^"]*"' | grep -oE '[0-9]+' | tr '\n' ' '); [ -n "$b" ] || { echo "BAD  nothing to tap: $1"; bad=1; return; }; set -- $b; adb shell input tap $((($1 + $3) / 2)) $((($2 + $4) / 2)); }
go() { adb shell am start -W -n $P/.MainActivity "$@" >/dev/null; }
shot() { adb exec-out screencap -p > /work/shots/$1.png; }
owner() { curl -s --unix-socket /run/aidirectio/gateway.sock -X "$1" "http://localhost$2"; }
pin() { sleep 2; adb shell input text 1234; adb shell input keyevent 66; }
write() { words >/dev/null; tap "Write a message"; sleep 1; adb shell input text "$1"; sleep 1; words >/dev/null; tap Send; }
code() { owner POST /pairing | grep -oE '[A-Za-z0-9_-]{43}'; }
D=/data/data/$P
down() { local _; for _ in 1 2 3; do adb shell input swipe 540 1700 540 500 200; sleep 1; done; }
vpns() { adb shell dumpsys connectivity | grep 'NetworkAgentInfo{' | grep -c 'Transports: [A-Z|]*VPN'; }

mkdir -p /work/shots; adb shell settings put system screen_off_timeout 1800000
# What a text is in a language. Latin America has only what differs from Spain.
said() {
  local f; case $1 in en) f=;; es-ES) f=-es;; es-419) f=-b+es+419;; pt-BR) f=-pt-rBR;; pt-PT) f=-pt;; zh-*) f=-b+zh+${1#*-};; *) f=-$1;; esac
  local t; t=$(sed -n "s|.*name=\"$2\">\(.*\)</string>|\1|p" "/res/values$f/strings.xml"); [ -n "$t" ] || [ "$1" != es-419 ] || t=$(said es-ES "$2"); echo "$t"
}
if [ "${LANGUAGES:-}" = phone ]; then
  for one in de-AT:de es-ES:es-ES es-MX:es-419 fr-CA:fr pt-PT:pt-PT pt-BR:pt-BR zh-CN:zh-Hans zh-TW:zh-Hant ja-JP:en; do
    adb shell "setprop persist.sys.locale ${one%:*}; setprop sys.boot_completed 0; setprop ctl.restart zygote"; sleep 4
    for _ in $(seq 60); do [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break; sleep 1; done; sleep 2
    adb shell wm dismiss-keyguard; go; sees "a phone in ${one%:*} gets ${one#*:}" "text=\"$(said "${one#*:}" no_lock)\"" 25; shot "50-${one%:*}"
  done
  check "never crashed" "$(adb logcat -d | grep -A2 'FATAL EXCEPTION' | grep -c $P)" 0
  exit $bad
fi
go; sees "wants a screen lock" "Set a Screen Lock First"
adb shell locksettings set-pin 1234 >/dev/null; adb shell am force-stop $P; go
sleep 1; pin; sees "asks where the AI should run" "Where Should Your AI Run"; shot 1-choose
if [ "${LANGUAGES:-}" = app ]; then
  tap "Language: English"; sleep 2; words >/dev/null; shot 1b-list; tap "Français"; sees "the first page has the list too" "$(said fr choose_home)" 8; shot 1c-french
  tap "Langue: Français"; sleep 2; words >/dev/null; tap "$(said fr language_system)\""; sees "and the way back" "Connect to AIDirectio" 8
  [ $bad = 0 ] || exit 1
fi
tap "Connect to AIDirectio"
sees "asks to sign in" "Sign In to Tailscale"; shot 2-sign-in; tap "Open Tailscale"
for _ in $(seq 40); do
  id=$(adb shell dumpsys activity activities | grep -oE 'http://hs:8080/[^ ]*hskey[^ ]*' | head -1 | sed 's|.*/||' | tr -d '\r'); [ -n "$id" ] && break; sleep 0.5
done
check "the browser opens the sign-in page" "${id:+yes}" yes
echo "$id" > /work/id
go; sees "explains the local network" "Faster at Home" 30; shot 3-nearby
if [ "${NEARBY:-yes}" = yes ]; then tap Continue; sleep 2; words >/dev/null; shot 3b-android; tap 'Allow"'; else tap "Not Now"; fi
sees "asks for the code" "Scan the Code"; shot 4-scan
tap "Open the Camera"; sleep 2; words >/dev/null; tap "While using"; sleep 1; shot 4b-camera
sees "the camera reads a code, and refuses another one" "s Another Code"
go --es code "https://home.t.example/#p=$(code)"; sees "shows a number" "Compare This Number" 60; shot 5-number
number=$(owner GET /pairing | grep -oE '"number":"[0-9]+"' | grep -oE '[0-9]+')
check "both show the same number" "$(words | grep -c "${number:0:3} ${number:3}")" 1
owner PUT "/pairing/$number"
sleep 3; pin; sees "opens the chat" "on Your Mind" 60; shot 6-chat
sees "says that nothing is saved" "allow this phone to see saved chats" 5
if [ -n "${NEWS:-}" ]; then
  has() { adb shell dumpsys package $P | grep -oE 'versionName=[0-9.]+' | head -1 | cut -d= -f2; }
  old=$(has); apk=$(find /work/web -name "*.apk"); new=$(basename "$apk" .apk | cut -d- -f2); own=AIDIter
  sees "says that a new version is ready" "$own $new is ready" 30; shot 30-ready
  cp "$apk" /work/good.apk; printf x >> "$apk"
  tap 'Update"'; sees "refuses a changed one" "Download Isn" 30; shot 31-changed
  check "keeps nothing of it" "$(adb shell ls $D/cache | grep -c apk)" 0
  cat /work/good.apk > "$apk"
  tap 'Update"'; sees "Android wants the user to allow this app first" "Allow AID[A-Za-z]* to install apps" 40; shot 32-allow
  tap "Always allow"
  sees "Android asks" "Update this app?" 20; shot 33-android; check "nothing is installed yet" "$(has)" "$old"
  tap 'Cancel"'; sleep 2; go; sleep 2; sees "can be tried again after a no" "$own $new is ready" 15
  tap 'Update"'; sees "Android asks again" "Update this app?" 40; tap 'Update"'
  for _ in $(seq 30); do [ "$(has)" = "$new" ] && break; sleep 1; done
  check "the new version is installed" "$(has)" "$new"
  sleep 2; go; sleep 3; pin; sees "opens and still knows its home" "on Your Mind" 60; shot 34-after
  check "offers nothing more" "$(words | grep -c 'is ready')" 0
  words >/dev/null; tap 'Chats"'; sleep 2; words >/dev/null; tap 'Settings"'; sleep 2; words >/dev/null; tap 'System"'; sleep 2; sees "has the switch" "Check for Updates Automatically"; shot 35-switch
  check "never crashed" "$(adb logcat -d | grep -c 'FATAL EXCEPTION\|Fatal signal')" 0
  exit $bad
fi
if [ "${LANGUAGES:-}" = app ]; then
  chosen() { adb shell cmd locale get-app-locales $P --user 0 | grep -oE '\[.*\]'; }
  now=en
  pick() { tap "$(said $now language)\""; sleep 2; words >/dev/null; [ -z "${2:-}" ] || shot "$2"; tap "$(sed 's/[()]/\\&/g' <<<"$1")\""; sleep 3; }
  looks() { words >/dev/null; tap "$(said $now chats)\""; sleep 2; words >/dev/null; tap "$(said $now settings)\""; sleep 2; words >/dev/null; shot "50-$now-settings"; tap "$(said $now appearance)\""; sleep 2; words >/dev/null; }
  looks
  while read -r tag name <&3; do
    [[ " ${ONLY:-$tag} " = *" $tag "* ]] || continue
    pick "$name" "51-list-$now"; now=$tag
    sees "changes to $name at once" "text=\"$(said $tag appearance)\"" 8; check "Android knows it" "$(chosen)" "[$tag]"; shot "52-$tag-settings"
    adb shell input keyevent 4; sleep 1; words >/dev/null; tap "$(said $tag privacy)\""; sleep 2; shot "53-$tag-privacy"; adb shell input keyevent 4; sleep 1
    words >/dev/null; tap "$(said $tag models)\""; sleep 2; shot "53-$tag-models"; adb shell input keyevent 4; sleep 1
    words >/dev/null; tap "$(said $tag system)\""; sleep 2; shot "53-$tag-system"; sees "the licences are there" "text=\"$(said $tag licenses)\"" 5; adb shell input keyevent 4; sleep 1
    adb shell input keyevent 4; sleep 2; sees "the chat too" "$(said $tag write)" 5; shot "54-$tag-chat"
    words >/dev/null; tap "$(said $tag connection)"; sleep 4; shot "55-$tag-connection"; adb shell input keyevent 4; sleep 1
    looks
  done 3<<'L'
de Deutsch
es-ES Español (España)
es-419 Español (Latinoamérica)
fr Français
pt-BR Português (Brasil)
pt-PT Português (Portugal)
zh-Hans 简体中文
zh-Hant 繁體中文
L
  adb shell input keyevent 4; sleep 1; words >/dev/null; tap "$(said $now device)\""; sees "Device Info too" "$(said $now fit_some)" 15; shot 56-device; adb shell input keyevent 4; sleep 2; words >/dev/null
  adb shell am force-stop $P; go; sees "is kept after a restart" "$(said $now locked)\|$(said $now unlock)" 20; sleep 2; shot 57-locked; pin; sees "and in the chat" "$(said $now write)" 60
  looks
  pick "$(said $now language_system)" 58-list; sees "goes back to the phone's language" 'text="Appearance"' 8; check "and Android forgets it" "$(chosen)" "[]"
  check "never crashed" "$(adb logcat -d | grep -c 'FATAL EXCEPTION\|Fatal signal')" 0
  exit $bad
fi
if [ -n "${SETTINGS:-}" ]; then
  page() { words >/dev/null; tap "$1\""; sleep 2; words >/dev/null; }
  menu() { page Chats; page Settings; page "$1"; }
  kept() { adb shell cat $D/shared_prefs/$1.xml | grep -c "$2"; }
  hidden() { adb shell dumpsys window windows | grep -A25 "Window{.*$P/" | grep -m1 -o SECURE; }
  if [ "$SETTINGS" = look ]; then
  menu Appearance; sees "has a page for the look" "Material You"; shot 40-looks
  tap 'Dark"'; sleep 2; shot 41-dark; check "remembers the dark theme" "$(kept app '"theme">dark')" 1
  words >/dev/null; tap "Material You"; sleep 2; shot 42-dark-wallpaper; words >/dev/null; tap "Material You"; sleep 1
  words >/dev/null; tap 'Light"'; sleep 1; words >/dev/null; tap 'System"'; sleep 1
  check "goes back to the phone's own theme" "$(kept app '"theme"></string>\|"theme" />')" 1
  adb shell input keyevent 4; sleep 1; shot 40-settings; page "Device Info"; sees "looks at the phone" "This is an estimate" 15; shot 43-device
  sees "knows the memory" "Memory (RAM)\|Cores" 3; down; sleep 1; shot 44-device; words >/dev/null; tap "Copy Report"; sees "copies the report" 'Copied"' 5
  check "has no ID in it" "$(words | grep -ciE 'serial: |imei|android id')" 0
  adb shell input keyevent 4; sleep 2; sees "goes back to the settings" "Where Your AI Runs"

  adb shell am force-stop $P; go --ez hide true; sleep 3; pin; sees "opens with hidden pictures" "on Your Mind" 60
  check "can't be photographed" "$(hidden)" SECURE
  menu "Privacy and Security"; tap "Allow Screenshots"; sleep 3; adb shell input keyevent 4; sleep 2
  check "stays hidden without the PIN" "$(hidden)$(kept app 'pictures" value="true')" SECURE0
  words >/dev/null; tap "Allow Screenshots"; pin; sleep 3; check "can be photographed after the PIN" "$(hidden)$(kept app 'pictures" value="true')" 1
  words >/dev/null; tap "Allow Screenshots"; sleep 2; check "is hidden again without a question" "$(hidden)" SECURE

  adb shell am force-stop $P; go; sleep 3; pin; sees "opens" "on Your Mind" 60; menu "Privacy and Security"
  tap "Ask Again After"; sees "offers when to ask" "15 Minutes"; shot 45-after; tap Instantly; sleep 1; check "asks more without a question" "$(kept app 'rest" value="0"')" 1
  adb shell input keyevent 3; sleep 1; go; sees "asks at once after leaving" "Is It You\|Unlock AIDIter" 10; sleep 2; shot 45b-asks; pin; sleep 2; shot 45c-after; sees "goes on in the settings" "Ask Again After" 40
  words >/dev/null; tap "Ask Again After"; sleep 1; words >/dev/null; tap "15 Minutes"; sleep 3
  check "asks less only after the PIN" "$(kept app 'rest" value="0"')" 1; pin; sleep 2; check "asks less" "$(kept app 'rest" value="900"')" 1
  adb shell input keyevent 3; sleep 63; go; sleep 2; sees "doesn't ask after a minute any more" "Ask Again After" 5

  adb shell input keyevent 4; sleep 1; page System; sees "shows its version" "Version" 5; words >/dev/null; tap 'Check for Updates"'; sees "looks for updates" "newest version\|couldn.*t be reached\|is ready" 45; shot 49-system
  sees "links to the project" "Project on GitHub" 3; words >/dev/null; tap 'Licenses"'; sees "has the licences of its parts" "Redistributions of source code" 10; shot 49b-licenses
  for _ in 1 2 3; do words | grep -q "androidx.activity:activity " && break; down; done; sees "all of them" "androidx.activity:activity " 3; adb shell input keyevent 4; sleep 1; sees "and goes back" "Project on GitHub" 5; words >/dev/null; tap "Guide on GitHub"; sleep 4
  check "opens the guide in the browser" "$(adb shell dumpsys activity activities | grep -qE 'dat=https://github.com' && echo yes)" yes
  check "never crashed" "$(adb logcat -d | grep -c 'FATAL EXCEPTION\|Fatal signal')" 0
    exit $bad
  fi
  device() { owner GET /devices | grep -oE '"id":"[0-9a-f]+"'; }; before=$(device)
  menu "Privacy and Security"; tap "Require Verification"; sees "warns first" "Stop Asking Who You Are"; shot 46-warning; tap 'Stop Asking"'; pin
  sleep 6; sees "says that it no longer asks" "Require Verification" 5; check "has other keys" "$(kept home 'open2" value="true"')" 1; shot 47-open
  check "is still the same device" "$(device)" "$before"
  adb shell am force-stop $P; go; sees "opens without asking" "on Your Mind" 60; write hello; sees "and gets an answer" "Done." 60
  menu "Privacy and Security"; tap "Require Verification"; pin; sleep 6; check "has locked keys again" "$(kept home 'open2\?" value="true"')" 0
  adb shell am force-stop $P; go; sees "asks again" "Is It You\|Unlock AIDIter" 20; sleep 2; pin; sees "and opens" "on Your Mind" 60; write hello; sees "with an answer" "Done." 60

  adb shell am force-stop $P; go --ez lose true; sleep 3; pin; sees "opens again" "on Your Mind" 60; menu "Privacy and Security"
  tap "Require Verification"; sleep 2; words >/dev/null; tap 'Stop Asking"'; pin; sees "says when home doesn't answer" "may have arrived" 20; shot 48-lost
  adb shell am force-stop $P; go; sleep 3; pin; sees "finds out which keys are good" "on Your Mind" 60; write hello; sees "and still gets an answer" "Done." 60
  adb shell am force-stop $P; go; sees "and no longer asks then" "on Your Mind" 60
  check "is still the same device after all" "$(device)" "$before"

  check "never crashed" "$(adb logcat -d | grep -c 'FATAL EXCEPTION\|Fatal signal')" 0
  exit $bad
fi
if [ "${CHATS:-no}" = yes ]; then
  K=/run/aidirectio/chats
  back() { adb shell input keyevent 3; sleep 1; go; sleep 2; }
  write early; sees "chats without saving" "I heard 1 messages" 60
  check "nothing is on the computer's disk" "$(ls $K | wc -l)" 0
  device=$(owner GET /devices | grep -oE '"id":"[0-9a-f]+"' | grep -oE '[0-9a-f]{16}')
  curl -s --unix-socket /run/aidirectio/gateway.sock -X PUT -H 'content-type: application/json' -d true "http://localhost/devices/$device/chats"
  back; sees "notices that it may save now" "A new one will be"; shot 20-unsaved
  tap "New Chat"; sees "will save the next chat" "saved there, encrypted"
  write tulips; sees "answers in a saved chat" "I heard 1 messages" 30
  write roses; sees "goes on in it" "I heard 3 messages" 30
  sleep 1; check "the computer has one chat" "$(ls $K | wc -l)" 1
  check "it can't be read there" "$(grep -rlE 'tulips|roses|heard' $K | wc -l)" 0
  words >/dev/null; tap "New Chat"; sleep 2; write lemons; sees "starts a second one" "I heard 1 messages" 30
  write long; sleep 3; words >/dev/null; tap Stop; sleep 2
  words >/dev/null; tap 'Chats"'; sees "lists the chats" 'text="tulips'; shot 21-chats
  tap "Settings"; sleep 2; words >/dev/null; tap 'Appearance"'; sees "opens the settings" "Material You"; tap "Material You"; sleep 2; shot 21b-wallpaper; check "remembers the colors of the wallpaper" "$(adb shell cat $D/shared_prefs/app.xml | grep -c 'wallpaper" value="true')" 1
  words >/dev/null; tap "Material You"; sleep 1; adb shell input keyevent 4; sleep 1; adb shell input keyevent 4; sleep 2; words >/dev/null; tap 'Chats"'; sleep 1; words >/dev/null
  tap "Search chats"; sleep 1; adb shell input text roses; sees "searches at home" "roses" ; sleep 1
  check "finds only the right one" "$(words | grep -c 'More for lemons')" 0; shot 22-search
  tap "More for tulips"; sleep 1; words >/dev/null; tap Rename; sleep 2; adb shell input text garden; sleep 1; words >/dev/null; shot 23-rename; tap 'Save"'
  sees "renames a chat" "More for garden"
  tap 'garden"'; sees "opens a chat from home" "I heard 3 messages"; shot 24-opened
  check "shows only that chat" "$(words | grep -c lemons)" 0
  touch /run/aidirectio/nobody; sleep 1; write alone; sees "goes on when nobody is logged in at home" "I heard 5 messages" 40
  sees "and says so" "AIDirectio isn.*t open on your computer" 5; shot 25-away
  rm /run/aidirectio/nobody; sleep 2; back; words >/dev/null; tap 'Chats"'; sees "finds the chats again" "More for garden"
  tap "More for garden"; sleep 1; words >/dev/null; tap Delete; sees "asks before deleting" "Delete This Chat?"; shot 26-delete
  check "nothing is deleted yet" "$(ls $K | wc -l)" 2
  tap 'Delete"'; sleep 3; check "deletes on the computer" "$(ls $K | wc -l)" 1
  words >/dev/null; tap 'lemons"'; sees "has the stopped answer too" "word word"
  adb shell cmd uimode night yes >/dev/null; sleep 3; words >/dev/null; tap 'Chats"'; sleep 2; shot 27-dark
  # The first one closes the keyboard, if it is there.
  for _ in 1 2; do adb shell input keyevent 4; sleep 2; words | grep -q "More for" || break; done
  check "going back closes the list, not the app" "$(words | grep -c 'Write a message')" 1
  set_right() { curl -s --unix-socket /run/aidirectio/gateway.sock -X PUT -H 'content-type: application/json' -d "$2" "http://localhost/devices/$device/$1"; }
  words >/dev/null; tap "New Chat"; sleep 2; words >/dev/null; tap Incognito; sees "offers Incognito" "Just Between Us"; n=$(ls $K | wc -l)
  write whisper; sees "answers incognito" "I heard 1 messages" 30; write hush; sees "and remembers it meanwhile" "I heard 3 messages" 30; shot 28-incognito
  check "saves nothing of it at home" "$(ls $K | wc -l)" "$n"
  set_right incognito false; write third; sees "is refused once home says no" "Open AIDirectio on Your Computer First" 30
  words >/dev/null; tap "New Chat"; back; sees "says that Incognito isn't allowed" "allow Incognito for this phone" 20; shot 29-not-allowed
  check "and doesn't offer it" "$(words | grep -c 'text="Incognito"')" 0
  touch /run/aidirectio/nobody; sleep 1; write loophole; sees "chats only if home can save it" "Open AIDirectio on Your Computer First" 30
  rm /run/aidirectio/nobody; sleep 2; words >/dev/null; tap Send; sees "and goes on once it can" "I heard 1 messages" 30; sleep 1; check "which is saved" "$(ls $K | wc -l)" "$((n + 1))"
  set_right incognito true
  set_right chats false
  back; sees "shows no saved chat once that is switched off" "on Your Mind"
  check "no longer lists them" "$(words | grep -c lemons)" 0
  check "leaves no chat on the phone" "$(adb shell "grep -rlE 'heard|tulips|roses|garden|lemons|whisper|loophole' $D" | wc -l)" 0
  check "never crashed" "$(adb logcat -d | grep -c 'FATAL EXCEPTION\|Fatal signal')" 0
  exit $bad
fi
write hello; sees "gets an answer" "Done." 60; shot 7-answer
check "shows it as text" "$(words | grep -c 'a bold word')" 1
write again; sees "remembers the chat" "I heard 3 messages" 30
write long; sleep 3; words >/dev/null; shot 8-writing; tap Stop; sleep 2
check "stopping stops the computer too" "$([ -e /run/aidirectio/stopped ] && echo yes)" yes
words >/dev/null; tap Connection; sees "measures the connection" "encryption around it is quantum-safe too" 40; shot 9-connection; adb shell input keyevent 4
check "opens no VPN" "$(vpns)" 0
check "other programs can't use it" "$(adb shell 'nc -w 3 -z 100.64.0.1 80 2>/dev/null && echo reached || echo closed' | tr -d '\r')" closed
adb shell svc wifi disable; sleep 6; adb shell input keyevent 4; go; write mobile; sees "goes on with mobile data" "I heard [579] messages" 60
adb shell input keyevent 3; sleep 64; go; sleep 2; pin; sees "asks who is there after a minute away" "I heard" 60
adb shell am force-stop $P; go; sleep 3; shot 10-locked; adb shell input keyevent 4; sees "is locked after a restart" "Is It You"
words >/dev/null; tap "Unlock AIDIter"; pin; sees "opens again" "on Your Mind" 60
check "writes no log" "$(adb shell "cat $D/files/tailscale/tailscaled.log?.txt" | wc -c)" 0
check "keeps the keys locked" "$(adb shell "cat $D/shared_prefs/*.xml" | grep -ciE 'privkey|cHJpdmtle|ByaXZrZX|wcml2a2V5')" 0
check "leaves no chat on the phone" "$(adb shell "grep -rlE 'I heard|bold' $D" | wc -l)" 0
if [ "${NEARBY:-yes}" = yes ]; then
  device=$(owner GET /devices | grep -oE '"id":"[0-9a-f]+"' | grep -oE '[0-9a-f]{16}')
  owner DELETE "/devices/$device"; write gone; sees "is out once removed at home" "This Phone Isn" 30; shot 11-removed
else
  adb shell cmd uimode night yes >/dev/null; sleep 3; shot 12-dark
  adb shell settings put system font_scale 2.0; sleep 4; sees "can be used with letters twice as big" "Write a message"; shot 15-big
  adb shell settings put system font_scale 1.0; adb shell settings put system accelerometer_rotation 0; adb shell settings put system user_rotation 1; sleep 4
  sees "can be used lying down" "Write a message"; shot 16-wide; adb shell settings put system user_rotation 0; sleep 4
  words >/dev/null; tap Connection; sleep 3; words >/dev/null; shot 13-dark; tap "Remove This Phone"; sleep 2; words >/dev/null; shot 14-sure
  # The button in the question lies above the one behind it, and comes last.
  b=$(adb shell cat /sdcard/u.xml | tr '>' '\n' | grep -E 'text="Remove This Phone"' | tail -1 | grep -oE 'bounds="[^"]*"' | grep -oE '[0-9]+' | tr '\n' ' '); set -- $b; adb shell input tap $((($1 + $3) / 2)) $((($2 + $4) / 2))
  sees "forgets everything when asked" "Where Should Your AI Run" 30; sleep 5
  check "has no way home any more" "$(adb shell "cat $D/shared_prefs/home.xml" | grep -c 'host')" 0
  tap "Connect to AIDirectio"; sees "left the private network" "Sign In to Tailscale" 40
fi
check "never crashed" "$(adb logcat -d | grep -c 'FATAL EXCEPTION\|Fatal signal')" 0
exit $bad
