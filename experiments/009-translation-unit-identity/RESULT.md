# Experiment 009 — identity for a C translation unit: both answers, measured

Toolchain: `clang 21.1.6`  |  Target: `x86_64-pc-windows-msvc`
Flags: `-std=c17 -O2 -mno-incremental-linker-compatible`
Ground truth: object bytes, which only mean anything because
[008](../008-c-determinism/RESULT.md) passes.

Plan 2 item E. A C source file's real inputs are whatever the preprocessor pulls
in, transitively, under the macros in force, and that set cannot be read from the
source text. [CONTRACT-VALIDATION.md](../../docs/CONTRACT-VALIDATION.md) named
two honest ways out and left the deciding number untaken. Both are now
implemented in [src/units.rs](../../src/units.rs) and driven through
`librarian unit`, so this measures the real code rather than a shell sketch of
it.

- **closure** — the source plus every project header the compiler says it opens,
  each hashed whole. Discovered from `-MM`. Conservative by construction.
- **preprocessed** — what the preprocessor actually produced, hashed as one
  thing. Exact, and it costs a preprocessor run to find out.

**Neither ever missed a real change: PASS.** The decision between them is not
the one the plan expected, and the number it turns on is not the one the plan
asked for.

## The headline, before the tables

1. **Cost cannot decide between them.** The conservative scheme's only claimed
   advantage was that it is cheaper. It is not: within 0.5% of the exact scheme
   on 49 units, 3.6% on five. `-MM` runs the preprocessor too, so both schemes
   pay for the same work and one of them throws the answer away.
2. **So precision decides, and the exact scheme wins.** Across 290 decisions the
   closure scheme wastes 258 rebuilds and the preprocessed scheme wastes 160. It
   eliminates 98 of them, 38%.
3. **But it does not touch the two patterns Plan 2 called the money.** An added
   declaration, and a declaration changed that a unit does not use, move every
   includer's key under both schemes. The preprocessed text of every unit
   contains the whole header, so a new line in that header is a new line in
   every unit's expansion.
4. **"Is a preprocessor run cheaper than the compile it might avoid?" — yes, by
   1.3x, and that is a much worse answer than it sounds.** It implies a
   break-even hit rate of 77%. Nine tenths of both figures is process startup:
   an *empty* translation unit costs 52.7 ms to preprocess and 59.2 ms to
   compile on this host.

Item F is therefore not optional, and it was already the plan's decider. What
this adds is that no amount of care about *what a unit reads* reaches C's
expensive case. Only knowing what a unit **uses** does.

## Gate: does either scheme ever miss a change?

A key that fails to move when the object moved is a stale artifact served as a
hit — principle 7's silent failure, and it disqualifies a scheme whatever it
costs. So this is asked first, and the compiler's own answer is the judge.

```
  PATTERN                SCHEME         MOVED  WASTED  WRONG   WHO THE KEY MOVED FOR
  01-header-comment      closure        5 of 5 5       0       area perim scale name main
  01-header-comment      preprocessed   0 of 5 0       0
  02-header-reorder      closure        5 of 5 5       0       area perim scale name main
  02-header-reorder      preprocessed   5 of 5 5       0       area perim scale name main
  03-header-new-decl     closure        5 of 5 5       0       area perim scale name main
  03-header-new-decl     preprocessed   5 of 5 5       0       area perim scale name main
  04-inline-same-result  closure        5 of 5 5       0       area perim scale name main
  04-inline-same-result  preprocessed   5 of 5 5       0       area perim scale name main
  05-inline-new-result   closure        5 of 5 4       0       area perim scale name main
  05-inline-new-result   preprocessed   5 of 5 4       0       area perim scale name main
  06-decl-changed        closure        5 of 5 3       0       area perim scale name main
  06-decl-changed        preprocessed   5 of 5 3       0       area perim scale name main
  07-struct-layout       closure        5 of 5 3       0       area perim scale name main
  07-struct-layout       preprocessed   5 of 5 3       0       area perim scale name main
  08-macro-value         closure        5 of 5 3       0       area perim scale name main
  08-macro-value         preprocessed   2 of 5 0       0       area scale
  09-c-body              closure        1 of 5 0       0       area
  09-c-body              preprocessed   1 of 5 0       0       area

  decisions                  45   (9 patterns x 5 units)
  units the compiler moved   8
  closure        keys moved 41   wasted 33   wrong 0
  preprocessed   keys moved 33   wasted 25   wrong 0
```

**Zero wrong, both schemes, every pattern.** That is the half that had to hold.

### Where the exact scheme earns its keep — two rows

**`01-header-comment`: 5 of 5 against 0 of 5.** The preprocessor deletes
comments, so a comment edit is not in the expansion and no key moves. The
closure scheme moves all five, because the header's bytes changed and whole-file
hashing cannot see inside them.

**`08-macro-value`: 5 of 5 against 2 of 5, and the 2 are exactly right.**
`#define SCALE 3` does not appear in anybody's expansion — only its expansions
do. So the two units that expand `SCALE` move and the three that do not stay
still, which is precisely what the compiler did. Perfect precision, from a
mechanism with no idea what a macro is.

That second row is the one worth sitting with. The preprocessed form is not a
clever approximation of what a unit depends on; for macros it *is* what the unit
depends on, and the precision falls out for free.

### Where it does not help at all — and these are the ones that cost

`02-header-reorder`, `03-header-new-decl`, `04-inline-same-result`,
`05-inline-new-result`, `06-decl-changed`, `07-struct-layout`: **both schemes
move all five keys, every time.**

The reason is the same in each case and it is structural. The preprocessor pastes
the header into every unit that includes it, so the expansion of `name.c` — a
file that uses nothing from `shape.h` but its own declaration — contains every
declaration in `shape.h`. Add a line to the header and `name.c`'s expansion has
a new line in it. The text genuinely changed. The *meaning* of `name.c` did not,
and no scheme that hashes text can tell the difference.

Plan 2 named rows three and five as the money, and both are in this group:

| Pattern | What the compiler did | What both schemes do |
| --- | --- | --- |
| New declaration added to a header | nothing moved | all 5 keys move |
| Declaration changed that one unit uses and another does not | 2 moved | all 5 keys move |

So the exact option is better than the approximation and still **loses on the
case the project exists to win.**

## The same, at 49 units

```
  PATTERN            SCHEME         MOVED      WASTED   WRONG
  c1-comment         closure        49 of 49   49       0
  c1-comment         preprocessed   0 of 49    0        0
  c1-comment         (the compiler) 0 of 49
  c2-new-decl        closure        49 of 49   49       0
  c2-new-decl        preprocessed   49 of 49   49       0
  c2-new-decl        (the compiler) 0 of 49
  c3-struct-layout   closure        49 of 49   41       0
  c3-struct-layout   preprocessed   49 of 49   41       0
  c3-struct-layout   (the compiler) 8 of 49
  c4-macro-value     closure        49 of 49   41       0
  c4-macro-value     preprocessed   8 of 49    0        0
  c4-macro-value     (the compiler) 8 of 49
  c5-inline-body     closure        49 of 49   45       0
  c5-inline-body     preprocessed   49 of 49   45       0
  c5-inline-body     (the compiler) 4 of 49
```

Two rows where the exact scheme matches the compiler exactly — `c1-comment` at
0 of 49 and `c4-macro-value` at 8 of 49 — and one, `c2-new-decl`, where it
rebuilds all 49 units for a change that moved nothing. That single row is 12.2
seconds of this toy's build, and it is the row that scales to a 47,000-step one.

## What each scheme costs

```
  --- the floor: an empty translation unit ---
  UNIT                         CLOSURE  PREPROCESSED    COMPILE   COMPILE(.i)   SPREAD
  empty.c                      53.0 ms       52.7 ms    59.2 ms       61.1 ms      15%

  --- medium, 5 units, 5 runs each ---
  src/area.c                   52.5 ms       52.4 ms    70.2 ms       66.9 ms       5%
  src/perim.c                  54.1 ms       63.2 ms    70.7 ms       68.9 ms      11%
  src/scale.c                  53.5 ms       53.9 ms    68.1 ms       66.2 ms       4%
  src/name.c                   54.3 ms       53.3 ms    65.5 ms       65.2 ms       4%
  src/main.c                   63.7 ms       68.6 ms   104.1 ms       90.7 ms       7%

  closure total      278.0 ms
  preprocessed total 291.5 ms
  compile total      378.6 ms
  the exact scheme costs 13.5 ms more than the conservative one, 3.6% of a compile

  === if the preprocessor run is discarded ===
  asking costs       77% of doing, so it only pays above a 77% hit rate

  === if the compiler is handed the expansion instead ===
  preprocess         279.7 ms, then compile the expansion 358.0 ms, total 637.6 ms
  against a straight compile of 378.6 ms: costing 259.0 ms, 68.4% of a compile
  verdict            the exact option pays above a 72% hit rate
```

On 49 units: closure 2647.9 ms, preprocessed 2630.2 ms, compile 3381.1 ms — the
exact scheme **cheaper** than the conservative one by 0.5%, which is noise, and
that is the point.

### The two schemes cost the same, and that settles the item

`-MM` does not read the source and guess. It runs the preprocessor, because
`#if` decides which headers are opened and only the preprocessor evaluates
`#if`. The conservative scheme therefore pays for an expansion and then throws
it away, keeping a list of filenames instead. Its entire justification was being
cheaper, and it is not cheaper.

**So the approximation is pointless, which is exactly what Plan 2 said would
follow if the exact option turned out to be affordable.** It did, and this is
the item's answer: take the preprocessed form.

### "Affordable" needs its number stated honestly

A 1.3x ratio means a break-even hit rate of 77%: below that, asking costs more
than it saves. Compare C#, where recognition is 4.2 ms against a 5554.9 ms
compile — a break-even hit rate of **0.08%**. Three orders of magnitude apart.

Most of the gap is not about C. **An empty translation unit costs 52.7 ms to
preprocess and 59.2 ms to compile**, so of medium's 58 ms average preprocess and
76 ms average compile, roughly 53 and 59 are the fixed cost of starting a clang
process on this host. The actual work is about **6 ms of preprocessing against
17 ms of compiling** — a third, not three quarters.

That decomposition is the useful form, because it scales and the percentage does
not:

> Asking costs one process plus the preprocessing. Doing costs one process plus
> the compiling. On five-line translation units the process dominates both, and
> the ratio measures Windows process creation rather than C.

Real translation units are hundreds of lines and compile for seconds, so the
same mechanism would show a far better ratio — and this Collection cannot
demonstrate that, because its units are deliberately small enough to attribute
changes to. Measuring the ratio against a real C tree is item G's shape, not
this one's.

### Handing the compiler the expansion does not recover the cost

If the preprocessor run were work the compile had to do anyway, the exact scheme
would be free on a miss. It is not: `COMPILE(.i)` is within a few percent of
`COMPILE` on the small units, so preprocessing separately and then compiling the
expansion costs **68% more** than just compiling the source.

One row points the other way. `main.c`, the only unit that includes a system
header, drops from 104.1 ms to 90.7 ms when handed its own expansion — a 13%
saving, because the expansion is on disk as one file instead of nine. That is
another scale effect: the heavier the header load, the more of the preprocessing
the compile was paying for regardless.

### The real conclusion about cost

Both schemes need a compiler process, and the process is the cost. The way to
make identity cheap in C is not to choose a cheaper question — the two questions
cost the same — it is to **stop paying a process to ask one.** That is principle
4, one system rather than two that forget each other, and it now has a number
attached: **53 ms per question, on a host where the question's own work is 6 ms.**

## What this does not show

- **Nothing about interface extraction.** Both schemes decide what a unit's
  *own* key covers. Whether a change can be confined to a part its dependents
  cannot see is item F, and this experiment deliberately does not touch it. What
  it adds is that F cannot be skipped: the best available answer to "what does
  this unit read" leaves C's expensive patterns untouched.
- **Small units, one host, one toolchain.** The cost ratios are dominated by
  process startup at this unit size, as the floor measurement shows. The
  precision results do not have that problem — they are hash comparisons.
- **System headers are not hashed** by the closure scheme (`-MM`, not `-M`). The
  toolchain and SDK versions in declared environment stand for that tree, which
  is the same bet the C# path makes with the .NET SDK version. It is recorded as
  a bet in [src/units.rs](../../src/units.rs); the alternative is hashing some
  hundreds of files per unit, and the preprocessed scheme covers them anyway
  because their declarations are in the expansion.
- **No macros on the command line.** `-D` is in declared environment and nothing
  here varies it, so the case where two units see the same header differently is
  untested.
- **No conditional compilation.** The Collection has no `#if`, which is the
  thing that makes the closure genuinely unknowable. Both schemes handle it in
  principle — the closure because `-MM` evaluates the condition, the expansion
  because it *is* the result of evaluating it — and neither is demonstrated
  doing so.

## Run it

```bash
bash experiments/009-translation-unit-identity/run.sh
```

Needs `cargo build --release` first, plus `clang`, an MSVC toolset with headers
and a Windows SDK. Override `CLANG`, `VCTOOLS`, `WINSDK` or `SDKVER` to point it
elsewhere. It writes only to `$TMPDIR/librarian-009`.
