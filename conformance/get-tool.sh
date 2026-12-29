#!/usr/bin/env bash
# get-tool.sh SHA256 URL ARCHIVE. The caller only unpacks a successful result.
# A release can refuse one request or stop mid-file. Retry just the download.
set -euo pipefail
curl -fsSL --retry 3 --retry-all-errors -o "$3" "$2"
printf '%s  %s\n' "$1" "$3" | sha256sum --check --quiet >&2
