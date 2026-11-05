#!/usr/bin/env bash
# Link librarian's objects into libuv.a and run LIBUV'S OWN TEST SUITE against
# it, with gcc's build of the same 35 units as the control.
#
# WHY THE CONTROL IS NOT OPTIONAL: this suite opens sockets, spawns processes
# and reads /proc. Some of it will fail inside WSL for reasons that have
# nothing to do with a compiler. A test that fails in BOTH builds is this
# machine; a test that fails only in librarian's build is a defect in it.
#
# The tests themselves are built with gcc in both runs. That is deliberate:
# only the library under test changes, so every call across that boundary is a
# gcc caller against a librarian callee - the cross-compiler ABI check at
# library scale rather than on 20 hand-written shapes.
#
# The tree is copied to /tmp first. The reference checkout is read-only, and
# this suite writes files into its working directory.
set -u
export PATH="/home/geektrading/android/prebuilts/rust/linux-x86/1.88.0/bin:$PATH"
export CARGO_TARGET_DIR=/tmp/librarian-target
L=/tmp/librarian-target/debug/librarian
REF=/mnt/c/Development/repos/reference/libuv
T=/tmp/libuv-src
W=/tmp/libuv-lib
S=${S:-/mnt/c/Development/repos/TheLibrarian/experiments/033-libuv-built-and-tested}
J=$(nproc)

[ -x "$L" ] || { echo "NO BINARY - run the gate first"; exit 1; }
[ -d "$W/lib" ] || { echo "NO LIBRARIAN OBJECTS - run the gate first"; exit 1; }

if [ ! -d "$T" ]; then
  echo "######## copying the tree to /tmp (the reference checkout is read-only) ########"
  mkdir -p "$T"
  (cd "$REF" && tar cf - --exclude=.git .) | (cd "$T" && tar xf -) || exit 1
fi

FLAGS=(-I "$T/include" -I "$T/src" -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64
       -D_LARGEFILE_SOURCE -D_POSIX_C_SOURCE=200112)

echo "######## the control: the same 35 units with gcc ########"
mkdir -p "$W/gcc"
while read -r u; do
  [ -n "$u" ] || continue
  gcc -w -c -o "$W/gcc/$(basename "$u" .c).o" "${FLAGS[@]}" "$T/$u" || echo "GCC FAILED: $u"
done < "$S/units.txt"
echo "gcc objects: $(ls "$W"/gcc/*.o | wc -l)   librarian objects: $(ls "$W"/lib/*.o | wc -l)"

rm -f "$W/libuv_gcc.a" "$W/libuv_lib.a"
ar rcs "$W/libuv_gcc.a" "$W"/gcc/*.o || exit 1
ar rcs "$W/libuv_lib.a" "$W"/lib/*.o || exit 1
echo "archives: $(stat -c%s "$W/libuv_gcc.a") bytes (gcc), $(stat -c%s "$W/libuv_lib.a") bytes (librarian)"

echo
echo "######## the test suite, built with gcc both times ########"
# THE CHECKOUT IS CRLF. The first version of this anchored on `$` after
# `uv_test_sources`, matched nothing, and reported a suite of one file - then
# linked anyway and failed on an undefined `main`. Strip the carriage returns
# before matching anything that came through a Windows checkout.
tr -d '\r' < "$T/CMakeLists.txt" \
  | awk 'index($0,"list(APPEND uv_test_sources")==index($0,"list(")&&$0~/uv_test_sources$/{f=1;next}
         f{last=($0~/\)[ \t]*$/);gsub(/[ \t)]/,"");if($0!="")print $0;if(last)exit}' \
  > "$W/test-units.txt"
echo "test/runner-unix.c" >> "$W/test-units.txt"
n=$(wc -l < "$W/test-units.txt")
echo "test units listed: $n"
# A SELF-CHECK, because the first run reported 1 and carried on: libuv's suite
# is ~185 files and anything near one means the extraction broke, not that the
# suite is small.
[ "$n" -ge 150 ] || { echo "ABORTED: extracted $n test units; that is not the suite."; exit 1; }

mkdir -p "$W/test"
build_one() {
  gcc -w -c -o "$2/$(basename "$1" .c).o" -I "$3/include" -I "$3/src" \
    -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE \
    -D_POSIX_C_SOURCE=200112 "$3/$1" 2>&1 || echo "TEST BUILD FAILED: $1"
}
export -f build_one
xargs -P "$J" -I{} bash -c 'build_one "$@"' _ {} "$W/test" "$T" \
  < "$W/test-units.txt" 2>&1 | head -20
echo "test objects: $(ls "$W"/test/*.o | wc -l)"

for which in gcc lib; do
  if gcc -o "$W/uv_run_tests_$which" "$W"/test/*.o "$W/libuv_$which.a" \
       -lpthread -ldl -lrt -lm -lutil 2>"$W/link-$which.txt"; then
    echo "linked: uv_run_tests_$which"
  else
    echo "LINK FAILED for $which:"
    grep -v "^$" "$W/link-$which.txt" | head -25 | sed 's/^/  /'
  fi
done

echo
echo "######## running, ONE TEST AT A TIME ########"
# A WHOLE-SUITE RUN CANNOT BE THE MEASUREMENT. The first attempt ran the binary
# once with no arguments; it reached test 485 of 485 and then hung on `tty`,
# which has no controlling terminal in a non-interactive shell, and the whole
# run died on the outer 1800s timeout with the last hundred tests unreported.
# One test that blocks must not be able to take the result with it, so each
# test is its own process with its own timeout and its own verdict.
cd "$T" || exit 1
tr -d '\r' < "$T/test/test-list.h" \
  | grep -oE "TEST_ENTRY[A-Z_]*[[:space:]]*\([[:space:]]*[a-zA-Z0-9_]+" \
  | sed -E 's/.*\([[:space:]]*//' | sort -u > "$W/names.txt"
n=$(wc -l < "$W/names.txt")
echo "tests listed: $n"
[ "$n" -ge 400 ] || { echo "ABORTED: $n test names; that is not the suite."; exit 1; }
# The list is every test DECLARED, which includes Windows-only ones. They are
# not filtered out: both binaries are given exactly the same list, so whatever
# a name does here it does identically on both sides and the comparison is
# unaffected.
for which in gcc lib; do
  [ -x "$W/uv_run_tests_$which" ] || { echo "no binary for $which"; continue; }
  : > "$W/fail-$which.txt"; : > "$W/timeout-$which.txt"
  p=0; fl=0; to=0
  while read -r name; do
    [ -n "$name" ] || continue
    timeout 60 "$W/uv_run_tests_$which" "$name" > "$W/t.txt" 2>&1
    rc=$?
    case $rc in
      0) p=$((p+1)) ;;
      124) to=$((to+1)); echo "$name" >> "$W/timeout-$which.txt" ;;
      *) fl=$((fl+1)); echo "$name" >> "$W/fail-$which.txt" ;;
    esac
  done < "$W/names.txt"
  sort -o "$W/fail-$which.txt" "$W/fail-$which.txt"
  sort -o "$W/timeout-$which.txt" "$W/timeout-$which.txt"
  echo "-------- $which: $p passed, $fl failed, $to timed out"
done

echo
echo "######## the comparison ########"
if [ -s "$W/fail-gcc.txt" ] || [ -s "$W/fail-lib.txt" ]; then
  if [ -x "$W/uv_run_tests_lib" ]; then
    cat "$W/fail-gcc.txt" "$W/timeout-gcc.txt" | sort -u > "$W/bad-gcc.txt"
    cat "$W/fail-lib.txt" "$W/timeout-lib.txt" | sort -u > "$W/bad-lib.txt"
    echo "failing in BOTH - this machine, not the compiler:"
    comm -12 "$W/bad-gcc.txt" "$W/bad-lib.txt" | sed 's/^/  /'
    echo
    echo "failing ONLY with librarian's library - DEFECTS:"
    comm -13 "$W/bad-gcc.txt" "$W/bad-lib.txt" | sed 's/^/  /'
    echo
    echo "failing ONLY with gcc's library - unexpected, look at it:"
    comm -23 "$W/bad-gcc.txt" "$W/bad-lib.txt" | sed 's/^/  /'
  else
    echo "librarian's library did not link, so there is nothing to compare."
    echo "gcc's build failed these, which is this machine's own floor:"
    cat "$W/fail-gcc.txt" "$W/timeout-gcc.txt" | sort -u | sed 's/^/  /'
    exit 1
  fi
fi
