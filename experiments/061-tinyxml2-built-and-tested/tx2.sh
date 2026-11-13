#!/usr/bin/env bash
# tinyxml2, built by our own C++ front end, under tinyxml2's OWN test suite.
#
# THE CONTROL IS NOT OPTIONAL. g++ builds the same two units first and runs
# the same suite; its pass/fail counts are the floor. A case that fails in
# both builds is this machine or this suite. A case that fails only in
# librarian's build is a defect in librarian.
#
# Only the LIBRARY unit changes between the two runs. `xmltest.cpp` is built
# with g++ both times, so every call across the boundary is a g++ caller
# against a librarian callee - the ABI check at library scale.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$HERE/where.sh"

[ -x "$BIN" ] || { echo "NO BINARY"; exit 1; }

# The C++ system include path, straight from the compiler that owns it.
mapfile -t DIRS < <(echo | g++ -v -E -x c++ - 2>&1 |
    sed -n '/#include <...> search starts here/,/End of search list/p' |
    sed -e '1d' -e '$d' -e 's/^ //')
ISYS=()
for d in "${DIRS[@]}"; do ISYS+=(-isystem "$(wslpath -w "$d")"); done

if [ ! -d "$T" ]; then
  mkdir -p "$T"
  (cd "$REF" && tar cf - --exclude=.git .) | (cd "$T" && tar xf -) || exit 1
fi
mkdir -p "$W"

stage="${1:-all}"

# ---------------------------------------------------------------- the control
if [ "$stage" = all ] || [ "$stage" = gcc ]; then
  echo "######## the control: g++ ########"
  ( cd "$T" && g++ -std=c++17 -c tinyxml2.cpp -o "$W/tinyxml2.gcc.o" ) || exit 1
  ( cd "$T" && g++ -std=c++17 -c xmltest.cpp -o "$W/xmltest.o" ) || exit 1
  g++ "$W/xmltest.o" "$W/tinyxml2.gcc.o" -o "$W/xmltest.gcc" || exit 1
  rm -rf "$W/gcc-run"; mkdir -p "$W/gcc-run"
  (cd "$T" && tar cf - resources) | (cd "$W/gcc-run" && tar xf -)
  ( cd "$W/gcc-run" && stdbuf -o0 timeout 300 "$W/xmltest.gcc" > "$W/gcc.log" 2>&1 )
  echo "gcc exit=$?"
  tail -4 "$W/gcc.log"
fi

# ------------------------------------------------------------------ librarian
if [ "$stage" = all ] || [ "$stage" = lib ]; then
  echo "######## librarian cxx: tinyxml2.cpp ########"
  "$BIN" cxx -S "${ISYS[@]}" "$(wslpath -w "$T/tinyxml2.cpp")" \
      -o "$(wslpath -w "$W/tinyxml2.s")" || exit 1
  as "$W/tinyxml2.s" -o "$W/tinyxml2.lib.o" || { echo "ASSEMBLE FAILED"; exit 1; }
  g++ "$W/xmltest.o" "$W/tinyxml2.lib.o" -o "$W/xmltest.lib" || { echo "LINK FAILED"; exit 1; }
  rm -rf "$W/lib-run"; mkdir -p "$W/lib-run"
  (cd "$T" && tar cf - resources) | (cd "$W/lib-run" && tar xf -)
  ( cd "$W/lib-run" && stdbuf -o0 timeout 300 "$W/xmltest.lib" > "$W/lib.log" 2>&1 )
  echo "librarian exit=$?"
  tail -4 "$W/lib.log"
fi

# ----------------------------------------------------------------- the verdict
if [ "$stage" = all ] || [ "$stage" = cmp ]; then
  if [ -f "$W/gcc.log" ] && [ -f "$W/lib.log" ]; then
    echo "######## the comparison ########"
    for f in gcc lib; do
      printf '%-10s pass=%s fail=%s   %s\n' "$f" \
        "$(grep -c '^\[pass\]' "$W/$f.log" || true)" \
        "$(grep -c '^\[fail\]' "$W/$f.log" || true)" \
        "$(grep -m1 '^Pass ' "$W/$f.log" || true)"
    done
    # Every case, in order, with its two reported values - but not the timing
    # lines, which differ between any two runs of the same binary.
    diff <(grep -E '^\[(pass|fail)\]' "$W/gcc.log") \
         <(grep -E '^\[(pass|fail)\]' "$W/lib.log") \
      && echo "IDENTICAL on every case" || echo "THE TWO RUNS DIFFER"
  fi
fi
