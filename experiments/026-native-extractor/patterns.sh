#!/usr/bin/env bash
#
# Experiment 026b - can libclang see the distinctions 010 measured?
#
# `publish.c` renders a published surface from libclang cursors instead of from
# clang's AST JSON. It cannot be byte-identical to `interface.rs`'s rendering,
# because the cursor API exposes no arbitrary node fields - so it is a second
# scheme, and a second scheme is worth nothing until it is shown to move on
# exactly the changes that matter and stay still on the ones that do not.
#
# 010's medium fixture has nine change patterns and a published answer for each,
# measured by comparing OBJECT BYTES rather than by reasoning about the source.
# This runs the libclang scheme over all nine and compares what it says moved
# against what 010 says should.
#
# THE TWO WAYS TO FAIL, AND THEY ARE NOT SYMMETRIC.
#
#   A declaration moves when 010 says nothing changed -> a wasted rebuild. Costs
#   time. 010's own `declarations` row wastes 2 of 290.
#
#   A declaration stays still when 010 says the object bytes moved -> A MISSED
#   CHANGE. Ships a stale artifact. This is the failure the whole project exists
#   to avoid, and the only one that makes the scheme unusable.
#
# So the report separates them and a missed change is a FAIL.
#
# It installs nothing and writes only under $OUT.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
OUT=${OUT:-/tmp/librarian-026b}
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang" ] || die "no clang at $P"
command -v gcc >/dev/null 2>&1 || die "no gcc"
C="$REPO/collection/c/medium"
[ -d "$C/src" ] || die "no medium fixture at $C"

LOCK="$OUT/run.lock"
if [ -e "$LOCK" ]; then
  die "$LOCK exists: another run is using $OUT, or one was killed."
fi
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

RD=$("$P/bin/clang" -print-resource-dir)
# The stale binary is removed first and gcc's status is checked, not the
# presence of a file. Piping gcc through `head` discarded its exit status,
# so a failed build left a PREVIOUS publish binary in place and the run
# continued against it - which is 003's defect exactly: looking for an
# output file instead of checking a status.
rm -f "$OUT/publish"
gcc -O2 -o "$OUT/publish" "$HERE/publish.c" \
  -I"$P/include" -L"$P/lib" -lclang -Wl,-rpath,"$P/lib" 2>&1 | head -10
[ -x "$OUT/publish" ] || die "publish.c did not build; see the errors above"

# 010's own answer, from its published table: which UNITS move per pattern under
# the declarations scheme. Written here so the comparison is against a figure
# this project committed rather than against whatever comes out today.
#
#   pattern                units 010 says move
expected_01="";                       # header comment: nothing
expected_02="";                       # header reorder: nothing
expected_03="";                       # a new declaration nobody cites
expected_04="scale";
expected_05="scale";
expected_06="perim main";
expected_07="area perim main";
expected_08="area scale";
expected_09="area";

stage() {                 # stage <dir> [variant]
  local d="$1" v="${2:-}"
  rm -rf "$d"; mkdir -p "$d" || return 1
  cp -r "$C/include" "$C/src" "$d/" || return 1
  [ -n "$v" ] && { cp -r "$C/variants/$v/." "$d/" || return 1; }
  return 0
}

# One unit's cited surface: the published declarations it can name. The spike
# does not implement the transitive use-set, so this is the whole published
# surface plus the unit's own declarations - deliberately conservative, and
# stated as such: a conservative set can waste a rebuild, never miss one.
surface() {               # surface <tree> <unit.c> <outfile>
  local t="$1" u="$2" o="$3"
  "$OUT/publish" ${MODE:-} "$t" "$t/src/$u" "$o" \
    -std=c17 -O2 -I"$t/include" -resource-dir "$RD" 2>"$o.err" || return 1
  sort -o "$o" "$o"
  return 0
}

UNITS=(area.c perim.c scale.c name.c main.c)

echo "######## 026b: the libclang scheme against 010's nine patterns ########"
echo "clang: $("$P/bin/clang" --version 2>&1 | head -1)"
echo
stage "$OUT/base" || die "cannot stage base"
for u in "${UNITS[@]}"; do
  surface "$OUT/base" "$u" "$OUT/base-$u.txt" \
    || die "the base surface for $u failed; see $OUT/base-$u.txt.err"
done
echo "  base: $(cat "$OUT/base-"*.txt | grep -c '^PUB' ) published rows over ${#UNITS[@]} units"
echo "  anonymous declarations interface.rs would refuse: $(cat "$OUT/base-"*.txt | grep -c '^ANON' || true)"
echo

run_table() {
printf '  %-22s %-18s %-18s %s\n' PATTERN "MOVED (libclang)" "010 SAYS" VERDICT
fails=0; wasted=0
for v in 01-header-comment 02-header-reorder 03-header-new-decl \
         04-inline-same-result 05-inline-new-result 06-decl-changed \
         07-struct-layout 08-macro-value 09-c-body; do
  [ -d "$C/variants/$v" ] || { echo "  skip $v: no such variant"; continue; }
  stage "$OUT/$v" "$v" || die "cannot stage $v"
  moved=""
  for u in "${UNITS[@]}"; do
    surface "$OUT/$v" "$u" "$OUT/$v-$u.txt" || { moved="$moved ${u%.c}(parse-failed)"; continue; }
    cmp -s "$OUT/base-$u.txt" "$OUT/$v-$u.txt" || moved="$moved ${u%.c}"
  done
  moved="${moved# }"
  eval "exp=\$expected_${v%%-*}"
  # A missed change is a unit 010 says moves that this scheme says did not.
  missed=""
  for e in $exp; do
    case " $moved " in *" $e "*) ;; *) missed="$missed $e";; esac
  done
  extra=""
  for m in $moved; do
    case " $exp " in *" $m "*) ;; *) extra="$extra $m";; esac
  done
  if [ -n "$missed" ]; then
    verdict="MISSED:${missed}"; fails=$((fails + 1))
  elif [ -n "$extra" ]; then
    verdict="wasted:${extra}"; wasted=$((wasted + 1))
  else
    verdict="exact"
  fi
  printf '  %-22s %-18s %-18s %s\n' "$v" "${moved:-none}" "${exp:-none}" "$verdict"
done

echo
}

# Both modes, so the use-set's effect is reported and not only its result.
echo "=== mode: the whole published surface (conservative by construction) ==="
MODE=--whole
for u in "${UNITS[@]}"; do
  surface "$OUT/base" "$u" "$OUT/base-$u.txt" || die "base $u (whole)"
done
run_table
whole_fails=$fails; whole_wasted=$wasted
echo
echo "=== mode: the transitive use-set, only what each unit cites ==="
MODE=
for u in "${UNITS[@]}"; do
  surface "$OUT/base" "$u" "$OUT/base-$u.txt" || die "base $u (cited)"
done
run_table
echo
echo "######## Result ########"
echo "  whole surface:  MISSED $whole_fails   wasted $whole_wasted"
echo "  the use-set:    MISSED $fails   wasted $wasted"
echo
if [ "$fails" -gt 0 ]; then
  echo "  The libclang scheme misses a change 010 measured in object bytes."
  echo "  That is the failure that ships, so the scheme is not usable as it"
  echo "  stands and porting the rest of the walk onto it would be building on"
  echo "  a floor that is already broken."
  exit 1
fi
echo "  No missed changes. The scheme sees every distinction 010 measured,"
echo "  and its imprecision - if any above - costs rebuilds rather than"
echo "  correctness. That is the direction a conservative scheme is allowed"
echo "  to be wrong in."
echo
echo "What is NOT shown: a key - nothing here is hashed; the 49-unit fixture;"
echo "C++; real history; any cost figure - 026's RESULT.md has those; and any"
echo "anonymous declaration, of which this fixture has none and libuv had 26."
