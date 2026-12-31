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
# Beside LOG, a request in properties.requests.jsonl before each property and a result in
# properties.jsonl afterwards (src/properties.rs).
#
# Whoever looks for one thing sets a variable for it, and the tests then do less than they are for, or something
# else, or write what they should compare. They pass, and that is no evidence, so it refuses to begin. The
# variables are in src/asked.rs, and the test `no_evidence_comes_of_a_short_cut` tries each of them here.
set -euo pipefail
log=${1:?which log}
shift
short_cuts='EPHYRA_.*|CONFORMANCE_SEED|COMPARE_CANDIDATE|GONE_SCENES|INVENTORY_UPDATE|PLAY_REPLAY|PROGRAM_CASES|REPLAY_SECONDS|SWEEP_COMMANDS|TIMELINE_RUNS|TIMELINE_SEED'
if found=$(compgen -e | grep -xE "$short_cuts"); then
  echo "log-tests: no evidence comes of tests with these set: ${found//$'\n'/ }" >&2
  exit 2
fi
logs=$(realpath "$(dirname "$log")")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
PROPERTIES_LOG=$(realpath "$dir")/properties.jsonl
OBSERVATIONS_LOG=$(realpath "$dir")/observations.tsv
export PROPERTIES_LOG OBSERVATIONS_LOG
: > "$dir/properties.started"
: > "$dir/properties.requests.jsonl"
: > "$PROPERTIES_LOG"
: > "$OBSERVATIONS_LOG"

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
# One invocation owns the suite log and both journals, including the
# separate board pass. A later command for the server has neither.
if ! grep -q '^ *Running tests/suite/main\.rs (' "$log"; then
  [[ ! -s "$dir/properties.started" ]] || { echo "log-tests: properties outside the suite" >&2; exit 1; }
  exit "$code"
fi
for name in properties.complete properties.requests.jsonl properties.jsonl observations.complete observations.tsv; do
  if [[ -e "$logs/$name" || -L "$logs/$name" ]]; then
    echo "log-tests: use a fresh folder for another suite" >&2
    exit 1
  fi
done
# Keep failed runs for diagnosis. Only a successful producer closes its logs.
cp "$dir/properties.requests.jsonl" "$PROPERTIES_LOG" "$OBSERVATIONS_LOG" "$logs/"
((code == 0)) || exit "$code"
calls=$(awk 'END { print NR }' "$dir/properties.started")
for file in "$dir/properties.requests.jsonl" "$PROPERTIES_LOG"; do
  if ! awk -v calls="$calls" 'END { exit (NR != calls) }' "$file"; then
    echo "log-tests: expected $calls property calls in each journal" >&2
    exit 1
  fi
done
sha=(sha256sum)
if [[ $(uname -s) == Darwin ]]; then sha=(shasum -a 256); fi
{
  cat "$logs/commit" "$logs/system"
  echo "$calls"
  for file in "$log" "$dir/properties.requests.jsonl" "$PROPERTIES_LOG"; do
    if [[ -s "$file" ]]; then
      "${sha[@]}" < "$file" | awk '{ print "sha256:" $1 }'
    else
      echo empty
    fi
  done
} > "$dir/properties.complete"
mv "$dir/properties.complete" "$logs/"
obs_count=$(awk 'NF { n++ } END { print n + 0 }' "$OBSERVATIONS_LOG")
{
  cat "$logs/commit" "$logs/system"
  echo "$obs_count"
  if [[ -s "$OBSERVATIONS_LOG" ]]; then
    "${sha[@]}" < "$OBSERVATIONS_LOG" | awk '{ print "sha256:" $1 }'
  else
    echo empty
  fi
} > "$dir/observations.complete"
mv "$dir/observations.complete" "$logs/"
