#!/usr/bin/env bash
#
# Experiment 023 - the determinism gate for C on Linux.
#
# [Experiment 022](../022-linux-derivation/RESULT.md) measured what a derivation
# costs against glibc and said plainly what it could not claim: nothing there
# compares two compiles of one input, so it supports a cost claim on Linux and
# not a recognition one. Identity has nothing to key on until the same input is
# shown to give the same object.
#
# [008](../008-c-determinism/RESULT.md) answered this for Windows and the answer
# was a flag: clang writes the wall clock into the COFF header's TimeDateStamp,
# and `-mno-incremental-linker-compatible` writes zero instead. ELF has no such
# field, so the expectation is that the gate passes with no flag at all.
#
# AN EXPECTATION IS NOT A MEASUREMENT, AND THIS PROJECT HAS THE SCARS.
#
# 003 reported a PASS for an input that never compiled, because it looked for an
# output file instead of checking an exit status. 008's own first probe reported
# two objects identical because both compiles landed inside the same second -
# a gate that passes most of the time and fails at random, which is the same
# defect wearing different clothes.
#
# So this harness is built so that a PASS means something:
#
#   A POSITIVE CONTROL RUNS FIRST. A unit containing `__TIME__` is genuinely
#   nondeterministic across a second boundary. If the gate cannot catch that, it
#   cannot catch anything, and the run stops before reporting anything else.
#
#   THE SEPARATION IS VERIFIED, NOT ASSUMED. Every pair of compiles is timed and
#   the elapsed wall time is asserted to exceed one second. A pair that happened
#   to run inside one second would be a measurement of nothing.
#
#   EVERY EXIT STATUS IS CHECKED. A missing object is a failure, never an
#   absence of evidence.
#
# It installs nothing, reads two binaries from the AOSP prebuilts and libuv
# read-only, and writes only under /tmp.
set -u

CC=${CC:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158/bin/clang}
READELF=${READELF:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158/bin/llvm-readelf}
SRC=${SRC:-/mnt/c/Development/repos/reference/libuv}
WORK=${WORK:-/tmp/librarian-023-det}
LIBUV="$WORK/libuv"

die() { echo "ABORTED: $*" >&2; exit 1; }

[ -x "$CC" ] || die "no clang at $CC"
# A run lock. This experiment clears $WORK and then measures inside it, so two
# concurrent runs delete each other's trees mid-flight - and the symptom is not
# an error about collisions but empty variables and a plausible-looking table.
# 018 recorded this as "my probe raced itself"; 010 rediscovered it. Set WORK to
# run two of these at once on purpose.
LOCK="$WORK/run.lock"
if [ -e "$LOCK" ]; then
  die "$LOCK exists: another run is using $WORK, or one was killed. Remove it, \
or set WORK to a directory of your own."
fi
rm -rf "$WORK" || die "cannot clear $WORK"
mkdir -p "$WORK" || die "cannot create $WORK"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT
mkdir -p "$WORK/a" "$WORK/b" || die "cannot create $WORK"

# The units are staged locally. 022's filesystem control measured the /mnt/c
# mount distorting timings; it would not change a byte comparison, but the same
# tree is used by both arms and a 9p mount is one more thing between the
# compiler and the answer.
[ -d "$SRC" ] || die "no libuv at $SRC; set SRC"
cp -r "$SRC/include" "$SRC/src" "$WORK/" 2>/dev/null
mkdir -p "$LIBUV"; mv "$WORK/include" "$WORK/src" "$LIBUV/" 2>/dev/null
[ -f "$LIBUV/src/fs-poll.c" ] || die "libuv did not stage into $LIBUV"

FLAGS=(-O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
       -DNDEBUG -I"$LIBUV/include" -I"$LIBUV/src")

# ---------------------------------------------------------------- the machinery

# Compile `src` twice into `out1` and `out2`, more than a second apart, and
# prove the separation happened. Returns 0 if the bytes match.
#
# `extra` carries per-arm flags. `dir1`/`dir2` are the working directories, so
# an arm can ask whether the compiler's cwd leaks into the object.
compile_pair() {
  local src="$1" out1="$2" out2="$3" dir1="$4" dir2="$5"; shift 5
  local t0 t1 elapsed
  t0=$(date +%s%N)
  ( cd "$dir1" && "$CC" "${FLAGS[@]}" "$@" -c "$src" -o "$out1" ) \
    || die "the first compile of $(basename "$src") failed"
  sleep 1.2
  ( cd "$dir2" && "$CC" "${FLAGS[@]}" "$@" -c "$src" -o "$out2" ) \
    || die "the second compile of $(basename "$src") failed"
  t1=$(date +%s%N)
  [ -s "$out1" ] || die "no object at $out1"
  [ -s "$out2" ] || die "no object at $out2"
  elapsed=$(( (t1 - t0) / 1000000 ))
  # The whole point of 008's correction: a pair inside one second proves
  # nothing, so the separation is asserted rather than hoped for.
  [ "$elapsed" -gt 1000 ] || die "the two compiles were $elapsed ms apart, so a \
clock with one-second granularity could have agreed by accident"
  cmp -s "$out1" "$out2"
}

# What differs, and which section it is in. A byte count alone does not say
# whether the difference is a clock, a path or code.
describe_difference() {
  local a="$1" b="$2"
  local n first
  n=$(cmp -l "$a" "$b" 2>/dev/null | wc -l)
  first=$(cmp -l "$a" "$b" 2>/dev/null | head -1 | awk '{print $1}')
  echo "    $n byte(s) differ, first at offset ${first:-?} of $(stat -c %s "$a")"
  if [ -x "$READELF" ] && [ -n "${first:-}" ]; then
    # Offsets from cmp are 1-based; section headers are 0-based.
    local off=$(( first - 1 ))
    "$READELF" -S "$a" 2>/dev/null | awk -v o="$off" '
      /^  \[/ {
        name=$2; if (name ~ /^[0-9]/) name=$3
        off=strtonum("0x" $(NF-5)); size=strtonum("0x" $(NF-4))
      }
      END {}' >/dev/null 2>&1
    local sec
    sec=$("$READELF" -S "$a" 2>/dev/null \
      | sed -n 's/^ *\[ *[0-9]*\] *\([^ ]*\) *[A-Z]* *[0-9a-f]* *\([0-9a-f]*\) *\([0-9a-f]*\).*/\1 \2 \3/p' \
      | awk -v o="$off" '{ s=strtonum("0x" $2); z=strtonum("0x" $3);
                           if (o >= s && o < s+z) print $1 }' | head -1)
    [ -n "$sec" ] && echo "    offset falls in section: $sec"
  fi
}

PASS=1
echo "######## Experiment 023: the determinism gate for C on Linux ########"
echo "clang:  $("$CC" --version 2>&1 | head -1)"
echo "target: $("$CC" --version 2>&1 | sed -n 2p)"
echo "flags:  ${FLAGS[*]:0:6} (no determinism flag; ELF has no TimeDateStamp)"
echo

# ------------------------------------------------- arm 0: the positive control
#
# A gate that can only say PASS is not a gate. Before anything is reported
# about libuv, the harness is shown catching nondeterminism it knows is there.
echo "=== arm 0: positive control - can this gate detect a clock at all? ==="
cat > "$WORK/clock.c" <<'EOF'
/* __TIME__ expands to the time of compilation, to the second. Two compiles
   more than a second apart must therefore differ, and a gate that reports
   these identical is broken. */
const char *built_at = __TIME__;
EOF
if compile_pair "$WORK/clock.c" "$WORK/a/clock.o" "$WORK/b/clock.o" \
                "$WORK/a" "$WORK/b"; then
  echo "  FAIL: two compiles of a unit containing __TIME__ came out identical."
  echo "        The gate cannot detect nondeterminism, so nothing it reports"
  echo "        below would mean anything. Stopping."
  exit 1
fi
echo "  PASS: the gate caught it."
describe_difference "$WORK/a/clock.o" "$WORK/b/clock.o"
echo

# --------------------------------------------------- arm 1: the gate, as shipped
echo "=== arm 1: the gate - real units, the flags 022 measured with ==="
for rel in src/fs-poll.c src/unix/core.c src/unix/linux.c; do
  u="$LIBUV/$rel"
  [ -f "$u" ] || { echo "  skip $rel: not present"; continue; }
  stem=$(basename "$rel" .c)
  if compile_pair "$u" "$WORK/a/$stem.o" "$WORK/b/$stem.o" \
                  "$WORK/a" "$WORK/b"; then
    echo "  PASS  $rel  $(stat -c %s "$WORK/a/$stem.o") bytes, identical"
  else
    echo "  FAIL  $rel"
    describe_difference "$WORK/a/$stem.o" "$WORK/b/$stem.o"
    PASS=0
  fi
done
echo

# ------------------------------------------- arm 2: does the cwd leak in at all
#
# The two compiles above ran in different directories already, which is the
# stronger form of the question: on Windows, 008 found debug information
# embedding the object's own absolute path and the whole command line. Without
# -g, nothing should depend on where the compiler stood.
echo "=== arm 2: debug information, which 008 found defeats identity ==="
for rel in src/fs-poll.c; do
  u="$LIBUV/$rel"
  stem=$(basename "$rel" .c)-g
  if compile_pair "$u" "$WORK/a/$stem.o" "$WORK/b/$stem.o" \
                  "$WORK/a" "$WORK/b" -g; then
    echo "  identical WITH -g, from two different directories: $rel"
    echo "    so debug information does not defeat identity here, unlike"
    echo "    008's finding on Windows"
  else
    echo "  differs WITH -g, from two different directories: $rel"
    describe_difference "$WORK/a/$stem.o" "$WORK/b/$stem.o"
    # A byte count says the objects differ; it does not say why. 008 decoded
    # the COFF field and compared it to the wall clock rather than reporting
    # "two objects differ", and the same standard applies here: show the
    # string, so the reader sees the cwd in the object rather than taking it
    # on trust.
    # .debug_str is a NUL-separated table, so the bytes are split on NUL
    # before matching. Grepping the raw object runs straight past the
    # terminator and prints several entries joined together, which reads as a
    # longer path than is really there.
    for side in a b; do
      found=$(tr '\0' '\n' < "$WORK/$side/$stem.o" \
              | grep -a -x -m1 "$WORK/$side" 2>/dev/null)
      echo "    object compiled in $WORK/$side embeds: ${found:-<not found as a whole entry>}"
    done
    echo "    the two directories differ by one character by construction, so"
    echo "    2 differing bytes is the smallest signal this could give, not a"
    echo "    measure of how much of the path is in there."
    echo "    this is the Linux form of 008's finding: debug information"
    echo "    records where the compiler stood, so identity needs -g off or"
    echo "    -ffile-prefix-map to normalise it. Not a gate failure: arm 1 is"
    echo "    the configuration this project keys on."
  fi
done
echo

echo "######## Result ########"
if [ "$PASS" -eq 1 ]; then
  echo "  determinism gate for C on Linux: PASS"
  echo "  and no flag was needed, where Windows needs"
  echo "  -mno-incremental-linker-compatible to stop clang writing a clock"
  echo "  into the COFF header."
  echo
  echo "  So experiment 022's figures can carry a recognition claim and not"
  echo "  only a cost one: there is such a thing as 'the object this input"
  echo "  produces' on this platform."
else
  echo "  determinism gate for C on Linux: FAIL"
  echo "  Identity has nothing to key on here until this passes, and 022's"
  echo "  cost figures stay cost figures."
  exit 1
fi
