#!/usr/bin/env bash
# equal.sh [NAME...]: proves that a function of the C++ server and a rule in rules/ give the same for
# every input, or shows an input for which they do not. Without a name, all of them.
#
#   conformance/equal/src/NAME.c    calls the C++ function
#   conformance/equal/src/NAME.rs   calls both, with inputs of which nothing is known
#
# The C++ text is taken out of src/ with the patches of compat/ each time, with all types, variables
# and functions that it needs: equal/src/main.rs. That this cut is right is seen in the machine code:
# the same compiler has to make the same of each function in the cut and in the whole file.
#
# Prints a line for each proof, as evidence.tsv has them. Each `// WRONG name: SED` in NAME.c is a fault
# that sed puts into the C++ text, and that a proof has to notice: one that passes without it.
# For an expensive group, `// WRONG name proof: SED` names the proof that must notice this fault.
# It has to be among those that just passed on the unchanged code.
#
# PROVE_PART="2 3" does the second of three parts, so that several machines can share the work. How long
# each pair takes is in equal/seconds.tsv. This says at the end of each how long it took.
#
# PROVE=no only makes the cuts, in a minute and without Kani: a patch that lets one of these functions
# call another one shows here.
#
# Each `// PART FILE: SOURCE /FROM/,/TO/` in NAME.c is a stretch of a long function of the server, from one
# line to another, that goes into FILE as it is. NAME.c includes it where a function of its own begins.
#
# A `double` is more than Kani can calculate with for every number. Each `// EVERY int VAR: THEIRS = OURS`
# in NAME.c is an expression of the server that gives an `int` by way of one, and the same in whole
# numbers. The compiler of the server tries both for each `int` that there is, and Kani then gets ours,
# for the proofs as for each fault.
set -euo pipefail
cd "$(dirname "$0")/.."
here=$PWD/conformance/equal
out=${CARGO_TARGET_DIR:-$PWD/target}/equal
rm -rf "$out"
mkdir -p "$out/patched/src"
cp src/*.c src/*.h "$out/patched/src"
# Quoted includes look beside the proof first. A pair called limits.c would
# stand in for the server's limits.c in the proof of recovery.
for file in "$here"/src/*.c; do
  if [ -e "$out/patched/src/${file##*/}" ]; then
    echo "$file hides a source file of the server" >&2
    exit 1
  fi
done
cp src/Makefile "$out/patched/src"
# In a checkout, git leaves out files that it thinks are elsewhere. This hides it.
(cd "$out/patched" && GIT_CEILING_DIRECTORIES=$out git apply --whitespace=nowarn "$here"/../../compat/*.patch) \
  2>&1 | { grep -v 'has type 100755, expected 100644$' >&2 || true; }
# Some headers can be read only once, and a function may need two files of the server.
sed -i '1i #pragma once' "$out"/patched/src/*.h

cargo build -q -p equal --bin cut
cut=${CARGO_TARGET_DIR:-$PWD/target}/debug/cut
# Only for `#include "..."`: the server has a limits.h of its own, and so has the system.
includes=(-iquote "$out/patched/src" -include "$here/anybody.h")

# The machine code of each function, without what depends on its place in the file, and with the names
# as C has them: a class that can be read as a number has an operator for it, and in C a function. Each
# function is for itself, as the one of a class stands elsewhere in the file.
code() {
  objdump -d -r -C --no-show-raw-insn "$1" |
    sed -E 's/(\w+)::operator int\(\) const/\1_as_int/g; s/(\w+)::(\w+)/\1_\2/g; s/\([^()]*\)([>+-])/\1/g; s/^ *[0-9a-f]+:\t/\t/; s/^[0-9a-f]+ </</; s/\t[0-9a-f]+: R_/\tR_/
      s/\b[0-9a-f]+ </</g; s/(\.LC|\.rodata|\.text)[^ ]*/\1/' |
    awk '/^Disassembly/ { name = "" }
      /^<.*>:$/ { name = substr($0, 2, length($0) - 3); next }
      NF && name != "" { print name "\t" $0 }' |
    LC_ALL=C sort -s -t $'\t' -k1,1
}

prove() { # NAME FILE.c [ARGUMENTS OF KANI...]
  if grep -q '^use game::' "$here/src/$1.rs"; then set -- "$@" --features game; fi
  conformance/kani.sh equal -Z c-ffi --c-lib "$2" "${@:3}"
}

# The arguments of Kani for the proofs of NAME.rs without those that are wrong on purpose: these fail with
# a fault and without it, so what they say of one is nothing.
sound() {
  awk -v name="$1" '
    /^#\[kani::proof\]/ { proof = 1; wrong = 0 }
    /^#\[kani::should_panic\]/ { wrong = 1 }
    /^fn / && proof { sub(/\(.*/, "", $2); if (!wrong) print "--harness\n" name "::" $2; proof = 0 }
  ' "$here/src/$1.rs"
}

# The names that are for PART of PARTS. The longest come first, and each goes to the part that has the
# least to do so far. One without a number is taken for a minute.
share() { # PART PARTS NAME...
  printf '%s\n' "${@:3}" |
    awk -F'\t' 'NR == FNR { if (FNR > 1) takes[$1] = $2; next }
      { print ($1 in takes ? takes[$1] "\t" $1 : "60\t" $1) }' "$here/seconds.tsv" - |
    LC_ALL=C sort -t $'\t' -k1,1nr -k2,2 |
    awk -F'\t' -v part="$1" -v parts="$2" '
      { least = 1
        for (i = 2; i <= parts; i++) if (has[i] + 0 < has[least] + 0) least = i
        has[least] += $1 ? $1 : 60
        if (least == part) print $2 }'
}

bad=0
if [ $# = 0 ]; then
  for file in "$here"/src/*.c; do set -- "$@" "$(basename "$file" .c)"; done
fi
read -r part parts <<< "${PROVE_PART:-1 1}"
((part >= 1 && part <= parts)) || { echo "$0: there is no part $part of $parts" >&2; exit 2; }
names=$(share "$part" "$parts" "$@")
for name in $names; do
  began=$SECONDS
  own=$here/src/$name.c
  whole=$out/$name.whole
  while IFS= read -r stretch; do
    of=${stretch#*: } into=$out/patched/src/${stretch%%:*}
    sed -n "${of#* }p" "$out/patched/src/${of%% *}" > "$into"
    [ -s "$into" ] || { echo "$name: ${of%% *} has nothing like ${of#* }" >&2; exit 1; }
  done < <(sed -n 's|^// PART ||p' "$own")
  (cd "$here/src" && g++ -E -std=gnu++98 "${includes[@]}" "$name.c" -o "$whole.ii")
  "$cut" "$whole.ii" "$name.c" > "$out/$name.c" || { echo "$name: see above what is missing" >&2; bad=1; continue; }

  # Without -O: that looks at the whole file, and makes of the same text sometimes this, sometimes that.
  # The compiler also leaves less room on the stack where it has seen all functions that are called, and
  # those of a class stand elsewhere in the cut. Both the cut and the whole file are made with the same
  # options, so the comparison says as much as before.
  same=(-O0 -fno-inline -fno-stack-protector -fcf-protection=none -fno-asynchronous-unwind-tables \
    -fno-ipa-stack-alignment -fno-builtin -w -c)
  g++ -std=gnu++98 "${same[@]}" "$whole.ii" -o "$whole.o"
  g++ -x c++ "${same[@]}" "$out/$name.c" -o "$out/$name.o"
  code "$whole.o" > "$whole.code"
  code "$out/$name.o" > "$out/$name.code"
  # Of the whole file, only the functions that are in the cut.
  awk -F'\t' 'NR == FNR { cut[$1]; next } $1 in cut' "$out/$name.code" "$whole.code" > "$whole.same"
  if ! [ -s "$out/$name.code" ] || ! diff "$whole.same" "$out/$name.code" > "$out/$name.diff"; then
    echo "$name: the cut is not the function that the server has: $out/$name.diff" >&2
    bad=1
    continue
  fi
  [ "${PROVE:-}" != no ] || continue

  while IFS= read -r every; do
    var=${every%%:*} both=${every#*: }
    theirs=${both%% = *} ours=${both#* = }
    text=$(< "$out/$name.c")
    if [[ $text != *"$theirs"* ]]; then
      echo "$name: the C++ text has no $theirs" >&2
      exit 1
    fi
    printf '%s\n' "${text//"$theirs"/"($ours)"}" > "$out/$name.c"
    cat > "$out/$name.every.cc" <<EOF
#include <limits.h>
#include <stdio.h>
int main() {
  for (long n = INT_MIN; n <= INT_MAX; n++) {
    int $var = n;
    if (($theirs) != ($ours)) return printf("$name: $theirs is %d and not %d for %d\n", $theirs, $ours, $var), 1;
  }
}
EOF
    g++ -std=gnu++98 -O2 "$out/$name.every.cc" -o "$out/$name.every"
    "$out/$name.every" >&2
  done < <(sed -n 's|^// EVERY int ||p' "$own")

  if ! prove "$name" "$out/$name.c" --harness "$name::" 2> "$out/$name.log"; then
    bad=1
    cat "$out/$name.log" >&2
    grep -q '^Verification failed for' "$out/$name.log" || continue
    # Kani writes each value as a comment above its bytes, and only when it checks one proof at a time.
    PROVE_JOBS=1 prove "$name" "$out/$name.c" --harness "$name::" -Z concrete-playback --concrete-playback=print 2>&1 |
      awk '/^\/\/\/ Test generated for harness/ { harness = $NF }
        # It also gives an input for each `cover!`.
        /^\/\/\/ Check for/ { fails = !/`cover`/; if (fails) print "NOT EQUAL in " harness ", for:" }
        /^ *\/\/ / && fails { print "    " $2 }' >&2 || true
    echo "$name: these are the inputs in the order in which $name.rs asks for them" >&2
    continue
  fi

  mapfile -t sound < <(sound "$name")
  # Without one, Kani would take all, and what is wrong on purpose fails with every fault. It begins with
  # the last one in the file, and the first that fails says enough: so what takes long stands first.
  ((${#sound[@]})) || { echo "$name: no proof in it is meant to hold" >&2; bad=1; continue; }
  while IFS= read -r wrong; do
    read -r fault only <<< "${wrong%%:*}"
    check=("${sound[@]}")
    if [[ -n "$only" ]]; then
      if ! printf '%s\n' "${sound[@]}" | grep -Fxq -- "$name::$only"; then
        echo "$name: $only is not a proof of the unchanged code" >&2
        bad=1
        continue
      fi
      check=(--harness "$name::$only")
    fi
    sed -E "${wrong#*: }" "$out/$name.c" > "$out/$fault.c"
    if cmp -s "$out/$name.c" "$out/$fault.c"; then
      echo "$name: $fault changes nothing in the C++ text" >&2
      bad=1
    elif prove "$name" "$out/$fault.c" --fail-fast --exact "${check[@]}" > /dev/null 2> "$out/$fault.log" ||
      ! grep -q '^Failed Checks: assertion failed' "$out/$fault.log"; then
      cat "$out/$fault.log" >&2
      echo "$name: $fault is not noticed" >&2
      bad=1
    else
      printf 'kani\tequal::%s::%s\trefuted\n' "$name" "$fault"
    fi
  done < <(sed -n 's|^// WRONG ||p' "$own")
  echo "$name: $((SECONDS - began)) s" >&2
done
exit "$bad"
