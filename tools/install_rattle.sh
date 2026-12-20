#!/bin/bash
# Installs a prebuilt Rattle compiler where Bazel looks for it, so you can skip the 5-hour bootstrap.
#
#   tools/install_rattle.sh path/to/rattle-x86_64-linux.gz   (or an uncompressed binary)
#
# The binary must be bootstrapped from the commit that third_party/rattle pins. Without one, run
# `(cd third_party/rattle/rattle && ./bootstrap.sh)` instead.
set -euo pipefail
cd "$(dirname "$0")/.."
[ $# -eq 1 ] || { echo "usage: $0 RATTLE_BINARY[.gz]" >&2; exit 2; }
[ -d third_party/rattle/rattle ] || git submodule update --init third_party/rattle
mkdir -p third_party/rattle/rattle/build
case "$1" in
  *.gz) gunzip -c "$1" > third_party/rattle/rattle/build/rattle ;;
  *) cp "$1" third_party/rattle/rattle/build/rattle ;;
esac
chmod +x third_party/rattle/rattle/build/rattle
sha256sum third_party/rattle/rattle/build/rattle
