#!/usr/bin/env bash
# guard-can-fail.sh [--cpp [PATCHED]]: shows that each rule of guard.sh, or of guard-cpp.sh, notices what it is
# there for, and leaves alone what is allowed. What `planted/RULE/PATH` beside the rules holds goes to the end
# of PATH in a copy of the project; each line that ends with `//~ RULE` has to be reported there by that rule,
# and nothing else may be.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ ${1:-} == --cpp ]]; then
  rules=.semguard/cpp
  if [[ $# == 1 ]]; then
    conformance/patched.sh "$work"
  else
    mkdir "$work/src"
    cp "$2"/*.[ch] "$2/Makefile" "$work/src"
  fi
  check() { conformance/guard-cpp.sh "$work/src"; }
else
  rules=.semguard
  git ls-files -z -- '*.rs' '*.toml' '*.spock' 'runner/web/*.js' 'runner/tests/*.mjs' \
      tsconfig.json Cargo.lock .semguard conformance/guard.sh |
    xargs -0 cp --parents -t "$work"
  rm -r "$work/.semguard/planted" "$work/.semguard/cpp"
  check() { "$work/conformance/guard.sh"; }
fi

(cd "$rules/planted" && find . -type f | sort) | while read -r file; do
  path=${file#./*/}
  mkdir -p "$(dirname "$work/$path")"
  cat "$rules/planted/$file" >> "$work/$path"
done
expected=$(cd "$work" && grep -rnoE '//~ [a-z/-]+$' --include='*.rs' --include='*.spock' --include='*.c' --include='*.js' . |
  sed -E 's#^\./([^:]+:[0-9]+)://~ #\1 #')
found=$( (check || true) | sed -nE 's/^([^ ]+) +(error|warning)\[([a-z/-]+)\].*/\1 \3/p')
if ! diff <(sort <<< "$expected") <(sort <<< "$found"); then
  echo "$0: the rules do not notice what they should (< expected, > found)" >&2; exit 1
fi
for rule in "$rules"/rules/*.dl; do
  rule=$(basename "$rule" .dl)
  grep -q " $rule\$" <<< "$expected" || { echo "$0: nothing is planted for $rule" >&2; exit 1; }
done
echo "guard-can-fail: $(wc -l <<< "$expected") planted, all noticed, and nothing else"
