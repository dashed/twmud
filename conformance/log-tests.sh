#!/usr/bin/env bash
# log-tests.sh LOG COMMAND...: runs a command that runs `cargo test`, shows all that it says, and
# writes LOG for the evidence job: what the programs with the tests say to stdout, and before each
# of them its name.
#
# Cargo says these names on stderr, and so does each server what it has to say that a test has
# started. If both streams went into one file, a line of a server could end up in the middle of
# another one, "test login::logins_conform ... okSun Jun 15 15:06:40", and this test would count as
# one that did not run. So they are kept apart. Cargo runs one program after the other, and each
# begins with "running 3 tests", so their order says which name belongs to which. The examples in
# documentation can begin more than once for one name: doc-tests.sh says these names itself.
#
# Each property with generated inputs adds a line to properties.jsonl beside LOG: how many cases ran, and what
# came up in them (src/properties.rs).
set -euo pipefail
log=${1:?which log}
shift
PROPERTIES_LOG=$(realpath "$(dirname "$log")")/properties.jsonl
export PROPERTIES_LOG
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

code=0
{ "$@" 2>&1 >&3 3>&- | tee "$dir/err" >&2; } 3>&1 | tee "$dir/out" || code=$?

awk '
  { line = $0; gsub(/\033\[[0-9;]*m/, "", line) }
  FILENAME == ARGV[1] {
    if (line ~ /^ *Running .* \(.*\)$/ || line ~ /^ *Doc-tests /) names[++said] = line
    next
  }
  line ~ /^running [0-9]+ tests?$/ { print names[++began] }
  { print }
  END {
    if (began != said) {
      printf "log-tests: cargo named %d programs, and %d began\n", said, began > "/dev/stderr"
      exit 1
    }
  }' "$dir/err" "$dir/out" > "$log" || code=$((code ? code : 1))
exit "$code"
