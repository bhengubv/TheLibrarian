#!/usr/bin/env bash
#
# Experiment 001 - is an interface artifact stable under an irrelevant change?
#
# The claim under test: a change confined to what dependents cannot see should
# leave the interface artifact byte-identical, and therefore stop there.
#
# Gate first. If the same input does not produce the same output, identity has
# nothing to key on and the rest of the experiment is meaningless.
#
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
LIB="$ROOT/collection/csharp/Library"
VARIANTS="$ROOT/collection/csharp/variants"
API="$LIB/Api.cs"
RESULT="$HERE/RESULT.md"

PRISTINE="$(mktemp)"
cp "$API" "$PRISTINE"
restore() { cp "$PRISTINE" "$API"; rm -f "$PRISTINE"; }
trap restore EXIT

build() {
  rm -rf "$LIB/obj" "$LIB/bin"
  dotnet build "$LIB/Library.csproj" -c Release --nologo -v quiet >/dev/null
}

ref_hash() {
  local f
  f="$(find "$LIB/obj" -path '*/ref/Library.dll' | head -1)"
  [ -n "$f" ] || { echo "NO-REF-ASSEMBLY"; return; }
  sha256sum "$f" | cut -c1-16
}

impl_hash() {
  sha256sum "$LIB/bin/Release/net10.0/Library.dll" | cut -c1-16
}

echo "=== Gate: determinism ==="
build; A_REF="$(ref_hash)"; A_IMPL="$(impl_hash)"
build; B_REF="$(ref_hash)"; B_IMPL="$(impl_hash)"
echo "  run 1   ref=$A_REF  impl=$A_IMPL"
echo "  run 2   ref=$B_REF  impl=$B_IMPL"
if [ "$A_REF" = "$B_REF" ] && [ "$A_IMPL" = "$B_IMPL" ]; then
  GATE="PASS"
else
  GATE="FAIL"
fi
echo "  determinism: $GATE"
echo

if [ "$GATE" = "FAIL" ]; then
  echo "Gate failed. Identity has nothing to key on. Stopping."
  exit 1
fi

BASE_REF="$A_REF"
BASE_IMPL="$A_IMPL"

{
  echo "# Experiment 001 - interface stability"
  echo
  echo "Toolchain: \`$(dotnet --version)\`  |  Target: net10.0  |  Configuration: Release"
  echo
  echo "Determinism gate: **$GATE** (two clean builds of the unchanged baseline)"
  echo
  echo "| Change | Interface | Implementation | Dependent must rebuild |"
  echo "| --- | --- | --- | --- |"
} > "$RESULT"

echo "=== Change patterns ==="
printf '%-18s %-10s %-10s %s\n' "CHANGE" "INTERFACE" "IMPL" "REBUILD?"

for f in "$VARIANTS"/*.cs; do
  name="$(basename "$f" .cs)"
  [ "$name" = "00-baseline" ] && continue

  cp "$f" "$API"
  build
  r="$(ref_hash)"; i="$(impl_hash)"

  if [ "$r" = "$BASE_REF" ]; then r_state="same"; rebuild="no"; else r_state="CHANGED"; rebuild="YES"; fi
  if [ "$i" = "$BASE_IMPL" ]; then i_state="same"; else i_state="CHANGED"; fi

  printf '%-18s %-10s %-10s %s\n' "$name" "$r_state" "$i_state" "$rebuild"
  echo "| $name | $r_state | $i_state | $rebuild |" >> "$RESULT"
done

echo
echo "Baseline interface hash: $BASE_REF"
echo "Written: $RESULT"
