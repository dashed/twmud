# Sourced by smoke.sh for the trials on a fresh disposable volume.
offline() {
  local script=$1
  shift
  docker run --rm --network none "${locked[@]}" -v "$name:/data" \
    --entrypoint sh "$image" -euc "$script" sh "$@"
}

# Both launchers get the same detached next-format file.
decline_future() {
  offline '
    exec 9</data/trial/tw.lock
    flock -n 9
    status=0
    report=$(tw check-saves /data/future) || status=$?
    test "$status" = 1
    printf "%s\n" "$report" | grep -Fx "BAD   dockhand: save version 34; only version 33 is checked"
  '
}

from_seed() {
  offline '
    exec 9</data/seed/tw.lock
    flock -n 9
    test ! -e "$1"
    # A previous attempt may have left an unpublished copy. Keep it
    # untouched and publish only a new copy made under this lock.
    stage=$(mktemp -d "$1.partial.XXXXXXXX")
    cp -a /data/seed/. "$stage/"
    save=$stage/lib/players.d/d/dockhand
    test -s "$save"
    if test "$1" = /data/trial; then
      # An interrupted save beside a complete one. The launcher must
      # set this readable spare aside before the replacement can play.
      test ! -e "$save.tmp"
      cp -p "$save" "$save.tmp"
    fi
    sync -f "$stage"
    if test "$2" = stop; then
      echo "$stage"
      exit 75
    fi
    mv -T "$stage" "$1"
    sync -f /data
    if test -n "$2"; then
      test -s "$2/lib/players.d/d/dockhand"
      test ! "$1" -ef "$2"
    fi
  ' "/data/$1" "${2:-}"
}

# The launcher and the game share the directory lock, including after
# a refused start. Look only at the two processes named in this trial.
owner() {
  docker exec "$name-game" sh -euc '
    exec 9<"$1/tw.lock"
    read -r owner pid <&9
    read -r role child <&9
    test "$owner" = tw
    test "$role" = server
    test "$(readlink "/proc/$child/exe")" = "$2"
    for process in "$pid" "$child"; do
      inherited=no
      for handle in /proc/"$process"/fd/*; do
        if test "$handle" -ef "$1/tw.lock"; then inherited=yes; break; fi
      done
      test "$inherited" = yes
    done
    if flock -n -E 42 9; then
      echo "nobody holds the directory lock" >&2
      exit 1
    else
      test "$?" = 42
    fi
    printf "%s %s\n" "$pid" "$child"
  ' sh "$1" "$2"
}

# --restore replaces the server alone. --rehearse changes the entire image
# and uses the same launcher, page and world that the package supplies.
play_copy() {
  local dir=/data/$1 phase=$2 expected=/usr/local/bin/thievesworld
  local code=0 refused held new_held started=1 action=${4:-}
  local -a serve=(serve --dir "$dir" --port 6836) page=(--game-port 6836) selected=()
  if [[ ${3:-} == candidate ]]; then
    [[ -n $rehearsal ]]
    local image=$trial
    expected=/usr/local/bin/rust-server
  elif [[ $phase == change ]]; then
    expected=/usr/local/bin/server
    selected=(--mount "type=bind,source=$trial,target=$expected,readonly" -e "TW_SERVER=$expected")
  fi
  start
  if [[ $phase == change ]]; then
    said "moved players.d/d/dockhand.tmp, which was not needed, to $dir/character-backups/dockhand.1"
  fi
  held=$(owner "$dir" "$expected")
  if [[ -n $rehearsal && $phase == kept && -z $action ]]; then
    check_delivery "$dir" "$expected" "$held"
  fi
  if [[ $phase == change || $phase == kept ]]; then
    # Another launcher must refuse the directory before even checking the port.
    refused=$(docker run --rm --network "container:$name-game" "${locked[@]}" \
      -v "$name:/data" "$image" "${serve[@]}" 2>&1) || code=$?
    [[ $code == 1 && $refused == *"$dir is in use:"* ]] || {
      echo "missing lock refusal ($code): $refused" >&2
      return 1
    }
    [[ $(owner "$dir" "$expected") == "$held" ]]
  fi
  if [[ $phase == new ]]; then
    # Keep only an offset. Check the bytes that this trial adds.
    idea_offset=$(docker exec "$name-game" sh -euc '
      if test -f "$1/lib/ideas"; then stat -c %s "$1/lib/ideas"; else echo 0; fi
    ' sh "$dir")
  fi
  if [[ $phase == generated || $phase == continued ]]; then
    [[ -n $rehearsal ]]
    python3 -B container/campaign.py "$port" "$phase" "$rehearsal/$1.json" |
      grep -Fx "campaign $phase completed"
  elif [[ -n $rehearsal && $phase == change ]]; then
    python3 container/play.py "$port" "$phase" "$seen" --panels together |
      grep -Fx "both players exchanged messages"
    paired=yes
  elif [[ -n $action ]]; then
    [[ -n $rehearsal && $image == "$trial" && $phase == kept ]]
    observe_game "$action" "$held"
    python3 container/play.py "$port" "$phase" "$seen" --panels "$action" |
      grep -Fx "second player checked $action"
    if [[ $action == crash ]]; then
      [[ $(owner "$dir" "$expected") == "$held" ]]
      cut_off
      crashed=yes
      return
    fi
    # The same launcher must have started a new server after the in-game reboot.
    [[ $action == reboot && $crashed == yes ]]
    new_held=$(after_reboot "$dir" "$expected" "$held")
    held=$new_held
    started=2
    python3 container/play.py "$port" "$phase" "$seen" --panels resumed |
      grep -Fx "second player checked resumed"
  elif [[ -n $rehearsal && $phase == kept ]]; then
    [[ $image != "$trial" ]]
    python3 container/play.py "$port" "$phase" "$seen" --panels return |
      grep -Fx "the reference saved the return"
  else
    python3 container/play.py "$port" "$phase" "$seen" --panels
  fi
  if [[ -n $rehearsal ]]; then
    [[ $(owner "$dir" "$expected") == "$held" ]]
    observe_game "$phase" "$held"
  fi
  stop "$started"
  # Exit 52 racing the stop is a clean stop to tw. Require ordinary
  # termination after the last startup, then check the stopped save.
  offline '
    exec 9<"$1/tw.lock"
    flock -n 9
    grep -aE "Entering game loop[.]|Normal termination of game[.]|Rebooting[.]" "$1/logs/server.log" |
      tail -n 1 | grep -F "Normal termination of game."
    test -s "$1/lib/players.d/d/dockhand"
    tw check-saves "$1/lib/players.d" "$1/lib/gods.d"
    if test "$1" = /data/trial; then
      exec 8</data/seed/tw.lock
      flock -n 8
      test ! -e "$1/lib/players.d/d/dockhand.tmp"
      backup=$1/character-backups/dockhand.1
      cmp -s /data/seed/lib/players.d/d/dockhand "$backup"
      test ! "$backup" -ef "$1/lib/players.d/d/dockhand"
    fi
    # Preserve the last newline in both strings.
    expected=$(
      printf "Dockhand: a ferry at the ford\n"
      case $2 in change|kept|returned) printf "Dockhand: a landing for the ferry\n" ;; esac
      printf .
    )
    file=$1/lib/ideas
    test "$(stat -c %s "$file")" -eq "$(( $3 + ${#expected} - 1 ))"
    actual=$(tail -c "+$(( $3 + 1 ))" "$file"; printf .)
    test "$actual" = "$expected"
  ' "$dir" "$phase" "$idea_offset"
}

play_copy seed new
from_seed trial
if [[ -n $rehearsal ]]; then
  play_copy trial change candidate
  prepare_reboot
  play_copy trial kept candidate crash
  play_copy trial kept candidate reboot
  interrupt_delivery
else
  play_copy trial change
fi
play_copy trial kept
if [[ -n $rehearsal ]]; then
  play_copy trial returned candidate
fi
# Only a detached synthetic copy gets the next format number. The
# existing reader must decline it before the frozen copy is restored.
offline '
  exec 9<"$1/tw.lock"
  flock -n 9
  mkdir /data/future
  file=$1/lib/players.d/d/dockhand
  { head -c 4 "$file"; printf "\042\000\000\000"; tail -c +9 "$file"; } > /data/future/dockhand
' /data/trial
decline_future

# Stop the restore helper after its copy is flushed, before it is
# published. A different helper has to take the lock and start over.
paused_status=0
paused=$(from_seed restored stop) || paused_status=$?
[[ $paused_status == 75 && $paused == /data/restored.partial.* ]]
if [[ -n $rehearsal ]]; then
  resume_in_trial
else
  from_seed restored "$paused"
fi
play_copy restored again

# Two new copies start from the same frozen game. Re-enter each after a clean stop.
if [[ -n $rehearsal ]]; then
  for side in reference candidate; do
    from_seed "$side"
    play_copy "$side" generated "$side"
    play_copy "$side" continued "$side"
  done
  cmp "$rehearsal/reference.json" "$rehearsal/candidate.json"
fi
