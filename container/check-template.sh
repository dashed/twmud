#!/bin/sh
# Check the build context and each selected image before extracting anything.
# Do not list old names, even on a failed check.
set -eu
[ -d lib ] && [ ! -L lib ] && [ -r lib ] && [ -x lib ] || exit 1
for path in lib/players.d lib/gods.d lib/trackchar.list*; do
    if [ -e "$path" ] || [ -L "$path" ]; then
        echo "the game template contains saved state" >&2
        exit 1
    fi
done
