#!/usr/bin/env bash
# kani.sh CRATE [ARGUMENTS OF KANI...]: proves what the harnesses in a crate say, for every input.
# Prints a line for each, as evidence.tsv has them: `refuted` for a wrong rule that is there to show
# that the proof can fail (`#[kani::should_panic]`). Kani itself is content when a `cover!` is never
# reached, so that a proof about no case at all passes. Here it fails, and so does one without any.
# It checks as many at once as there are processors, or as PROVE_JOBS says.
set -euo pipefail
cd "$(dirname "$0")/.."
all=$(mktemp)
out=$(mktemp)
trap 'rm -f "$all" "$out"' EXIT
crate=$1
shift

code=0
cargo kani -p "$crate" --output-format terse --jobs "${PROVE_JOBS:-$(nproc)}" "$@" > "$all" 2>&1 || code=$?
# What is checked at once is said at once, each line with its thread before it: here one follows the other.
{
  grep '^Thread [0-9]*: ' "$all" | LC_ALL=C sort -s -t : -k 1,1 | sed 's/^Thread [0-9]*: //' || true
  grep -v '^Thread [0-9]*: ' "$all" || true
} > "$out"
if [ "$code" != 0 ]; then
  cat "$out" >&2
  exit "$code"
fi
awk -v crate="$crate" '
  function end() {
    if (name == "") return
    if (!proved || all == "" || reached != all) {
      print name ": proved=" proved + 0 ", cases reached: " reached + 0 " of " all + 0 > "/dev/stderr"
      bad = 1
    } else print "kani\t" crate "::" name "\t" (refuted ? "refuted" : "proved")
    name = ""
  }
  /^Checking harness / { end(); name = $3; sub(/\.\.\.$/, "", name); proved = refuted = 0; reached = all = "" }
  /cover properties satisfied/ { reached = $2; all = $4 }
  /^VERIFICATION:- SUCCESSFUL/ { proved = 1; refuted = /panics as expected/; count++ }
  /^Complete - / { end(); total = $(NF - 1) }
  END {
    if (count == 0 || count != total) { print count + 0 " proofs of " total + 0 > "/dev/stderr"; bad = 1 }
    exit bad
  }' "$out"
