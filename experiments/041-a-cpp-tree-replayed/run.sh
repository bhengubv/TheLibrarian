#!/usr/bin/env bash
#
# Experiment 041 - the replay over a C++ tree with real history.
#
# Every replay this project has published ran on libuv, which is C. The
# denominator question is sharper in C++ than in C for one reason: a C++ unit
# parses far more header than a C unit does, so a derivation that has to parse
# pays more - and the compile it avoids costs more too. Which of those grows
# faster is not a thing to reason about. It is a measurement.
#
# THE FIXTURE, AND WHY IT IS PINNED TO 2023.
#
# re2 is the C++ tree with real history: 1165 first-parent commits since 2010,
# cmake, 23 library units, and no dependency on anything outside itself - up to
# 2023-05-17. On that day `49d776b` put `absl/` includes into re2/ and util/,
# and two days later `552c2b8` added `find_package(absl REQUIRED)`. From there
# on, building re2 means building Abseil first.
#
# So the window ends at `b76a3ea`, the last commit whose library needs nothing
# but a C++ compiler, and runs back 100 first-parent commits to 2021-05-21.
# That is two years of real history on a real project. Bringing in a second
# tree to make the fixture work would have added 70 MB and an Abseil build to
# every arm of a measurement that is about re2, and it would have put a second
# project's headers into every number.
#
# A control proved the fixture before this script existed: at `b76a3ea` cmake
# configures with the AOSP clang as the C++ compiler, ninja builds all 23
# units and archives libre2.a in 3.65 seconds, `-MM` prints a real rule, and
# `-Xclang -ast-dump=json` prints a real translation unit.
#
# WHY THIS IS A WRAPPER AND NOT A COPY.
#
# 024's rule, and 037 applied it to the platform: 020's measure.py is the
# harness, and what changes is a parameter. 037 supplied a toolchain. 041
# supplies a FIXTURE - the tree, the revision, the cmake target, the switch
# that turns re2's tests off, and the language the driver is asked about. Both
# correctness gates, the alternation, the object-byte ground truth, the no-op
# floor and every printed line are the same code. Any figure that differs is
# then a property of the tree rather than of two harnesses drifting apart.
#
# The libuv defaults are untouched, so a run that names no fixture still
# reproduces 037's figure in 037's scratch directory.
#
# It installs nothing, reads the toolchain and re2 read-only, clones the
# fixture into /tmp, and writes only under /tmp.
set -u

AOSP_RUST=${AOSP_RUST:-/home/geektrading/android/prebuilts/rust/linux-x86/1.88.0/bin}
CC_DRIVER=${CC_DRIVER:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158/bin/clang}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
RE2=${RE2:-/mnt/c/Development/repos/reference/re2}
WIN_CARGO=${WIN_CARGO:-/mnt/c/Users/user/.cargo}
BUILD=${BUILD:-/tmp/librarian-041-build}
COMMITS=${COMMITS:-100}
JOBS=${JOBS:-4}
# The last commit of re2 whose library compiles without Abseil.
REV=${REV:-b76a3ea}

die() { echo "ABORTED: $*" >&2; exit 1; }

[ -x "$CC_DRIVER" ] || die "no clang at $CC_DRIVER"
[ -x "$AOSP_RUST/cargo" ] || die "no cargo at $AOSP_RUST"
[ -f "$REPO/experiments/020-replay-measured/measure.py" ] \
  || die "no 020 harness under $REPO"
[ -d "$RE2/.git" ] || die "no re2 checkout at $RE2"
command -v cmake >/dev/null 2>&1 || die "no cmake"
command -v ninja >/dev/null 2>&1 || die "no ninja"
command -v ar >/dev/null 2>&1 || die "no ar"
command -v python3 >/dev/null 2>&1 || die "no python3"

# The revision has to be the one this experiment reasons about, or the window
# is somebody else's. Checked here rather than trusted, because a fixture
# checkout that has moved on would silently replay the Abseil era and every
# commit would come back `skip: configure failed`.
git -C "$RE2" cat-file -e "$REV^{commit}" 2>/dev/null \
  || die "$RE2 has no commit $REV"
if git -C "$RE2" grep -q "absl/" "$REV" -- re2 util 2>/dev/null; then
  die "re2 at $REV already includes absl/; the window has moved"
fi

# /tmp does not survive between wsl.exe invocations, so the binary is rebuilt
# rather than assumed - 037's lesson, which cost it a whole run against a
# binary from before `--derive` existed. REUSE_BIN=1 is for iterating on the
# harness and says what it is doing.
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

echo "######## Experiment 041: the replay over a C++ tree ########"
echo "harness: 020, parameterised by FIXTURE - same arms, same alternation,"
echo "         same object-byte ground truth, same two correctness gates"
echo "fixture: re2 at $REV ($(git -C "$RE2" log -1 --format=%ad --date=short "$REV")),"
echo "         the last revision whose library needs no Abseil"
echo "units:   $(git -C "$RE2" show "$REV:CMakeLists.txt" | sed -n '/set(RE2_SOURCES/,/^    )/p' | grep -c '\.cc$') C++ units in target re2"
echo "derive:  ${DERIVE:-ast-json}"
echo

export PLATFORM=linux
export FIXTURE=re2
export TREE="$RE2"
export HEAD_REV="$REV"
export TARGET=re2
export EXTRA_CMAKE="-DRE2_BUILD_TESTING=OFF"
export LANG_=c++
export LIBRARIAN="$BIN"
export CC_DRIVER
export COMMITS
export JOBS
export VERIFY_OBJECTS=${VERIFY_OBJECTS:-1}
export DERIVE=${DERIVE:-ast-json}
export POLICY=${POLICY:-deferred}
export SHARE_HEADERS=${SHARE_HEADERS:-0}
export TMPDIR=/tmp

exec python3 "$REPO/experiments/020-replay-measured/measure.py"
