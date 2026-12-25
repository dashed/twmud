#!/usr/bin/env bash
# Run the examples in the documentation of the crates that have the game's rules. Those that say
# `compile_fail` must not compile, and for the reason that they name: they show that there is no
# way around whoever owns something.
#
# A stable rustdoc does not look at the reason, so that a typo would pass for a refusal. It does with
# RUSTC_BOOTSTRAP, and whether that still works is tried first, with an example that names another
# reason than it has.
set -euo pipefail
cd "$(dirname "$0")/.."
export RUSTC_BOOTSTRAP=1

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
printf '//! ```compile_fail,E0451\n//! let a_type: u8 = "that is wrong";\n//! ```\n' > "$dir/other.rs"
if (cd "$dir" && rustdoc --test other.rs) > "$dir/log" 2>&1 ||
  ! grep -q 'Some expected error codes were not found' "$dir/log"; then
  cat "$dir/log" >&2
  echo "rustdoc does not look for what reason an example is refused" >&2
  exit 1
fi

# The names are for the evidence job: cargo says them on stderr, where others speak as well.
code=0
for crate in game rules savefile; do
  echo "   Doc-tests $crate"
  cargo test --doc -p "$crate" --locked --no-fail-fast || code=$?
done
exit "$code"
