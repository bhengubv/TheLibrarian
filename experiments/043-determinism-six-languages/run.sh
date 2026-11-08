#!/usr/bin/env bash
# Experiment 043 — gate 1 for the six languages that did not have it.
#
# Build the same Collection input twice and compare the outputs byte for byte.
# That is the whole of gate 1, and the reason it is first in
# BENCHMARKING.md: an identity scheme over non-reproducible outputs is building
# on sand.
#
# ONE harness, six languages, which is 024's rule. 005, 008, 015 and 023 each
# wrote their own, and four harnesses for one question is how two of them came
# to measure different things - so what varies here is a parameter.
#
# Two arms per language, and the second one is the finding:
#
#   default    the toolchain as it ships
#   flagged    with whatever had to be turned off, named
#
# A language that reproduces with nothing turned off is worth knowing about;
# so is the exact record that leaks when it does not. 008 found a wall clock in
# every COFF header that way.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
COLL="$ROOT/collection"
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-043"}

JBR="/c/Program Files/Android/Android Studio/jbr/bin"
KOTLINC="/c/Program Files/Android/Android Studio/plugins/Kotlin/kotlinc/bin/kotlinc.bat"
ETSC="/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/node_modules/typescript/lib/tsc.js"
export JAVA_HOME="C:/Program Files/Android/Android Studio/jbr"

# ----------------------------------------------------------------- the lock --
# BENCHMARKING.md's run lock. Two runs of this harness would delete each
# other's trees mid-flight, and the symptom is not an error about collisions -
# it is empty variables and a plausible-looking table.
mkdir -p "$WORK"
LOCK="$WORK/.lock"
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK (pid $(cat "$LOCK" 2>/dev/null)). Set WORK to run two at once."
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

dirhash() {
  find "$1" -type f 2>/dev/null | sed "s|^$1/||" | sort | while read -r f; do
    printf '%s ' "$f"
    sha256sum "$1/$f" 2>/dev/null | awk '{print $1}'
  done | sha256sum | awk '{print $1}'
}

RESULTS=""
record() { RESULTS="${RESULTS}$1|$2|$3|$4"$'\n'; }

# Build the same input twice into sibling directories and compare.
#
# The output NAME is the same in both, which the first version of this harness
# got wrong: on Windows the linker writes the debug file's name into the binary,
# so compiling to o1.exe and o2.exe differs because the OUTPUTS were named
# differently. A control that fails because the control is wrong says nothing
# about what it was meant to check.
twice() {
  local lang=$1 arm=$2 note=$3 builder=$4 flags=${5:-}
  local d="$WORK/$lang/$arm"
  rm -rf "$d"; mkdir -p "$d/1" "$d/2"
  local n
  for n in 1 2; do
    if ! "$builder" "$d/$n" "$flags" >"$d/$n.log" 2>&1; then
      record "$lang" "$arm" "could not run" "$(grep -iE 'error|not found' "$d/$n.log" | head -1 | cut -c1-70)"
      return 2
    fi
  done
  local h1 h2
  h1=$(dirhash "$d/1"); h2=$(dirhash "$d/2")
  if [ "$h1" = "$h2" ]; then
    record "$lang" "$arm" PASS "$note"
    return 0
  fi
  # What differs, named rather than counted. A byte count says a gate failed;
  # the offset and the bytes say why.
  local diff_note="$note"
  local f1 f2
  f1=$(find "$d/1" -type f | sort | head -1)
  f2=${f1/\/1\//\/2\/}
  if [ -f "$f2" ]; then
    local n_bytes off
    n_bytes=$(cmp -l "$f1" "$f2" 2>/dev/null | wc -l | tr -d ' ')
    off=$(cmp -l "$f1" "$f2" 2>/dev/null | head -1 | awk '{print $1}')
    diff_note="$note — $n_bytes bytes differ, first at $off"
  fi
  record "$lang" "$arm" FAIL "$diff_note"
  return 1
}

# ------------------------------------------------------------------- java ----
build_java() { "$JBR/javac.exe" $2 -d "$1" "$COLL/java/Lib.java" "$COLL/java/App.java"; }
twice java default "javac 25.0.3, as it ships" build_java ""
twice java flagged "-g:none" build_java "-g:none"

# ----------------------------------------------------------------- kotlin ----
build_kotlin() { "$KOTLINC" $2 "$COLL/kotlin/lib.kt" "$COLL/kotlin/app.kt" -d "$1"; }
twice kotlin default "kotlinc 2.3.10, as it ships" build_kotlin ""

# ------------------------------------------------------------------- rust ----
# Compiled from a copy, because rustc writes the source path into the binary
# and the two arms must differ in nothing but the run.
build_rust() {
  cp -r "$COLL/rust/." "$1/" || return 1
  (cd "$1" && rustc main.rs -o collection.exe $2)
}
twice rust default "rustc, as it ships" build_rust ""
twice rust flagged "-C link-arg=/DEBUG:NONE" build_rust "-C link-arg=/DEBUG:NONE"

# ----------------------------------------------------------------- python ----
build_python() {
  python -c "
import py_compile, sys
out, src = sys.argv[1], sys.argv[2]
for name in ('lib', 'app'):
    py_compile.compile(src + '/' + name + '.py', out + '/' + name + '.pyc',
                       invalidation_mode=py_compile.PycInvalidationMode.CHECKED_HASH,
                       doraise=True)
" "$1" "$COLL/python"
}
twice python flagged "hash-based pyc (CHECKED_HASH)" build_python ""

# The default mode, and the arm has to EARN its answer.
#
# A first version compiled straight out of the Collection and PASSED, because
# the source's modification time is the same in both runs when nothing touches
# it - so the arm never reached the hazard it exists to show. That is 015's
# defect exactly: a gate passing without arriving at its own case.
#
# So the source is copied and given a different modification time per run,
# with identical CONTENT. That is the scenario this whole project is about: the
# same input, a different clock reading. A timestamp-invalidated .pyc records
# the clock; a hash-invalidated one records the content.
build_python_timestamp() {
  local src="$1/src"
  mkdir -p "$src"
  cp "$COLL/python/lib.py" "$COLL/python/app.py" "$src/" || return 1
  case "$1" in
    */1) touch -d "2020-01-01 00:00:00" "$src/lib.py" "$src/app.py" ;;
    *)   touch -d "2021-01-01 00:00:00" "$src/lib.py" "$src/app.py" ;;
  esac
  python -c "
import py_compile, sys
out, src = sys.argv[1], sys.argv[2]
for name in ('lib', 'app'):
    py_compile.compile(src + '/' + name + '.py', out + '/' + name + '.pyc',
                       invalidation_mode=py_compile.PycInvalidationMode.TIMESTAMP,
                       doraise=True)
" "$1" "$src" && rm -rf "$src"
}
twice python default "timestamp pyc (the default), same content, two clocks" build_python_timestamp ""

# ------------------------------------------------------------------ arkts ----
# ArkTS's own compiler now, out of the OpenHarmony SDK: the patched TypeScript
# inside ets-loader, which reads the `.ets` the Collection holds. The arm used
# to compile `collection/typescript/` with stock tsc and was labelled a
# stand-in; the SDK is on the disk, so the label can go rather than be excused.
build_ets() { node "$ETSC" "$COLL/arkts/lib.ets" "$COLL/arkts/app.ets" --outDir "$1"; }
twice arkts default "OpenHarmony 5.1.0.107 ets tsc 4.9.5, as it ships" build_ets ""

# --------------------------------------------------------------------- go ----
# In WSL, where the Go toolchain is. A script file rather than an inline
# command, because wsl.exe drops shell variables and an empty one turns a
# comparison into a lie.
GO_OUT=$(MSYS_NO_PATHCONV=1 wsl.exe -- bash "$(wslpath -a "$HERE/go-arm.sh" 2>/dev/null || echo "/mnt/c/Development/repos/TheLibrarian/experiments/043-determinism-six-languages/go-arm.sh")" 2>&1)
echo "$GO_OUT" | while IFS= read -r line; do
  case "$line" in
    go\|*) RESULTS="${RESULTS}${line}"$'\n' ;;
  esac
done
GO_LINES=$(echo "$GO_OUT" | grep '^go|' || true)

# ------------------------------------------------------------------ report ---
echo
echo "Experiment 043 — gate 1, six languages, one harness"
echo "Collection: $COLL  (frozen)"
echo
printf "%-8s %-9s %-7s %s\n" language arm result note
printf "%-8s %-9s %-7s %s\n" -------- --- ------ ----
printf "%s%s\n" "$RESULTS" "$GO_LINES" | grep -v '^$' | while IFS='|' read -r lang arm res note; do
  printf "%-8s %-9s %-7s %s\n" "$lang" "$arm" "$res" "$note"
done

echo
echo "Already gated elsewhere, not re-measured here:"
echo "  c#     001   a commit hash stamped in by SourceLink"
echo "  swift  005   a compiler version written into the module interface"
echo "  c      008   a wall clock in every COFF header; passes without debug info"
echo "  c++    015   the same single flag C needed, and nothing more"
