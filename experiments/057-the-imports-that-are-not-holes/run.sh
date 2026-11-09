#!/usr/bin/env bash
# 057, the scanner's half. What the line scanner can and cannot answer about
# rung 3, which is the question `the-build-says.sh` then settles.
#
#   1. libuv, where six includes name a z/OS header. Two of the six were
#      INVISIBLE before this commit, because they are written `# include`.
#   2. re2, where 63 of 88 files read a dependency that is not in the
#      checkout - and with the four it declares in MODULE.bazel placed beside
#      it, exactly ONE is left.
#   3. CircleAI, the regression control: every published per-language figure
#      has to come back unchanged, since both fixes touch the shared index.
#
# Set DEPS to a directory holding abseil-cpp, googletest, benchmark and
# pybind11 at the versions re2 names to get step 2's second half. The clones:
#
#   git clone --depth 1 -b 20250814.1 https://github.com/abseil/abseil-cpp
#   git clone --depth 1 -b v1.17.0    https://github.com/google/googletest
#   git clone --depth 1 -b v1.9.4     https://github.com/google/benchmark
#   git clone --depth 1 -b v3.0.0     https://github.com/pybind/pybind11
#
# Writes only under WORK.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
[ -x "$BIN" ] || BIN="$ROOT/target/debug/librarian"
[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }

REF=${REF:-/c/Development/repos/reference}
LIBUV=${LIBUV:-"$REF/libuv"}
RE2=${RE2:-"$REF/re2"}
CIRCLEAI=${CIRCLEAI:-/c/Development/repos/CircleAI}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-057-scan"}
DEPS=${DEPS:-}

rm -rf "$WORK"; mkdir -p "$WORK"

win() { cygpath -w "$1" 2>/dev/null || echo "$1"; }

# The summary table plus the "N of M files can be described soundly" line.
summary() { sed -n '/^language /,/^$/p;/can be described soundly/p'; }

echo
echo "=== 1. libuv, and the six includes that name a z/OS header ==="
"$BIN" scan "$(win "$LIBUV")" --language c --per-file >"$WORK/libuv.txt" 2>&1
summary <"$WORK/libuv.txt"
echo "  the unresolved includes, by name:"
grep 'unresolved:' "$WORK/libuv.txt" | sed 's/.*unresolved: //;s/ looks in-project.*//' \
  | sort | uniq -c | sed 's/^/   /'
echo "  and the files they are in:"
grep -B1 'unresolved:' "$WORK/libuv.txt" | grep -oE '^[a-z/]+[a-zA-Z0-9_./-]+\.[ch]' \
  | sort -u | sed 's/^/    /'

echo
echo "=== 2. re2, whose dependencies are not in its own tree ==="
"$BIN" scan "$(win "$RE2")" --per-file >"$WORK/re2.txt" 2>&1
summary <"$WORK/re2.txt"
echo "  the unresolved includes, by library:"
grep 'unresolved:' "$WORK/re2.txt" | sed 's/.*unresolved: //;s|/.*||;s/ looks in-project.*//' \
  | sort | uniq -c | sort -rn | sed 's/^/   /'

if [ -n "$DEPS" ]; then
  echo
  echo "--- the same tree with re2's four declared dependencies beside it ---"
  for d in abseil-cpp googletest benchmark pybind11; do
    [ -d "$DEPS/$d" ] || { echo "  no $d under $DEPS, skipping"; DEPS=; break; }
  done
fi
if [ -n "$DEPS" ]; then
  T="$WORK/re2-tree"
  mkdir -p "$T/external"
  cp -r "$RE2" "$T/re2"; rm -rf "$T/re2/.git"
  for d in abseil-cpp googletest benchmark pybind11; do
    cp -r "$DEPS/$d" "$T/external/$d"; rm -rf "$T/external/$d/.git"
  done
  "$BIN" scan "$(win "$T")" --per-file >"$WORK/re2-deps.txt" 2>&1
  summary <"$WORK/re2-deps.txt"
  echo "  re2's OWN files still unresolved:"
  grep -B1 'unresolved:' "$WORK/re2-deps.txt" | grep -oE '^re2/[^ ]+' | sort -u \
    | sed 's/^/    /'
  echo "  and the dependencies' own, which are the same three classes again:"
  grep -B1 'unresolved:' "$WORK/re2-deps.txt" | grep -oE '^external/[^ ]+' | sort -u \
    | sed 's/^/    /'
fi

echo
echo "=== 3. the regression control: CircleAI's published figures ==="
if [ -d "$CIRCLEAI" ]; then
  "$BIN" scan "$(win "$CIRCLEAI")" >"$WORK/circleai.txt" 2>&1
  summary <"$WORK/circleai.txt"
  echo "  PASS is arkts 1017 of 1021, c# 1764 of 1783, go 539 of 539,"
  echo "  kotlin 580 of 581, python 977 of 981, rust 496 of 496."
else
  echo "  no tree at $CIRCLEAI, so the control did not run and the figures"
  echo "  above are unguarded."
fi

echo
echo "everything written under $WORK"
echo
echo "This half does not earn rung 3 and cannot: a line scanner cannot tell a"
echo "missing project header from a library nobody shipped. That is"
echo "the-build-says.sh, which asks CMake what it compiles and the compiler"
echo "what each unit opens."
