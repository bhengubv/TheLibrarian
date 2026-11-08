#!/usr/bin/env bash
# Experiment 048 — the replay, parameterised by language.
#
# [047](../047-a-swift-module-replayed/RESULT.md) replayed a Swift module and
# the answer was 0 avoided of 3, on a three-file fixture. The lesson was not
# about Swift: it was that **fixture size decides whether a replay says
# anything**, because a small module is nearly all public and a scheme that
# skips private edits has nothing to skip.
#
# So this is 047's shape with the language as a parameter, 024's rule applied
# to a replay — one harness, and what changes is which route answers "what does
# this unit publish at this commit". Both gates, the clone discipline, the
# counting and every printed line are the same code, so a figure that differs
# between languages is a property of the language or its tree rather than of
# two harnesses drifting apart.
#
#   LANG=rust    the SCANNER's unit layer. Rust has no declared route - 046
#                measured rustc --emit=metadata and rejected it - so its best
#                route is `librarian scan --per-unit`, which keys the crate and
#                runs no compiler at all. The cheapest replay in the range.
#   LANG=kotlin  `librarian interface --language kotlin`, through the ABI
#                plugin 046 found. This one COMPILES, at about 62 seconds a
#                commit for a 322-file source set.
#   LANG=swift   047's arm, kept here so the generalisation can be checked
#                against the figure it is supposed to reproduce.
#
# It clones the fixture and never checks out the original. Writes only under
# WORK.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
MSVC="$ROOT/experiments/044-swift-interface-in-the-product/with-msvc.cmd"
KDIR="/c/Program Files/Android/Android Studio/plugins/Kotlin/kotlinc"
JAVA="/c/Program Files/Android/Android Studio/jbr/bin/java.exe"
GRADLE_CACHE="$HOME/.gradle/caches/modules-2/files-2.1"

LANG_=${LANG_:-${1:-rust}}
case "$LANG_" in
  rust)   FIXTURE=${FIXTURE:-/c/Development/repos/CircleAI}; SUBDIR=${SUBDIR:-rust} ;;
  kotlin) FIXTURE=${FIXTURE:-/c/Development/repos/CircleAI}; SUBDIR=${SUBDIR:-kotlin} ;;
  swift)  FIXTURE=${FIXTURE:-/c/Development/repos/aether-media}; SUBDIR=${SUBDIR:-swift} ;;
  *) echo "LANG_ must be rust, kotlin or swift"; exit 2 ;;
esac
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-048-$LANG_"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
[ -d "$FIXTURE/.git" ] || { echo "no git history at $FIXTURE"; exit 1; }

mkdir -p "$WORK"
LOCK="$WORK/.lock"
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK. Set WORK to run two at once."
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

CLONE="$WORK/clone"
CAT="$WORK/catalogue"
rm -rf "$CLONE" "$CAT"
# 002's rule: the ORIGINAL is never checked out. A replay that moves the user's
# working tree is a replay that can lose their work.
git clone --quiet --no-hardlinks "$FIXTURE" "$CLONE" 2>/dev/null \
  || { echo "could not clone $FIXTURE"; exit 1; }

# ---------------------------------------------------------- per language ----
# The unit's source files at the commit that is checked out.
sources_at() {
  case "$LANG_" in
    rust)   find "$CLONE/$SUBDIR" -name "*.rs" -not -path "*/target/*" \
              -not -path "*/vendor/*" -not -path "*/tests/*" 2>/dev/null | sort ;;
    kotlin) find "$CLONE/$SUBDIR/src/main/kotlin" -name "*.kt" 2>/dev/null | sort ;;
    swift)  local base="$CLONE/$SUBDIR/Sources" d
            for d in "$base"/*/; do
              [ -d "$d" ] || continue
              [ -f "$d/main.swift" ] && continue
              find "$d" -name "*.swift" 2>/dev/null | sort
              return 0
            done
            return 1 ;;
  esac
}

module_at() {
  case "$LANG_" in
    rust)   echo "crate" ;;
    kotlin) echo "CircleAI" ;;
    swift)  local base="$CLONE/$SUBDIR/Sources" d
            for d in "$base"/*/; do
              [ -d "$d" ] || continue
              [ -f "$d/main.swift" ] && continue
              basename "$d"; return 0
            done
            return 1 ;;
  esac
}

kotlin_classpath() {
  local j
  for j in kotlinx-coroutines-core-jvm-1.9.0.jar \
           kotlinx-serialization-core-jvm-1.9.0.jar \
           kotlinx-serialization-json-jvm-1.9.0.jar; do
    local f
    f=$(find "$GRADLE_CACHE/org.jetbrains.kotlinx" -name "$j" 2>/dev/null | head -1)
    [ -n "$f" ] && printf '%s;' "$(cygpath -w "$f")"
  done
}

# What the unit publishes at this commit. The one thing that varies.
surface_at() {
  local module=$1 out=$2; shift 2
  case "$LANG_" in
    rust)
      # No compiler. The scanner's unit layer keys the crate, and the crate
      # with the most files is the one being tracked - this fixture has one.
      # The digest is matched as a DIGEST, not by its column position. The
      # summary table above the per-unit rows also starts with the language
      # name and also has a number in field 4 - matching on position picked
      # it up, returned the literal word "crate" as the surface, and a
      # constant never changes, so every byte change read as AVOIDED. It came
      # out as a plausible 61%.
      "$BIN" scan "$CLONE/$SUBDIR" --per-unit --catalogue "$CAT" 2>/dev/null \
        | awk '$1 == "rust" && $2 ~ /^[0-9a-f]{12}$/ { print $4, $2 }' \
        | sort -rn | head -1 | awk '{print $2}'
      ;;
    kotlin)
      # An argfile, because 322 source paths is 32,703 bytes and Windows stops
      # a command line at 32 KB. The control failed with "Argument list too
      # long" before this existed.
      local af="$out/sources.argfile"
      mkdir -p "$out"
      printf '%s\n' "$@" | while IFS= read -r f; do cygpath -w "$f"; done > "$af"
      "$BIN" interface "@$af" --language kotlin --module-name "$module" \
          --out "$out" --root "$CLONE" --catalogue "$CAT" --fresh \
          -- "$JAVA" -cp "$(cygpath -w "$KDIR/lib/kotlin-compiler.jar")" \
             org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
             -kotlin-home "$(cygpath -w "$KDIR")" -nowarn \
             -classpath "$(kotlin_classpath)" \
             "-Xplugin=$(cygpath -w "$KDIR/lib/kotlinx-serialization-compiler-plugin.jar")" \
             "-Xplugin=$(cygpath -w "$KDIR/lib/jvm-abi-gen.jar")" 2>&1 \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
      ;;
    swift)
      local args=() f
      for f in "$@"; do args+=("$(cygpath -w "$f")"); done
      MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$MSVC")" "$(cygpath -w "$BIN")" \
          interface "${args[@]}" --language swift --module-name "$module" \
          --out "$(cygpath -w "$out")" --root "$(cygpath -w "$CLONE")" \
          --catalogue "$(cygpath -w "$CAT")" --fresh -- swiftc 2>&1 \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
      ;;
  esac
}

bytes_of() {
  local f
  while IFS= read -r f; do
    printf '%s ' "${f#"$CLONE/"}"
    sha256sum "$f" | awk '{print $1}'
  done | sha256sum | awk '{print substr($1,1,12)}'
}

echo
echo "Experiment 048 — the replay, for $LANG_"
echo "fixture  $FIXTURE/$SUBDIR"
echo

COMMITS=$(git -C "$CLONE" log --reverse --first-parent --format=%H -- "$SUBDIR")
n=$(echo "$COMMITS" | grep -c .)
echo "$n commits touch $SUBDIR/, oldest first"
echo
printf "%-10s %-16s %-6s %-14s %-14s %s\n" commit subject files bytes surface verdict
printf "%-10s %-16s %-6s %-14s %-14s %s\n" ------ ------- ----- ----- ------- -------

prev_bytes=""; prev_surface=""
touched=0; moved=0; avoided=0; refused=0; replayed=0; i=0
for sha in $COMMITS; do
  i=$((i + 1))
  git -C "$CLONE" checkout --quiet "$sha" 2>/dev/null || continue
  subject=$(git -C "$CLONE" log -1 --format=%s "$sha" | cut -c1-16)

  if ! mapfile -t SRC < <(sources_at); then SRC=(); fi
  if [ ${#SRC[@]} -eq 0 ]; then
    printf "%-10s %-16s %-6s %s\n" "${sha:0:8}" "$subject" 0 "no unit at this commit"
    continue
  fi
  module=$(module_at)
  b=$(printf '%s\n' "${SRC[@]}" | bytes_of)

  out="$WORK/out/$i"; rm -rf "$out"; mkdir -p "$out"
  s=$(surface_at "$module" "$out" "${SRC[@]}")
  if [ -z "$s" ]; then
    refused=$((refused + 1))
    printf "%-10s %-16s %-6s %-14s %s\n" \
      "${sha:0:8}" "$subject" "${#SRC[@]}" "$b" "REFUSED"
    continue
  fi
  replayed=$((replayed + 1))

  verdict="first"
  if [ -n "$prev_bytes" ]; then
    if [ "$b" = "$prev_bytes" ]; then
      verdict="unit untouched"
    elif [ "$s" = "$prev_surface" ]; then
      avoided=$((avoided + 1)); verdict="AVOIDED"
    else
      moved=$((moved + 1)); verdict="propagates"
    fi
    [ "$b" != "$prev_bytes" ] && touched=$((touched + 1))
  fi
  printf "%-10s %-16s %-6s %-14s %-14s %s\n" \
    "${sha:0:8}" "$subject" "${#SRC[@]}" "$b" "$s" "$verdict"
  prev_bytes="$b"; prev_surface="$s"
done

echo
echo "what the replay says"
printf "  %-34s %s\n" "commits touching $SUBDIR/" "$n"
printf "  %-34s %s\n" "replayed (a surface computed)" "$replayed"
printf "  %-34s %s\n" "refused" "$refused"
printf "  %-34s %s\n" "the unit's bytes changed" "$touched"
printf "  %-34s %s\n" "its surface moved - propagates" "$moved"
printf "  %-34s %s\n" "surface held - AVOIDED" "$avoided"
if [ "$touched" -gt 0 ]; then
  printf "  %-34s %s%%\n" "of the rebuilds timestamps would do" \
    "$((avoided * 100 / touched))"
fi
echo
echo "Not a cost measurement: nothing here compiles a DEPENDENT, so what an"
echo "avoided rebuild would have been worth is unmeasured."
