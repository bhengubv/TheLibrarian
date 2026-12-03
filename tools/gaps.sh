#!/usr/bin/env bash
#
# ONE PROBE PER GAP, SO THAT A GAP CLOSING IS A COMMAND CHANGING ITS ANSWER.
#
# docs/GAPS.md is the engineering list: what this compiler cannot do, every
# line marked measured, read or unmeasured. It ends with a rule - "a gap
# leaves this page when a command on this machine shows it closed" - and
# until now there was no such command. The list was prose, and prose about a
# gap goes stale in both directions: a gap that was fixed stays on the page,
# and a gap that came back is not on it at all.
#
# So every gap in the register is a question here, and the register is
# src/gaps.rs: this script keeps NO list of its own, exactly as tools/all.sh
# keeps no list of suites. It asks `librarian gaps --tsv` for the ids and
# calls `probe_<id>` for each one. A gap with no probe is reported and NOT
# counted as asked, so the runner's count check fails the run - and a probe
# with no gap fails a test in src/gaps.rs.
#
# OPEN IS A FAILED QUESTION, AND THERE IS NO THIRD COLOUR.
# src/harnesses.rs says why at length: three rows here once carried a
# "report" verdict - counts and causes, nothing exiting non-zero - and that
# is how two real failures stayed out of the count for months. So this gate
# is RED BY THE NUMBER OF OPEN GAPS, deliberately and from its first run. A
# green run of this suite means the list is empty.
#
# WHAT A PROBE ASKS, EXACTLY. Every probe here runs the command that would do
# the work and reads its answer; where the probe produces a program, the
# program prints `librarian 7` from `3 + 4` and the RUNTIME is the judge, so
# a front end that accepts a construct and emits nonsense is OPEN rather
# than CLOSED. What a probe does not do is prove the feature finished: the
# day a gap closes, its real gate belongs in the suite that owns that claim -
# tools/calculator.sh for a program, src/cc/check.sh for C - and the line in
# docs/GAPS.md is replaced by the command that showed it closed.
#
# AND IT RUNS BESIDE A REAL TOOLCHAIN, because half of these probes ask our
# compiler about somebody else's headers and the other half run what they
# built. On a Windows host that means the distro, the same as tools/layer.sh
# and tools/calculator.sh: our binary is reached back across the boundary by
# tools/librarian-via-windows.sh.
set -u

L=${L:-$HOME/librarian-target/release/librarian}
W=${W:-$HOME/gaps-gate}
HERE=$(cd "$(dirname "$0")/.." && pwd)

# THE REFERENCE CORPUS, SPELLED THE WAY THE HOST YOU ARE STANDING ON SPELLS
# IT. Git Bash sees the Windows C: drive as /c and the distro sees it as
# /mnt/c; tools/compiler.sh records what the one-spelling version of this
# cost - a suite that aborted before its first file and printed no tally at
# all.
default_ref() {
  local c
  for c in /c/Development/repos/reference /mnt/c/Development/repos/reference; do
    [ -d "$c" ] && { printf '%s' "$c"; return; }
  done
  printf '%s' /c/Development/repos/reference
}
REF=${REF:-$(default_ref)}

WANT="librarian 7"
ASKED=0
OPEN=0
CLOSED=0

rm -rf "$W" && mkdir -p "$W" && cd "$W" || exit 1

[ -x "$L" ] || {
  echo "no librarian at $L"
  printf 'tally %s asked=0 failed=0\n' gaps
  exit 1
}

# The system include path, asked of the toolchain rather than guessed, for
# both languages. src/cc/sysinclude.sh is the one place that knows how to ask;
# C++ differs only in the `-x` it hands the driver, which is why that script
# takes it as a parameter rather than this one holding a second copy.
mapfile -t SYSC < <(bash "$HERE/src/cc/sysinclude.sh" 2>/dev/null)
mapfile -t SYSCXX < <(CC=g++ X=-xc++ bash "$HERE/src/cc/sysinclude.sh" 2>/dev/null)

# ------------------------------------------------------------------ one program
#
# Per language: the file a program goes in, the artifact our compiler makes of
# it, and the command that RUNS that artifact. A JVM requires the class to be
# named after its file, and the Kotlin row's class is the file's name with a K
# on it, which is why these are three tables and not one.
file_for() {
  case $1 in
    c) printf 'g.c' ;; c++) printf 'g.cpp' ;; 'c#') printf 'g.cs' ;;
    rust) printf 'g.rs' ;; swift) printf 'g.swift' ;; go) printf 'g.go' ;;
    java) printf 'G.java' ;; kotlin) printf 'G.kt' ;;
    python) printf 'g.py' ;; arkts) printf 'g.ets' ;;
  esac
}
art_for() {
  case $1 in
    c|c++|rust|swift|go) printf 'g.out' ;;
    'c#') printf 'g.dll' ;;
    java) printf 'G.class' ;; kotlin) printf 'GK.class' ;;
    python) printf 'g.pyc' ;; arkts) printf 'a.abc' ;;
  esac
}
run_for() {
  case $1 in
    c|c++|rust|swift|go) printf './g.out' ;;
    'c#') printf 'dotnet g.dll' ;;
    java) printf 'java -cp . G' ;; kotlin) printf 'java -cp . GK' ;;
    python) printf 'python3 -c "import g"' ;;
    arkts) printf 'LD_LIBRARY_PATH=${ARK_BIN:-/opt/ohos-sdk/unpacked/previewer/common/bin}:${ARK_DEP:-$HOME/arkdeps} ${ARK_HOST:-$HOME/arkhost/arkhost} a.abc' ;;
  esac
}

# A .NET assembly needs a runtimeconfig.json beside it naming the framework to
# load. The compiler does not write it - it is the host's file.
V=$(dotnet --list-runtimes 2>/dev/null | awk '/Microsoft.NETCore.App/{print $2}' | tail -1)
cat > g.runtimeconfig.json <<JSON
{
  "runtimeOptions": {
    "framework": { "name": "Microsoft.NETCore.App", "version": "${V:-10.0.0}" },
    "rollForward": "latestMinor"
  }
}
JSON

# The first line of an error, with our own temporary path taken off the
# front: `emit` copies its input to one, and the path was longer than the room
# the row has - so G-15's answer was a path and no message at all.
toolchain_cc() {
  if [ -n "${SHIMS:-}" ] && [ -f "$SHIMS/cc.cmd" ]; then
    printf '%s' "$SHIMS/cc.cmd"
  else
    printf 'cc'
  fi
}

first_line() {
  printf '%s' "$1" | head -1 | sed 's/^error: //' \
    | sed 's#^[A-Za-z]:[\\/][^ ]*librarian-emit-[0-9]*\.[a-z]*:#emit:#' | cut -c1-96
}

# emit <lang> from the text on standard input, run it, and want the answer.
# Prints the reason it did not work, or nothing.
emits() {
  local lang=$1 src art err got
  src=$(file_for "$lang"); art=$(art_for "$lang")
  cat > "$src"
  rm -f "$art"
  if ! err=$("$L" emit "$lang" "$src" -o "$art" 2>&1 >/dev/null); then
    printf '%s' "$(first_line "$err")"; return 1
  fi
  [ -s "$art" ] || { printf 'said yes and wrote nothing'; return 1; }
  got=$(eval "$(run_for "$lang")" 2>/dev/null)
  [ "$got" = "$WANT" ] && return 0
  printf 'ran and said "%s"' "$(printf '%s' "$got" | tr '\n' '|' | cut -c1-28)"
  return 1
}

# ------------------------------------------------------------------ §1 the front ends
#
# A real file of the language, from the reference corpus: a median-sized one,
# so the question is neither a stub nor the biggest file in the tree.
# Documentation and test directories are left out because a snippet in a
# tutorial is not what a compiler is for.
real_file() { # real_file <extension> <app>...
  local ext=$1; shift
  local app f
  for app in "$@"; do
    [ -d "$REF/$app" ] || continue
    # `-printf` rather than a `wc -c` per file: the corpus holds 1254 .cpp
    # files and a probe that spawns a process for each of them is a probe
    # nobody runs twice.
    f=$(find "$REF/$app" -name "*.$ext" -not -path '*/.git/*' \
          -not -path '*/doc*/*' -not -path '*/Documentation/*' \
          -not -path '*/test/*' -not -path '*/tests/*' -not -path '*/testing/*' \
          -printf '%s %p\n' 2>/dev/null \
        | sort -n | awk '{a[NR]=$0} END {if (NR) print a[int(NR/2)+1]}' | cut -d' ' -f2-)
    [ -n "$f" ] && { printf '%s' "$f"; return 0; }
  done
  return 1
}

reads_real() { # reads_real <lang> <extension> <app>...
  local lang=$1 ext=$2; shift 2
  local f err art
  if ! f=$(real_file "$ext" "$@"); then
    printf 'no real %s tree in %s' "$lang" "$REF"; return 1
  fi
  art=$(art_for "$lang")
  if err=$("$L" emit "$lang" "$f" -o "$art" 2>&1 >/dev/null); then
    printf 'read %s whole' "$(basename "$f")"; return 0
  fi
  printf '%s: %s' "$(basename "$f")" "$(first_line "$err")"
  return 1
}

probe_G_01() { reads_real rust   rs     craft-libs craft-launcher; }
probe_G_02() { reads_real swift  swift  xtool; }
probe_G_03() { reads_real go     go     .; }
probe_G_04() { reads_real java   java   .; }
probe_G_05() { reads_real kotlin kt     .; }
probe_G_06() { reads_real python py     AnyPS5 re2; }
probe_G_07() { reads_real arkts  ets    .; }

# Whether the test set covers the claim at all. Five of the ten languages
# have no tree here, so five of the probes above cannot be asked of real code
# however good the front end gets - which is a gap in the test set and not in
# the compiler, and is on the list for that reason.
probe_G_08() {
  local missing="" lang ext
  for pair in c:c c++:cpp 'c#':cs rust:rs swift:swift go:go java:java kotlin:kt python:py arkts:ets; do
    lang=${pair%:*}; ext=${pair##*:}
    real_file "$ext" . >/dev/null 2>&1 || missing="$missing $lang"
  done
  [ -z "$missing" ] && { printf 'all ten languages have a real tree in %s' "$REF"; return 0; }
  printf 'no tree for:%s' "$missing"
  return 1
}

# One probe, seven languages, and it names every one that refused. A gap
# closed for six of seven is open.
#
# AND IT NAMES WHOSE CAUSE THE REFUSAL IS. An audit of this suite on
# 2026-11-29 found four rows reporting somebody else's gap under their own id:
# a row about loops whose program the LEXER refuses has measured G-09 and
# written the answer down as if it were about loops, and the day G-09 closes
# nobody knows what these rows will say. So two things are measured instead of
# assumed. The PLAIN program of the same language - the calculator shape, no
# novelty in it at all - is compiled, and the error is checked for the lexer's
# own sentence. The row then says whose cause it is, in the answer, every run.
#
# MEASURED WHEN IT WENT IN: all ten plain programs compile and run, so these
# refusals are about the constructs after all - except where the error names a
# character, which is G-09 standing in front of the row.
# A LADDER OF BASELINES, because a refusal can belong to any rung below the
# row. PLAIN is the calculator shape - a name bound to the result of a read.
# DECL is that plus a local initialised from a literal, which is what G-10
# found missing. ASG is that plus an assignment to it, which is G-61 and which
# this page used to claim these front ends had. A row about loops whose program
# dies at `var n = 0`, or a long-branch row whose program dies at `n = n + 1`,
# has measured a lower rung - and says so now instead of reading as a sentence
# about loops or about branch offsets.
#
# A ROW IS NEVER BLAMED ON ITS OWN RUNG, which is why the gap's name is passed
# in: G-61 reporting `[an assignment, G-61]` would be true and useless.
blame() { # blame <gap> <lang> <why> - whose cause the refusal is, in a few words
  local gap=$1 lang=$2 why=$3 rung
  case $why in
    *'is not a character this reads'*) printf ' [the lexer, G-09]'; return ;;
  esac
  src_for plain "$lang" | emits "$lang" >/dev/null 2>&1 \
    || { printf ' [the plain program for this language does not compile either]'; return; }
  for rung in decl:'a local bound to a literal, G-10' asg:'an assignment, G-61'; do
    [ "${rung%%:*}" = "$gap" ] && continue
    src_for "${rung%%:*}" "$lang" | emits "$lang" >/dev/null 2>&1 \
      || { printf ' [%s]' "${rung#*:}"; return; }
  done
}
over() { # over <langs...>, each reading its program from src_for <gap> <lang>
  local gap=$1; shift
  local lang why bad=""
  for lang in "$@"; do
    if why=$(src_for "$gap" "$lang" | emits "$lang"); then continue; fi
    bad="$bad $lang: ${why:-refused}$(blame "$gap" "$lang" "${why:-}");"
  done
  [ -z "$bad" ] && { printf 'all of %s did it' "$*"; return 0; }
  printf '%s' "${bad# }"
  return 1
}

SEVEN="rust swift go java kotlin python arkts"
TEN="c c++ c# $SEVEN"

probe_G_09() { over sigil $SEVEN; }
probe_G_10() { over second $SEVEN; }
probe_G_11() { over array $SEVEN; }

# ------------------------------------------------------------------ §2 the three compilers
#
# The five libuv units our C front end still refuses, asked as the sweep asks
# them: our compiler against the same file with the same flags. Named rather
# than counted, because "29 of 50" is a number and these are five causes.
probe_G_12() {
  local tree=$REF/libuv
  [ -d "$tree" ] || { printf 'no libuv in %s' "$REF"; return 1; }
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local flags=("${SYSC[@]}" -I "$tree/include" -I "$tree/src" -I "$tree/test"
               -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)
  local ours=0 total=0 f why=""
  for f in "$tree"/src/unix/*.c; do
    # The units written for another operating system are not ours to build on
    # Linux, and the control compiler is what says so rather than a list of
    # filenames here.
    cc -S -o /dev/null -I "$tree/include" -I "$tree/src" -I "$tree/test" \
      -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE "$f" \
      >/dev/null 2>&1 || continue
    total=$((total + 1))
    "$L" cc -S -o "$W/one.s" "${flags[@]}" "$f" > "$W/one.txt" 2>&1 && continue
    ours=$((ours + 1))
    [ "$ours" -le 3 ] && why="$why $(basename "$f"): $(first_line "$(grep -m1 '^error' "$W/one.txt")" | cut -c1-34);"
  done
  [ "$ours" -eq 0 ] && { printf 'all %d units the control compiles, we compile' "$total"; return 0; }
  printf '%d of %d refused -%s' "$ours" "$total" "$why"
  return 1
}

probe_G_13() {
  [ "${#SYSCXX[@]}" -gt 0 ] || { printf 'no C++ include path on this host'; return 1; }
  local app f="" err
  for app in tinyxml2 re2 AnyPS5; do
    f=$(real_file cpp "$app") || f=$(real_file cc "$app") || continue
    [ -n "$f" ] && break
  done
  [ -n "$f" ] || { printf 'no real C++ tree in %s' "$REF"; return 1; }
  # -S AND NOT -fsyntax-only, which is the lesson G-12 above paid for: its
  # first probe syntax-checked both sides, and parsing a unit is not
  # generating code for it. G-13 was still asking the easier question when an
  # audit of this suite looked, on 2026-11-29, and it would have closed on the
  # day libstdc++ PARSED - with no C++ object ever produced.
  if ! err=$("$L" cxx -S -o real.s "${SYSCXX[@]}" \
               -I "$REF/$app" -I "$(dirname "$f")" "$f" 2>&1 >/dev/null); then
    printf '%s: %s' "$(basename "$f")" "$(first_line "$err")"
    return 1
  fi
  # The other half: the headers a real C++ file reaches for. tinyxml2 asks for
  # `<new>` and `<stdint.h>` and nothing else, so reading it whole is not an
  # answer about libstdc++.
  cat > std.cpp <<'CXX'
#include <string>
#include <vector>
#include <map>
#include <memory>
#include <algorithm>
int main() { return 0; }
CXX
  if ! err=$("$L" cxx -S -o std.s "${SYSCXX[@]}" std.cpp 2>&1 >/dev/null); then
    printf '%s compiles to assembly; libstdc++ does not: %s' \
      "$(basename "$f")" "$(first_line "$err")"
    return 1
  fi
  printf '%s compiles to assembly, and so do string, vector, map, memory and algorithm' \
    "$(basename "$f")"
  return 0
}

probe_G_14() {
  cat > e.cs <<'CS'
using System;
class G {
    public event Action Done;
    static void Main() { Console.WriteLine("librarian " + (3 + 4)); }
}
CS
  local err
  if err=$("$L" cs --parse-only e.cs 2>&1 >/dev/null); then
    printf 'an event declaration is read'; return 0
  fi
  printf '%s' "$(first_line "$err")"
  return 1
}

# `emit` is the command the ten-language gate calls and it passes no include
# path, so every real C and C++ file dies on its first #include. The ten
# calculators declare printf themselves for exactly this reason.
probe_G_15() {
  printf '#include <stdio.h>\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > i.c
  local err
  if ! err=$("$L" emit c i.c -o i.out 2>&1 >/dev/null); then
    printf '%s' "$(first_line "$err")"; return 1
  fi
  [ "$(./i.out 2>/dev/null)" = "$WANT" ] && { printf 'a real #include compiled and ran'; return 0; }
  printf 'compiled and did not print the answer'
  return 1
}

# ------------------------------------------------------------------ §3 the code we emit
probe_G_16() {
  printf 'int f(void) { int a = 3; int b = 4; int c = a + b; return c; }\n' > o.c
  "$L" cc -S o.c -o plain.s >/dev/null 2>&1 || { printf 'cc -S refused the program'; return 1; }
  "$L" cc -S -O2 o.c -o opt.s >/dev/null 2>&1 || { printf 'cc -S -O2 refused the program'; return 1; }
  # BETTER, NOT MERELY DIFFERENT. `-O2 changed the output` closed this row on
  # any difference at all, a worse one included, which is a gate that would go
  # green on an optimiser that lengthened the code.
  local a b
  a=$(wc -l < plain.s | tr -d ' '); b=$(wc -l < opt.s | tr -d ' ')
  if cmp -s plain.s opt.s; then
    printf -- '-O2 and no -O2 are byte-identical, %s lines' "$a"
    return 1
  fi
  [ "$b" -lt "$a" ] && { printf -- '-O2 emits %s lines against %s' "$b" "$a"; return 0; }
  printf -- '-O2 changed the output and did not shorten it: %s lines against %s' "$b" "$a"
  return 1
}

# TWO PROGRAMS, ONE QUESTION. The first is the function on its own, so the
# frame-reference count stays the number this row has always quoted. The
# second calls it and prints the answer, because `no frame slot` alone would
# close this row for a register allocator that produced WRONG code - and this
# suite found five constructs elsewhere that compile, run and answer wrongly.
probe_G_17() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  printf 'int f(int a, int b) { return a * b + a; }\n' > r.c
  "$L" cc -S r.c -o r.s >/dev/null 2>&1 || { printf 'cc -S refused the program'; return 1; }
  local slots got
  slots=$(grep -c -- '-[0-9]*(%rbp)' r.s)
  cat > rrun.c <<'C'
int printf(const char *, ...);
int f(int a, int b) { return a * b + a; }
int main(void) { printf("librarian %d\n", f(1, 6)); return 0; }
C
  "$L" cc "${SYSC[@]}" rrun.c -o rrun.out >/dev/null 2>&1 \
    || { printf '%s frame references, and the link refused the same function' "$slots"; return 1; }
  got=$(./rrun.out 2>&1)
  [ "$got" = "$WANT" ] \
    || { printf '%s frame references, and the program printed "%s"' "$slots" "$got"; return 1; }
  [ "$slots" -eq 0 ] && { printf 'two arguments and no frame slot, and the program is right'; return 0; }
  printf 'two arguments go through %s frame references, and the program is right' "$slots"
  return 1
}

probe_G_18() { over loop $TEN; }
probe_G_19() { over float $TEN; }

# A branch whose arms are longer than the short jump each machine encodes:
# the JVM's offset is a signed two bytes with no goto_w here, Ark's the same,
# and CPython's jump argument is ONE byte with no EXTENDED_ARG. Each machine
# gets a body sized past its own limit rather than one size for all three.
probe_G_20() {
  local bad="" lang n why
  for pair in python:200 java:5000 arkts:5000; do
    lang=${pair%:*}; n=${pair##*:}
    if why=$(long_branch "$lang" "$n" | emits "$lang"); then continue; fi
    bad="$bad $lang($n): ${why:-refused}$(blame long_branch "$lang" "${why:-}");"
  done
  [ -z "$bad" ] && { printf 'a long branch encodes on all three machines'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

probe_G_21() { over raise java kotlin python arkts; }
probe_G_22() { over operators $TEN; }

# NO ASSIGNMENT STATEMENT, which this page claimed these front ends had. It
# said "no statements beyond print, assign and branch", and the audit of
# 2026-11-29 put `n = 3 + 4;` to all ten: four take it and six do not. The row
# is below the loop rows on purpose - a loop needs an assignment, so this is
# underneath G-18 as well.
probe_G_61() { over asg $SEVEN; }

# ------------------------------------------------------------------ §4 correctness
#
# A `static inline` function in a header carries its BODY into every includer,
# and the own-parse key publishes the surface a unit USES rather than the
# unit's own code. So the body is changed here and nothing else: a key that
# does not move means a unit served from the shelf with the old body compiled
# into it, which is 020's byte gate failing - a wrong recognition, not a
# missing one.
probe_G_23() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local d=$W/inline
  rm -rf "$d"; mkdir -p "$d/cat" || return 1
  printf 'static inline int helper(void) { return 3 + 4; }\n' > "$d/h.h"
  printf '#include "h.h"\nint printf(const char *, ...);\nint main(void) { printf("librarian %%d\\n", helper()); return 0; }\n' > "$d/u.c"
  local common=(--derive own-parse --policy published --per-unit --root "$d"
                --catalogue "$d/cat")
  local key=() s
  for s in "${SYSC[@]}"; do
    [ "$s" = "-isystem" ] && continue
    key+=(--key-isystem "$s")
  done
  "$L" build-c "${common[@]}" "${key[@]}" "$d/u.c" -- "$(toolchain_cc)" "${SYSC[@]}" \
    > "$d/first.txt" 2>&1 || { printf 'the first build refused: %s' \
      "$(first_line "$(tail -1 "$d/first.txt")")"; return 1; }
  # ONLY THE BODY MOVES. The declaration, the file's name and every byte of
  # the unit stay exactly as they were.
  printf 'static inline int helper(void) { return 3 + 5; }\n' > "$d/h.h"
  "$L" build-c "${common[@]}" "${key[@]}" "$d/u.c" -- "$(toolchain_cc)" "${SYSC[@]}" \
    > "$d/second.txt" 2>&1 || { printf 'the second build refused: %s' \
      "$(first_line "$(tail -1 "$d/second.txt")")"; return 1; }
  if grep -qiE 'recognis|recogniz|held|shelf' "$d/second.txt"; then
    printf 'the body changed and the unit was recognised anyway'
    return 1
  fi
  printf 'a changed static inline body moved the key'
  return 0
}

# ------------------------------------------------------------------ §5 the principles
#
# Principle 9: the derivation has to cost less than the work it avoids, and
# `librarian measure` is the command that answers it with a verdict rather
# than with a feeling.
probe_G_24() {
  local tree=$REF/libuv
  [ -d "$tree" ] || { printf 'no libuv in %s' "$REF"; return 1; }
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local unit=$tree/src/unix/fs.c
  [ -f "$unit" ] || { printf 'no %s' "${unit#"$REF"/}"; return 1; }
  local d=$W/p9
  rm -rf "$d"; mkdir -p "$d" || return 1
  local key=() t
  for t in "${SYSC[@]}"; do
    [ "$t" = "-isystem" ] && continue
    key+=(--key-isystem "$t")
  done
  "$L" build-c --derive own-parse --policy deferred --per-unit \
    --root "$tree" --catalogue "$d/cat" "${key[@]}" "$unit" \
    -- "$(toolchain_cc)" "${SYSC[@]}" -I "$tree/include" -I "$tree/src" \
    -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE \
    > "$d/log.txt" 2>&1 || {
      printf 'the build refused: %s' "$(first_line "$(tail -1 "$d/log.txt")")"; return 1; }
  local line wall deferred share
  line=$(grep -m1 '^time' "$d/log.txt")
  wall=$(printf '%s' "$line" | cut -f2)
  deferred=$(printf '%s' "$line" | cut -f3)
  [ -n "${wall:-}" ] && [ "${wall:-0}" -gt 0 ] || {
    printf 'the build printed no time line'; return 1; }
  # Tenths of a percent, so the comparison is integer arithmetic.
  share=$((deferred * 1000 / wall))
  # The bar: 74.8% of a compile (VERDICT-6).
  local bar=748 wired
  wired=$("$L" --help 2>/dev/null | grep -c 'Default ast-json')
  if [ "$share" -lt "$bar" ] && [ "$wired" -eq 0 ]; then
    printf 'the wired derivation is %s.%s%% of a compile, under the 74.8%% bar' \
      "$((share / 10))" "$((share % 10))"
    return 0
  fi
  printf 'own-parse derivation is %s.%s%% of a compile (bar 74.8%%)%s' \
    "$((share / 10))" "$((share % 10))" \
    "$([ "$wired" -eq 0 ] || printf ', and build still derives with ast-json by default')"
  return 1
}

# Principles 1 and 2: a compiler is a target description plus a cost model,
# and `librarian assess` measures the machine while nothing consumes it. The
# probe asks the product's own surface, because a cost model nothing can be
# asked for is a cost model that is not there.
probe_G_25() {
  "$L" assess --catalogue "$W/cat12" > "$W/assess.txt" 2>&1 \
    || { printf 'assess itself refused'; return 1; }
  # AND THE EXIT STATUS, because `the command is not unknown` is not `the
  # command answered`: this row, G-26 and G-55 all closed on any output that
  # did not say `usage`, so a command that existed and failed would have shut
  # three rows of this page.
  local out st
  out=$("$L" cost "$HERE/collection/calculator/calc.c" 2>&1); st=$?
  case $out in
    *"unknown command"*|*"not a command"*|*usage*|*Usage*)
      printf 'the machine is measured and no command asks what work will cost'
      return 1 ;;
  esac
  [ "$st" -eq 0 ] \
    || { printf 'a cost command exists and exited %s: %s' "$st" "$(first_line "$out")"; return 1; }
  printf 'a cost is predicted: %s' "$(first_line "$out")"
  return 0
}

# Principle 5: scheduling by real cost. src/schedule.rs is in the tree and
# nothing exposes it, which is the same shape as the cost model above.
probe_G_26() {
  local out st
  out=$("$L" schedule --jobs auto 2>&1); st=$?
  case $out in
    *"unknown command"*|*"not a command"*|*usage*|*Usage*)
      printf 'no command plans an order against cores and memory'
      return 1 ;;
  esac
  [ "$st" -eq 0 ] \
    || { printf 'a schedule command exists and exited %s: %s' "$st" "$(first_line "$out")"; return 1; }
  printf 'a plan is produced: %s' "$(first_line "$out")"
  return 0
}

# Principle 8: degrade, never fail closed. A cold catalogue, a machine nothing
# has measured, and no route off this host - the proxy variables are this
# probe's own child environment and nothing on the machine is touched.
probe_G_27() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local d=$W/cold
  rm -rf "$d"; mkdir -p "$d" || return 1
  printf 'int printf(const char *, ...);\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > "$d/c.c"
  local key=() t
  for t in "${SYSC[@]}"; do
    [ "$t" = "-isystem" ] && continue
    key+=(--key-isystem "$t")
  done
  if env http_proxy=http://127.0.0.1:9 https_proxy=http://127.0.0.1:9 no_proxy= \
         HOME="$d" \
         "$L" build-c --derive own-parse --policy published --per-unit \
           --root "$d" --catalogue "$d/cat" "${key[@]}" "$d/c.c" \
           -- "$(toolchain_cc)" "${SYSC[@]}" > "$d/log.txt" 2>&1 \
     && grep -q '^unit' "$d/log.txt"; then
    printf 'a build with a cold catalogue, an unmeasured machine and no route off the host completed'
    return 0
  fi
  printf '%s' "$(first_line "$(tail -1 "$d/log.txt")")"
  return 1
}

# Compiler state that outlives the process. --share-headers keeps every
# include this compiler preprocesses and replays it for the next unit IN THE
# SAME PROCESS; a second process starts from nothing. The probe asks whether
# anything the first one wrote is read by the second.
probe_G_28() {
  local d=$W/state
  rm -rf "$d"; mkdir -p "$d/obj" "$d/rows" || return 1
  printf 'int printf(const char *, ...);\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > "$d/a.c"
  local before after
  "$L" cc-batch --obj "$d/obj" --rows "$d/rows" --share-headers \
    --flags "${SYSC[@]}" --sources "$d/a.c" > "$d/one.txt" 2>&1 \
    || { printf 'the first batch refused'; return 1; }
  before=$(find "$d/rows" -type f 2>/dev/null | wc -l | tr -d ' ')
  "$L" cc-batch --obj "$d/obj" --rows "$d/rows" --share-headers \
    --flags "${SYSC[@]}" --sources "$d/a.c" > "$d/two.txt" 2>&1 \
    || { printf 'the second batch refused'; return 1; }
  if grep -qiE 'replay|reused|from the shelf|recognis' "$d/two.txt"; then
    printf 'the second process reused what the first parsed'
    return 0
  fi
  printf 'the second process parsed again; %s row file(s) between them' "$before"
  return 1
}

# Vectorisation. A loop over two arrays is the shape every vectoriser is
# measured on, and the question is whether anything in the emitted assembly
# is a vector instruction.
probe_G_29() {
  cat > v.c <<'C'
void add(int *a, const int *b, int n) {
    for (int i = 0; i < n; i++) a[i] += b[i];
}
C
  "$L" cc -S -O2 v.c -o v.s >/dev/null 2>&1 || { printf 'cc -S -O2 refused the loop'; return 1; }
  # A PACKED OPERATION, NOT AN SSE REGISTER. `%xmm` was in this pattern, and
  # scalar double arithmetic lives in %xmm: the day floating point lands
  # (G-19) this row would have gone green with nothing vectorised at all.
  if grep -qE '%ymm|%zmm|padd|psub|pmul|addps|addpd|mulps|mulpd|movdqa|movdqu|movaps|movups' v.s; then
    printf 'the loop emitted a vector instruction'; return 0
  fi
  printf 'scalar only, %s lines of assembly, %s xmm reference(s) and no packed operation' \
    "$(wc -l < v.s | tr -d ' ')" "$(grep -c '%xmm' v.s)"
  return 1
}

# ================================================================ the sweep
#
# G-30 onwards: the rows the sweep of 2026-11-28 added, when this page was
# asked for EVERY gap rather than the twenty-nine it had.
#
# THESE DO NOT GO THROUGH `emits`. That helper calls `librarian emit`, which
# passes no include path at all - that is G-15 - so every one of these rows
# would come back with G-15's error instead of its own answer. The C and C++
# rows below go through `cc` and `cxx` with the toolchain's own include path,
# which is what a real build hands a compiler.
#
# AND THE ONES THAT ASK ABOUT A WRONG ANSWER RUN THE CONTROL COMPILER ON THE
# SAME PROGRAM. Comparing our output against what I expected would make the
# probe an opinion; comparing it against gcc's or g++'s output on the same
# source makes it a measurement, and a refusal by the control is reported as
# the control's refusal rather than as our gap.
c_runs() { # program on stdin, compiled by us and RUN
  local out got
  cat > one.c
  rm -f one.out
  if ! out=$("$L" cc "${SYSC[@]}" one.c -o one.out 2>&1 >/dev/null); then
    printf '%s' "$(first_line "$out")"; return 1
  fi
  got=$(./one.out 2>&1)
  [ "$got" = "$WANT" ] && return 0
  printf 'ran and said "%s"' "$(printf '%s' "$got" | tr '\n' '|' | cut -c1-24)"
  return 1
}

cxx_runs() { # program on stdin, compiled by us and RUN
  local out got
  cat > one.cpp
  rm -f onecxx.out
  if ! out=$("$L" cxx "${SYSCXX[@]}" one.cpp -o onecxx.out 2>&1 >/dev/null); then
    printf '%s' "$(first_line "$out")"; return 1
  fi
  got=$(./onecxx.out 2>&1)
  [ "$got" = "$WANT" ] && return 0
  printf 'ran and said "%s"' "$(printf '%s' "$got" | tr '\n' '|' | cut -c1-24)"
  return 1
}

cxx_agrees() { # program on stdin, run through BOTH compilers and compared
  local out ours ctrl
  cat > two.cpp
  rm -f two.out ctrl.out
  g++ -o ctrl.out two.cpp >/dev/null 2>&1 \
    || { printf 'the control compiler refused this program'; return 1; }
  ctrl=$(./ctrl.out 2>&1)
  if ! out=$("$L" cxx "${SYSCXX[@]}" two.cpp -o two.out 2>&1 >/dev/null); then
    printf 'refused: %s' "$(first_line "$out")"; return 1
  fi
  ours=$(./two.out 2>&1)
  [ "$ours" = "$ctrl" ] && return 0
  printf 'ours said "%s" where the control said "%s"' \
    "$(printf '%s' "$ours" | tr '\n' ' ' | cut -c1-22)" \
    "$(printf '%s' "$ctrl" | tr '\n' ' ' | cut -c1-22)"
  return 1
}

# Four C constructs, named one at a time, because "C is not finished" would go
# green the day three of the four were fixed.
probe_G_30() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local bad="" why
  why=$(c_runs <<'C'
#include <stdio.h>
struct B { unsigned a : 3; unsigned b : 5; };
int main(void) { struct B b; b.a = 3; b.b = 4; printf("librarian %d\n", b.a + b.b); return 0; }
C
) || bad="$bad bit-field: ${why};"
  why=$(c_runs <<'C'
#include <stdio.h>
#define T(x) _Generic((x), int: 7, default: 0)
int main(void) { printf("librarian %d\n", T(1)); return 0; }
C
) || bad="$bad _Generic: ${why};"
  why=$(c_runs <<'C'
#include <stdio.h>
int main(void) { _Alignas(16) int n = 7; printf("librarian %d\n", n); return 0; }
C
) || bad="$bad _Alignas: ${why};"
  why=$(c_runs <<'C'
#include <stdio.h>
#include <complex.h>
int main(void) { double complex z = 3.0 + 4.0 * I; printf("librarian %d\n", (int)(creal(z) + cimag(z))); return 0; }
C
) || bad="$bad _Complex: ${why};"
  [ -z "$bad" ] && { printf 'all four C constructs compiled and ran'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

probe_G_31() {
  [ "${#SYSCXX[@]}" -gt 0 ] || { printf 'no C++ include path on this host'; return 1; }
  local bad="" why
  why=$(cxx_runs <<'CXX'
extern "C" int printf(const char *, ...);
int main() { auto f = [](int a) { return a; }; printf("librarian %d\n", f(7)); return 0; }
CXX
) || bad="$bad lambda: ${why};"
  why=$(cxx_runs <<'CXX'
extern "C" int printf(const char *, ...);
int main() { int *p = nullptr; printf("librarian %d\n", p == nullptr ? 7 : 0); return 0; }
CXX
) || bad="$bad nullptr: ${why};"
  why=$(cxx_runs <<'CXX'
extern "C" int printf(const char *, ...);
struct A { int a; }; struct B { int b; }; struct C : A, B {};
int main() { C c; c.a = 3; c.b = 4; printf("librarian %d\n", c.a + c.b); return 0; }
CXX
) || bad="$bad multiple inheritance: ${why};"
  why=$(cxx_runs <<'CXX'
extern "C" int printf(const char *, ...);
struct S { int a, b; };
int main() { S s{3, 4}; printf("librarian %d\n", s.a + s.b); return 0; }
CXX
) || bad="$bad brace init: ${why};"
  [ -z "$bad" ] && { printf 'all four C++ constructs compiled and ran'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

# A C# program emitted and RUN, KEEPING STDERR. `emits` drops it, and these
# two rows are about programs whose answer is an exception - so through that
# helper both of them reported `ran and said ""`, which is a true sentence that
# says nothing.
cs_runs() { # program on stdin
  local out got
  cat > s.cs
  rm -f s.dll
  if ! out=$("$L" emit 'c#' s.cs -o s.dll 2>&1 >/dev/null); then
    printf '%s' "$(first_line "$out")"; return 1
  fi
  [ -f g.runtimeconfig.json ] && cp -f g.runtimeconfig.json s.runtimeconfig.json
  got=$(dotnet s.dll 2>&1)
  [ "$got" = "$WANT" ] && return 0
  printf '%s' "$(printf '%s' "$got" | tr '\n' ' ' | sed 's/Unhandled exception\. //' | cut -c1-54)"
  return 1
}

probe_G_32() {
  local bad="" why
  why=$(cs_runs <<'CS'
using System;
interface I { int V(); }
class C : I { public int V() { return 7; } }
class G { static void Main() { I i = new C(); Console.WriteLine("librarian " + i.V()); } }
CS
) || bad="$bad interface: ${why:-refused};"
  why=$(cs_runs <<'CS'
using System;
class Box<T> { public T V; }
class G { static void Main() { var b = new Box<int>(); b.V = 7; Console.WriteLine("librarian " + b.V); } }
CS
) || bad="$bad generic: ${why:-refused};"
  why=$(cs_runs <<'CS'
using System;
class G { static void Main() { int[] xs = { 3, 4 }; int s = 0; foreach (var x in xs) s += x; Console.WriteLine("librarian " + s); } }
CS
) || bad="$bad array initialiser: ${why:-refused};"
  why=$(cs_runs <<'CS'
using System;
using System.Linq;
class G { static void Main() { int[] xs = new int[2]; xs[0] = 3; xs[1] = 4; Console.WriteLine("librarian " + xs.Sum()); } }
CS
) || bad="$bad linq: ${why:-refused};"
  why=$(cs_runs <<'CS'
using System;
using System.Threading.Tasks;
class G { static async Task Main() { await Task.Yield(); Console.WriteLine("librarian " + (3 + 4)); } }
CS
) || bad="$bad async: ${why:-refused};"
  [ -z "$bad" ] && { printf 'all five C# constructs emitted and ran'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

# ONE TARGET. The refusal is the right behaviour - emitting x86 for a command
# line that asked for aarch64 would be an object that links and crashes - and
# it is still a gap, because aarch64 is what the devices this is for run.
probe_G_33() {
  printf 'int f(void) { return 3 + 4; }\n' > arch.c
  local out
  if out=$("$L" cc -S --target=aarch64-linux-gnu arch.c -o arch.s 2>&1 >/dev/null); then
    printf 'aarch64 assembly was emitted'; return 0
  fi
  printf '%s' "$(first_line "$out")"
  return 1
}

# HOW MUCH CODE, against the control compiler on the same real unit. No
# threshold: the bar is that we emit no more than the control does with no
# optimisation flag, which is the comparison that cannot be argued with.
probe_G_34() {
  local tree=$REF/libuv unit
  unit=$tree/src/unix/fs.c
  [ -f "$unit" ] || { printf 'no libuv fs.c in %s' "$REF"; return 1; }
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local flags=(-I "$tree/include" -I "$tree/src" -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64
               -D_LARGEFILE_SOURCE)
  "$L" cc -S -o ours.s "${SYSC[@]}" "${flags[@]}" "$unit" >/dev/null 2>&1 \
    || { printf 'our compiler refused fs.c'; return 1; }
  cc -S -o ctrl.s "${flags[@]}" "$unit" >/dev/null 2>&1 \
    || { printf 'the control compiler refused fs.c'; return 1; }
  # AND IT HAS TO ASSEMBLE. A line count alone would close this row for
  # assembly the assembler refuses, which is a shorter file and not a better
  # compiler.
  local a b err
  a=$(wc -l < ours.s | tr -d ' '); b=$(wc -l < ctrl.s | tr -d ' ')
  if ! err=$(as -o ours.o ours.s 2>&1); then
    printf '%s lines against the control %s, and the assembler refused ours: %s' \
      "$a" "$b" "$(first_line "$err")"
    return 1
  fi
  [ "$a" -le "$b" ] \
    && { printf 'we emit %s lines where the control emits %s, and it assembles' "$a" "$b"; return 0; }
  printf 'we emit %s lines of assembly where the control emits %s, %s.%sx, and it assembles' \
    "$a" "$b" "$((a * 10 / b / 10))" "$((a * 10 / b % 10))"
  return 1
}

# GATE 3'S SECOND AXIS. The gate says measure the cost of compiling AND the
# speed of the result; the second half was "satisfied by construction" while
# nothing here generated code, and this tree generates code now.
#
# TWO LESSONS ARE BUILT INTO THIS ROW AND BOTH WERE PAID FOR HERE.
#
# BIG ENOUGH TO RESOLVE. The first version ran for 65 ms and reported `1.0x,
# 68 ms against 65 ms` - a three-millisecond difference on a loaded machine,
# which is 025's resolution floor arriving inside a gate.
#
# AND A MARGIN, because even at a second the figure moved: the same pair
# measured 1009 against 1075 ms in one run and 1166 against 807 in the next,
# which is a verdict that flips while nothing changes. A gate that flips
# manufactures both a false pass and a false failure, so the bar is 10% rather
# than a bare comparison, and it is stated here rather than tuned until the
# answer was the one wanted.
#
# TWO SHAPES, because one loop is one loop: arithmetic in registers, and then
# calls through memory, which is where having no register allocator should
# show and does.
best_ms() { # best_ms <program> - best of three, in milliseconds
  local b=99999999 i s e
  for i in 1 2 3; do
    s=$(date +%s%N); "$1" >/dev/null 2>&1; e=$(( ($(date +%s%N) - s) / 1000000 ))
    [ "$e" -lt "$b" ] && b=$e
  done
  printf '%s' "$b"
}

probe_G_35() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  cat > bench1.c <<'C'
#include <stdio.h>
int main(void) {
    long t = 0;
    for (int r = 0; r < 2000; r++) {
        for (int i = 0; i < 100000; i++) { t += (long)i * 3 + (i % 7); }
    }
    printf("%ld\n", t);
    return 0;
}
C
  cat > bench2.c <<'C'
#include <stdio.h>
static int step(int a, int b) { return a * 3 + b; }
int main(void) {
    static int m[4096];
    long t = 0;
    for (int r = 0; r < 4000; r++) {
        for (int i = 0; i < 4096; i++) { m[i] = step(i, r); }
        for (int i = 0; i < 4096; i++) { t += m[i]; }
    }
    printf("%ld\n", t);
    return 0;
}
C
  local bad="" said="" which o c o2
  for which in bench1 bench2; do
    "$L" cc "${SYSC[@]}" "$which.c" -o "$which-ours.out" >/dev/null 2>&1 \
      || { printf 'our compiler refused %s' "$which.c"; return 1; }
    cc -O0 "$which.c" -o "$which-ctrl.out" >/dev/null 2>&1 \
      || { printf 'the control compiler refused %s' "$which.c"; return 1; }
    cc -O2 "$which.c" -o "$which-opt.out" >/dev/null 2>&1
    [ "$("./$which-ours.out")" = "$("./$which-ctrl.out")" ] \
      || { printf '%s: the two programs do not agree on the answer' "$which"; return 1; }
    o=$(best_ms "./$which-ours.out")
    c=$(best_ms "./$which-ctrl.out")
    o2=$(best_ms "./$which-opt.out")
    [ "$c" -gt 0 ] || { printf '%s ran too fast to time here' "$which"; return 1; }
    said="$said $which $((o * 10 / c / 10)).$((o * 10 / c % 10))x same level,\
 $((o * 10 / o2 / 10)).$((o * 10 / o2 % 10))x its -O2;"
    [ $((o * 100 / c)) -gt 110 ] && bad="$bad $which;"
  done
  [ -z "$bad" ] && { printf 'no slower than the control at the same level:%s' "$said"; return 0; }
  printf 'slower than the control at the same level:%s' "$said"
  return 1
}

probe_G_36() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  printf '#include <stdio.h>\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > dbg.c
  "$L" cc -c -g "${SYSC[@]}" dbg.c -o dbg.o >/dev/null 2>&1 \
    || { printf 'cc -c -g refused the program'; return 1; }
  local ours ctrl info
  ours=$(readelf -S dbg.o 2>/dev/null | grep -c '\.debug')
  cc -c -g dbg.c -o dbgctrl.o >/dev/null 2>&1
  ctrl=$(readelf -S dbgctrl.o 2>/dev/null | grep -c '\.debug')
  # THE BYTES, NOT THE NAMES. A count of sections closes on an EMPTY
  # .debug_info, which is a section header and no line table - nothing a
  # debugger can use.
  info=$(readelf -S -W dbg.o 2>/dev/null | awk '$2 == ".debug_info" { print strtonum("0x" $6) }')
  [ -n "${info:-}" ] && [ "${info:-0}" -gt 0 ] \
    && { printf 'the object carries %s bytes of .debug_info' "$info"; return 0; }
  # `printf` with a format beginning `-g` reads it as an option, which is how
  # this row first answered `invalid option` instead of answering the question.
  printf '%s' "-g accepted: $ours debug section(s), ${info:-0} bytes of .debug_info, against the control's $ctrl section(s)"
  return 1
}

probe_G_37() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  cat > warn.c <<'C'
int main(void) {
    int unused;
    int x = 1;
    if (x = 2) { return 1; }
    return 0;
}
C
  "$L" cc -Wall -Wextra -fsyntax-only "${SYSC[@]}" warn.c > ourswarn.txt 2>&1
  cc -Wall -Wextra -fsyntax-only warn.c > ctrlwarn.txt 2>&1
  local ours ctrl
  ours=$(grep -c 'warning:' ourswarn.txt)
  ctrl=$(grep -c 'warning:' ctrlwarn.txt)
  [ "$ours" -gt 0 ] && { printf 'we warn: %s' "$(grep -m1 'warning:' ourswarn.txt | cut -c1-60)"; return 0; }
  printf 'no warning from -Wall -Wextra where the control gives %s' "$ctrl"
  return 1
}

probe_G_38() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  # THE PROGRAM HAS TO BREAK THE RULE THE SANITIZER IS FOR, and the control
  # is what proves it does: this row used to compile a program that wrote
  # b[0] of an eight-byte buffer - nothing to catch - and then counted symbols
  # in the object. Nine bytes into eight is a stack-buffer-overflow the
  # control reports at run time, so a silent run is OURS and not the program
  # being safe. MEASURED 2026-11-29: the flag is accepted, the program LINKS,
  # and the overflow runs silently - which is worse than an ignored flag.
  cat > hard.c <<'C'
#include <stdio.h>
int main(void) {
    char b[8];
    for (int i = 0; i < 9; i++) { b[i] = (char)i; }
    printf("librarian %d\n", b[7]);
    return 0;
}
C
  local bad="" ours ctrl ctrlsays ourssays
  cc -fsanitize=address hard.c -o asanctrl.out >/dev/null 2>&1
  ctrlsays=0
  [ -x asanctrl.out ] \
    && ctrlsays=$(./asanctrl.out 2>&1 | grep -c -i 'addresssanitizer\|stack-buffer-overflow')
  if "$L" cc -fsanitize=address "${SYSC[@]}" hard.c -o asanours.out >/dev/null 2>&1; then
    ourssays=$(./asanours.out 2>&1 | grep -c -i 'addresssanitizer\|stack-buffer-overflow')
    [ "$ourssays" -gt 0 ] \
      || bad="$bad -fsanitize=address: accepted, linked, and the overflow ran silently where the control reports it in $ctrlsays line(s);"
  else
    bad="$bad -fsanitize=address: the link refused it;"
  fi
  if "$L" cc -c -fstack-protector-all "${SYSC[@]}" hard.c -o hard.o >/dev/null 2>&1; then
    ours=$(nm hard.o 2>/dev/null | grep -cE '__stack_chk')
    cc -c -fstack-protector-all hard.c -o hardctrl.o >/dev/null 2>&1
    ctrl=$(nm hardctrl.o 2>/dev/null | grep -cE '__stack_chk')
    [ "$ours" -gt 0 ] \
      || bad="$bad -fstack-protector-all: accepted, $ours guard symbols against the control's $ctrl;"
  else
    bad="$bad -fstack-protector-all: refused;"
  fi
  [ -z "$bad" ] && { printf 'the sanitizer caught the overflow and the guard is in the object'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

probe_G_39() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  cat > three.c <<'C'
int main(void) {
    int a = missing_one;
    int b = missing_two;
    int c = missing_three;
    return a + b + c;
}
C
  "$L" cc -fsyntax-only "${SYSC[@]}" three.c > three.txt 2>&1
  local n
  n=$(grep -c 'has not been declared\|^error' three.txt)
  [ "$n" -ge 3 ] && { printf 'all three errors reported in one run'; return 0; }
  printf 'three independent errors and %s message(s): %s' \
    "$n" "$(first_line "$(head -1 three.txt)")"
  return 1
}

# WHOSE PROGRAM MAKES THE OBJECT. Pointing --assembler at a path with nothing
# at it answers the question without caring which host this runs on: if the
# step were ours, a missing external assembler could not stop it.
probe_G_40() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  printf '#include <stdio.h>\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > asm.c
  local out
  if out=$("$L" cc -c --assembler /nowhere/no-assembler-here "${SYSC[@]}" asm.c -o asm.o 2>&1 >/dev/null); then
    printf 'an object was produced with no external assembler'; return 0
  fi
  printf 'no external assembler, no object: %s' "$(first_line "$out")"
  return 1
}

probe_G_41() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  printf '#include <stdio.h>\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > dyn.c
  local bad="" out so
  for flag in -shared -pie -lm; do
    out=$("$L" cc "${SYSC[@]}" "$flag" dyn.c -o dyn.out 2>&1 >/dev/null) \
      || bad="$bad $flag: $(first_line "$out");"
  done
  so=/usr/lib/x86_64-linux-gnu/libm.so
  if [ -e "$so" ]; then
    out=$("$L" cc "${SYSC[@]}" dyn.c "$so" -o dyn.out 2>&1 >/dev/null) \
      || bad="$bad a .so as an input: $(first_line "$out");"
  fi
  [ -z "$bad" ] && { printf 'a shared object, a position-independent executable and -lm all linked'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

# OUR OWN REGISTER IS THE WITNESS FOR THESE TWO, and that is said out loud:
# neither question can be asked by running a command on this host, because
# this host cannot produce the object a PE link would take (G-40) and has no
# Apple target at all. `librarian stages` prints what crate::linker declares,
# so the probe fails while the declaration still names the gap - which is the
# same shape as G-25 and G-26.
probe_G_42() {
  local out
  out=$("$L" stages 2>&1) || { printf 'stages itself refused'; return 1; }
  if printf '%s' "$out" | grep -qi 'import directory'; then
    printf 'the system protocol still names an import directory as missing'
    return 1
  fi
  printf 'no protocol row names an import directory any more'
  return 0
}

probe_G_43() {
  local out
  out=$("$L" stages 2>&1) || { printf 'stages itself refused'; return 1; }
  if printf '%s' "$out" | grep -qiE 'mach-o|macho|darwin'; then
    printf 'a protocol names a Mach-O'
    return 0
  fi
  printf 'no protocol in the chain ends in a Mach-O, so no Apple target exists'
  return 1
}

probe_G_44() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  printf '#include <stdio.h>\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > dep.c
  local out
  if out=$("$L" cc -MM "${SYSC[@]}" dep.c 2>&1 >/dev/null); then
    printf 'a dependency list was produced'; return 0
  fi
  printf '%s' "$(first_line "$out")"
  return 1
}

# THE CONTAINERS, ASKED OF THEIR REAL READERS. javap for the class file, and
# the version it reports is pinned by the one attribute we do not write.
probe_G_45() {
  cat > G.java <<'J'
public class G {
    public static void main(String[] args) {
        System.out.println("librarian " + (3 + 4));
    }
}
J
  local err
  err=$("$L" emit java G.java -o G.class 2>&1 >/dev/null) \
    || { printf 'emit java refused: %s' "$(first_line "$err")"; return 1; }
  command -v javap >/dev/null 2>&1 || { printf 'no javap on this host'; return 1; }
  local major attrs got
  major=$(javap -v -p G.class 2>/dev/null | sed -n 's/^  major version: //p')
  attrs=$(javap -v -p G.class 2>/dev/null \
          | grep -oE '(LineNumberTable|StackMapTable|LocalVariableTable|SourceFile)' \
          | sort -u | tr '\n' ' ')
  # AND IT HAS TO RUN. A version number read out of a container says nothing
  # about whether a JVM will load it, and this row would have closed on a
  # version 50 class file the verifier refuses.
  got=$(java -cp . G 2>&1)
  [ "$got" = "$WANT" ] \
    || { printf 'the class file ran and said "%s"' \
           "$(printf '%s' "$got" | tr '\n' ' ' | cut -c1-40)"; return 1; }
  if [ "${major:-0}" -ge 50 ] 2>/dev/null; then
    printf 'the class file is version %s and runs, attributes: %s' "$major" "$attrs"
    return 0
  fi
  printf 'runs, version %s, pinned by the missing StackMapTable; attributes: %s' \
    "${major:-unknown}" "${attrs:-none}"
  return 1
}

probe_G_46() {
  cat > r.ets <<'ETS'
class R {
    v: number = 7;
}
const r = new R();
print("librarian " + r.v);
ETS
  local err
  if err=$("$L" emit arkts r.ets -o r.abc 2>&1 >/dev/null); then
    printf 'a record with a field was written into the container'; return 0
  fi
  # AND WHOSE CAUSE IT IS, measured the same way `over` measures it: the
  # container is never reached, so this row has been reporting G-09.
  printf 'a record with a field: %s%s' "$(first_line "$err")" \
    "$(blame record arkts "$(first_line "$err")")"
  return 1
}

probe_G_47() {
  printf 'print("librarian " + str(3 + 4))\n' > v.py
  local out
  if out=$("$L" emit python v.py -o v.pyc --python 3.10 2>&1 >/dev/null); then
    printf 'another CPython version can be asked for'; return 0
  fi
  printf 'no version can be asked for: %s' "$(first_line "$out")"
  return 1
}

# WHAT A GO BUILD EATS is Go's own object format, and `go tool compile` writes
# an ar archive holding `__.PKGDEF` and `_go_.o`. Our route produces an
# executable, which is a different thing however well it runs.
probe_G_48() {
  cat > g.go <<'GO'
package main

func main() { print("librarian ", 3+4, "\n") }
GO
  local err
  err=$("$L" emit go g.go -o g.a 2>&1 >/dev/null) \
    || { printf 'emit go refused: %s' "$(first_line "$err")"; return 1; }
  if ar t g.a 2>/dev/null | grep -q '__.PKGDEF'; then
    printf 'the artifact is the archive a Go build would read'; return 0
  fi
  printf 'the artifact is %s, not the archive a go build eats' \
    "$(file -b g.a 2>/dev/null | cut -c1-44)"
  return 1
}

# FIVE ROWS THAT ARE NOT REFUSALS. Each one compiles, runs, and answers
# differently from the control compiler on the same source.
probe_G_49() {
  [ "${#SYSCXX[@]}" -gt 0 ] || { printf 'no C++ include path on this host'; return 1; }
  cxx_agrees <<'CXX'
extern "C" int printf(const char *, ...);
struct B { int a = 3; int b = 4; };
int main() { B x; printf("%d\n", x.a + x.b); return 0; }
CXX
}

probe_G_50() {
  [ "${#SYSCXX[@]}" -gt 0 ] || { printf 'no C++ include path on this host'; return 1; }
  cxx_agrees <<'CXX'
extern "C" int printf(const char *, ...);
struct S { int n; S(int x) : n(x) {} ~S() { printf("~%d\n", n); } };
int main() { S a(1); S b(2); return 0; }
CXX
}

probe_G_51() {
  [ "${#SYSCXX[@]}" -gt 0 ] || { printf 'no C++ include path on this host'; return 1; }
  cxx_agrees <<'CXX'
extern "C" int printf(const char *, ...);
struct S { int &r; S(int &x) : r(x) {} };
int main() { int n = 7; S s(n); printf("%d\n", s.r); return 0; }
CXX
}

probe_G_52() {
  [ "${#SYSCXX[@]}" -gt 0 ] || { printf 'no C++ include path on this host'; return 1; }
  cxx_agrees <<'CXX'
extern "C" int printf(const char *, ...);
struct S { int a; S() { a = 7; } };
S g;
int main() { printf("%d\n", g.a); return 0; }
CXX
}

probe_G_53() {
  local bad="" why
  why=$(cs_runs <<'CS'
using System;
using System.Collections.Generic;
class G { static void Main() { var l = new List<int> { 3, 4 }; Console.WriteLine("librarian " + (l[0] + l[1])); } }
CS
) || bad="$bad List<int> initialiser: ${why:-refused};"
  why=$(cs_runs <<'CS'
using System;
struct P { public int A; public int B; }
class G { static void Main() { P p; p.A = 3; p.B = 4; Console.WriteLine("librarian " + (p.A + p.B)); } }
CS
) || bad="$bad a struct value: ${why:-refused};"
  [ -z "$bad" ] && { printf 'both programs ran and printed the answer'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

# NOBODY ELSE'S TESTS. Every case this project counts is one we wrote, and the
# register of suites is where that would show up the day it stopped being true.
probe_G_54() {
  local rows
  rows=$("$L" harnesses --tsv 2>&1) || { printf 'the suite register printed nothing'; return 1; }
  if printf '%s' "$rows" | grep -qiE 'torture|csmith|conformance|acid|sqlite tcl|gcc test'; then
    printf 'a suite from outside this tree is in the register'
    return 0
  fi
  printf 'all %s suites in the register are ours; no outside suite is run' \
    "$(printf '%s' "$rows" | wc -l | tr -d ' ')"
  return 1
}

probe_G_55() {
  local out st
  out=$("$L" query "$HERE/collection/calculator/calc.c" --at 1:1 2>&1); st=$?
  case $out in
    *"unknown command"*|*"not a command"*|*usage*|*Usage*|*librarian\ build*)
      printf 'no command answers a question about one position in one file'
      return 1 ;;
  esac
  [ "$st" -eq 0 ] \
    || { printf 'a query command exists and exited %s: %s' "$st" "$(first_line "$out")"; return 1; }
  printf 'a query is answered: %s' "$(first_line "$out")"
  return 0
}

# ================================================= THE AUDIT OF 2026-11-29
#
# The fifty-five rows above were this page when it was asked whether the
# TESTS had missed anything. They had, and the five rows below are what the
# missing questions answered. Four of them are subjects no row covered at all;
# the first is a defect found the moment the method that found G-49 to G-53
# was pointed at the language it had never been pointed at.
#
# THERE WAS NO c_agrees. `cxx_agrees` had existed since the sweep and found
# five C++ and C# constructs that compile, run and answer wrongly. C - the
# front end furthest along, with 32 constructs compiling - had never been run
# past the control at all: every C probe judged our answer against `librarian
# 7`, which is our own expectation written down twice. Twenty constructs went
# through this helper when it was written and nineteen agreed.
c_agrees() { # program on stdin, run through BOTH compilers and compared
  local out ours ctrl
  cat > d.c
  rm -f d.out dctrl.out
  cc -o dctrl.out d.c >/dev/null 2>&1 \
    || { printf 'the control compiler refused this program'; return 1; }
  ctrl=$(./dctrl.out 2>&1)
  if ! out=$("$L" cc "${SYSC[@]}" d.c -o d.out 2>&1 >/dev/null); then
    printf 'refused: %s' "$(first_line "$out")"; return 1
  fi
  ours=$(./d.out 2>&1)
  [ "$ours" = "$ctrl" ] && return 0
  printf 'ours said "%s" where the control said "%s"' \
    "$(printf '%s' "$ours" | tr '\n' ' ' | cut -c1-30)" \
    "$(printf '%s' "$ctrl" | tr '\n' ' ' | cut -c1-30)"
  return 1
}

# NARROWED BEFORE IT WAS WRITTEN DOWN. `(3, 7)` is right, `(i, 5)` is right,
# and `(5, i)` is a stack slot nobody wrote: the comma operator does not
# yield its right operand when that operand is a VARIABLE READ. A comma in a
# `for` header is right too, so the row is about the operator in an
# expression and says so.
probe_G_56() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  c_agrees <<'C'
#include <stdio.h>
int main(void) { int i = 7; int j = (5, i); printf("%d\n", j); return 0; }
C
}

# MORE THAN ONE TRANSLATION UNIT, which is every real build. Both routes are
# asked - two sources on one command line, and two objects linked - because a
# compiler that refuses the first and accepts the second can still be driven
# by a Makefile, and one that refuses both cannot build anything with two
# files in it.
probe_G_57() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  cat > unit_a.c <<'C'
int seven(void) { return 3 + 4; }
C
  cat > unit_m.c <<'C'
int printf(const char *, ...);
int seven(void);
int main(void) { printf("librarian %d\n", seven()); return 0; }
C
  local out got why1
  if out=$("$L" cc "${SYSC[@]}" unit_m.c unit_a.c -o multi.out 2>&1 >/dev/null); then
    got=$(./multi.out 2>&1)
    [ "$got" = "$WANT" ] && { printf 'two sources on one command line linked and ran'; return 0; }
    printf 'two sources linked and the program said "%s"' "$got"; return 1
  fi
  why1=$(first_line "$out")
  "$L" cc -c "${SYSC[@]}" unit_a.c -o unit_a.o >/dev/null 2>&1 \
    || { printf 'two sources: %s; and -c refused unit_a.c' "$why1"; return 1; }
  "$L" cc -c "${SYSC[@]}" unit_m.c -o unit_m.o >/dev/null 2>&1 \
    || { printf 'two sources: %s; and -c refused unit_m.c' "$why1"; return 1; }
  if out=$("$L" cc "${SYSC[@]}" unit_m.o unit_a.o -o multi.out 2>&1 >/dev/null); then
    got=$(./multi.out 2>&1)
    [ "$got" = "$WANT" ] \
      && { printf 'two sources: %s; two objects linked and ran' "$why1"; return 1; }
    printf 'two sources: %s; two objects linked and said "%s"' "$why1" "$got"; return 1
  fi
  printf 'two sources: %s; two objects: %s' "$why1" "$(first_line "$out")"
  return 1
}

# A DEEP EXPRESSION, AND WHETHER THE PROCESS SURVIVES IT. Not whether it
# compiles: a clean refusal is a compiler doing its job and a crash is not,
# so this row closes on either a compile or a message and is open on a
# signal, a silence or a hang. MEASURED 2026-11-29: 160 nested parentheses
# compile, 180 kill the process with STATUS_STACK_OVERFLOW and no output at
# all, and nested BLOCKS do the same - so it is the recursive descent and not
# one production. The control compiles 1600 of them.
deep_survives() { # deep_survives <name> <file>
  local name=$1 f=$2 out st
  out=$(timeout 25 "$L" cc -fsyntax-only "${SYSC[@]}" "$f" 2>&1 >/dev/null); st=$?
  [ "$st" -eq 0 ] && return 0
  [ "$st" -eq 124 ] && { printf '%s: no answer in 25 seconds;' "$name"; return 1; }
  # NOT `killed by a signal`, which is what this said first: the status
  # arriving here is 253, the crossing's own report of an abnormal Windows
  # exit, and the one line of output is the Rust runtime's rather than a
  # diagnostic. So the probe quotes it instead of counting its bytes.
  [ "$st" -ge 128 ] && { printf '%s: ended abnormally, status %s, saying "%s";' "$name" "$st" \
                           "$(printf '%s' "$out" | tr -d '\n' | cut -c1-48)"; return 1; }
  case $out in
    *panicked*|*RUST_BACKTRACE*|*'overflowed its stack'*)
      printf '%s: %s;' "$name" "$(printf '%s' "$out" | tr -d '\n' | cut -c1-48)"; return 1 ;;
  esac
  [ -z "$out" ] && { printf '%s: exited %s and said nothing;' "$name" "$st"; return 1; }
  return 0
}
probe_G_58() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local n=400 i
  { printf 'int main(void) { return '
    for ((i = 0; i < n; i++)); do printf '('; done
    printf '7'
    for ((i = 0; i < n; i++)); do printf ')'; done
    printf '; }\n'; } > deep.c
  { printf 'int main(void) { int n = 0;\n'
    for ((i = 0; i < n; i++)); do printf '{\n'; done
    printf 'n = 7;\n'
    for ((i = 0; i < n; i++)); do printf '}\n'; done
    printf 'return n; }\n'; } > deepblocks.c
  local bad=""
  bad="$bad$(deep_survives "$n nested parentheses" deep.c)"
  bad="$bad$(deep_survives "$n nested blocks" deepblocks.c)"
  local ctrl=refused
  cc -fsyntax-only deep.c >/dev/null 2>&1 && ctrl=compiles
  [ -z "$bad" ] && { printf 'a deep expression is compiled or refused, not crashed into'; return 0; }
  printf '%s the control %s the same file' "$bad" "$ctrl"
  return 1
}

# WHAT A COMPILE COSTS IN MEMORY. Principle 1 is a machine description and
# principle 2 a cost model; this tree measures the machine (G-25) and has
# never once measured what its own work takes out of it. The control's peak
# is in the answer so the row is a comparison and not a complaint.
probe_G_59() {
  local tree=$REF/libuv unit=$REF/libuv/src/unix/fs.c
  [ -f "$unit" ] || { printf 'no libuv fs.c in %s' "$REF"; return 1; }
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local flags=(-I "$tree/include" -I "$tree/src" -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64
               -D_LARGEFILE_SOURCE)
  local says
  says=$("$L" cc -S -o mem.s "${SYSC[@]}" "${flags[@]}" "$unit" 2>&1 \
         | grep -ci 'resident\|peak\|rss\|memory')
  [ "${says:-0}" -gt 0 ] && { printf 'the compile reports what it cost in memory'; return 0; }
  local ctrlkb=unknown
  [ -x /usr/bin/time ] \
    && ctrlkb=$(/usr/bin/time -f '%M' cc -S -o /dev/null "${flags[@]}" "$unit" 2>&1 >/dev/null | tail -1)
  printf 'no command reports what a compile costs in memory; the control peaks at %s KiB on fs.c' \
    "$ctrlkb"
  return 1
}

# THE SAME INPUT TWICE. Nothing in this project had ever asked whether this
# compiler is deterministic, which is a gap in the test set of the same shape
# as G-08 and G-54 - and the kind that is only ever found by asking. ASKED
# FIRST ON 2026-11-29 and the answer is yes for one unit through one route,
# so the row is closed and stays here: the day it goes red it goes red here.
probe_G_60() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  printf 'int printf(const char *, ...);\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > rp.c
  "$L" cc -S "${SYSC[@]}" rp.c -o rp1.s >/dev/null 2>&1 || { printf 'cc -S refused'; return 1; }
  "$L" cc -S "${SYSC[@]}" rp.c -o rp2.s >/dev/null 2>&1 \
    || { printf 'cc -S refused the same file the second time'; return 1; }
  cmp -s rp1.s rp2.s || { printf 'two runs produced different assembly'; return 1; }
  "$L" cc -c "${SYSC[@]}" rp.c -o rp1.o >/dev/null 2>&1 \
    || { printf 'the assembly matches and cc -c refused'; return 1; }
  "$L" cc -c "${SYSC[@]}" rp.c -o rp2.o >/dev/null 2>&1 \
    || { printf 'the assembly matches and cc -c refused the second time'; return 1; }
  cmp -s rp1.o rp2.o || { printf 'the assembly matches and the two objects differ'; return 1; }
  printf 'byte-identical assembly and byte-identical objects from two runs'
  return 0
}

# ------------------------------------------------------------------ the programs
#
# One program per gap per language, every one printing `librarian 7` from
# `3 + 4` so that the RUNTIME decides whether the construct works. A gap's
# program differs from the plain one by exactly the thing the gap is about.
src_for() {
  case "$1:$2" in
  # --- THE BASELINE, and the only program here with no novelty in it: the
  # calculator shape, a name bound to the result of a read. `blame` compiles
  # it when another row is refused, so a row can say whether the refusal was
  # its own construct or the language failing at the bottom. MEASURED when it
  # went in: all ten compile and run.
  plain:c)       printf 'int printf(const char *, ...);\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' ;;
  plain:c++)     printf 'extern "C" int printf(const char *, ...);\nint main() { printf("librarian %%d\\n", 3 + 4); return 0; }\n' ;;
  plain:'c#')    printf 'using System;\nclass G {\n    static void Main() { Console.WriteLine("librarian " + (3 + 4)); }\n}\n' ;;
  plain:rust)    printf 'fn main() {\n    println!("librarian {}", 3 + 4);\n}\n' ;;
  plain:swift)   printf 'print("librarian", 3 + 4)\n' ;;
  plain:go)      printf 'package main\n\nfunc main() {\n\tprint("librarian ", 3+4)\n}\n' ;;
  plain:java)    printf 'public class G {\n    public static void main(String[] args) {\n        System.out.println("librarian " + (3 + 4));\n    }\n}\n' ;;
  plain:kotlin)  printf 'fun main() {\n    println("librarian " + (3 + 4))\n}\n' ;;
  plain:python)  printf 'print("librarian " + str(3 + 4))\n' ;;
  plain:arkts)   printf 'print("librarian " + (3 + 4));\n' ;;
  # --- THE SECOND BASELINE: the plain program plus a local bound to a
  # literal, which is the one thing G-10 found every front end here missing.
  decl:c)       printf 'int printf(const char *, ...);\nint main(void) { int n = 7; printf("librarian %%d\\n", n); return 0; }\n' ;;
  decl:c++)     printf 'extern "C" int printf(const char *, ...);\nint main() { int n = 7; printf("librarian %%d\\n", n); return 0; }\n' ;;
  decl:'c#')    printf 'using System;\nclass G {\n    static void Main() { int n = 7; Console.WriteLine("librarian " + n); }\n}\n' ;;
  decl:rust)    printf 'fn main() {\n    let n = 7;\n    println!("librarian {}", n);\n}\n' ;;
  decl:swift)   printf 'let n = 7\nprint("librarian", n)\n' ;;
  decl:go)      printf 'package main\n\nfunc main() {\n\tvar n = 7\n\tprint("librarian ", n)\n}\n' ;;
  decl:java)    printf 'public class G {\n    public static void main(String[] args) {\n        int n = 7;\n        System.out.println("librarian " + n);\n    }\n}\n' ;;
  decl:kotlin)  printf 'fun main() {\n    val n = 7\n    println("librarian " + n)\n}\n' ;;
  decl:python)  printf 'n = 7\nprint("librarian " + str(n))\n' ;;
  decl:arkts)   printf 'let n = 7;\nprint("librarian " + n);\n' ;;
  # --- a bare assignment to a name that is already bound, in the spelling each
  # language uses for a mutable binding. G-61.
  asg:c)       printf 'int printf(const char *, ...);\nint main(void) { int n = 0; n = 3 + 4; printf("librarian %%d\\n", n); return 0; }\n' ;;
  asg:c++)     printf 'extern "C" int printf(const char *, ...);\nint main() { int n = 0; n = 3 + 4; printf("librarian %%d\\n", n); return 0; }\n' ;;
  asg:'c#')    printf 'using System;\nclass G {\n    static void Main() { int n = 0; n = 3 + 4; Console.WriteLine("librarian " + n); }\n}\n' ;;
  asg:rust)    printf 'fn main() {\n    let mut n;\n    n = 3 + 4;\n    println!("librarian {}", n);\n}\n' ;;
  asg:swift)   printf 'var n = 0\nn = 3 + 4\nprint("librarian", n)\n' ;;
  asg:go)      printf 'package main\n\nfunc main() {\n\tvar n int\n\tn = 3 + 4\n\tprint("librarian ", n)\n}\n' ;;
  asg:java)    printf 'public class G {\n    public static void main(String[] args) {\n        int n = 0;\n        n = 3 + 4;\n        System.out.println("librarian " + n);\n    }\n}\n' ;;
  asg:kotlin)  printf 'fun main() {\n    var n = 0\n    n = 3 + 4\n    println("librarian " + n)\n}\n' ;;
  asg:python)  printf 'n = 0\nn = 3 + 4\nprint("librarian " + str(n))\n' ;;
  asg:arkts)   printf 'let n = 0;\nn = 3 + 4;\nprint("librarian " + n);\n' ;;
  # --- the everyday punctuation of each language: Rust's attribute sigil,
  # Swift's and Java's annotation sigil, Go's :=, Kotlin's and ArkTS's type
  # annotation, Python's line continuation.
  sigil:rust)   printf '#[allow(unused)]\nfn main() {\n    println!("librarian {}", 3 + 4);\n}\n' ;;
  sigil:swift)  printf '@discardableResult\nfunc seven() -> Int {\n    return 3 + 4\n}\nprint("librarian", seven())\n' ;;
  sigil:go)     printf 'package main\n\nfunc main() {\n\tn := 3 + 4\n\tprint("librarian ", n)\n}\n' ;;
  sigil:java)   printf '@SuppressWarnings("unused")\npublic class G {\n    public static void main(String[] args) {\n        System.out.println("librarian " + (3 + 4));\n    }\n}\n' ;;
  sigil:kotlin) printf 'fun main() {\n    val n: Int = 3 + 4\n    println("librarian " + n)\n}\n' ;;
  sigil:python) printf 'n = 3 + \\\n    4\nprint("librarian " + str(n))\n' ;;
  sigil:arkts)  printf 'let n: number = 3 + 4;\nprint("librarian " + n);\n' ;;
  # --- a declaration of its own beside main, called from main
  second:rust)   printf 'fn seven() -> i32 {\n    3 + 4\n}\nfn main() {\n    println!("librarian {}", seven());\n}\n' ;;
  second:swift)  printf 'func seven() -> Int {\n    return 3 + 4\n}\nprint("librarian", seven())\n' ;;
  second:go)     printf 'package main\n\nfunc seven() int {\n\treturn 3 + 4\n}\n\nfunc main() {\n\tprint("librarian ", seven())\n}\n' ;;
  second:java)   printf 'public class G {\n    static int seven() {\n        return 3 + 4;\n    }\n    public static void main(String[] args) {\n        System.out.println("librarian " + seven());\n    }\n}\n' ;;
  second:kotlin) printf 'fun seven(): Int {\n    return 3 + 4\n}\nfun main() {\n    println("librarian " + seven())\n}\n' ;;
  second:python) printf 'def seven():\n    return 3 + 4\nprint("librarian " + str(seven()))\n' ;;
  second:arkts)  printf 'function seven(): number {\n    return 3 + 4;\n}\nprint("librarian " + seven());\n' ;;
  # --- a type that is neither a number nor a string
  array:rust)   printf 'fn main() {\n    let xs = [3, 4];\n    println!("librarian {}", xs[0] + xs[1]);\n}\n' ;;
  array:swift)  printf 'let xs = [3, 4]\nprint("librarian", xs[0] + xs[1])\n' ;;
  array:go)     printf 'package main\n\nfunc main() {\n\txs := []int{3, 4}\n\tprint("librarian ", xs[0]+xs[1])\n}\n' ;;
  array:java)   printf 'public class G {\n    public static void main(String[] args) {\n        int[] xs = {3, 4};\n        System.out.println("librarian " + (xs[0] + xs[1]));\n    }\n}\n' ;;
  array:kotlin) printf 'fun main() {\n    val xs = intArrayOf(3, 4)\n    println("librarian " + (xs[0] + xs[1]))\n}\n' ;;
  array:python) printf 'xs = [3, 4]\nprint("librarian " + str(xs[0] + xs[1]))\n' ;;
  array:arkts)  printf 'const xs = [3, 4];\nprint("librarian " + (xs[0] + xs[1]));\n' ;;
  # --- a loop, which neither lowered form carries
  loop:c)       printf 'int printf(const char *, ...);\nint main(void) {\n    int n = 0;\n    while (n == 0) { n = 3 + 4; }\n    printf("librarian %%d\\n", n);\n    return 0;\n}\n' ;;
  loop:c++)     printf 'extern "C" int printf(const char *, ...);\nint main() {\n    int n = 0;\n    while (n == 0) { n = 3 + 4; }\n    printf("librarian %%d\\n", n);\n    return 0;\n}\n' ;;
  loop:'c#')    printf 'using System;\nclass G {\n    static void Main() {\n        int n = 0;\n        while (n == 0) { n = 3 + 4; }\n        Console.WriteLine("librarian " + n);\n    }\n}\n' ;;
  loop:rust)    printf 'fn main() {\n    let mut n = 0;\n    while n == 0 {\n        n = 3 + 4;\n    }\n    println!("librarian {}", n);\n}\n' ;;
  loop:swift)   printf 'var n = 0\nwhile n == 0 {\n    n = 3 + 4\n}\nprint("librarian", n)\n' ;;
  loop:go)      printf 'package main\n\nfunc main() {\n\tvar n int\n\tfor n == 0 {\n\t\tn = 3 + 4\n\t}\n\tprint("librarian ", n)\n}\n' ;;
  loop:java)    printf 'public class G {\n    public static void main(String[] args) {\n        int n = 0;\n        while (n == 0) { n = 3 + 4; }\n        System.out.println("librarian " + n);\n    }\n}\n' ;;
  loop:kotlin)  printf 'fun main() {\n    var n = 0\n    while (n == 0) {\n        n = 3 + 4\n    }\n    println("librarian " + n)\n}\n' ;;
  loop:python)  printf 'n = 0\nwhile n == 0:\n    n = 3 + 4\nprint("librarian " + str(n))\n' ;;
  loop:arkts)   printf 'let n = 0;\nwhile (n === 0) {\n    n = 3 + 4;\n}\nprint("librarian " + n);\n' ;;
  # --- floating point, which neither lowered form carries
  float:c)       printf 'int printf(const char *, ...);\nint main(void) {\n    double d = 3.5 + 3.5;\n    printf("librarian %%d\\n", (int)d);\n    return 0;\n}\n' ;;
  float:c++)     printf 'extern "C" int printf(const char *, ...);\nint main() {\n    double d = 3.5 + 3.5;\n    printf("librarian %%d\\n", (int)d);\n    return 0;\n}\n' ;;
  float:'c#')    printf 'using System;\nclass G {\n    static void Main() {\n        double d = 3.5 + 3.5;\n        Console.WriteLine("librarian " + (int)d);\n    }\n}\n' ;;
  float:rust)    printf 'fn main() {\n    let d = 3.5 + 3.5;\n    println!("librarian {}", d as i32);\n}\n' ;;
  float:swift)   printf 'let d = 3.5 + 3.5\nprint("librarian", Int(d))\n' ;;
  float:go)      printf 'package main\n\nfunc main() {\n\tvar d float64\n\td = 3.5 + 3.5\n\tprint("librarian ", int(d))\n}\n' ;;
  float:java)    printf 'public class G {\n    public static void main(String[] args) {\n        double d = 3.5 + 3.5;\n        System.out.println("librarian " + (int) d);\n    }\n}\n' ;;
  float:kotlin)  printf 'fun main() {\n    val d = 3.5 + 3.5\n    println("librarian " + d.toInt())\n}\n' ;;
  float:python)  printf 'd = 3.5 + 3.5\nprint("librarian " + str(int(d)))\n' ;;
  float:arkts)   printf 'const d = 3.5 + 3.5;\nprint("librarian " + d);\n' ;;
  # --- something raises and something catches it
  raise:java)   printf 'public class G {\n    public static void main(String[] args) {\n        int n = 0;\n        try {\n            n = 7 / 0;\n        } catch (ArithmeticException e) {\n            n = 3 + 4;\n        }\n        System.out.println("librarian " + n);\n    }\n}\n' ;;
  raise:kotlin) printf 'fun main() {\n    var n = 0\n    try {\n        n = 7 / 0\n    } catch (e: ArithmeticException) {\n        n = 3 + 4\n    }\n    println("librarian " + n)\n}\n' ;;
  raise:python) printf 'try:\n    n = 7 // 0\nexcept ZeroDivisionError:\n    n = 3 + 4\nprint("librarian " + str(n))\n' ;;
  raise:arkts)  printf 'let n = 0;\ntry {\n    throw new Error("x");\n} catch (e) {\n    n = 3 + 4;\n}\nprint("librarian " + n);\n' ;;
  # --- ordering, bitwise, shift, logical and inequality, none of which
  # either lowered form had. `!= 0` RATHER THAN `== 1` on purpose: a
  # comparison leaves 1 or 0, so `!=` is lowered as the equality with a
  # zero test over it, and a program that never writes `!=` would not ask
  # whether that lowering is right. THE C FAMILY IS ASKED TOO, because the
  # row claims all ten and a probe over seven cannot say so - their front
  # ends had these operators before this row was opened, which is a thing
  # measured here rather than assumed.
  operators:c) printf 'int printf(const char *, ...);\nint main(void) {\n    int n = 0;\n    if (3 < 4 && (3 & 1) != 0) { n = (3 | 4) + ((1 << 3) - 8); }\n    printf("librarian %%d\\n", n);\n    return 0;\n}\n' ;;
  operators:c++) printf 'extern "C" int printf(const char *, ...);\nint main() {\n    int n = 0;\n    if (3 < 4 && (3 & 1) != 0) { n = (3 | 4) + ((1 << 3) - 8); }\n    printf("librarian %%d\\n", n);\n    return 0;\n}\n' ;;
  operators:'c#') printf 'using System;\nclass G {\n    static void Main() {\n        int n = 0;\n        if (3 < 4 && (3 & 1) != 0) { n = (3 | 4) + ((1 << 3) - 8); }\n        Console.WriteLine("librarian " + n);\n    }\n}\n' ;;
  operators:rust) printf 'fn main() {\n    let n = if 3 < 4 && (3 & 1) != 0 { (3 | 4) + ((1 << 3) - 8) } else { 0 };\n    println!("librarian {}", n);\n}\n' ;;
  operators:swift) printf 'var n = 0\nif 3 < 4 && (3 & 1) != 0 {\n    n = (3 | 4) + ((1 << 3) - 8)\n}\nprint("librarian", n)\n' ;;
  operators:go) printf 'package main\n\nfunc main() {\n\tn := 0\n\tif 3 < 4 && (3 & 1) != 0 {\n\t\tn = (3 | 4) + ((1 << 3) - 8)\n\t}\n\tprint("librarian ", n)\n}\n' ;;
  operators:java) printf 'public class G {\n    public static void main(String[] args) {\n        int n = 0;\n        if (3 < 4 && (3 & 1) != 0) {\n            n = (3 | 4) + ((1 << 3) - 8);\n        }\n        System.out.println("librarian " + n);\n    }\n}\n' ;;
  operators:kotlin) printf 'fun main() {\n    var n = 0\n    if (3 < 4 && (3 and 1) != 0) {\n        n = (3 or 4) + ((1 shl 3) - 8)\n    }\n    println("librarian " + n)\n}\n' ;;
  operators:python) printf 'n = 0\nif 3 < 4 and (3 & 1) != 0:\n    n = (3 | 4) + ((1 << 3) - 8)\nprint("librarian " + str(n))\n' ;;
  operators:arkts) printf 'let n: number = 0;\nif (3 < 4 && (3 & 1) !== 0) {\n    n = (3 | 4) + ((1 << 3) - 8);\n}\nprint("librarian " + n);\n' ;;
  *) return 1 ;;
  esac
}

# A branch with an arm longer than the machine's short jump. The arm prints
# nothing: it is there to be jumped over, and the answer comes from the other
# arm, so a wrong offset shows up as the wrong output rather than as a crash.
long_branch() { # long_branch <lang> <statements in the dead arm>
  local lang=$1 n=$2
  case $lang in
  python)
    printf 'n = 0\nif 3 == 4:\n'
    awk -v n="$n" 'BEGIN { for (i = 0; i < n; i++) print "    n = n + 1" }'
    printf 'else:\n    n = 3 + 4\nprint("librarian " + str(n))\n'
    ;;
  java)
    printf 'public class G {\n    public static void main(String[] args) {\n        int n = 0;\n        if (3 == 4) {\n'
    awk -v n="$n" 'BEGIN { for (i = 0; i < n; i++) print "            n = n + 1;" }'
    printf '        } else {\n            n = 3 + 4;\n        }\n        System.out.println("librarian " + n);\n    }\n}\n'
    ;;
  arkts)
    printf 'let n = 0;\nif (3 === 4) {\n'
    awk -v n="$n" 'BEGIN { for (i = 0; i < n; i++) print "    n = n + 1;" }'
    printf '} else {\n    n = 3 + 4;\n}\nprint("librarian " + n);\n'
    ;;
  esac
}

# ------------------------------------------------------------------ the run
#
# THE LIST COMES FROM THE REGISTER. src/gaps.rs is the one place the gaps are
# written down; docs/GAPS.md and this script are both held to it by tests
# there, so a gap cannot be on the page and missing from the suite.
mapfile -t ROWS < <("$L" gaps --tsv)
[ "${#ROWS[@]}" -gt 0 ] || {
  echo "the gap register printed nothing"
  printf 'tally %s asked=0 failed=0\n' gaps
  exit 1
}

echo "######## every gap in docs/GAPS.md, asked as a command ########"
echo
echo "  OPEN is a failed question. This gate is red by the number of gaps"
echo "  that are still there, which is the state of the work and not a"
echo "  defect in the suite. A green run means the list is empty."
echo "  corpus: $REF"
echo "  the third column is how the register says we know: measured, read or"
echo "  unmeasured. The whole of every answer is in $W/<id>.txt; the line is cut"
echo

ONLY=${ONLY:-}
for row in "${ROWS[@]}"; do
  IFS=$'\t' read -r id section says mark <<< "$row"
  [ -n "${id:-}" ] || continue
  [ -z "$ONLY" ] || [ "$ONLY" = "$id" ] || continue
  fn=probe_${id//-/_}
  if ! declare -F "$fn" >/dev/null 2>&1; then
    printf '  %-6s %-7s %-10s %s\n' "$id" '-' "$mark" \
      "no probe in tools/gaps.sh, so this gap is not asked"
    continue
  fi
  why=$("$fn" 2>&1)
  status=$?
  printf '%s\n' "$why" > "$W/$id.txt"
  ASKED=$((ASKED + 1))
  # AND THE MARK IS PRINTED. It was read off the register and then dropped,
  # so the one distinction this project built - a gap somebody reasoned about
  # against a gap a command printed - was missing from the output of the
  # command. An audit on 2026-11-29 found fifteen rows marked `read` or
  # `unmeasured` whose probes had been running a command and printing its
  # answer every run: the register was understating its own evidence and
  # nothing noticed, because nothing here looked at the column.
  if [ "$status" -eq 0 ]; then
    CLOSED=$((CLOSED + 1))
    printf '  %-6s %-7s %-10s %s\n' "$id" CLOSED "$mark" \
      "$(printf '%s' "$why" | tr '\n' ' ' | cut -c1-86)"
  else
    OPEN=$((OPEN + 1))
    printf '  %-6s %-7s %-10s %s\n' "$id" OPEN "$mark" \
      "$(printf '%s' "$why" | tr '\n' ' ' | cut -c1-86)"
  fi
done

echo
echo "  $CLOSED closed, $OPEN open, of ${#ROWS[@]} gaps in the register"
echo
echo "######## $CLOSED passed, $OPEN failed ########"
printf 'tally %s asked=%d failed=%d\n' gaps "$ASKED" "$OPEN"
[ "$OPEN" -eq 0 ]
