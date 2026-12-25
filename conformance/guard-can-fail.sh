#!/usr/bin/env bash
# guard-can-fail.sh: shows that each rule of guard.sh notices what it is there for, and leaves alone what is
# allowed. What `.semguard/planted/RULE/PATH` holds goes to the end of PATH in a copy of the project; each line
# that ends with `//~ RULE` has to be reported there by that rule, and nothing else may be.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git ls-files -z -- '*.rs' '*.toml' '*.spock' Cargo.lock .semguard conformance/guard.sh |
  xargs -0 cp --parents -t "$work"
mv "$work/.semguard/planted" "$work.planted"
trap 'rm -rf "$work" "$work.planted"' EXIT

(cd "$work.planted" && find . -type f | sort) | while read -r file; do
  path=${file#./*/}
  mkdir -p "$(dirname "$work/$path")"
  cat "$work.planted/$file" >> "$work/$path"
done
expected=$(cd "$work" && grep -rnoE '//~ [a-z/-]+$' --include='*.rs' --include='*.spock' . |
  sed -E 's#^\./([^:]+:[0-9]+)://~ #\1 #')
found=$( (cd "$work" && conformance/guard.sh || true) | sed -nE 's/^([^ ]+) +(error|warning)\[([a-z/-]+)\].*/\1 \3/p')
if ! diff <(sort <<< "$expected") <(sort <<< "$found"); then
  echo "$0: the rules do not notice what they should (< expected, > found)" >&2; exit 1
fi
for rule in .semguard/rules/*.dl; do
  rule=$(basename "$rule" .dl)
  grep -q " $rule\$" <<< "$expected" || { echo "$0: nothing is planted for $rule" >&2; exit 1; }
done
echo "guard-can-fail: $(wc -l <<< "$expected") planted, all noticed, and nothing else"
