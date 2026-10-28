#!/usr/bin/env bash
#
# Experiment 005 - the determinism gate, for Swift.
#
# Experiment 001 passed this gate for C#. Swift was never tested, and the
# Swift-first decision was made on the strength of its module interface being
# stable under irrelevant change - which is a different property. If the same
# input does not produce the same output, identity has nothing to key on and
# the stability result means nothing.
#
# Runs in WSL against the Linux toolchain, so no MSVC environment is needed.
#
set -euo pipefail

export PATH=/usr/local/swift/usr/bin:$PATH
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
COLLECTION="$ROOT/collection/swift"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
cd "$WORK"

emit() {
  rm -f Demo.swiftinterface Demo.swiftmodule
  swiftc -emit-module -emit-module-interface -enable-library-evolution \
         -language-mode 5 -module-name Demo Demo.swift -o Demo.swiftmodule 2>/dev/null
}

iface() { sha256sum Demo.swiftinterface | cut -c1-16; }
modul() { sha256sum Demo.swiftmodule   | cut -c1-16; }

echo "toolchain: $(swift --version 2>&1 | head -1)"
echo

echo "=== Gate: determinism ==="
cp "$COLLECTION/v0-baseline.swift" Demo.swift
emit; A_I="$(iface)"; A_M="$(modul)"
emit; B_I="$(iface)"; B_M="$(modul)"
printf '  run 1   interface=%s  module=%s\n' "$A_I" "$A_M"
printf '  run 2   interface=%s  module=%s\n' "$B_I" "$B_M"

if [ "$A_I" = "$B_I" ]; then IFACE_GATE=PASS; else IFACE_GATE=FAIL; fi
if [ "$A_M" = "$B_M" ]; then MOD_GATE=PASS; else MOD_GATE=FAIL; fi
echo "  interface determinism: $IFACE_GATE"
echo "  module determinism:    $MOD_GATE"
echo

BASE="$A_I"

echo "=== Change patterns ==="
printf '  %-18s %-16s %s\n' "CHANGE" "INTERFACE" "PROPAGATES?"
for f in "$COLLECTION"/v*.swift; do
  name="$(basename "$f" .swift)"
  [ "$name" = "v0-baseline" ] && continue
  cp "$f" Demo.swift
  emit
  h="$(iface)"
  if [ "$h" = "$BASE" ]; then verdict="no"; else verdict="YES"; fi
  printf '  %-18s %-16s %s\n' "$name" "$h" "$verdict"
done

echo
echo "interface determinism: $IFACE_GATE"
echo "module determinism:    $MOD_GATE"
[ "$IFACE_GATE" = "PASS" ] || exit 1
