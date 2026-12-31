#!/bin/bash
# Builds the packages for Fedora, Debian/Ubuntu and Arch into target/packages. Needs only podman.
# release/sign.sh signs them. CPUS=n limits how many processors it uses.
# TEST_KEY and TEST_RELEASES build packages for tests that trust another key and ask another server for updates. They go
# to target/packages-test, and are built apart from the real ones.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
podman build -q -t aidirectio-packages packages >/dev/null
test=${TEST_KEY:+-test}
mkdir -p "target/packages$test"
# O: what the build writes beside the source, such as the list of permissions, is thrown away.
podman run --rm --security-opt label=disable --cpus "${CPUS:-$(nproc)}" -v "$PWD:/src:O" -v "$PWD/target/packages$test:/out" \
  ${test:+-e AIDIRECTIO_TEST_KEY="$TEST_KEY" -e AIDIRECTIO_TEST_RELEASES="$TEST_RELEASES"} -v "aidirectio-packages-target$test:/target" -v aidirectio-packages-cargo:/cargo aidirectio-packages bash /src/packages/inside.sh
