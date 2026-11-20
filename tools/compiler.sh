#!/usr/bin/env bash
# OUR C FRONT END OVER A REAL TREE, AND WHAT IT STILL REFUSES.
#
# The scanner has had a finish line for a long time: `librarian scan` prints
# how many files it could key and how many it REFUSED, and that refusal count
# is the honest measure of how far along a language's route is. The compiler
# had none. Its whole record was 318 cases in src/cc/check.sh - every one of
# them written by us, against our own idea of C - plus one commit message
# saying tinyxml2 passed its own suite once, by hand.
#
# A suite written by the author tests the author's beliefs. This asks a tree
# nobody here wrote.
#
# WHAT IT COUNTS, AND THE ONE DISTINCTION THAT MATTERS.
#
# Most of what a portability library refuses on a Linux host is not a gap in
# any compiler: libuv carries sources for Windows, AIX, Darwin, the BSDs,
# Haiku, Hurd, OS/390, QNX and Solaris, and gcc refuses those here too - they
# include `windows.h`. Counting them as failures would put the figure at 86%
# and hide the files that actually matter.
#
# SO EVERY REFUSAL IS PUT TO THE REAL COMPILER, which is check.sh's rule
# applied to attribution rather than to output: a file gcc also refuses is the
# input's problem, and a file gcc accepts is ours. Guessing from the error text
# instead got two of three wrong on the first run - it called `posix-poll.c`
# ours when gcc refuses it for the same reason, and let `bsd-proctitle.c` pass
# as a platform quirk when gcc compiles it happily.
#
# Without a control compiler the attribution falls back to that guess, and the
# output says which one it used. A missing header is a weak signal, not a
# verdict.
#
# WHAT IT DOES NOT ASK. Whether the program is CORRECT. `-fsyntax-only` says
# the front end read the file; src/cc/check.sh is the suite that compiles and
# RUNS each case against `cc`, and that is the only question that matters about
# a code generator. This one finds the input that suite has never been shown.
set -u

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/.." && pwd)
BIN=${BIN:-$SRC/target/release/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/release/librarian
[ -x "$BIN" ] || { echo "no binary at $BIN; cargo build --release"; exit 1; }

# The tree. libuv by default because 039 already chose it for this compiler and
# it is 331 files of C that nobody here wrote.
# THE SAME TREE, SPELLED THE WAY THE HOST YOU ARE STANDING ON SPELLS IT.
#
# Git Bash sees the Windows C: drive as /c and the distro sees it as /mnt/c,
# and this default was only ever right on one of them. The first run of this
# suite inside WSL aborted with "no tree at /c/Development/..." and printed no
# tally line at all - which the runner counts as a suite that said nothing,
# correctly, and which looked like a broken harness rather than a wrong path.
default_tree() {
  for c in /c/Development/repos/reference/libuv \
           /mnt/c/Development/repos/reference/libuv; do
    [ -d "$c" ] && { printf '%s' "$c"; return; }
  done
  # Neither is there: keep the first spelling so the error names a path.
  printf '%s' /c/Development/repos/reference/libuv
}
TREE=${TREE:-$(default_tree)}
[ -d "$TREE" ] || { echo "no tree at $TREE; TREE=<dir> to point this elsewhere"; exit 1; }

# The control compiler, which attributes every refusal. It is given the tree
# flags and NOT our system include path, because its own is built in - the two
# are then being asked the same question about the same file.
CONTROL=${CONTROL:-cc}
command -v "$CONTROL" >/dev/null 2>&1 || CONTROL=""
# Empty until the tree flags exist, so the self-test above can run on a host
# with no sysroot at all - its two cases include no project header.
CFLAGS_CONTROL=()
if [ -n "$CONTROL" ]; then
  echo "control: $CONTROL, which decides whether a refusal is ours"
else
  echo "control: NONE on this host, so attribution is a guess from the error text."
  echo "         CONTROL=<compiler> makes it a measurement."
fi

# classify <file> <our first error> -> yes if the refusal is the TREE's, no if
# it is OURS.
#
# One function because this is the part that was wrong first and it must not be
# wrong in two places. --self-test below runs it over two files whose answers
# are known.
classify() {
  local file=$1 first=$2
  if [ -n "$CONTROL" ]; then
    # The control decides it: ours is what the real compiler accepts and we do
    # not.
    if "$CONTROL" -fsyntax-only "${CFLAGS_CONTROL[@]}" "$file" >/dev/null 2>&1; then
      printf 'no'
    else
      printf 'yes'
    fi
    return
  fi
  # Without a control it is a guess from the error text, and the guess got two
  # of three wrong the first time it ran. Kept only so the harness still says
  # something on a host with no compiler, and the output says which was used.
  if printf '%s' "$first" | grep -q 'no such file on the include path'; then
    printf 'yes'
  else
    printf 'no'
  fi
}

# --self-test: the classifier over two files whose answer is known.
#
# IT IS HERE BECAUSE THIS LOGIC ALREADY PRODUCED A WRONG ANSWER. Reading the
# error text called `posix-poll.c` ours when the control refuses it too, and
# excused `bsd-proctitle.c` which the control compiles. The fix was to ask the
# control; this is what checks that the asking still works, and it needs no
# tree.
if [ "${1:-}" = "--self-test" ]; then
  [ -n "$CONTROL" ] || { echo "--self-test needs a control compiler; set CONTROL=<cc>"; exit 1; }
  # NOT mktemp. A control reached through a shim resolves paths across a
  # boundary, and the first run of this self-test failed because `/tmp/tmp.X`
  # on this side is not a path the other side has - which the test correctly
  # reported as "the control refuses it", because it did. The cases go
  # somewhere both sides can name.
  T=${WORK:-$HERE/compiler-work}/selftest
  rm -rf "$T"; mkdir -p "$T" || exit 1
  # AN ATTRIBUTE THAT CHANGES A TYPE: the control takes it, we do not. OURS.
  #
  # This was a variable-length array until that was implemented, and the check
  # below - that our own compiler still refuses the case - is what said so
  # rather than letting the self-test quietly pass on a case testing nothing.
  # So the case is now a refusal that is not waiting to be written: `mode`
  # changes a type, and dropping one silently is the defect that cost libuv
  # every epoll event, so this compiler stops instead and will go on stopping.
  printf 'typedef int qi __attribute__((mode(QI))); int main(void) { return sizeof(qi); }\n' > "$T/ours.c"
  # A header no Linux host has: the control refuses it too. THEIRS.
  printf '#include <windows.h>\nint main(void) { return 0; }\n' > "$T/theirs.c"
  # Counted rather than flagged, because the tally line below has to say how
  # many of the three failed and a flag can only say "at least one".
  fail=0
  a=$(classify "$T/ours.c" "changes the type and is not implemented")
  b=$(classify "$T/theirs.c" "windows.h: no such file on the include path")
  [ "$a" = "no" ] || { echo "FAIL a program the control accepts was called the tree's"; fail=$((fail + 1)); }
  [ "$b" = "yes" ] || { echo "FAIL a program the control refuses was called ours"; fail=$((fail + 1)); }
  # And our own compiler must really refuse the first one, or the case is
  # testing the control and not us.
  if "$BIN" cc -fsyntax-only "$T/ours.c" >/dev/null 2>&1; then
    echo "FAIL this compiler now accepts an attribute that changes a type; pick another case"
    fail=$((fail + 1))
  fi
  [ "$fail" = 0 ] && echo "self-test: the classifier agrees with the control in both directions"
  # Three questions, always all three asked: the two directions of the
  # classifier, and whether this compiler still refuses the case the first of
  # them rests on. The one line tools/all.sh reads; src/harnesses.rs declares
  # the number.
  printf 'tally %s asked=%d failed=%d\n' classifier 3 "$fail"
  exit "$fail"
fi

# The system include path, declared rather than ambient - identity.rs's rule.
# On a Linux host the toolchain standing next to us is asked for it. On a
# Windows host there is no such toolchain for a compiler that emits System V,
# so SYSROOT points at a copy of one: MSVC's headers are not the input this
# compiler was aimed at, and `__int64` in vadefs.h refuses on line 65 of the
# first header MSVC reads.
WORK=${WORK:-$HERE/compiler-work}
mkdir -p "$WORK" || exit 1
# A lock, as BENCHMARKING.md requires of any harness that writes into a
# directory and then reads it back.
LOCK=$WORK/.lock
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK; WORK=<dir> to run two at once"
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT


SYS=()
if [ -n "${SYSROOT:-}" ]; then
  for d in "$SYSROOT"/usr/lib/gcc/*/*/include "$SYSROOT/usr/include/x86_64-linux-gnu" \
           "$SYSROOT/usr/include"; do
    [ -d "$d" ] && SYS+=(-isystem "$d")
  done
else
  mapfile -t SYS < <(bash "$SRC/src/cc/sysinclude.sh")
fi
[ "${#SYS[@]}" -gt 0 ] || { echo "no system include path; set SYSROOT=<dir>"; exit 1; }
# An apostrophe inside ${x:-word} is a quote to bash, which cost a run of this
# harness to a parse error before the first file was read.
echo "sysroot: ${SYSROOT:-read from the toolchain by src/cc/sysinclude.sh}"

TREEFLAGS=(-I "$TREE/include" -I "$TREE/src" -I "$TREE/test"
           -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE)
FLAGS=("${SYS[@]}" "${TREEFLAGS[@]}")
CFLAGS_CONTROL=("${TREEFLAGS[@]}")

: > "$WORK/ours.txt"
: > "$WORK/platform.txt"
parse=0
ours=0
platform=0
total=0
while IFS= read -r f; do
  total=$((total + 1))
  if "$BIN" cc -fsyntax-only "${FLAGS[@]}" "$f" > "$WORK/one.txt" 2>&1; then
    parse=$((parse + 1))
    continue
  fi
  first=$(grep -m1 '^error' "$WORK/one.txt")
  theirs=$(classify "$f" "$first")
  if [ "$theirs" = yes ]; then
    platform=$((platform + 1))
    printf '%s\t%s\n' "${f#"$TREE"/}" \
      "$(printf '%s' "$first" | sed 's/^error: [^ ]*: //')" >> "$WORK/platform.txt"
  else
    ours=$((ours + 1))
    printf '%s\t%s\n' "${f#"$TREE"/}" "$(printf '%s' "$first" | sed 's/^error: [^ ]*: //')" \
      >> "$WORK/ours.txt"
  fi
done < <(find "$TREE" -name '*.c' | sort)

echo "tree:    $TREE"
echo "files:   $total C files"
echo
printf '%-10s %5s  %s\n' "parsed" "$parse" "the front end read the whole file"
printf '%-10s %5s  %s\n' "theirs" "$platform" "the control refuses them too, so they are the tree and not us"
printf '%-10s %5s  %s\n' "FAILED" "$ours" "the control builds them and we do not; all listed below"
echo

if [ "$ours" -gt 0 ]; then
  echo "what this front end cannot build"
  sort -t$'\t' -k2 "$WORK/ours.txt" | while IFS=$'\t' read -r file why; do
    printf '  %-56s %s\n' "$file" "$why"
  done
  echo
fi

echo "what the control cannot build either, commonest first"
cut -f2 "$WORK/platform.txt" \
  | sed 's/`[^`]*`/`X`/g; s/[0-9][0-9]*/N/g' \
  | sort | uniq -c | sort -rn | head -12

# ---------------------------------------------------------------- the gate
#
# THERE IS NO THIRD COLOUR.
#
# This harness spent its life as a "report": it counted what our front end
# could not read, printed the list, and exited 0. The register called it a row
# with no number that means green, and the runner named it at the end of every
# run while claiming nothing about it.
#
# That is a false green with the paperwork filled in. If the tests are green
# the thing works; if it does not work the tests are red. A file the control
# compiles and we do not is a FAILURE, and declaring the gap in a register
# does not change its colour - it only explains it.
#
# `asked` is every file put to both compilers. `failed` is the files the
# control built and we did not. The only way to green is to build them.

echo
printf 'tally %s asked=%d failed=%d\n' front-end "$total" "$ours"
[ "$ours" -eq 0 ]
