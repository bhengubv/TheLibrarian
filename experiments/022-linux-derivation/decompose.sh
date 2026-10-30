#!/usr/bin/env bash
#
# Experiment 022, second half - the FULL derivation on Linux, ours included.
#
# `phases.sh` measures the compiler's side only: parse, preprocess, and writing
# the AST out. It cannot see the two shares that belong to this project -
# reading the JSON back (44.5% of a derivation on Windows, per
# [021](../021-derivation-phases/RESULT.md)) and the walk (4.1%) - because
# `librarian` was a Windows binary.
#
# It is not any more. AOSP ships prebuilt cargo and rustc 1.88.0, and every
# crate the lockfile needs for x86_64-linux is already in the Windows cargo
# cache, so the binary builds here offline with nothing installed and nothing
# downloaded. `libc 0.2.191` is in the lockfile and not the cache because
# cpufeatures only wants it for aarch64-linux and android; an x86_64 build never
# asks, and if it did this script would stop rather than fetch it.
#
# This also runs the GNU side of the driver split 019 added, on real code for
# the first time: `-MM`, `-E -P` and `-MD -MF` rather than clang-cl's
# `/clang:-MM`, `/EP` and `/clang:-MD`. 019 found that the MSVC spellings were
# needed and that two of three failed silently; the GNU spellings have only ever
# been exercised on the Collection.
#
# Nothing is installed. The AOSP tree is read for two binaries and not modified;
# everything written goes under /tmp.
set -u

AOSP_RUST=${AOSP_RUST:-/home/geektrading/android/prebuilts/rust/linux-x86/1.88.0/bin}
CC=${CC:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158/bin/clang}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
WIN_CARGO=${WIN_CARGO:-/mnt/c/Users/user/.cargo}
WORK=${WORK:-/tmp/librarian-023}
LIBUV=${LIBUV:-/tmp/librarian-022/libuv}
RUNS=${RUNS:-3}

[ -x "$AOSP_RUST/cargo" ] || { echo "no cargo at $AOSP_RUST" >&2; exit 1; }
[ -x "$CC" ] || { echo "no clang at $CC" >&2; exit 1; }
command -v cc >/dev/null 2>&1 || command -v gcc >/dev/null 2>&1 || {
  echo "no C linker on PATH; rustc needs one" >&2; exit 1; }

# The units want to be on local disk: 022's filesystem control measured the
# /mnt/c mount slowing a compile more than it slows an AST dump, which flatters
# the ratio by about 10%.
if [ ! -d "$LIBUV/src" ]; then
  echo "=== staging libuv locally ==="
  SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
  [ -d "$SRC" ] || { echo "no libuv at $SRC; set SRC" >&2; exit 1; }
  mkdir -p "$LIBUV"
  cp -r "$SRC/include" "$SRC/src" "$LIBUV/" || exit 1
fi

BIN="$WORK/target/release/librarian"
if [ ! -x "$BIN" ]; then
  echo "=== building librarian for linux, offline ==="
  rm -rf "$WORK/src"
  mkdir -p "$WORK/src" "$WORK/cargo"
  cp "$REPO/Cargo.toml" "$REPO/Cargo.lock" "$WORK/src/" || exit 1
  cp -r "$REPO/src" "$WORK/src/" || exit 1
  if [ ! -d "$WORK/cargo/registry/cache" ]; then
    mkdir -p "$WORK/cargo/registry"
    cp -r "$WIN_CARGO/registry/cache" "$WORK/cargo/registry/" 2>/dev/null
    cp -r "$WIN_CARGO/registry/index" "$WORK/cargo/registry/" 2>/dev/null
  fi
  ( cd "$WORK/src" \
    && CARGO_HOME="$WORK/cargo" PATH="$AOSP_RUST:$PATH" \
       CARGO_TARGET_DIR="$WORK/target" \
       cargo build --release --offline ) 2>&1 | tail -4 || exit 1
fi
[ -x "$BIN" ] || { echo "no binary at $BIN" >&2; exit 1; }

echo "######## Experiment 022: the full derivation on Linux ########"
echo "clang:  $("$CC" --version 2>&1 | head -1)"
echo "cargo:  $("$AOSP_RUST/cargo" --version 2>&1 | head -1)"
echo "units:  $LIBUV (local disk)"
echo "runs:   $RUNS per point"
echo
echo "PARSE is our reading of the JSON back; WALK is hashing and closing the"
echo "use-set. Both are the shares phases.sh could not see. SYNTAX is the"
echo "compiler's parse. The bar from Plan 4's verdict is 0.77 of a compile."
echo

# libuv's own defines for a unix build. No -mno-incremental-linker-compatible:
# that exists to stop clang writing a clock into a COFF header, and ELF objects
# carry no such field. Determinism on this platform is not what this measures,
# and claiming it would need 008's gate re-run here.
"$BIN" unit \
  "$LIBUV/src/fs-poll.c" \
  "$LIBUV/src/unix/core.c" \
  "$LIBUV/src/unix/linux.c" \
  --scheme declarations --cost --runs "$RUNS" \
  --root "$LIBUV" \
  -- "$CC" -O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 \
     -D_LARGEFILE_SOURCE -DNDEBUG \
     -I"$LIBUV/include" -I"$LIBUV/src"

# ---------------------------------------------------------------- the routes
#
# The same arithmetic 021 does for Windows, computed here rather than by hand,
# and guarded the same way: a residual that does not reconcile is a number
# shaped like a measurement.
echo
echo "######## What each route removes, on Linux ########"
"$BIN" unit \
  "$LIBUV/src/fs-poll.c" \
  "$LIBUV/src/unix/core.c" \
  "$LIBUV/src/unix/linux.c" \
  --scheme declarations --cost --runs "$RUNS" \
  --root "$LIBUV" \
  -- "$CC" -O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 \
     -D_LARGEFILE_SOURCE -DNDEBUG \
     -I"$LIBUV/include" -I"$LIBUV/src" 2>/dev/null \
| awk '
  # Row: <path> <extract> ms <warm> ms <parse> ms <walk> ms <syntax> ms <compile> ms <dumpKB>
  # so parse is $6 and walk is $8. The first version of this read $4
  # and $6 - the WARM column and the parse - and the reconciliation
  # guard below refused the run rather than printing a route table
  # built on it.
  /^[^ ].*\.c  *[0-9]/ { R += $6; W += $8; rows++ }
  /extract total/   { D = $3 }
  /compile total/   { C = $3 }
  # "  parse only   158.2 ms" -> $1=parse $2=only $3=158.2, so the figure
  # is $3. It was $4 first, which is the literal "ms"; awk coerces that
  # to zero and the reconciliation guard refused the run with a gap of
  # exactly P. Two harness bugs caught by that guard in a row.
  /parse only/      { P = $3 }
  /writing it out/  { S = $4 }
  END {
    if (rows != 3) { print "  read " rows " unit rows, expected 3: the table format moved"; exit 1 }
    sum = P + S + R + W
    if (sum - D > 1 || D - sum > 1) {
      printf "  the parts do not sum to the whole: %.1f against extract %.1f\n", sum, D
      exit 1
    }
    BAR = 1 - 60/262
    printf "  %-44s %8.1f ms  %6.1f%% of a derivation  %7.1f%% of a compile\n", "parse        P", P, P/D*100, P/C*100
    printf "  %-44s %8.1f ms  %6.1f%% of a derivation  %7.1f%% of a compile\n", "serialise    S", S, S/D*100, S/C*100
    printf "  %-44s %8.1f ms  %6.1f%% of a derivation  %7.1f%% of a compile\n", "read back    R", R, R/D*100, R/C*100
    printf "  %-44s %8.1f ms  %6.1f%% of a derivation  %7.1f%% of a compile\n", "walk         W", W, W/D*100, W/C*100
    printf "  %-44s %8.1f ms  %6.1f%%                  %7.1f%% of a compile\n", "derivation   D", D, 100.0, D/C*100
    printf "  %-44s %8.1f ms\n", "compile      C", C
    printf "\n  the bar is D < %.2f C = %.1f ms\n\n", BAR, BAR*C
    split("A:share-the-published-surface B:discard-90%-of-the-read-back C:a-precompiled-header E:the-plugin--no-JSON-at-all C+E:both", r, " ")
    cost[1] = D - W; cost[2] = D - 0.9*R; cost[3] = D - 0.9*P
    cost[4] = P + W; cost[5] = 0.1*P + W
    for (i = 1; i <= 5; i++) {
      v = (cost[i] < BAR*C) ? "CLEARS THE BAR" : "still a loss"
      printf "  %-44s %8.1f ms  %6.1f%% of a compile   %s\n", r[i], cost[i], cost[i]/C*100, v
    }
    printf "\n  The JSON round trip is %.0f%% of a derivation here, against 70-80%% on Windows.\n", (S+R)/D*100
    printf "  The plugin alone is %.0f%% of a compile against a bar of %.0f%%", cost[4]/C*100, BAR*100
    print (cost[4] < BAR*C) ? ": it CLEARS, where on Windows it straddled at 76-80%." : ": still short."
  }'
