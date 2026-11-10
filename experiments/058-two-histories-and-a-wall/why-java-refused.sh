#!/usr/bin/env bash
# The second of rung 7's gates: what every refusal actually was.
#
# A refusal is the safe direction - the unit is rebuilt and nothing is claimed
# about it - but an unexplained refusal is also where a route hides. 055
# classified Go's 57 and found 43 of them were a module graph aged past Go
# 1.27.3, which is a fact about the fixture rather than about the route. This
# does the same for Java's.
#
# It re-runs the route at each refusing (unit, commit) pair, on its own clone,
# and prints the first error javac gave. Reads the fixture read-only and writes
# only under WORK.
#
#     bash why-java-refused.sh <fixture> <work-dir>...
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN=${BIN:-"$ROOT/target/debug/librarian.exe"}
FIXTURE=${1:?a fixture is required}; shift
[ "$#" -ge 1 ] || { echo "no slice directories given"; exit 2; }

JBR=${JBR:-"/c/Program Files/Android/Android Studio/jbr/bin"}
JAVAC=${JAVAC:-"$JBR/javac.exe"}
JAVAP=${JAVAP:-"$JBR/javap.exe"}
JAVA_DEPS=${JAVA_DEPS:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/java-deps"}
SCOPE=${SCOPE:-src/main/java}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-058-java-refusals"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
CP=""
for j in "$JAVA_DEPS"/*.jar; do [ -f "$j" ] && CP="$CP$(cygpath -w "$j");"; done
[ -n "$CP" ] || { echo "no jars under $JAVA_DEPS"; exit 1; }

rm -rf "$WORK"; mkdir -p "$WORK"
CLONE="$WORK/clone"
# LFS off, for the reason the replay harness documents: a repository that
# keeps binaries in LFS cannot be checked out from a local clone, and every
# checkout here would fail silently and explain nothing.
git clone -c filter.lfs.smudge=cat -c filter.lfs.process= \
    -c filter.lfs.required=false --quiet --no-hardlinks "$FIXTURE" "$CLONE" \
  || { echo "clone failed"; exit 1; }

: >"$WORK/refusals.tsv"
for w in "$@"; do
  [ -f "$w/events.tsv" ] && grep -P '\tREFUSED$' "$w/events.tsv" >> "$WORK/refusals.tsv"
done
n=$(wc -l < "$WORK/refusals.tsv")
echo
echo "$n refusals to explain, out of $FIXTURE"
echo

: >"$WORK/causes.txt"
while IFS=$'\t' read -r sha unit _d _v; do
  full=$(git -C "$CLONE" rev-parse "$sha" 2>/dev/null) || { echo "  $sha unknown"; continue; }
  git -C "$CLONE" checkout --quiet --force "$full" 2>/dev/null || { echo "  $sha checkout failed"; continue; }
  [ -f "$CLONE/$unit" ] || { printf '  %-10s %-44s the file is not there at that commit\n' "$sha" "$(basename "$unit")"; echo "absent" >>"$WORK/causes.txt"; continue; }
  rm -rf "$WORK/out" "$WORK/cat"; mkdir -p "$WORK/out"
  out=$("$BIN" interface "$(cygpath -w "$CLONE/$unit")" --language java \
          --module-name "$(basename "$unit" .java)" --out "$(cygpath -w "$WORK/out")" \
          --root "$(cygpath -w "$CLONE/$SCOPE")" --catalogue "$(cygpath -w "$WORK/cat")" \
          --fresh -- "$(cygpath -w "$JAVAC")" -implicit:none -nowarn \
             -sourcepath "$(cygpath -w "$CLONE/$SCOPE")" -classpath "$CP" \
          -- "$(cygpath -w "$JAVAP")" 2>&1)
  # The product's own message is `error: <tool> failed (N): <the diagnostic>`,
  # so the diagnostic is what comes after the exit code - taking the first
  # `error:` instead printed the path to javac thirteen times.
  first=$(printf '%s' "$out" | grep -m1 'failed (' \
          | sed 's/.*failed ([0-9]*): //' | sed 's/^.*\.java:[0-9]*: //' \
          | cut -c1-72)
  if printf '%s' "$out" | grep -q '^surface'; then
    first="it surfaces now - the refusal was not reproducible"
  fi
  printf '  %-10s %-40s %s\n' "$sha" "$(basename "$unit")" "${first:-no error text}"
  echo "${first:-no error text}" >>"$WORK/causes.txt"
done <"$WORK/refusals.tsv"

echo
echo "by cause"
sed 's/[0-9][0-9]*/N/g' "$WORK/causes.txt" | sort | uniq -c | sort -rn | sed 's/^/   /'
echo
echo "everything written under $WORK"
