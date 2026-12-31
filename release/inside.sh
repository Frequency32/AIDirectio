#!/bin/bash
# The parts of keys.sh and sign.sh that touch a key. Runs in a container without a network. The passphrase arrives on
# standard input, so that no list of running programs shows it.
set -euo pipefail
umask 077
IFS= read -r passphrase
export GNUPGHOME=/dev/shm/gpg HOME=/dev/shm/home P=$passphrase
mkdir -p "$GNUPGHOME" "$HOME"
signer() { java --enable-native-access=ALL-UNNAMED -jar /opt/android/build-tools/37.0.0/lib/apksigner.jar "$@"; }
pgp() { gpg --batch --yes --quiet --no-tty --pinentry-mode loopback --passphrase-fd 3 "$@" 3< <(printf '%s\n' "$passphrase"); }
# The same for what arrives on standard input.
pgp_in() { cat > /dev/shm/in; pgp "$@" /dev/shm/in; rm /dev/shm/in; }
android() { keytool "$1" -keystore /keys/android.p12 -storetype PKCS12 -alias aidirectio -storepass:env P "${@:2}"; }
certificate() { android -exportcert 2>/dev/null | sha256sum | cut -d' ' -f1; }
fingerprint() { gpg --batch --with-colons "$@" 2>/dev/null | sed -n 's/^fpr:*\([0-9A-F]*\):$/\1/p' | head -1; }
# GnuPG locks an exported key only with an old, quick method, so the file is locked once more. Many rounds make
# guessing the passphrase slow, should a stick get lost.
slow=(--s2k-cipher-algo AES256 --s2k-digest-algo SHA512 --s2k-mode 3 --s2k-count 65011712)

open_linux() {
  pgp --decrypt /keys/linux.key | pgp_in --import
  key=$(fingerprint --list-secret-keys)
  [ -n "$key" ] && [ "$key" = "$(fingerprint --show-keys /public/linux.asc)" ]
  # Only a signature proves that the passphrase fits.
  echo test | pgp --local-user "$key" --detach-sign -o /dev/null
}

case "$PART" in
  make-linux)
    pgp --quick-generate-key "AIDirectio Releases" ed25519 sign never
    key=$(fingerprint --list-secret-keys)
    pgp --export-secret-keys "$key" | pgp_in "${slow[@]}" --armor --symmetric --output /keys/linux.key
    cp "$GNUPGHOME/openpgp-revocs.d/$key.rev" /keys/linux-revoke.asc
    gpg --batch --armor --export "$key" > /public/linux.asc ;;
  make-android)
    keytool -genkeypair -keystore /keys/android.p12 -storetype PKCS12 -alias aidirectio -storepass:env P \
      -keyalg RSA -keysize 4096 -sigalg SHA256withRSA -validity 18250 -dname "CN=AIDirectio" \
      -J-Dkeystore.pkcs12.keyPbeIterationCount=1000000 -J-Dkeystore.pkcs12.certPbeIterationCount=1000000 -J-Dkeystore.pkcs12.macIterationCount=1000000 2>/dev/null
    certificate > /public/android.sha256 ;;
  check-linux) open_linux ;;
  check-android)
    [ "$(certificate)" = "$(cat /public/android.sha256)" ]
    android -certreq >/dev/null 2>&1 ;;
  sign-linux)
    open_linux
    cd /out
    # rpm starts gpg itself, so the passphrase is remembered for the life of this container.
    printf 'allow-preset-passphrase\nmax-cache-ttl 600\n' > "$GNUPGHOME/gpg-agent.conf"; gpgconf --kill gpg-agent; gpg-agent --daemon >/dev/null 2>&1
    grip=$(gpg --batch --with-colons --with-keygrip --list-secret-keys | sed -n 's/^grp:*\([0-9A-F]*\):$/\1/p' | head -1)
    printf '%s' "$passphrase" | "$(gpgconf --list-dirs libexecdir)/gpg-preset-passphrase" --preset "$grip"
    # It wants to know the screen for asking, but nothing is asked here.
    export GPG_TTY=/dev/null
    [ -z "$(ls ./*.rpm 2>/dev/null)" ] || rpmsign --define "_gpg_name $key" --define "_gpg_digest_algo sha512" --define "__gpg /usr/bin/gpg" --addsign ./*.rpm >/dev/null
    shopt -s nullglob; for one in *.pkg.tar.zst; do pgp --local-user "$key" --detach-sign -o "$one.sig" "$one"; done
    sha256sum -- * > /dev/shm/sums; mv /dev/shm/sums SHA256SUMS
    pgp --local-user "$key" --armor --detach-sign -o SHA256SUMS.asc SHA256SUMS
    # The same for the apps, which read only this one form.
    pgp --local-user "$key" --digest-algo SHA512 --detach-sign -o SHA256SUMS.sig SHA256SUMS
    chmod 644 ./* ;;
  sign-android)
    [ "$(certificate)" = "$(cat /public/android.sha256)" ]
    cd /out
    for app in *.apk; do
      # Versions for the virtual phone trust a stand-in for Tailscale's server.
      # No pipe into grep: it stops early, which would look like "not found".
      inside=$(unzip -l "$app")
      [[ "$inside" == *lib/arm64-v8a/* ]] || { echo "$app isn't for phones." >&2; exit 1; }
      if [[ "$inside" == *lib/x86_64/* ]]; then echo "$app is a test version. Build it again with android/build.sh." >&2; exit 1; fi
      signer sign --ks /keys/android.p12 --ks-type PKCS12 --ks-key-alias aidirectio --ks-pass env:P \
        --v1-signing-enabled false --v2-signing-enabled true --v3-signing-enabled true --v4-signing-enabled false "$app"
      made=$(signer verify --min-sdk-version 30 --print-certs "$app")
      [[ "$made" == *"SHA-256 digest: $(cat /public/android.sha256)"* ]]
    done
    chmod 644 ./*.apk ;;
esac
