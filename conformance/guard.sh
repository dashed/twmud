#!/usr/bin/env bash
# guard.sh [--baseline]: checks the rules about the shape of the server in `.semguard/rules`, with semguard.
# With --baseline it accepts what is there now, which is only right after places have gone.
set -euo pipefail
cd "$(dirname "$0")/.."
version=0.11.0
command -v semguard > /dev/null || {
  echo "$0: no semguard; \`cargo install --locked semguard --version $version\`" >&2; exit 2; }
# Another version may know other facts, and so find more or less.
[[ $(semguard --version) == "semguard $version" ]] || {
  echo "$0: this needs semguard $version, not $(semguard --version)" >&2; exit 2; }
if [[ ${1:-} == --baseline ]]; then semguard baseline; else semguard check --no-server; fi
