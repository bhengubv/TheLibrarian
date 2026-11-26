#!/usr/bin/env bash
#
# Experiment 067 - a unit's key rebuilt from per-header surfaces, with no
# parse of the unit, checked against the key a parse produces and then against
# object bytes across a history.
#
# WHY THIS EXPERIMENT EXISTS, IN THE NUMBERS THAT DECIDE IT.
#
# 037 replayed 100 commits of libuv on Linux and found where identity loses on
# C, and it is not the price of a question:
#
#   035   libclang extraction is 58.5% of a compile, time-weighted, against a
#         bar of 74.8%. The price clears.
#   037   the libclang route still totals 1.21x the timestamp rule's wall time
#         over the range, with 237 of 362 rebuilds avoided and both byte gates
#         passing - 3340 units byte-identical.
#
# What costs it is HOW MANY questions get asked. On the eleven commits that
# touch a shared header the timestamp rule rebuilds 333 units; identity derives
# for all 333 to avoid 249 compiles. On `a4d2bec8`, which touched
# `uv/errno.h`, that is 34 full unit parses to answer ONE question about ONE
# header.
#
# And the cheap-key class is closed, measured: 037's `POLICY=published` costs
# 2.3-11.5% of a compile and avoids 0 of 362 rebuilds, because the fingerprint
# misses exactly when a header moved, which is exactly when the timestamp rule
# rebuilds. 031's clang plugin is in that same class.
#
# 066 measured the one remaining lever. A header can be asked what it
# publishes, on its own: three parses answer for nine of the ten headers
# libuv's units read, 183.9 ms against the 7835.7 ms the same declarations cost
# once per unit. `uv/errno.h` alone answers in 23.8 ms and `uv/version.h` in
# 7.6 ms. Its gate passed - a header's surface was the same from a stub as from
# every unit that reads it - and the asking found a defect in the asking, 183
# phantom declarations across five files, which is now fixed.
#
# WHAT 066 DID NOT DO, AND THIS DOES. Nothing consulted the surface. No key was
# computed from it, so a replay would have reproduced 1.21x exactly. `librarian
# rebuild-check` is the thing that computes one: it parses the headers, closes
# each unit's use-set again over those surfaces, and builds the key through
# `unit_work` - the same fact list `view` builds it through, declared once so
# the two cannot drift.
#
# THE TWO QUESTIONS, IN ORDER, AND THE SECOND IS THE ONE THAT MATTERS.
#
#   the control   At ONE commit, every unit is parsed AND rebuilt, and the two
#                 keys must be equal. A disagreement closes the lever here, for
#                 the price of one run instead of a replay. It is a control and
#                 not the gate: both sides take the macro half from the same
#                 parse, so that comparison passes by construction, and the
#                 command says so in its own line.
#
#   the gate      ACROSS commits, with object bytes as ground truth - 010's
#                 method, which is the only evidence this project accepts for a
#                 missed change. A record is written at each commit and read at
#                 the next, and every unit lands in one of four classes. WRONG
#                 is the fatal one and zero is the only pass.
#
# The control runs first and the gate does not run if it fails. A procedure
# proved on a known-good input before it is pointed at a hundred commits is
# cheaper than a hundred commits of a procedure nobody checked.
#
# IT INSTALLS NOTHING. It reads libuv and the toolchain read-only, clones the
# fixture into /tmp, and writes under /tmp and in one directory inside the
# clone it makes itself.
set -u

BIN=${BIN:-$HOME/librarian-target/release/librarian}
SRC=${SRC:-/home/geektrading/fairtest/libuv}
WORK=${WORK:-/tmp/librarian-067}
# 066's commit, so the control is asked about the tree 066 measured.
COMMIT=${COMMIT:-33395d14}
# How many commits the gate walks, ENDING at COMMIT. 037 used 100; the default
# here is smaller because every commit costs a full parse of every unit to
# write the next record, and a gate nobody can afford to run is not a gate.
COMMITS=${COMMITS:-20}

# THE SAME TOOLCHAIN 037 AND 066 MEASURED, because every cost column here is
# only meaningful against the compile it is compared with. AOSP's prebuilt
# clang 21 ships the `libclang.so` this route loads - beside the driver, not on
# the loader path, which is why LIBRARIAN_LIBCLANG exists (042).
#
# 066 recorded why there is no fallback to `cc`: /usr/bin/cc here has no
# libclang beside it, the route refused by name, and nothing was measured. A
# default that cannot work produces a run that looks like it happened.
AOSP=${AOSP:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158}
if [ -z "${CC_DRIVER:-}" ]; then
  if [ -x "$AOSP/bin/clang" ]; then
    CC_DRIVER=$AOSP/bin/clang
  else
    CC_DRIVER=cc
  fi
fi

HERE=$(cd "$(dirname "$0")" && pwd)
# 024's rule: one copy of the compile-database reader. 066 wrote it, this uses
# it, and a second copy would drift from the first in a way that reads as a
# change in the measurement.
FLAGS_PY=$HERE/../066-the-surface-per-header/flags.py

die() { echo "ABORTED: $*" >&2; exit 1; }

[ -x "$BIN" ] || die "no librarian at $BIN"
[ -f "$FLAGS_PY" ] || die "no flags.py at $FLAGS_PY"
for t in cmake ninja git python3; do
  command -v "$t" >/dev/null 2>&1 || die "no $t"
done
# A command this binary does not have is a run that cannot happen. Asked of
# the binary, so a stale binary says so here instead of in a table of errors.
"$BIN" rebuild-check 2>&1 | grep -q 'unknown command' \
  && die "this binary has no rebuild-check; build the current tree"
"$BIN" routes | grep -q '^libclang' \
  || die "this binary does not offer the libclang route"

DRIVER=$(command -v "$CC_DRIVER") || die "no $CC_DRIVER on PATH"
LIBCLANG=${LIBRARIAN_LIBCLANG:-$(dirname "$(dirname "$DRIVER")")/lib/libclang.so}
if [ -f "$LIBCLANG" ]; then
  export LIBRARIAN_LIBCLANG="$LIBCLANG"
  echo "libclang: $LIBCLANG ($(stat -c %s "$LIBCLANG") bytes)"
else
  die "no libclang at $LIBCLANG - name one with LIBRARIAN_LIBCLANG, or point CC_DRIVER at a clang that ships one"
fi
echo "compiler: $DRIVER"

rm -rf "$WORK"
mkdir -p "$WORK" || die "cannot create $WORK"
TREE=$WORK/libuv
git clone -q "$SRC" "$TREE" || die "cannot clone $SRC"
( cd "$TREE" && git checkout -q "$COMMIT" ) || die "no commit $COMMIT in $SRC"

configure() {
  ( cd "$TREE" && cmake -S . -B build -G Ninja \
      -DCMAKE_EXPORT_COMPILE_COMMANDS=ON -DCMAKE_BUILD_TYPE=Release \
      > "$WORK/cmake.log" 2>&1 ) || return 1
  [ -f "$TREE/build/compile_commands.json" ] || return 1
  python3 "$FLAGS_PY" "$TREE/build/compile_commands.json" "$TREE" "$WORK"
}

configure || die "cmake failed; see $WORK/cmake.log"
mapfile -t UNITS < "$WORK/units.txt"
FLAGS=$(cat "$WORK/flags.txt")
echo "units:   ${#UNITS[@]}"
echo "flags:   $FLAGS"

# ------------------------------------------------------------- the headers
#
# THE HEADERS THE UNITS ACTUALLY READ, ASKED OF THE BINARY RATHER THAN OF THE
# FILESYSTEM. 066 recorded why: stubbing every .h under include/ and src/ asks
# about `include/uv/aix.h`, which declares nothing on this platform, and a key
# over nothing recognises everything. The headers worth asking about are the
# ones some unit on THIS platform publishes from.
echo
echo "==== which headers do the units read ===="
"$BIN" unit "${UNITS[@]}" \
  --scheme declarations --derive libclang --explain \
  --root "$TREE" --catalogue "$WORK/cat0" \
  -- "$CC_DRIVER" $FLAGS > "$WORK/units-only.txt" 2>&1 < /dev/null
echo "exit $?"
sed -n 's/.*  from \([^ ]*\).*/\1/p' "$WORK/units-only.txt" | sort -u > "$WORK/headers.txt"
echo "headers: $(wc -l < "$WORK/headers.txt")"
cat "$WORK/headers.txt"
[ -s "$WORK/headers.txt" ] || die "no header was named, so there is nothing to rebuild from"

# EVERY HEADER IS HANDED OVER, including the ones 066 measured cannot be
# parsed alone. `rebuild-check` prints each refusal and carries on, and a
# header that refuses on its own is still REACHED by a parse of one that
# includes it - which is the whole reason the coverage check is against
# `Surfaces::reached` and not against the rows a parse produced.
HEADER_ARGS=()
while IFS= read -r rel; do
  [ -f "$TREE/$rel" ] || continue
  HEADER_ARGS+=(--header "$TREE/$rel")
done < "$WORK/headers.txt"
[ "${#HEADER_ARGS[@]}" -gt 0 ] || die "not one named header is a file in the tree"

# ---------------------------------------------------- the control, at one commit
echo
echo "==== CONTROL: a rebuilt key against the parsed key, at $COMMIT ===="
"$BIN" rebuild-check "${UNITS[@]}" "${HEADER_ARGS[@]}" \
  --root "$TREE" --record "$WORK/control.txt" \
  -- "$CC_DRIVER" $FLAGS > "$WORK/control.log" 2>&1 < /dev/null
status=$?
cat "$WORK/control.log"
if [ "$status" -ne 0 ]; then
  echo
  echo "CONTROL FAIL - a key rebuilt from the surfaces is not the key the parse"
  echo "computed. The gate below is not run: a procedure that disagrees with"
  echo "itself at one commit has nothing to say about a hundred."
  exit 1
fi
echo "CONTROL PASS - every unit's rebuilt key is the key its parse computed"

# ------------------------------------------- the gate, across the history
#
# WRITTEN IN PYTHON AND NOT HERE, for the same reason 037 is a wrapper: the
# loop has to compile every unit at every commit, hash the objects, and join
# three answers per unit per commit. A shell doing that is a shell nobody can
# check.
echo
echo "==== GATE: the same question across $COMMITS commits, against object bytes ===="
# NOT FLAGS. The gate re-reads the compile database at every commit, because a
# commit can add a unit or change a flag, and it parses each commit under that
# commit's own flags rather than the ones this control happened to use.
export BIN TREE WORK CC_DRIVER COMMIT COMMITS
export HEADERS="$WORK/headers.txt"
export TMPDIR=/tmp
exec python3 "$HERE/across.py"
