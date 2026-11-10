#!/usr/bin/env bash
# The replay, per UNIT rather than per commit.
#
# [047](../047-a-swift-module-replayed/RESULT.md) and
# [048](../048-the-replay-generalised/RESULT.md) replay ONE unit over a
# history, which is the right shape for a language whose unit is a module or a
# crate and the wrong shape for one whose unit is a file or a directory. 048's
# own reading of its three near-zeros was that the denominator was too small to
# say anything: 3 commits, 36, 49.
#
# So this counts **unit-modification events** - every (unit, commit) pair where
# that unit's bytes changed - which is the same question libuv's replay asked
# of 37 translation units, and the only shape under which a file-unit or
# package-unit language can produce a figure worth printing.
#
#   LANG_=python   [049](RESULT.md). The unit is the FILE. `librarian
#                  interface --language python`, driven by Python's own `ast`
#                  through tools/py-surface.py. It PARSES rather than compiles,
#                  so no commit needs a dependency fetched and nothing is ever
#                  checked out: each version is read straight out of the object
#                  store. 1685 commits in 31 minutes.
#   LANG_=go       The unit is the DIRECTORY, through Go's own export data -
#                  `go list -export -trimpath` and `go tool pack x`, which
#                  [052](../052-go-export-data/RESULT.md) made Go's route.
#                  It COMPILES the package, so unlike Python's arm it needs
#                  the whole module present and its dependencies resolvable,
#                  which is why this arm checks out each commit and Python's
#                  arm does not.
#
#                  Its figure is
#                  [055](../055-a-go-history-replayed/RESULT.md): 283 of
#                  1904 events avoided over 2253 commits of pocketbase,
#                  14.9%, in 3h30. The control had given 50% of 14 events on
#                  tools/cron through `go doc -all`, which 051 then measured
#                  MISSING A CHANGE - a reminder that a control proves the
#                  procedure and not the answer.
#
# Three rules, two carried over from 047 and one that the Python arm adds:
#
#   * the ORIGINAL is never checked out. 002's rule.
#   * the unit's sources are discovered per commit, never assumed.
#   * where the route allows it, NOTHING is checked out at all. 048 measured
#     `git checkout` dominating its own clock, and a checkout of yt-dlp moves
#     24,000 files to look at the three that changed.
#
# Only units whose bytes CHANGED are re-surfaced. That is not the identity rule
# being assumed - a surface is a function of the bytes, so a unit whose bytes
# held cannot have moved, and recomputing it would prove nothing. The
# three-way comparison is untouched.
#
# Writes only under WORK.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
# Overridable, and that is not a convenience.
#
# A replay holds this binary open for hours, so a second arm cannot be built
# over it - and EDITING THIS FILE while a run is inside it is worse. bash reads
# a script incrementally: a run that was 1424 commits of 1425 through jsoup's
# history died on `line 335: ;;` because this file had grown an ArkTS arm
# underneath it. The events survived, the printed summary did not.
#
# So: `cargo build --target-dir <elsewhere>` and point BIN there, and leave the
# script alone until the run ends.
BIN=${BIN:-"$ROOT/target/debug/librarian.exe"}

LANG_=${LANG_:-${1:-python}}
case "$LANG_" in
  python)
    FIXTURE=${FIXTURE:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/yt-dlp"}
    # The scope is yt_dlp/ WITHOUT extractor/. 1043 of this tree's 1124
    # modules are site extractors - one class each, added in bulk, and their
    # history is additive by construction. 048's finding was that an additive
    # history has nothing for identity to avoid, so including them would be
    # choosing the fixture to flatter the answer in the other direction.
    SCOPE=${SCOPE:-yt_dlp}
    EXCLUDE=${EXCLUDE:-:!yt_dlp/extractor}
    PATTERN=${PATTERN:-'[.]py$'}
    REJECT=${REJECT:-}
    UNIT=file
    CHECKOUT=no
    ;;
  go)
    FIXTURE=${FIXTURE:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/pocketbase"}
    SCOPE=${SCOPE:-.}
    # Nothing is excluded by path. A Go tree's additive bulk is not in one
    # directory the way yt-dlp's extractors are.
    EXCLUDE=${EXCLUDE:-:!**/testdata/**}
    PATTERN=${PATTERN:-'[.]go$'}
    # A _test.go file is compiled into the test binary and not into the
    # package, so it is not part of what dependents can see.
    REJECT=${REJECT:-'_test[.]go$'}
    UNIT=dir
    CHECKOUT=yes
    GO=${GO:-go}
    command -v "$GO" >/dev/null || { echo "go is not on PATH"; exit 1; }
    ;;
  java)
    # jsoup: 1429 of its 2595 commits touch src/main/java, 102 files there,
    # and its only dependencies are three annotation jars. A Java project
    # with no runtime dependencies is what this arm needs, because the route
    # COMPILES and a replay cannot fetch a dependency tree 1429 times.
    FIXTURE=${FIXTURE:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/jsoup"}
    SCOPE=${SCOPE:-src/main/java}
    # Nothing to exclude: src/main/java IS the library, and the tests live
    # under src/test/java which the scope already leaves out.
    EXCLUDE=${EXCLUDE:-:!**/package-info.java}
    PATTERN=${PATTERN:-'[.]java$'}
    REJECT=${REJECT:-}
    UNIT=file
    # javac resolves the file's references from the SOURCEPATH, so the whole
    # tree has to be on disk at that commit. Python's arm can write three
    # blobs; this one cannot.
    CHECKOUT=yes
    JBR=${JBR:-"/c/Program Files/Android/Android Studio/jbr/bin"}
    JAVAC=${JAVAC:-"$JBR/javac.exe"}
    JAVAP=${JAVAP:-"$JBR/javap.exe"}
    JAVA_DEPS=${JAVA_DEPS:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/java-deps"}
    [ -x "$JAVAC" ] || { echo "no javac at $JAVAC"; exit 1; }
    [ -x "$JAVAP" ] || { echo "no javap at $JAVAP"; exit 1; }
    # The jars jsoup's own history needs, which is a set found by MEASURING
    # rather than guessing: every `+import` ever added under src/main/java,
    # minus java* and org.jsoup, is org.jspecify (73), org.apache.commons.lang
    # (26), org.w3c.dom (the JDK's), com.sun.xml.internal (the JDK's, and
    # gone from modern ones), javax.annotation and com.google.re2j. So
    # jspecify for the era after November 2023, jsr305 for the javax.annotation
    # one, commons-lang for the 2009-2011 one, and re2j for the Re2jRegex
    # helper.
    #
    # Guessing cost a run. The first attempt carried three of the five and
    # refused 198 of its first 217 events - 91% - because jsoup's early
    # classes import org.apache.commons.lang and javac was told nothing about
    # it. A missing dependency is not a refusal worth reporting; it is the
    # harness failing to describe the project.
    CP=""
    for j in "$JAVA_DEPS"/*.jar; do
      [ -f "$j" ] || continue
      CP="$CP$(cygpath -w "$j");"
    done
    [ -n "$CP" ] || { echo "no jars under $JAVA_DEPS"; exit 1; }
    ;;
  arkts)
    # OpenHarmony's own Settings application: 199 of its 1429 commits touch a
    # .ets file and there are 1895 of them, which is the largest ArkTS history
    # within reach. CircleAI's harmonyos/ has SEVEN such commits, and 048's
    # finding was that a denominator that small says nothing.
    FIXTURE=${FIXTURE:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/applications_settings"}
    SCOPE=${SCOPE:-.}
    EXCLUDE=${EXCLUDE:-:!**/ohosTest/**}
    PATTERN=${PATTERN:-'[.]ets$'}
    REJECT=${REJECT:-}
    UNIT=file
    # tsc resolves the file's imports off disk, so the tree has to be there.
    CHECKOUT=yes
    SDK=${SDK:-/c/Development/toolchains/arkts/sdk/ets}
    ETSC=${ETSC:-"$SDK/build-tools/ets-loader/node_modules/typescript/lib/tsc.js"}
    SDK_TSCONFIG=${SDK_TSCONFIG:-"$SDK/build-tools/ets-loader/tsconfig.json"}
    PY=${PY:-python}
    [ -f "$ETSC" ] || { echo "no ets-loader tsc at $ETSC"; exit 1; }
    [ -f "$SDK_TSCONFIG" ] || { echo "no SDK tsconfig at $SDK_TSCONFIG"; exit 1; }
    command -v node >/dev/null || { echo "node is not on PATH"; exit 1; }
    command -v "$PY" >/dev/null || { echo "no $PY on PATH"; exit 1; }
    ;;
  *) echo "LANG_ must be python, go, java or arkts"; exit 2 ;;
esac

WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-049-$LANG_"}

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
BLOB="$WORK/blob"
OUT="$WORK/out"
EVENTS="$WORK/events.tsv"
rm -rf "$CLONE" "$CAT" "$BLOB" "$OUT"
mkdir -p "$BLOB" "$OUT"
: > "$EVENTS"

# LFS IS TURNED OFF IN THE CLONE, and not as a convenience.
#
# A repository that keeps binaries in Git LFS cannot be checked out from a
# local clone: the objects are not there and there is no endpoint to fetch
# them from, so `git checkout` dies with `smudge filter lfs failed` on the
# first jar it meets. OpenHarmony's app samples do this, and the replay spent
# 34 minutes per slice failing every checkout and reporting ZERO events - a
# silent nothing that looks exactly like a history with no changes in it.
#
# Pointer files instead of binaries is the right trade here: no route in this
# project reads a jar or a PNG, and a surface is computed from source.
LFS_OFF=(-c filter.lfs.smudge=cat -c filter.lfs.process= -c filter.lfs.required=false)

if [ "$CHECKOUT" = yes ]; then
  git clone "${LFS_OFF[@]}" --quiet --no-hardlinks "$FIXTURE" "$CLONE" 2>/dev/null \
    || { echo "could not clone $FIXTURE"; exit 1; }
else
  git clone "${LFS_OFF[@]}" --quiet --no-hardlinks --no-checkout "$FIXTURE" "$CLONE" 2>/dev/null \
    || { echo "could not clone $FIXTURE"; exit 1; }
fi

# --------------------------------------------- the ArkTS toolchain's config ----
# ArkTS's route reads its settings from a config file, because three of them
# have no command-line flag - above all `compilerOptions.ets`, the table of
# ArkUI component names and builder forms without which `Column() {` inside
# `build()` does not parse. The CALLER declares that config, the way it
# declares the compiler, and 058 is where the measurement is.
#
# What goes into it:
#
#   1. the SDK's own ets-loader/tsconfig.json, compilerOptions and all;
#   2. a baseUrl over the SDK's THREE declaration sets - api for `@ohos.*`,
#      kits for `@kit.*`, arkts for `@arkts.*` - merged, because tsc takes one;
#   3. ArkUI's global declarations as `files`, since they are script files
#      rather than modules and so have to be inputs;
#   4. `paths` for the project's own module aliases, read out of its
#      oh-package.json5 files, which is what ohpm resolves.
#
# It is generated here for the tip and then AGAIN after every checkout, inside
# the loop. The first version held it fixed, on the reasoning that the config's
# digest is a fact in the key and regenerating it would move every surface.
# That reasoning was wrong in effect - the config only changes when the
# project's own oh-package.json5 files do - and it was the single biggest
# source of refusals in 058's first ArkTS replay: the tip's module aliases
# were the only ones that could ever resolve.
if [ "$LANG_" = arkts ]; then
  DECLS="$WORK/sdk-decls"
  GLOBALS="$WORK/arkui-globals.d.ts"
  BASE_CFG="$WORK/base-tsconfig.json"
  if [ ! -d "$DECLS" ]; then
    mkdir -p "$DECLS"
    for d in api kits arkts; do
      [ -d "$SDK/$d" ] && cp -r "$SDK/$d/." "$DECLS/"
    done
  fi
  : > "$GLOBALS"
  # TWO directories, not one: `component/` is ArkUI's types and
  # `build-tools/ets-loader/declarations/` is `global.d.ts` - console,
  # setTimeout, what every file uses. Leaving the second out produced
  # `TS2584: Cannot find name` on 6 of 24 sampled files, which reads as the
  # tree's fault and is the harness's.
  for d in "$SDK/component" "$SDK/build-tools/ets-loader/declarations"; do
    [ -d "$d" ] || continue
    for f in "$d"/*.d.ts; do
      [ -f "$f" ] || continue
      printf '/// <reference path="%s" />\n' "$(cygpath -m "$f")" >> "$GLOBALS"
    done
  done
  echo "SDK declarations merged into $DECLS, $(ls "$DECLS" | wc -l) entries"
  # The clone is already at its tip here: the per-commit checkout happens
  # inside the loop below.
  "$PY" "$ROOT/experiments/058-two-histories-and-a-wall/arkts-base-config.py" \
      "$(cygpath -w "$BASE_CFG")" "$(cygpath -w "$SDK_TSCONFIG")" \
      "$(cygpath -w "$CLONE")" "$(cygpath -w "$DECLS")" "$(cygpath -w "$GLOBALS")" \
    || { echo "could not write the toolchain config"; exit 1; }
fi

# ---------------------------------------------------------- per language ----
# Which unit a changed file belongs to. The address the surface is keyed on.
unit_of() {
  # The newline is load-bearing. Without it the caller's loop concatenates
  # every changed path into one string, `sort -u` sees a single line, and
  # every commit that touched two files produces NO event instead of one or
  # two. It cost 65 of 179 events in the Python control and nothing
  # complained - the run just reported a smaller, plausible number.
  case "$UNIT" in
    file) printf '%s\n' "$1" ;;
    dir)  dirname "$1" ;;
  esac
}

# A name for the unit, for the route's --module-name.
module_of() {
  case "$UNIT" in
    file) basename "$1" | sed 's/[.][^.]*$//' ;;
    dir)  if [ "$1" = "." ]; then echo root; else basename "$1"; fi ;;
  esac
}

# What the unit publishes, through the product. The one thing that varies.
surface_of() {
  local target=$1 module=$2
  case "$LANG_" in
    python)
      "$BIN" interface "$(cygpath -w "$target")" --language python \
          --module-name "$module" --out "$(cygpath -w "$OUT")" \
          --root "$(cygpath -w "$BLOB")" --catalogue "$(cygpath -w "$CAT")" \
          --fresh -- python "$(cygpath -w "$ROOT/tools/py-surface.py")" 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
      ;;
    arkts)
      # ONE tool, and the toolchain's own config declared after it. No other
      # flags: tsc refuses most of them alongside `-p`, and everything they
      # would have said is in the config.
      #
      # --out is cleared per unit because tsc writes a declaration for every
      # file it had to read. The route keeps only this unit's - 058 fixed that
      # too, after one file came back with eleven artifacts, ten of them
      # another module's.
      rm -rf "$OUT"; mkdir -p "$OUT"
      "$BIN" interface "$(cygpath -w "$target")" --language arkts \
          --module-name "$module" --out "$(cygpath -w "$OUT")" \
          --root "$(cygpath -w "$CLONE")" \
          --catalogue "$(cygpath -w "$CAT")" --fresh \
          -- node "$(cygpath -w "$ETSC")" \
             --base-config "$(cygpath -w "$BASE_CFG")" 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
      ;;
    java)
      # TWO tools, after two `--`: javac writes the class files, which hold
      # the bodies, and `javap -public -constants` prints the signatures and
      # the constant values - 051's class, since a `static final` is folded
      # into every dependent that reads it.
      #
      # `-implicit:none` is the whole reason this arm can be per-FILE.
      # Without it javac writes a class file for every source it had to read
      # off the sourcepath, they all land in --out, javap reads the lot, and
      # the "surface of Element.java" comes out as 1982 public names instead
      # of 158 - the surface of the closure, keyed under one file's name.
      # With it, javac still READS the sourcepath for type information and
      # emits only what was named. Checked against the other way of getting
      # there, a classpath of the whole tree compiled first: both give
      # 1a03e5da3ef1 for jsoup's Element.java.
      #
      # --out is cleared per unit because javap reads whatever class files
      # are in it, and a stale one from the previous unit would be folded
      # into this unit's surface.
      rm -rf "$OUT"; mkdir -p "$OUT"
      "$BIN" interface "$(cygpath -w "$target")" --language java \
          --module-name "$module" --out "$(cygpath -w "$OUT")" \
          --root "$(cygpath -w "$CLONE/$SCOPE")" \
          --catalogue "$(cygpath -w "$CAT")" --fresh \
          -- "$(cygpath -w "$JAVAC")" -implicit:none -nowarn \
             -sourcepath "$(cygpath -w "$CLONE/$SCOPE")" -classpath "$CP" \
          -- "$(cygpath -w "$JAVAP")" 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
      ;;
    go)
      # `go list` needs a main module, so it runs from the clone's root. The
      # route's source is the package DIRECTORY, which is Go's own unit.
      #
      # TWO tools, after two `--`: `go list -export` names the archive and
      # `go tool pack x` takes the interface out of it. A refiner is a fact
      # in the key like the compiler is, which is why the product makes it be
      # declared rather than inferred.
      ( cd "$CLONE" && "$BIN" interface "$(cygpath -w "$target")" --language go \
          --module-name "$module" --out "$(cygpath -w "$OUT")" \
          --root "$(cygpath -w "$CLONE")" --catalogue "$(cygpath -w "$CAT")" \
          --fresh -- "$GO" -- "$GO" tool pack 2>/dev/null ) \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
      ;;
  esac
}

echo
echo "The replay per unit, for $LANG_   (unit = $UNIT)"
echo "fixture  $FIXTURE"
echo "scope    $SCOPE, excluding ${EXCLUDE#:!}"
echo

COMMITS=$(git -C "$CLONE" log --first-parent --reverse --format=%H -- "$SCOPE" "$EXCLUDE")
nc=$(echo "$COMMITS" | grep -c .)

# SLICE=k/K runs the kth of K contiguous pieces of the history, so K of these
# can run at once on K clones. A compiling route spends its whole clock in
# compiler startup, one process at a time, and jsoup's 1425 commits take three
# and a half hours that way on eight cores.
#
# WHY THIS IS NOT AN APPROXIMATION. A slice cannot see the surface a unit had
# before its first commit, so its own AVOIDED/propagates verdicts are
# slice-local and wrong at the seams. The DIGESTS are not: a surface is a
# function of the bytes, so the digest recorded for (unit, commit) is the same
# whichever slice computed it. merge.sh reads every slice's events.tsv in
# global commit order and recomputes the verdicts exactly as one sequential
# run would, which is why a sliced run prints its own tally with a warning
# rather than a figure.
if [ -n "${SLICE:-}" ]; then
  k=${SLICE%%/*}; K=${SLICE##*/}
  case "$k/$K" in
    */0|/*|*/) echo "SLICE must be k/K, e.g. 2/6"; exit 2 ;;
  esac
  [ "$k" -ge 1 ] && [ "$k" -le "$K" ] || { echo "SLICE k must be 1..K"; exit 2; }
  per=$(( (nc + K - 1) / K ))
  from=$(( (k - 1) * per + 1 ))
  to=$(( k * per ))
  [ "$to" -gt "$nc" ] && to=$nc
  COMMITS=$(printf '%s\n' "$COMMITS" | sed -n "${from},${to}p")
  echo "SLICE $k of $K: commits $from..$to of $nc"
  echo "  its own verdicts are slice-local. merge.sh is the authority."
  nc=$(echo "$COMMITS" | grep -c .)
fi

echo "$nc commits touch the scope, oldest first"
echo "every (unit, commit) pair where the unit's bytes changed is one event"
echo

declare -A SURF
events=0; moved=0; avoided=0; refused=0; first=0; ci=0
start=$(date +%s)

for sha in $COMMITS; do
  ci=$((ci + 1))
  # --first-parent makes a merge compare against the branch it landed on, so a
  # squashed pull request counts once rather than per upstream commit.
  #
  # `show`, not `log -1`. `git log -1 <sha> -- <pathspec>` WALKS: when the
  # commit's own diff has nothing matching the pathspec and the
  # --diff-filter, log does not print it - it prints the nearest ANCESTOR
  # that does. A commit that only DELETES or only RENAMES has no A/M file at
  # all, so the harness read an older commit's file list, re-surfaced those
  # units at today's bytes, and recorded a hold. Four spurious AVOIDED in
  # 055's Go replay, and four plus a refusal in 049's Python one, every one
  # of them in the flattering direction. `git show` resolves a single object and never
  # walks; checked against `git diff <sha>^ <sha>` on a merge in both
  # fixtures, including the root commit, which still enumerates everything.
  changed=$(git -C "$CLONE" show --first-parent --format='' --name-only \
              --diff-filter=AM "$sha" -- "$SCOPE" "$EXCLUDE" \
            | grep -E "$PATTERN")
  [ -n "$REJECT" ] && changed=$(printf '%s\n' "$changed" | grep -vE "$REJECT")
  [ -z "$changed" ] && continue

  # Several changed files can share one unit - that is the whole point of a
  # directory unit - and the unit is surfaced ONCE per commit.
  units=$(for rel in $changed; do unit_of "$rel"; done | sort -u)

  if [ "$CHECKOUT" = yes ]; then
    git -C "$CLONE" checkout --quiet --force "$sha" 2>/dev/null || continue
    # PER COMMIT, and the first version of this held it fixed at the tip.
    #
    # The reasoning for holding it was that the config's digest is a fact in
    # the key, so regenerating it would move every surface. That is wrong in
    # effect: the config only changes when the project's oh-package.json5
    # files do, which is rare, so the digest is stable anyway - and the fixed
    # version made the TIP's module aliases the only ones that ever resolved.
    # 058's refusal classification found that out the hard way: 12 of 20
    # sampled refusals were `Cannot find module`, i.e. a historical module
    # layout the tip's paths could not name. A scope choice that caused most
    # of the refusals it was then asked to explain.
    if [ "$LANG_" = arkts ]; then
      "$PY" "$ROOT/experiments/058-two-histories-and-a-wall/arkts-base-config.py" \
          "$(cygpath -w "$BASE_CFG")" "$(cygpath -w "$SDK_TSCONFIG")" \
          "$(cygpath -w "$CLONE")" "$(cygpath -w "$DECLS")" \
          "$(cygpath -w "$GLOBALS")" >/dev/null 2>&1 || true
    fi
  else
    for rel in $changed; do
      mkdir -p "$BLOB/$(dirname "$rel")"
      git -C "$CLONE" show "$sha:$rel" > "$BLOB/$rel" 2>/dev/null || true
    done
  fi

  for u in $units; do
    module=$(module_of "$u")
    if [ "$CHECKOUT" = yes ]; then target="$CLONE/$u"; else target="$BLOB/$u"; fi
    [ -e "$target" ] || continue

    s=$(surface_of "$target" "$module")
    if [ -z "$s" ]; then
      refused=$((refused + 1))
      printf '%s\t%s\t%s\t%s\n' "${sha:0:8}" "$u" "-" "REFUSED" >> "$EVENTS"
      continue
    fi

    prev=${SURF[$u]:-}
    if [ -z "$prev" ]; then
      first=$((first + 1)); verdict="first"
    else
      events=$((events + 1))
      if [ "$s" = "$prev" ]; then
        avoided=$((avoided + 1)); verdict="AVOIDED"
      else
        moved=$((moved + 1)); verdict="propagates"
      fi
    fi
    SURF[$u]="$s"
    printf '%s\t%s\t%s\t%s\n' "${sha:0:8}" "$u" "$s" "$verdict" >> "$EVENTS"
  done

  if [ $((ci % 100)) -eq 0 ]; then
    printf '  %4d/%d commits   %d events   %d avoided   %d refused   %ds\n' \
      "$ci" "$nc" "$events" "$avoided" "$refused" "$(( $(date +%s) - start ))"
  fi
done

echo
echo "first twenty events"
head -20 "$EVENTS" | awk -F'\t' '{printf "  %-10s %-44s %-14s %s\n", $1, $2, $3, $4}'
echo
echo "what the replay says"
printf '  %-38s %s\n' "commits touching the scope" "$nc"
printf '  %-38s %s\n' "units first seen (added)" "$first"
printf '  %-38s %s\n' "unit-modification events" "$events"
printf '  %-38s %s\n' "refused (no surface at that commit)" "$refused"
printf '  %-38s %s\n' "its surface moved - propagates" "$moved"
printf '  %-38s %s\n' "surface held - AVOIDED" "$avoided"
if [ "$events" -gt 0 ]; then
  printf '  %-38s %s%%\n' "of the rebuilds timestamps would do" \
    "$((avoided * 100 / events))"
fi
printf '  %-38s %ds\n' "wall" "$(( $(date +%s) - start ))"
echo
echo "every event is in $EVENTS"
echo
echo "Not a cost measurement: nothing here derives a DEPENDENT, so what an"
echo "avoided rebuild would have been worth is unmeasured."
