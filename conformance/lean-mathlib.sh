#!/usr/bin/env bash
# Check all the fetched files again, even if a previous setup left its receipt.
# Only the root .sum belongs to us. Keep the path and contents format of the pin.
set -euo pipefail
cd "${1:?Mathlib directory}"
expected=${2:?expected digest}
found=$(find . -type f ! -path './.sum' -print0 | LC_ALL=C sort -z |
  xargs -0 sha256sum | sha256sum | cut -d' ' -f1)
if [ "$found" != "$expected" ]; then
  echo "Mathlib's files are not the ones that are expected: $found" >&2
  exit 1
fi

# The proof runner reads this marker. Publish only a complete, verified digest.
receipt=$(mktemp ../mathlib-sum.XXXXXX)
trap 'rm -f "$receipt"' EXIT
echo "$found" > "$receipt"
mv -T "$receipt" .sum
