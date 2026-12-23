#!/usr/bin/env bash
# Build the image and play on it, run as a cluster would run it: as a user without rights, on a
# file system that cannot be written, the web page joined to the game's network. The character
# must outlive the containers. Needs docker; uses port 6602.
#
#   container/smoke.sh [IMAGE]             the image as it is published
#   RULES=rust container/smoke.sh IMAGE    one with other rules: cpp, rust or both
set -euo pipefail
cd "$(dirname "$0")/.."
image=${1:-thieves-world:smoke}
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

start() {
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

start
python3 container/play.py "$port" new
stop
start
python3 container/play.py "$port" again
stop
echo "the image works"
