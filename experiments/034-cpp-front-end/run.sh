#!/usr/bin/env bash
#
# Experiment 034 - Plan 6, item B: does C++ pay the denominator in the front
# end?
#
# [015](../015-cpp/RESULT.md) named template-heavy code as C++'s unknown and
# every plan since has assumed it is the fixture this project wants, because
# C++ compiles are dear. [029](../029-the-denominator/RESULT.md) says why that
# may be exactly wrong.
#
# THE PREDICTION, WRITTEN BEFORE THE RUN, AND IT IS PLAN 6'S OWN:
#
#     The flatness 029 measured is flatness against CODEGEN, which
#     -fsyntax-only skips. Template instantiation is FRONT-END work, which a
#     parse pays in full. So on template-heavy code both sides of the ratio
#     may rise together, and C++ would be libuv's trap in a second form: dear
#     compiles whose dearness extraction also pays for.
#
#     If the ratio is flat across the gradient, C++ is not the fixture, the
#     denominator is unreachable in real code, and Plan 6's first kill
#     criterion fires.
#
# WHAT IS MEASURED, AND WHY EACH PIECE.
#
#   -fsyntax-only   the FLOOR of what a derivation costs. A real derivation is
#                   this plus a walk plus publishing: 029 measured the whole
#                   thing flat to 1.2x, and 032 measured the walk at 1.2-4.1%
#                   of a compile once the compiler is ours. So if the floor
#                   already fails the bar, the derivation fails it by more,
#                   and the FAIL is firm. Where the floor clears, the real
#                   derivation still has to be measured - which is why this
#                   experiment decides a fixture and not a cost.
#   -c              the compile, which is what identity avoids.
#   -ftime-report   clang's own front-end share of that same compile: the
#                   MECHANISM the ratio is a consequence of, rather than a
#                   second reading of the same clock. Two independent numbers
#                   that have to agree.
#   -print-stats    declarations and TemplateSpecialization types in the AST.
#                   The density axis, counted rather than asserted, so "this
#                   rung is template-heavy" is a measurement.
#
#   -O0 -g          the build a developer runs all day. 029's row that changed
#                   its conclusion.
#   -O2             where this project's claim lives.
#
#   clang++         primary: the extractor is clang-based, so this is the
#                   compiler a derivation would actually use.
#   g++             a check that the shape is not a clang artefact. Different
#                   front end, different inliner, same question.
#
# THE RUNGS. Each one does the same shape of arithmetic over the same number
# of elements and prints a checksum, so what rises up the gradient is how much
# of the work is TEMPLATE work and not how much work there is. r5 is the
# asymptote and is not offered as a plausible translation unit - see the
# comment at the top of r5-meta.cpp.
#
# THE CONTROL. libuv's two C units from 029, same harness, same procedure.
# 029 measured fs-poll.c at 59-78 ms and unix/linux.c at 96-395 ms. If this
# harness disagrees with that, it is the harness that is wrong and the C++
# rows cannot be read until it agrees.
#
# It installs nothing, reads the toolchain and libuv read-only, and writes
# only under $OUT. Sources are staged into $OUT first: the repository is
# behind WSL's 9p layer, and 030 measured that layer turning the same work
# into -9.2% and +23.4%.
set -u

P=${P:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
REPO=${REPO:-/mnt/c/Development/repos/TheLibrarian}
LIBUV_SRC=${LIBUV_SRC:-/mnt/c/Development/repos/reference/libuv}
OUT=${OUT:-/tmp/librarian-034}
N=${N:-7}
BAR=77.1
# Seconds idle before each toolchain's block. 025 measured this machine at
# 21-129% spread for a single build, and two back-to-back runs of this
# harness differed by up to 8x - the second inheriting the first's heat. The
# gradient's heavy rungs are 2-7 s compiles, so a block of them is a load
# test. Set COOL=0 to measure without it and watch the RANGE column widen.
COOL=${COOL:-45}

RUNGS="r0-plain r1-stl-light r2-stl-heavy r3-expr r4-expr-deep r5-meta"

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$P/bin/clang++" ] || die "no clang++ at $P"
command -v g++ >/dev/null 2>&1 || die "no g++"
[ -d "$REPO/experiments/034-cpp-front-end/gradient" ] || die "no gradient in $REPO"

LOCK="$OUT/run.lock"
[ -e "$LOCK" ] && die "$LOCK exists: another run is using $OUT"
mkdir -p "$OUT" || die "cannot create $OUT"
printf '%s' "$$" > "$LOCK" || die "cannot write $LOCK"
trap 'rm -f "$LOCK"' EXIT

rm -f "$OUT"/rows-* "$OUT/density"
mkdir -p "$OUT/g"
cp "$REPO/experiments/034-cpp-front-end/gradient"/* "$OUT/g/" || die "cannot stage the gradient"
if [ ! -d "$OUT/libuv/src" ]; then
  [ -d "$LIBUV_SRC" ] || die "no libuv at $LIBUV_SRC; set LIBUV_SRC"
  mkdir -p "$OUT/libuv"
  cp -r "$LIBUV_SRC/include" "$LIBUV_SRC/src" "$OUT/libuv/" || die "cannot stage libuv"
fi

# A timing of a command that FAILED is not a slow measurement, it is a wrong
# one. The first N=5 run of this harness timed the C control at 32 ms against
# 029's 59-78 ms, because `clang++` refuses `-std=c11` outright and `g++`
# compiled libuv's C as C++ and died on a void* conversion: 32 ms was the cost
# of printing an error. `ms` now aborts the run instead of reporting it.
ms() {
  local t0 t1 rc
  t0=$(date +%s%N); "$@" > /dev/null 2> "$OUT/last-err"; rc=$?; t1=$(date +%s%N)
  if [ "$rc" != 0 ]; then
    echo "ABORTED: this command exited $rc, so its timing is meaningless:" >&2
    printf '  %s\n' "$*" >&2
    sed 's/^/  /' "$OUT/last-err" | head -5 >&2
    exit 1
  fi
  echo $(( (t1 - t0) / 1000000 ))
}
best() { sort -n | head -1; }

echo "######## Experiment 034: does C++ pay the denominator in the front end? ########"
echo "clang: $("$P/bin/clang++" --version 2>&1 | head -1)"
echo "g++:   $(g++ --version 2>&1 | head -1)"
echo "bar:   ${BAR}% of a compile, from Plan 4's verdict; best of $N, alternating"
echo
echo "PREDICTION, stated before the run and taken from Plan 6 item B: template"
echo "instantiation is front-end work, so on template-heavy code the parse and"
echo "the compile should rise TOGETHER and the ratio should be flat. If it is,"
echo "C++ is not the fixture and the denominator is unreachable in real code."
echo

# Every rung is linked and RUN before anything is timed. A rung that does not
# produce a program somebody ran is a rung nobody checked - the Collection's
# rule, applied here.
echo "---- every rung links and runs ----"
for r in $RUNGS; do
  "$P/bin/clang++" -std=c++17 -O2 -I"$OUT/g" "$OUT/g/$r.cpp" -o "$OUT/g/$r.bin" \
    2> "$OUT/g/$r.err" || { echo "  $r: DID NOT BUILD"
                            sed 's/^/      /' "$OUT/g/$r.err" | head -4; exit 1; }
  o=$("$OUT/g/$r.bin" 2>&1 | head -1) || die "$r built but did not run"
  [ -n "$o" ] || die "$r ran and printed nothing"
  printf '  %-14s %s\n' "$r" "$o"
done

echo
echo "---- the density axis, counted from the AST ----"
printf '  %-14s %6s %8s %10s\n' RUNG KB DECLS TMPL-SPEC
for r in $RUNGS; do
  kb=$(( ($(stat -c %s "$OUT/g/$r.cpp") + 512) / 1024 ))
  st="$OUT/g/$r.stats"
  "$P/bin/clang++" -std=c++17 -O2 -I"$OUT/g" -fsyntax-only -Xclang -print-stats \
    "$OUT/g/$r.cpp" > /dev/null 2> "$st"
  d=$(grep -oE '[0-9]+ decls total' "$st" | head -1 | cut -d' ' -f1)
  t=$(grep -oE '[0-9]+ TemplateSpecialization types' "$st" | head -1 | cut -d' ' -f1)
  printf '  %-14s %6s %8s %10s\n' "$r" "$kb" "${d:-0}" "${t:-0}"
  echo "$r ${kb} ${d:-0} ${t:-0}" >> "$OUT/density"
done

# cell <label> <compiler> <level> <source> [extra compile flags...]
cell() {
  local label="$1" cxx="$2" lvl="$3" src="$4"; shift 4
  local LF; read -r -a LF <<< "$lvl"
  : > "$OUT/c"; : > "$OUT/s"
  local i
  # One untimed run of each command first. The N=1 dry run of this harness
  # measured fs-poll.c at 300 ms against 029's 59-78 ms and put three cells
  # above 100%, which a parse cannot be: the first compile of a unit pays for
  # a cold page cache and nothing else here is interested in that. 029 hid
  # the same effect inside best-of-7 rather than naming it.
  "$cxx" "${LF[@]}" "$@" -c "$src" -o "$OUT/u.o" > /dev/null 2>&1
  "$cxx" "${LF[@]}" "$@" -fsyntax-only "$src" > /dev/null 2>&1
  for i in $(seq "$N"); do
    # Alternating within the round: a sequential block on this machine
    # measures thermal drift and prints it as a result - 025, twice.
    ms "$cxx" "${LF[@]}" "$@" -c "$src" -o "$OUT/u.o" >> "$OUT/c"
    ms "$cxx" "${LF[@]}" "$@" -fsyntax-only "$src" >> "$OUT/s"
  done
  local C S FE
  C=$(best < "$OUT/c"); S=$(best < "$OUT/s")
  [ "$C" -gt 0 ] || die "compile measured at 0 ms for $label $lvl"
  # The ratio is computed PER ROUND and then taken as the median, not as one
  # best-of column over another. Absolute times on this machine drift by
  # multiples - two runs of these same cells differed by up to 8x, the second
  # on a machine the first had just heated - and 025 measured 21-129% spread
  # for a single build. A compile and the parse beside it are timed adjacently,
  # so their RATIO survives drift that neither time does. RANGE is the spread
  # of those per-round ratios: a wide range means the cell is not reliable,
  # whatever its median says.
  local RMED RLO RHI
  read -r RMED RLO RHI <<< "$(paste -d' ' "$OUT/c" "$OUT/s" | awk '
    $1 > 0 { r[++n] = $2 / $1 * 100 }
    END {
      if (n == 0) { print "0 0 0"; exit }
      for (i = 1; i <= n; i++) for (j = i + 1; j <= n; j++)
        if (r[j] < r[i]) { t = r[i]; r[i] = r[j]; r[j] = t }
      printf "%.0f %.0f %.0f\n", (n % 2) ? r[(n+1)/2] : (r[n/2] + r[n/2+1]) / 2, r[1], r[n]
    }')"
  FE="-"
  case "$cxx" in
    "$P"/bin/clang*)
      # The "Front end" row of clang's own time report. Its four columns are
      # user, system, total and wall, each followed by a percentage in
      # parentheses; with the parentheses turned into separators the wall
      # percentage is field 8. A first version took $(NF-1), which is the word
      # "Front", and printed a dash for every cell in the run.
      FE=$("$cxx" "${LF[@]}" "$@" -c "$src" -o "$OUT/u.o" -ftime-report 2>&1 \
           | awk '/Clang time report/ { f = 1 }
                  f && /Front end/ { gsub(/[()]/, " "); split($0, a, " ")
                                     print a[8]; exit }' | tr -d '%')
      case "$FE" in ''|*[!0-9.]*) FE="-";; esac
      ;;
  esac
  awk -v l="$label" -v lv="$lvl" -v c="$C" -v s="$S" -v bar="$BAR" -v fe="$FE" \
      -v rm="$RMED" -v rlo="$RLO" -v rhi="$RHI" 'BEGIN {
    printf "  %-14s %-8s %7d ms %7d ms %6d%%  %-7s %9s %9s\n", l, lv, c, s, rm,
           (rm < bar) ? "clears" : "FAILS",
           sprintf("%d-%d%%", rlo, rhi), (fe == "-") ? "-" : fe "%" }'
  echo "$label ${lvl// /_} $C $S $FE $RMED $RLO $RHI" >> "$OUT/rows-$(basename "$cxx")"
}

# Each toolchain is a PAIR: the C++ driver for the gradient and the C driver
# of the same toolchain for the control. They are not interchangeable - the
# first run of this harness used the C++ driver for both and the C control
# never compiled.
RD=$("$P/bin/clang" -print-resource-dir) || die "cannot read clang's resource dir"

cool() {
  [ "${COOL:-0}" -gt 0 ] || return 0
  echo
  echo "  ---- idling ${COOL}s, so this block does not inherit the last one's heat ----"
  sleep "$COOL"
}

for pair in "$P/bin/clang++:$P/bin/clang" "g++:gcc"; do
  cxx=${pair%%:*}
  cc=${pair##*:}
  cool
  echo
  echo "######## $(basename "$cxx") / $(basename "$cc") ########"
  printf '  %-14s %-8s %10s %10s %7s  %-7s %9s %9s\n' \
         RUNG LEVEL COMPILE SYNTAX RATIO VERDICT RANGE FRONT-END
  for lvl in "-O0 -g" "-O2"; do
    for r in $RUNGS; do
      cell "$r" "$cxx" "$lvl" "$OUT/g/$r.cpp" -std=c++17 -I"$OUT/g"
    done
  done

  echo
  echo "  ---- the C control: 029's two units, same harness, the C driver ----"
  echo "  029 measured fs-poll.c at 59-78 ms and unix/linux.c at 96-395 ms."
  CBASE=(-std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE -DNDEBUG
         -I"$OUT/libuv/include" -I"$OUT/libuv/src")
  case "$cc" in "$P"/bin/clang) CBASE+=(-resource-dir "$RD");; esac
  for lvl in "-O0 -g" "-O2"; do
    for u in src/fs-poll.c src/unix/linux.c; do
      cell "$(basename "$u")" "$cc" "$lvl" "$OUT/libuv/$u" "${CBASE[@]}"
    done
  done
done

echo
echo "######## The control, against 029's known answer ########"
echo "  029 measured fs-poll.c at 59-78 ms and unix/linux.c at 96-395 ms with"
echo "  this same clang, on this same machine, staged the same way. If this"
echo "  run's absolute times are far outside that, then this machine is not in"
echo "  the state 029 measured and NO absolute millisecond here is comparable"
echo "  to any other experiment's. The ratios still are: each one is a compile"
echo "  and the parse beside it, timed adjacently."
awk 'BEGIN { lo = 59; hi = 78 }
     $1 == "fs-poll.c" && $2 == "-O2" {
       printf "    fs-poll.c -O2 compiled in %d ms, which is %.1fx 029'\''s %d-%d ms band.\n",
              $3, $3 / hi, lo, hi
       if ($3 > hi * 1.5)
         print "    READ THE RATIO COLUMN AND THE FRONT-END COLUMN, NOT THE MILLISECONDS."
     }' "$OUT"/rows-clang 2>/dev/null
echo
echo "######## The shape of the ratio column ########"
echo "  RATIO is -fsyntax-only over -c: the floor of what a derivation costs."
echo "  FRONT-END is clang's own share of the compile spent in its front end,"
echo "  which is the mechanism the ratio is a consequence of. They are two"
echo "  independent numbers and a disagreement between them is a finding."
echo
echo "  The question is the SHAPE of that column down the gradient, not any"
echo "  one cell. Flat means both sides rise together, which is the prediction"
echo "  and a FAIL. Falling means template dearness is CODEGEN dearness, which"
echo "  a parse does not pay for - and C++ is the fixture."
echo
echo "  '15 points' below is this harness's own crude cut for 'flat' and is not"
echo "  a measurement. The spread either dwarfs it or does not; if a run lands"
echo "  near it, the number to read is the spread and not the word."
echo
for cxx in clang++ g++; do
  f="$OUT/rows-$cxx"
  [ -f "$f" ] || continue
  echo "  $cxx:"
  awk -v bar="$BAR" '
    $1 ~ /^r[0-9]/ {
      r = $6
      key = $2
      line[key] = line[key] sprintf(" %s=%.0f%%", $1, r)
      if (!(key in lo) || r < lo[key]) lo[key] = r
      if (!(key in hi) || r > hi[key]) hi[key] = r
      if (!(key in n)) order[++k] = key
      n[key]++
    }
    END {
      for (i = 1; i <= k; i++) {
        key = order[i]
        gsub(/_/, " ", key)
        printf "    %-8s%s\n", key, line[order[i]]
        printf "    %-8s spread %.0f to %.0f points - %s\n", "", lo[order[i]], hi[order[i]],
               (hi[order[i]] - lo[order[i]] < 15) ? "FLAT within 15 points: prediction holds, item B fires" \
                                                  : "NOT flat: wider than 15 points"
      }
    }' "$f"
done
echo
echo "What this does NOT show: a replay, so no avoided-rebuild figure; link"
echo "time, which -flto moves work into and which this does not measure;"
echo "Windows, where 024 measured windows.h as 88-94% of a parse and where"
echo "this whole shape may differ; and a real C++ tree, which is item C and"
echo "depends on this answer."
