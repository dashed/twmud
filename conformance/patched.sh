#!/usr/bin/env bash
# patched.sh DIR: DIR/src gets the sources that the C++ server is built from: `src/` with all of `compat/`.
set -euo pipefail
cd "$(dirname "$0")/.."
cp -r src "$1/src"
for patch in compat/*.patch; do
  patch -s -p1 --fuzz=0 -d "$1" < "$patch" || { echo "$0: does not apply: $patch" >&2; exit 2; }
done
