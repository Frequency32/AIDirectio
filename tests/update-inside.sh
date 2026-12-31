#!/bin/bash
# Runs in a container as the admin; started by update.sh.
set -uo pipefail
failed=0
good() { if "${@:2}" >/tmp/out 2>&1; then echo "  ok    $1"; else echo "  FAIL  $1"; tail -8 /tmp/out; failed=1; fi; }
bad() { if "${@:2}" >/tmp/out 2>&1; then echo "  FAIL  $1"; tail -8 /tmp/out; failed=1; else echo "  ok    $1"; fi; }
. /etc/os-release
if [ "${1:-}" = tools ]; then
  case "$ID" in
    fedora) dnf -y install python3 xdotool ImageMagick xorg-x11-server-Xvfb dbus-daemon util-linux procps-ng tesseract webkit2gtk4.1 ;;
    arch) pacman -Syu --noconfirm --needed python xdotool imagemagick xorg-server-xvfb procps-ng tesseract tesseract-data-eng webkit2gtk-4.1 ;;
    *) export DEBIAN_FRONTEND=noninteractive; apt-get update; apt-get -y install python3 xdotool imagemagick xvfb dbus procps tesseract-ocr libwebkit2gtk-4.1-0 polkitd pkexec xdg-utils iproute2 ;;
  esac
  exit
fi
# End of the tools
case "$ID" in
  fedora) dnf -y install /old/*.rpm; is() { rpm -q aidirectio; } ;;
  arch) pacman -U --noconfirm /old/*.zst; is() { pacman -Q aidirectio; } ;;
  *) export DEBIAN_FRONTEND=noninteractive; apt-get -y install /old/*.deb; is() { dpkg-query -W aidirectio; } ;;
esac >/tmp/setup 2>&1 || { echo "$PRETTY_NAME: couldn't be prepared"; tail -5 /tmp/setup; exit 1; }
echo "$PRETTY_NAME: $(is)"
# Only the question for the password is played: this one always says yes.
rm -f /usr/bin/pkexec
cat > /usr/bin/pkexec <<'END'
#!/bin/bash
[ ! -e /tmp/no ] || exit 126
echo "$@" >> /tmp/asked
exec sudo-less "$@"
END
cat > /usr/local/bin/sudo-less <<'END'
#!/usr/bin/python3 -I
# Hands the program over to the admin's side of this test, with what it reads.
import socket, sys
with socket.socket(socket.AF_UNIX) as to:
    to.connect("/run/admin.sock")
    socket.send_fds(to, [("\0".join(sys.argv[1:])).encode()], [0, 1, 2])
    sys.exit(to.recv(1)[0])
END
cat > /tmp/admin.py <<'END'
import os, socket, subprocess
way = socket.socket(socket.AF_UNIX); way.bind("/run/admin.sock"); os.chmod("/run/admin.sock", 0o666); way.listen()
while True:
    one, _ = way.accept()
    text, files, _, _ = socket.recv_fds(one, 4096, 3)
    done = subprocess.run(text.decode().split("\0"), stdin=files[0], stdout=files[1], stderr=files[2], env={"PKEXEC_UID": "4321", "PATH": "/usr/sbin:/usr/bin"})
    one.send(bytes([done.returncode & 255])); one.close(); [os.close(f) for f in files]
END
chmod 755 /usr/bin/pkexec /usr/local/bin/sudo-less
useradd -m -u 4321 tester 2>/dev/null
python3 -I /tmp/admin.py >/tmp/admin 2>&1 &
mkdir /web; cp /new/* /web/; mv /web/SHA256SUMS.sig /web/later
python3 -I -m http.server -b 127.0.0.1 -d /web 8099 >/tmp/web 2>&1 &
Xvfb :9 -screen 0 1280x900x24 >/dev/null 2>&1 &
sleep 2
export DISPLAY=:9
user() { setpriv --reuid 4321 --regid 4321 --clear-groups env HOME=/home/tester PATH=/usr/local/bin:/usr/bin:/bin DISPLAY=:9 XDG_RUNTIME_DIR=/tmp/run WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 "$@"; }
install -d -o 4321 -m 700 /tmp/run
start() { user dbus-run-session /usr/bin/aidirectio >/tmp/app 2>&1 & }
picture() { import -window root "/shots/$1.png" 2>/dev/null; }
# Where a word is on the screen: read like a person would, from a picture.
# The words on dark buttons are light, so the picture is turned around.
place() { import -window root -resize 200% -negate /tmp/now.png; tesseract /tmp/now.png - --psm 6 tsv 2>/dev/null | awk -F'\t' -v word="$1" '$12 == word { print int(($7 + $9 / 2) / 2), int(($8 + $10 / 2) / 2); exit }'; }
read_screen() { import -window root -resize 200% /tmp/now.png; tesseract /tmp/now.png - --psm 11 2>/dev/null | tr '\n' ' '; }
shows() { local i; for i in $(seq 25); do read_screen > /tmp/words; grep -qi "$1" /tmp/words && return; sleep 1; done; cat /tmp/words; return 1; }
# The button stays in its place, so it is looked for only once.
at=
click() { [ -n "$at" ] || at=$(place Update); [ -n "$at" ] || { echo "no Update"; return 1; }; xdotool mousemove $at click 1; }
end() { pkill -x aidirectio; sleep 1; rm -rf /home/tester/.cache/*/newest-release; }
asked() { [ -e /tmp/asked ]; }

start; good "the window opens" shows "Security"
bad "a list without its signature is no news" grep -qi "0.2.1 Is Ready" /tmp/words
end; mv /web/later /web/SHA256SUMS.sig
printf 'x' >> /web/SHA256SUMS; start; shows Security; sleep 2; read_screen > /tmp/words
bad "nor is one that was changed" grep -qi "0.2.1 Is Ready" /tmp/words
end; cp /new/SHA256SUMS /web/
start; good "says that a new version is ready" shows "0.2.1 Is Ready"; picture 1-ready
shopt -s nullglob
for one in /web/*.{rpm,deb,zst}; do printf x >> "$one"; done
click; good "refuses a changed package" shows "Genuine"; picture 2-changed
bad "without asking for the password" asked
for one in /web/*.{rpm,deb,zst}; do cp "/new/${one##*/}" "$one"; done
touch /tmp/no; click; good "says so if the password isn't given" shows "Password Is Needed"; bad "and installs nothing" asked; picture 3-no
rm /tmp/no; first=$(pgrep -x aidirectio)
good "Update can be clicked" click
new() { local i; for i in $(seq 90); do is | grep -q '0\.2\.1' && return; sleep 1; done; tail -3 /tmp/admin; return 1; }
good "it installs the new version" new
again() { local i now; for i in $(seq 20); do now=$(pgrep -x aidirectio); [ -n "$now" ] && [ "$now" != "$first" -o "$(readlink "/proc/$now/exe")" = /usr/bin/aidirectio ] && return; sleep 1; done; return 1; }
good "the new version starts by itself" again
good "and shows its window" shows "Security"; sleep 2; read_screen > /tmp/words; picture 4-after
bad "with nothing left to update" grep -qi "Is Ready" /tmp/words
good "the password was asked for once" test "$(wc -l < /tmp/asked)" = 1
# Somebody who has only an old, genuine release can't bring it back.
helper=/usr/libexec/aidirectio/aidirectio-helper
send() { python3 -I -c '
import sys, pathlib
for name in sys.argv[1:3]:
    part = pathlib.Path(name).read_bytes(); sys.stdout.buffer.write(len(part).to_bytes(4, "big") + part)
sys.stdout.buffer.write(pathlib.Path(sys.argv[3]).read_bytes())' /new/SHA256SUMS /new/SHA256SUMS.sig "$1" | env PKEXEC_UID=4321 $helper install-update; }
case "$ID" in fedora) file=/new/*.rpm ;; arch) file=/new/*.zst ;; *) file=/new/*.deb ;; esac
bad "the helper refuses a version that isn't newer" send $file
good "and leaves nothing behind" test ! -e /run/aidirectio-update
exit $failed
