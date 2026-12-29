#!/usr/bin/env bash
# prove-lean-can-fail.sh [PART PARTS]: all the cases, or one part of them for each of several machines.
# Shows that prove-lean.sh fails when it should, and for the reason that is meant, and so translate.sh.
# Each case is a copy of rules/proofs with the claim about positions alone, and one thing wrong, or for
# translate.sh a copy of rules/src. It needs what prove-lean.sh needs.
set -euo pipefail
cd "$(dirname "$0")/.."
part=${1:-1} parts=${2:-1}
((part >= 1 && part <= parts)) || { echo "$0: there is no part $part of $parts" >&2; exit 2; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

theorem=rules::position::updated_is_the_rule
position=Proofs/Position.lean
statement='theorem updated_is_the_rule : UpdatedIsTheRule := by'
refutation='theorem one_wrong_number_is_noticed : ¬ UpdatedIsTheRule := by'

# new CASE: a copy that is right.
new() {
  mkdir -p "$work/$1"
  cp -r rules/proofs "$work/$1/proofs"
  find "$work/$1/proofs"/{Claims,Proofs,Refuted} -type f ! -name 'Position.*' -delete
  awk -F'\t' '$3 == "lean" && $4 ~ /^rules::position::/' conformance/evidence.tsv > "$work/$1/evidence.tsv"
}
# claim CASE DEFINITION: one more in Claims/Position.lean.
claim() { swap "$work/$1/proofs/Claims/Position.lean" "end rules.position" "$2
end rules.position"; }
# swap FILE OLD NEW: the first OLD becomes NEW, and it has to be there.
swap() {
  OLD=$2 NEW=$3 perl -0pi -e '$n = s/\Q$ENV{OLD}\E/$ENV{NEW}/; END { exit($n ? 0 : 1) }' "$1"
}

new right
new sorry
swap "$work/sorry/proofs/$position" "$statement" "$statement
  sorry
theorem another : UpdatedIsTheRule := by"
new timeout
swap "$work/timeout/proofs/$position" "$statement" "set_option maxHeartbeats 5 in
$statement"
new axiom
swap "$work/axiom/proofs/$position" "$statement" "axiom it_is_so : UpdatedIsTheRule
theorem updated_is_the_rule : UpdatedIsTheRule := it_is_so
theorem another : UpdatedIsTheRule := by"
# One that the kernel has not seen, and that only the checker can refuse.
new unchecked
swap "$work/unchecked/proofs/$position" "$statement" "open Lean Elab Command in
set_option debug.skipKernelTC true in
run_cmd liftCoreM <| addDecl <| .thmDecl ⟨
  ⟨\`rules.position.updated_is_the_rule, [], mkConst \`rules.position.UpdatedIsTheRule⟩,
  mkConst \`True.intro, [\`rules.position.updated_is_the_rule]⟩
theorem another : UpdatedIsTheRule := by"
new other-statement
swap "$work/other-statement/proofs/$position" "$statement" "theorem updated_is_the_rule : 1 + 1 = 2 := by simp
theorem another : UpdatedIsTheRule := by"
new condition
swap "$work/condition/proofs/$position" "$statement" "theorem updated_is_the_rule (never : False) : UpdatedIsTheRule := never.elim
theorem another : UpdatedIsTheRule := by"
# Claims that do hold, or do not, but not the ones that are meant.
new another-claim
claim another-claim "def OneIsOne : Prop := 1 = 1"
swap "$work/another-claim/proofs/$position" "$statement" "theorem updated_is_the_rule : OneIsOne := rfl
theorem another : UpdatedIsTheRule := by"
new refutes-another-claim
claim refutes-another-claim "def OneIsTwo : Prop := 1 = 2"
swap "$work/refutes-another-claim/proofs/Refuted/Position.lean" "$refutation" "theorem one_wrong_number_is_noticed : ¬ OneIsTwo := by unfold OneIsTwo; decide
private theorem another : ¬ UpdatedIsTheRule := by"
new refutes-what-nobody-proves
swap "$work/refutes-what-nobody-proves/evidence.tsv" "refuted($theorem)" "refuted(rules::position::one_is_two)"
new special-case
claim special-case "def AllAreTheSame (T : Type) : Prop := ∀ a b : T, a = b"
swap "$work/special-case/proofs/$position" "$statement" "theorem all_are_the_same : AllAreTheSame Unit := fun _ _ => rfl
$statement"
printf 'position\tproof\tlean\trules::position::all_are_the_same\tproved\tany\n' >> "$work/special-case/evidence.tsv"
new refuted-with-a-condition
swap "$work/refuted-with-a-condition/proofs/Refuted/Position.lean" "$refutation" "theorem one_wrong_number_is_noticed (never : False) : ¬ UpdatedIsTheRule := never.elim
private theorem another : ¬ UpdatedIsTheRule := by"
new stale
swap "$work/stale/proofs/Rules/Funs.lean" '(-11)#i32' '(-12)#i32'
new missing
printf 'position\tproof\tlean\trules::position::it_was_here\tproved\tlinux\n' >> "$work/missing/evidence.tsv"
new foreign
swap "$work/foreign/proofs/Rules/FunsExternal.lean" 'v.val.eraseIdx i.val)' 'v.val.eraseIdx (i.val + 1))'
new harmless
swap "$work/harmless/proofs/Refuted/Position.patch" '+            ..=-10 =>' '+            ..=-11 =>'
swap "$work/harmless/proofs/Refuted/Position.patch" '+            -9..=-6 =>' '+            -10..=-6 =>'

# What has to be the last line for each.
declare -A why=(
  [right]=""
  [sorry]="$theorem: it rests on sorryAx"
  [timeout]="prove-lean: slean does not accept Proofs/Position"
  [axiom]="$theorem: it rests on rules.position.it_is_so"
  [unchecked]="prove-lean: the checker does not accept Proofs/Position"
  [other-statement]="$theorem: what it says is not a claim of Claims/"
  [condition]="$theorem: there is a condition in front of it"
  [another-claim]="$theorem: it is about rules.position.OneIsOne, and not about rules.position.UpdatedIsTheRule"
  [refutes-another-claim]="rules::position::one_wrong_number_is_noticed: it is about rules.position.OneIsTwo, and not about rules.position.UpdatedIsTheRule"
  [refutes-what-nobody-proves]="one_wrong_number_is_noticed: refuted(rules::position::one_is_two), and nothing says that this is proved"
  [special-case]="rules::position::all_are_the_same: it is only about a special case"
  [refuted-with-a-condition]="rules::position::one_wrong_number_is_noticed: there is a condition in front of it"
  [stale]="prove-lean: Rules/Funs.lean is not what the Rust code says now"
  [missing]="rules::position::it_was_here: there is no such theorem"
  [foreign]="prove-lean: Rules/FunsExternal.lean is not what Rust does"
  [harmless]="prove-lean: it is not proved that Position makes a claim false"
)

try() {
  local case=$1 code=0 started=$SECONDS
  conformance/prove-lean.sh rules "$work/$case/proofs" "$work/$case/evidence.tsv" \
    > "$work/$case/out" 2> "$work/$case/err" || code=$?
  echo "prove-lean-can-fail: $case took $((SECONDS - started)) s" >&2
  if [ -z "${why[$case]}" ]; then
    [ "$code" = 0 ] && [ "$(wc -l < "$work/$case/out")" = 3 ] && return
  else
    [ "$code" != 0 ] && ! [ -s "$work/$case/out" ] && grep -qF -- "${why[$case]}" "$work/$case/err" && return
  fi
  echo "$case: exit code $code, and not because \"${why[$case]}\":" >&2
  tail -n 30 "$work/$case/err" "$work/$case/out" >&2
  return 1
}

bad=0
# What Rust may call `given`, Lean may not: said before anything is built.
if [ "$part" = 1 ]; then
  started=$SECONDS
  mkdir -p "$work/a-word-of-lean"
  cp -r rules/src rules/Cargo.toml "$work/a-word-of-lean"
  printf '\n[workspace]\n' >> "$work/a-word-of-lean/Cargo.toml"
  swap "$work/a-word-of-lean/src/life.rs" 'gain: u64, most: i32) -> i32 {' 'given: u64, most: i32) -> i32 {
    let gain = given;'
  if ! conformance/translate.sh "$work/a-word-of-lean" "$work/a-word-of-lean/proofs" 2> "$work/a-word-of-lean/err" &&
    grep -q 'Funs.lean:.*unexpected' "$work/a-word-of-lean/err"; then
    echo "translate.sh	a-word-of-lean	ok"
  else
    echo "translate.sh accepts a word of Lean, or fails for another reason:" >&2
    tail -n 30 "$work/a-word-of-lean/err" >&2
    bad=1
  fi
  echo "prove-lean-can-fail: a-word-of-lean took $((SECONDS - started)) s" >&2
fi
# Two at a time: each may take 3 GB.
if [ "$parts" = 2 ]; then
  # The first four go through the second translation. Pair those that stop at
  # the same stage, then give alternate pairs to the two machines. Part one
  # also tests the translator, so give it the two earliest refusals.
  for case in "${!why[@]}"; do
    case "$case" in
      harmless|refuted-with-a-condition|refutes-another-claim|right) stage=1 ;;
      refutes-what-nobody-proves|stale) stage=3 ;;
      timeout|unchecked) stage=4 ;;
      *) stage=2 ;;
    esac
    printf '%s %s\n' "$stage" "$case"
  done | LC_ALL=C sort | awk -v part="$part" 'int((NR-1)/2) % 2 == part-1 {print $2}' > "$work/cases"
else
  printf '%s\n' "${!why[@]}" | LC_ALL=C sort | awk -v part="$part" -v parts="$parts" 'NR % parts == part % parts' > "$work/cases"
fi
[ -s "$work/cases" ]
while mapfile -t -n 2 cases && [ "${#cases[@]}" -gt 0 ]; do
  pids=()
  for case in "${cases[@]}"; do try "$case" & pids+=("$!"); done
  for i in "${!cases[@]}"; do
    if wait "${pids[$i]}"; then echo "prove-lean.sh	${cases[$i]}	ok"; else bad=1; fi
  done
done < "$work/cases"
exit "$bad"
