#!/usr/bin/env bash
# THE SAME FILE THROUGH BOTH COMPILERS, name for name.
#
# g++ compiles control.cpp and `nm` reads its symbols; this compiler does the
# same, and the two sorted lists are compared. A name that differs is a
# symbol no g++-compiled caller will resolve, which is the whole of what this
# experiment is about.
#
# `BIN` is the compiler, which may be a Windows binary: it emits assembly
# and the assembler on this side turns it into an object file.
set -u
D=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
W=${W:-$D/work}
BIN=${BIN:-$(cd "$D/../.." && pwd)/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$(cd "$D/../.." && pwd)/target/debug/librarian
mkdir -p "$W"

names() { nm --defined-only "$1" | awk '{print $3}' | grep -E '^_Z' | sort; }

echo "######## g++ ########"
g++ -std=c++11 -c "$D/control.cpp" -o "$W/gcc.o" || exit 1
names "$W/gcc.o" > "$W/gcc.names"
wc -l < "$W/gcc.names"

echo "######## librarian ########"
"$BIN" cxx -S -o "$(wslpath -w "$W/lib.s")" "$(wslpath -w "$D/control.cpp")" \
  < /dev/null || exit 1
as "$W/lib.s" -o "$W/lib.o" || exit 1
names "$W/lib.o" > "$W/lib.names"
wc -l < "$W/lib.names"

echo "######## the comparison ########"
if diff -u "$W/gcc.names" "$W/lib.names"; then
  echo "IDENTICAL: $(wc -l < "$W/gcc.names") names agree exactly"
else
  echo "DIFFERENT"
fi
