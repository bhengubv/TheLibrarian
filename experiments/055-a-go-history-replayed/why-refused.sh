#!/usr/bin/env bash
# Why each refusal refused. Re-runs `go list -export` at the commit that
# refused and keeps the first error, then buckets them.
#
# A refusal is the route failing closed - principle 7, when certainty is
# unavailable the answer is "changed" - so these events are excluded from the
# avoided/events ratio rather than counted as holds. That is only honest if
# the REASON is known, which is what this prints.
#
#   bash experiments/055-a-go-history-replayed/why-refused.sh <work-dir>
#
# Checks out commits in <work-dir>/clone, which the replay already owns.
# Writes <work-dir>/refusals.tsv. Needs go on PATH.
set -u

WORK=${1:?usage: why-refused.sh <work-dir>}
CLONE="$WORK/clone"
EVENTS="$WORK/events.tsv"
OUT="$WORK/refusals.tsv"
GO=${GO:-go}

[ -f "$EVENTS" ] || { echo "no events.tsv in $WORK"; exit 1; }
command -v "$GO" >/dev/null || { echo "go is not on PATH"; exit 1; }

: > "$OUT"
awk -F'\t' '$4=="REFUSED"{print $1"\t"$2}' "$EVENTS" | sort > "$WORK/.refs"
n=$(grep -c . < "$WORK/.refs")
echo "$n refusals, re-running each one"

last=
while IFS=$(printf '\t') read -r sha unit; do
  if [ "$sha" != "$last" ]; then
    git -C "$CLONE" checkout --quiet --force "$sha" 2>/dev/null
    last=$sha
  fi
  err=$( cd "$CLONE" && "$GO" list -export -trimpath -f '{{.Export}}' \
           "./$unit" 2>&1 | grep -v '^#' | head -1 )
  printf '%s\t%s\t%s\n' "$sha" "$unit" "$err" >> "$OUT"
done < "$WORK/.refs"
rm -f "$WORK/.refs"

echo
echo "by cause"
awk -F'\t' '{
  e = $3
  if (e ~ /pkg.mod/ ) c = "a DEPENDENCY no longer compiles with this Go"
  else if (e == "")   c = "no error now - refused for some other reason"
  else                c = "the TREE did not typecheck at that commit"
  n[c]++
} END { for (k in n) printf "  %4d  %s\n", n[k], k }' "$OUT"

echo
echo "the distinct first errors"
cut -f3 "$OUT" | sed 's/:[0-9]*:[0-9]*:/:/' | sort | uniq -c | sort -rn
echo
echo "every refusal is in $OUT"
