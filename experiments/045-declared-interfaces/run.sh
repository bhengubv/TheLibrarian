#!/usr/bin/env bash
# Experiment 045 — the declared-interface route, for every language that has
# one, against the scanner it is supposed to beat.
#
# [044](../044-swift-interface-in-the-product/RESULT.md) put Swift's
# `.swiftinterface` into the product and measured it on five Collection
# variants. This generalises the route — one `Route` per language rather than
# one module per language, which is 024's rule — adds ArkTS through its `.d.ts`,
# and puts the SCANNER's answer in the same table.
#
# That last column is the point. Rung 5 says "a route better than the scanner",
# and better is a claim that has to be measured: both are safe, and the
# question is which over-reports less.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
MSVC="$ROOT/experiments/044-swift-interface-in-the-product/with-msvc.cmd"
# node and the compiler's own entry point, not the `.bin` shim. That shim is a
# shell script, so a process cannot exec it — "%1 is not a valid Win32
# application (os error 193)" is what five ArkTS refusals looked like, and it
# was the harness rather than the route.
TSC_JS="/c/Development/toolchains/typescript/node_modules/typescript/lib/tsc.js"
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
  local lang=$1 v=$2 ext=$3 kext=$4
  local d="$WORK/$lang/$v"
  rm -rf "$d"; mkdir -p "$d/src"
  # Two copies when the compiler will not read the language's own extension.
  # `tsc` refuses `.ets` outright — TS6054, unsupported extension — which is a
  # small fact about the stand-in rather than about ArkTS: the scanner reads
  # the `.ets` the Collection holds, and the compiler is handed a `.ts`.
  cp "$ROOT/collection/$lang/$v.$ext" "$d/src/Catalogue.$ext"
  [ "$kext" != "$ext" ] && cp "$ROOT/collection/$lang/$v.$ext" "$d/src/Catalogue.$kext"

  # --fresh: this is a stability check, so it has to ask the compiler every
  # time rather than answer from the fingerprint recorded for a sibling.
  #
  # MSYS_NO_PATHCONV, because Git Bash rewrites `/c` into `C:\` and cmd then
  # prints its banner and exits without running anything — which arrived as
  # five refusals in 044 and looked like a finding about Swift.
  if [ "$lang" = swift ]; then
    MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$MSVC")" "$(cygpath -w "$BIN")" \
        interface "$(cygpath -w "$d/src/Catalogue.$kext")" \
        --language swift --module-name Demo --out "$(cygpath -w "$d/out")" \
        --root "$(cygpath -w "$d/src")" --catalogue "$(cygpath -w "$CAT")" \
        --fresh -- swiftc >"$d/log" 2>&1
  elif [ "$lang" = java ]; then
    # Two stages, two declared tools: javac writes class files, which hold
    # the bodies, and javap -public prints the signatures and nothing else.
    "$BIN" interface "$d/src/Catalogue.$kext" \
        --language java --module-name Demo --out "$d/out" \
        --root "$d/src" --catalogue "$CAT" --fresh \
        -- "$JBR/javac.exe" -- "$JBR/javap.exe" >"$d/log" 2>&1
  else
    "$BIN" interface "$d/src/Catalogue.$kext" \
        --language arkts --module-name Demo --out "$d/out" \
        --root "$d/src" --catalogue "$CAT" --fresh -- node "$TSC_JS" >"$d/log" 2>&1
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

for pair in "swift swift swift" "arkts ets ts" "java java java"; do
  set -- $pair
  lang=$1; ext=$2; kext=$3
  echo "$lang"
  printf "  %-14s %-14s %-9s %-14s %s\n" variant interface verdict scanner verdict
  printf "  %-14s %-14s %-9s %-14s %s\n" ------- --------- ------- ------- -------
  ibase=""; sbase=""
  for v in $VARIANTS; do
    idig=$(declared "$lang" "$v" "$ext" "$kext")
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
for pair in "swift swift swift" "arkts ets ts" "java java java"; do
  set -- $pair
  lang=$1; ext=$2; kext=$3
  d="$WORK/$lang/v0-baseline"
  if [ "$lang" = swift ]; then
    out=$(MSYS_NO_PATHCONV=1 cmd.exe /c "$(cygpath -w "$MSVC")" "$(cygpath -w "$BIN")" \
        interface "$(cygpath -w "$d/src/Catalogue.$kext")" --language swift \
        --module-name Demo --out "$(cygpath -w "$d/out")" \
        --root "$(cygpath -w "$d/src")" --catalogue "$(cygpath -w "$CAT")" \
        -- swiftc 2>&1)
  elif [ "$lang" = java ]; then
    out=$("$BIN" interface "$d/src/Catalogue.$kext" --language java \
        --module-name Demo --out "$d/out" --root "$d/src" --catalogue "$CAT" \
        -- "$JBR/javac.exe" -- "$JBR/javap.exe" 2>&1)
  else
    out=$("$BIN" interface "$d/src/Catalogue.$kext" --language arkts \
        --module-name Demo --out "$d/out" --root "$d/src" --catalogue "$CAT" \
        -- node "$TSC_JS" 2>&1)
  fi
  printf "  %-8s %s\n" "$lang" "$(echo "$out" | grep -m1 '^verdict' | tr -d '\r' | awk '{$1=""; print substr($0,2)}')"
done

echo
echo "lifted out of the artifacts before hashing:"
grep -h '^lifted' "$WORK"/*/v0-baseline/log 2>/dev/null | tr -d '\r' | sort -u | sed 's/^/  /'
