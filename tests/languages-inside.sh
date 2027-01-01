#!/bin/bash
# Runs in a container; started by languages.sh.
set -uo pipefail
failed=0
good() { if "${@:2}" >/tmp/out 2>&1; then echo "  ok    $1"; else echo "  FAIL  $1"; tail -5 /tmp/out; failed=1; fi; }
# A package that was built for a test has no signature.
rpm -i --nodeps --nosignature /new.rpm || exit 1
useradd -m -u 4321 tester; install -d -o 4321 -m 700 /tmp/run
Xvfb :9 -screen 0 1280x900x24 >/dev/null 2>&1 & sleep 1
export DISPLAY=:9
kept=/home/tester/.config/io.github.frequency32.aidirectio/language
start() { setpriv --reuid 4321 --regid 4321 --clear-groups env HOME=/home/tester PATH=/usr/bin:/bin LANG="$1" XDG_RUNTIME_DIR=/tmp/run WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 dbus-run-session aidirectio >/tmp/app 2>&1 & }
picture() { import -window root "/shots/$1.png"; }
# Something is drawn, not one plain colour.
drawn() { local i; for i in $(seq 20); do [ "$(import -window root png:- 2>/dev/null | identify -format %k - 2>/dev/null || echo 0)" -gt 200 ] && sleep 2 && return; sleep 1; done; cat /tmp/app; return 1; }
start "$1"; good "the window opens" drawn; picture "$2-1-start"
good "nothing is kept before a choice" test ! -e "$kept"
pkill -x aidirectio; sleep 1
# A choice of the user's beats the system.
install -d -o 4321 "$(dirname "$kept")"; echo -n de > "$kept"; chown 4321 "$kept"
start "$1"; good "it opens again" drawn; picture "$2-2-german"
# And the choice in Settings, with the mouse and the keyboard: from German to French.
xdotool mousemove 100 443 click 1; sleep 4; xdotool mousemove 588 543 click 1; sleep 2; picture "$2-3-list"
xdotool type Fran; sleep 0.5; xdotool key Return; sleep 1; picture "$2-4-french"
good "a choice in Settings is kept" grep -qx fr "$kept"
exit $failed
