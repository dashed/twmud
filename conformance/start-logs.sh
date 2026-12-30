#!/usr/bin/env bash
# start-logs.sh FOLDER: makes a folder for the logs of what runs here, which says of which commit and on which
# system: `linux` or `macos`, as the column `on` of evidence.tsv has them.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p "$1"
git describe --always --dirty --abbrev=40 '--exclude=*' > "$1/commit"
case $(uname -s) in
  Linux) echo linux ;;
  Darwin) echo macos ;;
  *) echo "$0: what is $(uname -s)?" >&2; exit 1 ;;
esac > "$1/system"
rm -f "$1/properties.jsonl" "$1/properties.requests.jsonl" "$1/properties.complete"
