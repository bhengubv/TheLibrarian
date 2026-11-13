#!/usr/bin/env bash
# Compile the layout program with BOTH compilers, linked against each
# compiler's own build of the library, and diff the output.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$HERE/where.sh"

mapfile -t DIRS < <(echo | g++ -v -E -x c++ - 2>&1 |
    sed -n '/#include <...> search starts here/,/End of search list/p' |
    sed -e '1d' -e '$d' -e 's/^ //')
ARGS=()
for d in "${DIRS[@]}"; do ARGS+=(-isystem "$(wslpath -w "$d")"); done

g++ -std=c++17 -I "$T" "$HERE/sizes.cpp" "$W/tinyxml2.gcc.o" -o $W/sizes.gcc || exit 1
$W/sizes.gcc > $W/sizes.gcc.txt || exit 1

"$BIN" cxx -S "${ARGS[@]}" -I "$(wslpath -w "$T")" \
    "$(wslpath -w "$HERE/sizes.cpp")" -o "$(wslpath -w $W/sizes.s)" || exit 1
as $W/sizes.s -o $W/sizes.o || { echo "ASSEMBLE FAILED"; exit 1; }
c++ $W/sizes.o "$W/tinyxml2.lib.o" -o $W/sizes.lib || { echo "LINK FAILED"; exit 1; }
$W/sizes.lib > $W/sizes.lib.txt
echo "librarian exit=$?"

if diff -u $W/sizes.gcc.txt $W/sizes.lib.txt; then
    echo "LAYOUTS IDENTICAL"
else
    echo "LAYOUTS DIFFER"
fi
