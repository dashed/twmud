#!/usr/bin/env bash
# Check each TLA+ design, each violation of a named safety invariant and each
# fair run that stalls. --list names the inputs without running the checker
# or producing a result that could count as evidence.
set -euo pipefail
cd "$(dirname "$0")"
list=false
if [ "$#" -ne 0 ]; then
  [ "$#" = 1 ] && [ "$1" = --list ] || { echo "usage: $0 [--list]" >&2; exit 2; }
  list=true
fi
out=$(mktemp)
trap 'rm -f "$out"' EXIT

fail() {
  cat "$out" >&2
  echo "$1" >&2
  exit 1
}

# Everystate's text output doesn't name the failed temporal rule. Ask for
# JSON and finish the safety search before looking for a fair cycle.
run_model() { # FOLDER MODEL CONFIG STATUS EXIT
  local code=0
  everystate -json -lncheck final -config "$3" "$2.tla" > "$out" || code=$?
  if [ "$code" != "$5" ] || ! jq -se --arg status "$4" '
    length == 1 and (.[0] |
      .status == $status and (.distinct | type == "number" and . > 0) and
      (.generated | type == "number") and .generated >= .distinct and
      (if $status == "ok" then .queue == 0 and .trace == null and .name == null
       else (.name | test("^[A-Za-z][A-Za-z0-9_]*$")) and
            (.trace | type == "array" and length > 0 and
              all(.[]; .state | type == "object" and length > 0)) and
            ($status == "invariant" or
             (.queue == 0 and (.loopTo | type == "number" and . == floor) and
              .loopTo >= -1 and .loopTo < (.trace | length)))
       end))
  ' "$out" > /dev/null; then
    fail "$1/$3: exit $code, expected $4 (exit $5)"
  fi
}

# A named stall is a check of the counterexample. Keep its prediction in
# the identity so it cannot be confused with a passing design.
report() { # ROLE FOLDER NAME [RESULT]
  if "$list"; then
    printf '%s\t%s/%s\n' "$1" "$2" "$3"
  else
    printf '%s\t%s\t%s\n' "$2" "$3" "${4:-ok}"
  fi
}

check() { # FOLDER MODEL
  local cfg rule claims
  [ -f "$2.cfg" ] || fail "$1/$2.tla has no $2.cfg"
  # One PROPERTY per line. A new claim needs a matching stalled design.
  claims=$(awk '/^[[:space:]]*PROPERT(Y|IES)/ {
    if ($0 !~ /^PROPERTY [A-Za-z][A-Za-z0-9_]*$/ || seen[$2]++) exit 1
    print $2
  }' "$2.cfg") || fail "$1/$2.cfg: use one PROPERTY per line, once"
  for rule in $claims; do
    [ -f "Stalled$rule.cfg" ] || fail "$1/$2.cfg: no stall for $rule"
  done
  if ! "$list"; then
    run_model "$1" "$2" "$2.cfg" ok 0
  fi
  report design "$1" "$2.cfg"
  for rule in $claims; do
    report design "$1" "$rule holds in $2.cfg"
  done
  for cfg in *.cfg; do
    case "$cfg" in
      "$2.cfg"|Recording.cfg|Chart.cfg) continue ;;
      Original.cfg|Broken*.cfg)
        if "$list"; then
          report control "$1" "$cfg"
          continue
        fi
        run_model "$1" "$2" "$cfg" invariant 12
        rule=$(jq -r .name "$out")
        grep 'Breaks ' "$cfg" | grep -qw "$rule" || fail "$1/$cfg: no Breaks comment names $rule"
        grep -Fxq "  $rule" "$2.cfg" || fail "$1/$cfg breaks $rule, which $2.cfg does not check"
        report control "$1" "$cfg" "invariant($rule)"
        ;;
      Stalled*.cfg)
        rule=${cfg#Stalled}
        rule=${rule%.cfg}
        grep -Fxq "PROPERTY $rule" "$2.cfg" || fail "$1/$cfg: $2.cfg does not check $rule"
        # Same specification, fairness and every safety rule. Only this
        # fault and this one progress claim may be selected.
        diff -u <(awk -v rule="$rule" '
          /^  Fault = "none"$/ { sub(/none/, "stall" rule) }
          $1 != "PROPERTY" || $2 == rule
        ' "$2.cfg") "$cfg" >&2 || fail "$1/$cfg: expected $rule alone with all safety rules"
        if ! "$list"; then
          run_model "$1" "$2" "$cfg" liveness 13
          [ "$(jq -r .name "$out")" = "$rule" ] || fail "$1/$cfg: expected a stall of $rule"
        fi
        report stall "$1" "$rule fails in $cfg"
        ;;
      *) fail "$1/$cfg has no role in this model" ;;
    esac
  done
}

for input in *.cfg *.tla; do
  [ ! -f "$input" ] || fail "$input needs a model folder"
done
for dir in */; do
  folder=${dir%/}
  pushd "$folder" > /dev/null
  models=(*.tla)
  if [ -f "${models[0]}" ]; then
    [ "${#models[@]}" = 1 ] || fail "$folder needs a separate folder for each model"
    check "$folder" "${models[0]%.tla}"
  else
    for cfg in *.cfg; do
      [ ! -f "$cfg" ] || fail "$folder/$cfg has no model"
    done
  fi
  popd > /dev/null
done
