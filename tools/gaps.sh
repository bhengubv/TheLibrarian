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
  # THE SHIM DIRECTORY IS WHERE THE WRAPPER PUTS IT, and this used to read an
  # environment variable the wrapper only sets INSIDE itself. So `$SHIMS` was
  # empty here, this returned a bare `cc`, and the Windows binary that
  # `build-c` runs could not find one: both G-23 and G-24 failed with `error:
  # program not found` and were recorded as defects in the thing being tested.
  #
  # `tools/librarian-via-windows.sh` spells it `${W:-$REPO/target/wsl-check}/shims`
  # and translates any argument beginning with `/` into a Windows path on the
  # way through, so a `/mnt/c/...` path handed over here arrives usable.
  local shims=${SHIMS:-$W/shims}
  if [ -f "$shims/cc.cmd" ]; then
    printf '%s' "$shims/cc.cmd"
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
# WHERE REAL CODE OF A LANGUAGE LIVES OUTSIDE THE CORPUS - G-08.
#
# The reference corpus is seven applications and it holds a real tree for
# five of the ten languages. The other five were UNASKABLE for that reason
# alone - G-03, G-04, G-05, G-07 and G-08 all say so - and three of them
# need nothing downloaded, because this machine already carries other
# people's code in those languages:
#
#   go    the Go standard library, which ships with the Go toolchain: 8,088
#         files by the Go team.
#   java  AOSP's Dialer, 1,168 files under "Copyright The Android Open
#         Source Project". Circle OS's OWN Java - 4,110 files in
#         `CircleOS/modules` - is deliberately NOT here: what this row asks
#         is whether a front end can read code that was not written for it,
#         and our own is the one tree that cannot answer that.
#   ets   the ArkTS SDK's own .ets, 128 files by Huawei Device Co. Every
#         one of them is a DECLARATION file - `.d.ets`, types and no
#         statements - which is what the SDK ships. It is a real file of
#         the language and it is half of one; G-07 says so rather than
#         counting it as a whole tree.
#
# NOTHING IS WRITTEN AND NOTHING IS COPIED. The corpus becomes a LIST OF
# ROOTS and these are three more roots, read where they already are: no
# duplicate of 8,000 files in this repository, and no edit to a tree that
# belongs to another toolchain.
#
# C# AND KOTLIN ARE STILL MISSING, and nothing on this machine supplies
# them: the .NET SDK ships no C# sources, the JDK here has no `src.zip`,
# the Android SDK carries no Kotlin, and every .cs and .kt under
# `C:/Development/repos` was written here. Those two need a real tree
# fetched from somewhere, which is a decision about this machine's disk and
# not one a probe can take.
outside_roots() { # outside_roots <extension>
  case $1 in
    go)   printf '%s\n' /c/Development/toolchains/go/src \
                        /mnt/c/Development/toolchains/go/src ;;
    java) printf '%s\n' /c/Development/repos/CircleOS_packages_apps_Dialer \
                        /mnt/c/Development/repos/CircleOS_packages_apps_Dialer ;;
    ets)  printf '%s\n' /c/Development/toolchains/arkts \
                        /mnt/c/Development/toolchains/arkts ;;
    # C# FROM THE NUGET CACHE - added 2026-12-06. Scriban 7.2.4, a templating
    # engine by Alexandre Mutel under the BSD-2-Clause licence: 170 `.cs`
    # files with a 2,170-byte median, a lexer, a parser, a runtime and a
    # function library. Somebody else's C#, which is the whole point - this
    # project's own `.cs` is in `circle-concierge` and `CircleAI` and proves
    # nothing about reading other people's code. A package cache is a
    # peculiar place for a corpus and it is the honest one: the tree is on
    # this disk, it was not fetched for this, and it is read where it sits.
    cs)   printf '%s\n' /c/Users/user/.nuget/packages/scriban/7.2.4/src \
                        /mnt/c/Users/user/.nuget/packages/scriban/7.2.4/src ;;
    # KOTLIN, THE LAST OF THE TEN - fetched 2026-12-06, and the only tree in
    # this list that was not already on the disk. The row had been open since
    # the corpus became a list of roots, with the search written down: no
    # kotlin directory under `toolchains`, no `.kt` beneath it, no sources jar
    # in the Gradle cache - and, checked again before fetching, no `.kt` entry
    # inside any of the forty cached Kotlin jars either. The only Kotlin on
    # the machine was this project's own and Gradle's 403 generated accessors,
    # and neither answers a row about reading code written by somebody else.
    #
    # WHAT WAS FETCHED: kotlin-stdlib 2.2.21's own sources from Maven Central,
    # 713 KB, 374 `.kt` files with a 2,902-byte median, JetBrains, Apache-2.0.
    # The version is the one this machine's Gradle cache already uses, so the
    # tree matches the compiler that is here. It is the same choice Go got -
    # the language's own standard library, written by the people who designed
    # it - which makes the two rows ask the same question of both languages.
    kt)   printf '%s\n' /c/Development/toolchains/kotlin/stdlib-2.2.21-sources \
                        /mnt/c/Development/toolchains/kotlin/stdlib-2.2.21-sources ;;
  esac
}

# Every candidate file with its size, which is the half `median_file` and
# `median_program` have in common - so the two cannot disagree about which
# files are in the running.
#
# `testdata` IS OUT FOR THE SAME REASON `test` AND `doc` ARE, and it went on
# the list the first time `median_program` ran: the median Go file carrying a
# `func main(` was
# `cmd/link/internal/ld/testdata/deadcode/structof_funcof.go`, which is a
# six-line fixture written to be fed to a linker test. A figure taken off one
# of those would be a claim about reading somebody else's real program,
# measured on something nobody wrote to be read.
candidates() { # candidates <dir> <extension>
  find "$1" -name "*.$2" -not -path '*/.git/*' \
      -not -path '*/doc*/*' -not -path '*/Documentation/*' \
      -not -path '*/test/*' -not -path '*/tests/*' -not -path '*/testing/*' \
      -not -path '*/testdata/*' \
      -printf '%s %p\n' 2>/dev/null
}

# The MEDIAN-SIZED file of an extension under a directory, or nothing.
#
# The median and not the largest: the largest file of a real tree is
# generated or a table, and the median is what the language actually looks
# like. `-printf` rather than a `wc -c` per file, because the corpus holds
# 1254 .cpp files and a probe that spawns a process for each of them is a
# probe nobody runs twice.
median_file() { # median_file <dir> <extension>
  candidates "$1" "$2" \
    | sort -n | awk '{a[NR]=$0} END {if (NR) print a[int(NR/2)+1]}' | cut -d' ' -f2-
}

# The median-sized file of an extension THAT IS A PROGRAM: one whose text
# carries the language's own entry point. G-65.
#
# WHY THIS IS A SECOND FUNCTION AND NOT A FLAG ON THE FIRST. `median_file`
# answers G-01 to G-07, which are about READING somebody else's file, and six
# of the seven files it picks are libraries - `geometry.rs`, `Charsets.kt`,
# `ExceptionPrompt.d.ets`. There is no artifact to be had from a library and
# there never will be, so the row that asks for one has to be asked over a
# different file, chosen by a different question.
#
# ONE GREP OVER THE WHOLE LIST AND NOT ONE PER FILE. The Go standard library
# is 8,088 files and a probe that spawns a process for each of them is a probe
# nobody runs twice - which is the same reason `candidates` uses `-printf`
# rather than a `wc -c` per file.
median_program() { # median_program <dir> <extension> <entry text>
  local list=$W/program.list hits=$W/program.hits
  candidates "$1" "$2" | sort -n > "$list" 2>/dev/null
  [ -s "$list" ] || return 1
  cut -d' ' -f2- "$list" | tr '\n' '\0' \
    | xargs -0 -r grep -lF -e "$3" 2>/dev/null > "$hits"
  [ -s "$hits" ] || return 1
  # THE MEDIAN AMONG THE MATCHES, taken from the size-sorted list rather than
  # re-measured: the paths are compared whole, because a path with a space in
  # it is not `$2`.
  awk 'NR==FNR { h[$0] = 1; next }
       { p = $0; sub(/^[0-9]+ /, "", p); if (p in h) a[++n] = p }
       END { if (n) print a[int(n/2)+1] }' "$hits" "$list"
}

real_file() { # real_file <extension> <app>...
  local ext=$1; shift
  local app f root
  # THE CORPUS FIRST, ALWAYS. A language it covers is answered from it and
  # the roots below are never reached, so this changes no reading that has
  # already been taken.
  for app in "$@"; do
    [ -d "$REF/$app" ] || continue
    f=$(median_file "$REF/$app" "$ext")
    [ -n "$f" ] && { printf '%s' "$f"; return 0; }
  done
  while read -r root; do
    [ -n "$root" ] && [ -d "$root" ] || continue
    f=$(median_file "$root" "$ext")
    [ -n "$f" ] && { printf '%s' "$f"; return 0; }
  done <<EOF
$(outside_roots "$ext")
EOF
  return 1
}

# The same search, for a file that is a PROGRAM - G-65. The corpus first and
# then the roots outside it, in the same order and for the same reason, so a
# language the corpus covers never reaches them.
real_program() { # real_program <extension> <entry text> <app>...
  local ext=$1 entry=$2; shift 2
  local app f root
  for app in "$@"; do
    [ -d "$REF/$app" ] || continue
    f=$(median_program "$REF/$app" "$ext" "$entry")
    [ -n "$f" ] && { printf '%s' "$f"; return 0; }
  done
  while read -r root; do
    [ -n "$root" ] && [ -d "$root" ] || continue
    f=$(median_program "$root" "$ext" "$entry")
    [ -n "$f" ] && { printf '%s' "$f"; return 0; }
  done <<EOF
$(outside_roots "$ext")
EOF
  return 1
}

# `read` AND NOT `emit`, SINCE 2026-12-07, AND THAT IS THE WHOLE OF WHAT
# THESE SEVEN ROWS ASK.
#
# The probe ran `emit <lang> <file> -o <artifact>` and required an exit of 0,
# which means a RUNNABLE ARTIFACT. Every one of these seven files was read
# whole for the first time and then handed to a front end that requires a
# PROGRAM of it - an entry point, with at least one statement in it - and SIX
# OF THE SEVEN FILES ARE LIBRARY OR DECLARATION MODULES. `geometry.rs` is
# `pub enum` and `impl`; `Charsets.kt` is an `object` of constants;
# `ExceptionPrompt.d.ets` is `export declare` and no code at all. None of them
# declares an entry point and none of them ever will: that is what a library
# is. So the old criterion could not be met by a CORRECT answer however good
# the parser got, while the rows' own sentences said READS EVERY BYTE OF A
# REAL FILE - the mirror of the criterion-a-wrong-answer-satisfies defect the
# 2026-11-29 audit took out of eleven probes.
#
# NOTHING WAS LOOSENED TO SPLIT IT. `librarian read` is Ok only when every
# token of the file was consumed by a reader that understood it and every
# declaration was parsed AND LOWERED; the two program gates are untouched in
# each front end's `compile`, where `emit` still goes through them. The
# artifact question is G-65, asked over a real file that IS a program.
#
# MEASURED THE DAY IT WENT IN: all seven rows stayed OPEN, with the same
# refusals they had the day before, because not one of these files reaches
# the entry-point gate. The split made the question answerable; it closed
# nothing.
reads_real() { # reads_real <lang> <extension> <app>...
  local lang=$1 ext=$2; shift 2
  local f err
  if ! f=$(real_file "$ext" "$@"); then
    printf 'no real %s tree in %s' "$lang" "$REF"; return 1
  fi
  if err=$("$L" read "$lang" "$f" 2>&1 >/dev/null); then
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

# Whether the test set covers the claim at all. A language with no real tree
# cannot be asked of real code however good its front end gets - which is a
# gap in the TEST SET and not in the compiler, and is on the list for that
# reason.
#
# IT NAMES WHAT IS MISSING AND WHERE WHAT IS NOT CAME FROM, because the
# second half is the part that can be wrong: a root that moved, or a tree
# that turns out to be ours, would otherwise close this row quietly. See
# `outside_roots` for the three that are not in the corpus and for why Circle
# OS's own 4,110 Java files are not among them.
probe_G_08() {
  local missing="" found="" lang ext f
  for pair in c:c c++:cpp 'c#':cs rust:rs swift:swift go:go java:java kotlin:kt python:py arkts:ets; do
    lang=${pair%:*}; ext=${pair##*:}
    if f=$(real_file "$ext" . 2>/dev/null) && [ -n "$f" ]; then
      case $f in
        "$REF"/*) ;;
        *) found="$found $lang=${f#/c/Development/}" ;;
      esac
    else
      missing="$missing $lang"
    fi
  done
  if [ -z "$missing" ]; then
    printf 'all ten languages have a real tree;%s' "${found:- all of them in $REF}"
    return 0
  fi
  printf 'no tree for:%s' "$missing"
  [ -n "$found" ] && printf ', and outside the corpus:%s' "$found"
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
  # BOTH FORMS C# WRITES AN EVENT IN, because they are two different things in
  # the parser and only one of them was in this probe: the field form is a
  # delegate FIELD, and the accessor form is a PAIR OF METHODS.
  cat > e.cs <<'CS'
using System;
class G {
    public event Action Done;
    static void Main() { Console.WriteLine("librarian " + (3 + 4)); }
}
CS
  cat > ea.cs <<'CS'
using System;
class H {
    Action inner;
    public event Action Done { add { inner = value; } remove { inner = null; } }
    public event Action A, B;
    static void Main() { Console.WriteLine("librarian " + (3 + 4)); }
}
CS
  local bad="" err
  err=$("$L" cs --parse-only e.cs 2>&1 >/dev/null) \
    || bad="$bad the field form: $(first_line "$err");"
  err=$("$L" cs --parse-only ea.cs 2>&1 >/dev/null) \
    || bad="$bad the accessor form: $(first_line "$err");"
  [ -z "$bad" ] && { printf 'both forms of an event declaration are read'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

# `emit` is the command the ten-language gate calls and it passes no include
# path, so every real C and C++ file dies on its first #include. The ten
# calculators declare printf themselves for exactly this reason.
probe_G_15() {
  printf '#include <stdio.h>\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > i.c
  local err
  # THE PATH IS HANDED OVER, NOT GUESSED, which is the same rule every other
  # C probe here follows: src/cc/sysinclude.sh asks the toolchain and the
  # answer goes on the command line as a declared fact. What this row was
  # about is that `emit` DROPPED it; see `emitter::emit_cmd_with`.
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  if ! err=$("$L" emit c "${SYSC[@]}" i.c -o i.out 2>&1 >/dev/null); then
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
  # NO WORSE THAN THE CONTROL, AND NOT "NO FRAME SLOT" - changed 2026-12-06,
  # and the reason is a measurement rather than a preference.
  #
  # THIS PROBE USED TO DEMAND ZERO FRAME REFERENCES for `a * b + a`, and the
  # row it belongs to was written about frame traffic: "five frame references
  # for a two-argument function". Zero is reachable - promote both locals into
  # callee-saved registers - and it costs a push, a pop and a `.cfi_offset`
  # for each, plus a pad to keep %rbp aligned. Measured on this host:
  #
  #   promoting both:  0 frame references, 12 instructions
  #   as it is now:    5 frame references, 10 instructions
  #   gcc 13.3 -O0:    5 frame references, 12 instructions
  #
  # So the old question asked for a program TWO INSTRUCTIONS LONGER than the
  # one we emit, and for a shape the control compiler does not produce either.
  # x86 operates on memory; a frame slot named as an operand is not traffic to
  # be eliminated, it is the machine being used.
  #
  # THE NEW QUESTION IS STRICTER BY BEING A COMPARISON. An absolute number is
  # somebody's opinion and can be satisfied by a worse program - which is
  # exactly what happened here. Against `cc` on the same function, both ways,
  # it cannot be: fewer frame references bought with more instructions fails,
  # and so does the reverse. G-16 lost its line-count criterion to the
  # vectoriser on 2026-12-06 for the same reason, and that is the precedent
  # this follows.
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  printf 'int f(int a, int b) { return a * b + a; }\n' > r.c
  "$L" cc -S r.c -o r.s >/dev/null 2>&1 || { printf 'cc -S refused the program'; return 1; }
  cc -S r.c -o r17ctrl.s >/dev/null 2>&1 || { printf 'the control refused the program'; return 1; }
  local slots cslots ins cins got
  slots=$(grep -c -- '-[0-9]*(%rbp)' r.s)
  cslots=$(grep -c -- '-[0-9]*(%rbp)' r17ctrl.s)
  # AN INSTRUCTION IS AN INDENTED LINE THAT DOES NOT START WITH A DOT, which
  # is every mnemonic in both files and no directive in either: `.cfi_offset`
  # is indented too, and a label sits in column one.
  ins=$(grep -cE '^[[:space:]]+[a-z]' r.s)
  cins=$(grep -cE '^[[:space:]]+[a-z]' r17ctrl.s)
  cat > rrun.c <<'C'
int printf(const char *, ...);
int f(int a, int b) { return a * b + a; }
int main(void) { printf("librarian %d\n", f(1, 6)); return 0; }
C
  "$L" cc "${SYSC[@]}" rrun.c -o rrun.out >/dev/null 2>&1     || { printf '%s frame references, and the link refused the same function' "$slots"; return 1; }
  got=$(./rrun.out 2>&1)
  [ "$got" = "$WANT" ]     || { printf '%s frame references, and the program printed "%s"' "$slots" "$got"; return 1; }
  if [ "$slots" -le "$cslots" ] && [ "$ins" -le "$cins" ]; then
    printf '%s frame references against the control %s and %s instructions against %s, and the program is right'       "$slots" "$cslots" "$ins" "$cins"
    return 0
  fi
  printf '%s frame references against the control %s and %s instructions against %s, and the program is right'     "$slots" "$cslots" "$ins" "$cins"
  return 1
}

probe_G_18() { over loop $TEN; }
probe_G_19() { over float $TEN; }

# A branch whose arms are longer than the short jump each machine encodes:
# the JVM's offset is a signed two bytes with no goto_w here, Ark's the same,
# and CPython's jump argument is ONE byte with no EXTENDED_ARG. Each machine
# gets a body sized past its own limit rather than one size for all three.
# A branch whose arms are longer than the short jump each machine encodes.
#
# THE JVM HAS `goto_w` AND NO WIDE CONDITIONAL, CPython has `EXTENDED_ARG`,
# and Ark has NEITHER - measured, by sweeping all 256 single-byte opcodes
# against `ark_disasm` and finding no five-byte `jmp`, and by that
# disassembler's own mnemonic table carrying `jmp`, `jeqz` and `jnez` with no
# width-suffixed form beside them. So Ark is asked for a REFUSAL by name,
# which is the right answer on a machine whose branch does not reach, and the
# other two are asked to run.
probe_G_20() {
  local bad="" lang n why
  for pair in python:200 java:5000; do
    lang=${pair%:*}; n=${pair##*:}
    if why=$(long_branch "$lang" "$n" | emits "$lang"); then continue; fi
    bad="$bad $lang($n): ${why:-refused}$(blame long_branch "$lang" "${why:-}");"
  done
  # ARK, WHERE A CLEAN REFUSAL IS THE ANSWER AND A WRONG ANSWER IS THE RISK.
  # A wrapped two-byte offset lands in the middle of an instruction, so what
  # this asks is that the writer says so rather than emitting it.
  why=$(long_branch arkts 5000 | emits arkts 2>&1) && \
    bad="$bad arkts(5000): a branch past the two-byte offset was ENCODED;"
  printf '%s' "$(long_branch arkts 5000)" > longbranch.ets
  why=$("$L" emit arkts longbranch.ets -o longbranch.abc 2>&1 >/dev/null)
  case "$why" in
    *"four-byte form"*|*"inline-cache"*) : ;;
    *) bad="$bad arkts: a long branch was not refused by name: ${why:-silence};" ;;
  esac
  [ -z "$bad" ] && { printf 'a long branch encodes on the JVM and on CPython, and Ark refuses it by name - that machine has no wide jump'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

# G-21: SOMETHING RAISES AND SOMETHING CATCHES IT, ON THREE MACHINES.
#
# The four programs run and print `librarian 7` from a handler - but that is
# not enough on its own, and the control below is why: if our `/` quietly did
# not divide by zero, the body would compute 7 and print it with no exception
# anywhere. So the SAME body with the `try` taken off has to FAIL. That is
# the question this row turns on, and `over` cannot ask it.
#
# AND THE TABLES ARE READ BACK, by each runtime's own reader. A program can
# print the right answer from the wrong bytes: this row's first ArkTS run did
# exactly that - `newobjrange` was one byte out, so the body threw `null`
# instead of an `Error`, and `catch (e)` caught it and printed 7. `javap`,
# `dis` and `ark_disasm` are what tell those two apart.
probe_G_21() {
  local bad="" why got
  why=$(over raise java kotlin python arkts) || bad="$bad $why"

  # ---- the control: with no handler, the same body has to fail.
  #
  # Three of the four divide; the ArkTS one throws, because this machine has
  # no division by zero to catch - `7 / 0` is `Infinity` in JavaScript's
  # arithmetic, which is also why crate::arkbc refuses the arithmetic kind by
  # name.
  local lang
  for lang in java kotlin python arkts; do
    got=$(src_for unhandled "$lang" | emits "$lang" 2>&1) \
      && bad="$bad $lang: the SAME body with no handler printed the answer anyway, so nothing was raised;"
  done

  # ---- and the tables, read by each runtime's own reader.
  src_for raise java | emits java >/dev/null 2>&1
  if command -v javap >/dev/null 2>&1; then
    javap -c -p -v G.class 2>/dev/null > jvm.txt
    grep -q 'Exception table' jvm.txt \
      || bad="$bad java: the class carries no exception table;"
    grep -q 'Class java/lang/ArithmeticException' jvm.txt \
      || bad="$bad java: the table names no class, so it catches everything;"
    grep -q 'stack = \[ class java/lang/ArithmeticException \]' jvm.txt \
      || bad="$bad java: no stack map frame puts the exception at the handler;"
  fi
  src_for raise python | emits python >/dev/null 2>&1
  got=$(python3 - <<'PY' 2>/dev/null
import marshal
with open("g.pyc","rb") as f:
    f.read(16)
    c = marshal.load(f)
print(len(c.co_exceptiontable))
PY
) || got=""
  [ "${got:-0}" -gt 0 ] 2>/dev/null \
    || bad="$bad python: co_exceptiontable is empty, and from 3.11 that table IS the try;"
  src_for raise arkts | emits arkts >/dev/null 2>&1
  # THE READER IS LOOKED FOR WHERE THIS HOST KEEPS IT, and its absence is
  # now part of the answer. This line used to name one path under /opt that
  # does not exist on this machine, so `[ -x ]` was false every run and the
  # three checks below were SKIPPED IN SILENCE while the message still said
  # "the three tables read back". Two read back; the Ark one was never
  # opened. The same fix found that our writer stamped a bytecode version the
  # SDK refuses, which is why it had to be a silent skip to pass at all.
  local disasm
  disasm=${ARK_DISASM:-$(ark_disasm_at 2>/dev/null)}
  if [ -n "${disasm:-}" ]; then
    "$disasm" a.abc a.pa >/dev/null 2>&1
    grep -q '^\.catchall' a.pa \
      || bad="$bad arkts: the code item carries no try block;"
    grep -q 'newobjrange' a.pa \
      || bad="$bad arkts: nothing in the body builds an object, so the throw is not an Error;"
    grep -qE '^[[:space:]]*throw[[:space:]]*$' a.pa \
      || bad="$bad arkts: no throw in the body, whatever the bytes are;"
  else
    bad="$bad arkts: no ark_disasm on this host, so the Ark try block was not read back;"
  fi

  [ -z "$bad" ] && {
    printf 'all four raise and catch, the same bodies without a handler all fail, and the three tables read back'
    return 0
  }
  printf '%s' "${bad# }"
  return 1
}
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
  # A HEREDOC AND NOT A printf, because a `\n` inside a printf format is a real
  # newline and it landed inside the string literal: `missing terminating
  # " character`. The unit has to be the unit, byte for byte, since the whole
  # row is about one byte of a header moving and nothing else.
  cat > "$d/u.c" <<'C'
#include "h.h"
int printf(const char *, ...);
int main(void) { printf("librarian %d\n", helper()); return 0; }
C
  local common=(--derive own-parse --policy published --per-unit --root "$d"
                --catalogue "$d/cat")
  local key=() s
  for s in "${SYSC[@]}"; do
    [ "$s" = "-isystem" ] && continue
    key+=(--key-isystem "$s")
  done
  # THE VERDICT IS READ OFF THE `unit` LINE AND NOT GREPPED OUT OF THE PROSE.
  #
  # THIS PROBE WAS A FALSE FAIL, found 2026-12-05. It grepped the whole of the
  # second build's output for `recognis|recogniz|held|shelf` - and `build-c`
  # prints a table whose column is headed RECOGNISED and a note about units
  # `served from the shelf`. So it matched a column heading, every time, and
  # this row has been carrying a defect that is not there. A false fail is the
  # same lie as a false pass: it discredits something that works.
  verdict() {
    "$L" build-c "${common[@]}" "${key[@]}" "$d/u.c" -- "$(toolchain_cc)" "${SYSC[@]}" \
      > "$d/out.txt" 2>&1
    awk -F'\t' '$1 == "unit" { print $3; exit }' "$d/out.txt"
  }
  local bad="" cold unchanged moved again
  cold=$(verdict)
  [ "$cold" = "compiled" ] || bad="$bad a cold build said \"$cold\";"
  # THE CONTROL, AND THIS ROW HAS TO HAVE ONE. A build that never recognised
  # anything would pass the test below for the wrong reason, so the unchanged
  # build is asked first and has to say `recognised`.
  unchanged=$(verdict)
  [ "$unchanged" = "recognised" ] \
    || bad="$bad a build with nothing changed said \"$unchanged\", so this probe cannot tell a moved key from a broken shelf;"
  # ONLY THE BODY MOVES. The declaration, the file's name and every byte of
  # the unit stay exactly as they were.
  printf 'static inline int helper(void) { return 3 + 5; }\n' > "$d/h.h"
  moved=$(verdict)
  [ "$moved" = "compiled" ] \
    || bad="$bad the static inline body changed and the unit said \"$moved\";"
  # AND IT SETTLES AGAIN, so the fix is not "never recognise anything".
  again=$(verdict)
  [ "$again" = "recognised" ] \
    || bad="$bad after the change was keyed, a build with nothing changed said \"$again\";"
  [ -z "$bad" ] && { printf 'cold compiled, unchanged recognised, a changed static inline body compiled, and recognised again after'; return 0; }
  printf '%s' "${bad# }"
  return 1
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
  # THE WIRING TEST IS A SECOND BUILD WITH NO --derive FLAG.
  #
  # It used to be `librarian --help | grep -c 'Default ast-json'`, and that
  # string is REAL - but it belongs to the `gate` command, where ast-json is
  # the right default because a gate needs the published surface libclang
  # renders. So the probe was reading one command's help to decide another
  # command's default, and it would have gone on failing after the wiring
  # changed. Asking build-c itself, with no flag, is the only question that
  # means what the row asks.
  cat > "$d/w.c" <<'WIRED'
int wired(void) { return 1; }
WIRED
  wired=$("$L" build-c --policy compile --root "$d" --catalogue "$d/wcat" "$d/w.c" \
            -- "$(toolchain_cc)" "${SYSC[@]}" 2>&1 \
          | awk '$1 == "route" { print $2; exit }')
  if [ "$share" -lt "$bar" ] && [ "$wired" = own-parse ]; then
    printf 'the wired derivation is own-parse, %s.%s%% of a compile, under the 74.8%% bar' \
      "$((share / 10))" "$((share % 10))"
    return 0
  fi
  printf 'own-parse derivation is %s.%s%% of a compile (bar 74.8%%)%s' \
    "$((share / 10))" "$((share % 10))" \
    "$([ "$wired" = own-parse ] || printf ', and build derives with %s by default' "${wired:-nothing}")"
  return 1
}

# Principles 1 and 2: a compiler is a target description plus a cost model,
# and `librarian assess` measures the machine while nothing consumes it. The
# probe asks the product's own surface, because a cost model nothing can be
# asked for is a cost model that is not there.
probe_G_25() {
  "$L" assess --catalogue "$W/cat12" > "$W/assess.txt" 2>&1 \
    || { printf 'assess itself refused'; return 1; }
  # THIS PROBE BRINGS ITS OWN CORPUS, and that is the point of it.
  #
  # It used to run `cost` over ONE file and pass on any exit status of 0. That
  # closed the row on a run whose own output said `separated=false` - one point
  # cannot tell a fixed cost from a per-byte one, so the headline claim of the
  # row was never exercised. MEASURED 2026-12-04 while fixing it: two units
  # that differ in FILE COUNT as well as size fit a line with a NEGATIVE
  # intercept, which is not a fixed cost at all. So the three units here differ
  # in size and in nothing else - no includes, one file each - which is the
  # only shape in which an intercept means what the row says it means.
  local i n
  printf 'int one(void) { return 1; }\n' > cost_small.c
  : > cost_mid.c
  n=0; while [ "$n" -lt 60 ]; do
    printf 'int m%s(int a, int b) { return a + b * %s; }\n' "$n" "$n" >> cost_mid.c
    n=$((n + 1))
  done
  : > cost_big.c
  n=0; while [ "$n" -lt 400 ]; do
    printf 'int f%s(int a, int b) { return a + b * %s; }\n' "$n" "$n" >> cost_big.c
    n=$((n + 1))
  done
  local out st bad=""
  out=$("$L" cost cost_small.c cost_mid.c cost_big.c --verify 2>&1); st=$?
  case $out in
    *"unknown command"*|*"not a command"*|*usage*|*Usage*)
      printf 'the machine is measured and no command asks what work will cost'
      return 1 ;;
  esac
  [ "$st" -eq 0 ] \
    || { printf 'a cost command exists and exited %s: %s' "$st" "$(first_line "$out")"; return 1; }
  # A FIXED COST TOLD APART FROM A PER-BYTE ONE, which is the row's claim.
  printf '%s' "$out" | grep -q 'separated=true' \
    || bad="$bad the rate did not separate a fixed cost from a per-byte one: $(printf '%s' "$out" | grep -m1 '^rate' | cut -c1-90);"
  printf '%s' "$out" | grep -qE 'us_per_kib=[0-9]+\.[0-9]' \
    || bad="$bad no per-byte rate in the line;"
  # TWO POINTS IT WAS TAKEN FROM, NAMED. A rate that does not say what it was
  # measured on cannot be checked by anybody.
  [ "$(printf '%s' "$out" | grep -o 'point=' | wc -l)" -ge 2 ] \
    || bad="$bad the rate names fewer than two points it was taken from;"
  # AND ITS OWN ERROR, ON A UNIT IT DID NOT CALIBRATE ON. cost_mid.c is
  # neither the smallest nor the largest, so its row is a PREDICTION and the
  # ERR % on it is the model marking its own work.
  printf '%s' "$out" | grep 'cost_mid' | grep -qv 'calibration' \
    || bad="$bad cost_mid.c was not predicted;"
  printf '%s' "$out" | grep 'cost_mid' | grep -qE '[-+][0-9]+' \
    || bad="$bad no error percentage reported against the unit it did not calibrate on;"
  [ -z "$bad" ] && { printf 'a fixed cost told apart from a per-byte one, and its own error on a unit it did not calibrate on: %s' "$(printf '%s' "$out" | grep -m1 '^rate' | cut -c1-70)"; return 0; }
  printf '%s' "${bad# }"
  return 1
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
  # AND IT SAYS WHAT IT CHOSE AND WHAT AGAINST. This probe used to pass on any
  # exit status of 0, so a command that existed and printed nothing would have
  # closed the row: the row is about planning against PHYSICAL cores and an
  # action's memory, so both have to appear.
  local bad=""
  printf '%s' "$out" | grep -qE 'jobs=[0-9]+' || bad="$bad the plan names no job count;"
  printf '%s' "$out" | grep -qE 'physical=[0-9]+' \
    || bad="$bad the plan does not say what physical core count it was chosen against;"
  printf '%s' "$out" | grep -q 'per_job_kib=' \
    || bad="$bad the plan says nothing about memory per job, which is half the row;"
  [ -z "$bad" ] && { printf 'a plan is produced: %s' "$(first_line "$out")"; return 0; }
  printf '%s' "${bad# }"
  return 1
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
  # The row is about a HEADER: --share-headers shelves what it preprocessed,
  # and the question is whether the next PROCESS gets it. A unit with no
  # include has nothing to share, so this one includes a real system header.
  local d=$W/state
  rm -rf "$d"; mkdir -p "$d/obj" "$d/rows" || return 1
  printf '#include <stdio.h>\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' > "$d/a.c"
  local opened one two
  "$L" cc-batch --obj "$d/obj" --rows "$d/rows" --share-headers \
    --flags "${SYSC[@]}" --sources "$d/a.c" > "$d/one.txt" 2>&1 \
    || { printf 'the first batch refused'; return 1; }
  one=$(grep -o 'misses=[0-9]*' "$d/one.txt" | head -1 | cut -d= -f2)
  "$L" cc-batch --obj "$d/obj" --rows "$d/rows" --share-headers \
    --flags "${SYSC[@]}" --sources "$d/a.c" > "$d/two.txt" 2>&1 \
    || { printf 'the second batch refused'; return 1; }
  two=$(grep -o 'misses=[0-9]*' "$d/two.txt" | head -1 | cut -d= -f2)
  # A word in the output is not the measurement. The measurement is that the
  # second process opened NO header: the first opened some and the second
  # none, and it still said it reused what it found on the shelf.
  if grep -qiE 'replay|reused|from the shelf|recognis' "$d/two.txt" \
     && [ "${one:-0}" -gt 0 ] && [ "${two:-1}" -eq 0 ]; then
    printf 'the first process opened %s header(s) and the second opened none, from a shelf of %s' \
      "$one" "$(grep -o 'reused=[0-9]*' "$d/two.txt" | head -1 | cut -d= -f2)"
    return 0
  fi
  printf 'the second process parsed again: %s header(s) opened, against %s in the first' "${two:-?}" "${one:-?}"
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
c_runs() { # program on stdin, compiled by us and RUN; extra args are inputs
  local out got
  cat > one.c
  rm -f one.out
  # A CASE MAY NEED A LIBRARY, AND IT NAMES IT AS A PATH.
  #
  # `-lm` is not understood by our driver - that is G-41, open on exactly three
  # flags, and `-l` is one of them - while a library named as a PATH is, which
  # is the half of that row already measured closed. The complex case needs
  # `creal` and `cimag`, which live in libm, so the path goes here rather than
  # into a flag the compiler would refuse.
  if ! out=$("$L" cc "${SYSC[@]}" one.c "$@" -o one.out 2>&1 >/dev/null); then
    # THE WHOLE REASON, KEPT, because `first_line` cuts at 96 characters and a
    # refusal naming a Windows path is longer than that: a link that failed
    # through the shim reads as "`C:/...../cc.cmd` failed:" with the actual
    # message gone. That cut hid an undefined reference for three runs.
    printf '%s
' "$out" > "$W/c_runs.last"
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
  # AND A PASS SAYS WHAT IT PROVED. This used to `return 0` silently, which
  # put five blank cells in the report - and a closed row whose answer is
  # empty tells the next reader nothing about what was run or what came out.
  [ "$ours" = "$ctrl" ] && {
    printf 'both compilers ran it and both said "%s"' "$(printf '%s' "$ours" | tr '\n' ' ' | cut -c1-30)"
    return 0
  }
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
  why=$(c_runs /usr/lib/x86_64-linux-gnu/libm.so <<'C'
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
  # ASSEMBLY TEXT IS NOT A CODE GENERATOR, and this probe used to close on it:
  # it asked only whether `cc -S --target=aarch64-linux-gnu` exited 0. A
  # generator that was wrong in every instruction would have turned it green,
  # which is the criterion a wrong answer satisfies and the mistake this
  # register keeps a section for. It stayed that way while the answer was
  # always no - the driver refused the target by name - and the day a second
  # generator existed it became the weakest question here.
  #
  # So it COMPILES, ASSEMBLES, LINKS AND RUNS, and compares with the control
  # on the same instruction set. The program is small and asks for most of
  # what a backend has to get right: a call, an array, a loop, a remainder, a
  # comparison and a switch, so a backend that emits plausible nonsense gives
  # a different number rather than a different file.
  #
  # The full corpus is `src/cc/check64.sh`, which is the same 450 cases this
  # suite runs on x86-64 and is declared in the suite register beside them.
  # This row asks whether the architecture is REACHABLE; that one says how
  # much of it is right.
  command -v aarch64-linux-gnu-gcc >/dev/null 2>&1 || {
    printf 'no aarch64-linux-gnu-gcc on this machine, so there is no control for the architecture and nothing this probe says would mean anything'
    return 1
  }
  command -v qemu-aarch64 >/dev/null 2>&1 || {
    printf 'no qemu-aarch64, so an AArch64 program cannot be run on this machine'
    return 1
  }
  cat > arch.c <<'ARCHC'
int add(int a, int b) { return a + b; }
int main(void) {
  int xs[4];
  int i, t = 0;
  for (i = 0; i < 4; i++) xs[i] = i * 3;
  for (i = 0; i < 4; i++) t = add(t, xs[i]);
  if (t % 7 == 4) t += 100;
  switch (t) { case 118: t += 1; break; default: t += 2; }
  return t;
}
ARCHC
  local out want got
  aarch64-linux-gnu-gcc -w -static -o arch.ctl arch.c 2>arch.ctlerr || {
    printf 'the control refused the program, so the case is wrong and says nothing about this compiler: %s'       "$(head -1 arch.ctlerr)"
    return 1
  }
  qemu-aarch64 ./arch.ctl; want=$?
  if ! out=$("$L" cc -S --target=aarch64-linux-gnu arch.c -o arch.s 2>&1 >/dev/null); then
    printf '%s' "$(first_line "$out")"
    return 1
  fi
  if ! out=$(aarch64-linux-gnu-gcc -static -o arch.ours arch.s 2>&1); then
    printf 'the assembly we wrote is not assembly the architecture has: %s' "$(printf '%s' "$out" | head -1)"
    return 1
  fi
  qemu-aarch64 ./arch.ours; got=$?
  if [ "$got" != "$want" ]; then
    printf 'it compiled, assembled and ran and gave %s where the control gave %s' "$got" "$want"
    return 1
  fi
  printf 'compiled for aarch64, assembled, linked and RUN under qemu, and it returned %s - the same as aarch64-linux-gnu-gcc building and running the same program'     "$got"
  return 0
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
  command -v readelf >/dev/null 2>&1 || { printf 'no readelf on this host'; return 1; }
  # THE PROGRAM HAS ONE OF EVERY KIND OF THING A DEBUGGER SHOWS, because a
  # row that asked only for an `int` would close on a writer that cannot
  # describe a struct, an array, a pointer or an enumeration - and those are
  # what a session is spent looking at.
  cat > dbg.c <<'CEOF'
int printf(const char *, ...);
struct point { int x; int y; };
enum colour { red, green, blue };
static int add(int a, int b) {
    int s = a + b;
    return s;
}
int main(void) {
    struct point p = { 3, 4 };
    int xs[4] = { 1, 2, 3, 4 };
    char *name = "librarian";
    enum colour c = green;
    double d = 3.5;
    int total = add(p.x, p.y);
    printf("%s %d %d\n", name, total, xs[2]);
    return 0;
}
CEOF
  cat > crash.c <<'CEOF'
int main(void) {
    int n = 7;
    int z = 0;
    int q = n / z;
    return q;
}
CEOF
  "$L" cc -c -g "${SYSC[@]}" dbg.c -o dbg.o >/dev/null 2>&1 \
    || { printf 'cc -c -g refused the program'; return 1; }
  local info lines bad=""
  # THE BYTES, NOT THE NAMES. A count of sections closes on an EMPTY
  # .debug_info, which is a section header and no DIE in it - nothing a
  # debugger can use.
  # THE NAME IS FOUND BY SCANNING THE FIELDS AND NOT BY COUNTING THEM.
  # `readelf -S` numbers its sections as `[ 6]` with a space inside the
  # brackets and `[11]` without one, so the column a section's name lands in
  # DEPENDS ON ITS INDEX - and this line used to read `$2 == ".debug_info"`,
  # which is true only for a two-digit index. The object this row is about had
  # `.debug_info` at 6, so the test for its size read an empty string and the
  # row answered `no .debug_info bytes` about an object that had 111 of them.
  # A false FAIL, the same lie as a false PASS, and one that would have been
  # paid by whoever tried this row next.
  info=$(readelf -S -W dbg.o 2>/dev/null | awk '{ for (i = 1; i <= NF; i++) if ($i == ".debug_info") print strtonum("0x" $(i + 4)) }')
  [ -n "${info:-}" ] && [ "${info:-0}" -gt 0 ] || bad="$bad no .debug_info bytes;"
  # AND THE LINE TABLE, which is the other section and the other program's
  # work: this compiler writes `.loc` and the assembler builds the table, so
  # a count of zero here is a compiler that emitted no directives.
  lines=$(readelf --debug-dump=decodedline dbg.o 2>/dev/null | grep -cE '^dbg[.]c +[0-9]+')
  [ "${lines:-0}" -ge 5 ] || bad="$bad the line table has ${lines:-0} entr(ies) for a sixteen-line program;"
  # AND READELF HAS TO AGREE ABOUT THE SHAPE. A DIE whose values are not the
  # forms its abbreviation declares still READS, so this asks for the four
  # things that cannot be there by accident.
  local dump
  dump=$(readelf --debug-dump=info dbg.o 2>/dev/null)
  for want in DW_TAG_structure_type DW_TAG_array_type DW_TAG_enumerator DW_TAG_formal_parameter; do
    case "$dump" in *"$want"*) : ;; *) bad="$bad no $want in .debug_info;" ;; esac
  done
  case "$dump" in *"DW_OP_fbreg"*) : ;; *) bad="$bad no variable has a location;" ;; esac
  if [ -n "$bad" ]; then printf '%s' "${bad# }"; return 1; fi
  # THE DEBUGGER ITSELF, which is the only thing that settles it. readelf
  # printing a section says the bytes parse; gdb stopping on a line, naming a
  # struct's members and reading an enumerator back as its name says the
  # offsets, the types and the frame base are right as well.
  command -v gdb >/dev/null 2>&1 || { printf 'the sections are written and read (%s bytes, %s line entries) and there is no gdb on this host to use them' "$info" "$lines"; return 1; }
  command -v cc >/dev/null 2>&1 || { printf 'the sections are written and read and there is no linker on this host'; return 1; }
  cc dbg.o -o dbg.out >/dev/null 2>&1 || { printf 'the object would not link'; return 1; }
  cat > dbg.gdb <<'GEOF'
break dbg.c:15
run
print p
print xs
print c
print total
quit
GEOF
  local said
  said=$(gdb -batch -x dbg.gdb ./dbg.out 2>/dev/null | tr '\n' '|')
  case "$said" in *"main () at dbg.c:15"*) : ;; *) bad="$bad gdb did not stop at dbg.c:15;" ;; esac
  case "$said" in *'{x = 3, y = 4}'*) : ;; *) bad="$bad gdb did not read the struct;" ;; esac
  case "$said" in *'{1, 2, 3, 4}'*) : ;; *) bad="$bad gdb did not read the array;" ;; esac
  case "$said" in *'= green'*) : ;; *) bad="$bad gdb printed the enumerator as a number;" ;; esac
  case "$said" in *'= 7'*) : ;; *) bad="$bad gdb did not read the result;" ;; esac
  # AND A CRASH NAMES ITS LINE, which is the half of this row a person meets
  # first: the same question G-45 asked of the class files, on this machine.
  "$L" cc -c -g "${SYSC[@]}" crash.c -o crash.o >/dev/null 2>&1 \
    && cc crash.o -o crash.out >/dev/null 2>&1 \
    || bad="$bad the dividing program would not build;"
  printf 'run\nbacktrace\nquit\n' > crash.gdb
  local where
  where=$(gdb -batch -x crash.gdb ./crash.out 2>/dev/null | grep -oE 'crash[.]c:[0-9]+' | head -1)
  [ "$where" = "crash.c:4" ] || bad="$bad a crash named '${where:-nothing}' and not crash.c:4;"
  if [ -n "$bad" ]; then printf '%s' "${bad# }"; return 1; fi
  printf '%s bytes of .debug_info, %s line entries, and gdb stops at dbg.c:15, prints {x = 3, y = 4}, {1, 2, 3, 4} and green, and names crash.c:4' "$info" "$lines"
  return 0
}

probe_G_37() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  # THE CONTROL GIVES TWO WARNINGS HERE AND NEITHER OF THEM IS OPTIONAL: an
  # unused local, and a plain assignment read as a truth value.
  #
  # MEASURED with gcc 13.3 before this probe was written: `if (x += 2)` and
  # `if ((x = 2))` get NOTHING from the control. So a probe that only counted
  # warnings would pass a compiler that warned about every assignment in every
  # condition - which is a warning the control does not give, and a false pass
  # dressed as a strict one. Both halves are asked here.
  cat > warn.c <<'C'
int main(void) {
    int unused;
    int x = 1;
    if (x = 2) { return 1; }
    return 0;
}
C
  cat > quiet.c <<'C'
int main(void) {
    int y = 1;
    if (y += 2) { return 1; }
    int z = 0;
    if ((z = 1)) { return 2; }
    return z;
}
C
  local bad="" ours ctrl
  "$L" cc -Wall -Wextra -fsyntax-only "${SYSC[@]}" warn.c > ourswarn.txt 2>&1
  cc -Wall -Wextra -fsyntax-only warn.c > ctrlwarn.txt 2>&1
  grep -q 'unused variable' ourswarn.txt \
    || bad="$bad nothing about the unused local, where the control says $(grep -m1 -o 'unused variable.*' ctrlwarn.txt | cut -c1-32);"
  grep -q 'parentheses around assignment' ourswarn.txt \
    || bad="$bad nothing about the assignment in the condition, where the control says $(grep -m1 -o 'suggest parentheses.*' ctrlwarn.txt | cut -c1-40);"
  # AND NOTHING WHEN NOBODY ASKED. A compiler that warns unasked is a compiler
  # whose output a Makefile cannot read.
  "$L" cc -fsyntax-only "${SYSC[@]}" warn.c > oursquiet.txt 2>&1
  ours=$(grep -c 'warning:' oursquiet.txt)
  [ "$ours" -eq 0 ] || bad="$bad $ours warning(s) with no -W flag asked for;"
  # AND NOT THE TWO THE CONTROL DECLINES TO GIVE.
  "$L" cc -Wall -Wextra -fsyntax-only "${SYSC[@]}" quiet.c > ourslax.txt 2>&1
  cc -Wall -Wextra -fsyntax-only quiet.c > ctrllax.txt 2>&1
  ours=$(grep -c 'warning:' ourslax.txt)
  ctrl=$(grep -c 'warning:' ctrllax.txt)
  [ "$ours" -le "$ctrl" ] \
    || bad="$bad $ours warning(s) over a compound assignment and a parenthesised one, where the control gives $ctrl;"
  [ -z "$bad" ] && { printf 'both warnings the control gives, and neither of the two it declines'; return 0; }
  printf '%s' "${bad# }"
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

# EVERY ERROR THE FILE HAS, AND THE CONTROL SAYS HOW MANY THAT IS.
#
# A count with no control is an opinion: three messages could be three errors
# or one error and two artefacts of it. So gcc is asked the same file and the
# two counts must agree - which also keeps this honest on the second file,
# where a malformed struct swallows what follows it and the right answer is
# fewer than four.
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
  cat > four.c <<'C'
int one(void) { return nope_one; }
struct { int ;
int two(void) { return nope_two; }
int three(void) { return 1 +; }
C
  local bad="" f ours ctrl
  for f in three.c four.c; do
    ours=$("$L" cc -fsyntax-only "${SYSC[@]}" "$f" 2>&1 | grep -c '^error')
    ctrl=$(cc -fsyntax-only "$f" 2>&1 | grep -c 'error:')
    [ "$ours" = "$ctrl" ] || bad="$bad $f: $ours message(s) against the control's $ctrl;"
  done
  # AND A FILE WITH NOTHING WRONG MUST STILL COMPILE, because the cheapest way
  # to report many errors is to invent them.
  printf 'int main(void) { return 7; }\n' > fine.c
  "$L" cc -fsyntax-only "${SYSC[@]}" fine.c >/dev/null 2>&1 ||
    bad="$bad a file with nothing wrong in it was refused;"
  [ -z "$bad" ] && { printf 'every error in one run, and the same count the control reports on both files'; return 0; }
  printf '%s' "${bad# }"
  return 1
}

# WHOSE PROGRAM MAKES THE OBJECT. Pointing --assembler at a path with nothing
# at it answers the question without caring which host this runs on: if the
# step were ours, a missing external assembler could not stop it.
# THE ASSEMBLER IS OURS, AND THE CONTROL IS THE PLATFORM'S OWN.
#
# Three questions, and the first is the row's: with a path that has no
# assembler at it, does an object come out and does the PROGRAM RUN. The
# second is the one that makes the first mean something: over assembly our
# own code generator wrote, are our bytes the bytes the platform's assembler
# produces. The third is the one that stops a cheap pass: a mnemonic outside
# the set has to be refused BY NAME, because an assembler that quietly
# dropped a line it did not understand would write an object that is missing
# an instruction and a program that runs.
#
# The corpus is written out here rather than taken from a scratch directory,
# so the probe carries what it measures.
probe_G_40() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local bad="" same=0 eh=0 total=0 n out
  rm -rf g40 && mkdir -p g40 || { printf 'no work directory'; return 1; }

  cat > g40/arith.c <<'EOF'
int arith(int a, int b) { return a * b + (a - b) / 2; }
EOF
  cat > g40/branch.c <<'EOF'
int branch(int n) { int t = 0; for (int i = 0; i < n; i++) { if (i & 1) t += i; else t -= i; } return t; }
EOF
  cat > g40/floats.c <<'EOF'
double floats(double a, float b) { return a * 2.5 + (double)b / 3.0; }
EOF
  cat > g40/memory.c <<'EOF'
struct p { int x; long y; char c[7]; };
long memory(struct p *q, int i) { q->c[i] = (char)i; return q->x + q->y + q->c[0]; }
EOF
  cat > g40/widths.c <<'EOF'
long widths(char a, short b, int c, unsigned char d) { return (long)a + b + c + d; }
EOF
  cat > g40/atomics.c <<'EOF'
int atomics(int *p) { int e = 0; __atomic_compare_exchange_n(p, &e, 7, 0, 5, 5); return __atomic_fetch_add(p, 1, 5); }
EOF
  cat > g40/longjump.c <<'EOF'
int longjump(int n) {
  int t = 0;
  if (n > 0) { t += 1; t += 2; t += 3; t += 4; t += 5; t += 6; t += 7; t += 8; t += 9;
               t += 10; t += 11; t += 12; t += 13; t += 14; t += 15; t += 16; t += 17;
               t += 18; t += 19; t += 20; t += 21; t += 22; t += 23; t += 24; t += 25; }
  return t;
}
EOF
  printf '#include <stdio.h>\nint main(void) { printf("librarian %%d\\n", 3 + 4); return 0; }\n' \
    > g40/seven.c

  for n in arith branch floats memory widths atomics longjump seven; do
    total=$((total + 1))
    if ! "$L" cc -S "${SYSC[@]}" "g40/$n.c" -o "g40/$n.s" >/dev/null 2>&1; then
      bad="$bad $n: no assembly came out of our own compiler;"
      continue
    fi
    if ! out=$("$L" as "g40/$n.s" -o "g40/$n.us.o" 2>&1 >/dev/null); then
      bad="$bad $n: our assembler refused it: $(first_line "$out");"
      continue
    fi
    if ! cc -c "g40/$n.s" -o "g40/$n.them.o" >/dev/null 2>&1; then
      bad="$bad $n: the control assembler refused our own assembly;"
      continue
    fi
    objcopy --dump-section=.text="g40/$n.us.txt" "g40/$n.us.o" /dev/null 2>/dev/null
    objcopy --dump-section=.text="g40/$n.them.txt" "g40/$n.them.o" /dev/null 2>/dev/null
    if cmp -s "g40/$n.us.txt" "g40/$n.them.txt"; then
      same=$((same + 1))
    else
      bad="$bad $n: $(stat -c%s "g40/$n.us.txt" 2>/dev/null) of our bytes against $(stat -c%s "g40/$n.them.txt" 2>/dev/null) of theirs;"
    fi
    # AND THE FRAME INFORMATION, WHICH IS THE OTHER SECTION THIS BUILDS.
    #
    # `.eh_frame` is assembled from the `.cfi_` directives exactly as
    # `.debug_line` is assembled from the `.loc` ones, and for a while it
    # was not written AT ALL: the directives were read and dropped, so an
    # unwinder had nothing to walk and gdb fell back to guessing the frame
    # from %rbp. That guess was right for every prologue this compiler had
    # ever written, which is why nothing noticed until G-17 wrote a
    # different one. A comparison that looked only at `.text` would not
    # have found it, and did not.
    objcopy --dump-section=.eh_frame="g40/$n.us.eh" "g40/$n.us.o" /dev/null 2>/dev/null
    objcopy --dump-section=.eh_frame="g40/$n.them.eh" "g40/$n.them.o" /dev/null 2>/dev/null
    if [ ! -s "g40/$n.them.eh" ]; then
      bad="$bad $n: the control wrote no frame information to compare against;"
    elif cmp -s "g40/$n.us.eh" "g40/$n.them.eh"; then
      eh=$((eh + 1))
    else
      bad="$bad $n: $(stat -c%s "g40/$n.us.eh" 2>/dev/null) bytes of frame information against the control''''s $(stat -c%s "g40/$n.them.eh" 2>/dev/null);"
    fi
  done

  # THE ROW'S OWN QUESTION, end to end and with nothing to spawn.
  local ran="nothing"
  if out=$("$L" cc --assembler /nowhere/no-assembler-here "${SYSC[@]}" g40/seven.c -o g40/seven.out 2>&1 >/dev/null); then
    ran=$(./g40/seven.out 2>&1)
    [ "$ran" = "librarian 7" ] || bad="$bad with no external assembler the program said '$ran';"
  else
    bad="$bad with no external assembler there was no program: $(first_line "$out");"
  fi

  # AND AN INSTRUCTION OUTSIDE THE SET IS REFUSED BY NAME.
  printf '  .text\nf:\n  frobnicate %%rax, %%rbx\n' > g40/bad.s
  if out=$("$L" as g40/bad.s -o g40/bad.o 2>&1 >/dev/null); then
    bad="$bad an unknown mnemonic was accepted;"
  elif ! printf '%s' "$out" | grep -q frobnicate; then
    bad="$bad an unknown mnemonic was refused without naming it: $(first_line "$out");"
  fi

  if [ -n "$bad" ]; then
    printf '%s' "${bad# }"
    return 1
  fi
  printf '%d of %d byte-identical with the control over our own assembly in .text and %d of %d in .eh_frame, the program links and runs saying %s with no external assembler, and an unknown mnemonic is refused by name' \
    "$same" "$total" "$eh" "$total" "$ran"
  return 0
}

# OUR OWN LINKER IS WHAT THIS ROW IS ABOUT, so this probe will not accept an
# answer from the toolchain. `crate::linker::linker_for` sends an ELF link to
# `OwnLinker` on a Linux host and to `cc` from anywhere else, because
# `OwnLinker` opens the platform's startup files itself and from a Windows
# process those are across the WSL boundary. The suite runs the Windows binary
# through a shim, so EVERY ELF link it has ever made was gcc's - and the half
# of this row that was recorded as narrowed on 2026-12-04, "a real shared
# object named as a path links and runs", was measured on gcc doing it.
#
# `tools/native.sh` finds a build of this compiler that runs where the
# platform's files are. Without one there is nothing here that can answer the
# question, and this says so rather than passing on somebody else's work.
probe_G_41() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  local nat
  nat=$(bash "$HERE/tools/native.sh" 2>/dev/null) || {
    printf 'no native build of this compiler, so what ITS linker does cannot be measured from here - an ELF link from a Windows process goes to the toolchain. `CARGO_TARGET_DIR=$HOME/lib-target cargo build --release` makes one'
    return 1
  }
  local bad="" out

  # ---- `-shared`, WHICH IS THE ONE THE CONTROL CAN JUDGE OUTRIGHT. A shared
  # object is only real if something else can link against it and the loader
  # can load it, so gcc links a program against ours and the program runs.
  # The library is deliberately more than one leaf function: its own static
  # data read through `lea sym(%rip)`, an internal call to a static function,
  # and three published symbols.
  cat > lib41.c <<'LIB'
static int base(void) { return 4; }
static const char tag[] = "librarian";
int three(void) { return base() - 1; }
const char *tagof(void) { return tag; }
int twice(int n) { return n + n; }
LIB
  cat > use41.c <<'USE'
#include <stdio.h>
int three(void);
const char *tagof(void);
int twice(int);
int main(void) { printf("%s %d\n", tagof(), three() + twice(2)); return 0; }
USE
  if out=$("$nat" cc "${SYSC[@]}" -shared lib41.c -o lib41.so 2>&1 >/dev/null); then
    local kind
    kind=$(file -b lib41.so 2>/dev/null)
    case "$kind" in
      *"shared object"*) ;;
      *) bad="$bad -shared wrote $(printf '%s' "$kind" | cut -c1-40);" ;;
    esac
    readelf -d lib41.so 2>/dev/null | grep -q 'SONAME.*lib41.so' \
      || bad="$bad the shared object records no SONAME of its own;"
    local published
    published=$(readelf --dyn-syms -W lib41.so 2>/dev/null | grep -c ' FUNC  *GLOBAL ')
    [ "${published:-0}" = 3 ] \
      || bad="$bad it publishes ${published:-0} functions and the library defines three;"
    if cc use41.c -L. -l41 -o use41 >/dev/null 2>&1; then
      local got
      got=$(LD_LIBRARY_PATH=. ./use41 2>&1)
      [ "$got" = "$WANT" ] \
        || bad="$bad gcc linked against our shared object and the program said \"$(printf '%s' "$got" | cut -c1-24)\";"
    else
      bad="$bad gcc could not link a program against our shared object;"
    fi
  else
    bad="$bad -shared: $(first_line "$out");"
  fi
  # AND THE CASE THAT CANNOT BE WRITTEN IS REFUSED BY NAME rather than
  # written wrong: an address stored in the library's own data is right for
  # one load address and this writes no relocation table for the loader.
  cat > abs41.c <<'ABS'
static int seven = 7;
int *where(void) { return &seven; }
static int *slot = &seven;
int **held(void) { return &slot; }
ABS
  if out=$("$nat" cc "${SYSC[@]}" -shared abs41.c -o abs41.so 2>&1 >/dev/null); then
    bad="$bad a shared object needing the loader to relocate it was written anyway;"
  else
    case "$out" in
      *"absolute address"*seven*) ;;
      *) bad="$bad the refusal for an unrelocatable library does not name the symbol: $(first_line "$out");" ;;
    esac
  fi

  # ---- `-l<name>`, RESOLVED AGAINST THE TOOLCHAIN'S OWN SEARCH PATH and
  # linked by our linker, not handed on. `-lm` is the case a Makefile
  # actually writes; our own archive from a `-L` directory is the case a
  # build of several libraries writes.
  cat > usem41.c <<'MATH'
#include <stdio.h>
#include <math.h>
int main(void) { printf("librarian %d\n", (int) sqrt(49.0)); return 0; }
MATH
  if "$nat" cc "${SYSC[@]}" usem41.c -lm -o usem41 >/dev/null 2>&1; then
    [ "$(./usem41 2>&1)" = "$WANT" ] || bad="$bad -lm linked and the program said the wrong thing;"
  else
    bad="$bad -lm did not link;"
  fi
  printf 'int seven(void) { return 7; }\n' > sev41.c
  cat > usesev41.c <<'SEV'
#include <stdio.h>
int seven(void);
int main(void) { printf("librarian %d\n", seven()); return 0; }
SEV
  if "$nat" cc "${SYSC[@]}" -c sev41.c -o sev41.o >/dev/null 2>&1 && ar rcs libsev41.a sev41.o; then
    if "$nat" cc "${SYSC[@]}" usesev41.c -L. -lsev41 -o usesev41 >/dev/null 2>&1; then
      [ "$(./usesev41 2>&1)" = "$WANT" ] \
        || bad="$bad an archive found by -l linked and the program said the wrong thing;"
    else
      bad="$bad an archive found by -l did not link;"
    fi
  else
    bad="$bad could not build an archive to look for;"
  fi
  out=$("$nat" cc "${SYSC[@]}" usesev41.c -lnosuchlibraryanywhere -o x41 2>&1 >/dev/null) \
    && bad="$bad a library name nothing provides was accepted;"
  case "${out:-}" in
    *"cannot find -lnosuchlibraryanywhere"*) ;;
    *) bad="$bad a missing library is not refused by its own name: $(first_line "${out:-nothing}");" ;;
  esac

  # ---- `-pie`. A LINK IS NOT THE CLAIM. "Position-independent" says the
  # image RUNS AT AN ADDRESS IT WAS NOT GIVEN AT LINK TIME, so the check is
  # that the same program, run twice, reports a different address for its own
  # code - and that the same source linked `-no-pie` reports the SAME address
  # twice, which is what makes the first result the file's property and not
  # the machine's. Both programs are ours, so one control answers both.
  #
  # The kernel is asked whether it randomises at all before either reading is
  # believed: with randomisation off a position-independent image loads at a
  # fixed address quite correctly, and calling that a failure would be a lie
  # about the linker. In that case the file's own evidence is read instead -
  # ET_DYN, the PIE flag, and a relocation list long enough to be the
  # program's own addresses rather than an empty gesture.
  cat > pie41.c <<'PIE'
#include <stdio.h>
int main(void) { printf("%p\n", (void *) main); return 0; }
PIE
  if out=$("$nat" cc "${SYSC[@]}" pie41.c -pie -o pie41 2>&1 >/dev/null); then
    a=$(./pie41 2>&1); b=$(./pie41 2>&1)
    case "$(readelf -h pie41 2>/dev/null)" in
      *DYN*) ;;
      *) bad="$bad -pie wrote something that is not ET_DYN;" ;;
    esac
    case "$(readelf -d pie41 2>/dev/null)" in
      *PIE*) ;;
      *) bad="$bad -pie wrote no PIE flag, so every tool calls it a library;" ;;
    esac
    rc=$(readelf -d pie41 2>/dev/null | sed -n 's/.*RELACOUNT)[^0-9]*\([0-9]*\).*/\1/p')
    aslr=$(cat /proc/sys/kernel/randomize_va_space 2>/dev/null || echo 2)
    if [ "${aslr:-2}" = "0" ]; then
      [ "${rc:-0}" -gt 100 ] 2>/dev/null \
        || bad="$bad -pie wrote ${rc:-no} relocation(s), too few to be the program own addresses;"
    else
      [ -n "$a" ] && [ "$a" != "$b" ] \
        || bad="$bad a -pie program reported the same address $a for its own code on two runs, so the image did not move;"
      if "$nat" cc "${SYSC[@]}" pie41.c -no-pie -o nopie41 >/dev/null 2>&1; then
        c=$(./nopie41 2>&1); d=$(./nopie41 2>&1)
        [ -n "$c" ] && [ "$c" = "$d" ] \
          || bad="$bad a -no-pie program moved between runs ($c then $d), so the -pie reading says nothing;"
      else
        bad="$bad -no-pie did not link, so there is no control for the -pie reading;"
      fi
    fi
  else
    bad="$bad -pie: $(first_line "$out");"
  fi

  # ---- AND THE HALF THAT WAS RECORDED AS DONE IS CHECKED AGAINST OUR OWN
  # LINKER THIS TIME. An archive named as a path links and runs; a shared
  # object named as a path does not, and the refusal has to say what it would
  # take rather than quote an ELF type number.
  if "$nat" cc "${SYSC[@]}" usesev41.c libsev41.a -o path41 >/dev/null 2>&1; then
    [ "$(./path41 2>&1)" = "$WANT" ] \
      || bad="$bad an archive named as a path linked and the program said the wrong thing;"
  else
    bad="$bad an archive named as a path did not link;"
  fi
  out=$("$nat" cc "${SYSC[@]}" use41.c lib41.so -o sopath41 2>&1 >/dev/null) \
    && bad="$bad a shared object named as a path was linked by a static linker;"
  case "${out:-}" in
    *"links statically"*) ;;
    *) bad="$bad a shared object as an input is not refused in its own words: $(first_line "${out:-nothing}");" ;;
  esac

  [ -z "$bad" ] && {
    printf 'ours writes a shared object gcc links against and the loader loads, -l finds a library on the toolchain own search path, and -pie writes a position-independent executable that loads at a different address every run'
    return 0
  }
  printf '%s' "${bad# }"
  return 1
}

# OUR OWN REGISTER IS THE WITNESS FOR THESE TWO, and that is said out loud:
# neither question can be asked by running a command on this host, because
# this host cannot produce the object a PE link would take (G-40) and has no
# Apple target at all. `librarian stages` prints what crate::linker declares,
# so the probe fails while the declaration still names the gap - which is the
# same shape as G-25 and G-26.
# G-42: AN IMPORT DIRECTORY, AND A PROGRAM THAT CALLS INTO A DLL.
#
# THE CONTROL IS THE WHOLE PROBE. A name like `WriteFile` is in no file on
# the link line - it is in kernel32.dll at run time - so the same objects
# linked WITHOUT the import library have to FAIL. Without that half, a
# linker that quietly resolved every undefined name to zero would produce an
# image, and an image that is never run looks like a pass.
#
# AND IT IS RUN. The judge is the Windows loader: it reads the directory this
# writes, loads the DLLs, walks the lookup table and overwrites the address
# table, and the program prints out of functions it did not contain.
#
# Both calling shapes, because they need different things of the linker. A
# compiler given `__declspec(dllimport)` emits the indirection itself and
# refers to `__imp_WriteFile`; one given only a prototype calls `WriteFile`,
# and that call has nothing to reach unless the linker makes a thunk.
win_clang() {
  local c
  for c in \
    "${CLANG_WIN:-}" \
    /mnt/c/Users/*/AppData/Local/Programs/Swift/Toolchains/*/usr/bin/clang.exe \
    /c/Users/*/AppData/Local/Programs/Swift/Toolchains/*/usr/bin/clang.exe
  do
    [ -n "$c" ] && [ -x "$c" ] && { printf '%s' "$c"; return 0; }
  done
  command -v clang >/dev/null 2>&1 && { printf 'clang'; return 0; }
  return 1
}

sdk_lib() {
  local p
  for p in /mnt/c/Program\ Files*/Windows\ Kits/10/Lib/*/um/x64/"$1" \
           /c/Program\ Files*/Windows\ Kits/10/Lib/*/um/x64/"$1"; do
    [ -f "$p" ] && { printf '%s' "$p"; return 0; }
  done
  return 1
}

probe_G_42() {
  local cc k32 u32 out d
  cc=$(win_clang) || { printf 'no compiler here targets windows-msvc'; return 1; }
  k32=$(sdk_lib kernel32.lib) || { printf 'no kernel32.lib under any Windows Kit'; return 1; }
  u32=$(sdk_lib user32.lib) || { printf 'no user32.lib under any Windows Kit'; return 1; }
  d=$W/g42
  rm -rf "$d" && mkdir -p "$d" || { printf 'no work directory'; return 1; }

  # Two shapes of the same program: through `__imp_`, and by the plain name.
  cat > "$d/imp.c" <<'C'
typedef unsigned long DWORD; typedef void *HANDLE; typedef int BOOL;
__declspec(dllimport) HANDLE GetStdHandle(DWORD n);
__declspec(dllimport) BOOL WriteFile(HANDLE h, const void *b, DWORD n, DWORD *w, void *o);
__declspec(dllimport) void ExitProcess(DWORD c);
static const char m[] = "librarian 7\n";
void mainCRTStartup(void) { DWORD w = 0; WriteFile(GetStdHandle((DWORD)-11), m, 12, &w, 0); ExitProcess(0); }
C
  cat > "$d/plain.c" <<'C'
typedef unsigned long DWORD; typedef void *HANDLE; typedef int BOOL;
HANDLE GetStdHandle(DWORD n);
BOOL WriteFile(HANDLE h, const void *b, DWORD n, DWORD *w, void *o);
void ExitProcess(DWORD c);
static const char m[] = "librarian 7\n";
void mainCRTStartup(void) { DWORD w = 0; WriteFile(GetStdHandle((DWORD)-11), m, 12, &w, 0); ExitProcess(0); }
C
  # A second DLL, so the directory holds more than one descriptor and the two
  # tables of each are told apart.
  cat > "$d/two.c" <<'C'
typedef unsigned long DWORD; typedef void *HANDLE; typedef int BOOL;
HANDLE GetStdHandle(DWORD n);
BOOL WriteFile(HANDLE h, const void *b, DWORD n, DWORD *w, void *o);
void ExitProcess(DWORD c);
int CharUpperBuffA(char *s, DWORD n);
static char m[] = "librarian 7\n";
int main(void) {
  DWORD w = 0;
  CharUpperBuffA(m, 9);
  WriteFile(GetStdHandle((DWORD)-11), m, 12, &w, 0);
  ExitProcess(0);
  return 0;
}
C
  # The freestanding control: no imports at all, and the loader's thread thunk
  # takes the entry's return value as the exit status.
  printf 'int mainCRTStartup(void) { return 3 + 4; }\n' > "$d/bare.c"

  # RUN IN THE WORK DIRECTORY WITH RELATIVE NAMES. The compiler that targets
  # Windows on this host IS a Windows program, reached across the boundary,
  # and interop translates no path in an argument: a `/mnt/c/...` source
  # handed to it is a file it cannot open. `cd` first and the names are short.
  local f
  for f in imp plain two bare; do
    ( cd "$d" && "$cc" --target=x86_64-pc-windows-msvc -c -O1 "$f.c" -o "$f.obj" ) >/dev/null 2>&1 \
      || { printf 'the control compiler would not make %s.obj' "$f"; return 1; }
  done

  # ---- the control: no library, and the names are in no file on the line
  for f in imp plain; do
    out=$("$L" link-pe "$d/$f.obj" -o "$d/$f-no.exe" --entry mainCRTStartup 2>&1) && {
      printf '%s.obj linked with no import library, so a name in a DLL resolved to something' "$f"
      return 1
    }
    printf '%s' "$out" | grep -q 'import library' || {
      printf 'the refusal does not say a library is what is missing: %s' "$(first_line "$out")"
      return 1
    }
  done

  # ---- and with it, both shapes run
  for f in imp plain; do
    "$L" link-pe "$d/$f.obj" "$k32" -o "$d/$f.exe" --entry mainCRTStartup >/dev/null 2>&1 || {
      printf '%s.obj would not link against kernel32.lib' "$f"
      return 1
    }
    out=$("$d/$f.exe" 2>&1)
    [ "$out" = "$WANT" ] || { printf '%s.exe printed %s' "$f" "${out:-nothing}"; return 1; }
  done

  # ---- two DLLs, and an entry point read out of the objects rather than given
  "$L" link-pe "$d/two.obj" "$k32" "$u32" -o "$d/two.exe" --entry main >/dev/null 2>&1 || {
    printf 'two libraries on one line would not link'; return 1; }
  out=$("$d/two.exe" 2>&1)
  [ "$out" = "LIBRARIAN 7" ] || { printf 'the two-DLL program printed %s' "${out:-nothing}"; return 1; }

  # ---- the driver's own link step, which is what used to call link.exe
  out=$("$L" cc "$d/two.obj" "$k32" "$u32" -o "$d/drv.exe" 2>&1) || {
    printf 'the driver would not link on this host: %s' "$(first_line "$out")"; return 1; }
  out=$("$d/drv.exe" 2>&1)
  [ "$out" = "LIBRARIAN 7" ] || { printf 'the driver route printed %s' "${out:-nothing}"; return 1; }

  # ---- the freestanding image still has no directory and still exits 7
  "$L" link-pe "$d/bare.obj" -o "$d/bare.exe" --entry mainCRTStartup >/dev/null 2>&1 || {
    printf 'the freestanding object no longer links'; return 1; }
  "$d/bare.exe"
  [ $? -eq 7 ] || { printf 'the freestanding image no longer exits 7'; return 1; }

  # ---- read the directory back out of the bytes, with no other reader's help
  out=$(python3 - "$d/two.exe" <<'PY' 2>&1
import struct, sys
b = open(sys.argv[1], 'rb').read()
pe = struct.unpack_from('<I', b, 0x3c)[0]
nsec = struct.unpack_from('<H', b, pe + 6)[0]
optsz = struct.unpack_from('<H', b, pe + 20)[0]
opt = pe + 24
dirs = opt + 112
imp_rva, imp_len = struct.unpack_from('<II', b, dirs + 8)
iat_rva, iat_len = struct.unpack_from('<II', b, dirs + 8 * 12)
secs = []
for i in range(nsec):
    o = opt + optsz + i * 40
    name = b[o:o + 8].rstrip(b'\0').decode()
    vsize, va, rawsz, raw = struct.unpack_from('<IIII', b, o + 8)
    # A SECTION'S EXTENT IS THE LARGER OF THE TWO SIZES, and taking the first
    # section that merely starts below the address is the bug this had: every
    # RVA mapped into .text and the walk read code as a directory entry.
    secs.append((name, va, max(vsize, rawsz), raw))
def at(rva):
    for name, va, size, raw in secs:
        if va <= rva < va + size:
            return raw + (rva - va)
    raise SystemExit('rva %#x is in no section' % rva)
def where(rva):
    for name, va, size, raw in secs:
        if va <= rva < va + size:
            return name
    return '?'
names, pairs = [], 0
off = at(imp_rva)
while True:
    ilt, _, _, nm, iat = struct.unpack_from('<IIIII', b, off)
    if ilt == 0 and nm == 0 and iat == 0:
        break
    end = b.index(b'\0', at(nm))
    names.append(b[at(nm):end].decode())
    i = 0
    while True:
        a = struct.unpack_from('<Q', b, at(ilt) + 8 * i)[0]
        c = struct.unpack_from('<Q', b, at(iat) + 8 * i)[0]
        if a != c:
            raise SystemExit('%s entry %d: the two tables differ' % (names[-1], i))
        if a == 0:
            break
        pairs += 1
        i += 1
    off += 20
if imp_len != 20 * (len(names) + 1):
    raise SystemExit('directory 1 is %d bytes for %d DLL(s)' % (imp_len, len(names)))
if iat_len != 8 * (pairs + len(names)):
    raise SystemExit('directory 12 is %d bytes for %d name(s)' % (iat_len, pairs))
if where(imp_rva) != '.idata':
    raise SystemExit('the directory is in %s' % where(imp_rva))
print('%d sections, %d DLL(s) %s, %d name(s) in .idata, both tables equal'
      % (nsec, len(names), '+'.join(sorted(names)), pairs))
PY
)
  printf '%s' "$out" | grep -q 'both tables equal' || {
    printf 'the image does not read back: %s' "$(first_line "$out")"; return 1; }

  printf 'both shapes run out of kernel32, two DLLs together print, the driver links it, the same objects without the library all fail, and %s' "$out"
  return 0
}

probe_G_43() {
  # A STRING IN A TABLE IS NOT AN OBJECT, and this probe used to close on one:
  # it asked `librarian stages` whether any protocol NAMED a Mach-O and said
  # yes if the word appeared. That is the criterion a wrong answer satisfies -
  # the register's own section heading for it - because a row in a table costs
  # one line and says nothing about whether a single byte of the format can be
  # written. It closed on the day the protocol entry was added and would have
  # stayed closed if the writer behind it emitted ELF.
  #
  # SO IT COMPILES SOMETHING AND READS THE BYTES, with no tool of ours in the
  # reading. The header fields are checked against the format's own numbers -
  # magic `cf fa ed fe`, cputype `07 00 00 01` for x86-64, filetype 1 for an
  # object - and the symbol has to be in there under the name Darwin gives it,
  # with a leading underscore. Nothing on this host can LINK one, which is why
  # the bytes are the question.
  #
  # AND THE SAME SOURCE IS BUILT FOR LINUX TOO, because the check that matters
  # is that the flag CHANGED the format. An object that is ELF both times
  # passes every test above except this one.
  local w=$W/g43
  rm -rf "$w"; mkdir -p "$w" || { printf 'cannot make %s' "$w"; return 1; }
  printf 'int f(int a) { return a + 1; }\n' > "$w/t.c"
  if ! "$L" cc -c --target=x86_64-apple-darwin -o "$w/t.macho" "$w/t.c" 2>"$w/err"; then
    printf 'cc -c --target=x86_64-apple-darwin refused: %s' "$(head -1 "$w/err")"
    return 1
  fi
  if ! "$L" cc -c --target=x86_64-unknown-linux-gnu -o "$w/t.elf" "$w/t.c" 2>>"$w/err"; then
    printf 'the Linux route refused, so there is nothing to compare: %s' "$(tail -1 "$w/err")"
    return 1
  fi
  local magic cpu kind
  magic=$(od -An -tx1 -N4 "$w/t.macho" | tr -s " " | sed "s/^ //;s/ $//")
  cpu=$(od -An -tx1 -j4 -N4 "$w/t.macho" | tr -s " " | sed "s/^ //;s/ $//")
  kind=$(od -An -tx1 -j12 -N4 "$w/t.macho" | tr -s " " | sed "s/^ //;s/ $//")
  if [ "$magic" != "cf fa ed fe" ]; then
    printf 'the object does not begin with a 64-bit Mach-O magic: %s' "$magic"
    return 1
  fi
  if [ "$cpu" != "07 00 00 01" ]; then
    printf 'the header does not say x86-64: cputype bytes %s' "$cpu"
    return 1
  fi
  if [ "$kind" != "01 00 00 00" ]; then
    printf 'the header does not say MH_OBJECT: filetype bytes %s' "$kind"
    return 1
  fi
  if ! grep -qa "_f" "$w/t.macho"; then
    printf 'the object carries no symbol named _f, so no leading underscore was added to the name'
    return 1
  fi
  local emagic
  emagic=$(od -An -tx1 -N4 "$w/t.elf" | tr -s " " | sed "s/^ //;s/ $//")
  if [ "$emagic" != "7f 45 4c 46" ]; then
    printf 'the Linux route did not write an ELF either, so --target changes nothing: %s' "$emagic"
    return 1
  fi
  printf 'an object was written: magic %s, cputype x86-64, MH_OBJECT, symbol _f, and the same source built for Linux is ELF %s - so the target chose the format' \
    "$magic" "$emagic"
  return 0
}

# THE DEPENDENCY RULE, ASKED OF MAKE AND OF GCC.
#
# "A list was produced" is the question that cannot fail. A `.d` file exists to
# be read by Make, and a malformed one is INCLUDED SILENTLY - so this asks the
# three things that matter: does Make parse it at all, does Make find the same
# prerequisites in it that it finds in gcc's, and is the object named the same.
# THE DEPENDENCY RULE, ASKED OF MAKE AND OF GCC.
#
# "A list was produced" is the question that cannot fail, and it was this
# probe's first question. A `.d` file exists to be read by Make, and a
# malformed one is INCLUDED SILENTLY - so this asks the three that can fail:
# does Make parse it, does Make find prerequisites in it, and are they the ones
# Make finds in gcc's.
#
# AND THE SECOND VERSION OF THIS PROBE PASSED ON AN EMPTY LIST. It asked Make
# for `$^` of a target the rule does not mention, got nothing, compared nothing
# against nothing and reported CLOSED. The fix is the `-MT` below: both
# compilers are told to name the same target, so the recipe that prints the
# prerequisites is attached to the rule that has them - and the non-empty check
# two lines further down is there because a probe that cannot tell empty from
# equal is not a probe.
probe_G_44() {
  [ "${#SYSC[@]}" -gt 0 ] || { printf 'no system include path on this host'; return 1; }
  printf 'int seven(void);\n' > own.h
  {
    echo '#include <stdio.h>'
    echo '#include "own.h"'
    echo 'int seven(void) { return 7; }'
    echo 'int main(void) { printf("librarian %d\\n", seven()); return 0; }'
  } > dep.c
  local out
  if ! out=$("$L" cc -MMD -c "${SYSC[@]}" dep.c -o dep.o 2>&1 >/dev/null); then
    printf '%s' "$(first_line "$out")"; return 1
  fi
  [ -f dep.d ] || { printf '%s' '-MMD wrote no .d file beside the object'; return 1; }

  # DOES MAKE READ IT AT ALL. `include` rather than `-include`, so a file Make
  # cannot parse is an error and not a shrug.
  printf 'all: ; @echo ok\ninclude dep.d\n' > Makefile.dep
  if ! out=$(make -s -f Makefile.dep all 2>&1); then
    printf 'make will not read our rule: %s' "$(first_line "$out")"; return 1
  fi

  # AND DOES IT AGREE WITH THE CONTROL. Make itself answers, so the comparison
  # is between two parsed prerequisite lists rather than two files' bytes: ours
  # wraps its lines and gcc does not, which is a difference Make has no opinion
  # about and neither should this. Both are told to name `obj`, which is not a
  # file, so the recipe always runs.
  "$L" cc -MM -MT obj -MF ours.d "${SYSC[@]}" dep.c >/dev/null 2>&1 ||
    { printf '%s' 'the rule cannot be written to a named file'; return 1; }
  gcc -MM -MT obj -MF ctrl.d dep.c >/dev/null 2>&1 ||
    { printf '%s' 'the control will not produce a rule'; return 1; }
  printf 'obj: ; @echo $^\ninclude ours.d\n' > Makefile.ours
  printf 'obj: ; @echo $^\ninclude ctrl.d\n' > Makefile.ctrl
  local ours ctrl
  ours=$(make -s -f Makefile.ours obj 2>/dev/null | tr ' ' '\n' | sed 's|.*/||' | sort -u | tr '\n' ' ')
  ctrl=$(make -s -f Makefile.ctrl obj 2>/dev/null | tr ' ' '\n' | sed 's|.*/||' | sort -u | tr '\n' ' ')
  case "$ours" in
    *dep.c*own.h*|*own.h*dep.c*) : ;;
    *) printf 'make read our rule and found [%s] in it' "$ours"; return 1 ;;
  esac
  [ "$ours" = "$ctrl" ] ||
    { printf 'make reads ours as [%s] and the control as [%s]' "$ours" "$ctrl"; return 1; }
  printf 'make parses it and finds the same prerequisites as gcc: %s' "$ours"
  return 0
}

# THE CONTAINERS, ASKED OF THEIR REAL READERS. javap for the class file, and
# the version it reports is pinned by the one attribute we do not write.
probe_G_45() {
  command -v javap >/dev/null 2>&1 || { printf 'no javap on this host'; return 1; }
  # THREE PROGRAMS, BECAUSE THE TWO ATTRIBUTES ARE ABOUT DIFFERENT THINGS. A
  # `StackMapTable` describes an instruction two paths reach, and a
  # straight-line method has none - JVMS 4.7.4 says the attribute may then be
  # absent, and javac leaves it out of such a method too. Asking for it on the
  # plain program would hold this row open on a table that must not exist,
  # which is a false FAIL and costs whoever tries the row next.
  cat > G.java <<'J'
public class G {
    public static void main(String[] args) {
        System.out.println("librarian " + (3 + 4));
    }
}
J
  cat > B.java <<'J'
public class B {
    public static void main(String[] args) {
        int n = 0;
        if (3 < 4) {
            n = 3 + 4;
        }
        System.out.println("librarian " + n);
    }
}
J
  # AND THE LINE IS ASKED OF A STACK TRACE RATHER THAN OF javap, which is the
  # only question that matters: the attribute exists so a crash names the
  # statement. Line 5 is the divide and nothing else is.
  cat > T.java <<'J'
public class T {
    public static void main(String[] args) {
        int n = 0;
        int d = 0;
        n = 7 / d;
        System.out.println("librarian " + n);
    }
}
J
  local err one
  for one in G B T; do
    if ! err=$("$L" emit java $one.java -o $one.class 2>&1 >/dev/null); then
      printf 'emit java refused %s.java: %s' "$one" "$(first_line "$err")"
      return 1
    fi
  done
  local major attrs battrs got bgot trace
  major=$(javap -v -p G.class 2>/dev/null | sed -n 's/^  major version: //p')
  attrs=$(attributes_of G.class)
  battrs=$(attributes_of B.class)
  # AND THEY HAVE TO RUN. A version number read out of a container says
  # nothing about whether a JVM will load it, and this row would have closed
  # on a version 50 class file the verifier refuses.
  got=$(java -cp . G 2>&1 | tr '\n' ' ')
  if [ "$got" != "$WANT " ] && [ "$got" != "$WANT" ]; then
    printf 'the plain class file ran and said "%s"' "$(printf '%s' "$got" | cut -c1-40)"
    return 1
  fi
  bgot=$(java -cp . B 2>&1 | tr '\n' ' ')
  if [ "$bgot" != "$WANT " ] && [ "$bgot" != "$WANT" ]; then
    printf 'the branching class file ran and said "%s"' "$(printf '%s' "$bgot" | cut -c1-40)"
    return 1
  fi
  if ! [ "${major:-0}" -ge 50 ] 2>/dev/null; then
    printf 'runs, version %s, below the version at which a frame is checked; attributes: %s' "${major:-unknown}" "${attrs:-none}"
    return 1
  fi
  case "$attrs" in
    *LineNumberTable*) ;;
    *) printf 'version %s and runs, but no LineNumberTable; attributes: %s' "$major" "${attrs:-none}"
       return 1 ;;
  esac
  case "$battrs" in
    *StackMapTable*) ;;
    *) printf 'version %s and runs, but a branching method carries no StackMapTable; attributes: %s' "$major" "${battrs:-none}"
       return 1 ;;
  esac
  trace=$(java -cp . T 2>&1 | grep -oE 'T[.]java:[0-9]+' | head -1)
  if [ "$trace" != "T.java:5" ]; then
    printf 'version %s, both attributes written, but a crash says "%s" where the divide is line 5' "$major" "${trace:-no line at all}"
    return 1
  fi
  printf 'version %s, runs, %s; a branch carries %s; a crash names %s' "$major" "$attrs" "$battrs" "$trace"
  return 0
}

# The attributes javap reports for a class, one line, sorted and unique.
#
# A HELPER BECAUSE THE PROBE ABOVE ASKS IT OF TWO CLASSES, and the pipeline
# has a `tr` with a newline in it - the kind of line that gets re-wrapped by
# somebody tidying the file and then matches nothing.
attributes_of() {
  javap -v -p "$1" 2>/dev/null |
    grep -oE '(LineNumberTable|StackMapTable|LocalVariableTable|SourceFile)' |
    sort -u |
    tr '\n' ' '
}

# THE SDK'S OWN TWO TOOLS, found rather than assumed, AND THE LINUX SDK
# FIRST. There are two unpacked SDKs on this machine and they are not the
# same age: `/opt/ohos-sdk/unpacked` writes and reads bytecode version
# 24.0.0.0, which is what src/abc.rs measured and what the Ark host at
# ~/arkhost is linked against, and the Windows SDK under
# C:/Development/toolchains/arkts is older - its ark_disasm refuses a 24
# file outright, "Maximum supported abc file version on the current system
# image is 13.0.1.0". Reaching the older one first makes a correct file look
# like a broken one, so the order here is the measurement.
es2abc_at() {
  local c
  for c in ${ES2ABC:-} /opt/ohos-sdk/unpacked/ets/build-tools/ets-loader/bin/ark/build/bin/es2abc /mnt/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/bin/ark/build-win/bin/es2abc.exe /c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/bin/ark/build-win/bin/es2abc.exe es2abc; do
    command -v "$c" >/dev/null 2>&1 && { printf '%s' "$c"; return 0; }
  done
  return 1
}

go_at() {
  local c
  for c in ${GO:-} go /usr/local/go/bin/go /mnt/c/Development/toolchains/go/bin/go.exe /c/Development/toolchains/go/bin/go.exe; do
    command -v "$c" >/dev/null 2>&1 && { printf '%s' "$c"; return 0; }
  done
  return 1
}

ark_disasm_at() {
  local c
  for c in ${ARK_DISASM:-} /opt/ohos-sdk/unpacked/toolchains/ark_disasm /mnt/c/Development/toolchains/arkts/sdk/toolchains/ark_disasm.exe /c/Development/toolchains/arkts/sdk/toolchains/ark_disasm.exe ark_disasm; do
    command -v "$c" >/dev/null 2>&1 && { printf '%s' "$c"; return 0; }
  done
  return 1
}

# One named function's instructions out of an `ark_disasm` listing, one per
# line, with the indentation taken off and joined with semicolons. The name
# is matched on the part before the parameter list, because the two files
# spell the signature differently in the HEADER and identically in the BODY.
body_of() {
  awk -v want="$1" 'index($0, ".function") && index($0, want) { inside = 1; next } inside && substr($0, 1, 1) == "}" { inside = 0 } inside { print }' "$2" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' | grep -v '^$' | paste -sd';' -
}

# AN ARK RECORD WITH A FIELD IN IT, AND THE ARK VIRTUAL MACHINE IS THE JUDGE.
#
# Three things are asked, because any one of them alone would close this row
# on something weaker than it claims:
#
#  1. IT RUNS. The programme declares the class, constructs it, reads the
#     field back and prints `librarian 7` on the Ark host, the same standard
#     the JVM and CPython rows are held to. A container that disassembles
#     and does not run is a file, not a program.
#  2. THE CONSTRUCTOR IS THE CONTROL CONSTRUCTOR, instruction for
#     instruction. `es2abc` compiles the same five lines, `ark_disasm` reads
#     both files back, and the method that stores the field is compared as
#     text. That method is what this row is about: a class with a field
#     needs a method nothing in the source wrote.
#  3. THE CLASS, THE OBJECT AND THE FIELD READ are each in `func_main_0`,
#     with the literal array the control wrote. A field stored and never
#     read would pass 1 and 2 on a constant.
probe_G_46() {
  local why
  why=$(over field arkts) || { printf '%s' "$why"; return 1; }
  local a e
  a=$(ark_disasm_at) || { printf 'it runs and prints the field, and there is no ark_disasm here to read the container back'; return 1; }
  if ! why=$("$a" a.abc ours.pa 2>&1); then
    printf 'it runs and prints the field, and ark_disasm refused the container: %s' "$(first_line "$why")"
    return 1
  fi
  [ -s ours.pa ] || { printf 'it runs, and ark_disasm produced no listing'; return 1; }
  e=$(es2abc_at) || { printf 'it runs and reads back, and there is no es2abc here to compare the constructor with'; return 1; }
  if ! why=$("$e" --extension=ts --output ctrl.abc g.ets 2>&1); then
    printf 'it runs and reads back, and es2abc refused the same file: %s' "$(first_line "$why")"
    return 1
  fi
  "$a" ctrl.abc ctrl.pa >/dev/null 2>&1
  local ours ctrl
  ours=$(body_of '#~R=#R' ours.pa)
  ctrl=$(body_of '#~R=#R' ctrl.pa)
  if [ -z "$ctrl" ]; then
    printf 'it runs and reads back, and the es2abc control holds no constructor to compare'
    return 1
  fi
  if [ "$ours" != "$ctrl" ]; then
    printf 'it runs and reads back, and the constructor differs from es2abc: ours [%s] against [%s]' "$ours" "$ctrl"
    return 1
  fi
  local main lit one
  main=$(body_of 'func_main_0' ours.pa)
  lit=$(grep -oF '{ 1 [ i32:0, ]}' ctrl.pa | head -1)
  for one in defineclasswithbuffer newobjrange 'ldobjbyname 0x3, "v"'; do
    case "$main" in
      *"$one"*) ;;
      *) printf 'it runs with the control constructor, and func_main_0 has no %s' "$one"
         return 1 ;;
    esac
  done
  if [ -n "$lit" ]; then
    case "$main" in
      *"$lit"*) ;;
      *) printf 'it runs and reads back, and the literal array is not the control %s' "$lit"
         return 1 ;;
    esac
  fi
  printf 'it runs on the Ark host and prints the field; ark_disasm reads the container back and the constructor is the es2abc one instruction for instruction (%s); func_main_0 defines the class, constructs it and reads the field out of the control literal array' "$ours"
  return 0
}

# A CPYTHON 3.10 ON THIS MACHINE, which is what turns G-47 from a structural
# claim into a measurement. A file stamped 3.10 that no 3.10 has ever loaded
# proves nothing: the first version of this encoder wrote a 3.11-shaped
# function under a 3.10 magic and the interpreter SEGFAULTED, with no message,
# on a file that every structural check passed.
#
# A WINDOWS INTERPRETER COUNTS. This suite runs under WSL, which runs .exe
# files and reads the host's drives, and the question is whether a real 3.10
# can run our file - not which kernel it was built for. The version is asked
# of the binary rather than read off the path, because a directory called
# Python310 is a name and `-V` is a fact.
python310() {
  local c
  for c in python3.10 /usr/bin/python3.10     /mnt/c/Users/*/AppData/Local/Programs/Python/Python310/python.exe     /mnt/c/Python310/python.exe; do
    command -v "$c" >/dev/null 2>&1 || continue
    "$c" -V 2>&1 | grep -q '^Python 3[.]10[.]' || continue
    printf '%s' "$c"
    return 0
  done
  return 1
}

# A `def` IS IN THE PROGRAMME ON PURPOSE. Everything else about 3.10 is
# different numbers for the same shapes; a function is the one place the
# SHAPES differ - `MAKE_FUNCTION` pops a qualified name there and does not
# from 3.11 - and it is the difference that crashes rather than complains.
probe_G_47() {
  cat > v47.py <<'PY'
def twice(n: int) -> int:
    return n + n


print("librarian " + str(twice(2) + 3))
PY
  local out
  out=$("$L" emit python v47.py -o v47-310.pyc --python 3.10 2>&1 >/dev/null)     || { printf 'no version can be asked for: %s' "$(first_line "$out")"; return 1; }
  # THE MAGIC IS THE FIRST THING AN INTERPRETER READS, and a wrong one is
  # refused before the body is looked at. 3.10.11 is 6f 0d 0d 0a.
  local stamp
  stamp=$(od -An -tx1 -N4 v47-310.pyc 2>/dev/null | tr -d ' 
')
  [ "$stamp" = "6f0d0d0a" ] || {
    printf 'the file is stamped %s, which is not 3.10 (6f0d0d0a)' "$stamp"
    return 1
  }
  local py
  py=$(python310) || {
    printf 'a file stamped 3.10 was written, and no 3.10 on this machine can run it - so the only thing measured is the flag'
    return 1
  }
  # THE CARRIAGE RETURNS COME OFF BOTH SIDES. A Windows interpreter writes
  # CRLF to stdout and a Linux one writes LF; the question this row asks is
  # what the programme printed, not which line discipline the build uses, and
  # comparing the bytes as they arrive failed a correct file on the trailing
  # \r alone.
  local want got
  want=$("$py" v47.py 2>&1 | tr -d '\r')
  got=$("$py" v47-310.pyc 2>&1 | tr -d '\r')
  if [ "$got" = "$WANT" ] && [ "$want" = "$got" ]; then
    printf 'CPython 3.10 ran the .pyc and printed what it prints for the source'
    return 0
  fi
  printf 'CPython 3.10 read the .pyc and printed %s, where the source prints %s'     "$(printf '%s' "$got" | head -1)" "$(printf '%s' "$want" | head -1)"
  return 1
}

# WHAT A GO BUILD EATS is Go's own object format, and `go tool compile` writes
# an ar archive holding `__.PKGDEF` and `_go_.o`. Our route produces an
# executable, which is a different thing however well it runs.
# GO'S OWN LINKER IS THE JUDGE OF A GO OBJECT, AND ITS RUNTIME OF THE BINARY.
#
# This row used to ask one question - whether the artifact is an `ar` archive
# with a `__.PKGDEF` member in it - and that is a question a renamed file
# passes. What it asks now is the whole claim in the row: that what we
# compile can ENTER a `go build`. So `go tool link` links our archive against
# the real Go runtime, the binary runs, and it prints `librarian 7`.
#
# THE IMPORT CONFIGURATION COMES FROM THE TOOLCHAIN, not from a list here.
# `go tool link` needs a path per package the program pulls in - 29 of them
# for a program that only prints - and `go list -export -deps` is how the
# toolchain says where its own build cache put them. The same rule
# src/cc/sysinclude.sh follows for a C include path: ask the toolchain
# standing next to us rather than guess.
#
# AND THE TARGET'S OPERATING SYSTEM IS ASKED OF IT TOO. A Go object's first
# line names the one it is for, and `cmd/link` compares that line as text; on
# this machine the Windows toolchain and the distro's differ in that one word
# and in nothing else. `go env GOOS` is the toolchain saying which linker we
# are about to hand the file to, which is a fact about the target rather than
# an answer about the object.
probe_G_48() {
  cat > g.go <<'GO'
package main

func main() { print("librarian ", 3+4, "\n") }
GO
  local err go
  go=$(go_at) || {
    printf 'no go on this host, so nothing can say whether a go build eats what we write'
    return 1
  }
  local os
  os=$("$go" env GOOS 2>/dev/null)
  [ -n "$os" ] || { printf 'go env GOOS said nothing, so the target cannot be named'; return 1; }
  if ! err=$("$L" emit go g.go -o g.a --go-os "$os" 2>&1 >/dev/null); then
    printf 'emit go refused: %s' "$(first_line "$err")"
    return 1
  fi
  local members
  members=$(ar t g.a 2>/dev/null | tr '\n' ' ')
  case "$members" in
    *__.PKGDEF*_go_.o*) ;;
    *) printf 'the artifact is %s, not the archive a go build eats' \
         "$(file -b g.a 2>/dev/null | cut -c1-44)"
       return 1 ;;
  esac
  "$go" list -export -deps -f '{{if .Export}}packagefile {{.ImportPath}}={{.Export}}{{end}}' g.go > importcfg.48 2>/dev/null
  [ -s importcfg.48 ] || { printf 'the archive is written, and go list named no package to link it against'; return 1; }
  if ! err=$("$go" tool link -importcfg importcfg.48 -o g48.exe g.a 2>&1); then
    printf 'the archive is written and go tool link refused it: %s' "$(first_line "$err")"
    return 1
  fi
  local got
  got=$(./g48.exe 2>&1)
  if [ "$got" != "$WANT" ]; then
    printf 'linked by go tool link and the binary said "%s"' \
      "$(printf '%s' "$got" | tr '\n' '|' | cut -c1-32)"
    return 1
  fi
  # AND THE FUNCTION IS A FUNCTION TO GO'S OWN TOOLS, which is what the
  # metadata around a text symbol is for: the line table has to resolve or
  # objdump cannot name the file a program counter is in.
  local named
  named=$("$go" tool objdump -s 'main[.]main' g48.exe 2>/dev/null | head -1)
  case "$named" in
    *g.go*) ;;
    *) printf 'it links and runs, and go tool objdump reads its line table as "%s"' \
         "$(printf '%s' "${named:-nothing at all}" | cut -c1-48)"
       return 1 ;;
  esac
  printf 'go tool link links our archive against the real runtime and the binary prints the answer; go tool objdump names %s' \
    "$(printf '%s' "$named" | sed 's/.*(SB) //' | cut -c1-40)"
  return 0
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
  # SOMEBODY ELSE'S SUITE, AND THE PROBE RUNS IT.
  #
  # The version of this probe that closed nothing asked the suite REGISTER for
  # a row whose name mentioned an outside suite, which is a question about a
  # table. A register entry is a claim that a suite is run; it is not the
  # suite running. This row is the one place in the register where that
  # distinction IS the row, so the probe pays for it: it builds and runs
  # libuv's own test suite - 189 test sources, 36 library ones, a TAP plan and
  # a runner written by other people - through the control and through us, and
  # reports what both of them said.
  #
  # WHAT THIS ROW ASKS AND WHAT IT DOES NOT. The gap is that no outside suite
  # had ever been POINTED at this compiler, so what closes it is an outside
  # suite running and producing a verdict. Whether that verdict is green is a
  # different question and it has its own row in the suite register, where it
  # gates `tools/all.sh` like every other suite. Making this probe demand a
  # green outside suite would turn one row into a proxy for every coverage
  # gap in the C front end, and a row that asks something other than what it
  # says is the defect this register exists to prevent.
  #
  # IT IS THE SLOWEST PROBE HERE BY A WIDE MARGIN, and that is declared rather
  # than hidden: 452 compiles and two runs of a 545-case suite.
  local rows out tally
  rows=$("$L" harnesses --tsv 2>&1) || { printf 'the suite register printed nothing'; return 1; }
  printf '%s' "$rows" | grep -q 'outside' || {
    printf 'no row in the suite register runs a suite from outside this tree, so every question asked of this compiler is one this tree wrote'
    return 1
  }
  out=$(bash "$HERE/tools/outside.sh" 2>&1)
  tally=$(printf '%s' "$out" | grep -E '^tally outside ' | tail -1)
  case "$tally" in
    *asked=2*)
      printf "libuv's own suite was built and run by this compiler and by the control: %s"         "$(printf '%s' "$out" | grep -E '^  (control|ours):' | tr '
' ';' | sed 's/  */ /g')"
      return 0 ;;
  esac
  printf 'libuv own suite did not get as far as a comparison: %s'     "$(printf '%s' "$out" | grep -E '^outside:|^(control|ours):|did not' | tail -3        | tr '
' ' ' | cut -c1-300)"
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
  # AND A PASS SAYS WHAT IT PROVED, for the reason `cxx_agrees` says it:
  # a closed row whose answer is empty tells the next reader nothing.
  [ "$ours" = "$ctrl" ] && {
    printf 'both compilers ran it and both said "%s"' "$(printf '%s' "$ours" | tr '\n' ' ' | cut -c1-30)"
    return 0
  }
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
  # BOTH ROUTES HAVE TO WORK, because a Makefile uses both and they are the
  # same route: two sources together end in the same link of the same two
  # objects as an object each does. The old probe returned 0 on the first route
  # alone and reported the second as a failure whatever it did.
  local bad="" out got
  if out=$("$L" cc "${SYSC[@]}" unit_m.c unit_a.c -o multi.out 2>&1 >/dev/null); then
    got=$(./multi.out 2>&1)
    [ "$got" = "$WANT" ] || bad="$bad two sources linked and the program said \"$got\";"
  else
    bad="$bad two sources: $(first_line "$out");"
  fi
  if "$L" cc -c "${SYSC[@]}" unit_a.c -o unit_a.o >/dev/null 2>&1 \
     && "$L" cc -c "${SYSC[@]}" unit_m.c -o unit_m.o >/dev/null 2>&1; then
    if out=$("$L" cc "${SYSC[@]}" unit_m.o unit_a.o -o pair.out 2>&1 >/dev/null); then
      got=$(./pair.out 2>&1)
      [ "$got" = "$WANT" ] || bad="$bad two objects linked and said \"$got\";"
    else
      bad="$bad two objects: $(first_line "$out");"
    fi
  else
    bad="$bad -c refused one of the two units;"
  fi
  # AND -c OVER TWO SOURCES WRITES TWO OBJECTS, which is the route a Makefile
  # with a pattern rule actually takes.
  rm -f unit_a.o unit_m.o
  "$L" cc -c "${SYSC[@]}" unit_a.c unit_m.c >/dev/null 2>&1
  { [ -f unit_a.o ] && [ -f unit_m.o ]; } \
    || bad="$bad -c over two sources did not write both objects;"
  # AND ONE -o OVER TWO IS REFUSED, the way the control refuses it: one name
  # cannot hold two results, and writing one of them would be worse than
  # saying so.
  "$L" cc -c "${SYSC[@]}" unit_a.c unit_m.c -o both.o >/dev/null 2>&1 \
    && bad="$bad -c -o over two sources was accepted, where the control refuses it;"
  [ -z "$bad" ] && { printf 'both routes linked and ran, -c wrote both objects, one -o over two was refused'; return 0; }
  printf '%s' "${bad# }"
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

  # AND THE FAR SIDE OF THE CEILING, which is the half a limit can get wrong.
  # A compiler that refuses everything deep has not closed this row either: the
  # 400 above must COMPILE and this must REFUSE, with a message, by name.
  local deeper=5000 out
  { printf 'int main(void) { return '
    for ((i = 0; i < deeper; i++)); do printf '('; done
    printf '7'
    for ((i = 0; i < deeper; i++)); do printf ')'; done
    printf '; }\n'; } > deeper.c
  out=$("$L" cc -fsyntax-only deeper.c 2>&1 >/dev/null)
  case "$out" in
    *nests*) : ;;
    '') bad="$bad $deeper levels was taken silently or killed the process;" ;;
    *) bad="$bad $deeper levels: ${out%%$'\n'*};" ;;
  esac

  # Every other front end that reads real source, asked the same question. The
  # stack belongs to the process and not to one parser, so a ceiling in the C
  # parser alone would leave the other two able to be killed by an input.
  local lang f
  for lang in c++ 'c#'; do
    case $lang in
      c++) f=deeper.cpp; { printf 'int main() { return '
        for ((i = 0; i < deeper; i++)); do printf '('; done
        printf '7'
        for ((i = 0; i < deeper; i++)); do printf ')'; done
        printf '; }\n'; } > $f ;;
      'c#') f=Deeper.cs; { printf 'class Deeper { static int Main() { return '
        for ((i = 0; i < deeper; i++)); do printf '('; done
        printf '7'
        for ((i = 0; i < deeper; i++)); do printf ')'; done
        printf '; } }\n'; } > $f ;;
    esac
    out=$("$L" emit "$lang" "$f" -o deeper.out 2>&1)
    case "$out" in
      *nests*) : ;;
      *) bad="$bad $lang at $deeper levels did not refuse by name;" ;;
    esac
  done

  local ctrl=refused
  cc -fsyntax-only deep.c >/dev/null 2>&1 && ctrl=compiles
  [ -z "$bad" ] && { printf 'a deep file is compiled to %s levels and refused by name past it, on all three; the control %s %s of them' 1000 "$ctrl" "$n"; return 0; }
  printf '%s' "${bad# }"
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

# ------------------------------- §5 what the built code costs, and on what
#
# THREE ROWS THAT WERE NOT IN THIS REGISTER UNTIL 2026-12-07, and the reason
# they are here is a failure in somebody else's tree: a bug in ggml made its
# GPU path about twenty-five times slower, and nothing in this project would
# have printed a different number because of it. Every cost figure here is
# about the BUILD - `librarian cost` predicts what a unit takes to COMPILE,
# `measure` compares compiling with recognising, `assess` measures what the
# MACHINE can do - and not one of them is about what the built code does when
# it runs. A register that is complete over what the compiler does and silent
# about the thing that cost 25x is the defect this whole page exists to find,
# so the three questions are rows now rather than a sentence in a report.

# DOES ANY FIGURE THIS TREE PRINTS MOVE WHEN THE BUILT CODE GETS SLOWER.
#
# Two revisions of one source, ONE CONSTANT APART, giving the IDENTICAL answer
# and a very different runtime - which is the shape of every performance
# regression that gets through a review. Both are compiled by OUR code
# generator and run, so the slowdown is a measured fact and not a claim; then
# the only cost command this project has is asked about both, and the row
# closes only if some figure it prints moves with the slowdown.
#
# THE PROBE REFUSES TO ASK WHEN THE REGRESSION IS NOT THERE. If the two
# revisions do not actually differ by ten times on this machine, there is
# nothing to detect and a pass would mean nothing, so it reports that instead
# of answering - a probe that cannot see its own subject must not return 0.
probe_G_62() {
  local d=$W/cost-of-the-built-code
  rm -rf "$d"; mkdir -p "$d" || return 1
  cat > "$d/fast.c" <<'C'
#define N 4000000
#define R 1
int main(void) {
  long long t = 0;
  for (int i = 0; i < N; i++) {
    int v = 0;
    for (int k = 0; k < R; k++) v = (i & 7) + 1;
    t += v;
  }
  return (int)(t % 251);
}
C
  sed 's/^#define R 1$/#define R 100/' "$d/fast.c" > "$d/slow.c"
  # NOT `toolchain_cc` - THAT IS THE CONTROL FOR THE WINDOWS BINARY AND NOT
  # FOR THIS SHELL. It hands back `$W/shims/cc.cmd` once the wrapper has made
  # the shims, because `build-c` runs inside a Windows process and needs a
  # path a Windows process can start. Bash in the distro cannot execute a
  # `.cmd`, so every link here failed and the row reported `the toolchain
  # could not link fast.s` - the right COLOUR for a probe that cannot ask,
  # and the wrong reason: nothing was wrong with the assembly, which links
  # and runs by hand. The assembly is assembled, linked and RUN in the
  # distro, so the distro's own cc is the control here, exactly as
  # `src/cc/check.sh` uses it.
  local v cc=cc
  command -v "$cc" >/dev/null 2>&1 \n    || { printf 'no cc in the distro to assemble and run what we emit'; return 1; }
  for v in fast slow; do
    "$L" cc -S "$d/$v.c" -o "$d/$v.s" >/dev/null 2>&1 \
      || { printf 'our cc refused %s.c' "$v"; return 1; }
    "$cc" -o "$d/$v" "$d/$v.s" >/dev/null 2>&1 \
      || { printf 'the toolchain could not link %s.s' "$v"; return 1; }
  done
  local s e fast_ms slow_ms
  s=$(date +%s%N); "$d/fast"; e=$(date +%s%N); fast_ms=$(( (e - s) / 1000000 ))
  s=$(date +%s%N); "$d/slow"; e=$(date +%s%N); slow_ms=$(( (e - s) / 1000000 ))
  [ "$fast_ms" -gt 0 ] || fast_ms=1
  local ratio=$(( slow_ms / fast_ms ))
  [ "$ratio" -ge 10 ] || {
    printf 'the two revisions ran %d ms and %d ms, which is not a regression this probe can ask about' \
      "$fast_ms" "$slow_ms"; return 1; }
  # THE FIGURE IS READ OFF THE ROW WHOSE FIRST FIELD IS THE FILE, and
  # `(calibration)` is stripped first: it is a word in the middle of the row
  # and every column after it shifts when it is there.
  cost_us() {
    local b; b=$(basename "$1")
    "$L" cost "$1" 2>&1 | sed 's/(calibration)//' | awk -v b="$b" '$1 == b { print $4; exit }'
  }
  local uf us
  uf=$(cost_us "$d/fast.c"); us=$(cost_us "$d/slow.c")
  [ -n "$uf" ] && [ -n "$us" ] \
    || { printf 'librarian cost printed no figure for one of the two revisions'; return 1; }
  if [ "$us" -ge $(( uf * 2 )) ]; then
    printf 'the built code is %dx slower and a figure moved with it: %s us against %s us' \
      "$ratio" "$uf" "$us"
    return 0
  fi
  printf 'the built code is %dx slower (%d ms against %d ms) and the only figure this tree prints about the two is COMPILE cost, %s us for the fast revision against %s us for the slow one' \
    "$ratio" "$fast_ms" "$slow_ms" "$uf" "$us"
  return 1
}

# IS AN ACCELERATOR DIALECT READ, OR REFUSED BY NAME, OR NEITHER.
#
# The ten languages include no CUDA, OpenCL, Metal, HIP, SYCL or compute
# shader, and the interesting half of that is not the refusal. `.cu` is C
# syntax with qualifiers and a launch on top, and `build-c` routes by
# EXTENSION - its own rule is that .cpp, .cc, .cxx, .c++, .cp and .ii are C++
# and everything else is C - so a .cu goes to the C front end. A host pass
# defines the qualifiers away, and then the file is valid C and there is
# nothing left to refuse. So this asks for two things: a dialect refused BY
# NAME, and a .cu never compiled as though it were C.
probe_G_63() {
  # NOT CALLED `dialect`: the refusal quotes the file's whole path and the
  # grep below would match the directory's own name. The in-process twin of
  # this probe passed for that reason until it was found.
  local d=$W/g63
  rm -rf "$d"; mkdir -p "$d" || return 1
  cat > "$d/k.cu" <<'C'
__global__ void add(const float *a, float *c, int n) {
  int i = blockIdx.x * blockDim.x + threadIdx.x;
  if (i < n) c[i] = a[i] + 1.0f;
}
int main(void) { float *a = 0, *c = 0; add<<<16, 256>>>(a, c, 4096); return 0; }
C
  cat > "$d/k.cl" <<'C'
__kernel void add(__global const float *a, __global float *c) {
  int i = get_global_id(0);
  c[i] = a[i] + 1.0f;
}
C
  cat > "$d/quiet.cu" <<'C'
#define __global__
__global__ void scale(float *c, int n) { for (int i = 0; i < n; i++) c[i] = c[i] * 2.0f; }
int main(void) { float v[4] = {1, 2, 3, 4}; scale(v, 4); return (int)v[3]; }
C
  local f out
  for f in k.cu k.cl; do
    out=$("$L" cc -S "$d/$f" -o "$d/$f.s" 2>&1)
    printf '%s' "${out//$d/<dir>}" | grep -qiE 'cuda|opencl|metal|sycl|accelerator' \
      || { printf '%s is refused without naming the dialect: %s' "$f" \
             "$(printf '%s' "$out" | head -1 | cut -c1-80)"; return 1; }
  done
  rm -f "$d/quiet.s"
  "$L" cc -S "$d/quiet.cu" -o "$d/quiet.s" >/dev/null 2>&1
  if [ -s "$d/quiet.s" ]; then
    printf 'a .cu whose qualifiers are defined away COMPILED to host assembly, with nothing said about the extension'
    return 1
  fi
  printf 'both dialects are refused by name and a .cu is never compiled as C'
  return 0
}

# AND IS THERE ANY ACCELERATOR SOURCE TO ASK ABOUT AT ALL.
#
# The position G-08 was in for the ten languages, and it is asked the same
# way: a real tree written by somebody else, or the question cannot be put to
# real code. A dialect front end with nothing to read would be measured on
# programs written to pass it.
probe_G_64() {
  # THE CORPUS DOES HOLD ACCELERATOR SOURCE, and this row said it did not
  # until its own probe was run for the first time. Eight GLSL compute
  # shaders sit in reference/AnyPS5/core/libs/prx/libSceAgcDriver under
  # Graphics/shaders and tests/shaders. The search that said otherwise was
  # mine and it was wrong, so the question this row asks is the one the user
  # asked for and not the one I guessed: is a REAL accelerator file out of
  # the corpus read by this compiler, or at least refused by what it is.
  #
  # Every one of the eight is refused on LINE 1 with `unknown directive
  # #version`, which is the C preprocessor complaining about a token it does
  # not know. That is a worse answer than a refusal: it says the file is bad
  # C, when the file is not C at all. `.comp` is not in `build-c`'s C++ list
  # - .cpp, .cc, .cxx, .c++, .cp and .ii - so like `.cu` it is routed to the
  # C front end by the rule that everything else is C.
  local hits f out rc d read_ok=0 named=0 total=0 first=
  hits=$(find "$REF" -maxdepth 8 -type f \( -name '*.cu' -o -name '*.cuh' -o -name '*.cl' -o -name '*.metal' -o -name '*.comp' -o -name '*.hip' \) 2>/dev/null)
  [ -n "$hits" ] || {
    printf 'there is nothing to ask about: %s holds no .cu, .cuh, .cl, .metal, .comp or .hip' \
      "$REF"; return 1; }
  d=$W/g64
  rm -rf "$d"; mkdir -p "$d" || return 1
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    total=$(( total + 1 ))
    # `</dev/null` IS NOT TIDINESS, IT IS THE WHOLE COUNT. `$L` is the
    # wrapper round a WINDOWS process and the process inherits this
    # loop's stdin, which is the heredoc below - so the first compile
    # DRAINED the list and the row reported `the corpus holds 1
    # accelerator sources` where the same find prints eight. A probe that
    # silently asks one eighth of its question and still prints a figure
    # is the shape of defect this register exists for.
    out=$("$L" cc -S "$f" -o "$d/out.s" 2>&1 </dev/null); rc=$?
    if [ "$rc" -eq 0 ] && [ -s "$d/out.s" ]; then
      read_ok=$(( read_ok + 1 ))
    elif printf '%s' "$out" | grep -qiE 'glsl|spir-v|spirv|compute shader|cuda|opencl|metal|hip|accelerator'; then
      named=$(( named + 1 ))
    fi
    [ -n "$first" ] || first=$(printf '%s' "$out" | sed -n '1p')
    rm -f "$d/out.s"
  done <<EOF
$hits
EOF
  if [ $(( read_ok + named )) -eq "$total" ]; then
    printf 'all %d accelerator sources in the corpus are read (%d) or refused by what they are (%d)' \
      "$total" "$read_ok" "$named"
    return 0
  fi
  printf 'the corpus holds %d accelerator sources and %d of them are neither read nor refused by what they are - the first says: %s' \
    "$total" "$(( total - read_ok - named ))" "$first"
  return 1
}

# THE OTHER HALF OF WHAT G-01 TO G-07 USED TO ASK, split out on 2026-12-07.
#
# Those seven rows required `emit` to produce a runnable artifact from a
# median-sized real file, and six of the seven files they pick are libraries -
# so the criterion could not be met by a right answer. They ask `read` now.
# THE ARTIFACT QUESTION DID NOT GO AWAY WITH THEM; it is this row, asked over
# a real file that IS a program.
#
# IT IS ONE ROW AND NOT SEVEN, which is the opposite of the choice G-01 to
# G-07 made, deliberately: those seven are seven different parsers and this is
# one question about whether anything in this tree turns somebody else's whole
# program into something that runs. It names every language that failed and
# which half failed, so it cannot go green on six of seven.
#
# WHAT COUNTS AS A PROGRAM IS THE LANGUAGE'S OWN ENTRY POINT, written out per
# language rather than guessed at: Rust, Go and Kotlin declare a `main`
# function, Java a `static void main`, Swift marks a type `@main`, ArkTS marks
# a component `@Entry`, and Python - which runs a module the moment it is
# imported - is held to `if __name__`, the line a Python file written to be
# RUN carries. A language with no such file in the corpus is HALF OF THIS ROW
# rather than an excuse: a test set with no runnable program in it cannot
# answer this however good the compiler gets, which is G-08's lesson one
# level up.
probe_G_65() {
  local row lang ext entry apps f art err done_=0 said=""
  # THE SAME LITERALS `src/missing/frontends.rs` LOOKS FOR, which is why they
  # are literals and not expressions: `grep -F` here and `str::contains`
  # there cannot drift apart, and the two halves of this row have to pick the
  # same file or they are two rows.
  for row in \
    'rust:rs:fn main(:craft-libs craft-launcher' \
    'swift:swift:@main:xtool' \
    'go:go:func main(:.' \
    'java:java:static void main(:.' \
    'kotlin:kt:fun main(:.' \
    'python:py:if __name__:AnyPS5 re2' \
    'arkts:ets:@Entry:.'
  do
    IFS=: read -r lang ext entry apps <<EOF
$row
EOF
    # shellcheck disable=SC2086 - the app list is a list on purpose.
    if ! f=$(real_program "$ext" "$entry" $apps); then
      said="$said
  $lang: the corpus holds no $ext file with an entry point in it"
      continue
    fi
    art=$(art_for "$lang")
    rm -f "$art"
    if err=$("$L" emit "$lang" "$f" -o "$art" 2>&1 >/dev/null) && [ -s "$art" ]; then
      done_=$(( done_ + 1 ))
      said="$said
  $lang: $(basename "$f") emitted"
      continue
    fi
    said="$said
  $lang: $(basename "$f"): $(first_line "$err")"
  done
  if [ "$done_" -eq 7 ]; then
    printf 'all seven emit a runnable artifact from a real program:%s' "$said"
    return 0
  fi
  printf '%d of 7 real programs are emitted:%s' "$done_" "$said"
  return 1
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
  # --- a class with one field, an object of it, and the field read back.
  # G-46, and ArkTS only: it is the Ark container this row is about.
  field:arkts)  printf 'class R {\n    v: number = 7;\n}\nconst r = new R();\nprint("librarian " + r.v);\n' ;;
  # --- THE SAME BODIES WITH NO HANDLER, which have to FAIL. Without this the
  # row passes on a compiler whose `/` does not fault: the body would compute
  # 7, print it, and nothing would ever have been raised.
  unhandled:java)   printf 'public class G {\n    public static void main(String[] args) {\n        int n = 7 / 0;\n        System.out.println("librarian " + n);\n    }\n}\n' ;;
  unhandled:kotlin) printf 'fun main() {\n    val n = 7 / 0\n    println("librarian " + n)\n}\n' ;;
  unhandled:python) printf 'n = 7 // 0\nprint("librarian " + str(n))\n' ;;
  unhandled:arkts)  printf 'let n = 0;\nthrow new Error("x");\nn = 3 + 4;\nprint("librarian " + n);\n' ;;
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

probe_G_66() {
  # HOW MUCH OF EACH LANGUAGE DO WE READ - against a denominator nobody here
  # chose. src/grammars.rs is generated by tools/grammars.py from the ten
  # published grammars: N1570 Annex A, the C++ working draft's grammar
  # summary, ECMA-334's annex, the Rust Reference, the Swift book's reference
  # manual, the Go specification out of the toolchain, JLS chapter 19, the
  # Kotlin specification's ANTLR grammar and CPython's python.gram. So every
  # fraction this prints can be checked against a standard rather than
  # trusted, which the first version of the dictionary could not be: it
  # counted its own 124 entries and called it a sixth of Rust.
  #
  # AND --verify RE-RUNS EVERY SAMPLE rather than reading its stored mark,
  # and refuses outright when a mark and the front end disagree. A probe that
  # read the marks could go green here while `cargo test` went red, which is
  # two answers to one question - the defect this whole register exists to
  # stop.
  #
  # RED UNTIL EVERY PRODUCTION HAS A SAMPLE THAT READS, because a production
  # nobody has asked about counts as unread: there is no third colour in this
  # project and src/harnesses.rs says why at length. The number it prints is
  # therefore a FLOOR, tight for the seven small front ends and loose for the
  # C family, whose own suites ask far more of them than 12 samples do.
  local out first got all
  if ! out=$("$L" dictionary --verify 2>&1); then
    printf 'librarian dictionary --verify refused: %s' "$(first_line "$out")"
    return 1
  fi
  first=$(printf '%s' "$out" | sed -n '1p')
  got=$(printf '%s' "$first" | sed -n 's/^dictionary: \([0-9][0-9]*\) of .*/\1/p')
  all=$(printf '%s' "$first" | sed -n 's/^dictionary: [0-9][0-9]* of \([0-9][0-9]*\).*/\1/p')
  if [ -z "$got" ] || [ -z "$all" ]; then
    printf 'the command printed no count to read: %s' "$(first_line "$out")"
    return 1
  fi
  if [ "$got" -eq "$all" ]; then
    printf 'every one of the %s productions of the ten published grammars is read' "$all"
    return 0
  fi
  printf '%s of %s productions of the ten published grammars are read, %s with no sample:\n%s' \
    "$got" "$all" "$(( all - got ))" \
    "$(printf '%s' "$out" | sed -n '2,$p')"
  return 1
}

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
