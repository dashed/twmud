#!/usr/bin/env bash
# Run the additional comparison on immutable, already packaged binaries.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Darwin && $# == 2 ]] || { echo "expected PACKAGE NEW_FOLDER on macOS" >&2; exit 2; }
package=$(cd "$1/macos" && pwd -P)
[[ -x $package/tw && -x $package/server ]]
revision=$(git describe --always --dirty --abbrev=40 '--exclude=*')
[[ $revision =~ ^[0-9a-f]{40}$ ]]
mkdir -m 700 -- "$2"
out=$(cd "$2" && pwd -P)
ln -s "$package" "$out/macos"
REHEARSE_MACOS="$out" cargo test --locked -p conformance --test suite -- \
  --exact replay::host::the_recorded_command_reaches_both_saves

# Even a successful cargo exit with an empty filter cannot supply a receipt.
read -r tw server extra < "$out/observed"
[[ -z $extra && $tw =~ ^tw=sha256:[0-9a-f]{64}$ && $server =~ ^server=sha256:[0-9a-f]{64}$ ]]
pending=$out/incomplete
conformance/start-logs.sh "$pending"
[[ $(< "$pending/commit") == "$revision" && $(< "$pending/system") == macos ]]
for phase in launch recording; do
  printf 'rehearsal\tmacos/%s\t%s %s %s\n' "$phase" "$revision" "$tw" "$server"
done > "$pending/played.tsv"
mv "$pending" "$out/logs"
