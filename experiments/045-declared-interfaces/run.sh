#!/usr/bin/env bash
# Experiment 045 — the declared-interface route, for every language that has
# one, against the scanner it is supposed to beat.
#
# [044](../044-swift-interface-in-the-product/RESULT.md) put Swift's
# `.swiftinterface` into the product and measured it on five Collection
# variants. This generalises the route — one `Route` per language rather than
# one module per language, which is 024's rule — adds ArkTS through its
# `.d.ets`, and puts the SCANNER's answer in the same table.
#
# That last column is the point. Rung 5 says "a route better than the scanner",
# and better is a claim that has to be measured: both are safe, and the
# question is which over-reports less.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
# Overridable: a replay holds the binary open for hours, and a second arm
# cannot be built over it. `cargo build --target-dir <elsewhere>` and point
# BIN there.
BIN=${BIN:-"$ROOT/target/debug/librarian.exe"}
MSVC="$ROOT/experiments/044-swift-interface-in-the-product/with-msvc.cmd"
# ArkTS's own compiler, out of the OpenHarmony SDK (5.1.0.107, API 18): a
# patched TypeScript 4.9.5 that reads `.ets` and emits `.d.ets`. Stock tsc
# refuses the extension with TS6054, which is why this harness used to copy
# every variant twice.
#
# node and the compiler's own entry point, not a `.bin` shim. A shim is a shell
# script, so a process cannot exec it — "%1 is not a valid Win32 application
# (os error 193)" is what five ArkTS refusals looked like once, and it was the
# harness rather than the route.
ETSC="/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/node_modules/typescript/lib/tsc.js"
# ArkTS's route reads its settings from a config file - three of the SDK's
# options have no command-line flag, above all compilerOptions.ets - so the
# toolchain's own config is declared, the way the compiler is. Unmodified:
# this fixture is one self-contained file with no ArkUI and no @ohos import,
# so nothing has to be added to it. 058 is the measurement.
SDK_TSCONFIG=${SDK_TSCONFIG:-"/c/Development/toolchains/arkts/sdk/ets/build-tools/ets-loader/tsconfig.json"}
# The JDK is not on PATH - it is inside Android Studio. Declared by path,
# like every other toolchain here.
JBR="/c/Program Files/Android/Android Studio/jbr/bin"
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-045"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }

# BENCHMARKING.md's run lock, before the clear.
mkdir -p "$WORK"
LOCK="$WORK/.lock"
if ! (set -o noclobber; echo "$$" > "$LOCK") 2>/dev/null; then
  echo "another run holds $LOCK. Set WORK to run two at once."
  exit 1
fi
trap 'rm -f "$LOCK"' EXIT

CAT="$WORK/catalogue"
rm -rf "$CAT"

VARIANTS="v0-baseline v1-comment v2-body v3-private v4-newpublic"

# One variant, one language, through the declared-interface route.
declared() {
  local lang=$1 v=$2 ext=$3
  local d="$WORK/$lang/$v"
  rm -rf "$d"; mkdir -p "$d/src"
  # One copy, in the language's own extension. This used to be two, because
  # stock tsc refuses `.ets`; the SDK's compiler does not, so the scanner and
  # the compiler now read the same file.
  cp "$ROOT/collection/$lang/$v.$ext" "$d/src/Catalogue.$ext"

  # --fresh: this is a stability check, so it has to ask the compiler every
  # time rather than answer from the fingerprint recorded for a sibling.
  #
  # MSYS_NO_PATHCONV, because Git Bash rewrites `/c` into `C:\` and cmd then
  # prints its banner and exits without running anything — which arrived as
  # five refusals in 044 and looked like a finding about Swift.
  if [ "$lang" = swift ]; then
    MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$MSVC")" "$(cygpath -w "$BIN")" \
        interface "$(cygpath -w "$d/src/Catalogue.$ext")" \
        --language swift --module-name Demo --out "$(cygpath -w "$d/out")" \
        --root "$(cygpath -w "$d/src")" --catalogue "$(cygpath -w "$CAT")" \
        --fresh -- swiftc >"$d/log" 2>&1
  elif [ "$lang" = java ]; then
    # Two stages, two declared tools: javac writes class files, which hold
    # the bodies, and javap -public prints the signatures and nothing else.
    "$BIN" interface "$d/src/Catalogue.$ext" \
        --language java --module-name Demo --out "$d/out" \
        --root "$d/src" --catalogue "$CAT" --fresh \
        -- "$JBR/javac.exe" -- "$JBR/javap.exe" >"$d/log" 2>&1
  else
    "$BIN" interface "$d/src/Catalogue.$ext" \
        --language arkts --module-name Demo --out "$d/out" \
        --root "$d/src" --catalogue "$CAT" --fresh \
        -- node "$ETSC" --base-config "$SDK_TSCONFIG" >"$d/log" 2>&1
  fi
  if [ $? -ne 0 ]; then
    grep -m1 -i error "$d/log" | tr -d '\r' | cut -c1-60 | sed 's/^/REFUSED: /'
    return
  fi
  grep -m1 '^surface' "$d/log" | awk '{print $2}' | tr -d '\r'
}

# The same variant through the text scanner, for the comparison.
scanned() {
  local lang=$1 v=$2 ext=$3
  "$BIN" surface "$WORK/$lang/$v/src/Catalogue.$ext" 2>/dev/null \
    | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r'
}

verdict() {
  local base=$1 now=$2
  if [ -z "$now" ]; then echo "-"
  elif [ "$now" = "$base" ]; then echo same
  else echo CHANGED
  fi
}

echo
echo "Experiment 045 — the declared interface, against the scanner"
echo

for pair in "swift swift" "arkts ets" "java java"; do
  set -- $pair
  lang=$1; ext=$2
  echo "$lang"
  printf "  %-14s %-14s %-9s %-14s %s\n" variant interface verdict scanner verdict
  printf "  %-14s %-14s %-9s %-14s %s\n" ------- --------- ------- ------- -------
  ibase=""; sbase=""
  for v in $VARIANTS; do
    idig=$(declared "$lang" "$v" "$ext")
    case "$idig" in
      REFUSED*) printf "  %-14s %s\n" "$v" "$idig"; continue ;;
    esac
    sdig=$(scanned "$lang" "$v" "$ext")
    [ -z "$ibase" ] && ibase="$idig"
    [ -z "$sbase" ] && sbase="$sdig"
    printf "  %-14s %-14s %-9s %-14s %s\n" \
      "$v" "$idig" "$(verdict "$ibase" "$idig")" \
      "${sdig:--}" "$(verdict "$sbase" "$sdig")"
  done
  echo
done

# ---------------------------------------------------- the cheap question -----
echo "asking twice about an unchanged unit:"
for pair in "swift swift" "arkts ets" "java java"; do
  set -- $pair
  lang=$1; ext=$2
  d="$WORK/$lang/v0-baseline"
  if [ "$lang" = swift ]; then
    out=$(MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$MSVC")" "$(cygpath -w "$BIN")" \
        interface "$(cygpath -w "$d/src/Catalogue.$ext")" --language swift \
        --module-name Demo --out "$(cygpath -w "$d/out")" \
        --root "$(cygpath -w "$d/src")" --catalogue "$(cygpath -w "$CAT")" \
        -- swiftc 2>&1)
  elif [ "$lang" = java ]; then
    out=$("$BIN" interface "$d/src/Catalogue.$ext" --language java \
        --module-name Demo --out "$d/out" --root "$d/src" --catalogue "$CAT" \
        -- "$JBR/javac.exe" -- "$JBR/javap.exe" 2>&1)
  else
    out=$("$BIN" interface "$d/src/Catalogue.$ext" --language arkts \
        --module-name Demo --out "$d/out" --root "$d/src" --catalogue "$CAT" \
        -- node "$ETSC" --base-config "$SDK_TSCONFIG" 2>&1)
  fi
  printf "  %-8s %s\n" "$lang" "$(echo "$out" | grep -m1 '^verdict' | tr -d '\r' | awk '{$1=""; print substr($0,2)}')"
done

echo
echo "lifted out of the artifacts before hashing:"
grep -h '^lifted' "$WORK"/*/v0-baseline/log 2>/dev/null | tr -d '\r' | sort -u | sed 's/^/  /'
