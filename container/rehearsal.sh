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

# The same launcher recovers the directory before either game can read it.
# Require the packaged entry point and the expected child before mounting
# a volume. The process check below repeats the comparison on the live pair.
read_launcher() {
  local game=$1 child=$2
  [[ $(docker image inspect -f '{{json .Config.Entrypoint}}' "$game") == '["tw"]' ]] || return 1
  docker run --rm --network none "${locked[@]}" --entrypoint sh "$game" -euc '
    test "$(command -v tw)" = /usr/local/bin/tw
    test "$TW_SERVER" = "$1"
    test -x "$1"
    exec cat /usr/local/bin/tw
  ' sh "$child"
}

check_executables() {
  local role=$1 launcher=$2 child=$3
  [[ $(sha256sum < "$package/linux/tw") == "$launcher  -" ]] || return 1
  case $role in
    reference) [[ $child == "$cpp_game" ]] ;;
    candidate) [[ $(sha256sum < "$package/linux/server") == "$child  -" ]] ;;
    *) return 1 ;;
  esac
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
  if [[ -n ${REHEARSE_ARCHIVE:-} ]]; then
    [[ -s $REHEARSE_ARCHIVE ]] || { echo "REHEARSE_ARCHIVE missing or empty: $REHEARSE_ARCHIVE" >&2; exit 1; }
    local loaded
    loaded=$(zstd -dc "$REHEARSE_ARCHIVE" | docker load)
    [[ $loaded == "Loaded image ID: $trial" || $loaded == "Loaded image: $trial" ]]
    cp -- "$REHEARSE_ARCHIVE" "$package/image.tar.zst"
  else
    archive_game "$trial" "$package/image.tar.zst"
  fi
  archive_game "$image" "$package/rollback.tar.zst"
  archive=$(sha256sum < "$package/image.tar.zst")
  archive=${archive%% *}
  rollback=$(sha256sum < "$package/rollback.tar.zst")
  rollback=${rollback%% *}
  [[ $archive != "$rollback" ]]
  read_launcher "$trial" /usr/local/bin/rust-server > "$package/linux/tw"
  read_launcher "$image" /usr/local/bin/thievesworld | cmp - "$package/linux/tw"
  local -a unpack=(docker run --rm --network none "${locked[@]}" --entrypoint cat)
  "${unpack[@]}" "$trial" /usr/local/bin/rust-server > "$package/linux/server"
  "${unpack[@]}" "$image" /usr/local/bin/thievesworld > "$package/linux/thievesworld"
  [[ -s $package/linux/thievesworld ]]
  cpp_game=$(sha256sum < "$package/linux/thievesworld")
  cpp_game=${cpp_game%% *}
  [[ $cpp_game =~ ^[0-9a-f]{64}$ && $(sha256sum < "$package/linux/server") != "$cpp_game  -" ]]
  chmod 755 "$package/linux/tw" "$package/linux/server"
  [[ -s $package/linux/tw && -s $package/linux/server ]]
  # Identify the role of each fresh game and keep its actual container ID for the report.
  printf 'reference\t%s\ncandidate\t%s\narchive\t%s\n' "$image" "$trial" "$archive" > "$rehearsal/images"
  stages=()
  receipts=()
  replacement=
  paired=no
  crashed=no
  handoff=
  recovered=
  checked_return=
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
  if [[ $image == "$trial" ]]; then role=candidate; fi
  check_executables "$role" "$first" "$second"
  if [[ $role == candidate ]]; then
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
  if [[ $role == reference && $phase == kept ]]; then
    [[ $recovered == "$held" ]]
    checked_return="return-tw=sha256:$first return-server=sha256:$second"
  fi
  stages+=("$role/$phase")
  printf '%s\t%s\t%s\t%s\t%s\n' "$role/$phase" "$container" "$image" "$first" "$second" >> "$rehearsal/images"
}

# Recreate the step between installing two saves, using only the two
# players just saved by the candidate on the disposable volume. The
# earlier copy of Dockhand still has the old alias.
interrupt_delivery() {
  local image=$trial
  handoff=$(offline '
    exec 9</data/trial/tw.lock
    flock -n 9
    exec 8</data/seed/tw.lock
    flock -n 8
    cd /data/trial/lib/players.d
    old=/data/seed/lib/players.d/d/dockhand
    first=d/dockhand
    second=d/dockbell
    kept=.giving-kept-save-dockhand-dockbell
    for save in "$old" "$first" "$second"; do
      test -s "$save"
      test ! -L "$save"
      test "$(stat -c %h "$save")" = 1
    done
    test "$(sha256sum < "$first")" != "$(sha256sum < "$old")"
    sha256sum "$first" "$second"
    for path in "$first.prior" "$first.giving" "$kept" .incoming; do
      test ! -e "$path"
      test ! -L "$path"
    done
    cp -p "$old" "$first.prior"
    ln "$first" "$kept"
    ln "$kept" "$first.giving"
    ln "$second" .incoming
    mv -T "$first.prior" "$first"
    test "$kept" -ef "$first.giving"
    test .incoming -ef "$second"
    cmp -s "$old" "$first"
    sync -f .
  ')
  [[ -n $handoff ]]
}

# Before the first login on the reference. The same two processes must
# still hold the directory as when the game reported ready.
check_delivery() {
  local dir=$1 child=$2 held=$3 opened
  [[ $dir == /data/trial && $image != "$trial" && -z $recovered ]]
  opened=$(docker exec "$name-game" sh -euc '
    cd "$1/lib/players.d"
    for file in .giving-kept-save-dockhand-dockbell d/dockhand.giving .incoming; do
      test ! -e "$file"
      test ! -L "$file"
    done
    for save in d/dockhand d/dockbell; do
      test ! -L "$save"
      test "$(stat -c %h "$save")" = 1
    done
    sha256sum d/dockhand d/dockbell
  ' sh "$dir")
  [[ $opened == "$handoff" && -n $opened ]]
  [[ $(owner "$dir" "$child") == "$held" ]]
  recovered=$held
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
  [[ ${#receipts[@]} == 10 && $crashed == yes && -n $recovered ]]
  local observation
  for observation in "${receipts[@]}"; do
    [[ $observation == "${receipts[0]}" ]]
  done
  archives_unchanged
  conformance/start-logs.sh "$pending"
  [[ $(< "$pending/commit") == "$revision" && $(< "$pending/system") == linux ]]
  printf 'rehearsal\tlinux/launch\t%s\n' "${receipts[0]}" > "$pending/played.tsv"
  printf 'rehearsal\tlinux/replacement\t%s\n' "${receipts[3]}" >> "$pending/played.tsv"
  [[ -n $checked_return ]]
  printf 'rehearsal\tlinux/rollback\t%s %s\n' "${receipts[4]}" "$checked_return" >> "$pending/played.tsv"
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
