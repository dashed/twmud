#!/usr/bin/env bash
# guard-can-fail.sh: shows that each rule of guard.sh notices what it is there for, and leaves alone what is
# allowed. It plants one of each in a copy of the crates and compares what semguard reports.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git ls-files -z -- '*.rs' '*.toml' Cargo.lock .semguard conformance/guard.sh |
  xargs -0 cp --parents -t "$work"

cat >> "$work/game/src/lib.rs" <<'R'
pub fn planted_quiet() -> bool { std::env::var("X").is_ok() }
#[cfg(test)]
mod planted_allowed { fn f() { std::fs::read("x").unwrap(); } }
R
cat >> "$work/server/src/play.rs" <<'R'
pub fn planted_clock() -> std::time::Instant { std::time::Instant::now() }
pub fn planted_file() -> bool { std::fs::write("x", "y").is_ok() }
pub fn planted_unwrap(x: Option<u8>) -> u8 { x.unwrap() }
pub fn planted_expect(x: Option<u8>) -> u8 { x.expect("it is there") }
pub fn planted_panic() { panic!("no") }
pub fn planted_unreachable() { unreachable!() }
pub fn planted_assert(x: u8) { assert!(x > 1); }
pub fn planted_reason(x: Option<u8>) -> u8 {
    x.unwrap() // semguard: -nothing-stops-the-game -- planted, with a reason
}
R
echo 'pub mod planted_unused;' >> "$work/rules/src/lib.rs"
echo 'pub fn nobody_calls_this() -> u8 { 1 }' > "$work/rules/src/planted_unused.rs"

# Where each is, by the text of its line.
at() { echo "$1:$(grep -n -m1 -F "$2" "$work/$1" | cut -d: -f1) $3"; }
play=server/src/play.rs
expected=$(
  at game/src/lib.rs planted_quiet game-is-quiet
  at $play planted_clock one-clock
  at $play planted_file files-in-one-place
  for how in unwrap expect panic unreachable assert; do at $play "planted_$how" nothing-stops-the-game; done
  echo rules/src/planted_unused.rs:1 proved-is-used
)
found=$( (cd "$work" && conformance/guard.sh || true) | sed -nE 's/^([^ ]+) +error\[([a-z-]+)\].*/\1 \2/p')
if ! diff <(sort <<< "$expected") <(sort <<< "$found"); then
  echo "$0: the rules do not notice what they should (< expected, > found)" >&2; exit 1
fi
echo "guard-can-fail: $(wc -l <<< "$expected") planted, all noticed, and nothing else"
