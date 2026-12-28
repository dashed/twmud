# Sourced only for --rehearse. Both inputs must already be local image IDs.
# The receipt directory appears only after every check of the played copies.
# Keep each image by the immutable ID we actually run. Confirm the
# saved copy loads as that ID without relying on a tag or a rebuild.
archive_game() {
  local game=$1 file=$2 loaded
  docker save "$game" | zstd -q -T0 > "$file"
  loaded=$(zstd -dc "$file" | docker load)
  [[ $loaded == "Loaded image ID: $game" || $loaded == "Loaded image: $game" ]]
}

archives_unchanged() {
  [[ $(sha256sum < "$package/image.tar.zst") == "$archive  -" ]]
  [[ $(sha256sum < "$package/rollback.tar.zst") == "$rollback  -" ]]
}

played_pair() {
  printf '%s tw=sha256:%s server=sha256:%s image=sha256:%s rollback=sha256:%s' \
    "$revision" "$1" "$2" "$archive" "$rollback"
}

prepare_rehearsal() {
  [[ $(uname -s) == Linux && -z ${PYTHONOPTIMIZE:-} ]]
  [[ $(docker image inspect -f '{{.Id}}' "$image") == "$image" ]]
  [[ $(docker image inspect -f '{{.Id}}' "$trial") == "$trial" ]]
  revision=$(git describe --always --dirty --abbrev=40 '--exclude=*')
  [[ $revision =~ ^[0-9a-f]{40}$ ]]
  local label='{{index .Config.Labels "org.opencontainers.image.revision"}}'
  [[ $(docker image inspect --format "$label" "$trial") == "$revision" ]]

  mkdir -m 700 -- "$rehearsal"
  rehearsal=$(realpath -- "$rehearsal")
  package=$rehearsal/package
  mkdir -p "$package/linux"
  archive_game "$trial" "$package/image.tar.zst"
  archive_game "$image" "$package/rollback.tar.zst"
  archive=$(sha256sum < "$package/image.tar.zst")
  archive=${archive%% *}
  rollback=$(sha256sum < "$package/rollback.tar.zst")
  rollback=${rollback%% *}
  [[ $archive != "$rollback" ]]
  local -a unpack=(docker run --rm --network none "${locked[@]}" --entrypoint cat "$trial")
  "${unpack[@]}" /usr/local/bin/tw > "$package/linux/tw"
  "${unpack[@]}" /usr/local/bin/rust-server > "$package/linux/server"
  chmod 755 "$package/linux/tw" "$package/linux/server"
  [[ -s $package/linux/tw && -s $package/linux/server ]]
  # Identify the role of each fresh game and keep its actual container ID for the report.
  printf 'reference\t%s\ncandidate\t%s\narchive\t%s\n' "$image" "$trial" "$archive" > "$rehearsal/images"
  stages=()
  receipts=()
  replacement=
  paired=no
  crashed=no
}

# The owner check gives us exactly the two PIDs holding the synthetic trial's lock.
# Measure the running executables. Comparing names alone would accept the wrong build.
observe_game() {
  local phase=$1 held=$2 role=reference launcher child actual first second container
  [[ $(docker inspect --format '{{.Image}}' "$name-game") == "$image" ]]
  [[ $(docker inspect --format '{{.Image}}' "$name-web") == "$image" ]]
  container=$(docker inspect --format '{{.Id}}' "$name-game")
  [[ $container =~ ^[0-9a-f]{64}$ ]]
  read -r launcher child <<< "$held"
  [[ $launcher =~ ^[0-9]+$ && $child =~ ^[0-9]+$ && $launcher != "$child" ]]
  actual=$(docker exec "$name-game" sha256sum "/proc/$launcher/exe" "/proc/$child/exe")
  first=${actual%% *}
  second=${actual#*$'\n'}
  second=${second%% *}
  [[ $first =~ ^[0-9a-f]{64}$ && $second =~ ^[0-9a-f]{64}$ ]]
  if [[ $image == "$trial" ]]; then
    role=candidate
    [[ $(sha256sum < "$package/linux/tw") == "$first  -" ]]
    [[ $(sha256sum < "$package/linux/server") == "$second  -" ]]
    case $phase in
      change) replacement=$container ;;
      crash|reboot|returned|again|generated|continued|new|reopened)
        [[ -n $replacement && $container != "$replacement" ]]
        replacement=$container ;;
      kept) [[ $container == "$replacement" ]] ;;
      *) return 1 ;;
    esac
    receipts+=("$(played_pair "$first" "$second")")
  fi
  stages+=("$role/$phase")
  printf '%s\t%s\t%s\t%s\t%s\n' "$role/$phase" "$container" "$image" "$first" "$second" >> "$rehearsal/images"
}

# Only in the stopped copy on the trial volume. The second player was just
# created through the browser. The packaged launcher does its ordinary offline work.
prepare_reboot() {
  [[ $paired == yes && -n $rehearsal ]]
  local image=$trial
  offline '
    test -s "$1/lib/players.d/d/dockbell"
    test ! -e /data/seed/lib/players.d/d/dockbell
    tw make-god Dockbell --dir "$1"
    test -s "$1/character-backups/dockbell.1"
  ' /data/trial
}

after_reboot() {
  local dir=$1 expected=$2 before=$3 current report
  for _ in $(seq 120); do
    report=$(docker logs "$name-game" 2>&1) || return 1
    if [[ $(grep -cF "server is ready on " <<< "$report") == 2 ]]; then
      [[ $(grep -cF "server rebooted from inside the game" <<< "$report") == 1 ]] || return 1
      current=$(owner "$dir" "$expected") || return 1
      [[ ${current% *} == "${before% *}" && ${current#* } != "${before#* }" ]] || return 1
      printf '%s\n' "$current"
      return
    fi
    sleep 0.5
  done
  echo "the game did not reboot" >&2
  return 1
}

# The first helper stopped while using the reference. Require a second
# refusal from the packaged reader, then use its image for recovery.
# Play the resumed copy through Rust before handing it back to C++.
resume_in_trial() {
  local image=$trial
  decline_future
  from_seed restored "$paused"
  play_copy restored again candidate
}

# All other Rust launches inherit a directory prepared by the C++ game.
# Use the exact retained image on a new directory, then open its own saves.
play_fresh() {
  local idea_offset
  offline 'test ! -e /data/standalone && test ! -L /data/standalone'
  play_copy standalone new candidate
  play_copy standalone reopened candidate
}

# Called after restore.sh returns successfully, including all save and note checks.
complete_rehearsal() {
  local pending=$rehearsal/incomplete
  local -a expected=(
    reference/new candidate/change candidate/crash candidate/reboot candidate/kept
    reference/kept candidate/returned candidate/again reference/again
    reference/generated reference/continued candidate/generated candidate/continued
    candidate/new candidate/reopened
  )
  [[ "${stages[*]}" == "${expected[*]}" ]]
  [[ ${#receipts[@]} == 10 && $crashed == yes ]]
  local observation
  for observation in "${receipts[@]}"; do
    [[ $observation == "${receipts[0]}" ]]
  done
  archives_unchanged
  conformance/start-logs.sh "$pending"
  [[ $(< "$pending/commit") == "$revision" && $(< "$pending/system") == linux ]]
  printf 'rehearsal\tlinux/launch\t%s\n' "${receipts[0]}" > "$pending/played.tsv"
  printf 'rehearsal\tlinux/replacement\t%s\n' "${receipts[3]}" >> "$pending/played.tsv"
  printf 'rehearsal\tlinux/rollback\t%s\n' "${receipts[4]}" >> "$pending/played.tsv"
  [[ $paused_status == 75 && $paused == /data/restored.partial.* ]]
  printf 'rehearsal\tlinux/resume\t%s\n' "${receipts[5]}" >> "$pending/played.tsv"
  printf 'rehearsal\tlinux/future\t%s\n' "${receipts[5]}" >> "$pending/played.tsv"
  [[ $paired == yes ]]
  printf 'rehearsal\tlinux/concurrent\t%s\n' "${receipts[0]}" >> "$pending/played.tsv"
  printf 'rehearsal\tlinux/crash\t%s\n' "${receipts[2]}" >> "$pending/played.tsv"
  printf 'rehearsal\tlinux/reboot\t%s\n' "${receipts[3]}" >> "$pending/played.tsv"
  printf 'rehearsal\tlinux/campaign\t%s\n' "${receipts[7]}" >> "$pending/played.tsv"
  printf 'rehearsal\tlinux/fresh\t%s\n' "${receipts[9]}" >> "$pending/played.tsv"
  mv -T "$pending" "$rehearsal/logs"
}
