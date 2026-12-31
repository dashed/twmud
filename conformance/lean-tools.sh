#!/usr/bin/env bash
# lean-tools.sh [--mode both|slean|official] DIR: gets what prove-lean.sh needs, for Linux on x86_64,
# and prints the lines that tell it where that is:
#     eval "$(conformance/lean-tools.sh DIR)"
#
# DIR/tools.tsv has the versions, as evidence.tsv lists them.
#
# Everything has its version and its checksum here. DIR/mathlib is the part of Mathlib that Aeneas
# uses, as Mathlib's own CI built it.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mode=both
if [[ ${1:-} == --mode ]]; then
  mode=${2:?both, slean or official}
  shift 2
fi
case "$mode" in
  both|slean|official) ;;
  *) echo "lean-tools: unknown mode '$mode' (expected both, slean or official)" >&2; exit 2 ;;
esac
mkdir -p "${1:?output directory}"
dir=$(cd "$1" && pwd)

LEAN=4.36.0
SLEAN=$LEAN-slean.1.12.0
AENEAS=nightly-2026.12.24-e70d34e
MATHLIB=fc4f59e577feb1a4956671bc04ac18aaaf8cd842
# Of the list that `sums` makes of DIR/mathlib: only files that were fetched.
MATHLIB_FILES=3d1cf4648244a2f90b683c94ac3ecae48542d453b87221bf1925f38e0f15ce69
# For Charon, as its release asks for it.
CHARON_RUST=nightly-2026-11-25

# get SHA256 URL FOLDER [TAR OPTION..]: unpacks an archive into a folder of its own.
get() {
  local sum=$1 url=$2 to=$3
  shift 3
  if [ -e "$to/.sum" ] && [ "$(cat "$to/.sum")" = "$sum" ]; then return; fi
  rm -rf "$to"
  mkdir -p "$to"
  "$here/get-tool.sh" "$sum" "$url" "$dir/archive"
  tar -xf "$dir/archive" -C "$to" "$@"
  rm "$dir/archive"
  echo "$sum" > "$to/.sum"
}

github=https://github.com
if [[ $mode == both || $mode == official ]]; then
  get 2b7ab1ed8b92d2e6abfaf41344823b510064dbc9c0260cac73eb496ab2dea6eb \
    "$github/leanprover/lean4/releases/download/v$LEAN/lean-$LEAN-linux.tar.zst" "$dir/lean" --strip-components=1
fi
# slean is also used to run Mathlib's `lake exe cache get` without building local `.olean` files.
get 60698f99702d2ebba7ce2a8226c4ba6bf0ea8030e72ef0187cee84e572a36c39 \
  "$github/vjeux/slean/releases/download/v$SLEAN/slean-$SLEAN-linux.tar.zst" "$dir/slean" --strip-components=1
get f23699501b10209661fd5f21882d1d51f474cb82cee581a7829e5e7ebeff2607 \
  "$github/AeneasVerif/aeneas/releases/download/$AENEAS/aeneas-linux-x86_64.tar.gz" "$dir/aeneas"
get e96b5bb40e6c67c583b37ff2fe82060a5ece987c1e6d842aab5e1c4585edf890 \
  "$github/AeneasVerif/aeneas/releases/download/$AENEAS/lean-build-aeneas-x86_64-unknown-linux-gnu.tar.gz" \
  "$dir/aeneas-lean"

sums() { (cd "$dir/mathlib" && find . -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1); }

if ! [ -d "$dir/mathlib" ]; then
  # Mathlib's own tool gets what Mathlib's CI built. What slean builds for the tool itself is in files of
  # its own kind (.slean), so nothing that is built here is among those that are taken below.
  source=$dir/mathlib-source
  rm -rf "$source"
  git init -q "$source"
  git -C "$source" fetch -q --depth 1 "$github/leanprover-community/mathlib4" "$MATHLIB"
  git -C "$source" checkout -q FETCH_HEAD
  mapfile -t used < <(
    find "$dir/aeneas" -name '*.lean' -print0 | xargs -0 sed -nE 's/^(public )?(meta )?import (all )?((Mathlib|Batteries)\.[A-Za-z0-9_.]+).*$/\4/p' |
      sort -u)
  (cd "$source" && PATH="$dir/slean/bin:$PATH" MATHLIB_CACHE_DIR="$dir/mathlib-cache" lake exe cache get "${used[@]}") >&2
  mkdir "$dir/mathlib.part"
  for built in "$source"/.lake/build/lib/lean "$source"/.lake/packages/*/.lake/build/lib/lean; do
    [ -d "$built" ] || continue
    (cd "$built" && find . -type f \( -name '*.olean*' -o -name '*.ir*' \) ! -name '*.hash' ! -name '*.trace' -print0 |
      tar --null -T - -cf -) | tar -xf - -C "$dir/mathlib.part"
  done
  mv "$dir/mathlib.part" "$dir/mathlib"
  rm -rf "$source" "$dir/mathlib-cache"
fi
found=$(sums)
if [ "$found" != "$MATHLIB_FILES" ]; then
  echo "Mathlib's files are not the ones that are expected: $found" >&2
  exit 1
fi
echo "$found" > "$dir/mathlib/.sum"

rustup toolchain install "$CHARON_RUST" --profile minimal \
  --component rustc-dev,llvm-tools,rust-src,miri >&2

{
  if [[ $mode == both || $mode == official ]]; then
    printf 'tool\t%s\t%s\n' lean4 "$LEAN"
  fi
  printf 'tool\t%s\t%s\n' slean "$SLEAN" aeneas "$AENEAS"
} > "$dir/tools.tsv"

cat <<END
export SLEAN=$dir/slean/bin
export LEAN_LIBRARIES=$dir/aeneas-lean/lib/lean:$dir/mathlib
export PATH=$dir/aeneas:\$PATH
END
if [[ $mode == both || $mode == official ]]; then
  echo "export LEAN=$dir/lean/bin"
fi
