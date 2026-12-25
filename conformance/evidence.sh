#!/usr/bin/env bash
# Run all that this machine can run of what CI runs, and on a Mac what only a Mac can, and check
# the logs against evidence.tsv. Prints the report for the commit that is checked out: see "Before
# a release" in the README.md at the top. The logs go to a new folder, or to the one given.
#     conformance/evidence.sh [LOGS [LINUX]]
# LINUX is the evidence of the run on Linux of the same commit, as `gh run download RUN --name evidence` leaves
# it. The report then also says whether that has shown what this machine cannot, such as the proofs.
#
# Nothing here stops at a failure: whatever failed or did not run is in the report, and the exit
# status is that of the program that makes it.
set -uo pipefail
cd "$(dirname "$0")/.."
logs=${1:-$(mktemp -d)}
conformance/start-logs.sh "$logs" || exit
echo "Logs: $logs" >&2

{ spock --version; everystate --version; } | awk '{ print "tool\t" $1 "\t" $2 }' > "$logs/tools.tsv"
conformance/log-models.sh "$logs/models.jsonl"
spec/check-charts.sh > "$logs/charts.tsv"
node --test --test-reporter=tap runner/tests/page.test.mjs > "$logs/page.test.mjs.tap"
cargo run -q -p conformance --locked --bin servers
conformance/log-tests.sh "$logs/workspace.txt" cargo test --workspace --tests --locked --no-fail-fast >&2
conformance/doc-tests.sh | tee "$logs/doc-tests.txt" >&2
# These build and run the real server through tw serve.
conformance/log-tests.sh "$logs/server.txt" \
  cargo test -p tw --locked --no-fail-fast --test play --test gmcp -- --ignored >&2

cargo run -q -p conformance --locked --bin evidence -- "$logs" ${2:+"$2"/*/}
