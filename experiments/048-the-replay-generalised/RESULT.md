# 048 — the replay generalised, and what three near-zeros turned out to mean

> **The headline is not in either language.** Rust avoided 0 of 36 and Kotlin 1
> of 49, which with [047](../047-a-swift-module-replayed/RESULT.md)'s 0 of 3
> makes three replays in a row that saved almost nothing. The third one is what
> made it a finding rather than a disappointment: **all three fixtures are
> additive histories**, and identity cannot help with a commit that adds public
> API, because the correct answer there is always "propagates". See
> [the evidence was the variable](#the-evidence-was-the-variable).
>
> **That reading was tested and it held.**
> [049](../049-a-python-history-replayed/RESULT.md) replayed a maintenance
> history - 1685 commits of yt-dlp's core, in a fourth language, through a
> fourth route - and avoided **85%** of 3043 module edits. The argument below
> is built from a pair inside one repository and could have been an
> after-the-fact story; 049 is the prediction it implies, and it came back at
> the top of the range rather than near zero.

## Rust's crate avoided nothing

**Rung 7 for Rust, and the answer is 0 of 36 — but for the opposite reason to
[047](../047-a-swift-module-replayed/RESULT.md)'s zero.** Swift's zero was the
fixture: three files, nearly all public. Rust's is the route, and this time
there is a measurement behind that sentence.

```
  commits touching rust/             43
  replayed (a surface computed)      43
  refused                             0
  the unit's bytes changed           36
  its surface moved - propagates     36
  surface held - AVOIDED              0
```

362 files, one crate, 43 commits of real history. Every commit that changed the
crate's bytes moved its published surface.

## Why, measured rather than reasoned about

Rust has no declared route — [046](../046-kotlin-abi-and-rust-metadata/RESULT.md)
measured `rustc --emit=metadata` and rejected it — so its best route is the
text scanner's unit layer, which keys the crate and runs no compiler. The
question is what that surface is made of. Three scans of the same crate answer
it:

| the edit | the crate's surface |
| --- | --- |
| baseline | `e2f4aacdc70a` |
| a statement inside a **public** fn's body, in 1 file of 362 | `5a5ec1ce2445` |
| a statement inside a **private** fn's body, same file | `e2f4aacdc70a` |

**The scanner's published surface carries a public item's whole extent, body
included.** That is sound — it never misses a change — and at file scale it
costs one file. At CRATE scale it costs the crate: one public body edit
anywhere in 362 files moves the unit that every dependent sees.

So in a crate under active development, essentially every commit propagates,
and identity has nothing to skip. The unit layer did not introduce this
crudeness; it **amplified** it. A coarse unit and a per-item rule that keeps
bodies multiply rather than add.

**This is the argument for Rust's declared route, now measured.** `rustdoc`'s
JSON drops bodies the way `go doc` and `javap -public` do, and it is
nightly-gated — a download rather than a measurement. Before this replay that
was a preference. After it, it is the difference between 0% and a number.

## Kotlin: 1 avoided of 49, and five commits that would not compile

```
  commits touching kotlin/           66
  replayed (a surface computed)      61
  refused                             5
  the unit's bytes changed           49
  its surface moved - propagates     48
  surface held - AVOIDED              1
  of the rebuilds timestamps would do 2%
```

322 files in one source set, through the ABI plugin — a route that **drops
non-inline bodies**, which is exactly what Rust's scanner route could not do.
So this is Rust's experiment with the one variable changed, and the answer
barely moved: 2% against 0%.

The five refusals are real and consecutive — `Kotlin: exclusio`, `Kotlin: voice
lo`, `Kotlin: 100% —`, `Make the parity` — a stretch mid-port where the source
set did not compile, followed by `kotlin: build 16…` which fixed it. A refused
commit is reported, not skipped: 61 of 66 replayed.

## The evidence was the variable

Three replays, three routes, three unit sizes, all near zero. The fixtures are
what they have in common, and it is measurable:

| | additive commits | maintenance commits |
| --- | --- | --- |
| CircleAI `kotlin/` | **46** | 3 |
| CircleAI `rust/` | **22** | 3 |

Counted by subject — `port`, `complete`, `implement`, `generate`, `expand`,
`feat` against `fix`, `refactor`, `rename`, `cleanup`. Both histories are a
feature-by-feature **port** of Circle AI into another language. Nearly every
commit adds public API, and adding public API propagates — correctly. There was
nothing for identity to avoid, and a route that avoided anything would have
been wrong.

Set that against the replays in this repository that produced numbers:

| tree | its history | avoided |
| --- | --- | --- |
| libuv, C ([020](../020-replay-measured/RESULT.md), [037](../037-the-replay-on-linux/RESULT.md)) | a 15-year-old library | **73%**, 71.3% |
| re2, C++ ([041](../041-a-cpp-tree-replayed/RESULT.md)) | a mature library | **37.1%** |
| CircleAI C# ([012](../012-real-history-with-dependents/RESULT.md)) | the mature original | **28%** |
| aether-media Swift (047) | first implementation, then renames | **0%** |
| CircleAI Rust (048) | a port | **0%** |
| CircleAI Kotlin (048) | a port | **2%** |

**The same repository gives 28% for its C# and 2% for its Kotlin.** One tree,
one project, two languages — and the C# is the mature original while the Kotlin
is a recent port of it. That pair rules out the language, the route, the unit
size and the tree. What is left is the commits.

So the honest reading of all three near-zeros: **identity pays during
maintenance, and these histories are not maintenance.** It is not a defence of
the routes — Rust's really is too coarse, and that is measured separately
below — it is the prior question nobody had asked. "What does identity avoid"
has no answer independent of what the commits do, and this project had been
reporting the figure as though it were a property of a language.

## What the generalisation is

024's rule applied to a replay. 047 was Swift-specific; this takes the language
as a parameter, and what varies is one function — which route answers "what
does this unit publish at this commit".

| `LANG_` | route | compiles? |
| --- | --- | --- |
| `rust` | `librarian scan --per-unit`, the scanner's crate | **no** |
| `kotlin` | `librarian interface --language kotlin`, the ABI plugin | yes, ~62s a commit |
| `swift` | `librarian interface --language swift` | yes, ~17s a commit |

The Swift arm is kept so the generalisation can be checked against the figure
it is meant to reproduce, rather than quietly drifting from it.

Both of 047's rules are kept: the original is never checked out, only a clone,
and the unit's sources are discovered per commit rather than assumed.

## The defect, and it produced a good number

The first run of this reported **22 avoided of 36 — 61%**, the best figure in
this repository. It was wrong.

`scan --per-unit` prints two tables. The summary above the per-unit rows also
begins with the language name and also has a number in its fourth field:

```
rust       crate             1      362       1      362      ← summary
rust       e2f4aacdc70a   95cf...    362    src               ← per-unit
```

The extraction matched a row **by column position**, so it sometimes took the
summary and returned the literal word `crate` as the surface. A constant never
changes, so every byte change read as AVOIDED.

Two things about that are worth keeping:

**It failed in the flattering direction.** 015's lesson and 003's were about a
gate passing without reaching its own case; the usual tell is a suspiciously
clean PASS. Here the tell was a suspiciously GOOD number, and nothing in the
run complained. The word `crate` was sitting in the printed output of the first
run, in the column where a digest belongs, and the figure was plausible enough
to read past it.

**The fix is to match on content, not position.** `$2 ~ /^[0-9a-f]{12}$/` —
the digest is identified as a digest. A control ran before the rerun: the fixed
extraction returns `e2f4aacdc70a` where the old one returned `crate`.

## Run it

```bash
LANG_=rust bash experiments/048-the-replay-generalised/run.sh
```

`LANG_=kotlin` or `LANG_=swift` for the other arms, `FIXTURE=<repo>
SUBDIR=<dir>` to point it elsewhere, `WORK=<dir>` to run two at once. The
Kotlin arm costs about **68 minutes** — 66 commits at 62 seconds — and the
Swift arm needs the MSVC environment from 044.

The Rust arm takes about ten minutes, nearly all of it `git checkout` of a
6654-file repository rather than scanning.

## What this does not show

- **No cost.** Nothing compiles a dependent, and with 0 avoided there is
  nothing to price. `D < C(1 − R/S)` is untouched for Rust.
- **Kotlin's cost was under-quoted by half an hour.** 62 seconds was the
  compile measured by driving kotlinc directly; through the product it is 95,
  because hashing **3867** ABI class files one at a time adds ~20s. Kotlin's
  artifact is a tree rather than Swift's single text file, so that step is not
  free the way it is elsewhere. 66 commits came to ~104 minutes, not 68.
- **Neither replay touches a maintenance history.** The finding above says
  what these numbers are worth and what would be needed to better them: a
  mature tree in these languages, which this machine does not have.
- **One crate.** CircleAI's `rust/` is a single crate, so this measures one
  unit's history and not a graph. The `tests/` files, which Cargo compiles as
  their own crates, are excluded from the unit and were not replayed.
- **The public-body finding is three scans, not a sweep.** It shows that ONE
  public body edit moves the crate. It does not measure how many of the 36
  commits would have been avoided by a body-dropping route — that needs the
  route, which is the point.
- **`git checkout` dominates the clock**, so the ten minutes says nothing
  about what keying a crate costs.
