#!/usr/bin/env bash
# Check each TLA+ model in a folder here with every configuration that has something to show. The
# one named after the model must hold, and each Original.cfg and Broken*.cfg must break (exit 12)
# a rule that its "Breaks" comment names and that the first one checks. Prints a line for each,
# as conformance/evidence.tsv has them.
set -euo pipefail
cd "$(dirname "$0")"
out=$(mktemp)
trap 'rm -f "$out"' EXIT

fail() {
  cat "$out" >&2
  echo "$1" >&2
  exit 1
}

check() { # FOLDER MODEL
  local cfg code rule
  everystate -config "$2.cfg" "$2.tla" > "$out" || fail "$1/$2.cfg: exit $?, and every rule must hold"
  printf '%s\t%s\tok\n' "$1" "$2.cfg"
  for cfg in Original.cfg Broken*.cfg; do
    [ -e "$cfg" ] || continue
    code=0
    everystate -config "$cfg" "$2.tla" > "$out" || code=$?
    rule=$(sed -n 's/^Error: Invariant \(.*\) is violated\.$/\1/p' "$out")
    if [ "$code" != 12 ] || [ -z "$rule" ] || ! grep 'Breaks ' "$cfg" | grep -qw "$rule"; then
      fail "$1/$cfg: exit $code, broke '${rule:-nothing}', which its Breaks comment does not name"
    fi
    grep -qx "  $rule" "$2.cfg" || fail "$1/$cfg breaks $rule, which $2.cfg does not check"
    printf '%s\t%s\tinvariant(%s)\n' "$1" "$cfg" "$rule"
  done
}

for model in */*.tla; do
  folder=$(dirname "$model")
  name=$(basename "$model" .tla)
  pushd "$folder" > /dev/null
  check "$folder" "$name"
  popd > /dev/null
done
