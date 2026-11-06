#!/usr/bin/env bash
#
# Experiment 039 - item 4: share header state across the units of one build.
#
# WHAT 038 LEFT, AND WHY IT IS NOT YET A PLAN.
#
# 038 measured that the floor of a derivation - `uv.h`, `uv-common.h` and
# `unix/internal.h` and nothing else - is 132 ms against whole units of
# 126-162 ms, so 81-105% of every unit's derivation is work every other unit in
# the same build has already done. It then named the lever: lexing is
# context-free, a file's preprocessing tokens depend only on its bytes, so a
# cache from path to token stream is sound where a cache of expanded output
# would not be.
#
# THAT ARGUMENT IS ABOUT SOUNDNESS AND SAYS NOTHING ABOUT SIZE. If lexing is a
# tenth of preprocessing, a perfect token cache removes a tenth of a tenth of
# the build and the 81-105% stays where it is. Building it first and measuring
# afterwards is how 017 and 032 both came to publish a figure for work that was
# not the work they meant - so this measures first.
#
# Three numbers, and together they bound every cache of this shape:
#
#   WHERE PREPROCESSING'S TIME GOES   read, intern, lex, and what is left,
#                                     which is conditionals and expansion.
#                                     Counted by the preprocessor in itself
#                                     (`--stage-timing`), not differenced from
#                                     two wall times - 032 had to make that
#                                     change after a difference of two seconds
#                                     reported a negative cost.
#
#   HOW MUCH OF IT REPEATS            every file every unit opens, so the bytes
#                                     lexed over the whole build can be put
#                                     against the DISTINCT bytes. A cache can
#                                     only ever remove the difference.
#
#   THE BOUND                         (read + intern + lex) x the repeated
#                                     share, as a fraction of the whole build.
#                                     An upper bound, because it assumes a hit
#                                     is free, and reusing a token costs at
#                                     least a copy.
#
# It installs nothing, reads the toolchain and libuv read-only, and writes only
# under /tmp.
set -u

AOSP_RUST=${AOSP_RUST:-/home/geektrading/android/prebuilts/rust/linux-x86/1.88.0/bin}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
LIBUV=${LIBUV:-/mnt/c/Development/repos/reference/libuv}
WIN_CARGO=${WIN_CARGO:-/mnt/c/Users/user/.cargo}
BUILD=${BUILD:-/tmp/librarian-039-build}
OUT=${OUT:-/tmp/librarian-039}
REPS=${REPS:-3}

die() { echo "ABORTED: $*" >&2; exit 1; }

[ -x "$AOSP_RUST/cargo" ] || die "no cargo at $AOSP_RUST"
[ -d "$LIBUV/include" ] || die "no libuv checkout at $LIBUV"
command -v python3 >/dev/null 2>&1 || die "no python3"
command -v cc >/dev/null 2>&1 || command -v gcc >/dev/null 2>&1 \
  || die "no C linker on PATH; rustc needs one"

# 037's rule: ALWAYS re-staged and rebuilt, because a binary nobody rebuilt is
# a binary nobody checked. REUSE_BIN=1 is for iterating on the harness.
BIN="$BUILD/target/release/librarian"
if [ "${REUSE_BIN:-0}" = 1 ] && [ -x "$BIN" ]; then
  echo "=== REUSE_BIN=1: measuring the binary already at $BIN ==="
else
  rm -f "$BIN"
fi
if [ ! -x "$BIN" ]; then
  echo "=== building librarian for linux, offline ==="
  rm -rf "$BUILD/src"
  mkdir -p "$BUILD/src" "$BUILD/cargo"
  cp "$REPO/Cargo.toml" "$REPO/Cargo.lock" "$BUILD/src/" || die "cannot stage"
  cp -r "$REPO/src" "$BUILD/src/" || die "cannot stage src"
  if [ ! -d "$BUILD/cargo/registry/cache" ]; then
    mkdir -p "$BUILD/cargo/registry"
    cp -r "$WIN_CARGO/registry/cache" "$BUILD/cargo/registry/" 2>/dev/null
    cp -r "$WIN_CARGO/registry/index" "$BUILD/cargo/registry/" 2>/dev/null
  fi
  ( cd "$BUILD/src" \
    && CARGO_HOME="$BUILD/cargo" PATH="$AOSP_RUST:$PATH" \
       CARGO_TARGET_DIR="$BUILD/target" \
       cargo build --release --offline ) 2>&1 | tail -3 \
    || die "the offline build failed"
fi
[ -x "$BIN" ] || die "no binary at $BIN"
echo "librarian $(md5sum "$BIN" | cut -c1-12), built $(date -r "$BIN" '+%F %T')"

rm -rf "$OUT"; mkdir -p "$OUT/stage" "$OUT/headers" "$OUT/stage-9p" \
  || die "cannot create $OUT"

# THE TREE IS COPIED TO THE LOCAL DISK, and that is a correction rather than a
# convenience. The first run of this harness compiled libuv where it lives, on
# `/mnt/c`, which is a 9p mount: the same unit took 893 ms there against 100 ms
# on `/tmp`, and almost all of the difference was the include SEARCH - one stat
# per directory per `#include`, thousands of them. Every share this experiment
# is about would have been a measurement of a filesystem. The mount is kept as
# a named control below, because the size of that effect is worth writing down.
TREE=$OUT/tree
mkdir -p "$TREE"
(cd "$LIBUV" && tar cf - --exclude=.git include src) | (cd "$TREE" && tar xf -) \
  || die "cannot copy the tree"

mapfile -t SYS < <(bash "$REPO/src/cc/sysinclude.sh")
[ "${#SYS[@]}" -gt 0 ] || die "the toolchain reported no system include path"
FLAGS=("${SYS[@]}" -I "$TREE/include" -I "$TREE/src"
       -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)
WFLAGS=("${SYS[@]}" -I "$LIBUV/include" -I "$LIBUV/src"
        -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)

UNITS=()
for f in "$TREE"/src/*.c "$TREE"/src/unix/*.c; do
  [ -f "$f" ] || continue
  if timeout 60 "$BIN" cc -c -o /dev/null "${FLAGS[@]}" "$f" >/dev/null 2>&1; then
    UNITS+=("$f")
  fi
done
echo "######## Experiment 039: where preprocessing's time goes, and how much repeats ########"
echo "units:   ${#UNITS[@]} of libuv's own, the ones this compiler compiles"
echo "reps:    $REPS, and the MINIMUM of each field is taken - a minimum is the"
echo "         run least contaminated by whatever else the machine was doing"
echo
[ "${#UNITS[@]}" -gt 0 ] || die "no unit compiles, so there is nothing to measure"

# --------------------------------------------------------------- the stages
for f in "${UNITS[@]}"; do
  b=$(basename "$f" .c)
  for r in $(seq 1 "$REPS"); do
    timeout 120 "$BIN" cc -c -o /dev/null --stage-timing "${FLAGS[@]}" "$f" \
      >/dev/null 2>>"$OUT/stage/$b.log" || die "$b failed under --stage-timing"
  done
done

# ------------------------------- the control: the same units on the 9p mount
# One rep each, and only the five slowest units by source size, because the
# point is the size of the effect and not a second table.
for f in "$LIBUV"/src/idna.c "$LIBUV"/src/unix/core.c "$LIBUV"/src/unix/linux.c \
         "$LIBUV"/src/timer.c "$LIBUV"/src/unix/fs.c; do
  [ -f "$f" ] || continue
  b=$(basename "$f" .c)
  timeout 300 "$BIN" cc -c -o /dev/null --stage-timing "${WFLAGS[@]}" "$f" \
    >/dev/null 2>>"$OUT/stage-9p/$b.log" || die "$b failed on the 9p arm"
done

# ------------------------------------------------- what every unit opened
# -H is the file list the preprocessor actually opened, in order, which is
# where the repetition is: the same header read once per unit.
for f in "${UNITS[@]}"; do
  b=$(basename "$f" .c)
  timeout 60 "$BIN" cc -fsyntax-only -H "${FLAGS[@]}" "$f" \
    >"$OUT/headers/$b.list" 2>/dev/null || die "$b failed under -H"
done

# ------------------------------------------------------------- the shelf
# ONE PROCESS, EVERY UNIT, with the shelf off and on - and alternating within
# each round, so a machine that gets slower halfway through cannot be mistaken
# for a result (022). The arms run back to back on the same units with the same
# flags; the only difference is whether an include preprocessed for one unit is
# replayed for the next.
echo
echo "######## The shelf: the same build in one process, off and on ########"
echo
printf 'round\toff ms\ton ms\tfaster by\n'
for r in $(seq 1 "$REPS"); do
  off=$("$BIN" cc-batch --obj "$OUT/obj-off" --rows "$OUT/rows-off" \
        --flags "${FLAGS[@]}" --sources "${UNITS[@]}" \
        | tee "$OUT/batch-off.txt" | awk -F'\t' '/^batch/{print $4}')
  on=$("$BIN" cc-batch --obj "$OUT/obj-on" --rows "$OUT/rows-on" --share-headers \
        --flags "${FLAGS[@]}" --sources "${UNITS[@]}" \
        | tee "$OUT/batch-on.txt" | awk -F'\t' '/^batch/{print $4}')
  [ -n "$off" ] && [ -n "$on" ] || die "a batch arm printed no time"
  printf '%d\t%s\t%s\t%s\n' "$r" "$off" "$on" \
    "$(python3 -c "print('%.2fx' % (${off}/${on},))")"
done
echo
grep '^shelf' "$OUT/batch-on.txt" || die "the shelf reported nothing"
echo

# THE GATE, and it is the only reason this is allowed to be fast: every object
# and every key must be identical whether the shelf was on or off. A replay
# that served a header preprocessed against the wrong macro state would show
# here as a byte difference, and a cache of preprocessed output is exactly the
# kind of thing that is wrong in a way nobody notices.
echo "######## The gate: identical objects and identical keys, either way ########"
bad=0
for f in "${UNITS[@]}"; do
  b=$(basename "$f" .c)
  a=$(sha256sum "$OUT/obj-off/$b.o" | cut -d' ' -f1)
  c=$(sha256sum "$OUT/obj-on/$b.o" | cut -d' ' -f1)
  [ "$a" = "$c" ] || { echo "OBJECT DIFFERS: $b"; bad=$((bad+1)); }
  ka=$(grep '^KEY' "$OUT/rows-off/$b.rows" | cut -f2)
  kc=$(grep '^KEY' "$OUT/rows-on/$b.rows" | cut -f2)
  [ -n "$ka" ] || die "no key in rows-off/$b.rows"
  [ "$ka" = "$kc" ] || { echo "KEY DIFFERS: $b"; bad=$((bad+1)); }
  cmp -s "$OUT/rows-off/$b.rows" "$OUT/rows-on/$b.rows" \
    || { echo "PUBLISHED SURFACE DIFFERS: $b"; bad=$((bad+1)); }
done
if [ "$bad" -eq 0 ]; then
  echo "PASS: ${#UNITS[@]} units, objects byte-identical, keys identical, published rows identical"
else
  echo "FAIL: $bad difference(s) - the shelf is serving something the compiler would not have produced"
fi
echo

exec python3 "$REPO/experiments/039-sharing-the-headers/analyse.py" "$OUT"
