#!/usr/bin/env bash
# log-models.sh FILE: checks every model in spec/, and writes the reports of spock to FILE, a line of JSON for
# each, and at the end how spock ended. A list of good reports is not the whole story: spock may have stopped
# after them, or have said that something else is wrong. The exit status is that of spock.
set -uo pipefail
cd "$(dirname "$0")/.."
spock check spec --no-cache --json > "$1"
ended=$?
echo "{\"ended\": $ended}" >> "$1"
exit "$ended"
