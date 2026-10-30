#!/usr/bin/env bash
#
# Experiment 006 - does a rebuild stop at the interface boundary?
#
# Experiment 001 established which changes to the Library leave its interface
# byte-identical. Experiment 002 found that 55% of real commits to a real
# project were changes of that kind. Neither of them built a dependent, so
# neither could say whether the saving is real.
#
# This one does. App cites Library. For each change pattern: is App recognised,
# or is it rebuilt? Under the timestamp rule App is rebuilt every single time,
# because Library's output is always newer than App's.
#
# Two rules this harness follows, both learned the hard way in 005:
#
#   - Every command's exit status is checked. Experiment 003 looked for an
#     output file instead and read a stale artifact from the previous variant,
#     which is how it reported a PASS for an input that had never compiled.
#   - Every variant is proved to build before it is trusted as a control. A
#     frozen input that has never been compiled is not a control.
#
# Nothing here writes to the repository. The Collection is copied to a scratch
# directory and the variants are swapped in there.

set -u

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
LIBRARIAN="$REPO/target/release/librarian.exe"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-006}"
CAT="$WORK/catalogue"
# Validating the Collection means building every variant, which would leave
# every answer already on the shelf before the first measurement. So the gate
# gets a catalogue of its own and the measurement starts cold. Found by this
# harness reporting FAIL on its first run, which is what the control is for.
GATE_CAT="$WORK/gate-catalogue"
TREE="$WORK/csharp"
APP="$TREE/App/App.csproj"
LIB_SRC="$TREE/Library/Api.cs"

# Experiment 001's finding, as the control. "yes" means the interface changed,
# so a dependent genuinely has to be rebuilt and anything else would be wrong.
declare -A MUST_PROPAGATE=(
  [01-comment]=no
  [02-formatting]=no
  [03-body]=no
  [04-body-other]=no
  [05-private-member]=no
  [06-internal-type]=yes
  [07-doc-comment]=no
  [08-new-public]=yes
  [09-signature]=yes
)
ORDER=(01-comment 02-formatting 03-body 04-body-other 05-private-member \
       06-internal-type 07-doc-comment 08-new-public 09-signature)

die() { echo "ABORTED: $*" >&2; exit 1; }

[ -x "$LIBRARIAN" ] || die "no librarian at $LIBRARIAN - build it first: cargo build --release"
command -v dotnet >/dev/null || die "dotnet is not on PATH"

# A run lock. This experiment clears $WORK and then measures inside it, so two
# concurrent runs delete each other's trees mid-flight - and the symptom is not
# an error about collisions but empty variables and a plausible-looking table.
# 018 recorded this as "my probe raced itself"; 010 rediscovered it. Set WORK to
# run two of these at once on purpose.
LOCK="$WORK/run.lock"
if [ -e "$LOCK" ]; then
  die "$LOCK exists: another run is using $WORK, or one was killed. Remove it, \
or set WORK to a directory of your own."
fi
rm -rf "$WORK" || die "cannot clear $WORK"
mkdir -p "$WORK" || die "cannot create $WORK"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT
cp -r "$REPO/collection/csharp" "$TREE" || die "cannot copy the Collection"
rm -rf "$TREE/Library/obj" "$TREE/Library/bin" "$TREE/App/obj" "$TREE/App/bin"

echo "toolchain: dotnet $(dotnet --version)"
echo "librarian: $("$LIBRARIAN" --help >/dev/null 2>&1 && echo present)"
echo

# ---------------------------------------------------------------- the machine

for c in "$CAT" "$GATE_CAT"; do
  "$LIBRARIAN" assess --catalogue "$c" >"$WORK/assess.txt" 2>&1 \
    || die "assess failed - see $WORK/assess.txt"
done
grep -E '^(description|imposed)' "$WORK/assess.txt"
echo

# ------------------------------------------------- one build, status checked

OUT="$WORK/out.txt"
USING="$CAT"

build() {
  "$LIBRARIAN" build "$APP" --catalogue "$USING" >"$OUT" 2>&1
  local status=$?
  if [ $status -ne 0 ]; then
    echo "  librarian exited $status:" >&2
    sed 's/^/    /' "$OUT" >&2
    return $status
  fi
  return 0
}

# Column from a work's row in the table: 2=identity 3=publishes 6=ms 7=verdict
field() { awk -v w="$1" -v c="$2" '$1==w {print $c}' "$OUT"; }

# Prove the artifact we handed back is usable, not merely present. A restored
# output that does not run would be a wrong answer dressed as a fast one.
runs() {
  local exe
  exe="$(find "$TREE/App/bin" -name App.dll -print -quit 2>/dev/null)"
  [ -n "$exe" ] || { echo "no App.dll"; return 1; }
  if dotnet "$exe" >"$WORK/app.txt" 2>&1 \
     && grep -q "Catalogue with 2 entries" "$WORK/app.txt"; then
    echo ok
  else
    echo "BROKEN"
    return 1
  fi
}

# ----------------------------------------------------- validate the Collection

echo "=== Gate: every variant compiles ==="
USING="$GATE_CAT"
for v in 00-baseline "${ORDER[@]}"; do
  cp "$TREE/variants/$v.cs" "$LIB_SRC" || die "no variant $v"
  if build; then
    printf '  %-18s compiles\n' "$v"
  else
    die "$v does not compile - it cannot serve as a control"
  fi
done
USING="$CAT"
echo

# ------------------------------------------------------------------- baseline

echo "=== Gate: an unchanged tree is recognised ==="
cp "$TREE/variants/00-baseline.cs" "$LIB_SRC"
build || die "baseline build failed"
build || die "baseline rebuild failed"
base_lib_iface="$(field Library 3)"
base_app_id="$(field App 2)"
recognised="$(grep -c 'RECOGNISED' "$OUT")"
echo "  Library publishes  $base_lib_iface"
echo "  App identity       $base_app_id"
echo "  second run         $recognised of 2 works recognised"
if [ "$recognised" -ne 2 ]; then
  die "an unchanged tree was not recognised - nothing below would mean anything"
fi
echo "  App still runs     $(runs)"
echo

# -------------------------------------------------------------- the variants

echo "=== Change patterns ==="
printf '  %-18s %-14s %-11s %-11s %-7s %s\n' \
       CHANGE "LIB PUBLISHES" "LIB" "APP" "APP MS" "RIPPLE"
stopped=0
wrong=0
app_ms_total=0
app_ms_built=0
app_builds=0
for v in "${ORDER[@]}"; do
  cp "$TREE/variants/$v.cs" "$LIB_SRC" || die "no variant $v"
  build || die "$v failed to build"

  lib_iface="$(field Library 3)"
  lib_verdict="$(field Library 7)"
  app_verdict="$(field App 7)"
  # Durations are reported in milliseconds to one decimal since 007; bash
  # arithmetic is integer only, so the fraction comes off for the totals.
  app_ms="$(field App 6)"
  app_ms="${app_ms%%.*}"

  app_ms_total=$((app_ms_total + app_ms))
  if [ "$app_verdict" = "RECOGNISED" ]; then
    ripple=stopped
    propagated=no
  else
    ripple=propagated
    propagated=yes
    app_ms_built=$((app_ms_built + app_ms))
    app_builds=$((app_builds + 1))
  fi

  # The control decides whether that was correct. A ripple that stopped when
  # the interface really changed would be the silent failure, not a saving.
  if [ "$propagated" != "${MUST_PROPAGATE[$v]}" ]; then
    ripple="WRONG - control says propagate=${MUST_PROPAGATE[$v]}"
    wrong=$((wrong + 1))
  elif [ "$propagated" = no ]; then
    stopped=$((stopped + 1))
  fi

  printf '  %-18s %-14s %-11s %-11s %-7s %s\n' \
         "$v" "$lib_iface" "$lib_verdict" "$app_verdict" "$app_ms" "$ripple"

  if [ "$(runs)" != ok ]; then
    echo "    the App produced for $v does not run"
    wrong=$((wrong + 1))
  fi
done
echo

# ------------------------------------------------------------------- verdict

total=${#ORDER[@]}
echo "=== Result ==="
echo "  change patterns          $total"
echo "  rebuilds that stopped    $stopped"
echo "  disagreements with 001   $wrong"
if [ "$wrong" -ne 0 ]; then
  echo "  verdict                  FAIL - propagation does not match the control"
  exit 1
fi
echo "  verdict                  PASS - every ripple stopped exactly where 001 says it should"
echo
echo "Under the timestamp rule App is rebuilt $total times out of $total."
echo "Under identity it is rebuilt $((total - stopped)) times."
if [ "$app_builds" -gt 0 ]; then
  mean=$((app_ms_built / app_builds))
  echo
  echo "  App compiled, mean       $mean ms over $app_builds runs"
  echo "  App across all patterns  $app_ms_total ms"
  echo "  timestamp rule would be  ~$((mean * total)) ms, if every one rebuilt"
  echo
  echo "One machine, one run each, no variance: an indication, not a measurement."
  echo "BENCHMARKING.md requires N runs with a distribution before this is a number."
fi
echo
echo "ledger: $CAT/marginalia.txt"
