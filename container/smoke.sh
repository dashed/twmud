#!/usr/bin/env bash
# Build the image and play on it, run as a cluster would run it: as a user without rights, on a
# file system that cannot be written, the web page joined to the game's network. The character
# must outlive the containers, also when they are killed in the middle of a save, and the image from
# before the port to Rust must be able to go on from there, and this one again. Needs docker; uses
# port 6602.
#
#   container/smoke.sh [IMAGE]             the image as it is published
#   container/smoke.sh --loaded IMAGE_ID   smoke-test an already-built immutable image ID without rebuilding
#   container/smoke.sh --restore IMAGE SERVER  local image and Rust binary on a fresh volume
#   RULES=rust container/smoke.sh IMAGE    one with other rules: cpp, rust or both
#   container/smoke.sh --rehearse REFERENCE TRIAL NEW_FOLDER   two local image IDs, no mounts over the code
set -euo pipefail
cd "$(dirname "$0")/.."
trial=
rehearsal=
loaded_only=
if [[ ${1:-} == --rehearse ]]; then
  [[ $# == 4 && -n $4 && -z ${RULES:-} ]] || { echo "expected --rehearse REFERENCE TRIAL NEW_FOLDER" >&2; exit 2; }
  [[ $2 =~ ^sha256:[0-9a-f]{64}$ && $3 =~ ^sha256:[0-9a-f]{64}$ && $2 != "$3" ]]
  docker image inspect "$2" "$3" >/dev/null
  image=$2
  trial=$3
  rehearsal=$4
  source container/rehearsal.sh
elif [[ ${1:-} == --loaded ]]; then
  [[ $# == 2 && -z ${RULES:-} && -z ${GAME:-} ]] || { echo "expected --loaded IMAGE_ID" >&2; exit 2; }
  [[ $2 =~ ^sha256:[0-9a-f]{64}$ ]]
  [[ $(docker image inspect --format '{{.Id}}' "$2") == "$2" ]]
  image=$2
  loaded_only=yes
elif [[ ${1:-} == --restore ]]; then
  [[ $# == 3 && -x $3 ]] || { echo "expected --restore IMAGE SERVER" >&2; exit 2; }
  trial=$(realpath "$3")
  image=$(docker image inspect --format '{{.Id}}' "$2")
else
  image=${1:-thieves-world:smoke}
fi
# The game of 5ba10a0, whose rules and saves are the reference of the port, and the first one whose
# page takes all that the proxy sends.
before=ghcr.io/dashed/thieves-world:0e456de3199b118d1144b96af70f31b2dc788488
port=6602
name=tw-smoke-$$
if [[ -n $trial ]]; then
  name=$(docker volume create)
fi

clean_up() {
  status=$?
  if [ "$status" != 0 ]; then
    docker logs "$name-game" 2>&1 | tail -30 || true
    docker logs "$name-web" 2>&1 | tail -30 || true
  fi
  docker rm -f "$name-game" "$name-web" >/dev/null 2>&1 || true
  docker volume rm "$name" >/dev/null 2>&1 || true
  rm -f "${seen:-}"
}
trap clean_up EXIT

if [[ -z $trial && -z $loaded_only ]]; then
  docker build --build-arg "REVISION=$(git rev-parse HEAD)" \
    ${GAME:+--build-arg "GAME=$GAME"} --build-arg "RULES=${RULES:-}" \
    --tag "$image" .
fi

locked=(--read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges --memory 512m)
check_template() {
  docker run --rm --network none "${locked[@]}" -i --workdir /game --entrypoint sh "$1" -s \
    < container/check-template.sh
  # Check the package before any trial data is mounted. A normal lookup
  # must discard a draft. An incomplete decision must stop before lookup.
  [[ $(docker image inspect -f '{{json .Config.Entrypoint}}' "$1") == '["tw"]' ]]
  docker run --rm --network none "${locked[@]}" --entrypoint sh "$1" -euc '
    test "$(command -v tw)" = /usr/local/bin/tw
    lookup() {
      status=0
      reason=$(tw make-god Nobody --dir "$root" 2>&1) || status=$?
      test "$status" = 1
      test "$reason" = "tw: $1"
    }
    for leaf in .giving-draft-save-ann-ben .giving-kept-save-ann-ben .deleting; do
      root=$(mktemp -d /tmp/tw-handoff.XXXXXXXX)
      players=$root/lib/players.d
      mkdir -p "$players/a" "$players/b"
      file=$players/$leaf
      : > "$file"
      if test "$leaf" = .giving-draft-save-ann-ben; then
        lookup "there is no character called nobody in $players"
        if test -e "$file" || test -L "$file"; then
          echo "the draft is still pending" >&2
          exit 1
        fi
      else
        before=$(stat -c %d:%i:%h:%s "$file")
        lookup "finishing an interrupted transfer between two files: unexpected delivery receipt"
        test "$(stat -c %d:%i:%h:%s "$file")" = "$before"
      fi
    done
  '
}
check_template "$image"
if [[ -n $rehearsal ]]; then check_template "$trial"; fi

# Verify the packaged server binary: standalone Rust by default, or C++ rules when GAME=thievesworld.
if docker run --rm --network none "${locked[@]}" --entrypoint test "$image" -x /usr/local/bin/rust-server; then
  [ -z "${RULES:-}" ] || { echo "RULES is for the C++ build, not rust-server"; exit 1; }
  docker run --rm --network none "${locked[@]}" --entrypoint sh "$image" -euc '
    test "$TW_SERVER" = /usr/local/bin/rust-server
    test ! -e /usr/local/bin/thievesworld
  '
else
  has() { docker run --rm --entrypoint grep "$image" -qF "$1" /usr/local/bin/thievesworld; }
  rules=
  if has cpp_position_calls; then rules=cpp; fi
  if has RULES_POSITION_ANSWERS; then rules=${rules:+both}; rules=${rules:-rust}; fi
  [ "$rules" = "${RULES:-cpp}" ] || { echo "the image has the rules '$rules'"; exit 1; }
fi

serve=() page=() selected=()
# start [IMAGE]
start() {
  local image=${1:-$image}
  docker run -d --name "$name-game" "${locked[@]}" "${selected[@]}" -v "$name:/data" \
    -p "127.0.0.1:$port:6002" "$image" "${serve[@]}" >/dev/null
  docker run -d --name "$name-web" "${locked[@]}" --network "container:$name-game" "$image" \
    web "${page[@]}" --bind 0.0.0.0 --public-url https://mud.example.org --user-header X-Signed-In >/dev/null
  for _ in $(seq 120); do
    if docker logs "$name-game" 2>&1 | grep -F "server is ready" >/dev/null &&
       { [[ -z $trial ]] || docker logs "$name-web" 2>&1 | grep -F "to a proxy," >/dev/null; }; then
      return
    fi
    sleep 0.5
  done
  echo "the game did not start"
  return 1
}

stop() {
  docker stop --time 5 "$name-web" >/dev/null
  # tw gives the server 30 seconds to save everybody.
  docker stop --time 40 "$name-game" >/dev/null
  code=$(docker inspect --format '{{.State.ExitCode}}' "$name-game")
  [ "$code" = 0 ] || { echo "the game ended with $code"; return 1; }
  docker logs "$name-game" 2>&1 | grep "characters are saved$"
  if [[ -n $trial ]]; then
    local report
    report=$(docker logs "$name-game" 2>&1)
    [[ $report != *"WARNING:"* && $(grep -cF "starting the server (" <<< "$report") == "${1:-1}" ]]
  fi
  docker rm "$name-game" "$name-web" >/dev/null
}

# As a machine that stops at once, whatever the game is doing.
cut_off() {
  docker kill "$name-game" "$name-web" >/dev/null
  if [[ -n $rehearsal ]]; then
    [[ $(docker wait "$name-game") == 137 ]]
  fi
  docker rm "$name-game" "$name-web" >/dev/null
}

# What a kill at three moments leaves of the character. The name of the last save, in $live.
leave() {
  docker run --rm --entrypoint sh -v "$name:/data" "$image" -euc '
    cd /data/run/lib; live=players.d/d/dockhand
    case $1 in
      half) head -c 500 $live > $live.tmp ;;     # writing the new save
      old-server) mv $live $live.tmp ;;          # between two steps of a server without 0014
      crash) mkdir -p panic.d; sleep 1; cp $live panic.d/dockhand ;;
    esac' sh "$1"
}

# said TEXT: what tw says about the files that it found.
said() {
  docker logs "$name-game" 2>&1 | grep -F "$1" || { echo "tw did not say: $1"; return 1; }
}

seen=$(mktemp)
if [[ -n $trial ]]; then
  if [[ -n $rehearsal ]]; then prepare_rehearsal; fi
  source container/restore.sh
  if [[ -n $rehearsal ]]; then
    source container/timing.sh
    play_fresh
    complete_rehearsal
  fi
  exit 0
fi
start
python3 container/play.py "$port" new "$seen"
stop
start
python3 container/play.py "$port" again "$seen"
stop

# Killed twice, and what the kills left is put right at the next start.
start
python3 container/play.py "$port" again "$seen"
cut_off
leave half
start
said "deleted 1 unfinished .tmp file(s)"
cut_off
leave old-server
start
said "restored players.d/d/dockhand from d/dockhand.tmp"
python3 container/play.py "$port" again "$seen"
cut_off

# Back to the image from before, which is killed too, and to this one again.
docker pull --quiet "$before"
leave half
start "$before"
said "deleted 1 unfinished .tmp file(s)"
python3 container/play.py "$port" again "$seen"
cut_off
leave crash
start
said "players.d/d/dockhand now holds the save the server made as it crashed"
python3 container/play.py "$port" again "$seen"
stop
start
if docker logs "$name-game" 2>&1 | grep "dockhand"; then
  echo "there is still something to put right"
  exit 1
fi
stop
echo "the image works"
