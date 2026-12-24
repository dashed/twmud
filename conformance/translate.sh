#!/usr/bin/env bash
# translate.sh CRATE OUT: the Rust code of a crate as Lean, in OUT/Rules, with Charon and Aeneas:
#     conformance/translate.sh rules rules/proofs
# Both are the prebuilt ones of the release in rules/proofs/README.md, and have to be on the PATH.
#
# Where in the Rust file something comes from is left out, so that a line more in a comment is no
# other translation. Nothing else is changed.
set -euo pipefail
crate=$(cd "$1" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

(cd "$crate" && CARGO_TARGET_DIR="$dir/target" \
  charon cargo --preset=aeneas --dest-file "$dir/rules.llbc") >&2
aeneas -backend lean -split-files -no-progress-bar -dest "$dir" -subdir Rules "$dir/rules.llbc" >&2

mkdir -p "$out/Rules"
for file in Types Funs FunsExternal_Template; do
  sed -E "s/^ *Source: '[^']*', lines [0-9:-]+//" "$dir/Rules/$file.lean" > "$out/Rules/$file.lean"
  if grep -n "^ *Source: " "$out/Rules/$file.lean" >&2; then
    echo "$file.lean says in another way where something comes from" >&2
    exit 1
  fi
done
