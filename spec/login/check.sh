#!/usr/bin/env bash
# Check the login model with each configuration that has something to show. Login.cfg must hold,
# and each of the others must break (exit 12) a rule that its "Breaks" comment names and that
# Login.cfg checks. Prints a line for each, as conformance/evidence.tsv has them.
set -euo pipefail
cd "$(dirname "$0")"
out=$(mktemp)
trap 'rm -f "$out"' EXIT

fail() {
  cat "$out" >&2
  echo "$1" >&2
  exit 1
}

everystate -config Login.cfg Login.tla > "$out" || fail "Login.cfg: exit $?, and every rule must hold"
printf 'login\tLogin.cfg\tok\n'
for cfg in Original.cfg Broken*.cfg; do
  code=0
  everystate -config "$cfg" Login.tla > "$out" || code=$?
  rule=$(sed -n 's/^Error: Invariant \(.*\) is violated\.$/\1/p' "$out")
  if [ "$code" != 12 ] || [ -z "$rule" ] || ! grep 'Breaks ' "$cfg" | grep -qw "$rule"; then
    fail "$cfg: exit $code, broke '${rule:-nothing}', which its Breaks comment does not name"
  fi
  grep -qx "  $rule" Login.cfg || fail "$cfg breaks $rule, which Login.cfg does not check"
  printf 'login\t%s\tinvariant(%s)\n' "$cfg" "$rule"
done
