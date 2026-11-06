# Experiment 038 — wiring the own-parse key into the build

Fixture: `https://github.com/libuv/libuv` at `33395d14`, the last 8 first-parent
commits, 35 units
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158) for the objects, `librarian
cc` for the keys, Ubuntu 24.04 under WSL 2
Harness: [020](../020-replay-measured/measure.py)'s replay, `DERIVE=own-parse`
— both correctness gates unchanged

[VERDICT-6](../../docs/VERDICT-6.md) ended by naming the next step as wiring
rather than measurement:

> **Wire [032](../032-key-from-our-own-parse/RESULT.md)'s key into `build-c`
> and run [037](../037-the-replay-on-linux/RESULT.md) again.** One compiler
> process produces the object and the key together, at 1.2–4.1% of a compile,
> against a bar of 74.8%. … Nothing about that step is a question about the
> world; it is a question about this repository.

**That sentence was wrong in two ways, and the code is now written, so both are
measured rather than argued.**

## What was wired

`librarian build-c` takes two new arguments, and `librarian cc` gained one:

| | |
| --- | --- |
| `--derive ast-json\|own-parse` | which parser answers *what does this unit use*. The default is the route every experiment before this one measured. |
| `--key-isystem <dir>` | our compiler's system include path, repeatable. Declared, never discovered: `src/cc/sysinclude.sh` reads it out of the driver standing next to us, and it goes into the key, because a different `stddef.h` is a different compilation. |
| `--policy published` | derive the key as a **by-product** of compiling, with our own compiler, and never speculatively. |
| `cc --publish-key` | compute the key and hand it back, writing no file. |

`interface::own_parse` calls `cc::driver::run_capturing` **in process** — no
second process, no JSON, and no file round trip. That is the whole claim
[030](../030-publish-cost/RESULT.md) and [031](../031-clang-plugin/RESULT.md)
chased through a 941 MB build of LLVM, and here it is a function call.

## The first way the verdict was wrong: 1.2–4.1% is the marginal walk, not a derivation

032 timed `publish::compute_with` from inside a compile that was happening
anyway. That is the cost of a **walk** over a tree the compile already built.
The inequality `D < C(1 − R/S)` is about a different quantity: what it costs to
find out whether a unit needs compiling, **before** deciding to compile it.
That one pays for a parse.

Measured on the release binary, best of three, warmed:

| unit | KB | our compile | our parse | the walk | walk ÷ compile |
| --- | --- | --- | --- | --- | --- |
| `idna.c` | 13 | 151 ms | 146 ms | 3.5 ms | 2.3% |
| `timer.c` | 5 | 162 ms | 150 ms | 4.1 ms | 2.6% |
| `fs-poll.c` | 8 | 183 ms | 197 ms | 8.0 ms | 4.4% |
| `unix/core.c` | 52 | 232 ms | 223 ms | 26.7 ms | 11.5% |
| `unix/linux.c` | 75 | 217 ms | 195 ms | 8.2 ms | 3.8% |

**Our parse is 93–109% of our own compile.** Our compiler has almost no back
end to speak of in cost terms, so a derivation that only answers a question
costs about what the compile it is avoiding costs. 032's figure survives as
what it always was — the marginal cost of a walk, 2.3–11.5% here on a release
build against 1.2–4.1% on the debug build 032 measured — and it is **not** a
`D` that can be put in the inequality.

Which gives the design its shape, and it is not the one the verdict assumed:

- **`--policy published`** never spends a parse on a question. The cheap
  fingerprint recognises, or the unit is compiled and its key falls out of the
  same parse. Overhead 2–11%; recognition only where the fingerprint hits.
- **`--derive own-parse`** with the existing policies does spend one, and what
  it is weighed against is the *other* compiler's compile: our parse against
  clang's `-O3` is **67% on a 75 KB unit and 132–261% on the smaller ones**.

## The second way it was wrong: the surface is not the unit

Wired up and pointed at real history, the replay's byte gate failed on the
first run: **49 units served from the shelf whose objects would have differed.**

`publish::compute_with` hashes the published declarations a unit **uses** and
the macros it expanded. It does not hash the unit's own declarations — the
closure loop skips every row with `is_unit` set — because its question is
*what surface does this unit depend on*. For 032's gate, which mutates
headers, that is the right question and the clean sheet was real. As a **unit
key** it has a hole the size of the unit: edit a function body in the `.c`
file and the surface it uses has not moved at all.

The AST-JSON route never had this hole, because `UnitView::own` hashes the
unit's own declarations as a separate input. Fixed by putting the unit's own
bytes into the identity, which is cruder than hashing its declarations — a
comment in a `.c` file now moves the key where the AST-JSON route's would not
— and sound, which comes first.

## The third defect, which the subset gate found and which was a design error

With that fixed, the other gate failed: **identity rebuilt 26 units the
timestamp rule would have left alone.**

The first wiring recorded *nothing* for a unit our compiler could not describe,
reasoning that a unit with no key can never be wrongly recognised. True, and
beside the point: with no fingerprint recorded, that unit is compiled on
**every** build, including the commits where it is not stale. Being unable to
answer cheaply is not a licence to answer expensively for ever. Such a unit now
falls back to the AST-JSON route, and `build-c` prints `fellback` with the
count and the reason, so a result attributed to one route cannot quietly have
been produced by the other.

**Three of libuv's 35 units need that fallback**: `async.c`, `tty.c` and
`uv-common.c` reach C11 atomics through clang's own `stdatomic.h`, which
expands to `__c11_atomic_fetch_and`, `__c11_atomic_compare_exchange_strong`
and `__c11_atomic_compare_exchange_weak`. Those are clang builtins and this
compiler does not implement them.

## What failed first, and it is still the finding

| the 8-commit replay | timestamp rule | identity, own-parse |
| --- | --- | --- |
| unit rebuilds | 57 | **8** |
| objects that actually moved | — | **10** |
| subset gate | — | **PASS** |
| byte gate | — | **FAIL, 4 units** |

**Ten objects moved and identity rebuilt eight.** The arithmetic says it before
the gate does: `ours, waste -2 of 8` is a negative waste, which is only
possible if an object moved that identity did not rebuild.

The commit is `9bfe869b`, and it edits **`src/queue.h` — ten `static inline`
functions**:

```c
static inline void uv__queue_init(struct uv__queue* q) {
  q->next = q;
  q->prev = q;
}
```

`publish::render_row` renders an object-like declaration as its storage class
and its type:

```rust
RowKind::Object => format!("{}{}", r.storage, types.render_for_key(r.ty)),
```

So `uv__queue_init` renders the same whatever its body says. **A function
defined in a header carries its body into every unit that includes it**, and
the published key does not cover the body, so editing one moves every
includer's object and no includer's key. Four units were served stale, and they
stay stale — the gate recompiles every recognised unit on every later commit,
so the same four are reported again on each of the next six, which is where 28
comes from.

The closure is not the cause and that was checked rather than assumed: our
preprocessor's project-file list agrees with clang's `-MM` **exactly** on
`core.c`, `stream.c`, `fs-poll.c` and `process.c`. The fingerprint is covering
the right files; the key is describing the wrong thing.

**No cost figure was reported from that run.** A ratio for a route with a
known missed change would be a false PASS, and this repository has a rule
about those. The replay ran over 8 commits to find the defect and stopped
there rather than over 100 to produce a number. The next section is what
fixing it took.

## Resolved, and the fix was in the compiler rather than in the key

**Both gates now pass.** The 8-commit replay: 57 stale, identity rebuilt 12,
10 objects moved, **233 units served from the shelf and every one of them
byte-identical**, nothing rebuilt that the timestamp rule would have skipped.

Three changes, in the order the evidence demanded them.

### The body is in the key, and so is what the body calls

`render_row` now carries a digest of the definition's body tokens — tokens, so
a comment inside a body does not move it and reindenting does not either. That
alone took M8 from 40 objects moved and 0 keys to 40 and 11, and left **29
missed**.

The remaining 29 were a second mechanism: the closure is seeded from the WORDS
IN A RENDERING, and a hex digest contains no identifiers, so a unit that
reaches `uv__queue_empty` through `uv__queue_move` cited neither. The body's
own identifiers now travel with the row and seed the closure — in the closure
only, never in the rendering, because in the rendering they would move a key
when a body was reformatted.

### And the real cause: the key cannot be more precise than the compiler's dead-code elimination

Even with both of those, M8 still missed 29 — and the unit that proved why was
`pipe.c`, which **never reaches `uv__queue_empty` at all**: not directly, not
through `uv__queue_move`, not through a macro. Its object moved anyway.

**Because this compiler emitted every `static` function defined in every header
it read, used or not.** A real compiler discards them. So any edit to any
inline body in any header changed every object that included it, and no key
over *what a unit uses* could ever track that — the objects did not depend on
what the unit used.

`x86::generate` now emits a definition only when something reachable refers to
it: external linkage always, plus everything the unit's own file writes, plus
every label a global's initialiser points at, plus every identifier-like word
in file-scope assembly, closed to a fixed point over what each emitted body
mentions. Conservative in the only direction that matters — an extra function
in an object is bytes, a missing one is a link failure.

| | |
| --- | --- |
| `libuv.a` before | **681,410 bytes** |
| `libuv.a` after | **571,090 bytes** |
| dead code that was being emitted | **110,320 bytes, 16%** |

gcc's build of the same 35 units is 495,290 bytes, so this moved us from 1.38x
its size to 1.15x. **The dead code was a defect in its own right**, and it was
invisible until a key tried to be more precise than it.

### M8, the mutation that was missing

[032](../032-key-from-our-own-parse/RESULT.md)'s gate has an eighth mutation
now: edit `uv__queue_empty`'s body in `src/queue.h` so it compares against
`prev` instead of `next` — the same signature, the same storage class, the
same types, different code in every unit that calls it.

| mutation | object+key | neither | **missed** | wasted |
| --- | --- | --- | --- | --- |
| M1 an unused declaration added | 0 | 44 | **0** | 0 |
| M2 a field added to `uv_buf_t` | 5 | 31 | **0** | 7 |
| M3 an enum constant's value | 1 | 43 | **0** | 0 |
| M4 a comment added | 0 | 44 | **0** | 0 |
| M5 `uv_run`'s return type | 0 | 43 | **0** | 0 |
| M6 a called function's parameter | 13 | 30 | **0** | 0 |
| M7 a macro's body | 10 | 34 | **0** | 0 |
| **M8 an inline function's body** | **11** | **33** | **0** | **0** |

Eleven units use `uv__queue_empty` and their keys moved with their objects;
thirty-three do not and nothing moved, because their objects no longer contain
code they never call.

**032's cost table was also measured against a debug binary.** Its harness
defaulted to `/tmp/librarian-target/debug/librarian`, where a compile of
`idna.c` takes 810–2465 ms against **151 ms** for the same work in a release
build. The walk is nearly the same in either, so the published 1.2–4.1%
becomes **2.3–11.5%** once the denominator is a real compile. The harness
defaults to the release binary now and prints a warning if it is handed a
debug one.

### Clang's spelling of the atomics

The three units that fell back — `async.c`, `tty.c`, `uv-common.c` — reach C11
atomics through **clang's own** `<stdatomic.h>`, which is written in
`__c11_atomic_fetch_and` and `__c11_atomic_compare_exchange_strong` where
gcc's is written in `__atomic_fetch_and`. The codegen behind them already
existed: `lock xadd`, `lock cmpxchg`, `xchg`. Only the spellings were missing,
and they map onto gcc's `_n` forms, which take values rather than pointers.

All five of the units checked now key, and **all 35 of libuv's Linux units
key**. The fences are deliberately **not** implemented and still fail as
undeclared identifiers: a fence this compiler silently dropped would be a
wrong answer on a weakly ordered machine, which is the rule
`__attribute__((mode))` is already refused under.

### The gate for all three

| | |
| --- | --- |
| unit tests | **218 pass** |
| libuv's Linux units | **35 of 35 compile** |
| libuv's own suite, our library | **426 passed, 57 failed, 1 timed out** |
| the same suite, gcc's library | **426 passed, 57 failed, 1 timed out** |
| tests failing under one library and not the other | **none** |

Those are [033](../033-libuv-built-and-tested/RESULT.md)'s published figures,
unchanged, after a change to dead-code elimination and a change to the
atomics. One run of four flagged `spawn_exercise_sigchld_issue` as failing only
under our library and the other three did not, and gcc's own arm varied by one
test across runs too — it is a SIGCHLD timing test, and four runs is not enough
to call it either way, which is why it is written down rather than dropped.

## What this changes

- **VERDICT-6's closing claim does not stand.** It said two routes clear the
  bar and the remaining work is an architecture decision. The own-parse route's
  1.2–4.1% is the marginal walk inside a compile our compiler performs, and as
  a *deciding* derivation it is 93–109% of our own compile or 67–261% of
  clang's. The verdict is corrected rather than left standing with a figure
  that reads better than the measurement.
- **The route is in `src/` and it is not correct yet.** `build-c` warns, by
  name, on every run that uses it. The fix is compiler work in `publish.rs` —
  a declaration defined in a header needs its body in its rendering — and it
  needs its own gate: 032's seven mutations plus one that edits an inline
  body, which none of them does.
- **`--policy published` is the configuration the economics favour** and it is
  untested on real history, because 020's byte gate recompiles with the
  toolchain named on the command line and under that policy the objects are
  **ours**. Measuring it needs a replay where both arms use our compiler, which
  is a different harness and a different experiment.

## The lever that is left, and it is sized

Our parse is 93–109% of our own compile, and now it is clear where that goes:

| unit | KB | preprocess | parse | **the shared headers' share** |
| --- | --- | --- | --- | --- |
| `idna.c` | 13 | 118 ms | 129 ms | **102%** |
| `timer.c` | 5 | 115 ms | 126 ms | **105%** |
| `fs-poll.c` | 8 | 123 ms | 134 ms | **99%** |
| `unix/core.c` | 52 | 142 ms | 151 ms | **87%** |
| `unix/linux.c` | 75 | 145 ms | 162 ms | **81%** |

The floor — `uv.h`, `uv-common.h` and `unix/internal.h` and nothing else — is
**132 ms**, against whole units of 126–162 ms. **81% to 105% of every
derivation is work every other unit in the same build has already done**, and
preprocessing is roughly 90% of the parse; the parser proper is 10–15 ms.

This is [017](../017-parse-against-compile/RESULT.md)'s finding reproduced on
our own compiler against glibc: 88–94% there was `windows.h`, 81–105% here is
libuv's and glibc's headers together. 017's conclusion was that unit size
cannot amortise a cost that does not scale with the unit. The other half of
that sentence is the opportunity: **a cost every unit repeats can be amortised
across the units of one build**, and `build-c` already runs them in one
process.

Lexing is context-free — a file's preprocessing tokens depend only on its
bytes — so a cache from path to token stream is sound in a way a cache of
expanded output would not be. That is the shape, it is not built, and the size
of the win is a projection until it is.

## What this does not show

- **No 100-commit replay and no cost ratio**, for the reason above.
- **No `published` replay**, for the reason above.
- **Nothing about C++**, which our compiler does not parse at all.
- **The `fellback` units are keyed by the old route**, so even a corrected
  own-parse figure would be 32 of 35 units own-parse and 3 AST-JSON until the
  atomic builtins exist.
- **One machine, and the timings here are a decomposition rather than a
  measurement of a build.** 025's floor applies: cells under about 100 ms are
  inside this machine's resolution, and the walk column is 3.5–26.7 ms, which
  is why it is taken from the compiler's own in-process clock and not from a
  wall clock.

## Run it

```bash
DERIVE=own-parse COMMITS=8 bash experiments/037-the-replay-on-linux/run.sh
```

The replay harness, with the route switched. `DERIVE=ast-json` is the default
and reproduces 037. The smoke tests for both new paths are
`--policy published` and `--policy deferred --derive own-parse` against three
libuv units, and the one that matters is a comment added to a shared header:
`published` recompiles all three, because the fingerprint covers the header's
bytes; `deferred --derive own-parse` recognises all three, because it derives
and the key has not moved. That is the trade the two policies are, in four
lines of output.
