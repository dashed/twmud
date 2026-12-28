# Sourced only after the disposable --rehearse handoffs. Keep this
# observation separate from the launch and rollback receipts.
timing_roster() {
  local -a serve=(serve --dir /data/roster --port 6836) page=(--game-port 6836) selected=()
  from_seed roster
  start
  python3 -B container/timing.py roster "$port"
  stop
}

timing_copy() {
  offline '
    exec 9</data/roster/tw.lock
    flock -n 9
    for side in reference candidate; do
      dir=/data/$1-$side
      test ! -e "$dir"
      cp -a /data/roster "$dir"
      d=$dir/lib/players.d
      if test "$1" = recovery; then
        test ! -e "$d/d/dockhand.tmp"
        test ! -e "$d/j/jetbell.tmp"
        mv "$d/d/dockhand" "$d/d/dockhand.tmp"
        head -c 100 "$d/j/jetbell" > "$d/j/jetbell.tmp"
      fi
      sync -f "$dir"
    done
  ' "$1"
}

# Both launchers use one real second. Do not interpose on the clock,
# modify the seed, drop a pair, or substitute a quicker second run.
timing_start() {
  local role=$1 game=$2 dir=/data/$phase-$1 name=$prefix-$1
  local browser=$port
  if [[ $role == candidate ]]; then browser=$((port + 1)); fi
  docker run -d --name "$name-game" "${locked[@]}" -v "$volume:/data" \
    -p "127.0.0.1:$browser:6002" -e TZ=UTC0 -e LC_ALL=C -e TW_EVENTS="$dir/turns.jsonl" \
    --entrypoint sh "$game" -euc '
      test ! -e "$1/turns.jsonl"
      echo waiting
      for index in $(seq 600); do
        if test -f "$2"; then break; fi
        sleep 0.1
      done
      second=$(cat "$2")
      while test "$(date +%s)" -lt "$second"; do sleep 0.01; done
      test "$(date +%s)" = "$second"
      echo "starting at $second"
      exec tw serve --dir "$1" --port 6836
    ' sh "$dir" "/data/go-$phase" > "$folder/$role.game"
  docker run -d --name "$name-web" "${locked[@]}" --network "container:$name-game" "$game" \
    web --game-port 6836 --bind 0.0.0.0 --public-url https://mud.example.org --user-header X-Signed-In \
    > "$folder/$role.web"
  [[ $(docker port "$name-game" 6002/tcp) == "127.0.0.1:$browser" ]]
}

timing_wait() {
  for _ in $(seq 120); do
    if docker logs "$1" 2>&1 | grep -F "$2" >/dev/null; then return; fi
    sleep 0.5
  done
  echo "timed out waiting for $2" >&2
  return 1
}

timing_identity() {
  local role=$1 tag=$2 game=$image expected=/usr/local/bin/thievesworld
  local dir=/data/$phase-$1 name=$prefix-$1 ids tw child actual first second container
  if [[ $role == candidate ]]; then game=$trial; expected=/usr/local/bin/rust-server; fi
  [[ $(docker inspect --format '{{.Image}}' "$name-game") == "$game" ]]
  [[ $(docker inspect --format '{{.Image}}' "$name-web") == "$game" ]]
  container=$(docker inspect --format '{{.Id}}' "$name-game")
  [[ $container == "$(< "$folder/$role.game")" ]]
  ids=$(owner "$dir" "$expected")
  read -r tw child <<< "$ids"
  [[ $tw =~ ^[0-9]+$ && $child =~ ^[0-9]+$ && $tw != "$child" ]]
  actual=$(docker exec "$name-game" sha256sum "/proc/$tw/exe" "/proc/$child/exe")
  first=${actual%% *}
  second=${actual#*$'\n'}
  second=${second%% *}
  [[ $first =~ ^[0-9a-f]{64}$ && $second =~ ^[0-9a-f]{64}$ ]]
  if [[ $role == candidate ]]; then
    [[ $(sha256sum < "$package/linux/tw") == "$first  -" ]]
    [[ $(sha256sum < "$package/linux/server") == "$second  -" ]]
    [[ "${receipts[0]}" == "$revision tw=sha256:$first server=sha256:$second image=sha256:$archive" ]]
  fi
  local stamp="$game $container $ids $first $second"
  if [[ $tag == ready ]]; then
    printf '%s\n' "$stamp" > "$folder/$role.process"
    docker exec "$name-game" grep -E '^Vm(RSS|HWM):' "/proc/$child/status" > "$folder/$role.ready"
    said "starting at $epoch"
    if [[ $phase == recovery ]]; then
      said "restored players.d/d/dockhand from d/dockhand.tmp"
      said "deleted 1 unfinished .tmp file(s)"
    fi
    if [[ $role == reference ]]; then
      docker exec "$name-game" grep -aF ' :: Reading news, credits, help, info, policy,' \
        "$dir/logs/server.log" | tail -n 1 > "$folder/seed-log"
    fi
    # The two original files must be back before anybody signs in.
    docker exec "$name-game" sh -euc '
      for save in d/dockhand j/jetbell; do
        file=$1/lib/players.d/$save
        test ! -e "$file.tmp"
        cmp -s "/data/roster/lib/players.d/$save" "$file"
      done
    ' sh "$dir"
  else
    [[ "$stamp" == "$(< "$folder/$role.process")" ]]
    stop
  fi
}

timing_pair() (
  phase=$1 folder=$pending/$1 prefix=$name-$1 volume=$name
  mkdir "$folder"
  # Clean up only the four containers that this pair actually started.
  trap 'for f in "$folder"/*.web "$folder"/*.game; do
    if [[ -s $f && $(< "$f") =~ ^[0-9a-f]{64}$ ]]; then
      docker rm -f "$(< "$f")" >/dev/null 2>&1 || true
    fi
  done' EXIT
  timing_copy "$phase"
  if [[ $phase == clean ]]; then
    timing_start reference "$image"
    timing_start candidate "$trial"
  else
    timing_start candidate "$trial"
    timing_start reference "$image"
  fi
  for side in reference candidate; do
    timing_wait "$prefix-$side-game" waiting
    timing_wait "$prefix-$side-web" "to a proxy,"
  done
  epoch=$(docker exec "$prefix-reference-game" sh -euc '
    second=$(( $(date +%s) + 2 ))
    echo "$second" > "$1.new"
    mv "$1.new" "$1"
    echo "$second"
  ' sh "/data/go-$phase")
  for side in reference candidate; do
    timing_wait "$prefix-$side-game" "server is ready on "
    timing_identity "$side" ready
  done
  python3 -B container/timing.py play "$prefix" "$phase" "$epoch" \
    "$port" "$((port + 1))" "$folder" > "$folder/players.json"
  mapfile -t lines < "$folder/final-lines"
  (( ${#lines[@]} > 0 ))
  for side in reference candidate; do
    timing_identity "$side" stopped
    offline '
      exec 9<"$1/tw.lock"
      flock -n 9
      tw check-saves "$1/lib/players.d" "$1/lib/gods.d" >&2
      dir=$1
      shift
      for line; do
        grep -aFq "say ${line#*:}" "$dir/lib/players.d/${line%%:*}"
      done
      cat "$dir/turns.jsonl"
    ' "/data/$phase-$side" "${lines[@]}" > "$folder/$side.events"
  done
)

measure_both() {
  local pending=$rehearsal/timing-incomplete
  # The evidence reader accepts logs only. Keep the samples and report beside them.
  local receipts_dir=$pending/receipts
  local -x LC_ALL=C
  [[ ! -e $pending && ! -e $rehearsal/timing-logs ]]
  conformance/start-logs.sh "$receipts_dir"
  [[ $(< "$receipts_dir/commit") == "$revision" && $(< "$receipts_dir/system") == linux ]]
  timing_roster
  timing_pair clean
  timing_pair recovery
  python3 -B container/timing.py report "$pending" > "$pending/timing.json"
  [[ $(sha256sum < "$package/image.tar.zst") == "$archive  -" ]]
  printf 'rehearsal\tlinux/timing\t%s\n' "${receipts[0]}" > "$receipts_dir/played.tsv"
  mv -T "$pending" "$rehearsal/timing-logs"
}

measure_both
