#!/usr/bin/env bash
#
# Experiment 037 - Plan 6, items C, D and E: the replay, on the platform where
# the denominator is reachable.
#
# ITEM C IS DECIDED HERE, AND NOT THE WAY PLAN 6 EXPECTED.
#
# Plan 6 went looking for a C++ tree with a large denominator and named
# `AnyPS5` as the only candidate on this machine. It is not one:
#
#   It has ONE COMMIT. A replay needs history and there is none, so items D
#   and E cannot be run against it at any cost.
#
#   Eight of its 3rdparty submodules are empty in this checkout, so cmake
#   configures 69 of its 1254 units
#   ([035](../035-where-the-time-is/RESULT.md)).
#
#   And 035 measured it a WORSE fixture than libuv on the figure that
#   decides this: time-weighted ratio 68.3% against libuv's 58.5%, and a
#   front-end share of 60.2% against 48.9%. Its units are smaller too -
#   5.5 KB median against 6.8 KB.
#
# So the fixture is `libuv`, and what changes is the PLATFORM. That is the
# honest reading of three measurements this plan produced:
#
#   [035](../035-where-the-time-is/RESULT.md): on Linux at -O3, 73.1% of
#   libuv's build time sits in units where a derivation is cheaper than the
#   compile it avoids. The time-weighted ratio is 58.5%, under the 77.1% bar.
#
#   [036](../036-windows-denominator/RESULT.md): on Windows the same tree's
#   median unit fails the bar at EVERY optimisation level, 81-93%, because the
#   compile is dominated by the same header parse the derivation pays for.
#
#   [020](../020-replay-measured/RESULT.md) - the replay this project quotes -
#   ran on WINDOWS. Its 4.53x is a Windows number.
#
# Plan 6 says Plan 4's choice of libuv "is now known to have been close to the
# worst case available". 035 and 036 say the worst case was the operating
# system, not the tree.
#
# WHY THIS IS A WRAPPER AND NOT A COPY.
#
# 024's rule, and it is the reason this is six dozen lines rather than nine
# hundred: 020's measure.py is parameterised by PLATFORM, its Windows defaults
# untouched, and this script supplies the Linux toolchain. Every policy, both
# correctness gates, the alternation, the object-byte ground truth and every
# printed line are the same code. Any figure that differs is then a property
# of the platform rather than of two harnesses drifting apart.
#
# What PLATFORM=linux changes, and it is all toolchain:
#   the driver            clang rather than clang-cl
#   the archiver          ar rcs rather than llvm-lib /OUT:
#   the dependency flag   -MM rather than /clang:-MM
#   the preprocess flag   -E -P rather than /EP
#   processor time        getrusage(RUSAGE_CHILDREN) rather than a job object
#   the determinism flag  none, because 023 measured that none is needed
#   cmake                 no lld-link, no rc.exe
#
# The processor-time change is the one that could lie, so it is proved rather
# than trusted: 020's own control runs first and aborts unless four children
# burning a second each account for about four seconds AND processor time comes
# apart from wall time. That control is unchanged from the Windows arm.
#
# It installs nothing, reads the toolchain and libuv read-only, clones the
# fixture into /tmp, and writes only under /tmp.
set -u

AOSP_RUST=${AOSP_RUST:-/home/geektrading/android/prebuilts/rust/linux-x86/1.88.0/bin}
CC_DRIVER=${CC_DRIVER:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158/bin/clang}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
LIBUV=${LIBUV:-/mnt/c/Development/repos/reference/libuv}
WIN_CARGO=${WIN_CARGO:-/mnt/c/Users/user/.cargo}
BUILD=${BUILD:-/tmp/librarian-037-build}
COMMITS=${COMMITS:-100}
JOBS=${JOBS:-4}

die() { echo "ABORTED: $*" >&2; exit 1; }

[ -x "$CC_DRIVER" ] || die "no clang at $CC_DRIVER"
[ -x "$AOSP_RUST/cargo" ] || die "no cargo at $AOSP_RUST"
[ -f "$REPO/experiments/020-replay-measured/measure.py" ] \
  || die "no 020 harness under $REPO"
[ -d "$LIBUV/.git" ] || die "no libuv checkout at $LIBUV"
command -v cmake >/dev/null 2>&1 || die "no cmake"
command -v ninja >/dev/null 2>&1 || die "no ninja"
command -v ar >/dev/null 2>&1 || die "no ar"
command -v python3 >/dev/null 2>&1 || die "no python3"
command -v cc >/dev/null 2>&1 || command -v gcc >/dev/null 2>&1 \
  || die "no C linker on PATH; rustc needs one"

# /tmp does not survive between wsl.exe invocations, so the binary is rebuilt
# rather than assumed. 024 measured this at 13 seconds, offline.
#
# ALWAYS re-staged and rebuilt, not just when the binary is missing. The first
# version of this script skipped the build whenever a binary was there, and the
# next run of it measured a binary from before `--derive` existed: every commit
# came back `skip: unknown argument`. A binary nobody rebuilt is a binary
# nobody checked, which is 017's and 032's defect in a third form - a harness
# reporting on work that did not happen. REUSE_BIN=1 is for iterating on the
# harness itself and says what it is doing.
BIN="$BUILD/target/release/librarian"
if [ "${REUSE_BIN:-0}" = 1 ] && [ -x "$BIN" ]; then
  echo "=== REUSE_BIN=1: measuring the binary already at $BIN ==="
  echo "    $(md5sum "$BIN" | cut -c1-12)  built $(date -r "$BIN" '+%F %T')"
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

echo "######## Experiment 037: the replay, on Linux ########"
echo "harness: 020, parameterised by PLATFORM - same arms, same alternation,"
echo "         same object-byte ground truth, same two correctness gates"
echo "fixture: libuv, decided in item C: AnyPS5 has one commit and cannot be"
echo "         replayed, and 035 measured it the worse fixture anyway"
echo "derive:  ${DERIVE:-ast-json}"
echo

export PLATFORM=linux
export LIBRARIAN="$BIN"
export CC_DRIVER
export LIBUV
export COMMITS
export JOBS
export VERIFY_OBJECTS=${VERIFY_OBJECTS:-1}
# Which parser answers "what does this unit use". The default is the route 020
# published, so this script reproduces 037's own figure unless asked otherwise.
# The legal names are `librarian routes`; this script does not keep a list and
# the harness no longer keeps one either.
export DERIVE=${DERIVE:-ast-json}

# WHERE libclang IS, for the route that uses it.
#
# Exported whenever the file is there, and not conditioned on DERIVE: the
# variable is read by one loader in one module, so naming it costs the other
# routes nothing, and a route that needs it and cannot find it should fail with
# the binary's own sentence about what it tried rather than with a guess made
# here. AOSP's prebuilt ships it next to the driver - 125 MB, clang 21 - and
# it is not on the loader path, which is the whole reason the variable exists
# (042). Override LIBRARIAN_LIBCLANG for a libclang from anywhere else.
LIBCLANG=${LIBRARIAN_LIBCLANG:-$(dirname "$(dirname "$CC_DRIVER")")/lib/libclang.so}
if [ -f "$LIBCLANG" ]; then
  export LIBRARIAN_LIBCLANG="$LIBCLANG"
  echo "libclang: $LIBCLANG ($(stat -c %s "$LIBCLANG") bytes)"
else
  echo "libclang: not at $LIBCLANG - the libclang route will say so itself"
fi
export TMPDIR=/tmp

exec python3 "$REPO/experiments/020-replay-measured/measure.py"
