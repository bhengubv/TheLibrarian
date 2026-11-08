# 053 — Rust has Go's defect, and cannot have Go's fix

> **Two answers, and they point in different directions.** Rust's scanner is
> unsound for exactly the reason Go's was — a private body reached through a
> public generic or `#[inline]` function is compiled into the dependent, and
> no visibility rule can see it. But Rust cannot be fixed the way Go was:
> [052](../052-go-export-data/RESULT.md) keyed Go's own export data because
> its provenance lifted out in two lines, and Rust's `.rmeta` **moves when a
> comment is reworded**. It is an identity, not a surface, and what makes it
> one is the crate hash inside an unstable binary format, with nothing to
> lift. So the fix has to be a reachability rule in our own scanner, and
> **048's recorded plan was wrong**.

## A: the dependent

```
  the private body is n*1    answer 4 5      b binary 370b6f17ee3d   scanner d192badc9690
  the private body is n*10   answer 31 41    b binary c886ed38f0f6   scanner d192badc9690
```

Crate `a` has a private `helper`, reached two ways a dependent can see:

```rust
#[inline]
pub fn apply(n: i32) -> i32 { helper(n) + 1 }

pub fn generic<T: Into<i32>>(n: T) -> i32 { helper(n.into()) + 1 }
```

`#[inline]` puts a body in the metadata; a generic is monomorphised in the
caller's crate. Either way `helper`'s body crosses the boundary. The
dependent's answers moved, its binary moved, and the scanner held.

**048's plan for Rust's rung 5 would not have fixed this.** It is recorded as
"drop public bodies except where a caller monomorphises or inlines them —
generics, `#[inline]`", and that is still a rule about which *public* bodies
to keep. The exposure here is **transitive through** those functions rather
than inside them: `helper` is private, is named in neither signature, and
would be dropped by any version of that rule.

## B: is `.rmeta` a surface or an identity?

Go's fix was to stop reading documentation and key the compiler's own export
data. 046 had already rejected Rust's equivalent for "carrying the crate
hash" — and Go's rejection reason turned out to be liftable provenance, so the
same reason was worth re-testing rather than inherited.

```
  variant                                        rmeta
  v0 baseline                                    d785dfb78fd6
  v1 a COMMENT reworded                          678cda80a13f
  v2 a private body NOT exposed                  d162fa421993
  v3 a private body exposed                      690b2eff3fea
```

**A reworded comment moves it.** 046 was right. The difference from Go is
where the provenance sits: Go's export data opens with two ASCII lines — an
object header and a build id — that come out with a byte scan, leaving the
compiler's own encoding of what crosses the boundary. Rust's crate hash is
computed over the crate's contents and embedded in a binary format with no
stability guarantee, so there is no line to lift and no supported way to
reach past it.

`rustdoc`'s JSON would be a genuine surface and is nightly-gated, which makes
it a download rather than a measurement — and it drops bodies, so it would
miss the change measured in part A. It is not the answer either.

## What is left, and it is ours to build

A private item's body belongs to the surface **when it is reachable from any
public generic or `#[inline]` item.** Two versions:

- **conservative** — every private body, in any crate that has at least one
  public generic or `#[inline]` item. Sound, trivially correct, and coarse:
  048 measured what coarse costs on a 362-file crate, which was 0 avoided of
  36.
- **a call-graph walk** — the same rule, narrower, following calls from the
  public generic and `#[inline]` items until it closes. It is the honest
  version and it is real work in `src/scan.rs`.

Neither is a declared route. Rust is the one language in the range whose
toolchain publishes nothing usable, so its surface stays ours to compute, and
rung 5 — "a route better than the scanner" — has to be read for Rust as
"a scanner that is right".

## What this does not show

- **Nothing was built or changed.** The product is untouched; the ladder entry
  for Rust now records the measurement and the corrected plan, and its rung
  count does not move. Rust was already 6 of 7 with rung 5 unearned.
- **048's 0 of 36 is undisturbed.** That replay ran through this unsound
  scanner, but a route that avoided nothing cannot have been flattered by its
  unsoundness. The figure stands; what it was a figure *for* is now known to
  be wrong in a second way.
- **No LTO, one edition, one profile.** `cargo build` in debug, edition 2021.
  Cross-crate inlining is wider under `-C lto`, which would make the defect
  worse rather than better, so the measurement is the floor.
- **The unexposed private body was not followed through to the dependent.**
  v2 exists to show `.rmeta` moving on it; whether a dependent can see it is
  not measured here, and the conservative rule above does not need the answer.
- **No cost anywhere.** A missed change is not a cost question.

## Run it

```bash
bash experiments/053-rust-and-visibility/run.sh
```

Needs `cargo` and `rustc` on PATH. About twenty seconds.
