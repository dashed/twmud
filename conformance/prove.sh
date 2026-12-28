#!/usr/bin/env bash
# prove.sh [PROOF]: proves what the harnesses in `mod proofs` say of the Rust code, for every input, with Kani:
#     cargo install --locked kani-verifier --version 0.69.0 && cargo kani setup
# The proof of signed division in monster programs also needs z3 on PATH.
# With the name of one, as evidence.tsv has it (`game::pulse::proofs::an_hour_is_300_pulses`), only that one.
# With --part 1 or --part 2, share the work as in CI. These two commands also need jq.
# Prints a line for each, as evidence.tsv has them: see kani.sh.
set -euo pipefail
cd "$(dirname "$0")"

if [[ ${1:-} == --part ]]; then
  case "$*" in
    '--part 1') other=savefile ;;
    '--part 2') other=rules ;;
    *) echo 'expected --part 1 or --part 2' >&2; exit 2 ;;
  esac

  # Take turns in name order. Ask Kani itself about game, so even a new
  # harness missing from evidence.tsv runs and appears in the logs.
  dir=$(mktemp -d)
  trap 'rm -rf "$dir"' EXIT
  (cd ../game && cargo kani list --format json --output "$dir") >&2
  jq -er '
    (.totals."standard-harnesses" + .totals."contract-harnesses") as $count |
    [."standard-harnesses"[][], ."contract-harnesses"[][]] | sort |
    if length != $count or (unique | length) != $count or $count < 2
    then error("incomplete or repeated game harnesses") else .[] end
  ' "$dir/kani-list.json" > "$dir/all"
  awk -v part="$2" '(NR - 1) % 2 + 1 == part' "$dir/all" > "$dir/wanted"
  args=()
  while read -r name; do args+=(--harness "$name"); done < "$dir/wanted"
  ./kani.sh game --exact "${args[@]}" | tee "$dir/checked"
  awk -F '\t' '$1 == "kani" { sub(/^game::/, "", $2); print $2 }' "$dir/checked" |
    LC_ALL=C sort | diff -u "$dir/wanted" -
  ./kani.sh "$other"
  exit
fi

crates=(rules savefile game)
[ $# = 0 ] || crates=("${1%%::*}")
for crate in "${crates[@]}"; do
  ./kani.sh "$crate" ${1:+--exact --harness "${1#*::}"}
done
