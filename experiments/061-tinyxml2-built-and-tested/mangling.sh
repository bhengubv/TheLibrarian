#!/usr/bin/env bash
# The mangled names of one program, from both compilers, diffed.
#
# A mangled name is the whole of the contract with every other compiler, so it
# is asked of g++ rather than derived from the specification. Only the symbols
# the program DEFINES are compared: the undefined ones are libstdc++'s and
# identical by construction.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$HERE/where.sh"
mkdir -p "$W"

mapfile -t DIRS < <(echo | g++ -v -E -x c++ - 2>&1 |
    sed -n '/#include <...> search starts here/,/End of search list/p' |
    sed -e '1d' -e '$d' -e 's/^ //')
ISYS=()
for d in "${DIRS[@]}"; do ISYS+=(-isystem "$(wslpath -w "$d")"); done

g++ -std=c++17 -c "$HERE/mangling.cpp" -o "$W/mangling.gcc.o" || exit 1
"$BIN" cxx -S "${ISYS[@]}" "$(wslpath -w "$HERE/mangling.cpp")" \
    -o "$(wslpath -w "$W/mangling.s")" || exit 1
as "$W/mangling.s" -o "$W/mangling.lib.o" || { echo "ASSEMBLE FAILED"; exit 1; }

defined() {
    nm "$1" | awk 'NF==3 && $2!="U" && $3 ~ /^_Z/ {print $3}' | sort -u
}
defined "$W/mangling.gcc.o" > "$W/m.gcc.txt"
defined "$W/mangling.lib.o" > "$W/m.lib.txt"
echo "gcc defines $(wc -l < "$W/m.gcc.txt"), librarian defines $(wc -l < "$W/m.lib.txt")"
echo
echo "---- names g++ emits that we do not"
comm -23 "$W/m.gcc.txt" "$W/m.lib.txt" | while read -r n; do
    printf '  %s\n     %s\n' "$n" "$(echo "$n" | c++filt)"
done
echo "---- names we emit that g++ does not"
comm -13 "$W/m.gcc.txt" "$W/m.lib.txt" | while read -r n; do
    printf '  %s\n     %s\n' "$n" "$(echo "$n" | c++filt)"
done
echo
n=$(comm -12 "$W/m.gcc.txt" "$W/m.lib.txt" | wc -l)
echo "$n names agree exactly"
