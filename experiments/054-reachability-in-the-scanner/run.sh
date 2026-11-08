#!/usr/bin/env bash
# Experiment 054 — the scanner stops deciding by visibility.
#
# [053](../053-rust-and-visibility/RESULT.md) measured Rust's scanner missing a
# change: a private helper reached from a public generic and a public
# `#[inline]` function went from `n * 1` to `n * 10`, the dependent's answers
# went from `4 5` to `31 41`, and the surface held. It also measured why Go's
# fix does not transfer — `.rmeta` moves when a comment is reworded, so it is
# an identity and there is nothing to lift.
#
# So the fix is ours: a private declaration's body belongs to the published
# surface when it is REACHABLE from a published declaration whose own body
# travels — a generic or `#[inline]` function, whose body is monomorphised in
# the caller's crate or carried in the metadata.
#
# Four cases, and the PAIR of them is the claim. Two must move and two must
# hold: a rule that moves on everything is sound and worthless, and folding
# every private body into the surface would pass the soundness half while
# failing this experiment.
#
# The fixture is ONE file, which is where the hole actually is — part B below
# measures why it cannot be anywhere else.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-054"}
# A real crate to count against. Read, never written.
REAL=${REAL:-/c/Development/repos/CircleAI/rust}

[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }

rm -rf "$WORK"; mkdir -p "$WORK/crate/src"

# `helper` is reached from a public generic AND a public #[inline] fn, so a
# dependent compiles against its body. `unexposed` is reached only from
# `plain`, which is neither, so nothing a dependent sees depends on it. Both
# are private, and that is the point: visibility cannot tell them apart.
layout() {
  local mult=$1 addend=$2 comment=$3 public_body=$4
  cat > "$WORK/crate/src/lib.rs" <<EOF
$comment

fn helper(n: i32) -> i32 {
    n * $mult
}

fn unexposed(n: i32) -> i32 {
    n + $addend
}

pub fn plain(n: i32) -> i32 {
    unexposed(n) + $public_body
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

unit_surface() {
  "$BIN" scan "$(cygpath -w "$WORK/crate")" --per-unit 2>/dev/null \
    | awk '$1 == "rust" && $2 ~ /^[0-9a-f]{12}$/ { print $2 }' | head -1
}

echo
echo "Experiment 054A — a private body is in the surface when a dependent compiles against it"
echo
printf '  %-44s %-14s %s\n' variant surface verdict
printf '  %-44s %-14s %s\n' ------- ------- -------

layout 1 0 "// A note." 1
BASE=$(unit_surface)
printf '  %-44s %-14s\n' "v0 baseline" "$BASE"

FAILURES=0
check() {
  local what=$1 want=$2 got moved mark
  got=$(unit_surface)
  moved=held
  [ "$got" != "$BASE" ] && moved=MOVED
  mark=ok
  [ "$moved" != "$want" ] && { mark=FAILED; FAILURES=$((FAILURES + 1)); }
  printf '  %-44s %-14s %s (must %s)\n' "$what" "$got" "$mark" "$want"
}

layout 1 0 "// A note, reworded." 1 ; check "v1 a comment reworded" held
layout 1 7 "// A note." 1           ; check "v2 a private body NOTHING exposes" held
layout 10 0 "// A note." 1          ; check "v3 a private body a GENERIC reaches" MOVED
layout 1 0 "// A note." 2           ; check "v4 a published body" MOVED

echo
if [ "$FAILURES" -eq 0 ]; then
  echo "  4 of 4 as stated. v3 is 053's missed change, now caught; v2 is the"
  echo "  precision that folding every private body in would have thrown away."
else
  echo "  $FAILURES of 4 disagreed with what was stated beforehand."
fi

# ----------------------------------------------------------------- part B --
# Why the fixture is one file. A helper in ANOTHER module of the crate has to
# be reachable by name, which in Rust means at least `pub(crate)` - and the
# scanner's rule for Rust is "published if it carries `pub`", so it already
# counts those. The cross-file case was never missed; it was OVER-reported.
echo
echo "Experiment 054B — why the hole can only be inside one file"
echo
mkdir -p "$WORK/pubcrate/src"
cat > "$WORK/pubcrate/src/lib.rs" <<'EOF'
pub(crate) fn only_inside(n: i32) -> i32 {
    n + 1
}

pub fn out(n: i32) -> i32 {
    only_inside(n)
}
EOF
"$BIN" surface "$(cygpath -w "$WORK/pubcrate/src/lib.rs")" 2>/dev/null \
  | sed -n '/published  name/,$p' | sed 's/^/  /'
echo
echo '  pub(crate) reads as published, so a cross-module helper is already in'
echo "  the surface - safe, and imprecise: no dependent can name it, so a"
echo "  crate's surface moves on an edit nothing outside it can see. That is"
echo "  a separate imprecision from the one this experiment fixes, and it is"
echo "  why a cross-file fixture could not have tested the walk at all."

echo
echo "how far the rule reaches in a real crate"
if [ -d "$REAL" ]; then
  "$BIN" scan "$(cygpath -w "$REAL")" 2>/dev/null \
    | grep -E "private declarations are reachable" | sed 's/^/  /' \
    || echo "  none reported"
else
  echo "  $REAL is not on this machine - skipped"
fi
echo
echo "  A head-only test reported ZERO there and looked like a working rule."
echo "  29 of that crate's 30 public generic functions are indented inside an"
echo "  impl block, and a Rust row is a top-level item - so the row IS the"
echo "  impl, whose head says nothing about the generics inside it. The test"
echo "  reads the whole extent for that reason, which over-approximates: one"
echo "  generic method makes its impl expose everything it mentions."
