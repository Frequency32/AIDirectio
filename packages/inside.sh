#!/bin/bash
# Runs inside the build container; see build.sh.
set -euo pipefail
export CARGO_TARGET_DIR=/target CARGO_HOME=/cargo HOME=/tmp/home VERSION
mkdir -p "$HOME"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' /src/Cargo.toml | head -1)
# The page is built in a copy, so nothing is written into the project. Both lock files have to fit.
mkdir -p /tmp/app && cd /src/app
tar --exclude=node_modules --exclude=dist --exclude=src-tauri -cf - . | tar -C /tmp/app -xf -
cd /tmp/app && npm ci --cache /cargo/npm --no-audit --no-fund && npm run build -- --outDir /tmp/dist
cd /src
export TAURI_CONFIG='{"build":{"frontendDist":"/tmp/dist"}}'
# No path of the computer that builds may end up in the programs.
export RUSTFLAGS="--remap-path-prefix=/src=aidirectio --remap-path-prefix=/cargo=cargo -C strip=symbols"
cargo build --release --locked -p aidirectio -p aidirectio-helper -p aidirectio-gateway --features tauri/custom-protocol

# The licences of everything inside.
cargo metadata --format-version 1 --locked --filter-platform x86_64-unknown-linux-gnu > /tmp/parts.json
python3 tools/notices.py desktop /tmp/parts.json /tmp/app/node_modules /tmp/THIRD-PARTY.txt

# Only a test may trust another key.
for one in aidirectio aidirectio-helper; do
  grep -qaF "${AIDIRECTIO_TEST_KEY:-a1e49f026b797cac3900997d5d1650f6d7f5a7c0057d73b3f1ab916faf5f18e6}" /target/release/$one || { echo "$one trusts another key." >&2; exit 1; }
done

export TREE=/tmp/tree
put() { install -D -m "$1" "$2" "$TREE/$3"; }
put 755 /target/release/aidirectio usr/bin/aidirectio
for one in helper switch gateway; do put 755 /target/release/aidirectio-$one usr/libexec/aidirectio/aidirectio-$one; done
put 644 packages/aidirectio.desktop usr/share/applications/aidirectio.desktop
put 644 packages/io.github.frequency32.aidirectio.policy usr/share/polkit-1/actions/io.github.frequency32.aidirectio.policy
icons=app/src-tauri/icons
put 644 $icons/32x32.png usr/share/icons/hicolor/32x32/apps/aidirectio.png
put 644 $icons/128x128.png usr/share/icons/hicolor/128x128/apps/aidirectio.png
put 644 $icons/128x128@2x.png usr/share/icons/hicolor/256x256/apps/aidirectio.png
put 644 LICENSE usr/share/licenses/aidirectio/LICENSE
put 644 /tmp/THIRD-PARTY.txt usr/share/licenses/aidirectio/THIRD-PARTY.txt
find $TREE -type d -exec chmod 755 {} +
rm -f /out/*

# Fedora
sed -e "/^GOODBYE$/{r packages/goodbye.sh" -e "d}" -e "/^HELLO$/{r packages/hello.sh" -e "d}" packages/aidirectio.spec > /tmp/aidirectio.spec
rpmbuild -bb --quiet --define "_topdir /tmp/rpm" --define "version $VERSION" --define "tree $TREE" \
  --define "_binary_payload w19.zstdio" /tmp/aidirectio.spec
cp /tmp/rpm/RPMS/x86_64/*.rpm /out/

# Arch. makepkg refuses to run as the admin.
mkdir -p /tmp/arch /var/lib/pacman && cp packages/PKGBUILD /tmp/arch/
{ echo "pre_remove() {"; grep -v '^#' packages/goodbye.sh; echo "}"; echo "post_upgrade() {"; grep -v '^#' packages/hello.sh; echo "}"; } > /tmp/arch/aidirectio.install
chown -R nobody /tmp/arch
(cd /tmp/arch && setpriv --reuid nobody --clear-groups env HOME=/tmp/arch CARCH=x86_64 PKGEXT=.pkg.tar.zst PACKAGER="Frequency32 <Frequency32@users.noreply.github.com>" makepkg --nodeps --noconfirm)
cp /tmp/arch/*.pkg.tar.zst /out/

# Debian and Ubuntu, which keep licences elsewhere.
mkdir -p $TREE/usr/share/doc/aidirectio $TREE/DEBIAN
mv $TREE/usr/share/licenses/aidirectio/LICENSE $TREE/usr/share/doc/aidirectio/copyright
mv $TREE/usr/share/licenses/aidirectio/THIRD-PARTY.txt $TREE/usr/share/doc/aidirectio/
rm -r $TREE/usr/share/licenses
cat > $TREE/DEBIAN/control <<END
Package: aidirectio
Version: $VERSION
Architecture: amd64
Maintainer: Frequency32 <Frequency32@users.noreply.github.com>
Installed-Size: $(du -sk $TREE/usr | cut -f1)
Section: utils
Priority: optional
Homepage: https://github.com/Frequency32/AIDirectio
Depends: libc6 (>= 2.36), libgcc-s1, libwebkit2gtk-4.1-0, libjavascriptcoregtk-4.1-0, libsoup-3.0-0, libgtk-3-0t64 | libgtk-3-0, libglib2.0-0t64 | libglib2.0-0, libdbus-1-3, iproute2, pkexec, polkitd, xdg-utils, systemd
Recommends: fonts-noto-cjk
Description: Private AI at home, reachable from anywhere
 Installs and runs local AI closed off from every network, chats with it
 encrypted on the disk, and lets only your own devices in.
END
{ echo "#!/bin/sh"; echo 'if [ "$1" = remove ]; then'; grep -v '^#' packages/goodbye.sh; echo fi; } > $TREE/DEBIAN/prerm
{ echo "#!/bin/sh"; echo 'if [ "$1" = configure ]; then'; grep -v '^#' packages/hello.sh; echo fi; } > $TREE/DEBIAN/postinst
chmod 755 $TREE/DEBIAN $TREE/DEBIAN/prerm $TREE/DEBIAN/postinst
dpkg-deb --root-owner-group --build $TREE /out/aidirectio_${VERSION}_amd64.deb
cd /out && sha256sum -- * > SHA256SUMS && ls -la
