#!/usr/bin/env bash
# guard-cpp.sh [--baseline] [PATCHED]: checks the rules about the C++ server in `.semguard/cpp`, on what is
# built: `src/` with all of `compat/`, as the compiler reads it. PATCHED is a folder that has these files
# already, such as `build/normal/stage`; without it they are made here. --baseline accepts what is there now,
# which is only right after places have gone. Needs g++ and make, and Linux, for the conditions that hold there.
set -euo pipefail
cd "$(dirname "$0")/.."
baseline=
if [[ ${1:-} == --baseline ]]; then baseline=1; shift; fi
[[ $(uname) == Linux ]] || { echo "$0: runs on Linux only" >&2; exit 2; }
version=0.11.0
[[ $(semguard --version 2> /dev/null) == "semguard $version" ]] || {
  echo "$0: this needs semguard $version; \`cargo install --locked semguard --version $version\`" >&2; exit 2; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if [[ $# == 0 ]]; then
  conformance/patched.sh "$work"
  set -- "$work/src"
fi
# semguard knows C++ by the names of its files, and reads neither macros nor conditions: expand.mk, own.awk.
mkdir -p "$work/read" "$work/project/src"
cp "$1"/*.[ch] "$1/Makefile" "$work/read"
make -s -C "$work/read" -f "$PWD/.semguard/cpp/expand.mk" -j"$(nproc)" expanded \
  SYS_CFLAGS='-O -pipe -std=gnu++98' SYMBOLS=
awk -v to="$work/project/src" -f .semguard/cpp/own.awk "$work"/read/*.i
cp .semguard/cpp/semguard.toml "$work/project"
cp -r .semguard/cpp "$work/project/.semguard"

cd "$work/project"
if [[ $baseline ]]; then
  semguard baseline
  cp .semguard/baseline.json "$OLDPWD/.semguard/cpp/baseline.json"
  exit
fi
# NAME.c.cpp is NAME.c, with the same lines.
status=0
semguard check --no-server > "$work/found" 2>&1 || status=$?
sed -E 's#^(src/[^ :]+)\.[ch]pp:#\1:#' "$work/found"
# What is gone leaves the list too, or it could come back.
if [[ $status == 0 ]] && grep -q ' gone: ' "$work/found"; then
  echo "$0: the list got shorter; keep it so with \`$0 --baseline\`" >&2; exit 1
fi
exit "$status"
