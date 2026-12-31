#!/bin/bash
# Installs, attacks and removes AIDirectio's engines in a throwaway virtual machine. Nothing on this computer changes.
#
#   tests/vm/run.sh <disk image> <helper> <gateway> <ollama archive> <tiny model.gguf> <qwen3.5-4b.gguf> <llama.cpp> <KoboldCpp> [<headscale>]
#
# The image is a cloud image (qcow2) of Fedora, Debian or Arch and is not changed. The helper and the gateway have
# to run on that system; the ones inside a package from packages/build.sh do. <llama.cpp> is all of its files in one, one after the
# other. Needs qemu, xorriso, ssh and /dev/kvm.
# With <headscale>, a stand-in for Tailscale's server (its Linux program), only the door for other devices is tried.
# With PACKAGE=<file>, only that package is tried: installed, used, installed again and removed.
# NEW=<folder> then also tries the update to the newer package in there; it needs what tests/update.sh needs.
set -euo pipefail
image=$(realpath "$1") helper=$(realpath "$2") gateway=$(realpath "$3") archive=$(realpath "$4") model=$(realpath "$5") real=$(realpath "$6") llama=$(realpath "$7") kobold=$(realpath "$8") headscale=${9:+$(realpath "$9")}
here=$(dirname "$(realpath "$0")")
work=$(mktemp -d)
port=$((20000 + RANDOM % 20000))
trap 'kill $(cat "$work/pid" 2>/dev/null) 2>/dev/null || true; rm -rf "$work"' EXIT

ssh-keygen -q -t ed25519 -N '' -f "$work/key"
mkdir "$work/seed"
echo "instance-id: test" > "$work/seed/meta-data"
cat > "$work/seed/user-data" <<END
#cloud-config
users:
  - name: tester
    sudo: ALL=(ALL) NOPASSWD:ALL
    shell: /bin/bash
    ssh_authorized_keys: ["$(cat "$work/key.pub")"]
# The Arch image waits for an internet clock before it starts its SSH server, sometimes for minutes.
bootcmd:
  - systemctl mask --now --no-block systemd-time-wait-sync
END
xorriso -as mkisofs -quiet -V cidata -J -r -o "$work/seed.iso" "$work/seed" 2>/dev/null
qemu-img create -q -f qcow2 -b "$image" -F qcow2 "$work/disk.qcow2" 40G
boot() {
  qemu-system-x86_64 -enable-kvm -cpu host -smp 4 -m 6144 -display none -daemonize \
    -chardev "file,id=console,path=$work/console,append=on" -serial chardev:console -pidfile "$work/pid" \
    -drive "file=$work/disk.qcow2,if=none,id=system" -device virtio-blk-pci,drive=system,bootindex=1 \
    -drive "file=$work/seed.iso,if=virtio,format=raw,readonly=on" \
    -drive "file=$archive,if=none,id=archive,format=raw,readonly=on" -device virtio-blk-pci,drive=archive,serial=archive \
    -drive "file=$real,if=none,id=real,format=raw,readonly=on" -device virtio-blk-pci,drive=real,serial=real \
    -drive "file=$llama,if=none,id=llama,format=raw,readonly=on" -device virtio-blk-pci,drive=llama,serial=llama \
    -drive "file=$kobold,if=none,id=kobold,format=raw,readonly=on" -device virtio-blk-pci,drive=kobold,serial=kobold \
    -nic "user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:$port-:22"
}
boot

options=(-i "$work/key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=3)
vm() { ssh "${options[@]}" -p "$port" tester@127.0.0.1 "$@"; }
wait_for_vm() { for _ in $(seq 40); do vm true 2>/dev/null && return; sleep 1; done; echo "The virtual machine didn't answer. Its last words:"; tr -d '\r' < "$work/console" | tail -40; exit 1; }
wait_for_vm
vm 'sudo cloud-init status --wait >/dev/null 2>&1 || true'
scp -q "${options[@]}" -P "$port" "$helper" "$gateway" "$here/inside.sh" "$model" tester@127.0.0.1:
if [ -n "${PACKAGE:-}" ]; then
  scp -q "${options[@]}" -P "$port" "$PACKAGE" "$here/package.sh" tester@127.0.0.1:
  [ -z "${NEW:-}" ] || scp -qr "${options[@]}" -P "$port" "$(realpath "$NEW")" tester@127.0.0.1:new
  vm "bash package.sh $(basename "$PACKAGE") $(stat -c %s "$archive")"
  exit
fi
if [ -n "$headscale" ]; then
  scp -q "${options[@]}" -P "$port" "$headscale" tester@127.0.0.1:headscale
  vm "bash inside.sh door $(stat -c %s "$archive") $(basename "$helper") $(basename "$model") 0 0 0"
  exit
fi
vm "bash inside.sh install $(stat -c %s "$archive") $(basename "$helper") $(basename "$model") $(stat -c %s "$real") $(stat -c %s "$llama") $(stat -c %s "$kobold")"
# Off and on again.
vm 'sync; sudo systemctl poweroff' || true
for _ in $(seq 20); do kill -0 "$(cat "$work/pid" 2>/dev/null)" 2>/dev/null || break; sleep 1; done
kill "$(cat "$work/pid" 2>/dev/null)" 2>/dev/null && sleep 1 || true
boot
wait_for_vm
vm "bash inside.sh after-restart $(stat -c %s "$archive") $(basename "$helper") $(basename "$model") $(stat -c %s "$real") $(stat -c %s "$llama") $(stat -c %s "$kobold")"
