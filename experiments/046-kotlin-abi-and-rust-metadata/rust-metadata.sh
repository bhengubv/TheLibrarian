#!/usr/bin/env bash
# Is `rustc --emit=metadata` a sound surface for Rust?
#
# The same four questions the Kotlin ABI generator answered. The fourth is
# again the one that decides it: Rust monomorphises generics and inlines
# across crates, so a GENERIC or #[inline] function's body is part of its
# contract. A surface that dropped it would miss a change.
#
# Control discipline from experiment 043: rustc writes the source path and the
# output name into what it produces, so every run here uses the SAME source
# path and the SAME output name. Only the bytes of the source differ. A
# control that fails because the control is wrong says nothing.
set -u
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-046"}
SP="$WORK/rust-metadata"
rm -rf "$SP"; mkdir -p "$SP/src" "$SP/out" "$SP/keep"

meta() {  # meta <case> <source-file>   -> digest of the .rmeta
  local case=$1 src=$2
  cp "$src" "$SP/src/lib.rs"
  rm -f "$SP/out/libfixture.rmeta"
  rustc --crate-name fixture --crate-type=lib --edition 2021 \
      --emit=metadata --out-dir "$SP/out" "$SP/src/lib.rs" >"$SP/$case.log" 2>&1
  if [ $? -ne 0 ]; then
    echo "COMPILE FAILED"
    grep -m2 -i "error" "$SP/$case.log"
    return 1
  fi
  local f
  f=$(find "$SP/out" -name "*.rmeta" | head -1)
  if [ -z "$f" ]; then echo "NO RMETA"; return 1; fi
  cp "$f" "$SP/keep/$case.rmeta"
  sha256sum "$f" | awk '{print substr($1,1,12)}'
}

# ---------------------------------------------------------------- fixtures --
cat > "$SP/v0.rs" <<'EOF'
pub fn add(a: i32, b: i32) -> i32 {
    helper(a) + b
}

fn helper(a: i32) -> i32 {
    a
}

#[inline]
pub fn twice(a: i32) -> i32 {
    a + a
}

pub fn largest<T: PartialOrd + Copy>(xs: &[T]) -> T {
    let mut best = xs[0];
    for x in xs {
        if *x > best {
            best = *x;
        }
    }
    best
}
EOF

# A private body rewritten. Nothing a dependent can see or inline.
sed 's/^    a$/    a + 0/' "$SP/v0.rs" > "$SP/v1-private-body.rs"

# A public signature. A dependent must rebuild.
sed 's/pub fn add(a: i32, b: i32)/pub fn add(a: i32, b: i32, c: i32)/; s/    helper(a) + b/    helper(a) + b + c/' \
    "$SP/v0.rs" > "$SP/v2-public.rs"

# An #[inline] body. Same signature. Callers inline it, so they CAN see it.
sed 's/    a + a/    a * 2/' "$SP/v0.rs" > "$SP/v3-inline-body.rs"

# A generic body. Same signature. Monomorphised in the CALLER's crate, so this
# is the one a signature-only surface is most likely to get wrong.
sed 's/        if \*x > best {/        if *x >= best {/' "$SP/v0.rs" > "$SP/v4-generic-body.rs"

echo
echo "Rust, through rustc --emit=metadata"
echo
b1=$(meta run1 "$SP/v0.rs")
b2=$(meta run2 "$SP/v0.rs")
printf "  %-28s %s\n" "same bytes, twice" "$b1 / $b2"
if [ "$b1" = "$b2" ]; then
  echo "  determinism                 PASS"
else
  echo "  determinism                 FAIL"
  cmp -l "$SP/keep/run1.rmeta" "$SP/keep/run2.rmeta" | wc -l | sed 's/^/    bytes differing: /'
  cmp -l "$SP/keep/run1.rmeta" "$SP/keep/run2.rmeta" | head -1 | sed 's/^/    first at: /'
fi
echo
printf "  %-28s %-14s %s\n" variant surface verdict
for name in v1-private-body v2-public v3-inline-body v4-generic-body; do
  d=$(meta "$name" "$SP/$name.rs")
  if [ "$d" = "$b1" ]; then v="same"; else v="CHANGED"; fi
  printf "  %-28s %-14s %s\n" "$name" "$d" "$v"
done
echo
echo "wanted: private body same; public, inline body and generic body CHANGED"
echo
echo "sizes, for the body question:"
ls -l "$SP/keep" | awk 'NR>1 {printf "  %-22s %s bytes\n", $NF, $5}'
