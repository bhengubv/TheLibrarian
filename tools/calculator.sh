#!/usr/bin/env bash
#
# THE GATE FOR THE PRODUCT CLAIM: a program in each of the ten languages,
# compiled by TheLibrarian, that you can give numbers to and get answers from.
#
#   code base + TheLibrarian ==> APP x 10
#
# WHY THIS SUITE EXISTS, AND IT HAS BEEN WRONG TWICE ALREADY.
#
# `tools/emitter.sh` reports ten of ten green and that counts ten SNIPPETS:
# every row feeds a front end a program written as a constant beside the
# encoder, Rust's being `println!("librarian {}", 3 + 4)`. So this suite was
# written to read real files off disk instead.
#
# Its FIRST version still proved nothing. The ten programs printed 7+5, 7-5,
# 7*5 and 7/5 - four sums fixed in their own source - and all ten passed. A
# program that takes no input CANNOT BE TOLD from one that prints constants,
# which is the same defect in a new costume: the subject was still written by
# whoever wanted the row green.
#
# Its SECOND version fed them numbers, which fixed that, and then had TWO
# CONTRACTS because only three of the ten could be told WHICH operator to
# apply. The other seven printed all four answers. That was honest and it was
# still a table where seven rows answered an easier question than three - and
# a reader scanning ten greens would not have seen which.
#
# NOW THERE IS ONE CONTRACT AND EVERY ROW ANSWERS IT. Each program is given a
# number, an operator and a number, and has to apply THAT operator.
#
# FOUR RUNS PER LANGUAGE, AND EACH IS THERE BECAUSE A PROGRAM COULD PASS
# WITHOUT IT. One that ignored the operator and always multiplied would pass a
# single `*` run and fail the `-` run. One with no final `else` would pass both
# and fall over on `^`. One that divided by whatever it was given would pass
# all three and then take a hardware fault - or throw - on a zero divisor,
# which is not a wrong answer anybody can read. So:
#
#   100 * 7   ->  100 * 7 = 700
#   100 - 7   ->  100 - 7 = 93
#   100 ^ 7   ->  ^ is not an operator I know
#   100 / 0   ->  cannot divide by zero
#
# 100 and 7 appear in none of these programs, and nor do all three operators:
# no row can pass by printing something it was written holding.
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
echo "  one calculator per language, compiled by us, GIVEN A SUM TO DO, and"
echo "  judged on what it prints back. Four runs each: two different"
echo "  operators, one it should refuse, and a divide by zero it has to"
echo "  catch before the machine does. None of these numbers or operators"
echo "  appear in any of these programs."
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

# THE THREE SUMS AND THEIR ANSWERS, written here rather than in the programs,
# so ten programs cannot drift into ten different answers.
#
# ONE INPUT SHAPE FOR ALL TEN: three lines. `scanf("%d %c %d")` reads across
# newlines, a Scanner's `nextInt`/`next` take whitespace-separated tokens,
# `fmt.Scan` does the same, and `readLine()`/`input()`/`ReadLine()` take a
# line each. Three lines is what all of them agree about.
SUM1=$(printf '100\n*\n7\n')
WANT1=$(printf '100 * 7 = 700')
SUM2=$(printf '100\n-\n7\n')
WANT2=$(printf '100 - 7 = 93')
SUM3=$(printf '100\n^\n7\n')
WANT3=$(printf '^ is not an operator I know')
SUM4=$(printf '100\n/\n0\n')
WANT4=$(printf 'cannot divide by zero')

# row <name> <language> <source> <artifact> <runner>
#
# THE REFUSAL COMES FROM THE PRODUCT, NOT FROM THIS SCRIPT. A shell script
# asserting that a language cannot compile a calculator is the script's
# opinion; `librarian emit` saying so is the tree's own answer, and it is what
# has to change when the work is done.
row() {
    local name=$1 lang=$2 src=$3 art=$4 runner=$5
    if [ ! -f "$SRC/$src" ]; then
        fail "$name" "no calculator at collection/calculator/$src"
        return
    fi
    local err
    if ! err=$("$L" emit "$lang" "$SRC/$src" -o "$art" 2>&1 >/dev/null); then
        fail "$name" "$(printf '%s' "$err" | head -1 | sed 's/^error: //' | cut -c1-72)"
        return
    fi
    if [ ! -s "$art" ]; then
        fail "$name" "reported success and wrote nothing"
        return
    fi
    # THE RUNTIME IS THE JUDGE, and its exit status is not enough: a program
    # that prints the wrong arithmetic exits 0 just as happily. The unknown
    # operator is the one run where a non-zero status is right, so the status
    # is ignored throughout and only the output is read.
    local i=0 got
    for pair in 1 2 3 4; do
        i=$pair
        local input want
        eval "input=\$SUM$pair"
        eval "want=\$WANT$pair"
        got=$(printf '%s' "$input" | eval "$runner" 2>/dev/null)
        if [ "$got" != "$want" ]; then
            local one
            one=$(printf '%s' "$got" | tr '\n' '|' | cut -c1-44)
            fail "$name" "given run $i it said \"${one:-nothing}\""
            return
        fi
    done
    pass "$name" "did the sum it was given, all four times"
}

echo "  --- given a number, an operator and a number"
row c      c      calc.c      c.out       './c.out'
row c++    c++    calc.cpp    x.out       './x.out'
row 'c#'   'c#'   calc.cs     cs.dll      'dotnet cs.dll'
row rust   rust   calc.rs     r.out       './r.out'
row swift  swift  calc.swift  s.out       './s.out'
row go     go     calc.go     g.out       './g.out'
row java   java   Calc.java   Calc.class  'java -cp . Calc'
row kotlin kotlin Calc.kt     CalcK.class 'java -cp . CalcK'
row python python calc.py     calc.pyc    'python3 -c "import calc"'
row arkts  arkts  calc.ets    a.abc \
    'LD_LIBRARY_PATH=${ARK_BIN:-/opt/ohos-sdk/unpacked/previewer/common/bin}:${ARK_DEP:-$HOME/arkdeps} ${ARK_HOST:-$HOME/arkhost/arkhost} a.abc'

echo
echo "  $PASSED of 10 languages were told which sum to do and did it"
echo
echo "######## $PASSED passed, $FAILED failed ########"
printf 'tally %s asked=%d failed=%d\n' calculator "$((PASSED + FAILED))" "$FAILED"
[ "$FAILED" -eq 0 ]
