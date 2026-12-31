#!/bin/bash
# Tries a package on a clean system: package.sh <package> [<size of the ollama archive>]. Runs in the virtual machine
# (see run.sh), or in a container without the size; then only the installing, the window and the removing are tried.
set -uo pipefail
package=$PWD/$1 size=${2:-}
failed=0
good() { if "${@:2}" >/tmp/out 2>&1; then echo "  ok    $1"; else echo "  FAIL  $1"; tail -8 /tmp/out; failed=1; fi; }
bad() { if "${@:2}" >/tmp/out 2>&1; then echo "  FAIL  $1"; tail -8 /tmp/out; failed=1; else echo "  ok    $1"; fi; }
sudo() { if [ "$(id -u)" = 0 ]; then "$@"; else command sudo "$@"; fi; }
. /etc/os-release
echo "$PRETTY_NAME"
helper=/usr/libexec/aidirectio/aidirectio-helper
case "$ID" in
  fedora) add() { sudo dnf -y install "$@"; }; again() { sudo env SUDO_UID=$(id -u other) dnf -y reinstall "$package"; }; away() { sudo dnf -y remove aidirectio; }; screen="xorg-x11-server-Xvfb xwininfo" ;;
  arch) sudo pacman -Sy --noconfirm archlinux-keyring >/dev/null 2>&1; sudo pacman -Su --noconfirm >/tmp/up 2>&1 || tail -3 /tmp/up
    add() { case "$1" in /*) sudo pacman -U --noconfirm "$@" ;; *) sudo pacman -S --needed --noconfirm "$@" ;; esac; }; again() { sudo env SUDO_UID=$(id -u other) pacman -U --noconfirm "$package"; }; away() { sudo pacman -R --noconfirm aidirectio; }; screen="xorg-server-xvfb xorg-xauth xorg-xwininfo" ;;
  *) export DEBIAN_FRONTEND=noninteractive; sudo apt-get update >/dev/null 2>&1
    add() { sudo apt-get -y install "$@"; }; again() { sudo env SUDO_UID=$(id -u other) apt-get -y install --reinstall "$package"; }; away() { sudo apt-get -y remove aidirectio; }; screen="xvfb xauth x11-utils" ;;
esac
window() {
  timeout 25 xvfb-run -a bash -c 'aidirectio & app=$!; for _ in $(seq 20); do sleep 1; xwininfo -root -tree | grep -q "\"AIDirectio\"" && { kill $app; exit 0; }; done; exit 1'
}
from_admin() { ! find /usr/bin/aidirectio /usr/libexec/aidirectio /usr/share/polkit-1/actions/io.github.frequency32.aidirectio.policy \( ! -user root -o -perm /6022 \) | grep .; }

good "installs, with everything it needs" add "$package"
bad "no library is missing" sh -c "ldd /usr/bin/aidirectio $helper /usr/libexec/aidirectio/aidirectio-gateway | grep 'not found'"
for tool in ip pkexec xdg-open systemctl; do good "$tool is there" sh -c "command -v $tool"; done
good "only the admin can change its programs" from_admin
bad "no path of the computer that built it is inside" grep -l -a -E '/home/[a-z]+/' /usr/bin/aidirectio $helper
good "it has a menu entry with an icon" test -f /usr/share/applications/aidirectio.desktop -a -f /usr/share/icons/hicolor/128x128/apps/aidirectio.png
add $screen >/dev/null 2>&1
good "the window opens" window
bad "without the admin, the helper refuses" setpriv --reuid 65534 --clear-groups $helper install-ollama
if [ -n "$size" ]; then
  good "the system knows its question for the password" sh -c "pkaction --verbose --action-id io.github.frequency32.aidirectio.helper | grep -q 'implicit active: *auth_admin$'"
  good "installs Ollama from its place" sh -c "sudo head -c $size /dev/disk/by-id/virtio-archive | sudo $helper install-ollama"
  gateway() { curl -sf -m 60 --unix-socket /run/aidirectio/gateway.sock http://localhost/models; }
  good "the gateway answers" gateway
  # The small program that needs no password. Only a login at the computer itself counts, so one is made here.
  switch=/usr/libexec/aidirectio/aidirectio-switch
  at_desk() {
    local end user=$1; shift
    sudo chvt 7; sudo rm -f /tmp/desk
    sudo systemd-run -q --wait --collect --uid="$user" -p PAMName=login -p TTYPath=/dev/tty7 -p TTYVHangup=yes -p StandardInput=tty-force -p StandardOutput=file:/tmp/desk -p StandardError=inherit \
      -E XDG_SEAT=seat0 -E XDG_VTNR=7 -E XDG_SESSION_TYPE=tty -E XDG_SESSION_CLASS=user sh -c 'sleep 1; "$@"; exit $?' sh "$@"
    end=$?; sudo cat /tmp/desk; return $end
  }
  some() { systemctl list-units --plain --no-legend --state=active 'aidirectio*' | grep .; }
  bad "from far away, the services can't be stopped without the password" sh -c "pkexec --disable-internal-agent $switch rest"
  command -v chvt >/dev/null || add kbd >/dev/null 2>&1
  good "at the computer, its owner can" at_desk "$(id -u)" pkexec $switch rest
  bad "then nothing of it runs" some
  bad "nor will after a restart" sh -c "ls /etc/systemd/system/sockets.target.wants | grep aidirectio"
  bad "nobody answers" gateway
  sudo useradd -m other
  bad "another user can't start them" at_desk "$(id -u other)" pkexec $switch wake
  bad "and nothing else goes without the password" at_desk "$(id -u)" pkexec --disable-internal-agent $helper remove-ollama
  good "the owner can start them" at_desk "$(id -u)" pkexec $switch wake
  good "and the gateway answers again" gateway
  sudo touch /var/lib/aidirectio/ollama/models/mine
  good "the package can be installed again" again
  good "and the engines go on" gateway
  # An earlier version of the services. Another user installs the new package.
  unit=/etc/systemd/system/aidirectio-gateway.socket program=/opt/aidirectio/bin/aidirectio-gateway
  now=$(cat /opt/aidirectio/REVISION)
  older() { echo 1 | sudo tee /opt/aidirectio/REVISION >/dev/null; sudo touch -d 2020-01-01 $program; }
  follows() { [ "$(cat /opt/aidirectio/REVISION)" = "$now" ] && find $program -newermt 2021-01-01 | grep .; }
  older; good "with older services, it can be installed too" again
  good "and brings them along" follows
  good "they still belong to the same user" grep -x "SocketUser=$(id -u)" $unit
  good "and answer" gateway
  at_desk "$(id -u)" pkexec $switch rest; older
  good "it can be installed after exiting the program" again
  good "which brings them along too" follows
  bad "but nothing of it runs then" some
  bad "nor will after a restart" sh -c "ls /etc/systemd/system/sockets.target.wants | grep aidirectio"
  good "until the owner starts it" at_desk "$(id -u)" pkexec $switch wake
  good "then it answers" gateway
  if [ -d new ]; then
    version() { case "$ID" in fedora) rpm -q --qf '%{VERSION}' aidirectio ;; arch) pacman -Q aidirectio | sed 's/.* //; s/-.*//' ;; *) dpkg-query -W -f '${Version}' aidirectio ;; esac; }
    case "$ID" in fedora) new=$(echo new/*.rpm) ;; arch) new=$(echo new/*.zst) ;; *) new=$(echo new/*.deb) ;; esac
    before=$(version)
    update() { python3 -I -c '
import sys, pathlib
for name in sys.argv[1:3]:
    part = pathlib.Path(name).read_bytes(); sys.stdout.buffer.write(len(part).to_bytes(4, "big") + part)
sys.stdout.buffer.write(pathlib.Path(sys.argv[3]).read_bytes())' new/SHA256SUMS new/SHA256SUMS.sig "$new" | sudo $helper install-update; }
    sudo touch -d 2020-01-01 /opt/aidirectio/bin/aidirectio-gateway
    good "a new version installs itself" update
    good "it is really newer" test "$(printf '%s\n' "$before" "$(version)" | sort -V | tail -1)" != "$before"
    bad "the services came along" sh -c "find /opt/aidirectio -name aidirectio-gateway ! -newermt 2021-01-01 | grep ."
    good "the engines go on" gateway
    good "the models stay" sudo test -e /var/lib/aidirectio/ollama/models/mine
    bad "it can't be installed twice" update
    good "nothing is left of the download" test ! -e /run/aidirectio-update
  fi
  good "it can be removed" away
  bad "no service of it is left" sh -c "systemctl list-units --all --plain --no-legend 'aidirectio*' | grep -v not-found | grep . || ls /etc/systemd/system | grep aidirectio"
  bad "nor the engines" test -e /opt/aidirectio
  bad "nor anything that listens" test -e /run/aidirectio
  good "but the models stay" sudo test -e /var/lib/aidirectio/ollama/models/mine
else
  good "it can be removed" away
fi
bad "its programs are gone" sh -c "ls -d /usr/bin/aidirectio /usr/libexec/aidirectio /usr/share/applications/aidirectio.desktop"
exit $failed
