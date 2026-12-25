#!/usr/bin/env bash
# translate.sh CRATE OUT: the Rust code of a crate as Lean, in OUT/Rules for `rules`, with Charon and
# Aeneas:
#     conformance/translate.sh rules rules/proofs
# Both are the prebuilt ones of the release in rules/proofs/README.md, and have to be on the PATH.
#
# Last, Lean reads what was written, without proving anything (Reads.lean): what Rust may call `given`
# Lean may not, and Aeneas does not know all such words. That takes seconds, and SLEAN and
# LEAN_LIBRARIES as for prove-lean.sh. UNREAD=yes leaves it to the build of the same files.
#
# What stands in CRATE/proofs/left-out, as a line of Charon's names for each, is not translated.
# Nothing that is translated can use it, or this fails.
#
# Where in the Rust file something comes from is left out, so that a line more in a comment is no
# other translation. Nothing else is changed.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
crate=$(cd "$1" && pwd)
name=$(sed -nE '0,/^name = /s/^name = "(.*)"$/\1/p' "$crate/Cargo.toml")
Name=${name^}
left_out=()
if [ -e "$crate/proofs/left-out" ]; then
  while read -r one; do left_out+=(--exclude "$one"); done < <(grep -v '^#' "$crate/proofs/left-out")
fi
mkdir -p "$2"
out=$(cd "$2" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

(cd "$crate" && CARGO_TARGET_DIR="$dir/target" \
  charon cargo --preset=aeneas "${left_out[@]}" --dest-file "$dir/$name.llbc") >&2
aeneas -backend lean -split-files -no-progress-bar -dest "$dir" -subdir "$Name" "$dir/$name.llbc" >&2

mkdir -p "$out/$Name"
place="'[^']*', lines [0-9:-]+"
for file in Types Funs FunsExternal_Template; do
  sed -E "s/^ *Source: $place(; this code is generated from a macro invocation at: $place)?//" \
    "$dir/$Name/$file.lean" > "$out/$Name/$file.lean"
  if grep -nE "$place" "$out/$Name/$file.lean" >&2; then
    echo "$file.lean says in another way where something comes from" >&2
    exit 1
  fi
done
[ "${UNREAD:-no}" = no ] || exit 0
: "${SLEAN:?}" "${LEAN_LIBRARIES:?}"
LEAN_PATH=$LEAN_LIBRARIES LEAN_SYSROOT=$(dirname "$SLEAN") PATH="$SLEAN:$PATH" \
  "$SLEAN/lean" --run "$here/Reads.lean" "$out/$Name"/{Types,Funs,FunsExternal_Template}.lean >&2 || {
  echo "translate: Lean cannot read this. If it stops at a name, give that another one in the Rust code" >&2
  exit 1
}
