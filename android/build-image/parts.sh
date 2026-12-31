#!/bin/bash
# One fingerprint for each part of Google's tools: names, contents, rights and links of all its files. Left out is
# package.xml, which the installer writes itself.
set -euo pipefail
cd /opt/android
for part in build-tools/* ndk/* platforms/*; do
  sum=$(tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=gnu --exclude="$part/package.xml" -cf - "$part" | sha256sum)
  echo "${sum%% *}  $part"
done
