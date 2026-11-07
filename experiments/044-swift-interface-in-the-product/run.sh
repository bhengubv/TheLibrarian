#!/usr/bin/env bash
# Experiment 044 — rung 5 for Swift: the module interface, consumed by the
# product rather than by a shell script.
#
# [003](../003-swift-interface-stability/RESULT.md) established that a Swift
# module interface is stable under a comment, a body change and a new private
# member, and moves on a new public method. It established that with `swiftc`
# and `shasum` in a shell script, and nothing in `src/` could do it.
#
# This runs the same five Collection variants through `librarian swift-module`,
# which emits the interface, lifts the compiler's version out of the header, and
# hashes what is left. Same question, asked by the thing that would have to
# answer it in a build.
#
# Two differences from 003, and both are corrections:
#
#   - The compiler's EXIT STATUS decides. 003 looked for an interface file
#     afterwards and found a stale one from the previous variant, so a variant
#     that has never compiled was recorded as a PASS. Here a failed compile is a
#     refusal with the compiler's own first error line.
#   - Provenance is lifted from TWO header lines. 6.4.1 writes the compiler
#     version into `swift-compiler-version` and again into
#     `swift-module-flags-ignorable`, and 003's quoted header had three lines
#     where the real one has four.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
COLL="$ROOT/collection/swift"
BIN="$ROOT/target/debug/librarian.exe"
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-044"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }

# BENCHMARKING.md's run lock, before the clear.
mkdir -p "$WORK"
LOCK="$WORK/.lock"
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK. Set WORK to run two at once."
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

CAT="$WORK/catalogue"
rm -rf "$CAT"

run_variant() {
  local v=$1
  local d="$WORK/$v"
  rm -rf "$d"; mkdir -p "$d/src" "$d/out"
  # Every variant is compiled as the SAME module from the SAME path, so the
  # only thing that differs between two runs is the source's content.
  cp "$COLL/$v.swift" "$d/src/Demo.swift"
  # --fresh because this is a stability check: it has to ask the compiler every
  # time, not answer from the fingerprint it recorded on the previous variant.
  # MSYS_NO_PATHCONV, because Git Bash rewrites `/c` into `C:\` and cmd then
  # prints its banner and exits without running anything — which arrived as
  # five refusals and looked like a finding about Swift rather than a defect in
  # this script.
  MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$HERE/with-msvc.cmd")" "$(cygpath -w "$BIN")" \
      interface "$(cygpath -w "$d/src/Demo.swift")" --language swift \
      --module-name Demo --out "$(cygpath -w "$d/out")" \
      --root "$(cygpath -w "$d/src")" --catalogue "$(cygpath -w "$CAT")" \
      --fresh -- swiftc >"$d/log" 2>&1
  local status=$?
  if [ $status -ne 0 ]; then
    echo "REFUSED|$(grep -m1 -i 'error' "$d/log" | tr -d '\r' | cut -c1-72)"
    return
  fi
  local surface declares
  surface=$(grep -m1 '^surface' "$d/log" | awk '{print $2}' | tr -d '\r')
  declares=$(grep -m1 '^declares' "$d/log" | awk '{print $2}' | tr -d '\r')
  if [ -z "$surface" ]; then
    echo "REFUSED|no surface digest in the output"
    return
  fi
  echo "$surface|$declares public names"
}

echo
echo "Experiment 044 — Swift's own interface, through the product"
echo "Collection: $COLL  (frozen)"
echo
printf "%-16s %-14s %-9s %s\n" variant surface verdict note
printf "%-16s %-14s %-9s %s\n" ------- ------- ------- ----

BASE=""
for v in v0-baseline v1-comment v2-body v3-private v4-newpublic; do
  out=$(run_variant "$v")
  digest=${out%%|*}
  note=${out#*|}
  if [ "$digest" = "REFUSED" ]; then
    printf "%-16s %-14s %-9s %s\n" "$v" "-" "REFUSED" "$note"
    continue
  fi
  if [ -z "$BASE" ]; then
    BASE="$digest"
    printf "%-16s %-14s %-9s %s\n" "$v" "$digest" "baseline" "$note"
  elif [ "$digest" = "$BASE" ]; then
    printf "%-16s %-14s %-9s %s\n" "$v" "$digest" "same" "$note"
  else
    printf "%-16s %-14s %-9s %s\n" "$v" "$digest" "CHANGED" "$note"
  fi
done

# ------------------------------------------------------- the cheap question --
# The route's own claim: a module whose sources have not moved cannot have a
# different surface, so the compiler should not be run at all the second time.
echo
d="$WORK/v0-baseline"
first=$(MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$HERE/with-msvc.cmd")" "$(cygpath -w "$BIN")" \
    interface "$(cygpath -w "$d/src/Demo.swift")" --language swift --module-name Demo \
    --out "$(cygpath -w "$d/out")" --root "$(cygpath -w "$d/src")" \
    --catalogue "$(cygpath -w "$CAT")" -- swiftc 2>&1 | grep -m1 '^verdict' | tr -d '\r')
echo "asking twice about an unchanged module: ${first:-no verdict}"
echo
echo "lifted out of the header before hashing:"
grep '^lifted' "$WORK/v0-baseline/log" 2>/dev/null | tr -d '\r' | sed 's/^/  /'
