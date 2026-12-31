#!/usr/bin/env bash
# prove-lean.sh CRATE [PROOFS EVIDENCE]: lets Lean check what CRATE/proofs says of the Rust code in
# CRATE/src, for `rules` or `savefile`. Prints a line for each theorem of this crate that evidence.tsv
# lists for `lean`, and fails unless
#
# - the Rust code of this commit, translated again, is what is in Rules/ (or Savefile/);
# - slean accepts every file, by its exit code, and its checker accepts each finished file once more;
# - the pinned official Lean 4.36.0 independently compiles the positive proofs from source, its
#   official `leanchecker` accepts each finished file once more, and Check.lean + External.lean agree;
# - every listed theorem is there, proves the claim of Claims/ that has its name, and rests on Lean's
#   three axioms and nothing else (Check.lean);
# - what Rules/FunsExternal.lean says of Rust's own functions is what they do, in small cases;
# - for each defect in Refuted/, the claim that evidence.tsv names, and that is proved of the code as it
#   is, is proved to be false of the Rust code with that defect, and the same proof is refused for the
#   code as it is.
#
# Modes (PROVE_MODE):
#   default       (unset) slean positive build + official Lean positive build (if LEAN is set) + defects
#   slean-clean   slean positive build + common checks only; optional PROVE_EXPORT_BUNDLE=DIR writes a
#                 cryptographically bound clean artifact for isolated mutation shards
#   official      independent official Lean 4.36.0 positive build + official leanchecker + common checks
#   refuted       defects shard only; requires PROVE_CLEAN_BUNDLE=DIR and strictly verifies every binding
#
# Optional PROVE_SEED_BUNDLE=DIR seeds verified unchanged clean `.olean` outputs into `$built` (used by
# prove-lean-can-fail.sh to avoid rebuilding unchanged Rules/Funs.lean for every negative test case).
#
# prove-lean-can-fail.sh shows that it notices when one of these does not hold. It needs charon and
# aeneas on the PATH, and
#     SLEAN           the bin folder of slean
#     LEAN            the bin folder of the official Lean 4.36.0 (required for `official` mode)
#     LEAN_LIBRARIES  the folders with Aeneas and Mathlib, as their authors built them, with `:` between them
# lean-tools.sh gets all of it. PROVE_JOBS says how many Lean processes may run at a time (1): each may take 3 GB.
# PROVE_PART="2 3" does the second of three parts.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
crate=${1:?rules or savefile}
Crate=${crate^}
proofs=$(cd "${2:-$crate/proofs}" && pwd)
evidence=$(realpath "${3:-conformance/evidence.tsv}")
mode=${PROVE_MODE:-default}
case "$mode" in
  default|slean-clean|official|refuted) ;;
  *) echo "$0: unknown PROVE_MODE '$mode'" >&2; exit 2 ;;
esac
: "${LEAN_LIBRARIES:?}"
if [[ $mode != official ]]; then : "${SLEAN:?}"; fi
if [[ $mode == official ]]; then : "${LEAN:?}"; fi
# Pinned SHA-256 of official Lean 4.36.0 (bin/lean, bin/leanchecker, lib/lean/*.so) on Linux x86_64.
# Its `--version` matches slean, so identity is verified by binary content digest.
OFFICIAL=3d4ef9db03c10ae3fb80786afca63c47cfe66b947453a03bc1a6b275d3ebdb01
jobs=${PROVE_JOBS:-1}
read -r part parts <<< "${PROVE_PART:-1 1}"
((part >= 1 && part <= parts)) || { echo "$0: there is no part $part of $parts" >&2; exit 2; }
work=$(mktemp -d)
trap 'chmod -R u+w "$work" 2>/dev/null || true; rm -rf "$work"' EXIT

say() { echo "prove-lean: $*" >&2; }
fail() { say "$*"; exit 1; }

# What has to be there: name and outcome of each theorem.
listed() {
  awk -F'\t' -v crate="$crate::" '$2 == "proof" && $3 == "lean" && index($4, crate) == 1 { print $4 "\t" $5 }' "$evidence"
}
mapfile -t proved < <(listed | awk -F'\t' '$2 == "proved"')
declare -A refuting=()
while IFS=$'\t' read -r name outcome; do
  refuting[$name]=$name$'\t'$outcome
  of=${outcome#refuted(}
  grep -qxF "${of%)}"$'\tproved' <(printf '%s\n' "${proved[@]}") || fail "$name: $outcome, and nothing says that this is proved"
done < <(listed | awk -F'\t' '$2 != "proved"')
theorems_of() {
  # What only helps there is `private`.
  sed -nE 's/^namespace (.*)$/n \1/p; s/^theorem ([^ :]+).*$/t \1/p' "$proofs/Refuted/$1.lean" |
    awk '$1 == "n" { space = $2 } $1 == "t" { name = space "." $2; gsub(/\./, "::", name); print name }'
}
mapfile -t defects < <(cd "$proofs/Refuted" && find . -name '*.patch' | sed -E 's/^\.\/(.*)\.patch$/\1/' | LC_ALL=C sort)
diff <(printf '%s\n' "${!refuting[@]}" | LC_ALL=C sort) <(for name in "${defects[@]}"; do theorems_of "$name"; done | LC_ALL=C sort) >&2 ||
  fail "$evidence does not list what is in Refuted/"
[ "${#proved[@]}" -gt 0 ] || fail "$evidence lists no theorem"

if [[ $mode == slean-clean || $mode == official ]]; then
  defects=()
else
  # Partition defects evenly across parts. In `default` mode on `rules`, part 1 also builds the positive
  # proofs (~3 defects worth of time); in `refuted` mode all parts only run defects.
  declare -a load=() ours=()
  for ((i = 1; i <= parts; i++)); do load[i]=0; done
  if [[ $mode == default && $crate == rules ]]; then load[1]=3; fi
  for name in "${defects[@]}"; do
    least=$parts
    for ((i = parts - 1; i >= 1; i--)); do
      if ((load[i] < load[least])); then least=$i; fi
    done
    load[least]=$((load[least] + 1))
    if ((least == part)); then ours+=("$name"); fi
  done
  defects=("${ours[@]}")
fi

# Verify official Lean 4.36.0 identity before executing it.
verify_official() {
  local tools=$1 sum
  [ -d "$tools/.." ] && [ -x "$tools/lean" ] && [ -x "$tools/leanchecker" ] ||
    fail "$tools is not the official Lean that is wanted"
  sum=$(export LC_ALL=C && cd "$tools/.." && cat bin/lean bin/leanchecker lib/lean/*.so 2>/dev/null | sha256sum | cut -d' ' -f1)
  [ "$sum" = "$OFFICIAL" ] || fail "$tools is not the official Lean that is wanted"
}

# Digest helpers for cryptographically bound shared artifacts.
slean_digest() {
  (export LC_ALL=C && cat "$SLEAN/lean" "$SLEAN/leanchecker" | sha256sum | cut -d' ' -f1)
}
aeneas_digest() {
  local aeneas_bin charon_bin
  aeneas_bin=$(command -v aeneas)
  charon_bin=$(command -v charon)
  (export LC_ALL=C && cat "$aeneas_bin" "$charon_bin" | sha256sum | cut -d' ' -f1)
}
libraries_digest() {
  local IFS=: item
  {
    for item in $LEAN_LIBRARIES; do
      if [ -f "$item/.sum" ]; then
        cat "$item/.sum"
      elif [ -f "$(dirname "$item")/../.sum" ]; then
        cat "$(dirname "$item")/../.sum"
      else
        (cd "$item" && find . -type f | LC_ALL=C sort | xargs sha256sum)
      fi
    done
  } | sha256sum | cut -d' ' -f1
}
bundle_commit() {
  if [ -n "${PROVE_COMMIT:-}" ]; then
    echo "$PROVE_COMMIT"
  else
    git rev-parse HEAD
  fi
}
bundle_run_id() {
  echo "${PROVE_RUN_ID:-local}"
}
inputs_digest() {
  (
    export LC_ALL=C
    {
      (cd "$root/$crate" && find src Cargo.toml -type f | LC_ALL=C sort | xargs sha256sum)
      (cd "$proofs" && find "$Crate" Claims Proofs External.lean external.rs -type f 2>/dev/null | LC_ALL=C sort | xargs sha256sum)
      sha256sum "$root/conformance/Check.lean" "$evidence"
    } | sha256sum | cut -d' ' -f1
  )
}
sources_table() {
  (
    export LC_ALL=C
    cd "$proofs"
    find "$Crate" Claims Proofs -name '*.lean' -type f | LC_ALL=C sort | sed 's|^\./||' | while read -r rel; do
      printf '%s\t%s\n' "$(sha256sum "$rel" | cut -d' ' -f1)" "${rel%.lean}"
    done
  )
}
export_bundle() {
  local built_dir=$1 bundle_dir=$2 toolchain=${3:-slean} compiler_sum outputs_sum
  if [[ $toolchain == official ]]; then
    verify_official "$LEAN"
    compiler_sum=$OFFICIAL
  else
    compiler_sum=$(slean_digest)
  fi
  rm -rf "$bundle_dir"
  mkdir -p "$bundle_dir/built"
  cp -a "$built_dir/." "$bundle_dir/built/"
  find "$bundle_dir/built" -name '*.checked' -delete
  sources_table > "$bundle_dir/sources.sha256"
  (
    export LC_ALL=C
    cd "$bundle_dir/built"
    find . -type f | LC_ALL=C sort | sed 's|^\./||' | xargs sha256sum
  ) > "$bundle_dir/outputs.sha256"
  outputs_sum=$(sha256sum "$bundle_dir/outputs.sha256" | cut -d' ' -f1)
  cat > "$bundle_dir/manifest.tsv" <<EOF
version	1
run_id	$(bundle_run_id)
commit	$(bundle_commit)
crate	$crate
toolchain	$toolchain
compiler	$compiler_sum
aeneas	$(aeneas_digest)
libraries	$(libraries_digest)
inputs	$(inputs_digest)
outputs	$outputs_sum
EOF
}
verify_bundle() {
  local bundle_dir=$1 check_inputs=${2:-yes} expected_toolchain=${3:-}
  [ -d "$bundle_dir" ] && [ -f "$bundle_dir/manifest.tsv" ] && [ -f "$bundle_dir/sources.sha256" ] && [ -f "$bundle_dir/outputs.sha256" ] && [ -d "$bundle_dir/built" ] ||
    fail "clean artifact is missing: $bundle_dir"
  declare -A got=()
  while IFS=$'\t' read -r k v; do
    [ -n "$k" ] || continue
    got[$k]=$v
  done < "$bundle_dir/manifest.tsv"
  [ "${got[version]:-}" = "1" ] || fail "clean artifact verification failed: bad manifest version"
  [ "${got[run_id]:-}" = "$(bundle_run_id)" ] || fail "clean artifact verification failed: run_id mismatch"
  [ "${got[commit]:-}" = "$(bundle_commit)" ] || fail "clean artifact verification failed: commit mismatch"
  [ "${got[crate]:-}" = "$crate" ] || fail "clean artifact verification failed: crate mismatch"
  local tc=${got[toolchain]:-} want_compiler
  if [ -n "$expected_toolchain" ] && [ "$tc" != "$expected_toolchain" ]; then
    fail "clean artifact verification failed: toolchain mismatch"
  fi
  case "$tc" in
    slean)
      : "${SLEAN:?}"
      want_compiler=$(slean_digest) ;;
    official)
      : "${LEAN:?}"
      verify_official "$LEAN"
      want_compiler=$OFFICIAL ;;
    *) fail "clean artifact verification failed: unknown toolchain" ;;
  esac
  [ "${got[compiler]:-}" = "$want_compiler" ] || fail "clean artifact verification failed: compiler digest mismatch"
  [ "${got[aeneas]:-}" = "$(aeneas_digest)" ] || fail "clean artifact verification failed: aeneas digest mismatch"
  [ "${got[libraries]:-}" = "$(libraries_digest)" ] || fail "clean artifact verification failed: libraries digest mismatch"
  if [[ $check_inputs == yes ]]; then
    [ "${got[inputs]:-}" = "$(inputs_digest)" ] || fail "clean artifact verification failed: source inputs mismatch"
  fi
  local actual_outputs_sum
  actual_outputs_sum=$(sha256sum "$bundle_dir/outputs.sha256" | cut -d' ' -f1)
  [ "${got[outputs]:-}" = "$actual_outputs_sum" ] || fail "clean artifact verification failed: outputs index digest mismatch"
  # Ensure no extra or missing files in built/ and every file matches its recorded digest.
  local listed_files actual_files
  listed_files=$(awk '{print $2}' "$bundle_dir/outputs.sha256" | LC_ALL=C sort)
  actual_files=$(cd "$bundle_dir/built" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)
  [ "$listed_files" = "$actual_files" ] || fail "clean artifact verification failed: built file list mismatch"
  (cd "$bundle_dir/built" && sha256sum --check --quiet "$bundle_dir/outputs.sha256") >&2 ||
    fail "clean artifact verification failed: built file digest mismatch"
  BUNDLE_TOOLCHAIN=$tc
}

# run_lean TOOLS OUT COMMAND..: runs `lean` or `leanchecker` from TOOLS with its own sysroot and isolated
# LEAN_PATH, preventing cross-contamination between slean and official Lean.
run_lean() {
  local tools=$1 out=$2 command=$3
  shift 3
  LEAN_PATH="$out:$LEAN_LIBRARIES" LEAN_SYSROOT=$(dirname "$tools") PATH="$tools:$PATH" "$tools/$command" "$@"
}
slean() {
  local out=$1 command=$2
  shift 2
  run_lean "$SLEAN" "$out" "$command" "$@"
}
official_lean() {
  local out=$1 command=$2
  shift 2
  run_lean "$LEAN" "$out" "$command" "$@"
}

# finish_one_with TOOLS LABEL FROM OUT FILE: FROM/FILE.lean becomes OUT/FILE.olean, with what is in OUT already.
# The limit is on steps and not on time, and stops only what would never end. It has to be said here:
# what Lean works out once for a `match` of 60 numbers does not look at `set_option` in the file.
finish_one_with() {
  local tools=$1 label=$2 from=$3 out=$4 file=$5
  mkdir -p "$(dirname "$out/$file")" &&
    (cd "$from" && run_lean "$tools" "$out" lean -DmaxHeartbeats=4000000 -o "$out/$file.olean" "$file.lean") >&2 ||
    fail "$label does not accept $file"
}
finish_one() {
  finish_one_with "$SLEAN" "slean" "$@"
}
# check_again_with TOOLS OUT FILE: the kernel goes once more through what is in the finished file.
check_again_with() {
  local tools=$1 out=$2 file=$3
  run_lean "$tools" "$out" leanchecker "${file//\//.}" >&2 || fail "the checker does not accept $file"
}
check_again() {
  check_again_with "$SLEAN" "$@"
}
# imports FROM FILE: what the file imports from this folder.
imports() {
  sed -nE 's/^(public )?import ([A-Za-z.]+)$/\2/p' "$1/$2.lean" | tr . / |
    while read -r file; do [ ! -f "$1/$file.lean" ] || echo "$file"; done
}
# finish_with TOOLS LABEL GOAL FROM OUT JOBS FILE..: these files and all that they import from FROM are
# `built`, or `checked` as well. `make` does side by side what need not wait for each other, JOBS at a time.
finish_with() {
  local tools=$1 label=$2 goal=$3 from=$4 out=$5 jobs=$6 file import seen=' '
  shift 6
  mkdir -p "$out"
  {
    echo 'SHELL = /bin/bash'
    while [ $# -gt 0 ]; do
      file=$1
      shift
      [[ $seen != *" $file "* ]] || continue
      seen+="$file "
      echo "built: $out/$file.olean"
      for import in $(imports "$from" "$file"); do
        echo "$out/$file.olean: $out/$import.olean"
        set -- "$@" "$import"
      done
      printf '%s:\n\t@finish_one_with "%s" "%s" "%s" "%s" "%s"\n' "$out/$file.olean" "$tools" "$label" "$from" "$out" "$file"
      printf 'checked: %s\n%s: %s\n\t@check_again_with "%s" "%s" "%s"\n' "$out/$file.checked" "$out/$file.checked" "$out/$file.olean" "$tools" "$out" "$file"
    done
  } > "$out.make"
  make -s -O -f "$out.make" -j "$jobs" "$goal" >&2
}
finish() {
  finish_with "$SLEAN" "slean" "$@"
}
export -f say fail run_lean slean official_lean finish_one_with finish_one check_again_with check_again
export SLEAN LEAN LEAN_LIBRARIES

# Copy all compiled outputs for one module (`.olean`, `.olean.server`, `.olean.private`, `.ir`, etc.),
# excluding `.checked` markers, and set writable permissions in the destination workspace.
copy_module_outputs() {
  local src_dir=$1 dst_dir=$2 mod=$3 f
  mkdir -p "$(dirname "$dst_dir/$mod")"
  for f in "$src_dir/$mod".olean* "$src_dir/$mod".ir* "$src_dir/$mod".ilean; do
    [ -f "$f" ] || continue
    cp "$f" "$dst_dir/$(dirname "$mod")/"
    chmod u+w "$dst_dir/$(dirname "$mod")/$(basename "$f")"
  done
  touch "$dst_dir/$mod.olean"
}

# Seed unchanged clean `.olean*`/`.ir*` outputs from a verified bundle into `out` when a file and all of
# its transitive local imports match `bundle/sources.sha256`.
seed_unchanged() {
  local bundle=$1 from=$2 out=$3
  declare -A bundle_src=() cur_src=() clean_ok=()
  while IFS=$'\t' read -r sum mod; do
    bundle_src[$mod]=$sum
  done < "$bundle/sources.sha256"
  while IFS=$'\t' read -r sum mod; do
    cur_src[$mod]=$sum
  done < <(
    cd "$from"
    find "$Crate" Claims Proofs -name '*.lean' -type f 2>/dev/null | LC_ALL=C sort | sed 's|^\./||' | while read -r rel; do
      printf '%s\t%s\n' "$(sha256sum "$rel" | cut -d' ' -f1)" "${rel%.lean}"
    done
  )
  # Only seed modules in $Crate/ (Types, Funs, FunsExternal) whose source and imports are identical.
  local mod imp ok
  for mod in "$Crate/Types" "$Crate/FunsExternal" "$Crate/Funs"; do
    [ -n "${cur_src[$mod]:-}" ] || continue
    [ "${cur_src[$mod]}" = "${bundle_src[$mod]:-}" ] || continue
    [ -f "$bundle/built/$mod.olean" ] || continue
    ok=1
    for imp in $(imports "$from" "$mod"); do
      [ "${clean_ok[$imp]:-0}" = 1 ] || { ok=0; break; }
    done
    if [ "$ok" = 1 ]; then
      clean_ok[$mod]=1
      copy_module_outputs "$bundle/built" "$out" "$mod"
      touch "$out/$mod.checked"
    fi
  done
}

# side_by_side COMMAND WHAT..: COMMAND for each WHAT, `jobs` of them at a time. Fails if one fails, once
# all that were begun have ended. Not to be used before `||` or in an `if`: `set -e` would not hold in
# the commands.
side_by_side() {
  local command=$1 what bad=0 pids=()
  shift
  for what; do
    if [ "${#pids[@]}" -ge "$jobs" ]; then
      wait "${pids[0]}" || bad=1
      pids=("${pids[@]:1}")
    fi
    [ "$bad" = 0 ] || break
    "$command" "$what" &
    pids+=("$!")
  done
  for what in "${pids[@]}"; do wait "$what" || bad=1; done
  return "$bad"
}
files() { (cd "$1" && find "$2" -name '*.lean' | LC_ALL=C sort | sed 's/\.lean$//'); }
modules() { local IFS=,; local all="$*"; echo "${all//\//.}"; }
mapfile -t claims < <(files "$proofs" Claims)
mapfile -t proofs_ < <(files "$proofs" Proofs)

# Common external-function check with the selected Lean toolchain.
check_external_with() {
  local tools=$1 built_dir=$2
  say "comparing what is said of Rust's own functions with Rust"
  run_lean "$tools" "$built_dir" lean --run "$proofs/External.lean" > "$work/external.lean.txt" ||
    { cat "$work/external.lean.txt" >&2; fail "External.lean does not run"; }
  rustc --edition 2024 -o "$work/external" "$proofs/external.rs" >&2
  "$work/external" > "$work/external.rust.txt"
  diff "$work/external.rust.txt" "$work/external.lean.txt" >&2 || fail "$Crate/FunsExternal.lean is not what Rust does"
  mapfile -t external < <(sed -nE 's/^\/-- `([^`]*)`.*$/\1/p' "$proofs/$Crate/FunsExternal.lean")
  [ "${#external[@]}" = "$(grep -c '^def ' "$proofs/$Crate/FunsExternal.lean")" ] ||
    fail "$Crate/FunsExternal.lean does not say what each function is"
  for function in "${external[@]}"; do
    [ "$(grep -c "^$function " "$work/external.rust.txt")" -ge 2 ] || fail "external.rs says too little of $function"
  done
}

# look_with TOOLS OUT MODULES LINE..: a line for each theorem, with its name and its outcome.
look_with() {
  local tools=$1 out=$2
  shift 2
  run_lean "$tools" "$out" lean --run "$root/conformance/Check.lean" "$@"
}
look() {
  look_with "$SLEAN" "$@"
}

# Official-only mode: verify tool identity, re-translate, build & check from source with official Lean 4.36.0.
if [[ $mode == official ]]; then
  verify_official "$LEAN"
  say "translating the Rust code"
  conformance/translate.sh "$crate" "$work/translated"
  for file in Types Funs FunsExternal_Template; do
    diff -u "$proofs/$Crate/$file.lean" "$work/translated/$Crate/$file.lean" >&2 ||
      fail "$Crate/$file.lean is not what the Rust code says now: run conformance/translate.sh $crate $crate/proofs"
  done
  official_built=$work/official
  say "building with official Lean, and checking the finished files"
  SECONDS=0
  finish_with "$LEAN" "official Lean" checked "$proofs" "$official_built" "$jobs" "${claims[@]}" "${proofs_[@]}"
  say "official Lean took $SECONDS s"
  external=()
  check_external_with "$LEAN" "$official_built"
  look_with "$LEAN" "$official_built" "$(modules "${proofs_[@]}")" "${proved[@]}" > "$work/official.lines" ||
    fail "not every listed theorem is proved"
  wanted=$(printf 'lean\t%s\n' "${proved[@]}" | LC_ALL=C sort)
  diff <(echo "$wanted") <(LC_ALL=C sort "$work/official.lines") >&2 || fail "what evidence.tsv lists is not what was shown"
  if [ -n "${PROVE_EXPORT_BUNDLE:-}" ]; then
    export_bundle "$official_built" "$PROVE_EXPORT_BUNDLE" official
  fi
  printf 'prove-lean.sh\tofficial-%s\tok\n' "$crate"
  exit 0
fi

# Refuted-only mode: strictly verify clean bundle and reuse read-only clean outputs.
built=$work/built
: > "$work/lines"
external=()
REFUTE_TOOLS=${SLEAN:-}
REFUTE_LABEL="slean"
if [[ $mode == refuted ]]; then
  : "${PROVE_CLEAN_BUNDLE:?PROVE_CLEAN_BUNDLE is required for refuted mode}"
  BUNDLE_TOOLCHAIN=
  verify_bundle "$PROVE_CLEAN_BUNDLE" yes
  if [[ $BUNDLE_TOOLCHAIN == official ]]; then
    REFUTE_TOOLS=$LEAN
    REFUTE_LABEL="official Lean"
  else
    REFUTE_TOOLS=$SLEAN
    REFUTE_LABEL="slean"
  fi
  mkdir -p "$built"
  cp -a "$PROVE_CLEAN_BUNDLE/built/." "$built/"
  chmod -R a-w "$built"
else
  say "translating the Rust code"
  conformance/translate.sh "$crate" "$work/translated"
  for file in Types Funs FunsExternal_Template; do
    diff -u "$proofs/$Crate/$file.lean" "$work/translated/$Crate/$file.lean" >&2 ||
      fail "$Crate/$file.lean is not what the Rust code says now: run conformance/translate.sh $crate $crate/proofs"
  done

  if [ "$part" = 1 ]; then
    if [ -n "${PROVE_SEED_BUNDLE:-}" ]; then
      verify_bundle "$PROVE_SEED_BUNDLE" no
      seed_unchanged "$PROVE_SEED_BUNDLE" "$proofs" "$built"
    fi
    say "building with slean, and checking the finished files"
    SECONDS=0
    finish checked "$proofs" "$built" "$jobs" "${claims[@]}" "${proofs_[@]}"
    say "this took $SECONDS s"

    check_external_with "$SLEAN" "$built"

    look "$built" "$(modules "${proofs_[@]}")" "${proved[@]}" > "$work/lines" ||
      fail "not every listed theorem is proved"

    if [ -n "${PROVE_EXPORT_BUNDLE:-}" ]; then
      export_bundle "$built" "$PROVE_EXPORT_BUNDLE" slean
    fi

    # In `default` mode, if official LEAN is also provided (e.g. local run or independent savefile job),
    # independently compile and check all positive proofs with official Lean 4.36.0 too.
    if [[ $mode == default && -n "${LEAN:-}" && -z "${PROVE_SKIP_OFFICIAL:-}" ]]; then
      verify_official "$LEAN"
      official_built=$work/official
      say "building with official Lean, and checking the finished files"
      SECONDS=0
      finish_with "$LEAN" "official Lean" checked "$proofs" "$official_built" "$jobs" "${claims[@]}" "${proofs_[@]}"
      say "official Lean took $SECONDS s"
      look_with "$LEAN" "$official_built" "$(modules "${proofs_[@]}")" "${proved[@]}" > "$work/official.lines" ||
        fail "official Lean: not every listed theorem is proved"
      diff <(LC_ALL=C sort "$work/lines") <(LC_ALL=C sort "$work/official.lines") >&2 ||
        fail "official Lean and slean disagreed on proved theorems"
    fi
  else
    # Only what the wrong proofs need of the code as it is.
    mapfile -t needed < <(for name in "${defects[@]}"; do imports "$proofs" "Refuted/$name"; done)
    finish built "$proofs" "$built" "$jobs" "${needed[@]}"
  fi
fi

# Each defect still gets a fresh copy, translation and output directory.
translate_defect() {
  local name=$1 defect=$proofs/Refuted/$1.patch
  local began=$SECONDS
  mkdir -p "$work/$name/crate"
  cp -r "$crate/src" "$crate/Cargo.toml" "$work/$name/crate"
  [ ! -e "$crate/proofs/left-out" ] || { mkdir "$work/$name/crate/proofs"; cp "$crate/proofs/left-out" "$work/$name/crate/proofs"; }
  printf '\n[workspace]\n' >> "$work/$name/crate/Cargo.toml"
  patch -s -F0 -p1 -d "$work/$name/crate" < "$defect" >&2 || fail "$name.patch does not fit the Rust code"
  UNREAD=yes conformance/translate.sh "$work/$name/crate" "$work/$name/lean"
  say "translating $name took $((SECONDS - began)) s"
}

# refute NAME: check its own translation in an isolated workspace, then demand refusal for the unchanged code.
refute() {
  local name=$1 theorem lines=()
  local began=$SECONDS
  say "the Rust code with the defect $name"
  cp "$proofs/$Crate/FunsExternal.lean" "$work/$name/lean/$Crate"
  cp -r "$proofs/Claims" "$proofs/Proofs" "$proofs/Refuted" "$work/$name/lean"
  mkdir -p "$work/$name/out"
  # Reuse read-only verified clean Types/FunsExternal into the isolated mutant output dir when byte-identical.
  if cmp -s "$proofs/$Crate/Types.lean" "$work/$name/lean/$Crate/Types.lean" && [ -f "$built/$Crate/Types.olean" ]; then
    copy_module_outputs "$built" "$work/$name/out" "$Crate/Types"
    if [ -f "$built/$Crate/FunsExternal.olean" ]; then
      copy_module_outputs "$built" "$work/$name/out" "$Crate/FunsExternal"
    fi
  fi
  finish_with "$REFUTE_TOOLS" "$REFUTE_LABEL" checked "$work/$name/lean" "$work/$name/out" 1 "Refuted/$name" ||
    fail "it is not proved that $name makes a claim false"
  # A theorem there says that a claim is false.
  while read -r theorem; do lines+=("${refuting[$theorem]}"); done < <(theorems_of "$name")
  look_with "$REFUTE_TOOLS" "$work/$name/out" "Refuted.$name" "${lines[@]}" > "$work/$name/lines" || fail "$name does not refute its claim"
  # The files are there, so what it is refused for is the proof. Refusal writes to an isolated scratch dir.
  mkdir -p "$work/$name/refuse"
  if (cd "$proofs" && run_lean "$REFUTE_TOOLS" "$built" lean -DmaxHeartbeats=4000000 -o "$work/$name/refuse/$name.olean" "Refuted/$name.lean") > "$work/$name/refused" 2>&1; then
    fail "$name is also refuted for the code as it is"
  fi
  grep -q "Refuted/$name.lean:.*error" "$work/$name/refused" || { cat "$work/$name/refused" >&2; fail "$name: refused for another reason"; }
  say "checking $name and its refusal took $((SECONDS - began)) s"
}

one_defect() {
  translate_defect "$1"
  refute "$1"
}

# In the rules crate, Aeneas took about a minute alongside other work
# and six seconds alone. Keep the same workers for the subsequent proofs.
if [[ $crate == rules ]] && ((jobs > 1 && ${#defects[@]} > 1)); then
  for name in "${defects[@]}"; do translate_defect "$name"; done
  side_by_side refute "${defects[@]}"
else
  side_by_side one_defect "${defects[@]}"
fi
for name in "${defects[@]}"; do cat "$work/$name/lines"; done >> "$work/lines"

# What was asked for, and nothing less.
wanted=$({
  if [[ $mode == slean-clean || ( $mode == default && $part == 1 ) ]]; then
    printf 'lean\t%s\n' "${proved[@]}"
  fi
  for name in "${defects[@]}"; do theorems_of "$name"; done | while read -r name; do printf 'lean\t%s\n' "${refuting[$name]}"; done
} | LC_ALL=C sort)
diff <(echo "$wanted") <(LC_ALL=C sort "$work/lines") >&2 || fail "what evidence.tsv lists is not what was shown"
cat "$work/lines"
[ "${#external[@]}" = 0 ] || printf 'lean\t%s\tok\n' "${external[@]}"
if [[ $mode == default && $part == 1 && -n "${LEAN:-}" && -z "${PROVE_SKIP_OFFICIAL:-}" ]]; then
  printf 'prove-lean.sh\tofficial-%s\tok\n' "$crate"
fi
