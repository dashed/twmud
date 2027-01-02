#!/usr/bin/env bash
# prove-lean-can-fail.sh [PART PARTS]: all the cases, or one part of them for each of several machines.
# Shows that prove-lean.sh fails when it should, and for the reason that is meant, and so translate.sh.
# Each case is a copy of rules/proofs with the claim about positions alone, and one thing wrong, or for
# translate.sh a copy of rules/src. It needs what prove-lean.sh needs.
set -euo pipefail
cd "$(dirname "$0")/.."
# This harness assigns its own cases and keeps two proofs at most.
unset PROVE_JOBS PROVE_PART PROVE_MODE PROVE_CLEAN_BUNDLE PROVE_EXPORT_BUNDLE PROVE_SEED_BUNDLE UNREAD
part=${1:-1} parts=${2:-1}
((part >= 1 && part <= parts)) || { echo "$0: there is no part $part of $parts" >&2; exit 2; }
work=$(mktemp -d)
trap 'chmod -R u+w "$work" 2>/dev/null || true; rm -rf "$work"' EXIT

theorem=rules::position::updated_is_the_rule
refuted=rules::position::one_wrong_number_is_noticed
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

# Build one verified clean seed bundle for `rules` (Position only) so unchanged `Rules/Types` and
# `Rules/Funs` do not need to be re-elaborated 16 times across isolated negative test cases.
seed_started=$SECONDS
seed_bundle="$work/seed-bundle"
PROVE_MODE=slean-clean PROVE_JOBS=2 PROVE_EXPORT_BUNDLE="$seed_bundle" \
  conformance/prove-lean.sh rules "$work/right/proofs" "$work/right/evidence.tsv" \
  > "$work/seed.out" 2> "$work/seed.err" || {
    echo "prove-lean-can-fail: failed to build seed bundle:" >&2
    tail -n 30 "$work/seed.err" >&2
    exit 1
  }
echo "prove-lean-can-fail: seed bundle took $((SECONDS - seed_started)) s" >&2

# The exact reason for each refusal, checked with its context below.
declare -A why=(
  [right]=""
  [sorry]="$theorem: it rests on sorryAx"
  [timeout]="prove-lean: slean does not accept Proofs/Position"
  [axiom]="$theorem: it rests on rules.position.it_is_so"
  [unchecked]="prove-lean: the checker does not accept Proofs/Position"
  [other-statement]="$theorem: what it says is not a claim of Claims/"
  [condition]="$theorem: there is a condition in front of it"
  [another-claim]="$theorem: it is about rules.position.OneIsOne, and not about rules.position.UpdatedIsTheRule"
  [refutes-another-claim]="$refuted: it is about rules.position.OneIsTwo, and not about rules.position.UpdatedIsTheRule"
  [refutes-what-nobody-proves]="prove-lean: $refuted: refuted(rules::position::one_is_two), and nothing says that this is proved"
  [special-case]="rules::position::all_are_the_same: it is only about a special case"
  [refuted-with-a-condition]="$refuted: there is a condition in front of it"
  [stale]="prove-lean: Rules/Funs.lean is not what the Rust code says now: run conformance/translate.sh rules rules/proofs"
  [missing]="rules::position::it_was_here: there is no such theorem"
  [foreign]="prove-lean: Rules/FunsExternal.lean is not what Rust does"
  [harmless]="prove-lean: it is not proved that Position makes a claim false"
)

# stdout is the whole report on success and empty on failure. A compiler
# message alone cannot answer for either the checker or its caller.
accepted() {
  local case=$1 code=$2 log=$work/$1 want=1 steps phases=4 at reason=${why[$1]-}
  case $case in
    right)
      want=0 phases=6 steps=checked
      cmp -s "$log/out" <(printf 'lean\t%s\tproved\nlean\t%s\trefuted(%s)\nlean\tVec::remove\tok\n' \
        "$theorem" "$refuted" "$theorem") || return 1 ;;
    timeout) want=2 phases=2 steps="timeout reason proof" ;; # make reports a failed recipe
    unchecked) want=2 phases=2 steps="kernel declaration mismatch true expected type reason checker" ;;
    harmless) phases=6 steps="goals position truth false unchanged defect reason" ;;
    a-word-of-lean)
      phases=0 steps="reason translation"
      # Reads.lean reports an unexpected identifier without naming it.
      # Require the position of the planted name in this fresh translation.
      local file=$word/proofs/Rules/Funs.lean
      at=$(LC_ALL=C awk 'index($0, "(given : Std.U64)") {
        print NR ":" (index($0, "given : Std.U64") - 1)
      }' "$file") || return 1
      [[ $at =~ ^[0-9]+:[0-9]+$ ]] || return 1
      reason="$file:$at: error: unexpected identifier; expected '_' or forbidden token" ;;
    stale) phases=1 steps="old new reason" ;;
    foreign) steps="removed retained reason" ;;
    refutes-what-nobody-proves) phases=0 steps=reason ;;
    refutes-another-claim|refuted-with-a-condition) phases=6 steps="reason refutation" ;;
    *) steps="reason claim" ;;
  esac
  [ "$code" = "$want" ] && [ -f "$log/out" ] || return 1
  [ "$want" = 0 ] || [ ! -s "$log/out" ] || return 1
  tail -c 1 "$log/err" | cmp -s - <(echo) || return 1
  # Require each phase in order, then the expected diagnostics once each.
  # Linter advice and the bodies of diffs are expected, other errors are not.
  LC_ALL=C awk -v phases="$phases" -v steps="$steps" -v why="$reason" -f - "$log/err" <<'AWK'
function phase(n) { if (++done != n) bad = 1 }
function see(word) {
  if (done + 0 != phases) bad = 1
  seen = seen sep word
  sep = " "
  last = NR
}
$0 == why && why != "" { see("reason"); next }
$0 == "prove-lean: not every listed theorem is proved" { see("claim"); next }
$0 == "prove-lean: Position does not refute its claim" { see("refutation"); next }
/^prove-lean: checking Position and its refusal took [0-9]+ s$/ { see("checked"); next }
$0 == "prove-lean: translating the Rust code" { phase(1); next }
$0 == "prove-lean: building with slean, and checking the finished files" { phase(2); next }
/^prove-lean: this took [0-9]+ s$/ { phase(3); next }
$0 == "prove-lean: comparing what is said of Rust's own functions with Rust" { phase(4); next }
/^prove-lean: translating Position took [0-9]+ s$/ { phase(5); next }
$0 == "prove-lean: the Rust code with the defect Position" { phase(6); next }
/^Proofs\/Position[.]lean:[0-9]+:[0-9]+: error: [(]deterministic[)] timeout at `[^`]+`, maximum number of heartbeats [(]5[)] has been reached$/ { see("timeout"); next }
/^Refuted\/Position[.]lean:[0-9]+:[0-9]+: error: unsolved goals$/ { see("goals"); next }
$0 == "claim : UpdatedIsTheRule" { see("position"); next }
$0 == "this : True" { see("truth"); next }
$0 == "⊢ False" { see("false"); next }
$0 == "prove-lean: slean does not accept Refuted/Position" { see("unchanged"); next }
/^make: [*][*][*] \[.+\/Proofs\/Position[.]olean\] Error 1$/ { see("proof"); next }
/^make: [*][*][*] \[.+\/Proofs\/Position[.]checked\] Error 1$/ { see("checker"); next }
/^make: [*][*][*] \[.+\/Refuted\/Position[.]olean\] Error 1$/ { see("defect"); next }
$0 == "leanchecker found a problem in Proofs.Position" { see("kernel"); next }
$0 == "uncaught exception: while replaying declaration 'rules.position.updated_is_the_rule':" { see("declaration"); next }
$0 == "(kernel) declaration type mismatch, 'rules.position.updated_is_the_rule' has type" { see("mismatch"); next }
$0 == "  True" { see("true"); next }
$0 == "but it is expected to have type" { see("expected"); next }
$0 == "  rules.position.UpdatedIsTheRule" { see("type"); next }
$0 == "translate: Lean cannot read this. If it stops at a name, give that another one in the Rust code" { see("translation"); next }
$0 == "< Vec::remove 7 6: 6 of [0, 1, 2, 3, 4, 5]" { see("removed"); next }
$0 == "> Vec::remove 7 6: 6 of [0, 1, 2, 3, 4, 5, 6]" { see("retained"); next }
/^- .*\(-12\)#i32/ { see("old"); next }
/^\+ .*\(-11\)#i32/ { see("new"); next }
/^(rules::|prove-lean:|translate:|make:)/ { bad = 1 }
tolower($0) ~ /(^|[^a-z])(errors?|fatal|exception|panic(ked)?|killed|abort(ed)?|crash(ed)?|timeout|segmentation fault|signal|failed|failure)([^a-z]|$)/ { bad = 1 }
END { exit (bad || seen != steps || last != NR) }
AWK
}

try() {
  local case=$1 code=0 started=$SECONDS
  PROVE_SEED_BUNDLE="$seed_bundle" \
    conformance/prove-lean.sh rules "$work/$case/proofs" "$work/$case/evidence.tsv" \
    > "$work/$case/out" 2> "$work/$case/err" || code=$?
  echo "prove-lean-can-fail: $case took $((SECONDS - started)) s" >&2
  if accepted "$case" "$code"; then return; fi
  echo "$case: exit code $code, and not because \"${why[$case]}\":" >&2
  tail -n 30 "$work/$case/err" "$work/$case/out" >&2
  return 1
}

# Verify a refusal case directly by exit code, empty stdout, and exact error line.
try_guard() {
  local name=$1 expected=$2 code=0
  shift 2
  mkdir -p "$work/$name"
  "$@" > "$work/$name/out" 2> "$work/$name/err" || code=$?
  if [ "$code" = 1 ] && [ ! -s "$work/$name/out" ] && grep -Fxq "$expected" "$work/$name/err"; then
    echo "prove-lean.sh	$name	ok"
  else
    echo "$name: exit code $code, expected \"$expected\":" >&2
    cat "$work/$name/err" "$work/$name/out" >&2
    bad=1
  fi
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
  word=$work/a-word-of-lean
  status=0
  conformance/translate.sh "$word" "$word/proofs" > "$word/out" 2> "$word/err" || status=$?
  if accepted a-word-of-lean "$status"; then
    echo "translate.sh	a-word-of-lean	ok"
  else
    echo "translate.sh: exit code $status or unexpected diagnostic" >&2
    tail -n 30 "$word/err" "$word/out" >&2
    bad=1
  fi
  echo "prove-lean-can-fail: a-word-of-lean took $((SECONDS - started)) s" >&2

  # Run the real setup check twice on a tiny payload. A nested .sum is part
  # of the download. Only the receipt at the root is generated by setup.
  math=$work/mathlib
  mkdir -p "$math/Lib"
  echo data > "$math/Lib/Test.olean"
  echo nested > "$math/Lib/.sum"
  fixture_sum() { (cd "$math" && sha256sum ./Lib/.sum ./Lib/Test.olean | sha256sum | cut -d' ' -f1); }
  pin=$(fixture_sum)
  for attempt in first repeat; do
    bash conformance/lean-mathlib.sh "$math" "$pin"
    test "$(cat "$math/.sum")" = "$pin"
  done
  # A still-matching receipt cannot excuse a change to the downloaded files.
  echo changed > "$math/Lib/Test.olean"
  try_guard mathlib-contents "Mathlib's files are not the ones that are expected: $(fixture_sum)" \
    bash conformance/lean-mathlib.sh "$math" "$pin"
  test "$(cat "$math/.sum")" = "$pin"

  # Substituted checker: pointing SLEAN at another binary must fail the bundle compiler digest check.
  mkdir -p "$work/fake-slean"
  printf '#!/bin/sh\nexit 0\n' > "$work/fake-slean/lean"
  printf '#!/bin/sh\nexit 0\n' > "$work/fake-slean/leanchecker"
  chmod +x "$work/fake-slean/lean" "$work/fake-slean/leanchecker"
  try_guard substituted-checker "prove-lean: clean artifact verification failed: compiler digest mismatch" \
    env PROVE_MODE=refuted PROVE_CLEAN_BUNDLE="$seed_bundle" SLEAN="$work/fake-slean" \
      conformance/prove-lean.sh rules "$work/right/proofs" "$work/right/evidence.tsv"

  # Tampered shared clean artifact: modifying a `.olean` byte or manifest binding must fail verification.
  cp -a "$seed_bundle" "$work/tampered-bundle"
  printf 'X' >> "$work/tampered-bundle/built/Rules/Types.olean"
  try_guard tampered-artifact "prove-lean: clean artifact verification failed: built file digest mismatch" \
    env PROVE_MODE=refuted PROVE_CLEAN_BUNDLE="$work/tampered-bundle" \
      conformance/prove-lean.sh rules "$work/right/proofs" "$work/right/evidence.tsv"

  # Missing shared clean artifact: pointing PROVE_CLEAN_BUNDLE at a missing path must fail immediately.
  try_guard missing-artifact "prove-lean: clean artifact is missing: $work/no-such-bundle" \
    env PROVE_MODE=refuted PROVE_CLEAN_BUNDLE="$work/no-such-bundle" \
      conformance/prove-lean.sh rules "$work/right/proofs" "$work/right/evidence.tsv"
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
