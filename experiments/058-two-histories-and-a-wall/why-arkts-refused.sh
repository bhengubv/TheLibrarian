#!/usr/bin/env bash
# The second of rung 7's gates, for ArkTS: what its refusals actually were.
#
# ArkTS's replay refuses far more than any other language here - 496 of 558
# attempts on OpenHarmony's notes - so the classification is not a footnote,
# it IS the result. If those are type errors against an SDK the tree was not
# written for, the figure is a small true measurement on a rotted fixture; if
# they are crashes or missing modules, the route is still wrong.
#
# It re-runs the route at a sample of refusing (unit, commit) pairs and buckets
# the first diagnostic. A sample, not all of them, because each one is a whole
# program build over 512 SDK declarations - the replay itself took two hours.
#
#     bash why-arkts-refused.sh <fixture> <replay-work-dir>
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN=${BIN:-"$ROOT/target/debug/librarian.exe"}
FIXTURE=${1:?a fixture is required}
REPLAY=${2:?the replay work directory is required}
N=${N:-24}

SDK=${SDK:-/c/Development/toolchains/arkts/sdk/ets}
EMIT=${EMIT:-"$HERE/arkts-emit.js"}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-058-arkts-refusals"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
[ -f "$REPLAY/events.tsv" ] || { echo "no events.tsv under $REPLAY"; exit 1; }
[ -f "$REPLAY/base-tsconfig.json" ] || { echo "no base-tsconfig.json under $REPLAY"; exit 1; }

rm -rf "$WORK"; mkdir -p "$WORK"
CLONE="$WORK/clone"
# LFS off, for the reason the replay harness documents: a repository that
# keeps binaries in LFS cannot be checked out from a local clone, and every
# checkout here would fail silently and explain nothing.
git clone -c filter.lfs.smudge=cat -c filter.lfs.process= \
    -c filter.lfs.required=false --quiet --no-hardlinks "$FIXTURE" "$CLONE" \
  || { echo "clone failed"; exit 1; }

# The replay's own config, so the sample is explained under the conditions it
# refused under. Its `paths` point at the replay's clone, so they are rewritten
# to this one - the only edit.
"${PY:-python}" - "$REPLAY/base-tsconfig.json" "$WORK/base.json" \
    "$(cygpath -w "$REPLAY/clone")" "$(cygpath -w "$CLONE")" <<'PY'
import io, json, sys
src, dst, was, now = sys.argv[1:5]
text = io.open(src, encoding="utf-8").read()
cfg = json.loads(text.replace(was.replace("\\", "/"), now.replace("\\", "/"))
                     .replace(was.replace("\\", "\\\\"), now.replace("\\", "\\\\")))
io.open(dst, "w", encoding="utf-8").write(json.dumps(cfg))
print("  config rewritten onto this clone")
PY

grep -P '\tREFUSED$' "$REPLAY/events.tsv" > "$WORK/refusals.tsv"
total=$(wc -l < "$WORK/refusals.tsv")
step=$(( total / N )); [ "$step" -lt 1 ] && step=1
awk -v s="$step" 'NR % s == 1' "$WORK/refusals.tsv" | head -"$N" > "$WORK/sample.tsv"
echo
echo "$total refusals, explaining every ${step}th - $(wc -l < "$WORK/sample.tsv") of them"
echo

: >"$WORK/causes.txt"
while IFS=$'\t' read -r sha unit _d _v; do
  full=$(git -C "$CLONE" rev-parse "$sha" 2>/dev/null) || { echo "  $sha unknown"; continue; }
  git -C "$CLONE" checkout --quiet --force "$full" 2>/dev/null || continue
  [ -f "$CLONE/$unit" ] || { echo "absent at that commit" >>"$WORK/causes.txt"; continue; }
  rm -rf "$WORK/out" "$WORK/cat"; mkdir -p "$WORK/out"
  out=$(ETS_LOADER="$(cygpath -w "$SDK/build-tools/ets-loader")" "$BIN" interface \
          "$(cygpath -w "$CLONE/$unit")" --language arkts \
          --module-name "$(basename "$unit" .ets)" --out "$(cygpath -w "$WORK/out")" \
          --root "$(cygpath -w "$CLONE")" --catalogue "$(cygpath -w "$WORK/cat")" \
          --fresh -- node "$(cygpath -w "$EMIT")" \
             --base-config "$(cygpath -w "$WORK/base.json")" 2>&1)
  if printf '%s' "$out" | grep -q '^surface'; then
    cause="it surfaces now - not reproducible"
  else
    cause=$(printf '%s' "$out" | grep -m1 'failed (' | sed 's/.*failed ([0-9]*): //')
    code=$(printf '%s' "$cause" | grep -oE 'error TS[0-9]+' | head -1)
    [ -n "$code" ] && cause="$code $(printf '%s' "$cause" | sed 's/.*error TS[0-9]*: //' | cut -c1-54)"
  fi
  printf '  %-10s %-34s %s\n' "$sha" "$(basename "$unit")" "${cause:-no error text}"
  printf '%s\n' "${cause:-no error text}" >>"$WORK/causes.txt"
done <"$WORK/sample.tsv"

echo
echo "by cause"
sed "s/'[^']*'/'X'/g" "$WORK/causes.txt" | sort | uniq -c | sort -rn | sed 's/^/   /'
echo
echo "everything written under $WORK"
