#!/usr/bin/env bash
#
# THE GATE FOR THE PRODUCT CLAIM: a program in each of the ten languages,
# compiled by TheLibrarian, that you can give numbers to and get answers from.
#
#   code base + TheLibrarian ==> APP x 10
#
# WHY THIS SUITE EXISTS, AND IT HAS BEEN WRONG ONCE ALREADY.
#
# `tools/emitter.sh` reports ten of ten green and that counts ten SNIPPETS:
# every row feeds a front end a program written as a constant beside the
# encoder, Rust's being `println!("librarian {}", 3 + 4)`. So this suite was
# written to read real files off disk instead.
#
# Its first version still proved nothing. The ten programs printed 7+5, 7-5,
# 7*5 and 7/5 - four sums fixed in their own source - and all ten passed. A
# program that takes no input CANNOT BE TOLD from one that prints constants,
# which is the same defect in a new costume: the subject was still written by
# whoever wanted the row green.
#
# SO EVERY ROW IS FED NUMBERS IT COULD NOT HAVE KNOWN, and judged on what it
# prints back. 100 and 7 are not in any of these programs. A row cannot pass
# by printing anything it was written holding.
#
# TWO CONTRACTS, AND THE DIFFERENCE IS A GAP IN THE COMPILER RATHER THAN A
# CHOICE OF STYLE.
#
#   c, c++, c#   read a number, an operator and a number, and apply THAT
#                operator - which needs a comparison and a branch. These
#                three go through real front ends with real control flow.
#   the other    read two numbers and answer all four ways, because the two
#   six          lowered forms have no comparison and no jump - `crate::
#                lowering` says so itself, "no blocks and no jumps". They
#                compute from what you type; they cannot yet be told WHICH
#                sum to do. That is the next piece of work and it is named
#                here rather than hidden by a uniform-looking table.
#
# AND ONE ROW CANNOT BE WRITTEN AT ALL YET, which is why it is red. The
# standalone Ark virtual machine has no standard input: `print` is the VM's
# own builtin and there is no reader beside it, our host only starts the
# machine, and the real ArkTS way to get a number from somebody is a UI
# component or an `@ohos` API - neither of which exists without the
# application framework. A red row written before the work is this project's
# convention and the honest state of that one.
set -u

L=${L:-$HOME/librarian-target/release/librarian}
W=${W:-$HOME/calculator-gate}
HERE=$(cd "$(dirname "$0")/.." && pwd)
SRC=${SRC:-$HERE/collection/calculator}

PASSED=0
FAILED=0

say() { printf '  %-8s %-6s %s\n' "$1" "$2" "$3"; }
pass() {
    PASSED=$((PASSED + 1))
    say "$1" PASS "$2"
}
fail() {
    FAILED=$((FAILED + 1))
    say "$1" FAIL "$2"
}

[ -x "$L" ] || {
    echo "no librarian at $L"
    printf 'tally %s asked=0 failed=10\n' calculator
    exit 1
}

rm -rf "$W" && mkdir -p "$W" && cd "$W" || exit 1

echo "######## code base + TheLibrarian ==> APP x 10 ########"
echo
echo "  one calculator per language, compiled by us, GIVEN NUMBERS, judged on"
echo "  what it prints back. 100 and 7 appear in none of these programs."
echo "  sources: $SRC"
echo

# A .NET assembly needs a runtimeconfig.json beside it naming the framework to
# load. The compiler does not write it - it is the host's file - so it is
# written here, before the row.
V=$(dotnet --list-runtimes 2>/dev/null | awk '/Microsoft.NETCore.App/{print $2}' | tail -1)
cat > cs.runtimeconfig.json <<JSON
{
  "runtimeOptions": {
    "framework": { "name": "Microsoft.NETCore.App", "version": "${V:-10.0.0}" },
    "rollForward": "latestMinor"
  }
}
JSON

# THE TWO ANSWERS, for the two contracts above. Written here rather than in
# the programs, so ten programs cannot drift into ten different answers.
CHOSEN=$(printf '100 * 7 = 700')
ALLFOUR=$(printf '100 + 7 = 107\n100 - 7 = 93\n100 * 7 = 700\n100 / 7 = 14')
# Python says `//` in its own output because `//` is the operator it used -
# Python's `/` is true division and would print 14.285714285714286.
ALLFOUR_PY=$(printf '100 + 7 = 107\n100 - 7 = 93\n100 * 7 = 700\n100 // 7 = 14')

# row <name> <language> <source> <artifact> <runner> <input> <expected>
#
# THE REFUSAL COMES FROM THE PRODUCT, NOT FROM THIS SCRIPT. A shell script
# asserting that a language cannot compile a calculator is the script's
# opinion; `librarian emit` saying so is the tree's own answer, and it is what
# has to change when the work is done.
row() {
    local name=$1 lang=$2 src=$3 art=$4 runner=$5 input=$6 want=$7
    if [ ! -f "$SRC/$src" ]; then
        fail "$name" "no calculator at collection/calculator/$src"
        return
    fi
    local err got
    if ! err=$("$L" emit "$lang" "$SRC/$src" -o "$art" 2>&1 >/dev/null); then
        fail "$name" "$(printf '%s' "$err" | head -1 | sed 's/^error: //' | cut -c1-72)"
        return
    fi
    if [ ! -s "$art" ]; then
        fail "$name" "reported success and wrote nothing"
        return
    fi
    # THE RUNTIME IS THE JUDGE, and its exit status is not enough: a program
    # that prints the wrong arithmetic exits 0 just as happily.
    got=$(printf '%s' "$input" | eval "$runner" 2>/dev/null)
    if [ "$got" = "$want" ]; then
        pass "$name" "took the numbers it was given and answered correctly"
    else
        local one
        one=$(printf '%s' "$got" | tr '\n' '|' | cut -c1-58)
        fail "$name" "answered \"${one:-nothing}\""
    fi
}

echo "  --- given 100, then *, then 7"
row c      c      calc.c      c.out  './c.out'       '100
*
7
' "$CHOSEN"
row c++    c++    calc.cpp    x.out  './x.out'       '100
*
7
' "$CHOSEN"
row 'c#'   'c#'   calc.cs     cs.dll 'dotnet cs.dll' '100
*
7
' "$CHOSEN"

echo "  --- given 100 and 7"
row rust   rust   calc.rs     r.out       './r.out'          '100
7
' "$ALLFOUR"
row swift  swift  calc.swift  s.out       './s.out'          '100
7
' "$ALLFOUR"
row go     go     calc.go     g.out       './g.out'          '100
7
' "$ALLFOUR"
row java   java   Calc.java   Calc.class  'java -cp . Calc'  '100
7
' "$ALLFOUR"
row kotlin kotlin Calc.kt     CalcK.class 'java -cp . CalcK' '100
7
' "$ALLFOUR"
row python python calc.py     calc.pyc    'python3 -c "import calc"' '100
7
' "$ALLFOUR_PY"
row arkts  arkts  calc.ets    a.abc \
    'LD_LIBRARY_PATH=${ARK_BIN:-/opt/ohos-sdk/unpacked/previewer/common/bin}:${ARK_DEP:-$HOME/arkdeps} ${ARK_HOST:-$HOME/arkhost/arkhost} a.abc' \
    '100
7
' "$ALLFOUR"

echo
echo "  $PASSED of 10 languages took numbers from somebody and answered"
echo
echo "######## $PASSED passed, $FAILED failed ########"
printf 'tally %s asked=%d failed=%d\n' calculator "$((PASSED + FAILED))" "$FAILED"
[ "$FAILED" -eq 0 ]
