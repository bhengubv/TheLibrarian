#!/usr/bin/env bash
# Experiment 047 — a Swift module replayed over its own history.
#
# Rung 7, for Swift. [044](../044-swift-interface-in-the-product/RESULT.md) put
# the module interface into the product and [045](../045-declared-interfaces/RESULT.md)
# measured it against the scanner on five variants somebody chose. Neither says
# what it would have been worth on history nobody chose.
#
# The question, and it is the only one here: over real commits, how many times
# would a dependent of this module have been rebuilt by the timestamp rule, and
# how many of those does identity avoid?
#
# THE FIXTURE, AND WHY IT IS THIS SMALL ONE.
#
# Three Swift packages on this machine have real history. Two cannot be used:
#
#   CircleAI/swift     75 commits, 321 files — imports CryptoKit and Network,
#                      which are Apple-only. It does not compile on Windows at
#                      all, so there is no interface to key.
#   aether-protocol    81 commits, 180 files — its targets depend on
#                      swift-crypto from GitHub. Fetching it is a download
#                      rather than a measurement.
#
# So: aether-media's AetherNetMedia target. Foundation only, no external
# packages, and it compiles here — a control emitted 108 public names in 17.3
# seconds before this script existed. It is THIN: 3 source files and 10
# commits. The number it produces is a real number about a small module, and
# the RESULT says so rather than implying a tree it did not run on.
#
# It clones the fixture and never touches the original. Reads the toolchain
# read-only. Writes only under WORK.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
MSVC="$ROOT/experiments/044-swift-interface-in-the-product/with-msvc.cmd"
FIXTURE=${FIXTURE:-/c/Development/repos/aether-media}
SUBDIR=${SUBDIR:-swift}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-047"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
[ -d "$FIXTURE/.git" ] || { echo "no git history at $FIXTURE"; exit 1; }

mkdir -p "$WORK"
LOCK="$WORK/.lock"
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK. Set WORK to run two at once."
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

CLONE="$WORK/clone"
CAT="$WORK/catalogue"
rm -rf "$CLONE" "$CAT"

# The ORIGINAL is never checked out. Experiment 002 set that rule and it has
# not been broken since: a replay that moves the user's working tree is a
# replay that can lose their work.
git clone --quiet --no-hardlinks "$FIXTURE" "$CLONE" 2>/dev/null \
  || { echo "could not clone $FIXTURE"; exit 1; }

# The library target's sources, discovered per commit rather than assumed.
#
# A directory under Sources/ holding a main.swift is an executable target, and
# an executable publishes nothing a dependent imports. Everything else under
# Sources/ is the library. Discovered each time because this history RENAMES
# the module twice, and a replay that hard-coded the path would have reported
# the rename as the module vanishing.
sources_of() {
  local base="$CLONE/$SUBDIR/Sources"
  [ -d "$base" ] || return 1
  local d
  for d in "$base"/*/; do
    [ -d "$d" ] || continue
    [ -f "$d/main.swift" ] && continue
    find "$d" -name "*.swift" | sort
    # The first library target found. This package has exactly one.
    return 0
  done
  return 1
}

module_of() {
  local base="$CLONE/$SUBDIR/Sources" d
  for d in "$base"/*/; do
    [ -d "$d" ] || continue
    [ -f "$d/main.swift" ] && continue
    basename "$d"
    return 0
  done
  return 1
}

# A digest over the module's source BYTES: what the timestamp rule reacts to.
bytes_of() {
  local f
  while IFS= read -r f; do
    printf '%s ' "${f#"$CLONE/"}"
    sha256sum "$f" | awk '{print $1}'
  done | sha256sum | awk '{print substr($1,1,12)}'
}

# The module's published surface, through the route 044 built.
surface_of() {
  local module=$1 out=$2; shift 2
  local args=()
  local f
  for f in "$@"; do args+=("$(cygpath -w "$f")"); done
  MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$MSVC")" "$(cygpath -w "$BIN")" \
      interface "${args[@]}" \
      --language swift --module-name "$module" \
      --out "$(cygpath -w "$out")" \
      --root "$(cygpath -w "$CLONE")" \
      --catalogue "$(cygpath -w "$CAT")" --fresh -- swiftc 2>&1
}

echo
echo "Experiment 047 — a Swift module replayed over its own history"
echo "fixture  $FIXTURE/$SUBDIR"
echo

COMMITS=$(git -C "$CLONE" log --reverse --first-parent --format=%H -- "$SUBDIR")
n=$(echo "$COMMITS" | grep -c .)
echo "$n commits touch $SUBDIR/, oldest first"
echo

printf "%-10s %-16s %-6s %-14s %-14s %s\n" \
  commit subject files bytes surface verdict
printf "%-10s %-16s %-6s %-14s %-14s %s\n" \
  ------ ------- ----- ----- ------- -------

prev_bytes=""; prev_surface=""
touched=0; moved=0; avoided=0; refused=0; replayed=0
i=0
for sha in $COMMITS; do
  i=$((i + 1))
  git -C "$CLONE" checkout --quiet "$sha" 2>/dev/null || continue
  subject=$(git -C "$CLONE" log -1 --format=%s "$sha" | cut -c1-16)

  if ! mapfile -t SRC < <(sources_of); then SRC=(); fi
  if [ ${#SRC[@]} -eq 0 ]; then
    printf "%-10s %-16s %-6s %s\n" "${sha:0:8}" "$subject" 0 "no library target at this commit"
    continue
  fi
  module=$(module_of)
  b=$(printf '%s\n' "${SRC[@]}" | bytes_of)

  out="$WORK/out/$i"; rm -rf "$out"; mkdir -p "$out"
  log=$(surface_of "$module" "$out" "${SRC[@]}")
  s=$(echo "$log" | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r')
  if [ -z "$s" ]; then
    refused=$((refused + 1))
    why=$(echo "$log" | grep -m1 -i error | tr -d '\r' | cut -c1-40)
    printf "%-10s %-16s %-6s %-14s %s\n" \
      "${sha:0:8}" "$subject" "${#SRC[@]}" "$b" "REFUSED ${why:-no surface}"
    continue
  fi
  replayed=$((replayed + 1))

  verdict="first"
  if [ -n "$prev_bytes" ]; then
    if [ "$b" = "$prev_bytes" ]; then
      verdict="module untouched"
    else
      touched=$((touched + 1))
      if [ "$s" = "$prev_surface" ]; then
        moved=$moved
        avoided=$((avoided + 1))
        verdict="AVOIDED"
      else
        moved=$((moved + 1))
        verdict="propagates"
      fi
    fi
  fi
  printf "%-10s %-16s %-6s %-14s %-14s %s\n" \
    "${sha:0:8}" "$subject" "${#SRC[@]}" "$b" "$s" "$verdict"
  prev_bytes="$b"; prev_surface="$s"
done

echo
echo "what the replay says"
printf "  %-34s %s\n" "commits touching $SUBDIR/" "$n"
printf "  %-34s %s\n" "replayed (an interface emitted)" "$replayed"
printf "  %-34s %s\n" "refused (would not compile)" "$refused"
printf "  %-34s %s\n" "the module's bytes changed" "$touched"
printf "  %-34s %s\n" "its surface moved - propagates" "$moved"
printf "  %-34s %s\n" "surface held - AVOIDED" "$avoided"
if [ "$touched" -gt 0 ]; then
  printf "  %-34s %s%%\n" "of the rebuilds timestamps would do" \
    "$((avoided * 100 / touched))"
fi
echo
echo "A rebuild the timestamp rule would do, that identity does not, is an"
echo "AVOIDED row. It is not a cost measurement: nothing here compiles a"
echo "DEPENDENT, so what each avoided rebuild would have cost is unmeasured."
