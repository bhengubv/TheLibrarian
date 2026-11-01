#!/usr/bin/env bash
#
# Build a clang that can load an out-of-tree plugin.
#
# WHY, AND IT IS A MEASUREMENT RATHER THAN AN APPEAL TO PRINCIPLE.
#
# The plugin has been deferred through Plans 3, 4 and 5 on an environment
# decision, and its value was always 021's arithmetic - which is 0 for 4 with
# three errors in this project's favour. 030 replaced that with a measurement:
#
#   - A standalone tool pays a SECOND PARSE, and on libuv's median unit that
#     parse alone is 78-94% of the whole compile, with nothing extracted. The
#     bar is 77.1%. So no improvement to this project's code can bring a
#     standalone tool under it - the floor is already at or above a compile.
#
#   - What a plugin pays instead is this project's own work, because it shares
#     the compile's parse. After publish.c's linear string sets were replaced
#     with a hash index - byte-identical output over 44 units and 6704 rows -
#     that work measures 9-34% of a compile on six of six rows.
#
# Before that container fix the same arithmetic gave 95% on a median unit at
# -O0, a FAIL. A plugin built against the old containers would not have reached
# the bar either, which is why this build comes second and not first.
#
# WHY IT HAS TO BE BUILT AT ALL.
#
# 026 measured the blocker: AOSP's clang-21 exports ZERO clang symbols
# (`nm -D --defined-only ... | grep -c clang` is 0), so a plugin either fails to
# resolve at load or links its own second copy of LLVM - observed as heap
# corruption, a successful build producing a broken plugin. That is a property
# of that build, not of Linux. LLVM_EXPORT_SYMBOLS_FOR_PLUGINS is the flag that
# fixes it and it cannot be set after the fact.
#
# A CONFOUND TO CARRY INTO THE MEASUREMENT, STATED HERE SO IT IS NOT FORGOTTEN.
#
# AOSP's prebuilt is +pgo +bolt +lto. This is a plain Release build. It will
# COMPILE MORE SLOWLY, which raises the denominator and flatters every ratio
# measured against it - 027 and 029's effect exactly. So the plugin must be
# measured against THIS clang's own compile, and the figure is not comparable
# with 030's against AOSP's. Assertions are OFF for the same reason in reverse:
# an +Asserts build would slow the plugin and understate it.
#
# WHAT IT TOUCHES.
#
# One new directory, $ROOT, which defaults to /home/geektrading/llvm. It reads
# nothing of the AOSP tree and writes nothing outside $ROOT. Nothing is
# installed system-wide and no environment variable is changed.
set -u

ROOT=${ROOT:-/home/geektrading/llvm}
TAG=${TAG:-llvmorg-21.1.6}        # the version the Windows toolchain ships
JOBS=${JOBS:-$(nproc)}
LINK_JOBS=${LINK_JOBS:-2}         # linking clang wants GB, not cores

die() { echo "ABORTED: $*" >&2; exit 1; }
for t in cmake ninja git; do
  command -v "$t" >/dev/null 2>&1 || die "no $t"
done

# A build of this size must not start if it cannot finish.
avail=$(df -BG --output=avail "$(dirname "$ROOT")" | tail -1 | tr -dc '0-9')
[ "${avail:-0}" -ge 40 ] || die "only ${avail}G free at $(dirname "$ROOT"); \
this needs about 2G of source and 10-15G of build output, and a build that \
runs out of disk at hour two has cost two hours for nothing"

mkdir -p "$ROOT" || die "cannot create $ROOT"
SRC="$ROOT/llvm-project"
BUILD="$ROOT/build"
LOG="$ROOT/build.log"

URL=https://github.com/llvm/llvm-project.git

if [ ! -f "$SRC/llvm/CMakeLists.txt" ]; then
  # Check the tag BEFORE the clone, so a failure cannot be misattributed to it.
  # The first run of this script died with `fatal: fetch-pack: invalid
  # index-pack output` and said "is $TAG a real tag?" - which it is
  # (ecb6306). That is a resource failure dressed as a typo, and an AOSP build
  # was running `ninja -j 10` at the time. A diagnostic that names the wrong
  # cause is worse than none, because it sends the next person somewhere else.
  echo "checking $TAG exists ..."
  git ls-remote --tags --exit-code "$URL" "$TAG" >/dev/null 2>&1 \
    || die "$TAG is not a tag on $URL"

  echo "cloning $TAG (shallow, about 2G) ..."
  rm -rf "$SRC"
  # pack.threads is capped because index-pack on llvm-project is memory-hungry
  # and this machine also builds AOSP. If those overlap, index-pack is what
  # dies, and it dies with a message about pack output rather than about memory.
  if ! git -c pack.threads=2 clone --depth 1 --branch "$TAG" "$URL" "$SRC"; then
    free -g | head -2 >&2
    die "clone failed, and the tag is not the reason - it was verified above. \
index-pack is the usual casualty of memory pressure here; check whether an \
AOSP build is running (pgrep -fa ninja) before retrying."
  fi
fi
[ -f "$SRC/llvm/CMakeLists.txt" ] || die "no llvm/CMakeLists.txt under $SRC"

echo "configuring ..."
cmake -S "$SRC/llvm" -B "$BUILD" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release \
  -DLLVM_ENABLE_ASSERTIONS=OFF \
  -DLLVM_ENABLE_PROJECTS=clang \
  -DLLVM_TARGETS_TO_BUILD=X86 \
  -DLLVM_EXPORT_SYMBOLS_FOR_PLUGINS=ON \
  -DLLVM_PARALLEL_LINK_JOBS="$LINK_JOBS" \
  -DLLVM_INCLUDE_TESTS=OFF \
  -DLLVM_INCLUDE_BENCHMARKS=OFF \
  -DLLVM_INCLUDE_EXAMPLES=OFF \
  -DLLVM_ENABLE_ZSTD=OFF \
  || die "configure failed"

echo "building clang with $JOBS compile jobs and $LINK_JOBS link jobs ..."
echo "log: $LOG"
# NOT `| tail -40`. The first run piped ninja through it and a watch on this
# script's own output saw NOTHING for thirty minutes: tail emits only when its
# input ends, so every line of a two-hour build sat in it. The progress was in
# $LOG the whole time, written by tee, and the watch was pointed at the wrong
# stream. Unbuffered straight through, so one file carries everything.
#
# `pipefail` so a ninja that fails is not hidden by tee's exit status - the same
# defect as 003's, which is at six recurrences in this repository.
set -o pipefail
ninja -C "$BUILD" -j "$JOBS" clang 2>&1 | tee "$LOG"
ninja_status=$?
set +o pipefail

# A build is finished when it produced the thing, not when ninja returned - and
# not when tee returned either.
[ "$ninja_status" -eq 0 ] || die "ninja exited $ninja_status; see $LOG"
[ -x "$BUILD/bin/clang" ] || die "no $BUILD/bin/clang; see $LOG"

echo
echo "######## The gate this whole build exists for ########"
exported=$(nm -D --defined-only "$BUILD/bin/clang" 2>/dev/null | grep -c clang)
echo "  exported clang symbols: $exported"
echo "  AOSP's prebuilt, for comparison: 0"
if [ "${exported:-0}" -lt 1000 ]; then
  die "this clang exports $exported clang symbols. The build succeeded and the \
one thing it was for did not happen, which is 026's failure mode exactly - a \
successful build producing a plugin host that cannot host a plugin."
fi
echo "  PASS: a plugin's symbols can resolve against this clang."
echo
"$BUILD/bin/clang" --version | head -2
echo
echo "NOT comparable with 030's ratios: that is AOSP's +pgo +bolt +lto clang and"
echo "this is a plain Release build, so it compiles more slowly and would"
echo "flatter every ratio measured against it. Measure the plugin against THIS"
echo "clang's own compile."
