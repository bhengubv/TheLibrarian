#!/usr/bin/env bash
# Compile every program here with `librarian cxx`, then ASSEMBLE, LINK AND RUN
# it. The last three are the gate: the front end producing a tree proves
# nothing, and three of the five defects this experiment found were a
# segmentation fault with no output at all.
#
# The assembler, the linker and libstdc++ are the system's. `librarian` emits
# x86-64 System V, so this has to run somewhere that is - the compiler itself
# may be a Windows binary, which is why the two halves are separate steps.
set -u

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BIN="${BIN:-$ROOT/target/debug/librarian}"
OUT="${OUT:-$HERE/out}"
CXX="${CXX:-c++}"
AS="${AS:-as}"

for tool in "$AS" "$CXX"; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "SKIP: no $tool on this machine; the front end can still be"
        echo "      checked with `librarian cxx -S`, but nothing can be run."
        exit 0
    }
done

# THE COMPILER AND THE TOOLCHAIN MAY NOT BE THE SAME OPERATING SYSTEM.
# `librarian` is built for whatever machine the author is on; the assembler
# and libstdc++ have to be a System V pair, because that is what the back end
# emits. On Windows with WSL those are two different worlds, so a Windows
# binary is handed Windows paths and everything else stays as it is.
win() {
    if [ -n "${WINPATHS:-}" ]; then
        wslpath -w "$1"
    else
        printf '%s' "$1"
    fi
}
case "$BIN" in
    *.exe) command -v wslpath >/dev/null 2>&1 && WINPATHS=1 ;;
esac

mkdir -p "$OUT"
pass=0
fail=0
for src in "$HERE"/programs/*.cpp; do
    name="$(basename "$src" .cpp)"
    if ! "$BIN" cxx -S "$(win "$src")" -o "$(win "$OUT/$name.s")" > "$OUT/$name.compile" 2>&1; then
        echo "FAIL $name: did not compile"
        sed 's/^/      /' "$OUT/$name.compile"
        fail=$((fail + 1))
        continue
    fi
    if ! "$AS" "$OUT/$name.s" -o "$OUT/$name.o" > "$OUT/$name.as" 2>&1; then
        echo "FAIL $name: the assembler refused the output"
        sed 's/^/      /' "$OUT/$name.as"
        fail=$((fail + 1))
        continue
    fi
    if ! "$CXX" "$OUT/$name.o" -o "$OUT/$name" > "$OUT/$name.link" 2>&1; then
        echo "FAIL $name: did not link"
        sed 's/^/      /' "$OUT/$name.link"
        fail=$((fail + 1))
        continue
    fi
    if ( cd "$OUT" && timeout 30 "./$name" > "$name.out" 2>&1 ); then
        echo "PASS $name"
        pass=$((pass + 1))
    else
        echo "FAIL $name: compiled and linked, did not run"
        sed 's/^/      /' "$OUT/$name.out"
        fail=$((fail + 1))
    fi
done

echo
echo "ran      $((pass + fail))"
echo "passed   $pass"
echo "failed   $fail"
[ "$fail" -eq 0 ]
