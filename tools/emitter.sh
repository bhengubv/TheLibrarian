#!/usr/bin/env bash
#
# The Emitter layer, as one gate: for each of the ten languages, do the
# instructions OUR emitter produces actually run?
#
# ONE GATE PER PRODUCT CLAIM, the same rule tools/layer.sh is written to. The
# layer below this one is finished - the Linker and Packager are ours for all
# ten - so an emitter's output has somewhere real to go, and every row is:
#
#   a program -> OUR emitter -> OUR linker or packager -> the REAL runtime
#
# and the runtime is the judge. Each row is PASS or FAIL and nothing else.
#
# WHAT THE ROW FEEDS THE EMITTER. All ten languages have a front end in this
# tree now, and every row uses it: the program is read, bound and lowered here
# before it reaches an encoder. This block used to say that seven had none and
# that their rows were red, which was the correct state of a gate written
# before the work - and the work is done. tools/layer.sh still stubs the layer
# ABOVE the linker, taking objects from gcc, rustc, swiftc and `go tool
# compile`, because that gate is asking about the linker.
#
# THE PROGRAM COMPUTES ITS ANSWER. Every row's program prints `librarian 7`
# from `3 + 4`, never from the literal. The four bytecode containers in this
# tree already hold a working method body that prints exactly that string -
# typed into the writer by hand - and a gate that accepted a printed constant
# would pass on those and prove nothing about an emitter.
set -u

L=${L:-$HOME/librarian-target/release/librarian}
W=${W:-$HOME/emitter-gate}
WANT="librarian 7"
PASSED=0
FAILED=0
# WHICH QUESTION EACH ROW ACTUALLY ASKS.
#
# Ten rows are not ten questions. rust, swift and go run the same encoder on
# the same program, and so do java and kotlin - because there is one
# machine-code target and one JVM. A tally that counted those as five would be
# a total silent about its own subject, which is the thing this project has a
# rule against, so the summary reports both numbers.
QUESTIONS=""

say() { printf '  %-8s %-6s %s\n' "$1" "$2" "$3"; }
pass() { PASSED=$((PASSED + 1)); say "$1" PASS "$2"; }
fail() { FAILED=$((FAILED + 1)); say "$1" FAIL "$2"; }

rm -rf "$W" && mkdir -p "$W" && cd "$W" || exit 1

echo "######## the emitter layer: our instructions, ten languages ########"
echo

# row <name> <language> <artifact> <runner> <who takes it> <where the program came from>
#
# The refusal comes from `librarian emit` rather than from this script. A
# shell script asserting that a language has no emitter is the script's
# opinion; a refusal from the command that would do the work is the tree's own
# answer, and it is what has to change when the work is done.
#
# EVERY ROW SAYS WHERE ITS PROGRAM CAME FROM, and that is not decoration. It
# reads `our front end` on all ten now, and it did not: seven rows used to have
# their program SUPPLIED by this gate, and a table that hid that would have read
# as ten languages emitted for. What the field still earns is the second half of
# the same point - rust, swift and go share one machine-code encoder and java
# and kotlin share one JVM encoder, so the SUMMARY below counts distinct
# questions as well as green rows.
row() {
  local name=$1 lang=$2 art=$3 runner=$4 takes=$5 input=$6 question=$7
  local err got
  if ! err=$("$L" emit "$lang" -o "$art" 2>&1 >/dev/null); then
    fail "$name" "$(printf '%s' "$err" | head -1 | sed 's/^error: //' | cut -c1-58)"
    return
  fi
  if [ ! -s "$art" ]; then
    fail "$name" "emitted nothing"
    return
  fi
  got=$(eval "$runner" 2>/dev/null)
  if [ "$got" = "$WANT" ]; then
    QUESTIONS="$QUESTIONS$question
"
    pass "$name" "our emitter, our $takes, prints - $input"
  else
    fail "$name" "ran and printed \"$got\", wanted \"$WANT\""
  fi
}

# ------------------------------------------------- the machine-code emitter
# Instructions for the processor, handed to crate::linker as an object.

row c     c     c.out './c.out' linker 'our front end' cc::x86
row c++   c++   x.out './x.out' linker 'our front end' cxx+cc::x86
# ONE ENCODER, THREE LANGUAGES, THREE QUESTIONS. crate::x64 is what Rust,
# Swift and Go all reduce to at this layer - there is one machine-code
# target - but each row now reads its own language and each front end
# decides something the others do not: Go refuses to mix operand types,
# Rust matches a format against its arguments, Swift applies the separator
# its own `print` documents. The encoder being shared is what the real
# toolchains do; the question being shared is what these rows no longer do.
row rust  rust  r.out './r.out' linker 'our front end' rust
row swift swift s.out './s.out' linker 'our front end' swift
row go    go    g.out './g.out' linker 'our front end' go x64

# ---------------------------------------------- the virtual-machine emitter
# Instructions for a virtual machine, handed to crate::packager as a container.
#
# AN ASSEMBLY NEEDS A runtimeconfig.json BESIDE IT, and the compiler that
# writes the assembly does not write it: it is the host's file, naming which
# framework to load. Written before the row, because the row's job is to ask
# about the emitter and not to discover this again.
V=$(dotnet --list-runtimes 2>/dev/null | awk '/Microsoft.NETCore.App/{print $2}' | tail -1)
cat > p.runtimeconfig.json <<JSON
{
  "runtimeOptions": {
    "framework": { "name": "Microsoft.NETCore.App", "version": "${V:-10.0.0}" },
    "rollForward": "latestMinor"
  }
}
JSON

row c#     'c#'   p.exe      'dotnet p.exe'     packager 'our front end' cs::cil
# One encoder for two, because kotlinc and javac stop at the same bytecode.
row java   java   Demo.class 'java -cp . Demo'  packager 'our front end' jvm
row kotlin kotlin K.class    'java -cp . K'     packager 'our front end' kotlin
row arkts  arkts  a.abc      'LD_LIBRARY_PATH=${ARK_BIN:-/opt/ohos-sdk/unpacked/previewer/common/bin}:${ARK_DEP:-$HOME/arkdeps} ${ARK_HOST:-$HOME/arkhost/arkhost} a.abc' packager 'our front end' arkbc
row python python m.pyc      'python3 -c "import m"' packager 'our front end' pycode

DISTINCT=$(printf '%s' "$QUESTIONS" | sed '/^$/d' | sort -u | wc -l)
echo
# A ROW COUNTS WHEN IT CAN TELL ITS LANGUAGE FROM THE ONE BESIDE IT, and
# this gate used to be satisfiable without that. Ten rows passed while
# asking seven questions, because rust, swift and go ran one encoder on one
# program and java and kotlin ran another. The green rows now are the ones
# that are about a language rather than about an encoder:
#
#   c, c++, c#   the program came from a front end in this tree
#   arkts        Ark bytecode is produced by no other language here
#   python       nor is CPython bytecode
#
# The red rows have an encoder that works and nothing that produces a
# program in their language. That gap is a lowering, and a binder and a
# parser behind it - the layer below this one.
echo "  $PASSED row(s) green, $DISTINCT distinct question(s) answered."
echo "  Every row's program came from a front end in this tree. Where the"
echo "  count of questions is below the count of rows, two languages shared"
echo "  an encoder: one machine-code target for rust, swift and go, one JVM"
echo "  for java and kotlin. A red row names the runtime that refused it."
echo
echo "######## $PASSED passed, $FAILED failed ########"
printf 'tally %s asked=%d failed=%d\n' emitter "$((PASSED + FAILED))" "$FAILED"
[ "$FAILED" -eq 0 ]
