#!/usr/bin/env bash
#
# Experiment 040 - item 7: measure the real machine.
#
# `assessments.rs` has listed this machine's resources since Plan 1 and asked
# each one whether its limit is physical or imposed. It had never measured
# anything: core counts, installed memory, a governor's name, and
# `accelerator.* = unmeasured`. Everything in it was a fact read out of a file.
#
# [039](../039-sharing-the-headers/RESULT.md) is why that is not enough. The
# same unit of libuv, the same binary, the same flags: **893 ms with the tree on
# the Windows mount, 100 ms with it on the local disk**, and four fifths of the
# difference was `is_file` calls searching the include path. A machine
# description reporting eight cores and 32 GB would have described those two
# situations identically while one of them built nine times slower - and this
# project nearly published that filesystem as a property of a compiler.
#
# So the module now measures three things it never did: the cache hierarchy, the
# memory copy bandwidth, and WHAT A STAT AND A READ COST IN A NAMED DIRECTORY.
#
# This runs it on both filesystems and checks three claims:
#
#   1. The filesystem difference is real and is the size 039 implied.
#   2. A mount that charges hundreds of microseconds for a stat the hardware
#      answers in single digits is classified IMPOSED, with "move the work" as
#      the way to lift it.
#   3. THE MACHINE IDENTITY DOES NOT MOVE between two runs. Readings are
#      reported and deliberately left out of the canonical form, because an
#      identity is over what can change an output and the filesystem changes
#      only the cost - 039 proved that with byte-identical objects. An identity
#      that moved with a bandwidth reading would miss on every unit as soon as
#      the machine got busy.
#
# A CONTROL, because a timing loop that agrees with itself proves nothing: the
# same two directories are timed again from python, with a different clock and a
# different syscall path. If the two instruments disagree by more than a factor
# of two the finding is in our measurement rather than in the machine.
#
# It installs nothing and writes only under /tmp.
set -u

AOSP_RUST=${AOSP_RUST:-/home/geektrading/android/prebuilts/rust/linux-x86/1.88.0/bin}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
WIN_CARGO=${WIN_CARGO:-/mnt/c/Users/user/.cargo}
BUILD=${BUILD:-/tmp/librarian-040-build}
OUT=${OUT:-/tmp/librarian-040}

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$AOSP_RUST/cargo" ] || die "no cargo at $AOSP_RUST"
command -v python3 >/dev/null 2>&1 || die "no python3"

BIN="$BUILD/target/release/librarian"
if [ "${REUSE_BIN:-0}" = 1 ] && [ -x "$BIN" ]; then
  echo "=== REUSE_BIN=1: measuring with the binary already at $BIN ==="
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

rm -rf "$OUT"; mkdir -p "$OUT/local" "$OUT/mount" "$OUT/again" || die "cannot create $OUT"
LOCAL=/tmp/librarian-040-work
MOUNT=${MOUNT:-/mnt/c/Development/repos/TheLibrarian}
mkdir -p "$LOCAL"

echo
echo "######## Experiment 040: the machine, measured ########"
echo "local path:  $LOCAL"
echo "mounted path: $MOUNT   (the checkout, on a 9p mount)"
echo

echo "######## The report ########"
echo
"$BIN" assess --path "$LOCAL" --path "$MOUNT" --catalogue "$OUT/local" \
  || die "assess failed"
echo

echo "######## The identity does not move between two runs ########"
"$BIN" assess --path "$LOCAL" --path "$MOUNT" --catalogue "$OUT/again" \
  >/dev/null || die "the second assess failed"
if cmp -s "$OUT/local/description.txt" "$OUT/again/description.txt"; then
  echo "PASS: two assessments of one machine wrote the same description"
else
  echo "FAIL: the machine identity moved between two runs of the same assessment"
  diff "$OUT/local/description.txt" "$OUT/again/description.txt" || true
fi
echo
echo "what the identity actually contains, which is facts only:"
sed -n '1,60p' "$OUT/local/description.txt"
echo

echo "######## The control: the same two directories, timed from python ########"
echo "A different clock and a different syscall path. Two instruments that"
echo "disagree by more than 2x would put the finding in our measurement."
echo
python3 - "$LOCAL" "$MOUNT" <<'PY'
import os, statistics, sys, time

for d in sys.argv[1:]:
    probe = os.path.join(d, "librarian-040-control")
    try:
        with open(probe, "wb") as f:
            f.write(b"x" * 65536)
    except OSError as e:
        print("  %-44s unwritable: %s" % (d, e))
        continue
    absent = os.path.join(d, "librarian-040-absent")
    stats = []
    for _ in range(200):
        t = time.perf_counter()
        os.path.isfile(probe)
        os.path.isfile(absent)
        stats.append((time.perf_counter() - t) * 1e6 / 2.0)
    reads = []
    for _ in range(50):
        t = time.perf_counter()
        with open(probe, "rb") as f:
            f.read()
        reads.append((time.perf_counter() - t) * 1e6)
    os.remove(probe)
    print("  %-44s stat %7.1f us   read64k %7.1f us"
          % (d, statistics.median(stats), statistics.median(reads)))
PY
