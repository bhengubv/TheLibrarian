# 054 — the scanner stops deciding by visibility

> **053's missed change is closed, and the rule kept its precision.** A
> private declaration's body is in the published surface when it is reachable
> from a published declaration whose own body travels — a generic or
> `#[inline]` function. Four cases, two that must move and two that must hold,
> **4 of 4 as stated**. Folding every private body in would have passed the
> soundness half and failed the other one.
>
> **Rung 5 was awarded on 2026-11-09, a day after this landed**, and the
> award changed the rung's wording as well as Rust's row: "a route better
> than the scanner" assumes the scanner is what is being improved on, and for
> Rust the scanner IS the route. It now reads "or where the toolchain
> publishes nothing, a scanner that cannot miss a change". Rust is 7 of 7 and
> the ladder is 64 of 70.
>
> Two things were found on the way, and both are worth more than the rule
> itself: a head-only version of the test reported **zero** exposed
> declarations on a 362-file crate and looked like it worked, and the
> cross-file case this was supposed to fix **was never broken** — it was
> over-reported.

## The four cases

```
  variant                                      surface        verdict
  v0 baseline                                  0ff4e3b9914e
  v1 a comment reworded                        0ff4e3b9914e   ok (must held)
  v2 a private body NOTHING exposes            0ff4e3b9914e   ok (must held)
  v3 a private body a GENERIC reaches          bdb02542faeb   ok (must MOVED)
  v4 a published body                          00cdbf0273d5   ok (must MOVED)
```

`helper` and `unexposed` are both private, and that is the point: visibility
cannot tell them apart. `helper` is reached from a public generic and a public
`#[inline]` function, so a dependent compiles against its body. `unexposed` is
reached only from `plain`, which is neither, so nothing a dependent sees
depends on it.

**v3 is 053's measured miss** — the case where the dependent's answers went
from `4 5` to `31 41` while the surface held. **v2 is the half that makes the
rule worth having**, and it is the one a conservative fix would fail.

## Where the rule lives

The walk runs over the **unit**, not the file, and it needs no conservative
fallback: a crate is exactly the scope in which a private name can be
resolved, so a mention matching no member row belongs to another crate, to the
standard library, or to a local — and the first of those is already covered by
that crate's own published surface.

It closes transitively, because a generic calls a private helper which calls
another one, and all of them are compiled into the dependent. It
over-approximates in two directions and both are safe: mentions are every
identifier in a declaration's extent, so a local variable sharing a name with
a private function pulls that function in, and two private items with the same
name in different modules are both pulled in.

`UNIT_RULES` moved to
`unit-v2-members-own-bytes-cited-unit-surfaces-and-inline-reachable-bodies`,
and the exposed rows go into the unit's digest under their own label rather
than mixed in with the members' published surfaces — reading the stream back,
"this is a private body a dependent compiles against" is the whole explanation
for why a private edit propagated.

## A head-only test found nothing and looked right

The first version read the declaration's **head** for a `<` or an `#[inline]`.
On CircleAI's 362-file Rust crate it reported **0 exposed declarations**, and
nothing complained.

```
public generic fns:   30
top-level pub generic fns:    1
INDENTED pub generic fns:     29
top-level impl blocks:        2775
```

**29 of the 30 are indented inside an `impl` block.** A Rust row in this
scanner is a top-level item, so the row IS the impl — named after the type,
with a head like `impl Foo {` that says nothing about the generics inside it.

The test now reads the whole extent, and the same crate reports:

```
1372 private declarations are reachable from a published body that travels,
in 1 of 1 units.
```

That is the cost of the over-approximation stated honestly: one generic method
makes its whole impl expose everything it mentions, and 1372 of that crate's
1841 top-level private functions end up in the surface. A narrower walk would
work per method rather than per impl, which means rows inside impl blocks,
which is a different change to the scanner.

**This is the third time in two days that a measurement came back clean
because it never reached its own case** — 015's gate, 048's extraction, and
now this. The tell was not an error. It was a zero on a crate full of
generics.

## The cross-file case was never broken

The fixture started as two modules, because a private helper in another file
is the shape real code takes and a per-file walk could not see it. v2 failed
immediately, and the reason was the fixture rather than the rule:

```
  published  name                         digest         kind
  yes        only_inside                  67b27dcf93db   fn
  yes        out                          95e6876501f6   fn
```

A helper in another module has to be nameable there, which in Rust means at
least `pub(crate)` — and the scanner's rule for Rust is "published if it
carries `pub`", so `pub(crate)` already counts. **The cross-file case was
over-reported, not missed.** The genuine hole is a private item inside the
same file as the generic that reaches it, which is exactly what 053 measured
with a single-file crate.

So the unit-scoped walk costs nothing and buys nothing for cross-file
reachability today. It is still the right scope: it is where the resolution
rule is sound, and it stays correct if `pub(crate)` is ever narrowed.

Which is a separate imprecision, now measured: **`pub(crate)` is in a crate's
published surface and no dependent can name it**, so a crate's surface moves
on an edit nothing outside it can see. Safe, and it costs rebuilds. Not fixed
here.

## The replay was re-run, and nothing moved

Rust's rung 7 rested on
[048](../048-the-replay-generalised/RESULT.md)'s replay, which ran through the
scanner this experiment changed — so that evidence was stale the moment the
rule landed. It was re-run over the same 43 commits of CircleAI's crate:

```
  commits touching rust/             43
  replayed (a surface computed)      43
  refused                             0
  the unit's bytes changed           36
  its surface moved - propagates     36
  surface held - AVOIDED              0
```

**0 of 36, exactly as before.** The cleanest outcome available: the figure was
already zero because the scanner carries a public item's whole extent and one
public body edit moves the whole crate, so widening the surface to include
reachable private bodies had nothing left to take away. 048's reading survives
unchanged, and rung 7's evidence is current rather than describing a route
that no longer exists.

It also means the soundness fix cost nothing measurable here — which is a
statement about this fixture, not about the rule. A tree where the figure was
above zero would have paid for it.

## What this does not show

- **No cost measurement.** Nothing was compiled or priced. The replay above
  counts avoided rebuilds, which was already zero.
- **The over-approximation is unmeasured against a narrower rule**, because
  the narrower rule does not exist. 1372 of 1841 is the figure for the impl
  level; what a per-method walk would give is unknown.
- **Only Rust.** `Language::inlines_across_units` is Rust alone, and the list
  is short for stated reasons: Go's route is the compiler's own export data
  (052), Kotlin's language forbids a public `inline` function from touching
  private members, C and C++ carry inline bodies in preprocessed header text,
  and Swift's interface carries `@inlinable` bodies itself. None of those is
  re-verified here.
- **`#[inline]` is detected as a word in an attribute line.** `#[inline]`,
  `#[inline(always)]` and `#[cfg_attr(feature = "x", inline)]` all match, and
  so would an attribute that merely mentions the word. Safe direction,
  imprecise.
- **The walk follows names, not resolution.** It has no idea what is in scope;
  it matches identifiers against row names across the crate. Every error that
  makes is in the widening direction.
- **304 tests pass**, and none of them covers this rule. The four cases above
  are a script, not a test, and they would not fail a build.

## Run it

```bash
bash experiments/054-reachability-in-the-scanner/run.sh
```

Needs nothing but the built binary. `REAL=<path>` points the count at another
crate; it is read and never written.
