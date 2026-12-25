#!/usr/bin/env bash
# prove.sh [PROOF]: proves what the harnesses in `mod proofs` say of the Rust code, for every input, with Kani:
#     cargo install --locked kani-verifier --version 0.69.0 && cargo kani setup
# With the name of one, as evidence.tsv has it (`game::pulse::proofs::an_hour_is_300_pulses`), only that one.
# Prints a line for each, as evidence.tsv has them: `refuted` for a wrong rule that is there to show
# that the proof can fail (`#[kani::should_panic]`). Kani itself is content when a `cover!` is never
# reached, so that a proof about no case at all passes. Here it fails, and so does one without any.
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(mktemp)
trap 'rm -f "$out"' EXIT

crates=(rules savefile game)
[ $# = 0 ] || crates=("${1%%::*}")
for crate in "${crates[@]}"; do
  code=0
  cargo kani -p "$crate" --output-format terse ${1:+--exact --harness "${1#*::}"} > "$out" 2>&1 || code=$?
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
done
