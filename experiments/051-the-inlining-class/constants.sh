#!/usr/bin/env bash
# Experiment 051, part B — does the route's surface move when a public
# constant's VALUE changes, and nothing else does?
#
# Part A asked whether the toolchain folds the value into a dependent. This
# asks whether the route notices. Unsound is the pair: **folded AND unmoved.**
#
# The pair is the whole fixture. Two files differing in one character:
#
#   v5-constant     a public compile-time constant, value 1
#   v6-constvalue   the same file, value 2
#
# For Swift, ArkTS and Java those are new members of the Collection, beside
# the five variants 045 has been using - and the reason they had to be added
# is that 045's five could not see this class at all. Its set is baseline,
# comment, body, private and new-public; all five pass for a route that drops
# constant values, which is how Java's `javap -public` kept rung 5 while
# being able to miss a change.
#
# For Go, Python and Kotlin the pair is generated here, which is 046's
# pattern: those languages have no variant scheme in the Collection, and an
# experiment that needs one writes its own.
#
# A HOLD is not automatically a defect. Python folds nothing - a module is
# read at import - so a held surface there is correct, and the route is doing
# what the language permits. The verdict column says which case each one is.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
# Overridable: a replay holds the binary open for hours, and a second arm
# cannot be built over it. `cargo build --target-dir <elsewhere>` and point
# BIN there.
BIN=${BIN:-"$ROOT/target/debug/librarian.exe"}
COLL="$ROOT/collection"
JBR=${JBR:-"/c/Program Files/Android/Android Studio/jbr/bin"}
KDIR=${KDIR:-"/c/Program Files/Android/Android Studio/plugins/Kotlin/kotlinc"}
JAVA=${JAVA:-"/c/Program Files/Android/Android Studio/jbr/bin/java.exe"}
TSC=${TSC:-"/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/node_modules/typescript/lib/tsc.js"}
# ArkTS's route reads its settings from a config file - three of the SDK's
# options have no command-line flag, above all compilerOptions.ets - so the
# toolchain's own config is declared, the way the compiler is. Unmodified:
# this fixture is one self-contained file with no ArkUI and no @ohos import,
# so nothing has to be added to it. 058 is the measurement.
SDK_TSCONFIG=${SDK_TSCONFIG:-"/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/tsconfig.json"}
MSVC="$ROOT/experiments/044-swift-interface-in-the-product/with-msvc.cmd"
GO=${GO:-go}
# Checked, because an absent compiler must not look like a route that held.
# `go` is not on this machine's PATH - it is at
# /c/Development/toolchains/go/bin - and without this line the Go arm came
# back REFUSED, which reads as a finding and is not one. 055's harness has
# had the check since it was written; this one did not.
command -v "$GO" >/dev/null \
  || { echo "go is not on PATH and GO=$GO does not exist"; exit 1; }
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-051-constants"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
rm -rf "$WORK"; mkdir -p "$WORK"

# ------------------------------------------- the generated half of the pair
gen() {
  # Separate statements, deliberately. `local a=$1 d="$a"` does NOT work:
  # `local` is a command, so bash expands every word of it BEFORE making a
  # single assignment, and $a is still unset at that moment. With `set -u`
  # that is an error on stderr and an empty path downstream - which is
  # exactly how three of these six arms came back REFUSED.
  local lang=$1
  local v=$2
  local n=$3
  local d="$WORK/$lang/$v"
  case "$lang" in
    go)
      mkdir -p "$d/mod/pkg"
      printf 'module probe\n\ngo 1.21\n' > "$d/mod/go.mod"
      printf 'package pkg\n\n// Limit is the cap.\nconst Limit = %s\n\nfunc Cap() int {\n\treturn Limit\n}\n' \
        "$n" > "$d/mod/pkg/lib.go"
      printf '%s' "$d/mod/pkg" ;;
    python)
      mkdir -p "$d/src"
      printf 'LIMIT = %s\n\n\ndef cap():\n    return LIMIT\n' "$n" > "$d/src/lib.py"
      printf '%s' "$d/src/lib.py" ;;
    kotlin)
      mkdir -p "$d/src"
      printf 'package collection\n\nobject Caps {\n    const val LIMIT = %s\n}\n\nfun cap(): Int = Caps.LIMIT\n' \
        "$n" > "$d/src/lib.kt"
      printf '%s' "$d/src/lib.kt" ;;
  esac
}

# --------------------------------------------- one member, through its route
surface_of() {
  local lang=$1 src=$2 d
  d=$(dirname "$src")
  case "$lang" in
    java)
      "$BIN" interface "$(cygpath -w "$src")" --language java --module-name Catalogue \
          --out "$(cygpath -w "$d/out")" --root "$(cygpath -w "$d")" --fresh \
          -- "$(cygpath -w "$JBR/javac.exe")" -- "$(cygpath -w "$JBR/javap.exe")" 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' ;;
    arkts)
      "$BIN" interface "$(cygpath -w "$src")" --language arkts --module-name Catalogue \
          --out "$(cygpath -w "$d/out")" --root "$(cygpath -w "$d")" --fresh \
          -- node "$(cygpath -w "$TSC")" \
             --base-config "$(cygpath -w "$SDK_TSCONFIG")" 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' ;;
    swift)
      [ -f "$MSVC" ] || return 1
      MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$MSVC")" "$(cygpath -w "$BIN")" \
          interface "$(cygpath -w "$src")" --language swift --module-name Catalogue \
          --out "$(cygpath -w "$d/out")" --root "$(cygpath -w "$d")" --fresh -- swiftc 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r' ;;
    go)
      # Go's source is the package DIRECTORY, so the module root is its
      # parent. `dirname "$src"/..` is one level too high and leaves `go doc`
      # with no main module to work in - it came back REFUSED, which is the
      # safe direction and also no answer at all.
      #
      # TWO tools after two `--`. This arm passed one, and 052 replaced
      # `go doc -all` with the compiler's export data, which needs `go list
      # -export` AND `go tool pack x`. So it has been coming back REFUSED
      # since 052 landed, and the refusal sat unread in a harness nobody
      # re-ran - the same defect 056 found in 046's Go arm, in a second
      # script. Found by re-running this table in
      # [058](../058-two-histories-and-a-wall/RESULT.md).
      local mod="$src/.."
      ( cd "$mod" && "$BIN" interface "$(cygpath -w "$src")" --language go \
          --module-name pkg --out "$(cygpath -w "$src/out")" --root "$(cygpath -w "$mod")" \
          --fresh -- "$GO" -- "$GO" tool pack 2>/dev/null ) \
        | grep -m1 '^surface' | awk '{print $2}' ;;
    python)
      "$BIN" interface "$(cygpath -w "$src")" --language python --module-name lib \
          --out "$(cygpath -w "$d/out")" --root "$(cygpath -w "$d")" --fresh \
          -- python "$(cygpath -w "$ROOT/tools/py-surface.py")" 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' ;;
    kotlin)
      "$BIN" interface "$(cygpath -w "$src")" --language kotlin --module-name collection \
          --out "$(cygpath -w "$d/out")" --root "$(cygpath -w "$d")" --fresh \
          -- "$JAVA" -cp "$(cygpath -w "$KDIR/lib/kotlin-compiler.jar")" \
             org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
             -kotlin-home "$(cygpath -w "$KDIR")" -nowarn \
             "-Xplugin=$(cygpath -w "$KDIR/lib/jvm-abi-gen.jar")" 2>/dev/null \
        | grep -m1 '^surface' | awk '{print $2}' ;;
  esac
}

# Whether the toolchain folds the value into a dependent. Part A measures this
# for Go and Java; the rest is each toolchain's documented behaviour, and the
# column says which is which.
folds() {
  case "$1" in
    java)   echo "yes - 051A" ;;
    go)     echo "yes - 051A" ;;
    kotlin) echo "yes - const val" ;;
    arkts)  echo "yes - const enum" ;;
    # Swift is NOT claimed either way. A `public static let` is expected not
    # to cross a module boundary without `@inlinable`, but this experiment
    # has not built a Swift dependent and checked, and an expectation is not
    # a measurement. The verdict column says so rather than guessing.
    swift)  echo "unmeasured" ;;
    python) echo "no - nothing compiles" ;;
  esac
}

# yes | no | unmeasured. The verdict is the PAIR of this and whether the
# surface moved, never one of them alone.
folds_flag() {
  case "$1" in
    java|go|kotlin|arkts) echo yes ;;
    python)               echo no ;;
    *)                    echo unmeasured ;;
  esac
}

echo
echo "Experiment 051B — a public constant's VALUE, through every declared route"
echo
printf "  %-8s %-14s %-14s %-9s %-22s %s\n" \
  language v5 v6 surface "the toolchain folds it" verdict
printf "  %-8s %-14s %-14s %-9s %-22s %s\n" \
  -------- -- -- ------- ---------------------- -------

for pair in "java java" "swift swift" "arkts ets" "go -" "python -" "kotlin -"; do
  set -- $pair
  lang=$1 ext=$2
  if [ "$ext" = "-" ]; then
    a=$(gen "$lang" v5-constant 1); b=$(gen "$lang" v6-constvalue 2)
  else
    d5="$WORK/$lang/v5"; d6="$WORK/$lang/v6"
    mkdir -p "$d5" "$d6"
    cp "$COLL/$lang/v5-constant.$ext"   "$d5/Catalogue.$ext"
    cp "$COLL/$lang/v6-constvalue.$ext" "$d6/Catalogue.$ext"
    a="$d5/Catalogue.$ext"; b="$d6/Catalogue.$ext"
  fi

  s5=$(surface_of "$lang" "$a") || s5=""
  s6=$(surface_of "$lang" "$b") || s6=""

  if [ -z "$s5" ] || [ -z "$s6" ]; then
    printf "  %-8s %-14s %-14s %-9s %-22s %s\n" \
      "$lang" "${s5:--}" "${s6:--}" REFUSED "$(folds "$lang")" "not measured here"
    continue
  fi

  if [ "$s5" = "$s6" ]; then verdict=held; else verdict=MOVED; fi
  case "$(folds_flag "$lang"):$verdict" in
    yes:held)        say="UNSOUND - folded and unmoved" ;;
    yes:MOVED)       say="sound" ;;
    no:held)         say="sound - nothing folds it" ;;
    no:MOVED)        say="sound, and over-reports" ;;
    unmeasured:held) say="sound ONLY if nothing folds it - unmeasured" ;;
    *)               say="sound" ;;
  esac
  printf "  %-8s %-14s %-14s %-9s %-22s %s\n" \
    "$lang" "$s5" "$s6" "$verdict" "$(folds "$lang")" "$say"
done

echo
echo "The pair differs in ONE character. Every other variant in the"
echo "Collection changes a declaration, a comment or a body - which is why"
echo "045's five could not see this class, and why Java's route carried a"
echo "missed change through 043, 045 and the ladder."
