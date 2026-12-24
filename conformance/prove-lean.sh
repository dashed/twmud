#!/usr/bin/env bash
# prove-lean.sh CRATE [PROOFS EVIDENCE]: lets Lean check what CRATE/proofs says of the Rust code in
# CRATE/src, for `rules` or `savefile`. Prints a line for each theorem of this crate that evidence.tsv
# lists for `lean`, and fails unless
#
# - the Rust code of this commit, translated again, is what is in Rules/ (or Savefile/);
# - slean and the official Lean both accept every file, by their exit codes;
# - the official Lean's checker accepts each finished file once more;
# - every listed theorem is there, proves a claim of Claims/, and rests on Lean's three axioms and
#   nothing else (Check.lean);
# - what Rules/FunsExternal.lean says of Rust's own functions is what they do, in small cases;
# - for each defect in Refuted/, the claim is proved to be false of the Rust code with that defect,
#   and the same proof is refused for the code as it is.
#
# prove-lean-can-fail.sh shows that it notices when one of these does not hold. It needs charon and
# aeneas on the PATH, and
#     SLEAN, LEAN     the bin folders of slean and of the official Lean
#     LEAN_LIBRARIES  the folders with Aeneas and Mathlib, as Lean built them, with `:` between them
# lean-tools.sh gets all of it.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
crate=${1:?rules or savefile}
Crate=${crate^}
proofs=$(cd "${2:-$crate/proofs}" && pwd)
evidence=$(realpath "${3:-conformance/evidence.tsv}")
: "${SLEAN:?}" "${LEAN:?}" "${LEAN_LIBRARIES:?}"
# Of the official Lean's programs, for Linux on x86_64. Its version says nothing: slean gives the same.
OFFICIAL=3d4ef9db03c10ae3fb80786afca63c47cfe66b947453a03bc1a6b275d3ebdb01
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

say() { echo "prove-lean: $*" >&2; }
fail() { say "$*"; exit 1; }

# What has to be there: the names of the theorems with this outcome.
listed() {
  awk -F'\t' -v outcome="$1" -v crate="$crate::" \
    '$2 == "proof" && $3 == "lean" && $5 == outcome && index($4, crate) == 1 { print $4 }' "$evidence"
}
mapfile -t proved < <(listed proved)
mapfile -t refuted < <(listed refuted)
[ "${#proved[@]}" -gt 0 ] || fail "$evidence lists no theorem"
# (`*.so` comes in the order of the locale.)
sum=$(export LC_ALL=C && cd "$LEAN/.." && cat bin/lean bin/leanchecker lib/lean/*.so | sha256sum | cut -d' ' -f1)
[ "$sum" = "$OFFICIAL" ] || fail "$LEAN is not the official Lean that is wanted"

# use TOOLS COMMAND..: runs a command of these tools with their own library. They would else take that of
# whatever `lean` is on the PATH, so that the official checker could rest on slean's.
use() {
  local tools=$1 command=$2
  shift 2
  LEAN_SYSROOT=$(dirname "$tools") PATH="$tools:$PATH" "$tools/$command" "$@"
}

# build TOOLS FROM OUT FILE..: FROM/FILE.lean becomes OUT/FILE.olean, with what is in OUT already.
# The limit is on steps and not on time, and stops only what would never end. It has to be said here:
# what Lean works out once for a `match` of 60 numbers does not look at `set_option` in the file.
build() {
  local tools=$1 from=$2 out=$3 file
  shift 3
  for file; do
    mkdir -p "$(dirname "$out/$file")"
    (cd "$from" && LEAN_PATH="$out:$LEAN_LIBRARIES" use "$tools" lean -DmaxHeartbeats=4000000 \
      -o "$out/$file.olean" "$file.lean") >&2 ||
      return 1
  done
}
files() { (cd "$1" && find "$2" -name '*.lean' | LC_ALL=C sort | sed 's/\.lean$//'); }
modules() { local IFS=,; local all="$*"; echo "${all//\//.}"; }
# ordered FROM FILE..: these files and all that they import from this folder, each after what it imports.
declare -A seen=()
ordered() {
  local from=$1 file import
  shift
  for file; do
    [ -z "${seen[$file]:-}" ] || continue
    seen[$file]=1
    while read -r import; do
      [ ! -f "$from/$import.lean" ] || ordered "$from" "$import"
    done < <(sed -nE 's/^(public )?import ([A-Za-z.]+)$/\2/p' "$from/$file.lean" | tr . /)
    echo "$file"
  done
}

mapfile -t claims < <(files "$proofs" Claims)
mapfile -t proofs_ < <(files "$proofs" Proofs)
mapfile -t all < <(ordered "$proofs" "${claims[@]}" "${proofs_[@]}")

say "translating the Rust code"
conformance/translate.sh "$crate" "$work/translated"
for file in Types Funs FunsExternal_Template; do
  diff -u "$proofs/$Crate/$file.lean" "$work/translated/$Crate/$file.lean" >&2 ||
    fail "$Crate/$file.lean is not what the Rust code says now: run conformance/translate.sh $crate $crate/proofs"
done

for tools in "$SLEAN" "$LEAN"; do
  name=$([ "$tools" = "$LEAN" ] && echo lean || echo slean)
  say "building with $name: $("$tools/lean" --version)"
  SECONDS=0
  build "$tools" "$proofs" "$work/$name" "${all[@]}" || fail "$name does not accept the proofs"
  say "$name took $SECONDS s"
done

say "checking the finished files again"
for file in "${all[@]}"; do
  LEAN_PATH="$work/lean:$LEAN_LIBRARIES" use "$LEAN" leanchecker "${file//\//.}" >&2 ||
    fail "the checker does not accept $file"
done

say "comparing what is said of Rust's own functions with Rust"
LEAN_PATH="$work/lean:$LEAN_LIBRARIES" use "$LEAN" lean --run "$proofs/External.lean" > "$work/external.lean.txt" ||
  { cat "$work/external.lean.txt" >&2; fail "External.lean does not run"; }
rustc --edition 2024 -o "$work/external" "$proofs/external.rs" >&2
"$work/external" > "$work/external.rust.txt"
diff "$work/external.rust.txt" "$work/external.lean.txt" >&2 || fail "$Crate/FunsExternal.lean is not what Rust does"
# Each line begins with the function that it is about, as FunsExternal.lean calls it in the line before
# it, and none may be missing.
mapfile -t external < <(sed -nE 's/^\/-- `([^`]*)`.*$/\1/p' "$proofs/$Crate/FunsExternal.lean")
[ "${#external[@]}" = "$(grep -c '^def ' "$proofs/$Crate/FunsExternal.lean")" ] ||
  fail "$Crate/FunsExternal.lean does not say what each function is"
for function in "${external[@]}"; do
  [ "$(grep -c "^$function " "$work/external.rust.txt")" -ge 2 ] || fail "external.rs says too little of $function"
done

# look OUT OUTCOME MODULES NAME..: a line for each theorem, from the official Lean.
look() {
  local out=$1 outcome=$2 modules=$3
  shift 3
  LEAN_PATH="$out:$LEAN_LIBRARIES" use "$LEAN" lean --run "$root/conformance/Check.lean" "$outcome" "$modules" "$@"
}
look "$work/lean" proved "$(modules "${proofs_[@]}")" "${proved[@]}" > "$work/lines" ||
  fail "not every listed theorem is proved"

for defect in "$proofs"/Refuted/*.patch; do
  name=$(basename "$defect" .patch)
  say "the Rust code with the defect $name"
  mkdir -p "$work/$name/crate"
  cp -r "$crate/src" "$crate/Cargo.toml" "$work/$name/crate"
  [ ! -e "$crate/proofs/left-out" ] || { mkdir "$work/$name/crate/proofs"; cp "$crate/proofs/left-out" "$work/$name/crate/proofs"; }
  printf '\n[workspace]\n' >> "$work/$name/crate/Cargo.toml"
  patch -s -F0 -p1 -d "$work/$name/crate" < "$defect" >&2 || fail "$name.patch does not fit the Rust code"
  conformance/translate.sh "$work/$name/crate" "$work/$name/lean"
  cp "$proofs/$Crate/FunsExternal.lean" "$work/$name/lean/$Crate"
  cp -r "$proofs/Claims" "$proofs/Proofs" "$proofs/Refuted" "$work/$name/lean"
  mapfile -t needed < <(ordered "$work/$name/lean" "Refuted/$name")
  build "$LEAN" "$work/$name/lean" "$work/$name/out" "${needed[@]}" ||
    fail "it is not proved that $name makes a claim false"
  # A theorem there says that a claim is false; what only helps is `private`.
  mapfile -t names < <(sed -nE 's/^namespace (.*)$/n \1/p; s/^theorem ([^ :]+).*$/t \1/p' "$proofs/Refuted/$name.lean" |
    awk '$1 == "n" { space = $2 } $1 == "t" { name = space "." $2; gsub(/\./, "::", name); print name }')
  look "$work/$name/out" refuted "Refuted.$name" "${names[@]}" >> "$work/lines" || fail "$name refutes no claim"
  # The files are there, so what it is refused for is the proof.
  if build "$LEAN" "$proofs" "$work/lean" "Refuted/$name" 2> "$work/refused"; then
    fail "$name is also refuted for the code as it is"
  fi
  grep -q "Refuted/$name.lean:.*error" "$work/refused" || { cat "$work/refused" >&2; fail "$name: refused for another reason"; }
done

# What was asked for, and nothing less.
wanted=$({ printf 'lean\t%s\tproved\n' "${proved[@]}"; [ "${#refuted[@]}" = 0 ] || printf 'lean\t%s\trefuted\n' "${refuted[@]}"; } | LC_ALL=C sort)
diff <(echo "$wanted") <(LC_ALL=C sort "$work/lines") >&2 || fail "what evidence.tsv lists is not what was shown"
cat "$work/lines"
printf 'lean\t%s\tok\n' "${external[@]}"
