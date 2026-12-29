#!/usr/bin/env bash
# Check each TLA+ model in a folder here with every configuration that has something to show. The
# one named after the model must hold, and each Original.cfg and Broken*.cfg must break (exit 12)
# a rule that its "Breaks" comment names and that the first one checks. Prints a line for each,
# as conformance/evidence.tsv has them. --list names the inputs without running
# the checker or producing a result that could count as evidence.
set -euo pipefail
cd "$(dirname "$0")"
list=false
if [ "$#" -ne 0 ]; then
  [ "$#" = 1 ] && [ "$1" = --list ] || { echo "usage: $0 [--list]" >&2; exit 2; }
  list=true
fi
out=$(mktemp)
trap 'rm -f "$out"' EXIT

fail() {
  cat "$out" >&2
  echo "$1" >&2
  exit 1
}

check() { # FOLDER MODEL
  local cfg code rule
  [ -f "$2.cfg" ] || fail "$1/$2.tla has no $2.cfg"
  if "$list"; then
    printf 'design\t%s/%s.cfg\n' "$1" "$2"
  else
    everystate -config "$2.cfg" "$2.tla" > "$out" || fail "$1/$2.cfg: exit $?, and every rule must hold"
    printf '%s\t%s\tok\n' "$1" "$2.cfg"
  fi
  for cfg in *.cfg; do
    case "$cfg" in
      "$2.cfg"|Recording.cfg|Chart.cfg) continue ;;
      Original.cfg|Broken*.cfg) ;;
      *) fail "$1/$cfg has no role in this model" ;;
    esac
    if "$list"; then
      printf 'control\t%s/%s\n' "$1" "$cfg"
      continue
    fi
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

for input in *.cfg *.tla; do
  [ ! -f "$input" ] || fail "$input needs a model folder"
done
for dir in */; do
  folder=${dir%/}
  pushd "$folder" > /dev/null
  models=(*.tla)
  if [ -f "${models[0]}" ]; then
    [ "${#models[@]}" = 1 ] || fail "$folder needs a separate folder for each model"
    check "$folder" "${models[0]%.tla}"
  else
    for cfg in *.cfg; do
      [ ! -f "$cfg" ] || fail "$folder/$cfg has no model"
    done
  fi
  popd > /dev/null
done
