#!/usr/bin/env bash
# Build the image and play on it, run as a cluster would run it: as a user without rights, on a
# file system that cannot be written, the web page joined to the game's network. The character
# must outlive the containers, also when they are killed in the middle of a save, and the image from
# before the port to Rust must be able to go on from there, and this one again. Needs docker; uses
# port 6602.
#
#   container/smoke.sh [IMAGE]             the image as it is published
#   RULES=rust container/smoke.sh IMAGE    one with other rules: cpp, rust or both
set -euo pipefail
cd "$(dirname "$0")/.."
image=${1:-thieves-world:smoke}
# The game of 5ba10a0, whose rules and saves are the reference of the port, and the first one whose
# page takes all that the proxy sends.
before=ghcr.io/dashed/thieves-world:0e456de3199b118d1144b96af70f31b2dc788488
port=6602
name=tw-smoke-$$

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

docker build --build-arg "REVISION=$(git rev-parse HEAD)" --build-arg "RULES=${RULES:-}" \
  --tag "$image" .

# The server has what counts the calls of the rules that were asked for, and of no others.
has() { docker run --rm --entrypoint grep "$image" -qF "$1" /usr/local/bin/thievesworld; }
rules=
if has cpp_position_calls; then rules=cpp; fi
if has RULES_POSITION_ANSWERS; then rules=${rules:+both}; rules=${rules:-rust}; fi
[ "$rules" = "${RULES:-cpp}" ] || { echo "the image has the rules '$rules'"; exit 1; }

old=$(docker run --rm --entrypoint find "$image" /game/lib/players.d /game/lib/gods.d -type f 2>/dev/null || true)
[ -z "$old" ] || { echo "old characters are in the image:"; echo "$old" | head; exit 1; }

locked=(--read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges --memory 512m)

# start [IMAGE]
start() {
  local image=${1:-$image}
  docker run -d --name "$name-game" "${locked[@]}" -v "$name:/data" \
    -p "127.0.0.1:$port:6002" "$image" >/dev/null
  docker run -d --name "$name-web" "${locked[@]}" --network "container:$name-game" "$image" \
    web --bind 0.0.0.0 --public-url https://mud.example.org --user-header X-Signed-In >/dev/null
  for _ in $(seq 120); do
    docker logs "$name-game" 2>&1 | grep -q "server is ready" && return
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
  docker rm "$name-game" "$name-web" >/dev/null
}

# As a machine that stops at once, whatever the game is doing.
cut_off() {
  docker kill "$name-game" "$name-web" >/dev/null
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
