#!/usr/bin/env bash
# 057 — rung 3 for C, measured by the build and the compiler rather than by a
# line scanner.
#
# THE QUESTION. `librarian scan` reports six unresolved includes on libuv, and
# a file with an unresolved import loses every claim about it. All six name a
# z/OS header:
#
#   src/unix/os390.c            zos-base.h, zos-sys-info.h, csrsic.h,
#                               and "//'SYS1.SAMPLIB(CSRSIC)'"
#   src/unix/os390-syscalls.h   zos-base.h
#   src/unix/core.c             zos-sys-info.h   (inside #if defined(__MVS__))
#   src/unix/process.c          zos-base.h       (inside #if defined(__MVS__))
#   test/run-tests.c            zos-base.h       (inside #ifdef __MVS__)
#   test/run-benchmarks.c       zos-base.h       (inside #ifdef __MVS__)
#
# The scanner is right to refuse: it reads lines, and a line cannot tell it
# whether a header is a missing project file or somebody else's library. Rung 3
# asks whether every IN-PROJECT import resolved, and that is a question about
# the build, which knows what it compiles and where its headers come from.
#
# WHAT THIS MEASURES, and the whole point is that nothing here is argued:
#
#   A. The unit list, from CMake's own `compile_commands.json`. Is os390.c a
#      unit on this machine?
#   B. Every unit's dependency list, from the compiler itself (`-M`). A header
#      the compiler cannot find is a FAILURE, and a failure is the hole rung 3
#      is asking about. A zos header appearing in any list would be the other
#      kind of hole.
#   C. The control: a header that IS missing must be caught. One unit is
#      compiled with a deliberately broken include and the scan must fail.
#
# It installs nothing, reads libuv read-only, and writes only under $WORK.
set -u

TREE=${TREE:-/mnt/c/Development/repos/reference/libuv}
WORK=${WORK:-/tmp/librarian-057}
CC_=${CC_:-gcc}

command -v cmake >/dev/null || { echo "no cmake"; exit 1; }
command -v "$CC_" >/dev/null || { echo "no $CC_"; exit 1; }
[ -f "$TREE/CMakeLists.txt" ] || { echo "no libuv at $TREE"; exit 1; }

rm -rf "$WORK"
mkdir -p "$WORK"
B="$WORK/build"

echo "tree      $TREE"
echo "compiler  $("$CC_" --version | head -1)"
echo "cmake     $(cmake --version | head -1)"
echo

echo "=== configuring, which is where the build states what it compiles ==="
cmake -S "$TREE" -B "$B" \
      -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
      -DLIBUV_BUILD_TESTS=ON \
      -DCMAKE_BUILD_TYPE=Debug >"$WORK/cmake.log" 2>&1 \
  || { echo "cmake failed, see $WORK/cmake.log"; tail -20 "$WORK/cmake.log"; exit 1; }
[ -f "$B/compile_commands.json" ] || { echo "no compile_commands.json"; exit 1; }
echo "ok, $B/compile_commands.json"
echo

# ---------------------------------------------------------------- A -------
# The unit list. python3 reads the JSON because a build command holds quoted
# arguments and `grep` would mangle them.
python3 - "$B/compile_commands.json" "$WORK" <<'PY'
import json, os, shlex, sys
cc, work = sys.argv[1], sys.argv[2]
rows = json.load(open(cc))
units = []
for r in rows:
    args = r.get("arguments") or shlex.split(r["command"])
    units.append((r["directory"], r["file"], args))
with open(os.path.join(work, "units.tsv"), "w") as f:
    for d, src, args in units:
        f.write("\t".join([d, src, "\x1f".join(args)]) + "\n")
print("=== A. what the build compiles on this machine ===")
print("  units                       %d" % len(units))
os390 = [s for _, s, _ in units if "os390" in s]
print("  units matching os390        %d" % len(os390))
for s in os390:
    print("    " + s)
PY
echo

# ---------------------------------------------------------------- B -------
echo "=== B. what the compiler says each unit opens ==="
total=0; ok=0; failed=0; zos=0
: >"$WORK/failures.txt"
: >"$WORK/zos.txt"
while IFS=$'\t' read -r dir src argline; do
  total=$((total + 1))
  # Rebuild the argv the build uses, then ask for the dependency list instead
  # of an object. -MM would hide system headers; -M keeps every one, so a
  # missing header of any kind still fails.
  args=()
  while IFS= read -r -d $'\x1f' a; do args+=("$a"); done < <(printf '%s\x1f' "$argline")
  out=()
  skip=0
  for a in "${args[@]}"; do
    case "$a" in
      -o) skip=1; continue ;;
      -c) continue ;;
    esac
    if [ "$skip" = 1 ]; then skip=0; continue; fi
    out+=("$a")
  done
  if ( cd "$dir" && "${out[@]}" -M -MF "$WORK/dep.mk" ) 2>"$WORK/dep.err"; then
    ok=$((ok + 1))
    if grep -qiE 'zos-|csrsic|SYS1\.' "$WORK/dep.mk"; then
      zos=$((zos + 1))
      echo "$src" >>"$WORK/zos.txt"
    fi
  else
    failed=$((failed + 1))
    { echo "--- $src"; head -3 "$WORK/dep.err"; } >>"$WORK/failures.txt"
  fi
done <"$WORK/units.tsv"

printf '  units scanned               %d\n' "$total"
printf '  every header found          %d\n' "$ok"
printf '  a header NOT found          %d\n' "$failed"
printf '  a z/OS header opened        %d\n' "$zos"
if [ "$failed" != 0 ]; then
  echo
  echo "  the failures, which are the holes rung 3 asks about:"
  sed 's/^/    /' "$WORK/failures.txt" | head -40
fi
echo

# ---------------------------------------------------------------- C -------
# THE CONTROL. A pass above means nothing unless a real hole fails here.
echo "=== C. the control: a header that is really missing must fail ==="
read -r dir src argline <"$WORK/units.tsv"
mkdir -p "$WORK/control"
cp "$src" "$WORK/control/probe.c"
sed -i '1i #include "a-header-that-is-not-there.h"' "$WORK/control/probe.c"
args=()
while IFS= read -r -d $'\x1f' a; do args+=("$a"); done < <(printf '%s\x1f' "$argline")
out=()
skip=0
for a in "${args[@]}"; do
  case "$a" in
    -o) skip=1; continue ;;
    -c) continue ;;
    "$src") out+=("$WORK/control/probe.c"); continue ;;
  esac
  if [ "$skip" = 1 ]; then skip=0; continue; fi
  out+=("$a")
done
if ( cd "$dir" && "${out[@]}" -M -MF "$WORK/control.mk" ) 2>"$WORK/control.err"; then
  echo "  FAIL - the broken include was not caught, so section B proves nothing"
else
  echo "  caught: $(head -1 "$WORK/control.err")"
fi

echo
echo "everything written under $WORK"
