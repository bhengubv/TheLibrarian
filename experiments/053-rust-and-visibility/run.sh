#!/usr/bin/env bash
# Experiment 053 — Rust has Go's defect, and cannot have Go's fix.
#
# [052](../052-go-export-data/RESULT.md) found that a published surface cannot
# be computed from VISIBILITY in Go, because inlining is transitive: a private
# helper reached through an exported inlinable function is inlined into the
# dependent too. It named Rust as the language where the same question points,
# since 048's recorded plan for Rust's rung 5 — drop public bodies except
# generics and `#[inline]` — is still a visibility rule.
#
# Two measurements, and they disagree about what to do next:
#
#   A. the DEPENDENT. A private body reached through a public generic and a
#      public `#[inline]` function. If the dependent moves while the scanner
#      holds, Rust has Go's defect and the recorded plan is wrong.
#   B. the ARTIFACT. Go's fix was to key the compiler's own export data, whose
#      two provenance lines lift cleanly. Rust's equivalent is `.rmeta`, which
#      046 rejected for carrying the crate hash. Go's rejection reason turned
#      out to be liftable provenance, so this asks whether Rust's is too.
#
# Writes only under WORK. Nothing in the product changes.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-053"}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }
command -v cargo >/dev/null || { echo "cargo is not on PATH"; exit 1; }

rm -rf "$WORK"; mkdir -p "$WORK/a/src" "$WORK/b/src" "$WORK/meta"
cat > "$WORK/Cargo.toml" <<'EOF'
[workspace]
members = ["a", "b"]
resolver = "2"
EOF
printf '[package]\nname = "a"\nversion = "0.1.0"\nedition = "2021"\n' > "$WORK/a/Cargo.toml"
printf '[package]\nname = "b"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\na = { path = "../a" }\n' \
  > "$WORK/b/Cargo.toml"
cat > "$WORK/b/src/main.rs" <<'EOF'
fn main() {
    println!("{} {}", a::apply(3), a::generic(4i32));
}
EOF

# $1 the exposed private body's multiplier, $2 the UNEXPOSED private body's
# addend, $3 the leading comment. Exactly one of the three moves per variant.
variant() {
  cat > "$WORK/a/src/lib.rs" <<EOF
$3

// Reached from a public #[inline] fn AND a public generic, so a dependent
// compiles against this body whether or not it can name the function.
fn helper(n: i32) -> i32 {
    n * $1
}

// Reached only from \`plain\`, which is neither generic nor #[inline], so
// nothing a dependent can see depends on it.
fn unexposed(n: i32) -> i32 {
    n + $2
}

pub fn plain(n: i32) -> i32 {
    helper(n) + unexposed(n)
}

#[inline]
pub fn apply(n: i32) -> i32 {
    helper(n) + 1
}

pub fn generic<T: Into<i32>>(n: T) -> i32 {
    helper(n.into()) + 1
}
EOF
}

scanner() {
  "$BIN" scan "$(cygpath -w "$WORK/a")" --per-unit 2>/dev/null \
    | awk '$1 == "rust" && $2 ~ /^[0-9a-f]{12}$/ { print $2 }' | head -1
}

rmeta() {
  rm -rf "$WORK/meta"; mkdir -p "$WORK/meta"
  rustc --edition 2021 --crate-type lib --crate-name a \
        -o "$WORK/meta/liba.rmeta" --emit=metadata -C debuginfo=0 \
        "$WORK/a/src/lib.rs" 2>/dev/null
  [ -f "$WORK/meta/liba.rmeta" ] || { echo REFUSED; return; }
  sha256sum "$WORK/meta/liba.rmeta" | cut -c1-12
}

echo
echo "Experiment 053A — what the dependent compiles against"
echo
for k in 1 10; do
  variant "$k" 0 "// A comment."
  ( cd "$WORK" && cargo build -q -p b 2>&1 | grep -E '^error' | head -2 )
  printf '  the private body is n*%-4s answer %-8s b binary %s   scanner %s\n' \
    "$k" "$( cd "$WORK" && ./target/debug/b.exe 2>&1 )" \
    "$(sha256sum "$WORK/target/debug/b.exe" | cut -c1-12)" "$(scanner)"
done
echo
echo "  The scanner decides by visibility, so it cannot see a private body."
echo "  The dependent compiles against it anyway, through a public generic"
echo "  and a public #[inline] fn. Same defect as Go's, same reason."

echo
echo "Experiment 053B — is .rmeta a surface or an identity?"
echo
printf '  %-46s %s\n' variant rmeta
variant 1  0 "// A comment."           ; printf '  %-46s %s\n' "v0 baseline" "$(rmeta)"
variant 1  0 "// A comment, reworded." ; printf '  %-46s %s\n' "v1 a COMMENT reworded" "$(rmeta)"
variant 1  7 "// A comment."           ; printf '  %-46s %s\n' "v2 a private body NOT exposed" "$(rmeta)"
variant 10 0 "// A comment."           ; printf '  %-46s %s\n' "v3 a private body exposed" "$(rmeta)"
echo
echo "  A reworded comment moves it. That is an identity, not a surface, and"
echo "  046 was right to reject it. Go's rejection reason - a build id and an"
echo "  object header - lifted out in two lines. Rust's is the crate hash,"
echo "  inside an unstable binary format, so there is nothing to lift."
echo
echo "What this leaves"
echo "  The fix has to be in OUR scanner, and it is not a visibility rule:"
echo "  a private item's body belongs to the surface when it is REACHABLE"
echo "  from any public generic or #[inline] item. Conservatively - every"
echo "  private body, when the crate has any such item - that is sound and"
echo "  coarse. A call-graph walk is the same answer, narrower."
