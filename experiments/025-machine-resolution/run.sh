#!/usr/bin/env bash
#
# Experiment 025 - what difference can this machine actually resolve?
#
# Re-running [014](../014-deferred-derivation/RESULT.md) after a long session
# did not reproduce its central claim. Published: a cold deferred build at
# 1482 ms (1370-1789) against a status quo of 1307 ms (1249-1464) - overlapping,
# which is the whole basis for "not measurably different". Re-measured:
# 1550 ms (1541-1591) against 1694 ms (1679-2790) - +9%, bands disjoint.
#
# The reflex is to decide which run was right, and the reflex is wrong. Both
# compared a policy against a baseline measured beside it, which is 014's own
# correction and is sound. What neither established is the floor: **how much do
# two runs of ONE UNCHANGING configuration differ on this machine?** If that
# floor is wider than 9%, then neither the overlap nor its absence is a
# measurement of anything, and the honest statement about the cold build is that
# this machine cannot resolve it.
#
# So this measures the floor, and nothing else. One workload - `--policy
# compile` over the 49-unit Collection, which touches no catalogue and so is
# byte-identical work every time - repeated N times. The spread of that is the
# resolution limit of every timing claim in this repository.
#
# Why this is not gate 2 again. Gate 2 asks for a distribution instead of a
# single number, and 013 and 014 both honour it. A distribution still describes
# the runs it contains; it does not say what the instrument can tell apart. Two
# non-overlapping bands of three runs each can be pure noise if the floor is
# wide enough, and no amount of reporting the bands reveals that.
#
# It installs nothing and writes only under $WORK.
set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
C="$ROOT/collection/c"
LIBRARIAN="${LIBRARIAN:-$ROOT/target/release/librarian.exe}"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-025}"
RUNS="${RUNS:-25}"
# The parallelism is a parameter because it turned out to BE the floor: 014
# runs at 8 on a machine with 4 physical cores and measured 62.8%, where this
# experiment at 4 measured 20.7%. Two harnesses is not a comparison, so the
# same one runs both.
JOBS="${JOBS:-4}"

die() { echo "ABORTED: $*" >&2; exit 1; }

CLANG="${CLANG:-clang}"
VCTOOLS="${VCTOOLS:-/c/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/VC/Tools/MSVC/14.51.36231}"
WINSDK="${WINSDK:-/c/Program Files (x86)/Windows Kits/10}"
SDKVER="${SDKVER:-10.0.26100.0}"

[ -x "$LIBRARIAN" ] || die "no librarian at $LIBRARIAN - cargo build --release first"
command -v "$CLANG" >/dev/null || die "no clang at $CLANG"
[ -d "$VCTOOLS/include" ] || die "no MSVC headers at $VCTOOLS/include"
command -v "${PYTHON:-python}" >/dev/null || die "no ${PYTHON:-python} on PATH"

# 014's flags exactly, so the floor measured here is the floor under that
# experiment's own workload.
CFLAGS=(--target=x86_64-pc-windows-msvc -std=c17 -O2
        -mno-incremental-linker-compatible
        -isystem "$VCTOOLS/include"
        -isystem "$WINSDK/Include/$SDKVER/ucrt"
        -isystem "$WINSDK/Include/$SDKVER/um"
        -isystem "$WINSDK/Include/$SDKVER/shared")

LOCK="$WORK/run.lock"
if [ -e "$LOCK" ]; then
  die "$LOCK exists: another run is using $WORK, or one was killed. Remove it, \
or set WORK to a directory of your own."
fi
rm -rf "$WORK" || die "cannot clear $WORK"
mkdir -p "$WORK" || die "cannot create $WORK"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

"${PYTHON:-python}" "$C/large/generate.py" "$WORK/tree" >/dev/null \
  || die "the generator failed"
( cd "$WORK/tree" && sha256sum -c "$C/large/MANIFEST.sha256" --quiet ) \
  || die "the generated tree does not match its manifest"

SOURCES=()
for f in "$WORK/tree"/src/*.c; do SOURCES+=("src/$(basename "$f")"); done

echo "######## Experiment 025: this machine's resolution limit ########"
echo "toolchain: $("$CLANG" --version | head -1)"
echo "workload:  librarian build-c --policy compile, ${#SOURCES[@]} units,"
echo "           no catalogue touched, so every run is identical work"
echo "runs:      $RUNS at --jobs $JOBS"
echo "machine:   $(nproc) logical processors"
echo

# What else is running. A floor measured on a loaded machine is a floor for a
# loaded machine, and saying which is the difference between a caveat and a
# footnote.
echo "  other load at the start of this run:"
for p in chrome dotnet VBCSCompiler MSBuild ChatGPT; do
  n=$(tasklist //FI "IMAGENAME eq $p.exe" 2>/dev/null | grep -c "$p" || true)
  [ "${n:-0}" -gt 0 ] && echo "    $p: $n process(es)"
done
echo

mkdir -p "$WORK/obj"

one_run() {                # one_run <jobs> -> wall ms
  local j="$1" t0 t1
  t0=$(date +%s%N)
  ( cd "$WORK/tree" && "$LIBRARIAN" build-c "${SOURCES[@]}" --root . \
      --policy compile --jobs "$j" -- "$CLANG" "${CFLAGS[@]}" -Iinclude ) >/dev/null \
    || die "a run at --jobs $j failed"
  t1=$(date +%s%N)
  echo $(( (t1 - t0) / 1000000 ))
}

# SWEEP alternates the parallelism levels round-robin rather than running one
# level to completion and then the next.
#
# The first version of this swept them sequentially and produced a table that
# looked like a parallelism result: 64.8%, 80.6%, 54.1%, 116.4% at 1, 2, 4 and
# 8 jobs. It is not one. The jobs=1 block alone put four minutes of sustained
# load on the machine before jobs=2 started, and the jobs=4 median came out
# 3881 ms against 1471 ms for the identical configuration measured hours
# earlier - so the sequence measured parallelism and thermal drift confounded.
#
# 014's own harness carries a comment warning about exactly this, about exactly
# this machine, and it was made again here one experiment later. Alternating
# does not remove the drift; it applies it to every level equally, which is
# what a comparison needs.
SWEEP="${SWEEP:-}"
if [ -n "$SWEEP" ]; then
  declare -A SAMPLES=()
  for j in $SWEEP; do SAMPLES[$j]=""; done
  echo "  sweeping --jobs $SWEEP, round-robin, $RUNS rounds"
  echo
  printf '  %-7s' ROUND
  for j in $SWEEP; do printf '%10s' "j=$j"; done
  printf '\n'
  for i in $(seq "$RUNS"); do
    printf '  %-7s' "$i"
    for j in $SWEEP; do
      ms=$(one_run "$j")
      SAMPLES[$j]="${SAMPLES[$j]} $ms"
      printf '%10s' "$ms"
    done
    printf '\n'
  done
  echo
  printf '  %-7s %10s %10s %10s %10s %10s\n' JOBS MIN MED MAX SPREAD WORST
  for j in $SWEEP; do
    printf '%s\n' ${SAMPLES[$j]} | sort -n > "$WORK/s-$j"
    mn=$(head -1 "$WORK/s-$j"); mx=$(tail -1 "$WORK/s-$j")
    md=$(awk '{a[NR]=$1} END {print (NR%2) ? a[(NR+1)/2] : int((a[NR/2]+a[NR/2+1])/2)}' "$WORK/s-$j")
    awk -v j="$j" -v mn="$mn" -v md="$md" -v mx="$mx" 'BEGIN {
      printf "  %-7s %7d ms %7d ms %7d ms %9.1f%% %9.2fx\n",
             j, mn, md, mx, (mx-mn)/md*100, mx/mn }'
  done
  echo
  echo "  Every level saw the same drift, because every round ran every level."
  exit 0
fi

TIMES=()
printf '  %-5s %10s\n' RUN "WALL ms"
for i in $(seq "$RUNS"); do
  ms=$(one_run "$JOBS")
  TIMES+=("$ms")
  printf '  %-5s %10s\n' "$i" "$ms"
done

printf '%s\n' "${TIMES[@]}" | sort -n > "$WORK/sorted"
MIN=$(head -1 "$WORK/sorted")
MAX=$(tail -1 "$WORK/sorted")
MED=$(awk '{a[NR]=$1} END {print (NR%2) ? a[(NR+1)/2] : int((a[NR/2]+a[NR/2+1])/2)}' "$WORK/sorted")

echo
echo "######## Result ########"
printf '  runs            %s\n' "$RUNS"
printf '  min / med / max %s / %s / %s ms\n' "$MIN" "$MED" "$MAX"
awk -v mn="$MIN" -v md="$MED" -v mx="$MAX" '
BEGIN {
  spread = (mx - mn) / md * 100
  printf "  spread          %.1f%% of the median\n", spread
  printf "  worst pair      %.2fx apart\n", mx / mn
  print ""
  printf "  So this machine resolves a difference of about %.0f%% between two\n", spread
  print  "  measurements of one unchanging configuration. Any claim about a"
  print  "  smaller difference than that is a claim about the machine, not"
  print  "  about the code."
  print ""
  if (spread > 13.0) {
    print "  The 014 cold-build question is BELOW this floor. Its published"
    printf "  +13%% overlap and the +9%% disjoint bands measured after a long\n"
    printf "  session are both inside a %.0f%% floor, so neither establishes\n", spread
    print  "  whether deferring costs anything on a cold build. The honest"
    print  "  statement is that this machine cannot tell."
  } else {
    printf "  The 014 cold-build question is ABOVE this %.0f%% floor, so its\n", spread
    print  "  bands are measuring the policies rather than the machine, and"
    print  "  the disagreement between its two runs needs another explanation."
  }
}'
echo
echo "What is NOT shown: a quiet machine. The load listed above was present"
echo "throughout, it is this machine in ordinary use, and a floor is a property"
echo "of the machine state it was measured in - which is the whole point."
