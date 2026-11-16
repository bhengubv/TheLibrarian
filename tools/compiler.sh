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
TREE=${TREE:-/c/Development/repos/reference/libuv}
[ -d "$TREE" ] || { echo "no tree at $TREE; TREE=<dir> to point this elsewhere"; exit 1; }

# The system include path, declared rather than ambient - identity.rs's rule.
# On a Linux host the toolchain standing next to us is asked for it. On a
# Windows host there is no such toolchain for a compiler that emits System V,
# so SYSROOT points at a copy of one: MSVC's headers are not the input this
# compiler was aimed at, and `__int64` in vadefs.h refuses on line 65 of the
# first header MSVC reads.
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

# The control compiler, which attributes every refusal. It is given the tree
# flags and NOT our system include path, because its own is built in - the two
# are then being asked the same question about the same file.
CONTROL=${CONTROL:-cc}
command -v "$CONTROL" >/dev/null 2>&1 || CONTROL=""
CFLAGS_CONTROL=("${TREEFLAGS[@]}")
if [ -n "$CONTROL" ]; then
  echo "control: $CONTROL, which decides whether a refusal is ours"
else
  echo "control: NONE on this host, so attribution is a guess from the error text."
  echo "         CONTROL=<compiler> makes it a measurement."
fi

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
  if [ -n "$CONTROL" ]; then
    # The control decides it: ours is what gcc accepts and we do not.
    if "$CONTROL" -fsyntax-only "${CFLAGS_CONTROL[@]}" "$f" >/dev/null 2>&1; then
      theirs=no
    else
      theirs=yes
    fi
  elif printf '%s' "$first" | grep -q 'no such file on the include path'; then
    theirs=yes
  else
    theirs=no
  fi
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
printf '%-10s %5s  %s\n' "OURS" "$ours" "the control compiles them and we do not; all listed below"
echo

if [ "$ours" -gt 0 ]; then
  echo "what this front end still refuses"
  sort -t$'\t' -k2 "$WORK/ours.txt" | while IFS=$'\t' read -r file why; do
    printf '  %-56s %s\n' "$file" "$why"
  done
  echo
fi

echo "what the control refuses as well, commonest first"
cut -f2 "$WORK/platform.txt" \
  | sed 's/`[^`]*`/`X`/g; s/[0-9][0-9]*/N/g' \
  | sort | uniq -c | sort -rn | head -12
