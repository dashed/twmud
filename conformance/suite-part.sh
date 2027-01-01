#!/usr/bin/env bash
# suite-part.sh PART PARTS: runs one part of the conformance suite, so that several machines can share
# it: 1 4, 2 4, 3 4 and 4 4 together run every test once. What a test is called decides which part has
# it, and no list has to be kept. The evidence job notices a part that is missing.
#
# The parts are runs of neighbours in the list, not every fourth test: those of one file mostly start
# the same programs, which are built when the first of them runs.
set -euo pipefail
cd "$(dirname "$0")/.."
part=${1:?which part} parts=${2:?of how many}
((part >= 1 && part <= parts)) || { echo "$0: there is no part $part of $parts" >&2; exit 2; }

suite=(cargo test -p conformance --locked --no-fail-fast --test suite --)
# Quiet, so that cargo names the program only once: when it runs.
listed=$(CARGO_TERM_QUIET=true "${suite[@]}" --list --format terse)
# Both groups check the same save recordings. Sort them together so
# one process can make those recordings once. Only the sort key changes.
mapfile -t tests < <(
  awk 'sub(/: test$/, "") {
    key = $0
    sub(/^save_trace::/, "install::server::", key)
    print key "\t" $0
  }' <<< "$listed" | LC_ALL=C sort | cut -f2-
)
all=${#tests[@]}
# A list that was not understood would leave tests out in silence.
[ "$all" -gt 0 ] && [ "$all" = "$(grep -c . <<< "$listed")" ] || { echo "suite-part: what is this list?" >&2; exit 1; }
# Many of the longer tests are at the end, especially the stories.
# On four machines start the list within the stories, sharing them
# between the first and last parts. Each name is still there once.
start_at_stories() {
  local LC_ALL=C first=0
  while ((first < all)) && [[ ${tests[first]} < stories::o ]]; do
    ((first += 1))
  done
  tests=("${tests[@]:first}" "${tests[@]:0:first}")
}
if ((parts == 4)); then start_at_stories; fi
from=$((all * (part - 1) / parts)) to=$((all * part / parts))
cargo run -q -p conformance --locked --bin servers
# Build the ordinary Rust server and launcher before tests run, so the first test
# that invokes `program::build` does not pay the non-`conformance` compile inside its minute budget.
cargo build -q -p server --bin server --locked
cargo build -q -p tw --bin tw --locked
echo "suite-part: tests $((from + 1)) to $to of $all"
# The C++ board walks restart a whole game many times. Run them on
# their own so competing builds do not push them past the minute limit.
# Keep the walks together, as one walk affects the choices in the next.
others=()
code=0
for name in "${tests[@]:from:to-from}"; do
  if [[ $name == boards::a_board_conforms_to_its_model_in_cpp ]]; then
    "${suite[@]}" --exact "$name" || code=$?
  else
    others+=("$name")
  fi
done
# Without a name, --exact would run the whole suite.
if ((${#others[@]})); then
  "${suite[@]}" --exact "${others[@]}" || code=$?
fi
exit "$code"
