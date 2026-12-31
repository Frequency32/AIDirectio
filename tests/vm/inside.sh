#!/bin/bash
# Runs inside the virtual machine; see run.sh.
set -uo pipefail
part=$1 size=$2 helper=$PWD/$3 model=$PWD/$4 real_size=$5 llama_size=$6 kobold_size=$7
chmod +x "$helper" aidirectio-gateway
failed=0
good() { if "${@:2}" >/tmp/out 2>&1; then echo "  ok    $1"; else echo "  FAIL  $1"; tail -5 /tmp/out; failed=1; fi; }
bad() { if "${@:2}" >/tmp/out 2>&1; then echo "  FAIL  $1"; tail -5 /tmp/out; failed=1; else echo "  ok    $1"; fi; }
code() { "${@:2}" >/tmp/out 2>&1; [ $? -eq "$1" ]; }
socket=/run/aidirectio/ollama.sock
ask() { sudo -u "$1" curl -sf -m 60 --unix-socket $socket "http://localhost$2" "${@:3}"; }
archive() { sudo head -c "$size" /dev/disk/by-id/virtio-archive; }
door() { curl -sf -m 200 --unix-socket /run/aidirectio/gateway.sock "http://localhost$1" "${@:2}"; }
names() { door /models | grep -o '"name":"[^"]*"' | cut -d'"' -f4 | sort | tr '\n' ' '; }
door_as() { sudo -u "$1" curl -sf -m 9 --unix-socket /run/aidirectio/gateway.sock http://localhost/health; }
the_door() {
  good "the owner can use the gateway" door /models
  bad "another user can't" door_as nobody
  bad "not even Ollama's own" door_as aidirectio-ollama
  bad "Ollama's own routes aren't passed on" door /api/tags
  good "the gateway has no network at all" test "$(sudo nsenter -n -t "$(systemctl show -P MainPID aidirectio-gateway)" ls /proc/self/net/dev_snmp6 | tr -d '\n')" = lo
  good "and runs as its own user" test "$(ps -o user:32= -p "$(systemctl show -P MainPID aidirectio-gateway)")" = aidirectio
}
inside() { sudo nsenter -n -t "$(systemctl show -P MainPID aidirectio-ollama)" "$@"; }

closed_off() {
  good "the gateway's user can use Ollama" ask aidirectio /api/version
  bad "another user can't" ask tester /api/version
  bad "nor over the network of this computer" curl -s -m 5 http://127.0.0.1:11434/
  bad "nothing on this computer listens on Ollama's port" sh -c "ss -ltn | grep 11434"
  good "Ollama has a network of its own" sh -c "[ \"\$(sudo readlink /proc/\$(systemctl show -P MainPID aidirectio-ollama)/ns/net)\" != \"\$(readlink /proc/self/ns/net)\" ]"
  good "with only the loopback in it" test "$(inside ls /proc/self/net/dev_snmp6 2>/dev/null | tr -d '\n')" = lo
  bad "so it can't reach the internet" inside curl -s -m 5 https://1.1.1.1/
  bad "another user can't read the models" ls /var/lib/aidirectio/ollama
}

ask_engine() { echo "{\"engine\":\"$1\",\"source\":\"$2\",\"name\":\"$3\",\"think\":false,\"messages\":[{\"role\":\"user\",\"content\":\"Say only: green giraffe\"}]${4:-}}"; }
engine_answers() { door /chat -H 'Content-Type: application/json' -d "$(ask_engine "$1" list qwen3.5-4b "${2:-}")" >/tmp/said; grep -q '"done"' /tmp/said && grep -q '"text"' /tmp/said || { cat /tmp/said; false; }; }
engine_works() {
  local start=$SECONDS drive=${1%-cpp}; drive=${drive%cpp}
  good "installs $1" sh -c "sudo head -c $2 /dev/disk/by-id/virtio-$drive | sudo $helper install-$1"
  echo "        in $((SECONDS - start)) seconds"
  start=$SECONDS
  good "it answers, with the same model file" engine_answers "$1"
  echo "        in $((SECONDS - start)) seconds"
  good "and its model is shown" sh -c "echo '$(door "/loaded/$1")' | grep -q '\"engine\":\"$1\".*\"name\":\"qwen3.5-4b\"'"
  good "it takes advanced options" engine_answers "$1" ',"options":{"context":"4096","gpu-layers":0,"moe-layers":0,"precision":"q8_0","flash-attention":"on","threads":2,"batch":"256","mmap":"off","temperature":0.5,"top-k":20,"answer-tokens":64}'
  good "and uses them" sh -c "echo '$(door "/loaded/$1")' | grep -q '\"context\":4096'"
  good "but none that isn't on the list" sh -c "curl -s --unix-socket /run/aidirectio/gateway.sock http://localhost/chat -H 'Content-Type: application/json' -d '$(ask_engine "$1" list qwen3.5-4b ',"options":{"host":"0.0.0.0"}')' | grep -q bad-option"
  local process; process=$(systemctl show -P MainPID "aidirectio-$1")
  good "it has no network" test "$(sudo nsenter -n -t "$process" ls /proc/self/net/dev_snmp6 | tr -d '\n')" = lo
  good "and runs without admin rights" test "$(ps -o user:32= -p "$process")" = aidirectio-ollama
  good "it can read the models" sudo nsenter -m -t "$process" setpriv --reuid aidirectio-ollama --regid aidirectio-ollama --clear-groups ls /var/lib/aidirectio/ollama/models/blobs
  bad "but it can't change them" sudo nsenter -m -t "$process" setpriv --reuid aidirectio-ollama --regid aidirectio-ollama --clear-groups touch /var/lib/aidirectio/ollama/models/blobs/x
  bad "nor anything of the system" sudo nsenter -m -t "$process" touch /etc/x
  bad "another user can't reach it" sudo -u nobody curl -s -m 5 --unix-socket "/run/aidirectio/$1.sock" http://localhost/check
  bad "nor over this computer's network" curl -s -m 5 http://127.0.0.1:8080/
  bad "its files belong to the admin" sh -c "sudo find /opt/aidirectio/$1 ! -user root -o -perm /6022 ! -type l | grep ."
  bad "what was said isn't in the logs" sh -c "sudo journalctl | grep -v COMMAND | grep -i 'green giraffe'"
}

. /etc/os-release
echo "$PRETTY_NAME, $part"
if [ "$part" = install ]; then
  command -v getenforce >/dev/null && echo "  SELinux: $(getenforce)"
  good "refuses to run without admin rights" code 12 "$helper" install-ollama
  good "refuses unknown actions" code 2 sudo "$helper" install-ollama /etc/passwd
  good "refuses another file" code 10 sudo "$helper" install-ollama < "$helper"
  bad "and leaves nothing behind" sudo test -e /opt/aidirectio/ollama
  start=$SECONDS
  good "installs" sh -c "sudo head -c $size /dev/disk/by-id/virtio-archive | sudo $helper install-ollama"
  echo "        in $((SECONDS - start)) seconds"
  closed_off
  the_door
  sudo head -c "$real_size" /dev/disk/by-id/virtio-real > real.gguf
  cp real.gguf changed.gguf
  printf x | dd of=changed.gguf bs=1 seek=1000000000 conv=notrunc status=none
  bad "the gateway refuses a changed model" door /models/qwen3.5-4b -T changed.gguf
  good "and nothing of it is there" test "$(names)" = ""
  good "not even as an unused file" test -z "$(sudo ls -A /var/lib/aidirectio/ollama/models/blobs)"
  bad "it refuses a model that isn't on the list" door /models/tiny -T "$model"
  start=$SECONDS
  good "it takes the real one" door /models/qwen3.5-4b -T real.gguf
  echo "        in $((SECONDS - start)) seconds"
  rm real.gguf changed.gguf
  good "and lists it" test "$(names)" = "qwen3.5-4b "
  sum=$(sha256sum "$model" | cut -d' ' -f1)
  good "takes a model from elsewhere" door "/files/$sum" -T "$model"
  own() { door /own -H 'Content-Type: application/json' -d "{\"source\":\"file\",\"name\":\"$1\",\"sha256\":\"$2\",\"renderer\":null,\"parser\":null,\"template\":null,\"parameters\":{\"num_ctx\":2048}}"; }
  good "under a name of its own" own tiny "$sum"
  bad "but not with a harmful name" own ../aidirectio/tiny "$sum"
  junk=$(printf 'GGUF nothing' | sha256sum | cut -d' ' -f1); printf 'GGUF nothing' > junk
  door "/files/$junk" -T junk
  bad "nor a broken file" own junk "$junk"
  good "and lists it" sh -c "echo '$(names)' | grep -q 'tiny'"

  # A second drive that is connected at every start, and one formatted for Windows.
  sudo truncate -s 9G /drive.img; sudo mkfs.ext4 -q /drive.img
  sudo mkdir -p "/mnt/My Drive" /mnt/stick
  echo '/drive.img /mnt/My\040Drive ext4 loop,nofail 0 0' | sudo tee -a /etc/fstab >/dev/null
  sudo systemctl daemon-reload; sudo mount "/mnt/My Drive"
  for folder in /etc /home/tester /mnt/none "/mnt/My Drive/../../etc"; do bad "refuses $folder" sudo "$helper" use-folder "$folder"; done
  sudo ln -s /etc /mnt/link
  good "refuses a link" code 15 sudo "$helper" use-folder /mnt/link
  if command -v mkfs.vfat >/dev/null; then
    truncate -s 100M stick.img; mkfs.vfat stick.img >/dev/null; sudo mount stick.img /mnt/stick
    good "refuses a drive formatted for Windows" code 16 sudo "$helper" use-folder /mnt/stick
    good "and leaves it as it was" test -z "$(ls -A /mnt/stick)"
    sudo umount /mnt/stick
  fi
  bad "nobody can copy as the admin" sudo "$helper" copy-models /etc /mnt/stick
  before=$(names); start=$SECONDS
  good "moves the models to another drive" sudo "$helper" use-folder "/mnt/My Drive"
  echo "        in $((SECONDS - start)) seconds"
  good "all of them are there" test "$(names)" = "$before"
  good "and really on that drive" sh -c "sudo ls '/mnt/My Drive/aidirectio-models/blobs' | grep -q $sum"
  good "the old place is empty" test -z "$(sudo ls -A /var/lib/aidirectio/ollama/models)"
  bad "another user can't read them" ls "/mnt/My Drive/aidirectio-models"
  good "the gateway deletes the one from elsewhere" door /own/file/tiny -X DELETE
  good "and only that" test "$(names)" = "qwen3.5-4b "
  door "/files/$sum" -T "$model"; good "a new one can be added there" own tiny "$sum"
  say() { door /chat -H 'Content-Type: application/json' -d "{\"engine\":\"ollama\",\"source\":\"$1\",\"name\":\"$2\",\"think\":$3,\"messages\":[{\"role\":\"${4:-user}\",\"content\":\"The purple elephant went\"}]}"; }
  good "a model answers through the gateway" sh -c "echo '$(say file tiny true | tr -d "'")' | grep -q '\"done\"'"
  good "a real one too" sh -c "echo '$(say list qwen3.5-4b false | tr -d "'")' | grep -q '\"done\"'"
  good "the model in memory is shown" sh -c "echo '$(door /loaded/ollama)' | grep -q '\"name\":\"qwen3.5-4b\"'"
  good "its memory can be freed" door /loaded -X DELETE
  sleep 1; good "and then it's gone from there" test "$(door /loaded/ollama)" = "[]"
  good "but still installed" sh -c "echo '$(names)' | grep -q qwen3.5-4b"
  bad "a model that isn't there doesn't" say file other false
  bad "nobody can give orders in the owner's name" say file tiny false system
  bad "another user can't ask" sudo -u nobody curl -sf -m 9 --unix-socket /run/aidirectio/gateway.sock http://localhost/chat -d '{}'
  bad "what was said isn't in the logs" sh -c "sudo journalctl | grep -v COMMAND | grep -i 'purple elephant'"
  bad "nor in any file" sudo grep -rqsi "purple elephant" /var/lib/aidirectio /opt/aidirectio "/mnt/My Drive/aidirectio-models/manifests" /run/aidirectio /var/tmp
  # The other engines.
  good "refuses another file as an engine" code 10 sudo "$helper" install-llama-cpp < "$helper"
  bad "and leaves nothing of it" sudo test -e /opt/aidirectio/llama-cpp
  engine_works llama-cpp "$llama_size"
  engine_works koboldcpp "$kobold_size"
  good "Ollama made room for it" test "$(door /loaded/ollama)" = "[]"
  good "and so did llama.cpp" test "$(door /loaded/llama-cpp)" = "[]"
  good "a model that only Ollama can chat with is refused" sh -c "echo '$(curl -s --unix-socket /run/aidirectio/gateway.sock http://localhost/chat -H 'Content-Type: application/json' -d "$(ask_engine llama-cpp file tiny)")' | grep -q only-ollama"
  good "their memory can be freed" door /loaded -X DELETE
  good "and then it's empty" test "$(door /loaded/koboldcpp)" = "[]"
  # As if an earlier version, without the gateway, had been installed.
  sudo systemctl disable --now aidirectio-gateway.socket aidirectio-gateway.service >/dev/null 2>&1
  sudo rm /etc/systemd/system/aidirectio-gateway.* /opt/aidirectio/bin/aidirectio-gateway /opt/aidirectio/REVISION
  sudo systemctl daemon-reload
  good "updates an earlier version" sudo "$helper" update
  good "and the models are still there" test "$(names)" = "$before"
  good "and llama.cpp still answers" engine_answers llama-cpp
  bad "files belong to the admin" sh -c "sudo find /opt/aidirectio ! -user root | grep ."
  sudo install -m 644 "$model" /tmp/model.gguf
  good "takes a model" ask aidirectio "/api/blobs/sha256:$sum" -T /tmp/model.gguf -X POST
  good "sets it up" ask aidirectio /api/create -d "{\"model\":\"tiny\",\"files\":{\"m.gguf\":\"sha256:$sum\"},\"stream\":false}"
  good "and it answers" sh -c "sudo -u aidirectio curl -sf -m 60 --unix-socket $socket http://localhost/api/generate -d '{\"model\":\"tiny\",\"prompt\":\"Once upon a time\",\"stream\":false,\"options\":{\"num_predict\":20}}' | tee /tmp/answer | grep -q '\"done\":true'"
  echo "        $(grep -o '"response":"[^"]*"' /tmp/answer | head -c 150)"
  bad "a question isn't in the logs" sh -c "sudo journalctl | grep -v COMMAND | grep -i 'once upon'"
elif [ "$part" = after-restart ]; then
  the_door
  closed_off
  good "the real model is still on the other drive" sh -c "echo '$(names)' | grep -q qwen3.5-4b"
  good "KoboldCpp answers after a restart" engine_answers koboldcpp
  # The drive is unplugged.
  sudo systemctl stop aidirectio-ollama; sudo umount "/mnt/My Drive"; sudo sed -i '/drive.img/d' /etc/fstab; sudo systemctl daemon-reload
  for _ in $(seq 6); do bad "without its drive Ollama doesn't answer" door /models; done
  sudo mount -o loop /drive.img "/mnt/My Drive"; sleep 10
  good "with it, it does" sh -c "echo '$(names)' | grep -q qwen3.5-4b"
  sudo systemctl stop aidirectio-ollama; sudo umount "/mnt/My Drive"
  good "goes back to the usual folder without it" sudo "$helper" use-default-folder
  good "which is empty" test "$(names)" = ""
  sudo mount -o loop /drive.img "/mnt/My Drive"
  good "finds the models again on the drive" sudo "$helper" use-folder "/mnt/My Drive"
  good "all of them" sh -c "echo '$(names)' | grep -q qwen3.5-4b"
  good "moves them back" sudo "$helper" use-default-folder
  good "and leaves nothing on the drive" test "$(ls -A "/mnt/My Drive")" = "lost+found"
  good "llama.cpp finds them there too" engine_answers llama-cpp
  good "removes llama.cpp" sudo "$helper" remove-llama-cpp
  bad "with all its files" sh -c "sudo find / -xdev -path /home -prune -o -name '*llama-cpp*' ! -path '/proc/*' -print | grep ."
  good "KoboldCpp still answers" engine_answers koboldcpp
  good "the gateway deletes one" door /models/qwen3.5-4b -X DELETE
  good "and it's gone" test "$(names)" != "" -a "$(names | grep -c qwen)" = 0
  good "moves the rest once more" sudo "$helper" use-folder "/mnt/My Drive"
  good "the model is still there" sh -c "sudo -u aidirectio curl -sf --unix-socket $socket http://localhost/api/tags | grep -q tiny"
  good "installs again over itself" sh -c "sudo head -c $size /dev/disk/by-id/virtio-archive | sudo $helper install-ollama"
  good "and still works" ask aidirectio /api/version
  good "removes the program" sudo "$helper" remove-ollama
  bad "nothing answers" ask aidirectio /api/version
  good "but keeps the models" sudo test -d "/mnt/My Drive/aidirectio-models/blobs"
  bad "and no socket files" sudo test -e /run/aidirectio
  good "removes everything" sudo "$helper" remove-ollama-and-models
  bad "no files are left" sh -c "sudo find / -xdev -path /home -prune -o -name '*aidirectio*' ! -path '/proc/*' ! -path '/tmp/*' ! -path '/var/tmp/*' ! -name '*.lock' -print | grep ."
  good "and nothing on the other drive" test "$(ls -A "/mnt/My Drive")" = "lost+found"
  bad "no users are left" grep aidirectio /etc/passwd /etc/group
fi

# Needs the internet: the package, and Tailscale's own page to sign in, which nobody opens here.
tailscale_works() {
  local names before; names=$(sudo cat /etc/resolv.conf)
  command -v pacman >/dev/null && sudo pacman -Sy >/dev/null 2>&1
  before=$(sudo find /etc /usr/share/keyrings -name '*tailscale*' 2>/dev/null)
  local start=$SECONDS
  good "installs Tailscale" sudo "$helper" install-tailscale
  echo "        in $((SECONDS - start)) seconds, version $(tailscale version | head -1)"
  good "new enough to be quantum-safe" sh -c "printf '1.106.5\n%s\n' \"\$(tailscale version | head -1)\" | sort -VC"
  good "it has a page to sign in" sh -c "tailscale status --json | grep -q '\"AuthURL\": \"https://login.tailscale.com/'"
  good "no other device may connect" test "$(tailscale get shields-up)" = true
  good "names are looked up as before" test "$(tailscale get accept-dns)$(sudo cat /etc/resolv.conf)" = "false$names"
  good "it keeps its log to itself" sh -c "sudo cat /proc/\$(systemctl show -P MainPID tailscaled)/environ | tr '\\0' '\\n' | grep -qx TS_NO_LOGS_NO_SUPPORT=true"
  good "it starts with the computer" systemctl is-enabled tailscaled
  good "asks for a page again" sudo "$helper" connect-tailscale
  good "removes it" sudo "$helper" remove-tailscale
  bad "the program is gone" command -v tailscale
  good "and everything we added" test "$(sudo find /etc /usr/share/keyrings /var/lib/tailscale /var/cache/tailscale -name '*tailscale*' 2>/dev/null)" = "$before"
}
[ "$part" = after-restart ] || [ "$part" = tailscale ] && tailscale_works

# A second device in the same private network knocks. Headscale stands in for Tailscale's server. It has no
# certificates, so the page is handed out without one here, inside Tailscale's own encryption.
network() {
  # It has just talked to the real server, and would insist on port 443 for a while.
  sudo tailscale logout >/dev/null 2>&1; sudo systemctl restart tailscaled
  sudo mkdir -p /srv/hs; echo "127.0.0.1 hs" | sudo tee -a /etc/hosts >/dev/null
  sudo tee /srv/hs/config.yaml >/dev/null <<'END'
server_url: http://hs:8080
listen_addr: 127.0.0.1:8080
metrics_listen_addr: 127.0.0.1:9090
grpc_listen_addr: 127.0.0.1:50443
unix_socket: /srv/hs/hs.sock
noise: {private_key_path: /srv/hs/noise.key}
prefixes: {v4: 100.64.0.0/10, v6: "fd7a:115c:a1e0::/48", allocation: sequential}
derp: {server: {enabled: true, region_id: 999, region_code: t, region_name: t, stun_listen_addr: "0.0.0.0:3478", private_key_path: /srv/hs/derp.key, automatically_add_embedded_derp_region: true}, urls: [], paths: [], auto_update_enabled: false}
database: {type: sqlite, sqlite: {path: /srv/hs/db.sqlite}}
dns: {magic_dns: false, override_local_dns: false, base_domain: t.example}
log: {level: warn}
END
  sudo install -m755 headscale /usr/local/bin/headscale
  sudo systemd-run -q --unit=hs headscale -c /srv/hs/config.yaml serve
  sudo systemd-run -q --unit=phone tailscaled --tun=userspace-networking --socks5-server=127.0.0.1:1055 --port=0 --statedir=/srv/phone --socket=/srv/phone.sock
  sleep 3; sudo headscale -c /srv/hs/config.yaml users create me >/tmp/user 2>&1
  join; join --socket=/srv/phone.sock
}
join() {
  local key; key=$(sudo headscale -c /srv/hs/config.yaml preauthkeys create --user 1 2>/dev/null | tail -1)
  sudo tailscale "$@" up --login-server=http://hs:8080 --auth-key="$key" --timeout=15s --reset --accept-dns=false --shields-up --hostname=first >>/tmp/join 2>&1
}
knock() { curl -s -m 4 --socks5 127.0.0.1:1055 -H "Host: home.t.example:443" "http://$(tailscale ip -4):$1$2" "${@:3}"; }
page() { for _ in 1 2 3; do knock 443 / | grep -q '<title>AIDirectio' && return; sleep 1; done; false; }
closed() { test "$(tailscale get shields-up)" = true && ! sudo nft list table inet aidirectio 2>/dev/null && test ! -e /run/aidirectio/phone.sock && test ! -e /etc/aidirectio && ! grep -q AIDirectio /etc/hosts; }
door_works() {
  command -v pacman >/dev/null && sudo pacman -Sy >/dev/null 2>&1
  good "installs Ollama" sh -c "sudo head -c $size /dev/disk/by-id/virtio-archive | sudo $helper install-ollama"
  good "installs Tailscale" sudo "$helper" install-tailscale
  bad "the door needs a network first" sudo "$helper" open-door home
  good "and stays closed" closed
  network
  good "the computer is in the network" sh -c "tailscale status --json | grep -q '\"BackendState\": \"Running\"'"
  [ $failed = 0 ] || { cat /tmp/user /tmp/join; tailscale status --json | head -20; sudo journalctl -u hs | tail -5; return; }
  bad "without certificates it doesn't open" sudo "$helper" open-door home
  good "and closes again" closed
  sudo mv /usr/bin/tailscale /usr/bin/tailscale.real
  printf '#!/bin/bash\nexec /usr/bin/tailscale.real "${@/--https=443/--http=443}"\n' | sudo tee /usr/bin/tailscale >/dev/null; sudo chmod 755 /usr/bin/tailscale
  sudo systemd-run -q --unit=other python3 -m http.server 9000 --directory /srv
  bad "a bad name is refused" sudo "$helper" open-door --ssh
  good "opens" sudo "$helper" open-door home
  good "the other device gets the page" page
  good "this computer can open it as well, to check it" sh -c "curl -s -m 4 -H 'Host: home.t.example:443' http://$(tailscale ip -4):443/ | grep -q '<title>AIDirectio'"
  good "and finds it by its name" sh -c "getent hosts home.t.example | grep -q \"^$(tailscale ip -4) \""
  good "but no answers before it's allowed" test "$(knock 443 /api/models -H 'x-aidirectio: 1' -o /dev/null -w '%{http_code}')" = 401
  good "nor the owner's side" test "$(knock 443 /devices -H 'x-aidirectio: 1' -o /dev/null -w '%{http_code}')" = 404
  good "another program runs on this computer" curl -sf -m 4 http://127.0.0.1:9000/
  bad "and the other device can't reach it" knock 9000 / -f
  bad "nor this computer's SSH" knock 22 / --http0.9 -o /dev/null
  for user in tester nobody aidirectio-ollama; do bad "$user can't use the device's door here" sudo -u $user curl -s -m 4 --unix-socket /run/aidirectio/phone.sock http://x/; done
  command -v firewall-cmd >/dev/null && sudo firewall-cmd --reload >/dev/null 2>&1
  bad "still closed after the firewall was loaded again" knock 9000 / -f
  sudo nft delete table inet aidirectio
  good "it's our rule that closes it" sh -c "command -v firewall-cmd >/dev/null || curl -sf -m 4 --socks5 127.0.0.1:1055 http://$(tailscale ip -4):9000/"
  sudo systemctl restart tailscaled; sleep 4
  bad "Tailscale brings the rule along when it starts" knock 9000 / -f
  good "and the page" page
  good "an update keeps the door open" sudo "$helper" update
  good "with its page" page
  good "allows a device" sh -c "curl -sf --unix-socket /run/aidirectio/gateway.sock -X POST http://x/pairing | grep -q secret"
  good "the gateway may write its list" curl -sf --unix-socket /run/aidirectio/gateway.sock -X PUT -H 'content-type: application/json' -d '{"engine":"ollama"}' http://x/devices/way
  bad "which only it can read" ls /var/lib/aidirectio/gateway
  good "the app can wait for questions about chats" sh -c "curl -s -m 2 -o /dev/null -w '%{http_code}' --unix-socket /run/aidirectio/gateway.sock http://x/desk | grep -q 200"
  good "other users can't" sh -c "! sudo -u nobody curl -s -m 2 --unix-socket /run/aidirectio/gateway.sock http://x/desk"
  good "closes" sudo "$helper" close-door
  good "all of it" closed
  bad "and the page is gone" knock 443 / -f
  good "opens again" sudo "$helper" open-door home
  sudo mv /usr/bin/tailscale.real /usr/bin/tailscale
  good "removing Ollama closes it too" sudo "$helper" remove-ollama
  good "for good" closed
  good "and forgets the devices" sudo test ! -e /var/lib/aidirectio/gateway
  sudo systemctl stop phone; good "removes Tailscale" sudo "$helper" remove-tailscale
  good "and everything we added" test -z "$(sudo find /etc -name '*aidirectio*' ! -name '*sudoers*')"
}
[ "$part" = door ] && door_works
if command -v ausearch >/dev/null || command -v getenforce >/dev/null; then
  bad "SELinux had no complaints" sh -c "sudo journalctl -b | grep -i 'avc:.*denied' | grep -iE 'ollama|aidirectio'"
fi
exit $failed
