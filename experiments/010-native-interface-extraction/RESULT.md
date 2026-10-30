# Experiment 010 — interface extraction for native code

> **Cost figures superseded, 2026-10-29.** This result reports extraction at
> 90% of a compile with "no hit rate pays", and that was the cost of deriving a
> key every time. A key is now remembered against a cheap fingerprint of the
> bytes it came from, so the steady state is **0.2% of a compile** and every
> change scenario pays. The decomposition also refuted the cause named below:
> serialising the AST was 11% of extraction, not the bulk of it — parsing alone
> is 83% of a compile on these units. See
> [experiment 011](../011-when-to-derive/RESULT.md). **And that refutation is
> itself a property of this fixture: on libuv,
> [020](../020-replay-measured/RESULT.md) measured the AST at 83–126 MB a unit
> and the JSON at roughly 59% of a derivation, so the cause named below was
> right about a real tree and wrong about the Collection it was tested on. The
> 87%–116% figure is an understatement there: one unit cold is 5.1–5.5x a compile
> in processor time.** **A first build still pays
> 134% extra like for like — 62% as first reported, measured against a shell
> loop, see [011](../011-when-to-derive/RESULT.md) — and since brought to parity
> in [014](../014-deferred-derivation/RESULT.md).** The precision figures in this result are
> hash comparisons and are unaffected.
>
> **Reproduced against glibc, 2026-10-31.** Every figure below was a Windows
> measurement. [024](../024-linux-precision/RESULT.md) ran this harness - the
> same change patterns, the same object-byte ground truth - against glibc with
> an AOSP clang 21.0.0, and the numbers are **identical to the unit**: 28 of 290
> units moved, closure 286/258/0, preprocessed 188/160/0, declarations
> **30/2/0**. The ground truth agrees too, so the same units genuinely needed
> rebuilding on both platforms. **The caveat is bigger than the result**: the
> Collection's only system include is `<stdio.h>`, so the platforms differ by
> almost nothing here, and this is not evidence about code that leans on the
> system headers. That harness is parameterised now - `LIBRARIAN`, `CLANG`,
> `CFLAGS_OVERRIDE`, `PYTHON` - with these defaults untouched.
>
> **The walk has changed since, and C's figures have not.**
> [Experiment 015](../015-cpp/RESULT.md) added four rules for C++ — two scope
> kinds walked through, template instantiations dropped, synthesised members
> dropped, and two `definitionData` flags omitted. None of them is reachable
> from C, which has no namespaces, templates or special members, and the whole
> of this experiment was re-run afterwards to check rather than to assume: the
> figures below reproduce exactly. The keys themselves are different, because
> the rules version is now part of the fingerprint.

Toolchain: `clang 21.1.6`  |  Target: `x86_64-pc-windows-msvc`
Flags: `-std=c17 -O2 -mno-incremental-linker-compatible`
Ground truth: object bytes, which only mean anything because
[008](../008-c-determinism/RESULT.md) passes.

Plan 2 item F, and the kill criterion the project was built to test.

**Two findings, not one with a caveat.**

1. **The mechanism exists and it is precise.** Declaration-level identity over
   the compiler's own view of a translation unit wastes **2** rebuilds across
   290 decisions where hashing the whole preprocessed input wastes 160 and
   whole-file hashing wastes 258. Ground truth is 28. It never missed a real
   change. On the 49-unit program it matched the compiler **exactly** on all
   five patterns — 245 decisions, zero waste.
2. **This way of paying for it is not viable.** Extraction costs **90%** of a
   compile on units of ordinary header weight and **109%** on the Collection's
   five, so there is no hit rate at which this implementation pays. Principle 9
   fires.

So the second kill criterion does not fire and the third one does, for C, in
this implementation. Both are stated here in the same words, because reporting
only the one this item was aimed at would be reporting the half that passed.

## What the criterion actually said

> **Interface extraction does not hold for native code.** If what dependents can
> see cannot be separated from what they cannot, with confidence, for C and C++,
> then the piece that makes this worth building is not available.
>
> — [CONCEPT.md](../../docs/CONCEPT.md#kill-criteria), written before any code

Separable, with confidence. That is what was measured, and the confidence half
needed three gates before the precision half meant anything.

## The mechanism

[Experiment 009](../009-translation-unit-identity/RESULT.md) closed the cheaper
directions. Hashing the exact preprocessed text of a unit — the best available
answer to *what does this unit read* — still rebuilds all 49 units of a 49-unit
program when a declaration nobody calls is added to the shared header, because
the new line genuinely is in every unit's text.

So [src/interface.rs](../../src/interface.rs) asks a different question, per
declaration:

- **What does this header publish?** Each declaration gets its own identity over
  its own subtree of clang's AST, with positions and per-unit flags removed.
- **Which of those does this unit use?** The unit's key cites only those, plus a
  hash of its own declarations. A change to a declaration it never refers to
  does not reach it.

The citation mechanism is the one [Citations](../../src/citations.rs) already
used between projects, applied at declaration granularity. Nothing new was
needed in the identity scheme: a `cite` is a `cite`.

```
UNIT                   IDENTITY       OWN             PUBLD  USES  DUMP KB
src/area.c             3c8b832f32e3   bf6619a0362d        6     2       35
                         uses rect, rect_area
src/perim.c            ...                                6     2       34
                         uses rect, rect_perimeter
src/scale.c            ...                                6     2       30
                         uses doubled, scaled
src/name.c             ...                                6     1       25
                         uses shape_name
src/main.c             ...                                6     5    12216
                         uses rect, rect_area, rect_perimeter, scaled, shape_name
```

`shape.h` publishes six declarations. `scale.c` cites two of them and **not**
`struct rect`; `name.c` cites one. That asymmetry is the whole saving.

## The three gates, in the order they have to hold

### Gate 0 — are our own keys stable between runs?

```
  all three schemes: identical over two runs of the same tree
```

**This gate was added after the first run of this experiment reported that two
units moved for a change to a comment.** The cause was ours: a clang AST spells
node identifiers as pointers, which differ between runs, and
`referencedMemberDecl` holds one and was not on the omission list. The two units
affected were exactly the two that reach a struct field through `->`.

The omission list had `id`, `loc`, `range`, `previousDecl`, `isUsed` and three
more — a list of the addresses we had thought of. It is now backed by a rule:
**any value spelled `0x…` is an address and never reaches a hash**, whatever key
it sits under. There is a test written against an invented key name, because the
point is that the rule does not depend on having guessed right.

Worth recording that the symptom was a *precision* failure. The pattern table
said the mechanism was imprecise; the truth was that our own output was not
stable. That is a confusing way to learn it, and the gate now says it directly.

### Gate 1 — is a published declaration a property of its header?

```
  published consistently: every declaration hashed the same from all 5 units
```

`struct rect` hashes to the same value whether the compiler was asked about
`area.c`, `perim.c` or `main.c`. If it did not, "what this header publishes"
would not be a thing and nothing above it would mean anything.

This gate is also where clang's own `isUsed` bit had to be thrown away, and that
was the closest call in the experiment. A function declaration is marked `isUsed`
in the dump of the unit that calls it, which looks *exactly* like the relation
this module needs. Taking it would have been a silent disaster: the bit is set
for functions and variables that are called or read, and **not for types**.
`area.c` depends on the layout of `struct rect`, and the `rect` declaration
carries no `isUsed` at all — so a field reordering would have moved no key and a
stale object would have come off the shelf. Principle 7's silent failure, handed
to us by the compiler, wearing the shape of the answer.

What is used is therefore over-approximated from names: every identifier
appearing anywhere in the unit's own declarations, closed transitively over the
declarations those name. Over-approximation costs a rebuild. The other direction
ships a wrong answer.

### Gate 2 — does any scheme ever miss a real change?

Zero, all three schemes, every pattern, both sizes. That is the half that had to
hold.

## Precision, five units and nine patterns

```
  PATTERN                SCHEME         MOVED   WASTED  WRONG  WHO MOVED
  01-header-comment      closure        5 of 5  5       0      area perim scale name main
  01-header-comment      preprocessed   0 of 5  0       0
  01-header-comment      declarations   0 of 5  0       0
  01-header-comment      (the compiler) 0 of 5
  02-header-reorder      closure        5 of 5  5       0      area perim scale name main
  02-header-reorder      preprocessed   5 of 5  5       0      area perim scale name main
  02-header-reorder      declarations   0 of 5  0       0
  02-header-reorder      (the compiler) 0 of 5
  03-header-new-decl     closure        5 of 5  5       0      area perim scale name main
  03-header-new-decl     preprocessed   5 of 5  5       0      area perim scale name main
  03-header-new-decl     declarations   0 of 5  0       0
  03-header-new-decl     (the compiler) 0 of 5
  04-inline-same-result  closure        5 of 5  5       0      area perim scale name main
  04-inline-same-result  preprocessed   5 of 5  5       0      area perim scale name main
  04-inline-same-result  declarations   1 of 5  1       0      scale
  04-inline-same-result  (the compiler) 0 of 5
  05-inline-new-result   closure        5 of 5  4       0      area perim scale name main
  05-inline-new-result   preprocessed   5 of 5  4       0      area perim scale name main
  05-inline-new-result   declarations   1 of 5  0       0      scale
  05-inline-new-result   (the compiler) 1 of 5
  06-decl-changed        closure        5 of 5  3       0      area perim scale name main
  06-decl-changed        preprocessed   5 of 5  3       0      area perim scale name main
  06-decl-changed        declarations   2 of 5  0       0      perim main
  06-decl-changed        (the compiler) 2 of 5
  07-struct-layout       closure        5 of 5  3       0      area perim scale name main
  07-struct-layout       preprocessed   5 of 5  3       0      area perim scale name main
  07-struct-layout       declarations   3 of 5  1       0      area perim main
  07-struct-layout       (the compiler) 2 of 5
  08-macro-value         closure        5 of 5  3       0      area perim scale name main
  08-macro-value         preprocessed   2 of 5  0       0      area scale
  08-macro-value         declarations   2 of 5  0       0      area scale
  08-macro-value         (the compiler) 2 of 5
  09-c-body              closure        1 of 5  0       0      area
  09-c-body              preprocessed   1 of 5  0       0      area
  09-c-body              declarations   1 of 5  0       0      area
  09-c-body              (the compiler) 1 of 5

  units the compiler moved   8
  closure        moved 41    wasted 33    wrong 0
  preprocessed   moved 33    wasted 25    wrong 0
  declarations   moved 10    wasted 2     wrong 0
```

**The two rows Plan 2 called the money.** `03-header-new-decl` — a declaration
added that nothing calls — moves nothing, where both other schemes move all
five. `06-decl-changed` — a declaration changed that `perim` and `main` use and
`area`, `scale` and `name` do not — moves exactly `perim` and `main`, matching
the compiler. Those are the patterns no amount of care about *what a unit reads*
could reach, and they are the ones the 47,000-step builds are made of.

### The two wasted rebuilds, both correct to be conservative about

**`04-inline-same-result`.** `doubled`'s body rewritten from `n + n` to `n * 2`.
`scale.c` cites `doubled`, whose AST genuinely changed, so `scale`'s key moves.
The object did not, because the optimiser cannot tell the two bodies apart. Our
mechanism works at the AST and the ground truth is at the object; the gap is one
rebuild and it is on the right side of principle 7.

**`07-struct-layout`.** `main` cites `struct rect`, whose field order changed, so
`main`'s key moves. `main`'s object did not, because it builds the struct
positionally — `{ 3, 4 }` — and never names a field. Knowing that would require
reasoning about *which fields* a unit touches, which is a finer granularity than
declarations.

Both are cases where a declaration a unit genuinely cites genuinely changed. The
remaining imprecision is not a bug to fix; it is the distance between
declaration granularity and the compiler's own optimiser.

## Precision, 49 units over one header

```
  PATTERN            SCHEME         MOVED       WASTED   WRONG
  c1-comment         closure        49 of 49    49       0
  c1-comment         preprocessed   0 of 49     0        0
  c1-comment         declarations   0 of 49     0        0
  c1-comment         (the compiler) 0 of 49
  c2-new-decl        closure        49 of 49    49       0
  c2-new-decl        preprocessed   49 of 49    49       0
  c2-new-decl        declarations   0 of 49     0        0
  c2-new-decl        (the compiler) 0 of 49
  c3-struct-layout   closure        49 of 49    41       0
  c3-struct-layout   preprocessed   49 of 49    41       0
  c3-struct-layout   declarations   8 of 49     0        0
  c3-struct-layout   (the compiler) 8 of 49
  c4-macro-value     closure        49 of 49    41       0
  c4-macro-value     preprocessed   8 of 49     0        0
  c4-macro-value     declarations   8 of 49     0        0
  c4-macro-value     (the compiler) 8 of 49
  c5-inline-body     closure        49 of 49    45       0
  c5-inline-body     preprocessed   49 of 49    45       0
  c5-inline-body     declarations   4 of 49     0        0
  c5-inline-body     (the compiler) 4 of 49
```

**Exact on all five patterns. 245 decisions, zero waste, zero misses.**

`c2-new-decl` is the row to keep: adding a declaration nothing calls rebuilds 49
units under the rule every C build uses today, 49 under whole-file hashing, 49
under hashing the preprocessed text, and **none** under declaration-level
identity. That is 12.2 seconds of this toy, and the ratio is what transfers.

The medium Collection's two wasted rebuilds do not recur here because `large`
has no unit that constructs a struct positionally and no body change the
optimiser erases. That is a property of the fixture, not an improvement in the
mechanism, and it is why both sizes are reported rather than the better one.

## Both sizes together

```
  decisions over both sizes  290
  units the compiler moved   28
  closure        moved 286   wasted 258   WRONG 0
  preprocessed   moved 188   wasted 160   WRONG 0
  declarations   moved 30    wasted 2     WRONG 0
```

Added because the headline above quoted these figures while the result showed
only the two per-size tables, leaving a reader to add them up and take the
total on trust. `declarations` wasting 2 in both the 45-decision table and the
290-decision one is not a copy error: `large` wasted none, so the medium total
is the whole of it.

## What it costs, and this is the part that fails

```
  --- medium, 5 units ---
  UNIT                       DECLARATIONS    COMPILE       DUMP    SPREAD
  src/area.c                      83.4 ms   100.7 ms       35 KB      109%
  src/perim.c                     82.4 ms   102.6 ms       34 KB        7%
  src/scale.c                     75.5 ms    95.6 ms       30 KB       11%
  src/name.c                      61.5 ms    68.5 ms       25 KB       21%
  src/main.c                     205.1 ms   100.8 ms    12216 KB        7%

    extract total      508.0 ms
    compile total      468.2 ms
    AST read           12342 KB of JSON
    asking costs       109% of doing
    verdict            NO HIT RATE PAYS

  --- large, 49 units ---
    extract total      4252.9 ms
    compile total      4712.3 ms
    AST read           17318 KB of JSON
    asking costs       90% of doing
    verdict            pays above a 90% hit rate
```

**A 90% break-even hit rate is not a threshold, it is a refusal.** For
comparison, C# recognition is 4.2 ms against a 5554.9 ms compile — break-even at
0.08%. This implementation is three orders of magnitude away from that.

Two causes, both already named by the architecture as things not to do:

- **A compiler process per question.** Item E measured the floor: an empty
  translation unit costs 52.7 ms to preprocess and 59.2 ms to compile on this
  host. Most of `large`'s 54 ms per unit is that floor.
- **An AST delivered as JSON through a pipe.** `main.c` produces **12.2 MB** of
  JSON for nine lines of code, because `stdio.h` is in it. That single unit is
  what pushes medium over 100%: 205 ms against a 101 ms compile.

Both are properties of driving the compiler as a subprocess with a text
interface, which is exactly what principle 4 says not to build — one system, not
two that forget each other. The fix is an in-process view that is never
serialised, and the SDK's declarations discarded before they are written rather
than after they are read.

**But knowing the cause is not a measurement.** Principle 9 is a verdict in the
tool precisely so that it cannot be argued around, and for C it currently returns
a failure. This stands as a FAIL until an implementation exists that is measured
and does better. Writing "we know how to fix it" into a result is how a project
starts believing its own plans.

## What this does not show

- **Real history.** Nine hand-chosen patterns on five units and five on 49.
  [Experiment 002](../002-replay-circleai-core/REPLAY.md) is what says how often
  invisible changes occur in practice, and it has never been run on a C project.
  That is item G.
- **C++.** Not touched. Templates are the hard case and the honest expectation is
  a lower ceiling than C by the nature of the language: a template body in a
  header genuinely *is* needed by its dependents, so the separation does not
  apply. Item H answers it on paper and says so.
- **Conditional compilation.** The Collection has no `#if`, which is the thing
  that makes an include closure genuinely unknowable. Declaration-level identity
  handles it in principle — the AST is the result of evaluating the conditions —
  and nothing here demonstrates it.
- **Command-line macros.** `-D` is in declared environment and nothing varies
  it, so the case where two units see the same header differently is untested.
- **Field granularity.** `07-struct-layout` shows the ceiling: a unit that
  constructs a struct without naming a field still rebuilds. Going finer than a
  declaration was not attempted.
- **Any implementation that does not serialise an AST**, which is to say the
  only implementation that could pass principle 9.

## Run it

```bash
bash experiments/010-native-interface-extraction/run.sh
```

Needs `cargo build --release` first, plus `clang`, an MSVC toolset with headers
and a Windows SDK. Override `CLANG`, `VCTOOLS`, `WINSDK` or `SDKVER` to point it
elsewhere. It writes only to `$TMPDIR/librarian-010`.
