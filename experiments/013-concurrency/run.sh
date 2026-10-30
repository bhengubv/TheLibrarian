#!/usr/bin/env bash
#
# Experiment 013 - does any of this survive a parallel build?
#
# Plan 3 item B, and it comes before the fix rather than after it.
#
# Every figure this project has produced was measured one unit or one project at
# a time. Nobody builds that way. A real build compiles as many units at once as
# the machine will take, and that changes the arithmetic on both sides of every
# comparison already made:
#
#   - the 62% cold tax from experiment 011 could improve, because the second
#     parse overlaps the first build's tail, or worsen, because twice the
#     processes compete for the same cores;
#   - the 0.2% steady-state consult is a file hash and a directory read, and
#     several hundred of those against one catalogue is a regime the fingerprint
#     index has never been in;
#   - extraction reads and parses megabytes of JSON per unit that includes a
#     system header, which is our work on our thread and may not scale the way
#     a compiler process does.
#
# A result that says serial measurement overstated the problem is as valuable as
# one that says it understated it. This item can invalidate Plan 3's premise,
# which is why it is first.
#
# The threads are the librarian's own, not one process per unit: one process per
# unit would hide our contention behind process startup, and the warm consult is
# 0.14 ms against a process cost of about 50.
#
set -u

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
C="$ROOT/collection/c"
LIBRARIAN="$ROOT/target/release/librarian.exe"
WORK="${WORK:-${TMPDIR:-/tmp}/librarian-013}"

die() { echo "ABORTED: $*" >&2; exit 1; }

CLANG="${CLANG:-clang}"
VCTOOLS="${VCTOOLS:-/c/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/VC/Tools/MSVC/14.51.36231}"
WINSDK="${WINSDK:-/c/Program Files (x86)/Windows Kits/10}"
SDKVER="${SDKVER:-10.0.26100.0}"
# Five, not three. The first run of this reported cold taxes of 91, 115, 90, 129
# and 109 percent across the five levels - not monotonic, which is the signature
# of noise as large as the effect. The report now carries a band per row, and a
# row whose band overlaps another row's is not a different number from it.
RUNS="${RUNS:-5}"

[ -x "$LIBRARIAN" ] || die "no librarian at $LIBRARIAN - cargo build --release first"
command -v "$CLANG" >/dev/null || die "no clang on PATH"
[ -d "$VCTOOLS/include" ] || die "no MSVC headers at $VCTOOLS/include"

CFLAGS=(--target=x86_64-pc-windows-msvc -std=c17 -O2
        -mno-incremental-linker-compatible
        -isystem "$VCTOOLS/include"
        -isystem "$WINSDK/Include/$SDKVER/ucrt"
        -isystem "$WINSDK/Include/$SDKVER/um"
        -isystem "$WINSDK/Include/$SDKVER/shared")

echo "toolchain: $("$CLANG" --version | head -1)"
echo "machine:   $(nproc) logical processors"
powershell.exe -NoProfile -Command \
  "(Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name).Trim()" \
  2>/dev/null | sed 's/^/           /'
echo "runs:      $RUNS per point, median reported"
echo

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
python "$C/large/generate.py" "$WORK/tree" >/dev/null || die "the generator failed"
( cd "$WORK/tree" && sha256sum -c "$C/large/MANIFEST.sha256" --quiet ) \
  || die "the generated tree does not match its manifest"
mkdir -p "$WORK/build"
cp -r "$WORK/tree/include" "$WORK/tree/src" "$WORK/build/" || die "cannot stage"

SOURCES=()
for f in "$WORK/build"/src/*.c; do SOURCES+=("src/$(basename "$f")"); done
echo "fixture:   the large Collection, ${#SOURCES[@]} units over one shared header"
echo

echo "######## The sweep ########"
echo
echo "  COMPILE  the whole batch of units compiled"
echo "  SYNTAX   parsed only, no object written and no AST read"
echo "  EXTRACT  every declaration-level key derived from the compiler"
echo "  WARM     every key answered from the fingerprint index, no compiler"
echo "  COLD TAX extract as a share of compile - what a first build pays extra"
echo "  WARM TAX warm as a share of compile - what a steady build pays to ask"
echo
first=yes
for jobs in 1 2 4 8 16; do
  out="$WORK/jobs-$jobs.txt"
  ( cd "$WORK/build" && "$LIBRARIAN" unit --scheme declarations --cost \
      --jobs "$jobs" --runs "$RUNS" --root . "${SOURCES[@]}" \
      -- "$CLANG" "${CFLAGS[@]}" -Iinclude ) >"$out" 2>&1 \
    || { sed 's/^/    /' "$out" >&2; die "the measurement failed at --jobs $jobs"; }
  if [ "$first" = yes ]; then
    head -1 "$out" | sed 's/^/  /'
    first=no
  fi
  tail -2 "$out" | sed 's/^/  /'
done
echo

# ------------------------------------------------------------------- reading it

echo "######## What it means for the numbers already published ########"
echo
field() { awk -v j="$1" -v c="$2" '$1 == j { print $c }' "$WORK/jobs-$1.txt" | head -1; }

c1=$(field 1 2);  c8=$(field 8 2)
e1=$(field 1 6);  e8=$(field 8 6)
w1=$(field 1 8);  w8=$(field 8 8)
echo "  serial, as every earlier experiment measured it:"
printf '    compile %s ms   extract %s ms   warm %s ms\n' "$c1" "$e1" "$w1"
echo "  at 8 jobs, which is what this machine has threads for:"
printf '    compile %s ms   extract %s ms   warm %s ms\n' "$c8" "$e8" "$w8"
echo
echo "  The question is not whether each got faster. It is whether EXTRACT and"
echo "  COMPILE got faster by the same factor - because the cold tax is their"
echo "  ratio, and a tax that only looks acceptable serially is not a finding."
echo

# Decide it here rather than leaving a reader to eyeball five bands. Two bands
# that overlap are not two different numbers, however far apart their medians
# happen to land.
lo_max=0; hi_min=100000; worst_hi=0; best_lo=100000; worst_spread=0
for jobs in 1 2 4 8 16; do
  band=$(grep 'cold tax band' "$WORK/jobs-$jobs.txt" | head -1)
  lo=$(printf '%s' "$band" | sed -nE 's/.*band ([0-9]+)%-([0-9]+)%.*/\1/p')
  hi=$(printf '%s' "$band" | sed -nE 's/.*band ([0-9]+)%-([0-9]+)%.*/\2/p')
  [ -n "$lo" ] && [ -n "$hi" ] || die "cannot read the band at --jobs $jobs"
  [ "$lo" -gt "$lo_max" ] && lo_max=$lo
  [ "$hi" -lt "$hi_min" ] && hi_min=$hi
  [ "$hi" -gt "$worst_hi" ] && worst_hi=$hi
  [ "$lo" -lt "$best_lo" ] && best_lo=$lo
  # The last field, not a counted one. Counting columns across a row that
  # mixes "5356.0 ms" pairs with bare percentages put this on the WARM value
  # and the guard read a 38% spread as 8%. $NF is the spread by construction.
  sp=$(awk -v j="$jobs" '$1 == j { gsub(/%/, "", $NF); print $NF }' "$WORK/jobs-$jobs.txt" | head -1)
  [ -n "$sp" ] && [ "${sp%.*}" -gt "$worst_spread" ] && worst_spread=${sp%.*}
done

# The threshold above which this host cannot answer the question. Three runs of
# this experiment gave cold-tax medians of 91/115/90/129/109, then 67/87/78/95/73,
# then 66/89/123/113/66 - the medians are not reproducible between runs, and one
# row's spread reached 127%. A trend read off numbers that move like that would
# be invented. No measurement is a result; a chosen run is not.
UNSTABLE_ABOVE=50

echo "######## Result ########"
echo "  cold tax, across every level of parallelism: ${best_lo}% to ${worst_hi}%"
echo "  worst within-point spread: ${worst_spread}%"
if [ "$worst_spread" -gt "$UNSTABLE_ABOVE" ]; then
  echo
  echo "  NO MEASUREMENT of how parallelism changes the cold tax. A point varied by"
  echo "  ${worst_spread}% across its own runs, which is larger than the differences between"
  echo "  points, so any trend here would be this machine's noise. Four physical"
  echo "  cores and a laptop under other load cannot answer this question, and"
  echo "  picking the tidier of two runs would be choosing a result."
elif [ "$lo_max" -le "$hi_min" ]; then
  echo "  every band overlaps at ${lo_max}%-${hi_min}%, so parallelism did not"
  echo "  measurably change the cold tax. The medians wander; the bands do not"
  echo "  separate, and two overlapping bands are not two different numbers."
else
  echo "  the bands do NOT all overlap: parallelism changed the cold tax, and the"
  echo "  level it is measured at is part of the claim."
fi
echo
# principle 8's bar is 25%: a cold catalogue should behave like the status quo.
if [ "$best_lo" -gt 25 ]; then
  echo "  PREMISE HOLDS. The best case at any parallelism is ${best_lo}%, against the"
  echo "  25% that principle 9's verdict allows for a build recognising nothing."
  echo "  Plan 3 item A is aimed at a real problem."
else
  echo "  PREMISE IN DOUBT: at some level of parallelism the cold tax reaches the"
  echo "  25% bar on its own, and item A should be re-scoped before it is built."
fi
echo
echo "What is NOT shown: a real build, which also links, generates and copies;"
echo "more units than this machine has threads for by a wide margin; a shared"
echo "catalogue written by several processes rather than several threads; and"
echo "any machine with more than four physical cores."
