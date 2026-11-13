#!/usr/bin/env bash
# THE SAME JOIN, ON REAL C++: tinyxml2, through `build-c`.
#
# The synthetic tree in `join.sh` proves the DECISIONS, because six units over
# three headers is the smallest tree in which a skip is visible. It proves
# nothing about reading real C++: its headers are nine lines and open nothing.
#
# tinyxml2 is the tree experiment 061 built and ran under tinyxml2's own test
# suite. Its library unit opens around forty libstdc++ headers, so this is the
# gate for the key surviving a real include closure - thousands of
# declarations, of which a handful matter.
#
# ONE UNIT, so there is no skip to see here. What is checked is that the unit
# is keyed at all, that a second build recognises it, that the object is
# byte-identical, and that the key moves for a change and not for a comment.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/../.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
O=${O:-$HERE/work}
T=$O/tx2
CAT=$O/tx2-cat
REF=$(cd "$HERE/../061-tinyxml2-built-and-tested/tx2-src" 2>/dev/null && pwd)
[ -n "$REF" ] || { echo "experiment 061's tinyxml2 tree is not here; run 061 first"; exit 1; }
AS=${AS:-clang}
AS_FLAG=${AS_FLAG:---target=x86_64-unknown-linux-gnu}

mkdir -p "$O"

# THE C++ INCLUDE PATH, from the compiler that owns it, as Windows paths -
# our compiler is a Windows binary reading a WSL filesystem over UNC.
#
# Also MSYS2_ARG_CONV_EXCL below, because git-bash rewrites an argument that
# looks like a Unix path into a Windows one: `/mnt/c/...` reached wsl.exe as
# `C:/Program Files/Git/mnt/c/...` and the script could not be found.
#
# A SCRIPT FILE, NOT `bash -lc '...'`. Handed to wsl.exe as one command string,
# the shell variables inside it are lost: the array came back as a single `.`,
# every include directory was silently missing, and it surfaced as
# `cctype: no such file`.
cat > "$O/dirs.sh" <<'INNER'
mapfile -t DIRS < <(echo | g++ -v -E -x c++ - 2>&1 |
  sed -n '/#include <...> search starts here/,/End of search list/p' |
  sed -e '1d' -e '$d' -e 's/^ //')
for d in "${DIRS[@]}"; do wslpath -w "$d"; done
INNER
WSL_O=$(MSYS2_ARG_CONV_EXCL='*' wsl.exe -d Ubuntu-24.04 -- wslpath -u "$(cd "$O" && pwd -W)" 2>/dev/null | tr -d '\r')
[ -n "$WSL_O" ] || { echo "could not reach the work directory from WSL"; exit 1; }
ISYS=()
while read -r d; do
  [ -n "$d" ] && ISYS+=(--key-isystem "$d")
done < <(MSYS2_ARG_CONV_EXCL='*' wsl.exe -d Ubuntu-24.04 -- bash "$WSL_O/dirs.sh" 2>/dev/null | tr -d '\r')
[ "${#ISYS[@]}" -gt 0 ] || { echo "no C++ include path from g++ under WSL"; exit 1; }
printf 'include path: %d directory(ies) from g++ under WSL\n' "$(( ${#ISYS[@]} / 2 ))"

fresh_tree() {
  rm -rf "$T" "$CAT" 2>/dev/null
  mkdir -p "$T" "$CAT" || exit 1
  rm -rf "$T/obj"
  find "$T" -maxdepth 1 -type f -delete
  cp "$REF/tinyxml2.cpp" "$REF/tinyxml2.h" "$T/" || exit 1
}

build() {
  ( cd "$T" && "$BIN" build-c --root "$T" --catalogue "$CAT" \
      --policy "$1" --derive own-parse --per-unit \
      "${ISYS[@]}" --key-assembler "$AS" --key-assembler-flag "$AS_FLAG" \
      tinyxml2.cpp -- "$AS" "$AS_FLAG" -std=c++17 ) > "$O/tx2.txt" 2>&1
}
verdict() { awk -F'\t' '$1=="unit" {print $3}' "$O/tx2.txt"; }
wall() { awk -v p="$1" '$1==p {print $6}' "$O/tx2.txt"; }

pass=0; fail=0
gate() { if [ "$2" = "$3" ]; then printf 'PASS  %s\n' "$1"; pass=$((pass+1));
  else printf 'FAIL  %s\n        expected %s\n        got      %s\n' "$1" "$2" "$3"; fail=$((fail+1));
       sed -n '1,6p' "$O/tx2.txt" | sed 's/^/        /'; fi; }

echo
echo "######## cold, --policy published ########"
fresh_tree
build published
gate "tinyxml2.cpp compiled, and keyed by our own compiler" "compiled" "$(verdict)"
gate "nothing fell back to the AST-JSON route" "0" "$(grep -c '^fellback' "$O/tx2.txt")"
printf 'cold  %s ms, object %s bytes\n' "$(wall published)" "$(stat -c%s "$T/obj/tinyxml2.o" 2>/dev/null)"
cp "$T/obj/tinyxml2.o" "$O/tx2-fresh.o" || exit 1

echo
echo "######## nothing touched ########"
rm -rf "$T/obj"
build published
gate "a second build recognises it" "recognised" "$(verdict)"
if cmp -s "$O/tx2-fresh.o" "$T/obj/tinyxml2.o"; then d=same; else d=differs; fi
gate "the object off the shelf is byte-identical" "same" "$d"
printf 'warm  %s ms\n' "$(wall published)"

echo
echo "######## a comment in tinyxml2.h ########"
printf '\n// a comment nobody compiles\n' >> "$T/tinyxml2.h"
rm -rf "$T/obj"
build published
gate "published rebuilds it, its fingerprint being over bytes" "compiled" "$(verdict)"

# ---------------------------------------------------------------- THE KEY
#
# The three cases above this line are about a BUILD. These three are about the
# KEY itself, asked of our compiler directly rather than through a policy.
#
# Why not through `--policy eager`, which is the policy that consumes the key:
# under eager the OBJECT comes from the toolchain's compiler, not ours, so an
# eager build of tinyxml2 on this host measures whether clang can compile for
# Linux with WSL's libstdc++ over UNC. That is a fact about clang. The key is
# ours, so it is asked for on its own.
key() {
  ( cd "$T" && "$BIN" cxx --publish "$O/pub.txt" -fsyntax-only       "${KISYS[@]}" tinyxml2.cpp ) > /dev/null 2>&1 || { echo "COMPILE FAILED"; return; }
  grep '^KEY' "$O/pub.txt" | cut -f2
}
# The same directories, spelled as our compiler's own flag.
KISYS=()
for a in "${ISYS[@]}"; do
  if [ "$a" = "--key-isystem" ]; then KISYS+=(-isystem); else KISYS+=("$a"); fi
done

echo
echo "######## the key itself ########"
fresh_tree
base=$(key)
printf 'pristine                     %s
' "$base"
gate "the key is a digest" "64" "${#base}"
rows=$(grep -c '^PUB' "$O/pub.txt"); used=$(grep -c '^USE' "$O/pub.txt")
printf 'surface  %s published row(s), %s used
' "$rows" "$used"

printf '
// a comment nobody compiles
' >> "$T/tinyxml2.h"
got=$(key)
printf 'after a comment              %s
' "$got"
gate "a comment in tinyxml2.h does not move the key" "$base" "$got"

fresh_tree
printf '
namespace tinyxml2 { class NobodyCallsThis { public: int unused_field; }; }
' >> "$T/tinyxml2.h"
got=$(key)
printf 'after an unused class        %s
' "$got"
gate "a class nobody uses does not move the key" "$base" "$got"

fresh_tree
grep -q '^    int     _flags;' "$T/tinyxml2.h" || { echo "FAIL  the field this case edits is not in this tinyxml2"; fail=$((fail+1)); }
sed -i 's/^    int     _flags;/    long    _flags;/' "$T/tinyxml2.h"
got=$(key)
printf 'after StrPair::_flags moved  %s
' "$got"
if [ "$got" = "$base" ]; then moved=no; else moved=yes; fi
gate "a used class's layout DOES move the key" "yes" "$moved"

fresh_tree
sed -i 's/return _start == _end;/return _end == _start;/' "$T/tinyxml2.h"
got=$(key)
printf 'after an inline body changed %s
' "$got"
if [ "$got" = "$base" ]; then moved=no; else moved=yes; fi
gate "an inline body in a used class DOES move the key" "yes" "$moved"

echo
printf '%d gate(s) passed, %d failed
' "$pass" "$fail"
[ "$fail" = 0 ] && echo PASS || echo FAIL
exit "$fail"
