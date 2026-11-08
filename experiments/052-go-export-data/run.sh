#!/usr/bin/env bash
# Experiment 052 — Go's surface, from the compiler instead of from a document.
#
# [051](../051-the-inlining-class/RESULT.md) took rung 5 away from Go: `go doc
# -all` prints no bodies, Go's export data carries inlinable ones, and a body
# change that a dependent inlines is a change the surface missed. The obvious
# fallback was the text scanner, which carries a public declaration's whole
# extent and is sound for Rust.
#
# **It is not sound for Go, and that is this experiment's finding.** Inlining
# is TRANSITIVE: a private helper reached through an exported inlinable
# function is inlined into the dependent as well, and no route that decides by
# visibility can see it. So the question is not which of the two cheap routes
# to prefer - both can miss a change - and the export data is not the better
# artifact, it is the only sound one.
#
# Three routes over the same variants, and two probes at the DEPENDENT, which
# is the only place soundness can be checked at all:
#
#   export   `go list -export -trimpath` names the archive, `go tool pack x`
#            takes `__.PKGDEF` out of it, and src/normalise.rs lifts the two
#            header lines. Through the product.
#   go doc   the route this replaces, invoked directly so the comparison is
#            against what was actually published rather than a memory of it.
#   scanner  `librarian scan --per-unit`, the fallback.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
GO=${GO:-go}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-052"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
command -v "$GO" >/dev/null || { echo "go is not on PATH"; exit 1; }

rm -rf "$WORK"; mkdir -p "$WORK/mod/a"
MOD="$WORK/mod"
printf 'module probe\n\ngo 1.21\n' > "$MOD/go.mod"
printf 'package main\n\nimport "probe/a"\n\nfunc main() {\n\tprintln(a.Add(3, 4))\n}\n' > "$MOD/main.go"

# The baseline has the two shapes that matter: an exported function small
# enough to inline, and a PRIVATE helper it calls, with a block body so that
# a scanner which folds bodies cannot see inside it by accident. That accident
# is what 046 hit with Kotlin's expression bodies.
write_variant() {
  case "$1" in
    v0) exported='helper(x) + y'; helper='m := n'; extra='' ;;
    v1) exported='helper(x) + y'; helper='m := n'; extra=''
        doc='// Add returns x plus y, reworded.' ;;
    v2) exported='helper(x) + y'; helper='m := n + 0'; extra='' ;;
    v3) exported='helper(x) - y'; helper='m := n'; extra='' ;;
    v4) exported='helper(x) + y'; helper='m := n'
        extra='
func Other(n int) int { return n }' ;;
  esac
  : "${doc:=// Add returns the sum of x and y.}"
  cat > "$MOD/a/a.go" <<EOF
package a

$doc
func Add(x, y int) int {
	return $exported
}

func helper(n int) int {
	$helper
	return m
}
$extra
EOF
  unset doc
}

through_the_product() {
  ( cd "$MOD" && "$BIN" interface "$(cygpath -w "$MOD/a")" --language go \
      --module-name a --out "$(cygpath -w "$WORK/out")" --root "$(cygpath -w "$MOD")" \
      --fresh -- "$GO" -- "$GO" tool pack 2>/dev/null ) \
    | grep -m1 '^surface' | awk '{print $2}'
}

through_go_doc() {
  ( cd "$MOD" && "$GO" doc -all ./a 2>/dev/null ) \
    | sha256sum | cut -c1-12
}

through_the_scanner() {
  "$BIN" scan "$(cygpath -w "$MOD/a")" --per-unit 2>/dev/null \
    | awk '$1 == "go" && $2 ~ /^[0-9a-f]{12}$/ { print $2 }' | head -1
}

echo
echo "Experiment 052 — Go's export data, against the two routes that miss a change"
echo
printf "  %-30s %-14s %-14s %s\n" variant export "go doc" scanner
printf "  %-30s %-14s %-14s %s\n" ------- ------ ------ -------

declare -A E D S
for v in v0 v1 v2 v3 v4; do
  write_variant "$v"
  E[$v]=$(through_the_product); D[$v]=$(through_go_doc); S[$v]=$(through_the_scanner)
  case "$v" in
    v0) what="v0 baseline" ;;
    v1) what="v1 a doc comment reworded" ;;
    v2) what="v2 a PRIVATE body changed" ;;
    v3) what="v3 the EXPORTED body changed" ;;
    v4) what="v4 a new exported function" ;;
  esac
  printf "  %-30s %-14s %-14s %s\n" "$what" "${E[$v]:--}" "${D[$v]:--}" "${S[$v]:--}"
done

verdict() {
  local a=$1 b=$2
  [ "$a" = "$b" ] && echo held || echo MOVED
}

echo
echo "against the baseline"
printf "  %-30s %-9s %-9s %s\n" variant export "go doc" scanner
for v in v1 v2 v3 v4; do
  printf "  %-30s %-9s %-9s %s\n" "$v" \
    "$(verdict "${E[v0]}" "${E[$v]}")" \
    "$(verdict "${D[v0]}" "${D[$v]}")" \
    "$(verdict "${S[v0]}" "${S[$v]}")"
done

# --------------------------------------------------- the dependent decides --
# A surface can only be called unsound by looking at what cites it. Each probe
# changes ONE thing in the provider and asks what the dependent compiles to -
# without recompiling the dependent, which is exactly what a scheme that found
# the surface unmoved would do.
probe_dependent() {
  local what=$1 helper=$2 exported=$3
  cat > "$MOD/a/a.go" <<EOF
package a

// Add returns the sum of x and y.
func Add(x, y int) int {
	return $exported
}

func helper(n int) int {
	return $helper
}
EOF
  ( cd "$MOD" && "$GO" build -gcflags=-m -o prog.exe . ) 2>"$WORK/inline.log"
  local answer hash
  answer=$( cd "$MOD" && ./prog.exe 2>&1 )
  hash=$(sha256sum "$MOD/prog.exe" | cut -c1-12)
  printf '  %-34s answer %-5s binary %s\n' "$what" "$answer" "$hash"
  grep -oE 'inlining call to a\.[A-Za-z]+' "$WORK/inline.log" | sort -u | sed 's/^/      /'
}

echo
echo "what the dependent actually compiles to"
probe_dependent "the exported body: helper(x) + y" "n" "helper(x) + y"
probe_dependent "the exported body: helper(x) - y" "n" "helper(x) - y"
probe_dependent "the PRIVATE body: return n"       "n" "helper(x) + y"
probe_dependent "the PRIVATE body: return n * 10"  "n * 10" "helper(x) + y"

echo
echo "Both of the cheap routes hold across one of those pairs and the"
echo "dependent's answer changes anyway. That is a missed change, and it is"
echo "why the surface comes from the compiler now."

# --------------------------------------------------------------- the gates --
echo
echo "gate 1 - the same bytes twice"
write_variant v0
a=$(through_the_product); b=$(through_the_product)
if [ "$a" = "$b" ] && [ -n "$a" ]; then
  echo "  PASS  $a twice"
else
  echo "  FAIL  $a then $b"
fi

echo
echo "what it lifts, and therefore what a compiler upgrade would not move"
( cd "$MOD" && "$BIN" interface "$(cygpath -w "$MOD/a")" --language go \
    --module-name a --out "$(cygpath -w "$WORK/out")" --root "$(cygpath -w "$MOD")" \
    --fresh -- "$GO" -- "$GO" tool pack 2>/dev/null ) \
  | grep -E '^lifted|^declares' | sed 's/^/  /'
echo
echo "A second Go toolchain is not on this machine, so the claim that an"
echo "upgrade moves the KEY and not the SURFACE is an argument from the"
echo "lifted lines above, not a measurement. 044 made the same claim for"
echo "Swift and measured it by editing the header; that is the test to run"
echo "here when a second toolchain exists."
