#!/usr/bin/env bash
# 033's gate, run from WSL with the WINDOWS-BUILT compiler.
#
# `suite.sh` next to this expects a Linux-built `librarian` and `-c`. This one
# takes the same measurement with the `.exe`: it asks for assembly and runs
# `as` on this side, because the assembler lives only in the distribution.
#
# Experiment 033's gate, run again with the Windows-built compiler: the 35
# units libuv's cmake lists for Linux, linked into an archive, with libuv's
# own test suite built by gcc in both runs. The conversion fix in `cc::x86`
# touches every widening cast the C compiler emits, so the C result has to be
# taken again, not assumed.
set -u
# Every path from this script's own location: the work tree lives next to it
# and NOT in /tmp, which WSL2 discards when it shuts the distribution down.
S=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$S/../.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
REF=${REF:-$(cd "$SRC/../reference/libuv" && pwd)}
T=$S/uv-src
W=$S/uv-work
J=$(nproc)

[ -x "$BIN" ] || { echo "NO BINARY"; exit 1; }

if [ ! -d "$T" ]; then
  echo "######## copying libuv (the reference checkout is read-only) ########"
  mkdir -p "$T"
  (cd "$REF" && tar cf - --exclude=.git .) | (cd "$T" && tar xf -) || exit 1
fi
mkdir -p "$W/lib" "$W/gcc" "$W/test"

mapfile -t SYS < <(bash "$SRC/src/cc/sysinclude.sh")
[ "${#SYS[@]}" -gt 0 ] || { echo "no system include path"; exit 1; }
# The compiler is a Windows binary: every path it is given has to be one.
WSYS=()
for x in "${SYS[@]}"; do
  if [ "$x" = "-isystem" ]; then WSYS+=(-isystem); else WSYS+=("$(wslpath -w "$x")"); fi
done
DEFS=(-D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE -D_POSIX_C_SOURCE=200112)
GFLAGS=("${SYS[@]}" -I "$T/include" -I "$T/src" "${DEFS[@]}")

stage="${1:-all}"

if [ "$stage" = all ] || [ "$stage" = compile ]; then
  echo "######## the 35 units, with librarian ########"
  ok=0; fail=0
  : > "$W/fails.txt"
  # THE CHECKOUT IS CRLF, and a path with a carriage return in it is a
  # different path. And `-c` is not available here: the compiler is a Windows
  # binary and `as` lives only in this distribution, so it emits assembly and
  # the assembler is run on this side.
  tr -d '\r' < "$S/units.txt" > "$W/units.txt"
  while read -r u; do
    [ -n "$u" ] || continue
    b=$(basename "$u" .c)
    if timeout 300 "$BIN" cc -S -o "$(wslpath -w "$W/lib/$b.s")" "${WSYS[@]}" \
        -I "$(wslpath -w "$T/include")" -I "$(wslpath -w "$T/src")" "${DEFS[@]}" \
        "$(wslpath -w "$T/$u")" >/dev/null 2>"$W/e.txt" < /dev/null &&
       as "$W/lib/$b.s" -o "$W/lib/$b.o" 2>>"$W/e.txt"; then
      ok=$((ok+1))
    else
      fail=$((fail+1))
      printf '%s\t%s\n' "$u" "$(head -1 "$W/e.txt" | sed 's/^error: //')" >> "$W/fails.txt"
    fi
  done < "$W/units.txt"
  echo "librarian: $ok of $((ok+fail)) units compile"
  [ "$fail" -gt 0 ] && sed 's/^/  /' "$W/fails.txt"

  echo "######## the same 35 with gcc ########"
  while read -r u; do
    [ -n "$u" ] || continue
    gcc -w -c -o "$W/gcc/$(basename "$u" .c).o" "${GFLAGS[@]}" "$T/$u" < /dev/null ||
      echo "GCC FAILED: $u"
  done < "$W/units.txt"
  echo "gcc objects: $(ls "$W"/gcc/*.o 2>/dev/null | wc -l)   librarian objects: $(ls "$W"/lib/*.o 2>/dev/null | wc -l)"

  rm -f "$W/libuv_gcc.a" "$W/libuv_lib.a"
  ar rcs "$W/libuv_gcc.a" "$W"/gcc/*.o || exit 1
  ar rcs "$W/libuv_lib.a" "$W"/lib/*.o || exit 1
fi

if [ "$stage" = all ] || [ "$stage" = tests ]; then
  echo "######## the test suite, built with gcc both times ########"
  tr -d '\r' < "$T/CMakeLists.txt" \
    | awk 'index($0,"list(APPEND uv_test_sources")==index($0,"list(")&&$0~/uv_test_sources$/{f=1;next}
           f{last=($0~/\)[ \t]*$/);gsub(/[ \t)]/,"");if($0!="")print $0;if(last)exit}' \
    > "$W/test-units.txt"
  echo "test/runner-unix.c" >> "$W/test-units.txt"
  n=$(wc -l < "$W/test-units.txt")
  echo "test units listed: $n"
  [ "$n" -ge 150 ] || { echo "ABORTED: extracted $n test units; that is not the suite."; exit 1; }
  build_one() {
    gcc -w -c -o "$2/$(basename "$1" .c).o" -I "$3/include" -I "$3/src" \
      -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE \
      -D_POSIX_C_SOURCE=200112 "$3/$1" 2>&1 || echo "TEST BUILD FAILED: $1"
  }
  export -f build_one
  xargs -P "$J" -I{} bash -c 'build_one "$@"' _ {} "$W/test" "$T" \
    < "$W/test-units.txt" 2>&1 | head -20
  echo "test objects: $(ls "$W"/test/*.o 2>/dev/null | wc -l)"
  for which in gcc lib; do
    if gcc -o "$W/uv_run_tests_$which" "$W"/test/*.o "$W/libuv_$which.a" \
         -lpthread -ldl -lrt -lm -lutil 2>"$W/link-$which.txt"; then
      echo "linked: uv_run_tests_$which"
    else
      echo "LINK FAILED for $which:"
      grep -v "^$" "$W/link-$which.txt" | head -25 | sed 's/^/  /'
    fi
  done
fi

if [ "$stage" = all ] || [ "$stage" = run ]; then
  echo "######## running, ONE TEST AT A TIME ########"
  cd "$T" || exit 1
  tr -d '\r' < "$T/test/test-list.h" \
    | grep -oE "TEST_ENTRY[A-Z_]*[[:space:]]*\([[:space:]]*[a-zA-Z0-9_]+" \
    | sed -E 's/.*\([[:space:]]*//' | sort -u > "$W/names.txt"
  n=$(wc -l < "$W/names.txt")
  echo "tests listed: $n"
  [ "$n" -ge 400 ] || { echo "ABORTED: $n test names; that is not the suite."; exit 1; }
  for which in gcc lib; do
    [ -x "$W/uv_run_tests_$which" ] || { echo "no binary for $which"; continue; }
    : > "$W/fail-$which.txt"; : > "$W/timeout-$which.txt"
    p=0; fl=0; to=0
    while read -r name; do
      [ -n "$name" ] || continue
      timeout 60 "$W/uv_run_tests_$which" "$name" > "$W/t.txt" 2>&1 < /dev/null
      rc=$?
      case $rc in
        0) p=$((p+1)) ;;
        124) to=$((to+1)); echo "$name" >> "$W/timeout-$which.txt" ;;
        *) fl=$((fl+1)); echo "$name" >> "$W/fail-$which.txt" ;;
      esac
    done < "$W/names.txt"
    printf '%-10s pass=%d fail=%d timeout=%d\n' "$which" "$p" "$fl" "$to"
  done
  echo
  echo "######## failing under one and not the other ########"
  if diff <(sort "$W/fail-gcc.txt") <(sort "$W/fail-lib.txt") > "$W/d.txt"; then
    echo "none - the same tests fail in both builds"
  else
    sed 's/^/  /' "$W/d.txt"
  fi
fi
