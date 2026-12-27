#!/usr/bin/env bash
# prove-lean.sh CRATE [PROOFS EVIDENCE]: lets Lean check what CRATE/proofs says of the Rust code in
# CRATE/src, for `rules` or `savefile`. Prints a line for each theorem of this crate that evidence.tsv
# lists for `lean`, and fails unless
#
# - the Rust code of this commit, translated again, is what is in Rules/ (or Savefile/);
# - slean accepts every file, by its exit code;
# - its checker accepts each finished file once more, those with a defect too;
# - every listed theorem is there, proves the claim of Claims/ that has its name, and rests on Lean's
#   three axioms and nothing else (Check.lean);
# - what Rules/FunsExternal.lean says of Rust's own functions is what they do, in small cases;
# - for each defect in Refuted/, the claim that evidence.tsv names, and that is proved of the code as it
#   is, is proved to be false of the Rust code with that defect, and the same proof is refused for the
#   code as it is.
#
# prove-lean-can-fail.sh shows that it notices when one of these does not hold. It needs charon and
# aeneas on the PATH, and
#     SLEAN           the bin folder of slean
#     LEAN_LIBRARIES  the folders with Aeneas and Mathlib, as their authors built them, with `:` between them
# lean-tools.sh gets all of it. PROVE_JOBS says how many of slean may run at a time (1): each may take 3 GB.
# PROVE_PART="2 3" does the second of three parts. The first has the proofs. Every defect belongs
# to one part. All the parts together say what one says alone.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
crate=${1:?rules or savefile}
Crate=${crate^}
proofs=$(cd "${2:-$crate/proofs}" && pwd)
evidence=$(realpath "${3:-conformance/evidence.tsv}")
: "${SLEAN:?}" "${LEAN_LIBRARIES:?}"
jobs=${PROVE_JOBS:-1}
read -r part parts <<< "${PROVE_PART:-1 1}"
((part >= 1 && part <= parts)) || { echo "$0: there is no part $part of $parts" >&2; exit 2; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

say() { echo "prove-lean: $*" >&2; }
fail() { say "$*"; exit 1; }

# What has to be there: name and outcome of each theorem.
listed() {
  awk -F'\t' -v crate="$crate::" '$2 == "proof" && $3 == "lean" && index($4, crate) == 1 { print $4 "\t" $5 }' "$evidence"
}
mapfile -t proved < <(listed | awk -F'\t' '$2 == "proved"')
declare -A refuting=()
while IFS=$'\t' read -r name outcome; do
  refuting[$name]=$name$'\t'$outcome
  of=${outcome#refuted(}
  grep -qxF "${of%)}"$'\tproved' <(printf '%s\n' "${proved[@]}") || fail "$name: $outcome, and nothing says that this is proved"
done < <(listed | awk -F'\t' '$2 != "proved"')
theorems_of() {
  # What only helps there is `private`.
  sed -nE 's/^namespace (.*)$/n \1/p; s/^theorem ([^ :]+).*$/t \1/p' "$proofs/Refuted/$1.lean" |
    awk '$1 == "n" { space = $2 } $1 == "t" { name = space "." $2; gsub(/\./, "::", name); print name }'
}
mapfile -t defects < <(cd "$proofs/Refuted" && find . -name '*.patch' | sed -E 's/^\.\/(.*)\.patch$/\1/' | LC_ALL=C sort)
diff <(printf '%s\n' "${!refuting[@]}" | LC_ALL=C sort) <(for name in "${defects[@]}"; do theorems_of "$name"; done | LC_ALL=C sort) >&2 ||
  fail "$evidence does not list what is in Refuted/"
# On two machines the proofs of rules cost the first about 200 s extra, as much as three
# defects. Give each defect to the part with least work so far. On a tie prefer the later part.
declare -a load=() ours=()
for ((i = 1; i <= parts; i++)); do load[i]=0; done
if [[ $crate == rules ]]; then load[1]=3; fi
for name in "${defects[@]}"; do
  least=$parts
  for ((i = parts - 1; i >= 1; i--)); do
    if ((load[i] < load[least])); then least=$i; fi
  done
  load[least]=$((load[least] + 1))
  if ((least == part)); then ours+=("$name"); fi
done
defects=("${ours[@]}")
[ "${#proved[@]}" -gt 0 ] || fail "$evidence lists no theorem"

# slean OUT COMMAND..: runs a command of slean, for which the files in OUT are there. It would else take
# Lean's own library from whatever `lean` is on the PATH.
slean() {
  local out=$1 command=$2
  shift 2
  LEAN_PATH="$out:$LEAN_LIBRARIES" LEAN_SYSROOT=$(dirname "$SLEAN") PATH="$SLEAN:$PATH" "$SLEAN/$command" "$@"
}

# finish_one FROM OUT FILE: FROM/FILE.lean becomes OUT/FILE.olean, with what is in OUT already.
# The limit is on steps and not on time, and stops only what would never end. It has to be said here:
# what Lean works out once for a `match` of 60 numbers does not look at `set_option` in the file.
finish_one() {
  mkdir -p "$(dirname "$2/$3")" &&
    (cd "$1" && slean "$2" lean -DmaxHeartbeats=4000000 -o "$2/$3.olean" "$3.lean") >&2 ||
    fail "slean does not accept $3"
}
# check_again OUT FILE: the kernel goes once more through what is in the finished file.
check_again() {
  slean "$1" leanchecker "${2//\//.}" >&2 || fail "the checker does not accept $2"
}
# imports FROM FILE: what the file imports from this folder.
imports() {
  sed -nE 's/^(public )?import ([A-Za-z.]+)$/\2/p' "$1/$2.lean" | tr . / |
    while read -r file; do [ ! -f "$1/$file.lean" ] || echo "$file"; done
}
# finish GOAL FROM OUT JOBS FILE..: these files and all that they import from FROM are `built`, or
# `checked` as well. `make` does side by side what need not wait for each other, JOBS at a time.
finish() {
  local goal=$1 from=$2 out=$3 jobs=$4 file import seen=' '
  shift 4
  mkdir -p "$out"
  {
    echo 'SHELL = /bin/bash'
    while [ $# -gt 0 ]; do
      file=$1
      shift
      [[ $seen != *" $file "* ]] || continue
      seen+="$file "
      echo "built: $out/$file.olean"
      for import in $(imports "$from" "$file"); do
        echo "$out/$file.olean: $out/$import.olean"
        set -- "$@" "$import"
      done
      printf '%s:\n\t@finish_one %s\n' "$out/$file.olean" "$from $out $file"
      printf 'checked: %s\n%s: %s\n\t@check_again %s\n' "$out/$file.checked" "$out/$file.checked" "$out/$file.olean" "$out $file"
    done
  } > "$out.make"
  make -s -O -f "$out.make" -j "$jobs" "$goal" >&2
}
export -f say fail slean finish_one check_again
export SLEAN LEAN_LIBRARIES

# side_by_side COMMAND WHAT..: COMMAND for each WHAT, `jobs` of them at a time. Fails if one fails, once
# all that were begun have ended. Not to be used before `||` or in an `if`: `set -e` would not hold in
# the commands.
side_by_side() {
  local command=$1 what bad=0 pids=()
  shift
  for what; do
    if [ "${#pids[@]}" -ge "$jobs" ]; then
      wait "${pids[0]}" || bad=1
      pids=("${pids[@]:1}")
    fi
    [ "$bad" = 0 ] || break
    "$command" "$what" &
    pids+=("$!")
  done
  for what in "${pids[@]}"; do wait "$what" || bad=1; done
  return "$bad"
}
files() { (cd "$1" && find "$2" -name '*.lean' | LC_ALL=C sort | sed 's/\.lean$//'); }
modules() { local IFS=,; local all="$*"; echo "${all//\//.}"; }
mapfile -t claims < <(files "$proofs" Claims)
mapfile -t proofs_ < <(files "$proofs" Proofs)

say "translating the Rust code"
conformance/translate.sh "$crate" "$work/translated"
for file in Types Funs FunsExternal_Template; do
  diff -u "$proofs/$Crate/$file.lean" "$work/translated/$Crate/$file.lean" >&2 ||
    fail "$Crate/$file.lean is not what the Rust code says now: run conformance/translate.sh $crate $crate/proofs"
done

# look OUT MODULES LINE..: a line for each theorem, with its name and its outcome.
look() {
  local out=$1
  shift
  slean "$out" lean --run "$root/conformance/Check.lean" "$@"
}
built=$work/built
: > "$work/lines"
external=()
if [ "$part" = 1 ]; then
  say "building with slean, and checking the finished files"
  SECONDS=0
  finish checked "$proofs" "$built" "$jobs" "${claims[@]}" "${proofs_[@]}"
  say "this took $SECONDS s"

  say "comparing what is said of Rust's own functions with Rust"
  slean "$built" lean --run "$proofs/External.lean" > "$work/external.lean.txt" ||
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

  look "$built" "$(modules "${proofs_[@]}")" "${proved[@]}" > "$work/lines" ||
    fail "not every listed theorem is proved"
else
  # Only what the wrong proofs need of the code as it is.
  mapfile -t needed < <(for name in "${defects[@]}"; do imports "$proofs" "Refuted/$name"; done)
  finish built "$proofs" "$built" "$jobs" "${needed[@]}"
fi

# Each defect still gets a fresh copy, translation and output directory.
translate_defect() {
  local name=$1 defect=$proofs/Refuted/$1.patch
  local began=$SECONDS
  mkdir -p "$work/$name/crate"
  cp -r "$crate/src" "$crate/Cargo.toml" "$work/$name/crate"
  [ ! -e "$crate/proofs/left-out" ] || { mkdir "$work/$name/crate/proofs"; cp "$crate/proofs/left-out" "$work/$name/crate/proofs"; }
  printf '\n[workspace]\n' >> "$work/$name/crate/Cargo.toml"
  patch -s -F0 -p1 -d "$work/$name/crate" < "$defect" >&2 || fail "$name.patch does not fit the Rust code"
  UNREAD=yes conformance/translate.sh "$work/$name/crate" "$work/$name/lean"
  say "translating $name took $((SECONDS - began)) s"
}

# refute NAME: check its own translation, then demand refusal for the unchanged code.
refute() {
  local name=$1 theorem lines=()
  local began=$SECONDS
  say "the Rust code with the defect $name"
  cp "$proofs/$Crate/FunsExternal.lean" "$work/$name/lean/$Crate"
  cp -r "$proofs/Claims" "$proofs/Proofs" "$proofs/Refuted" "$work/$name/lean"
  finish checked "$work/$name/lean" "$work/$name/out" 1 "Refuted/$name" ||
    fail "it is not proved that $name makes a claim false"
  # A theorem there says that a claim is false.
  while read -r theorem; do lines+=("${refuting[$theorem]}"); done < <(theorems_of "$name")
  look "$work/$name/out" "Refuted.$name" "${lines[@]}" > "$work/$name/lines" || fail "$name does not refute its claim"
  # The files are there, so what it is refused for is the proof.
  if (finish_one "$proofs" "$built" "Refuted/$name") 2> "$work/$name/refused"; then
    fail "$name is also refuted for the code as it is"
  fi
  grep -q "Refuted/$name.lean:.*error" "$work/$name/refused" || { cat "$work/$name/refused" >&2; fail "$name: refused for another reason"; }
  say "checking $name and its refusal took $((SECONDS - began)) s"
}

one_defect() {
  translate_defect "$1"
  refute "$1"
}

# In the rules crate, Aeneas took about a minute alongside other work
# and six seconds alone. Keep the same workers for the subsequent proofs.
if [[ $crate == rules ]] && ((jobs > 1 && ${#defects[@]} > 1)); then
  for name in "${defects[@]}"; do translate_defect "$name"; done
  side_by_side refute "${defects[@]}"
else
  side_by_side one_defect "${defects[@]}"
fi
for name in "${defects[@]}"; do cat "$work/$name/lines"; done >> "$work/lines"

# What was asked for, and nothing less.
wanted=$({
  [ "$part" != 1 ] || printf 'lean\t%s\n' "${proved[@]}"
  for name in "${defects[@]}"; do theorems_of "$name"; done | while read -r name; do printf 'lean\t%s\n' "${refuting[$name]}"; done
} | LC_ALL=C sort)
diff <(echo "$wanted") <(LC_ALL=C sort "$work/lines") >&2 || fail "what evidence.tsv lists is not what was shown"
cat "$work/lines"
[ "${#external[@]}" = 0 ] || printf 'lean\t%s\tok\n' "${external[@]}"
