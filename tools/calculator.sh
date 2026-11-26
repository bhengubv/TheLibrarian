#!/usr/bin/env bash
#
# THE GATE FOR THE PRODUCT CLAIM: a codebase in each of the ten languages,
# compiled by TheLibrarian, producing an app that runs.
#
#   code base + TheLibrarian ==> APP x 10
#
# WHY THIS EXISTS WHEN tools/emitter.sh ALREADY REPORTS TEN GREEN ROWS. Those
# ten rows feed each front end a snippet hardcoded beside it - Rust's whole
# program is `fn main() { println!("librarian {}", 3 + 4); }`. MEASURED on
# 2026-11-26, the first time `emit` was able to take a file at all: handed a
# real source file from a real codebase, seven of the ten stop inside the
# LEXER, on one character. Java on `=`. Python on `-`. Rust on `#`. Go on a
# backtick. Swift and Kotlin on `:`. ArkTS on `'`.
#
# So ten green rows there meant ten snippets, and this project reported it as
# ten languages. A suite whose subject is a constant written beside the thing
# it tests cannot fail, and `src/harnesses.rs` has the rule it broke: a total
# that is green by omission is the one outcome this suite may not produce.
#
# WHAT THIS ONE ASKS INSTEAD. One program, written once per language, read
# from a FILE on disk that anybody can open and change:
#
#   collection/calculator/calc.<ext>  ->  librarian emit  ->  the real runtime
#
# and the runtime's own output is the judge. PASS means the five lines below
# came back byte for byte. Nothing else is a pass.
#
# A CALCULATOR AND NOT A PRINT, for the reason emitter.sh gives for computing
# `3 + 4` rather than printing `7`: a gate that accepts a printed constant
# passes on a front end that cannot add. This one needs four operators, an
# integer division that truncates, and the results interleaved with text - so
# a row cannot pass without a lexer, a parser, a binder and a lowering that
# handle more than one shape of statement.
#
# INTEGER DIVISION IS DELIBERATE AND IT IS WHERE THE LANGUAGES DIVERGE. 7/5 is
# 1 in C, C++, C#, Java, Kotlin, Go, Rust and Swift; it is 1.4 in Python and in
# ArkTS. Those two have to say so in their own idiom - `//` and a truncation -
# and that is the point: ten real programs in ten languages, not one program
# spelled ten ways.
#
# RED BEFORE GREEN. This suite is written before a single calculator exists,
# and every row fails naming the file it cannot find. That is the state of the
# work, which is the only thing a gate is for.
set -u

L=${L:-$HOME/librarian-target/release/librarian}
W=${W:-$HOME/calculator-gate}
HERE=$(cd "$(dirname "$0")/.." && pwd)
SRC=${SRC:-$HERE/collection/calculator}

# THE CONTRACT, IN ONE PLACE. Every row's program must print this and nothing
# else. Written here rather than beside each program, so ten programs cannot
# drift into ten different answers.
WANT=$(printf 'librarian calculator\n7 + 5 = 12\n7 - 5 = 2\n7 * 5 = 35\n7 / 5 = 1')

PASSED=0
FAILED=0
# Which rows ask a question no other row asks. Ten rows are not ten questions
# where two languages share an encoder - one machine-code target for Rust,
# Swift and Go, one JVM for Java and Kotlin - and emitter.sh learned that the
# hard way, reporting ten greens for seven questions. Here the PROGRAMS differ
# per language even where the encoder does not, so the count is reported and
# not assumed.
QUESTIONS=""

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
echo "  one calculator per language, compiled by us, judged by its runtime"
echo "  sources: $SRC"
echo

# A .NET assembly needs a runtimeconfig.json beside it naming the framework to
# load. The compiler does not write it - it is the host's file - so it is
# written here, before the row, the same way emitter.sh does it.
V=$(dotnet --list-runtimes 2>/dev/null | awk '/Microsoft.NETCore.App/{print $2}' | tail -1)
cat > p.runtimeconfig.json <<JSON
{
  "runtimeOptions": {
    "framework": { "name": "Microsoft.NETCore.App", "version": "${V:-10.0.0}" },
    "rollForward": "latestMinor"
  }
}
JSON

# row <name> <language> <source> <artifact> <runner> <question>
#
# THE REFUSAL COMES FROM THE PRODUCT, NOT FROM THIS SCRIPT. A shell script
# asserting that a language cannot compile a calculator is the script's
# opinion. `librarian emit` saying so is the tree's own answer, and it is what
# has to change when the work is done.
row() {
    local name=$1 lang=$2 src=$3 art=$4 runner=$5 question=$6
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
    got=$(eval "$runner" 2>/dev/null)
    if [ "$got" = "$WANT" ]; then
        QUESTIONS="$QUESTIONS$question
"
        pass "$name" "compiled here, ran on its runtime, all four answers right"
    else
        local one
        one=$(printf '%s' "$got" | tr '\n' '|' | cut -c1-64)
        fail "$name" "ran and printed \"${one:-nothing}\""
    fi
}

# ---------------------------------------------------- machine code, then a link
row c      c      calc.c      c.out       './c.out'                c
row c++    c++    calc.cpp    x.out       './x.out'                cxx
row rust   rust   calc.rs     r.out       './r.out'                rust
row swift  swift  calc.swift  s.out       './s.out'                swift
row go     go     calc.go     g.out       './g.out'                go

# ------------------------------------------------ bytecode, then a real runtime
row 'c#'   'c#'   calc.cs     p.exe       'dotnet p.exe'           cs
# A JVM class has to match its file, so the two JVM rows need two names: one
# output deleting the other's is a failure that reads as "reported success and
# wrote nothing" about a compiler that had just written it.
row java   java   Calc.java   Calc.class  'java -cp . Calc'        java
row kotlin kotlin Calc.kt     CalcK.class 'java -cp . CalcK'       kotlin
# A sourceless .pyc is importable by the name of the file, so the artifact has
# to be `calc.pyc` for `import calc` to find it.
row python python calc.py     calc.pyc    'python3 -c "import calc"' python
row arkts  arkts  calc.ets    a.abc \
    'LD_LIBRARY_PATH=${ARK_BIN:-/opt/ohos-sdk/unpacked/previewer/common/bin}:${ARK_DEP:-$HOME/arkdeps} ${ARK_HOST:-$HOME/arkhost/arkhost} a.abc' \
    arkts

DISTINCT=$(printf '%s' "$QUESTIONS" | sed '/^$/d' | sort -u | wc -l)
echo
echo "  $PASSED of 10 languages turned a source file into an app that runs"
echo "  $DISTINCT distinct question(s) answered"
echo
echo "######## $PASSED passed, $FAILED failed ########"
printf 'tally %s asked=%d failed=%d\n' calculator "$((PASSED + FAILED))" "$FAILED"
[ "$FAILED" -eq 0 ]
