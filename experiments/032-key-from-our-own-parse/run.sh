#!/usr/bin/env bash
#
# Does the key move exactly when the object moves - and what does it cost?
#
# THE QUESTION THIS ANSWERS IS THE ONE THE COMPILER WAS WRITTEN FOR.
# 030 measured a standalone extractor and found the floor is the ceiling: a
# separate tool parses the unit a SECOND time, and that parse alone is 78-94%
# of a compile, against a bar of 77%. 031 got inside the compile as a clang
# plugin and paid 8-13%, after a two-hour 941 MB build of LLVM. Both of those
# measured somebody else's compiler. This measures ours, where the walk and the
# code generator read the same tree, so there is no second parse to pay for.
#
# Two things are measured here, and they are not the same thing:
#
#   D, the cost       - `cc -c` against `cc -c --publish`, alternating within
#                       each round so a machine that gets slower halfway
#                       through cannot be mistaken for a result (022).
#   CORRECTNESS       - for each mutation of a header, the key must move for
#                       exactly the units whose OBJECT BYTES move. A unit whose
#                       object changed and whose key did not is a MISSED
#                       CHANGE: the catalogue would hand back an object built
#                       against a layout that no longer exists. That is the
#                       failure this whole project exists to avoid, and it is
#                       the only one of the four outcomes that is fatal.
#
# The positive control is M2. A mutation that moves no object proves nothing
# about a key that did not move either, so if M2 moves no object the run
# ABORTS rather than reporting four green columns.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
# RELEASE, not debug. This harness used the debug binary, and its cost table
# was measured against it: a compile of `idna.c` took 2465 ms there against
# 151 ms for the same work in a release build, so every D/C figure it
# published had a denominator inflated by an order of magnitude. 038 found
# that by measuring both. The walk itself is nearly the same in either build,
# so the ratio moved from 1.2-4.1% to 2.3-11.5% when the denominator stopped
# being a debug artefact.
L=${L:-/tmp/librarian-target/release/librarian}
TREE=${TREE:-/mnt/c/Development/repos/reference/libuv}
W=${W:-/tmp/librarian-032}
ROUNDS=${ROUNDS:-7}

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$L" ] || die "no librarian at $L"
echo "binary: $L"
case "$L" in
  */debug/*) echo "WARNING: this is a DEBUG build. Every cost figure below has a denominator an order of magnitude larger than a release build's, which is how this harness came to publish 1.2-4.1% for a walk that is 2.3-11.5% of a real compile. The correctness columns are unaffected.";;
esac
[ -d "$TREE" ] || die "no tree at $TREE"
command -v cc >/dev/null 2>&1 || die "no cc, which the timing helper needs"

rm -rf "$W"; mkdir -p "$W" || die "cannot create $W"

# The reference checkout is READ-ONLY - every repository here except this one
# is - so the mutations are applied to a copy.
mkdir -p "$W/tree"
# Without .git: the mutations are undone from a kept copy of each header
# rather than by `git checkout`, so the copy does not need the history and
# does not take a minute to make.
(cd "$TREE" && tar cf - --exclude=.git include src) | (cd "$W/tree" && tar xf -)   || die "cannot copy the tree"
T=$W/tree
mkdir -p "$W/pristine"
cp "$T/include/uv.h" "$W/pristine/uv.h"
cp "$T/include/uv/unix.h" "$W/pristine/unix.h"
cp "$T/src/uv-common.h" "$W/pristine/uv-common.h"
cp "$T/src/queue.h" "$W/pristine/queue.h"
restore() {
  cp "$W/pristine/uv.h" "$T/include/uv.h"
  cp "$W/pristine/unix.h" "$T/include/uv/unix.h"
  cp "$W/pristine/uv-common.h" "$T/src/uv-common.h"
  cp "$W/pristine/queue.h" "$T/src/queue.h"
}

mapfile -t SYS < <(bash "$ROOT/src/cc/sysinclude.sh")
[ "${#SYS[@]}" -gt 0 ] || die "the toolchain reported no system include path"
FLAGS=("${SYS[@]}" -I "$T/include" -I "$T/src"
       -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)

# The units that compile at all. A unit this compiler cannot compile tells us
# nothing about the key, so the denominator is stated rather than implied.
UNITS=()
for f in "$T"/src/*.c "$T"/src/unix/*.c; do
  [ -f "$f" ] || continue
  if timeout 60 "$L" cc -c -o /dev/null "${FLAGS[@]}" "$f" >/dev/null 2>&1; then
    UNITS+=("$f")
  fi
done
echo "######## $(basename "$TREE"): ${#UNITS[@]} units compile; the key is measured on those ########"
echo
[ "${#UNITS[@]}" -gt 0 ] || die "no unit compiles, so there is nothing to measure"

# snapshot <dir> - the object hash and the key of every unit.
# SHARE=1 TAKES EVERY SNAPSHOT IN ONE PROCESS WITH THE SHELF ON, which puts
# experiment 039's cache of preprocessed includes under this gate rather than
# only under its own. 039 proves the shelf produces identical objects and keys
# on an unmutated tree; this proves the keys still MOVE correctly when a header
# changes under it, which is the property a cache of preprocessed output is most
# likely to break.
SHARE=${SHARE:-0}
snapshot() {
  local into=$1
  mkdir -p "$into"
  local f b
  if [ "$SHARE" = 1 ]; then
    if "$L" cc-batch --obj "$into" --rows "$into" --share-headers \
         --flags "${FLAGS[@]}" --sources "${UNITS[@]}" >"$into/batch" 2>&1; then
      for f in "${UNITS[@]}"; do
        b=$(basename "$f" .c)
        printf '%s\t%s\t%s\n' "$b" \
          "$(sha256sum "$into/$b.o" | cut -d' ' -f1)" \
          "$(grep '^KEY' "$into/$b.rows" | cut -f2)" >> "$into/state"
      done
      return
    fi
    # Not fatal and not hidden: the batch stops at the first unit it cannot
    # compile, so a mutation that breaks one unit falls back to the per-unit
    # path, which records that unit as FAILED and keeps the rest.
    echo "NOTE: the shared-header batch failed for $(basename "$into"); falling back to one process per unit" >&2
    sed -n '1,3p' "$into/batch" >&2
  fi
  for f in "${UNITS[@]}"; do
    b=$(basename "$f" .c)
    if ! timeout 60 "$L" cc -c -o "$into/$b.o" --publish "$into/$b.rows" \
         "${FLAGS[@]}" "$f" >/dev/null 2>"$into/$b.err"; then
      # A unit that compiled before a mutation and not after it is a finding of
      # its own, not something to average away.
      printf '%s\tFAILED\tFAILED\n' "$b" >> "$into/state"
      continue
    fi
    printf '%s\t%s\t%s\n' "$b" \
      "$(sha256sum "$into/$b.o" | cut -d' ' -f1)" \
      "$(grep '^KEY' "$into/$b.rows" | cut -f2)" >> "$into/state"
  done
}

mkdir -p "$W/base"; : > "$W/base/state"
snapshot "$W/base"
echo "baseline taken: $(grep -c . "$W/base/state") units"
echo

# compare <name> <dir> - the four outcomes, and the fatal one named.
compare() {
  local name=$1 dir=$2
  local both=0 neither=0 missed=0 wasted=0 broke=0
  local b obase okey nbase nkey
  while IFS=$'\t' read -r b obase okey; do
    nbase=$(awk -F'\t' -v k="$b" '$1 == k { print $2 }' "$dir/state")
    nkey=$(awk -F'\t' -v k="$b" '$1 == k { print $3 }' "$dir/state")
    if [ "$nbase" = "FAILED" ] || [ -z "$nbase" ]; then
      broke=$((broke + 1))
      continue
    fi
    local ochg=0 kchg=0
    [ "$obase" = "$nbase" ] || ochg=1
    [ "$okey" = "$nkey" ] || kchg=1
    if [ "$ochg" = 1 ] && [ "$kchg" = 1 ]; then both=$((both + 1))
    elif [ "$ochg" = 0 ] && [ "$kchg" = 0 ]; then neither=$((neither + 1))
    elif [ "$ochg" = 1 ]; then
      missed=$((missed + 1))
      echo "    MISSED CHANGE: $b - object moved, key did not" >> "$W/missed.txt"
    else wasted=$((wasted + 1))
    fi
  done < "$W/base/state"
  printf '  %-34s object+key %3d   neither %3d   MISSED %3d   wasted %3d   broke %3d\n' \
    "$name" "$both" "$neither" "$missed" "$wasted" "$broke"
  echo "$both $missed" > "$dir/summary"
}

mutate_and_compare() {
  local name=$1 dir=$W/$2
  rm -rf "$dir"; mkdir -p "$dir"
  snapshot "$dir"
  compare "$name" "$dir"
}

echo "Each mutation, against the baseline:"
echo

# NOTE ON THE PATTERNS: none of them is anchored to the end of the line. The
# reference checkout lives on a Windows filesystem with CRLF line endings, so
# `{$` matches nothing - the `$` sits after a carriage return. Every mutation
# therefore checks that its own pattern took, and M2's check is what caught
# this: it aborted the run instead of reporting that no object moved and no key
# moved, which would have looked like a pass.

# ---- M1: a declaration nothing uses -------------------------------------
# Nothing may change. A key that moves here is the defect that rebuilds the
# world because somebody added a line to a shared header - which is exactly
# what 029's R/S of 60/262 was measuring the cost of.
printf '\ntypedef int librarian_unused_t;\n' >> "$T/include/uv.h"
mutate_and_compare "M1 an unused declaration added" m1
restore

# ---- M2: a field's offset (the positive control) ------------------------
# `uv_buf_t` is used everywhere, and a field in front of `base` moves every
# other field. Every unit that touches one must rebuild.
sed -i 's|typedef struct uv_buf_t {|typedef struct uv_buf_t {\n  int librarian_pad;|' \
  "$T/include/uv/unix.h"
grep -q librarian_pad "$T/include/uv/unix.h" || die "M2's pattern changed nothing"
mutate_and_compare "M2 a field added to uv_buf_t" m2
read -r m2_both m2_missed < "$W/m2/summary"
restore
[ "$m2_both" -gt 0 ] || die "M2 moved no object: the positive control failed, \
so nothing this run reports about a key that did not move means anything"

# ---- M3: an enum constant's value ---------------------------------------
# 017's defect: a unit cites `UV_RUN_DEFAULT` and the enum's own name appears
# nowhere in it, so a key built from tags alone cannot see this.
sed -i 's/UV_RUN_DEFAULT = 0,/UV_RUN_DEFAULT = 5,/' "$T/include/uv.h"
grep -q "UV_RUN_DEFAULT = 5" "$T/include/uv.h" || die "M3's pattern changed nothing"
mutate_and_compare "M3 an enum constant's value" m3
restore

# ---- M4: a comment ------------------------------------------------------
# Nothing may change, and this is the cheapest way to catch a key that has a
# file position in it - the defect this repository has now found four times.
printf '\n/* librarian: a comment, and nothing else */\n' >> "$T/include/uv.h"
mutate_and_compare "M4 a comment added" m4
restore

# ---- M5: a function's return type ---------------------------------------
sed -i 's|UV_EXTERN int uv_run(uv_loop_t[*]|UV_EXTERN long uv_run(uv_loop_t*|' \
  "$T/include/uv.h"
grep -q "long uv_run" "$T/include/uv.h" || die "M5's pattern changed nothing"
mutate_and_compare "M5 uv_run's return type" m5
restore

# ---- M6: a parameter type of a function units CALL ----------------------
# This is the mutation that probes the hardest case. A unit's dependence on
# `uv__malloc`'s prototype exists ONLY in the body of a function: there is no
# declaration of the unit's own that mentions it. A key seeded from a unit's
# declarations cannot see that, and `size_t` becoming `double` changes every
# caller's code - the argument moves to an SSE register. If any caller's object
# moves and its key does not, the key is seeded from the wrong thing.
#
# M5 was meant to test this and does not: `uv_run` is called by no unit that
# compiles here, only defined by one, and this compiler does not yet diagnose a
# definition that conflicts with an earlier declaration - so the definition's
# own signature governs the code and nothing moved. A mutation that moves no
# object proves nothing, which is why M5's row is reported and not counted.
sed -i 's|void[*] uv__malloc(size_t size);|void* uv__malloc(double size);|'   "$T/src/uv-common.h"
grep -q "uv__malloc(double" "$T/src/uv-common.h" || die "M6's pattern changed nothing"
mutate_and_compare "M6 a called function's parameter" m6
cp "$W/pristine/uv-common.h" "$T/src/uv-common.h"

# ---- M7: a macro's body -------------------------------------------------
# A MACRO IS NOT A DECLARATION and appears nowhere in the published surface.
# `uv__is_closing` is expanded by many units, and dropping a flag from it
# changes the code every one of them emits. If the key is built from
# declarations alone it cannot move here, which would be a missed change of the
# plainest kind: the header changed, the object changed, and the catalogue
# would hand back the old one.
sed -i 's|(((h)->flags \& (UV_HANDLE_CLOSING \| UV_HANDLE_CLOSED)) != 0)|(((h)->flags \& (UV_HANDLE_CLOSING)) != 0)|'   "$T/src/uv-common.h"
grep -q "UV_HANDLE_CLOSING)) != 0)" "$T/src/uv-common.h" || die "M7's pattern changed nothing"
mutate_and_compare "M7 a macro's body" m7
cp "$W/pristine/uv-common.h" "$T/src/uv-common.h"

# ---- M8: an inline function's body, in a header -------------------------
# THE MUTATION NONE OF THE SEVEN ABOVE PERFORMS, and the one that was missing.
#
# A function DEFINED in a header is compiled into every unit that includes it,
# so its body is part of what that header publishes. Every mutation above
# changes a declaration, a macro or a layout; none changes a body. So the
# published rendering could omit bodies entirely and this gate would pass,
# which it did - seven clean rows, and
# [038](../038-wiring-the-own-parse-key/RESULT.md) then found 4 units served
# from the shelf with stale objects the moment the route met real history. The
# commit was `9bfe869b`, and it edits `src/queue.h`: ten `static inline`
# functions.
#
# `uv__queue_empty` returns whether a queue is empty. Making it compare
# against `prev` instead of `next` is the same signature, the same storage
# class, the same types - and different code in every unit that calls it.
sed -i 's|return q == q->next;|return q == q->prev;|'   "$T/src/queue.h"
grep -q "return q == q->prev;" "$T/src/queue.h" || die "M8's pattern changed nothing"
mutate_and_compare "M8 an inline function's body" m8
cp "$W/pristine/queue.h" "$T/src/queue.h"

# M8 is a positive control of its own, and it is reported as one. If no object
# moves here then libuv's units do not call `uv__queue_empty` in this
# configuration and the row below says nothing about bodies either way - the
# same trap M5 fell into, named rather than averaged away.
m8_both=$(cut -d' ' -f1 "$W/m8/summary" 2>/dev/null || echo 0)
if [ "${m8_both:-0}" = 0 ]; then
  echo "    M8 moved no object: this configuration does not call"
  echo "    uv__queue_empty, so M8 proves nothing about bodies here."
fi

echo
if [ -s "$W/missed.txt" ]; then
  echo "MISSED CHANGES - the fatal outcome:"
  cat "$W/missed.txt"
else
  echo "No missed change in any mutation: every unit whose object moved had a"
  echo "key that moved with it."
fi

# ---- D, the cost --------------------------------------------------------
echo
echo "######## what the key costs, on the units that compile ########"
echo
TIMEIT=$ROOT/experiments/030-publish-cost/timeit.c
[ -f "$TIMEIT" ] || die "no timeit.c at $TIMEIT"
cc -O2 -o "$W/timeit" "$TIMEIT" || die "cannot build the timing helper"

printf '  %-22s %8s %8s %8s\n' unit compile "+key" "D/C"
# The median of several rounds, and the two measurements alternate INSIDE each
# round: measuring all of one and then all of the other attributes a change in
# the machine to the change in the command.
for u in fs-poll.c loop-watcher.c poll.c signal.c tcp.c; do
  f=$T/src/unix/$u
  [ -f "$f" ] || f=$T/src/$u
  [ -f "$f" ] || continue
  timeout 60 "$L" cc -c -o /dev/null "${FLAGS[@]}" "$f" >/dev/null 2>&1 || continue
  : > "$W/c"; : > "$W/p"
  for _ in $(seq "$ROUNDS"); do
    "$W/timeit" "$L" cc -c -o "$W/t.o" "${FLAGS[@]}" "$f" >> "$W/c"
    "$W/timeit" "$L" cc -c -o "$W/t.o" --publish "$W/t.rows" "${FLAGS[@]}" "$f" \
      >> "$W/p"
  done
  for s in c p; do
    bad=$(awk '$1 <= 0 { n++ } END { print n+0 }' "$W/$s")
    [ "$bad" = "0" ] || die "$bad non-positive sample(s) for $u: a failed child \
or a clock step. Nothing is reported from a run that contains one."
  done
  cm=$(sort -n "$W/c" | awk '{v[NR]=$1} END {print v[int((NR+1)/2)]}')
  pm=$(sort -n "$W/p" | awk '{v[NR]=$1} END {print v[int((NR+1)/2)]}')
  printf '  %-22s %7s %7s %7s\n' "$u" "$cm" "$pm" \
    "$(awk -v a="$cm" -v b="$pm" 'BEGIN { if (a > 0) printf "%.1f%%", (b-a)*100/a; else print "?" }')"
done

echo
echo "  The bar is 0.77 of a compile: identity pays when D < C(1 - R/S), and"
echo "  029 measured R/S as 60/262 over libuv's shared-header commits."
