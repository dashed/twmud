#!/usr/bin/env bash
# prove.sh [PROOF]: proves what the harnesses in `mod proofs` say of the Rust code, for every input, with Kani:
#     cargo install --locked kani-verifier --version 0.69.0 && cargo kani setup
# The proof of signed division in monster programs also needs z3 on PATH.
# With the name of one, as evidence.tsv has it (`game::pulse::proofs::an_hour_is_300_pulses`), only that one.
# Prints a line for each, as evidence.tsv has them: see kani.sh.
set -euo pipefail
cd "$(dirname "$0")"

crates=(rules savefile game)
[ $# = 0 ] || crates=("${1%%::*}")
for crate in "${crates[@]}"; do
  ./kani.sh "$crate" ${1:+--exact --harness "${1#*::}"}
done
