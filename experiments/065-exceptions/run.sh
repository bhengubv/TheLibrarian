#!/usr/bin/env bash
# EXCEPTIONS, COMPILED BY OUR OWN COMPILER, LINKED AND RUN.
#
# A compiler that accepts `try` and produces a program that does not catch is
# worse than one that refuses it, so every case here is RUN and its output
# compared. Nothing is checked by reading the assembly.
#
# Our compiler is a Windows binary; the unwinder, libstdc++ and the loader are
# Linux. So the object is produced here, and the link and the run happen under
# WSL. `clang` assembles our System V output; g++ links it, because the
# program needs libstdc++ for `__cxa_throw` and the typeinfos of the built-in
# types.
#
# THE LAST TWO CASES EXPECT A REFUSAL. They are the holes that are still open,
# and a refusal is the whole point of them: see RESULT.md.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/../.." && pwd)
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
O=${O:-$HERE/work}
AS=${AS:-clang}
AS_FLAG=${AS_FLAG:---target=x86_64-unknown-linux-gnu}
mkdir -p "$O"
cp "$HERE"/cases/*.cpp "$O/" || exit 1

# The C++ include path, from the compiler that owns it, as Windows paths. A
# SCRIPT FILE rather than `bash -lc`, because wsl.exe loses the shell
# variables inside a command string; MSYS2_ARG_CONV_EXCL because git-bash
# rewrites a Unix-looking argument into a Windows one.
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
  [ -n "$d" ] && ISYS+=(-isystem "$d")
done < <(MSYS2_ARG_CONV_EXCL='*' wsl.exe -d Ubuntu-24.04 -- bash "$WSL_O/dirs.sh" 2>/dev/null | tr -d '\r')
[ "${#ISYS[@]}" -gt 0 ] || { echo "no C++ include path from g++ under WSL"; exit 1; }

pass=0; fail=0
gate() {
  if [ "$2" = "$3" ]; then printf 'PASS  %s\n' "$1"; pass=$((pass+1))
  else printf 'FAIL  %s\n        expected %s\n        got      %s\n' "$1" "$2" "$3"; fail=$((fail+1)); fi
}

# $1 = case, $2 = the program's expected output, newlines written as `|`
run_case() {
  local n=$1 want=$2
  ( cd "$O" && "$BIN" cxx -c "$n.cpp" -o "$n.o" "${ISYS[@]}" \
      --assembler "$AS" --assembler-flag "$AS_FLAG" ) > "$O/$n.log" 2>&1
  if [ ! -f "$O/$n.o" ]; then
    printf 'FAIL  %s (our compiler refused it)\n' "$n"
    grep '^error' "$O/$n.log" | head -2 | sed 's/^/        /'
    fail=$((fail+1)); return
  fi
  cat > "$O/link.sh" <<INNER
cd "$WSL_O" && g++ -o $n.bin $n.o 2>&1 && ./$n.bin
INNER
  local got
  got=$(MSYS2_ARG_CONV_EXCL='*' wsl.exe -d Ubuntu-24.04 -- bash "$WSL_O/link.sh" 2>&1 | tr -d '\r' | tr '\n' '|')
  gate "$n" "$want" "$got"
}

# $1 = case, $2 = text the refusal has to contain
refuse_case() {
  local n=$1 want=$2
  rm -f "$O/$n.o"
  ( cd "$O" && "$BIN" cxx -c "$n.cpp" -o "$n.o" "${ISYS[@]}" \
      --assembler "$AS" --assembler-flag "$AS_FLAG" ) > "$O/$n.log" 2>&1
  if [ -f "$O/$n.o" ]; then
    gate "$n is refused" "refused" "compiled"
  elif grep -q "$want" "$O/$n.log"; then
    gate "$n is refused, and says why" "refused" "refused"
  else
    printf 'FAIL  %s was refused for the wrong reason\n' "$n"
    grep '^error' "$O/$n.log" | head -2 | sed 's/^/        /'
    fail=$((fail+1))
  fi
}

echo
echo "######## throw and catch, run ########"
run_case basic       'caught 42|'
run_case order       'int handler|'
run_case ellipsis    'caught something|'
run_case across      'deep threw|caught 7|'
run_case cls         'caught E code 9|'
run_case byref       'caught ref 5|'
run_case derived     'caught base a=1|'
run_case strlit      'caught text|'
run_case loop        'total 206|'
run_case rethrow     'inner|outer|'
run_case uncaught_ok 'before|after|'

echo
echo "######## the holes, refused by name ########"
refuse_case baredtor 'cleanup landing pads are not emitted yet'
refuse_case nested   'inside another .try..s body is not emitted yet'

echo
printf '%d pass, %d fail\n' "$pass" "$fail"
[ "$fail" -eq 0 ]
