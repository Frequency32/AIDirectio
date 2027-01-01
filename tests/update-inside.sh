#!/bin/bash
# Runs in a container as the admin; started by update.sh.
set -uo pipefail
failed=0
good() { if "${@:2}" >/tmp/out 2>&1; then echo "  ok    $1"; else echo "  FAIL  $1"; tail -8 /tmp/out; failed=1; fi; }
bad() { if "${@:2}" >/tmp/out 2>&1; then echo "  FAIL  $1"; tail -8 /tmp/out; failed=1; else echo "  ok    $1"; fi; }
. /etc/os-release
if [ "${1:-}" = tools ]; then
  case "$ID" in
    fedora) dnf -y install python3 xdotool ImageMagick xorg-x11-server-Xvfb dbus-daemon util-linux procps-ng tesseract webkit2gtk4.1 openbox xprop python3-dbus python3-gobject-base ;;
    arch) pacman -Syu --noconfirm --needed python xdotool imagemagick xorg-server-xvfb procps-ng tesseract tesseract-data-eng webkit2gtk-4.1 openbox xorg-xprop python-dbus python-gobject ;;
    *) export DEBIAN_FRONTEND=noninteractive; apt-get update; apt-get -y install python3 xdotool imagemagick xvfb dbus procps tesseract-ocr libwebkit2gtk-4.1-0 polkitd pkexec xdg-utils iproute2 openbox x11-utils python3-dbus python3-gi ;;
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
next=$(basename /new/*.deb | cut -d_ -f2)
# The same as it is read from a picture, where a dot is easily lost.
as_read=$(sed 's/\./.\\?/g' <<<"$next")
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
bad "a list without its signature is no news" grep -qi "$as_read *.s Ready" /tmp/words
end; mv /web/later /web/SHA256SUMS.sig
printf 'x' >> /web/SHA256SUMS; start; shows Security; sleep 2; read_screen > /tmp/words
bad "nor is one that was changed" grep -qi "$as_read *.s Ready" /tmp/words
end; cp /new/SHA256SUMS /web/
start; good "says that a new version is ready" shows "$as_read *.s Ready"; picture 1-ready
shopt -s nullglob
for one in /web/*.{rpm,deb,zst}; do printf x >> "$one"; done
click; good "refuses a changed package" shows "Genuine"; picture 2-changed
bad "without asking for the password" asked
for one in /web/*.{rpm,deb,zst}; do cp "/new/${one##*/}" "$one"; done
touch /tmp/no; click; good "says so if the password isn't given" shows "Password Is Needed"; bad "and installs nothing" asked; picture 3-no
rm /tmp/no; first=$(pgrep -x aidirectio)
good "Update can be clicked" click
new() { local i; for i in $(seq 90); do is | grep -qF "$next" && return; sleep 1; done; tail -3 /tmp/admin; return 1; }
good "it installs the new version" new
again() { local i now; for i in $(seq 20); do now=$(pgrep -x aidirectio); [ -n "$now" ] && [ "$now" != "$first" -o "$(readlink "/proc/$now/exe")" = /usr/bin/aidirectio ] && return; sleep 1; done; return 1; }
good "the new version starts by itself" again
good "and shows its window" shows "Security"; sleep 2; read_screen > /tmp/words; picture 4-after
bad "with nothing left to update" grep -qi "Is Ready" /tmp/words
good "the password was asked for once" test "$(wc -l < /tmp/asked)" = 1
# Settings: start with the session, one window only, delete everything.
H=/home/tester I=io.github.frequency32.aidirectio
press() { local spot; spot=$(place "$1" | head -1); [ -n "$spot" ] || spot=$(plain "$1"); [ -n "$spot" ] || { echo "no $1"; return 1; }; xdotool mousemove $spot click 1; sleep 2; }
# The same for dark words on light ground; the last one that is found.
plain() { import -window root -resize 200% /tmp/now.png; tesseract /tmp/now.png - --psm 11 tsv 2>/dev/null | awk -F'\t' -v word="$1" '$12 == word { x = int(($7 + $9 / 2) / 2); y = int(($8 + $10 / 2) / 2) } END { if (x) print x, y }'; }
good "Settings opens" press Settings
picture 5-settings
good "the box for the start of the session can be ticked" press Start
good "and is remembered where desktops look" grep -q -- "--at-login" $H/.config/autostart/$I.desktop
one() { [ "$(pgrep -xc aidirectio)" = 1 ]; }
user timeout 8 dbus-run-session /usr/bin/aidirectio >/tmp/second 2>&1
good "a second start ends by itself" one
mkdir -p /opt/aidirectio /var/lib/aidirectio/ollama/models $H/.local/share/$I/chats/owner; touch /var/lib/aidirectio/ollama/models/one
chown -R 4321 $H/.local; touch $H/.local/share/$I/chats/owner/0123456789abcdef.chat
# With the keyboard, from the switch: closing, exit, Check for Updates.
xdotool key Tab Tab Tab; sleep 1; xdotool key space
good "looks for updates when asked" shows "You have the newest"; picture 5b-newest
# The daily look, Show Log.
xdotool key Tab Tab; sleep 1; xdotool key space; good "shows the log" shows "Only problems"; picture 5c-log
good "with the version" grep -q "$as_read" /tmp/words; good "and what happened" grep -q "$next started" $H/.cache/$I/log
bad "but not who the user is" grep -qi tester /tmp/words
good "it can be copied" press Copy; good "and says so" shows "opied\|Co *ed"
xdotool key Escape; sleep 1; xdotool key Tab Tab; sleep 1; xdotool key space; sleep 1
good "asks before deleting everything" shows "Type DELETE"; picture 6-asks
rm -f /tmp/asked; xdotool type DELETE; sleep 1; xdotool key Tab Tab; sleep 1; picture 7-word
touch /tmp/no; xdotool key space; good "says so if the password isn't given" shows "Password Is Needed"; picture 8-no
good "and then nothing is deleted" test -e $H/.local/share/$I/chats/owner/0123456789abcdef.chat
rm /tmp/no; first=$(pgrep -x aidirectio); xdotool key Tab Tab space
good "asks for the password" sh -c 'for i in $(seq 20); do grep -q remove-ollama-and-models /tmp/asked && exit; sleep 1; done; exit 1'
good "starts anew" again; good "and shows its window" shows "Security"; picture 9-after
bad "the engines are gone" test -e /opt/aidirectio
bad "so are the models" test -e /var/lib/aidirectio/ollama
bad "the chats" test -e $H/.local/share/$I/chats/owner/0123456789abcdef.chat
bad "the start with the session" test -e $H/.config/autostart/$I.desktop
bad "and the settings" test -e $H/.config/$I
good "one window is left" one
# The start of the session: the window waits, and a start from the menu shows it.
pkill -x aidirectio; sleep 1; openbox >/dev/null 2>&1 & sleep 1
user dbus-run-session /usr/bin/aidirectio --at-login >/tmp/app 2>&1 & sleep 14
hidden() { xprop -id "$(xdotool search --name '^AIDirectio$' | tail -1)" WM_STATE | grep -q Iconic; }
good "started with the session, the window waits" hidden; picture 10-waits
user timeout 8 dbus-run-session /usr/bin/aidirectio >/tmp/second 2>&1; sleep 2
bad "started from the menu, it comes to the front" hidden; good "and stays the only one" one; picture 11-front
xdotool key alt+F4; sleep 2; good "closed without a place for its icon, it is minimized" hidden; good "and goes on" one
pkill -x aidirectio; sleep 1
# With a task bar that shows icons, and services to stop. Only systemd itself is played.
cat > /tmp/bar.py <<'END'
import dbus, dbus.service, os, sys
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True)
bus, NAME, PROPS = dbus.SessionBus(), "org.kde.StatusNotifierWatcher", "org.freedesktop.DBus.Properties"
class Bar(dbus.service.Object):
    item = None
    @dbus.service.method(NAME, in_signature="s", sender_keyword="who")
    def RegisterStatusNotifierItem(self, name, who): self.item = who; print("icon", flush=True)
    @dbus.service.method(PROPS, in_signature="ss", out_signature="v")
    def Get(self, _, what): return True if what == "IsStatusNotifierHostRegistered" else 0
    @dbus.service.method(PROPS, in_signature="s", out_signature="a{sv}")
    def GetAll(self, _): return {"IsStatusNotifierHostRegistered": True, "ProtocolVersion": 0}
    def look(self):
        if not os.path.exists("/tmp/run/click"): return True
        word = open("/tmp/run/click").read().strip(); os.remove("/tmp/run/click")
        if word == "icon": bus.get_object(self.item, "/StatusNotifierItem").Activate(0, 0, dbus_interface="org.kde.StatusNotifierItem", ignore_reply=True)
        else:
            menu = dbus.Interface(bus.get_object(self.item, "/MenuBar"), "com.canonical.dbusmenu")
            for one in menu.GetLayout(0, -1, ["label"])[1][2]:
                print("menu", one[1].get("label", "-"), flush=True)
                if one[1].get("label") == word: menu.Event(one[0], "clicked", "", 0, ignore_reply=True)
        return True
name = dbus.service.BusName(NAME, bus); bar = Bar(bus, "/StatusNotifierWatcher"); GLib.timeout_add(200, bar.look); GLib.MainLoop().run()
END
rm -f /usr/bin/systemctl; cat > /usr/bin/systemctl <<'END'
#!/bin/bash
case "$*" in show*) echo inactive; exit ;; esac
[ "$(id -u)" = 0 ] || exit 1
echo "$*" >> /tmp/systemd
case "$*" in "enable --now "*aidirectio-gateway.socket) mkdir -p /run/aidirectio; touch /run/aidirectio/gateway.sock ;; "disable --now "*aidirectio-gateway.socket*) rm -f /run/aidirectio/gateway.sock ;; esac
END
chmod 755 /usr/bin/systemctl; mkdir -p /opt/aidirectio /etc/systemd/system; echo 14 > /opt/aidirectio/REVISION
printf '[Socket]\nSocketUser=4321\n' > /etc/systemd/system/aidirectio-gateway.socket
session() { rm -f /tmp/systemd /tmp/asked; user dbus-run-session sh -c 'python3 /tmp/bar.py >/tmp/run/bar 2>&1 & sleep 1; exec /usr/bin/aidirectio "$@"' sh "$@" >/tmp/app 2>&1 & }
seen() { local i; for i in $(seq 40); do xdotool search --onlyvisible --name '^AIDirectio$' >/dev/null 2>&1 && return; sleep 0.25; done; return 1; }
unseen() { local i; for i in $(seq 40); do xdotool search --onlyvisible --name '^AIDirectio$' >/dev/null 2>&1 || return 0; sleep 0.25; done; return 1; }
ended() { local i; for i in $(seq 40); do pgrep -x aidirectio >/dev/null || return 0; sleep 0.25; done; return 1; }
tap() { echo "$1" | user tee /tmp/run/click >/dev/null; sleep 1; }
session; good "with a task bar, the window opens" seen
good "sleeping services are started, without the password" grep -q "enable --now .*aidirectio-gateway.socket" /tmp/systemd
sleep 3; xdotool search --onlyvisible --name '^AIDirectio$' windowactivate; sleep 1; xdotool key alt+F4
good "closing puts the window away" unseen; good "and AIDirectio goes on" one; good "its services too" test -e /run/aidirectio/gateway.sock
tap icon; good "a click on the icon brings the window back" seen; picture 12-back
sleep 1; xdotool key alt+F4; unseen; tap "Open AIDirectio"; good "so does its menu" seen
user sh -c "mkdir -p $H/.config/$I; echo exit > $H/.config/$I/after-closing"
sleep 1; xdotool key alt+F4; good "with the other choice, closing ends the program" ended
bad "and the services" test -e /run/aidirectio/gateway.sock; good "all of them" grep -q "stop aidirectio-gateway.service aidirectio-ollama-bridge.service aidirectio-ollama.service" /tmp/systemd
bad "with nothing but the small program" grep -v aidirectio-switch /tmp/asked
session; good "opened again, it is back" seen; good "with its services" test -e /run/aidirectio/gateway.sock
sleep 3; touch /tmp/no; tap "Exit the Program"; good "says so if the services can't be stopped" shows "Keep Running"; picture 13-asks; good "and waits for the answer" one
rm /tmp/no; xdotool key Escape; good "Keep Running brings the window back" seen
sleep 1; tap "Exit the Program"; good "the menu exits too" ended; bad "and stops the services" test -e /run/aidirectio/gateway.sock
session --at-login; sleep 6; good "started with the session, only the icon is there" unseen; good "and the program" one
tap icon; good "and a click opens the window" seen; sleep 2; picture 14-session; end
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
