#!/usr/bin/env bash
#
# Experiment 066 - a header's surface, derived ONCE instead of once per
# dependent unit.
#
# WHY THIS EXPERIMENT EXISTS, IN THE NUMBERS THAT DECIDE IT.
#
# 037 replayed 100 commits of libuv on Linux and measured where identity
# loses. It is not the price per question:
#
#   035   libclang extraction is 58.5% of a compile, time-weighted, on this
#         fixture, against a bar of 74.8%. The price clears.
#   037   the libclang route still totals 1.21x the timestamp rule's wall
#         time over the range, with 237 of 362 rebuilds avoided.
#
# The gap is HOW MANY QUESTIONS GET ASKED. On the 11 commits that touch a
# shared header the timestamp rule rebuilds 333 units; identity derives for
# all 333 to avoid 249 compiles. On `a4d2bec8`, which touched `uv/errno.h`,
# that is 34 full unit parses to answer ONE question about ONE header.
#
# And the cheap-key route is closed, measured: 037's published policy costs
# 2.3-11.5% of a compile and avoids 0 of 362 rebuilds, because the
# fingerprint misses exactly when a header moved, which is exactly when the
# timestamp rule rebuilds. Cheap key, nothing asked, nothing saved. 031's
# clang plugin is in that same class.
#
# So the one untried lever is this project's own central claim applied to
# the derivation itself: A HEADER'S PUBLISHED SURFACE IS A PROPERTY OF THE
# HEADER. If that holds, `uv/errno.h` is parsed once, on its own, and the
# answer serves all 34 of its dependents.
#
# WHAT HAS TO BE TRUE FIRST, AND IT IS NOT ASSUMED HERE.
#
# A header parsed on its own is not the same translation unit as a header
# reached through a .c file: the includer may define macros first, and one
# `#ifdef` makes the surface depend on who is asking.
# `interface::published_consistently` is this project's gate for exactly
# that question, and it has ONE caller in the whole product - the `unit`
# command - which derived through the JSON route whichever route was
# wanted. So the route that clears the bar had never been through the gate
# the claim rests on, and neither had the own-parse route.
#
# This harness asks both halves, on the route that matters:
#
#   gate   every unit, plus one STUB per project header - a .c file whose
#          only line includes that header - through
#          `unit --scheme declarations --derive libclang --explain`. The
#          gate spans both sets at once, so a stub disagreeing with a unit
#          about what a header publishes is a disagreement it reports.
#          ZERO IS THE ONLY PASS. A disagreement closes the lever, and
#          closing it here costs one run instead of a 3.5-hour replay.
#
#   cost   `--cost --runs 5` over the same two sets. What a stub parse
#          costs against a unit parse IS the lever's size: 333 unit
#          derivations become one per touched header plus one per unit that
#          really moved.
#
# It compiles no project and replays no history. It writes under /tmp and
# in one directory inside the checkout it makes itself.
set -u

BIN=${BIN:-$HOME/librarian-target/release/librarian}
SRC=${SRC:-/home/geektrading/fairtest/libuv}
WORK=${WORK:-/tmp/librarian-066}
COMMIT=${COMMIT:-33395d14}
RUNS=${RUNS:-5}

# THE SAME TOOLCHAIN 037 MEASURED, because the cost column only means
# something against the compile it is being compared with. 037's figure is
# AOSP's prebuilt clang 21.0.0 (r574158), and that prebuilt ships the
# `libclang.so` this route loads - 125 MB, beside the driver, not on the
# loader path, which is the whole reason LIBRARIAN_LIBCLANG exists.
#
# The first run of this harness defaulted to `cc`, which is /usr/bin/cc here,
# and looked for /usr/lib/libclang.so. There is none, so the route refused by
# name and nothing was measured. A default that cannot work is worse than no
# default: it produces a run that looks like it happened.
AOSP=${AOSP:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
if [ -z "${CC_DRIVER:-}" ]; then
  if [ -x "$AOSP/bin/clang" ]; then
    CC_DRIVER=$AOSP/bin/clang
  else
    CC_DRIVER=cc
  fi
fi

die() { echo "ABORTED: $*" >&2; exit 1; }

[ -x "$BIN" ] || die "no librarian at $BIN"
for t in cmake ninja git python3; do
  command -v "$t" >/dev/null 2>&1 || die "no $t"
done
# A route this harness cannot name is a route it must not claim to have
# measured. The list comes from the binary, never from here.
"$BIN" routes | grep -q '^libclang' || die "this binary does not offer the libclang route"

# WHERE libclang IS. Same rule as 037's runner: exported when the file is
# there, not conditioned on anything, and a route that needs it and cannot
# find it fails with the binary's own sentence rather than a guess here.
DRIVER=$(command -v "$CC_DRIVER") || die "no $CC_DRIVER on PATH"
LIBCLANG=${LIBRARIAN_LIBCLANG:-$(dirname "$(dirname "$DRIVER")")/lib/libclang.so}
if [ -f "$LIBCLANG" ]; then
  export LIBRARIAN_LIBCLANG="$LIBCLANG"
  echo "libclang: $LIBCLANG ($(stat -c %s "$LIBCLANG") bytes)"
else
  # A ROUTE THAT CANNOT LOAD IS A RUN THAT MEASURED NOTHING, and this harness
  # exists to measure. It stops here rather than producing a table of
  # refusals that reads like a result.
  die "no libclang at $LIBCLANG - name one with LIBRARIAN_LIBCLANG, or point CC_DRIVER at a clang that ships one"
fi
echo "compiler: $DRIVER"

rm -rf "$WORK"
mkdir -p "$WORK" || die "cannot create $WORK"
TREE=$WORK/libuv
git clone -q "$SRC" "$TREE" || die "cannot clone $SRC"
( cd "$TREE" && git checkout -q "$COMMIT" ) || die "no commit $COMMIT in $SRC"

# The project's own compile lines, so the flags are the build's and not ours.
( cd "$TREE" && cmake -S . -B build -G Ninja \
    -DCMAKE_EXPORT_COMPILE_COMMANDS=ON -DCMAKE_BUILD_TYPE=Release \
    > "$WORK/cmake.log" 2>&1 ) || die "cmake failed; see $WORK/cmake.log"
CDB=$TREE/build/compile_commands.json
[ -f "$CDB" ] || die "no compile_commands.json"

python3 "$(dirname "$0")/flags.py" "$CDB" "$TREE" "$WORK" \
  || die "could not read the compile database"

mapfile -t UNITS < "$WORK/units.txt"
FLAGS=$(cat "$WORK/flags.txt")
echo "units:   ${#UNITS[@]}"
echo "flags:   $FLAGS"

# ---------------------------------------------------------------- the headers
#
# THE HEADERS THE UNITS ACTUALLY READ, ASKED OF THE BINARY RATHER THAN OF
# THE FILESYSTEM.
#
# The first run of this harness stubbed every .h under include/ and src/ -
# 31 of them - and the run stopped on `include/uv/aix.h`, where the product
# was right and the harness was wrong:
#
#   error: the walk found no declaration of include_uv_aix_h.c inside
#   /tmp/librarian-066/libuv - either the unit is empty or the project root
#   is not where this unit is, and a key over nothing would recognise
#   everything
#
# A platform header declares nothing on a platform that is not its own, and
# a key over nothing recognises everything - so refusing is the only correct
# answer and this harness must not ask the question. The headers worth asking
# about are the ones some unit on THIS platform publishes from, which is what
# the units' own run reports.
echo
echo "==== the units alone: which headers do they read ===="
"$BIN" unit "${UNITS[@]}" \
  --scheme declarations --derive libclang --explain \
  --root "$TREE" --catalogue "$WORK/cat0" \
  -- "$CC_DRIVER" $FLAGS > "$WORK/units-only.txt" 2>&1 < /dev/null
echo "exit $?"
grep -c 'disagree' "$WORK/units-only.txt" > /dev/null 2>&1 || true
tail -5 "$WORK/units-only.txt"

# `    <name>  <id>  from <path>` - the path is project-relative, which is
# what `Published::file` carries.
sed -n 's/.*  from \([^ ]*\).*/\1/p' "$WORK/units-only.txt" | sort -u > "$WORK/headers.txt"
echo "headers the units read: $(wc -l < "$WORK/headers.txt")"
cat "$WORK/headers.txt"

# ONE STUB PER SUCH HEADER, inside the checkout: attribution is by path
# prefix, so a file outside the root publishes nothing at all. That is the
# defect 042 records, and it fails silently.
STUBS=$TREE/.librarian-066
mkdir -p "$STUBS"
: > "$WORK/stubs.txt"
while IFS= read -r rel; do
  [ -f "$TREE/$rel" ] || continue
  n=$(printf '%s' "$rel" | tr '/.' '__')
  printf '#include "%s"\n' "$TREE/$rel" > "$STUBS/$n.c"
  echo "$STUBS/$n.c" >> "$WORK/stubs.txt"
done < "$WORK/headers.txt"
mapfile -t STUBLIST < "$WORK/stubs.txt"
echo "stubs: ${#STUBLIST[@]}"
[ "${#STUBLIST[@]}" -gt 0 ] || die "no stub was written, so there is nothing to compare"

# ------------------------------------------------- is each header self-contained
#
# ONE INVOCATION PER HEADER, BECAUSE A HEADER THAT CANNOT BE PARSED ALONE IS
# THE MEASUREMENT AND NOT AN OBSTACLE TO IT.
#
# The second run of this harness put all ten stubs in one batch and the batch
# stopped at the second:
#
#   error: 1 error(s) parsing include_uv_threadpool_h.c:
#   error: field has incomplete type 'struct uv__queue'
#
# `include/uv/threadpool.h` is written to be included AFTER `uv.h`, which is
# where `uv__queue` comes from. It is not a defect in the header and not one
# in the product: a header that is only meaningful in a context cannot be
# derived out of that context, and refusing is correct.
#
# So the lever is not all-or-nothing, and the quantity that decides its worth
# is WHICH headers can be asked on their own - above all the ones that churn.
# 037's eleven shared-header commits touch uv.h, uv/unix.h, uv-common.h,
# unix/internal.h, uv/version.h, uv/errno.h and queue.h, and this table says
# which of those answer standalone.
echo
echo "==== SELF-CONTAINED: can each header be derived on its own ===="
: > "$WORK/standalone.txt"
: > "$WORK/notalone.txt"
for s in "${STUBLIST[@]}"; do
  rel=$(sed -n 's/^#include "\(.*\)"$/\1/p' "$s")
  rel=${rel#"$TREE"/}
  if "$BIN" unit "$s" --scheme declarations --derive libclang \
      --root "$TREE" --catalogue "$WORK/cat-one" \
      -- "$CC_DRIVER" $FLAGS > "$WORK/one.txt" 2>&1 < /dev/null; then
    pub=$(sed -n 's/^[^ ]*  *[0-9a-f]\{12\}  *[0-9a-f]\{12\}  *\([0-9]*\) .*/\1/p' "$WORK/one.txt" | head -1)
    echo "$s" >> "$WORK/standalone.txt"
    printf '  YES  %-28s publishes %s\n' "$rel" "${pub:-?}"
  else
    why=$(grep -m1 '^error:' "$WORK/one.txt" | cut -c1-120)
    echo "$rel" >> "$WORK/notalone.txt"
    printf '  NO   %-28s %s\n' "$rel" "$why"
  fi
done
mapfile -t STUBLIST < "$WORK/standalone.txt"
echo "standalone: ${#STUBLIST[@]} of $(wc -l < "$WORK/headers.txt")"
[ "${#STUBLIST[@]}" -gt 0 ] || die "not one header could be derived on its own, which closes the lever"

echo
echo "==== GATE: does a stub agree with a unit about what a header publishes ===="
"$BIN" unit "${UNITS[@]}" "${STUBLIST[@]}" \
  --scheme declarations --derive libclang --explain \
  --root "$TREE" --catalogue "$WORK/cat" \
  -- "$CC_DRIVER" $FLAGS > "$WORK/gate.txt" 2>&1 < /dev/null
echo "exit $?"
# THE VERDICT LINE, QUOTED RATHER THAN SUMMARISED. The product prints either
# "published consistently: ..." or "INCONSISTENT - ...", and a harness that
# reports its own opinion of a gate is a harness that can disagree with it.
if grep -q '^published consistently' "$WORK/gate.txt"; then
  grep '^published consistently' "$WORK/gate.txt"
  echo "GATE PASS - a header's surface is the same from a stub as from every unit that reads it"
elif grep -q '^INCONSISTENT' "$WORK/gate.txt"; then
  grep -A20 '^INCONSISTENT' "$WORK/gate.txt"
  echo "GATE FAIL - the per-header lever is closed, and this is why"
else
  tail -20 "$WORK/gate.txt"
  echo "GATE DID NOT RUN - no verdict line, so nothing was gated"
fi
grep '^note:' "$WORK/gate.txt" || true

echo
echo "==== ONE HEADER, TWO PARSES: is its surface the same either way ===="
#
# THE GATE THAT CAUGHT A DEFECT THIS EXPERIMENT INTRODUCED. A parse of
# `src/unix/internal.h` reaches eleven project files and reports a surface for
# each; a parse of `include/uv/errno.h` alone reports one. If a header's
# surface is a property of the header, those two have to agree about
# `uv/errno.h` - and the first time this was asked they did not:
#
#   via src/unix/internal.h   include/uv/errno.h  7052ed8dcf20  70 decls
#   on its own                include/uv/errno.h  418e8d05dec0  70 decls
#
# With a preprocessing record on, the tree also carries uses of macros and
# `#include` lines, and the declaration walk was publishing them - rows called
# `EDOM`, `__linux__` and `errno.h`, whose renders carry extents. Named and
# skipped now: it is 0 declarations and 87 definitions, 5dac186475aa both ways.
: > "$WORK/cross.txt"
for rel in $(cat "$WORK/headers.txt"); do
  one=$("$BIN" header-surface "$TREE/$rel" --root "$TREE" -- "$CC_DRIVER" $FLAGS \
        2>/dev/null < /dev/null | awk -v f="$rel" '$1 == f { print $2 }' | head -1)
  [ -n "$one" ] || continue
  for src in "${STUBLIST[@]}"; do
    via=$("$BIN" header-surface "$src" --root "$TREE" -- "$CC_DRIVER" $FLAGS \
          2>/dev/null < /dev/null | awk -v f="$rel" '$1 == f { print $2 }' | head -1)
    [ -n "$via" ] || continue
    if [ "$via" = "$one" ]; then
      printf 'AGREE     %-28s %s  via %s\n' "$rel" "$one" "$(basename "$src")" >> "$WORK/cross.txt"
    else
      printf 'DISAGREE  %-28s %s on its own, %s via %s\n' \
        "$rel" "$one" "$via" "$(basename "$src")" >> "$WORK/cross.txt"
    fi
  done
done
sort "$WORK/cross.txt" | uniq -c | sed 's/^/  /'
if grep -q '^DISAGREE' "$WORK/cross.txt"; then
  echo "CROSS-PARSE FAIL - a header's surface depends on who parsed it"
else
  echo "CROSS-PARSE PASS - every header reached twice reported the same surface"
fi

echo
echo "==== COST: a header parse against a unit parse ===="
"$BIN" unit "${UNITS[@]}" "${STUBLIST[@]}" \
  --scheme declarations --derive libclang --cost --runs "$RUNS" \
  --root "$TREE" --catalogue "$WORK/cat2" \
  -- "$CC_DRIVER" $FLAGS > "$WORK/cost.txt" 2>&1 < /dev/null
echo "exit $?"
tail -40 "$WORK/cost.txt"

echo
echo "full output: $WORK/gate.txt and $WORK/cost.txt"
