#!/usr/bin/env bash
# 057, the C++ arm — the same question on re2, whose dependencies are not in
# its own tree.
#
# `librarian scan` reports 63 unresolved includes over re2's 88 files, and the
# ladder has said for a long time that this is the fixture rather than the
# route: re2 declares four dependencies in MODULE.bazel and none of them is in
# the checkout. So first they are put on disk at the versions re2 names, and
# then the same two questions are asked as in the C arm:
#
#   A. What does the build compile here, from CMake's own
#      `compile_commands.json`?
#   B. For every one of those units, can the compiler find every header it
#      opens? A header it cannot find is the hole rung 3 asks about. An ICU
#      header appearing in any list would be the other kind.
#   C. The control: a header that really is missing must fail.
#
# THE TWO IMPORTS LEFT OVER after the dependencies are present, and why neither
# is an in-project import:
#
#   re2/parse.cc  unicode/uniset.h, unistr.h, utypes.h  - inside
#                 `#if defined(RE2_USE_ICU)`. re2's CMakeLists looks for ICU
#                 only when RE2_USE_ICU is ON, and it is OFF by default, so
#                 ICU is a build MODE's dependency and not a declared one.
#   app/app.ts    './_re2' - the Emscripten module re2's own app/Makefile
#                 GENERATES. It is in no checkout of anything.
#
# It installs nothing outside $WORK, reads re2 and the pinned dependency
# sources read-only, and writes only under $WORK.
set -u

RE2=${RE2:-/mnt/c/Development/repos/reference/re2}
DEPS=${DEPS:?set DEPS to the directory holding abseil-cpp, googletest, benchmark}
WORK=${WORK:-/tmp/librarian-057-cpp}
JOBS=${JOBS:-$(nproc)}

command -v cmake >/dev/null || { echo "no cmake"; exit 1; }
[ -f "$RE2/CMakeLists.txt" ] || { echo "no re2 at $RE2"; exit 1; }
for d in abseil-cpp googletest benchmark; do
  [ -d "$DEPS/$d" ] || { echo "no $d under $DEPS"; exit 1; }
done

rm -rf "$WORK"
mkdir -p "$WORK/src"
PREFIX="$WORK/prefix"

echo "re2       $RE2"
echo "deps      $DEPS"
echo "compiler  $(c++ --version | head -1)"
echo

# Off the 9p mount, because building abseil across it takes minutes longer
# than building it.
echo "=== copying the pinned dependency sources to local disk ==="
for d in abseil-cpp googletest benchmark; do
  cp -r "$DEPS/$d" "$WORK/src/$d"
done
echo "ok"
echo

build_dep() {  # build_dep <name> <extra cmake args...>
  local name=$1; shift
  echo "=== building $name ==="
  cmake -S "$WORK/src/$name" -B "$WORK/b-$name" \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_CXX_STANDARD=17 \
        -DCMAKE_INSTALL_PREFIX="$PREFIX" \
        -DBUILD_SHARED_LIBS=OFF \
        "$@" >"$WORK/$name-configure.log" 2>&1 \
    || { echo "configure failed"; tail -15 "$WORK/$name-configure.log"; exit 1; }
  cmake --build "$WORK/b-$name" -j "$JOBS" >"$WORK/$name-build.log" 2>&1 \
    || { echo "build failed"; tail -20 "$WORK/$name-build.log"; exit 1; }
  cmake --install "$WORK/b-$name" >"$WORK/$name-install.log" 2>&1 \
    || { echo "install failed"; tail -15 "$WORK/$name-install.log"; exit 1; }
  echo "ok"
}

build_dep abseil-cpp -DABSL_PROPAGATE_CXX_STD=ON -DABSL_ENABLE_INSTALL=ON \
                     -DABSL_BUILD_TESTING=OFF
build_dep googletest -Dgtest_force_shared_crt=ON
build_dep benchmark -DBENCHMARK_ENABLE_TESTING=OFF \
                    -DBENCHMARK_ENABLE_GTEST_TESTS=OFF \
                    -DBENCHMARK_USE_BUNDLED_GTEST=OFF
echo

echo "=== configuring re2, with its dependencies present ==="
cmake -S "$RE2" -B "$WORK/b-re2" \
      -DCMAKE_BUILD_TYPE=Debug \
      -DCMAKE_CXX_STANDARD=17 \
      -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
      -DCMAKE_PREFIX_PATH="$PREFIX" \
      -DRE2_BUILD_TESTING=ON >"$WORK/re2-configure.log" 2>&1 \
  || { echo "configure failed"; tail -25 "$WORK/re2-configure.log"; exit 1; }
[ -f "$WORK/b-re2/compile_commands.json" ] || { echo "no compile_commands.json"; exit 1; }
echo "ok"
echo

python3 - "$WORK/b-re2/compile_commands.json" "$WORK" <<'PY'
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
print("=== A. what the build compiles here ===")
print("  units                       %d" % len(units))
for pat in ("python/_re2", "app/"):
    n = len([s for _, s, _ in units if pat in s])
    print("  units matching %-12s %d" % (pat, n))
PY
echo

echo "=== B. what the compiler says each unit opens ==="
total=0; ok=0; failed=0; icu=0
: >"$WORK/failures.txt"
: >"$WORK/icu.txt"
while IFS=$'\t' read -r dir src argline; do
  total=$((total + 1))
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
    if grep -qE '/unicode/(uniset|unistr|utypes)\.h' "$WORK/dep.mk"; then
      icu=$((icu + 1))
      echo "$src" >>"$WORK/icu.txt"
    fi
  else
    failed=$((failed + 1))
    { echo "--- $src"; head -3 "$WORK/dep.err"; } >>"$WORK/failures.txt"
  fi
done <"$WORK/units.tsv"

printf '  units scanned               %d\n' "$total"
printf '  every header found          %d\n' "$ok"
printf '  a header NOT found          %d\n' "$failed"
printf '  an ICU header opened        %d\n' "$icu"
if [ "$failed" != 0 ]; then
  echo
  echo "  the failures, which are the holes rung 3 asks about:"
  sed 's/^/    /' "$WORK/failures.txt" | head -40
fi
echo

echo "=== C. the control: a header that is really missing must fail ==="
read -r dir src argline <"$WORK/units.tsv"
mkdir -p "$WORK/control"
cp "$src" "$WORK/control/probe.cc"
sed -i '1i #include "a-header-that-is-not-there.h"' "$WORK/control/probe.cc"
args=()
while IFS= read -r -d $'\x1f' a; do args+=("$a"); done < <(printf '%s\x1f' "$argline")
out=()
skip=0
for a in "${args[@]}"; do
  case "$a" in
    -o) skip=1; continue ;;
    -c) continue ;;
    "$src") out+=("$WORK/control/probe.cc"); continue ;;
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
