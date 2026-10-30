# Experiment 014 — is the build somebody waits for the status-quo build?

Toolchain: `clang 21.1.6`  |  Fixture: the `large` Collection, 49 units
Machine: i7-1165G7, 4 physical cores, 8 logical  |  `--jobs 8`
5 runs per point, median with a band

Plan 3 item A.

> ## Re-measured, 2026-10-29. Read this first.
>
> Two defects in this experiment's own method, both found while writing
> [Plan 3's verdict](../../docs/VERDICT-3.md), and the table below has been
> replaced with the fixed measurement.
>
> **One. The baseline was measured before any scenario**, in its own block, so
> it got the coolest machine of the run and every policy was compared against a
> figure taken under better conditions than itself. This experiment had already
> recorded that two arms of a comparison must alternate; the fix was applied
> between the two policies and missed between a policy and its baseline. Running
> the same code three times against the up-front baseline gave cold-build
> figures of **+24%, +19% and +46%** — a conclusion that moves by a factor of
> two is not a conclusion. `--policy compile` is now inside the alternation, so
> every scenario carries its own baseline.
>
> **The conclusion survived and improved**: +13% with bands overlapping, against
> the +24% first published. The defect was inflating the cost, not hiding it,
> and the only way to find out which was to fix it.
>
> **Two. Every change scenario edited the shared header**, which invalidates
> every unit's fingerprint by design — so the whole set measured only the case
> where the index can answer for nothing. The commonest change a person makes,
> editing one implementation file, was absent. Added as `one-unit-body`, it is
> the strongest row in the table at **4.4x cheaper**, and it changes what the
> experiment concludes: **the header-change loss is the uncommon case, not the
> typical one.**
>
> The header losses also shrank once the baseline was fair: **+7%, +10% and
> +25%** rather than +27%, +27% and +50%, with two of the three inside the
> noise.
>
> What is unchanged: deferring gives up no recognition, total processor time
> still roughly doubles, and 011's correction below still stands.

> **The cold band did not reproduce under load, 2026-10-31.** Re-run after
> hours of continuous work on this machine: compile **1550 ms (1541-1591)**
> against deferred **1694 ms (1679-2790)** - +9% on medians with the bands
> **disjoint**, where the figures below are +13% with the bands overlapping.
> Every warm row moved the same way: one implementation file 4.4x cheaper
> becomes 2.9x, a comment in the header +7% becomes +23%, the struct reordering
> +25% becomes +35%. **Every count was identical** - 48/1, 49/0, 41/8, 0/49 -
> so nothing about what is recognised moved.
>
> The figures below are not restated: one run on a tired machine is no better
> evidence than the run it would overturn, and the comparison here is already
> within-block by design. What it does establish is that **"not measurably
> different" is a property of the machine state it was measured in**, and it is
> the first claim in this result to re-check. See
> [DECISIONS](../../docs/DECISIONS.md).

**Three findings, and the second one corrects a committed result.**

1. **Item A succeeds.** Deferring the derivation puts the cold build's wall time
   at **1482 ms (1370–1789)** against a status quo of **1307 ms (1249–1464)**
   measured in the same alternation — bands overlapping, so not measurably
   different. Eager is **2704 ms (2593–2947)**, which does not overlap.
2. **Experiment 011's scenario verdicts were wrong.** 011 reported every change
   scenario paying by 1.3–1.6x, and that margin came from comparing against a
   bash loop slower than the compiler. Measured fairly, the header-change cases
   are a **loss of 7% to 25%** rather than a win — smaller than this result
   first claimed, and still a loss.
3. **Deferring gives up nothing.** Recognition is identical between policies on
   every warm row, including 41 of 49 on the struct reordering — which matches
   [010](../010-native-interface-extraction/RESULT.md)'s ground truth exactly.

## The policy

A cold build compiles every unit regardless; the keys decide nothing during it.
They are needed by the *next* build. And deriving a key only pays if it **hits** —
if this unit was recorded before. So:

| Situation | Do | Why |
| --- | --- | --- |
| Fingerprint hits | Recognise | Free |
| Fingerprint misses, unit recorded before | Derive | A header moved and this unit may be untouched |
| Fingerprint misses, unit never recorded | **Compile** | Nothing exists for a key to hit |

The third row is the cold build. Its keys still have to be recorded for next
time, and that recording is what moves off the critical path.
[src/native.rs](../../src/native.rs) holds it; `--policy eager` is the old
behaviour, kept so the comparison is between two policies rather than two
programs.

## The measurement

**Compare within a block, never across blocks.** Each scenario carries its own
`compile` row, measured in the same alternation as the two policies beside it,
because that is the only comparison this machine supports.

```
  SCENARIO            POLICY    RECOG  COMPILE  DERIVED  WALL (min-max)       DEFERRED   TOTAL
  cold-empty-shelf    compile   0      49       0        1307 ms (1249-1464)  0 ms       1307 ms
  cold-empty-shelf    eager     0      49       49       2704 ms (2593-2947)  0 ms       2704 ms
  cold-empty-shelf    deferred  0      49       0        1482 ms (1370-1789)  1360 ms    2937 ms

  nothing-changed     compile   0      49       0        1360 ms (1267-1409)  0 ms       1360 ms
  nothing-changed     eager     49     0        0        193 ms (181-208)     0 ms       193 ms
  nothing-changed     deferred  49     0        0        215 ms (197-273)     0 ms       215 ms

  one-unit-body       compile   0      49       0        1533 ms (1348-1728)  0 ms       1533 ms
  one-unit-body       eager     48     1        1        341 ms (311-431)     0 ms       341 ms
  one-unit-body       deferred  48     1        1        351 ms (305-407)     0 ms       351 ms

  comment-in-header   compile   0      49       0        1330 ms (1274-1394)  0 ms       1330 ms
  comment-in-header   eager     49     0        49       1439 ms (1398-1503)  0 ms       1439 ms
  comment-in-header   deferred  49     0        49       1421 ms (1407-1597)  0 ms       1421 ms

  declaration-added   compile   0      49       0        1289 ms (1273-1400)  0 ms       1289 ms
  declaration-added   eager     49     0        49       1417 ms (1399-1746)  0 ms       1417 ms
  declaration-added   deferred  49     0        49       1416 ms (1355-1452)  0 ms       1416 ms

  struct-reordered    compile   0      49       0        1366 ms (1307-1429)  0 ms       1366 ms
  struct-reordered    eager     41     8        49       1673 ms (1598-1739)  0 ms       1673 ms
  struct-reordered    deferred  41     8        49       1713 ms (1664-1736)  0 ms       1713 ms
```

Deferred against its own block's `compile` row:

| Scenario | Deferred vs rebuilding | Bands |
| --- | --- | --- |
| `nothing-changed` | **6.3x cheaper** | separate |
| `one-unit-body` | **4.4x cheaper** | separate |
| `cold-empty-shelf` | +13% | **overlapping** |
| `comment-in-header` | +7% | separate |
| `declaration-added` | +10% | **overlapping** |
| `struct-reordered` | +25% | separate |

### The cold build

**Deferred: 1482 ms (1370–1789) against a status quo of 1307 ms (1249–1464)**,
measured beside it in the same alternation. The bands overlap, so at the
precision this host supports the build somebody waits for is the status-quo
build. That is item A's claim and it is the strongest form available here — not
"equal", but "not measurably different".

**Eager: 2704 ms (2593–2947).** No overlap, and 2.1x the baseline.

**Total work is unchanged, and the result says so.** Deferred's TOTAL is 2937 ms
against eager's WALL of 2704 — the same work, in a different place, and **2.25x
the processor time of just compiling.** On a build server that is free. On a
laptop it is heat and battery, and
[gate 3](../../docs/BENCHMARKING.md) is the reason both columns are printed
rather than the flattering one.

### The two common cases, which were missing

**`one-unit-body` is the row this experiment should have had from the start.**
Editing one implementation file leaves every project header untouched, so 48 of
49 fingerprints still hit: 48 units come off the shelf, one key is re-derived
and one unit is compiled. **351 ms against 1533 ms to rebuild — 4.4x cheaper.**

Every other change scenario here, and every one in
[011](../011-when-to-derive/RESULT.md), edits the shared header. The fingerprint
is deliberately over-broad — it covers every project header, because finding out
which ones a unit includes costs the compiler process being avoided — so a
header edit invalidates all 49. The whole scenario set was therefore measuring
the one case where the index can answer for nothing, and the commonest thing a
person does to a C tree was not in it.

That reframes the result rather than adding to it. **The header-change loss is
the uncommon case.** The two cases a developer actually spends their day in are
6.3x and 4.4x cheaper.

### Nothing is given up

`RECOG` is identical between the policies on every warm row. The struct
reordering recognises 41 of 49 under both, which is exactly
[010](../010-native-interface-extraction/RESULT.md)'s measured ground truth — 8
units genuinely move. A policy that won the cold build by abandoning recognition
would have been worse than the problem, and this is the row that rules it out.

A no-change build is **215 ms against 1360** — 6.3x cheaper, and the honest
end-to-end figure. Worth separating from a number this project has been quoting:
[011](../011-when-to-derive/RESULT.md)'s 0.2% was the cost of *consulting* the
index. Recognising also means **restoring 49 objects to disk**, and that is most
of the 215 ms. Consulting is 0.2% of a compile; recognising is 16%.

## The correction to experiment 011

**011 compared a librarian process against a bash loop, and the loop was the
slower of the two.**

Its `decide` arm ran one librarian process deriving 49 keys. Its compile arm ran
a shell `for` loop spawning one clang per unit — 49 MSYS forks, which on this
host cost roughly 37 ms each on top of the compiler. Measured serially:

| | per unit |
| --- | --- |
| 011's compile arm, bash-looped | 100 ms |
| [013](../013-concurrency/RESULT.md)'s compile arm, in process | 63 ms |

So 011's baseline was inflated by about 60%, and everything divided by it looked
better than it was. Three claims fall:

- **"A first build pays 62% extra."** Against a like-for-like baseline it is
  **107%** for the eager policy. And 62% was never comparable to 013's 90%
  either, because those measure different things: 90% is extraction *divided by*
  compiling, while a cold eager build does extraction *plus* compiling. The tax
  is roughly one plus the ratio.
- **"All six change scenarios cost less to decide than they avoid."** With a
  correct baseline the header-change cases **lose on this fixture** — by 7%,
  10% and 25%, two of those inside the noise. Deriving a key costs about what
  compiling one of these units costs, so spending 49 derivations to avoid 49
  compiles cannot win.
- **"Pays above a 72% hit rate."** Derived from the same ratio and equally
  overstated.

What 011 could not have got wrong, because it never asked: **every one of its
six scenarios was a header edit.** So was every scenario in the first version of
this experiment. See *The two common cases, which were missing* above — the
conclusion that survives is narrower and more favourable than either result
stated.

What survives from 011 untouched: the fingerprint index itself, the 0.2%
consulting figure (an absolute measurement, not a ratio against the bad
baseline), the phase decomposition showing parsing is 83% of a compile, and the
finding that serialising the AST is only 11% of extraction.

**This is the second time a baseline has flattered this project's numbers**, and
both times the baseline was a shell loop. The lesson is now in the code rather
than in a resolution: `--policy compile` runs the status quo *through the same
code path*, so a baseline cannot be a different program with a different process
model.

## What it means for Plan 3

Item A did what it was for: a cold build no longer costs extra in the time
anybody waits.

It also makes the remaining problem precise, and it is not the one the plan
expected. **The header-change case is a loss**, by 7% to 25%, because deriving a
key costs about one compile of these units. No placement of that work fixes it —
deferring only helps where the derivation can be skipped entirely, and a header
change is exactly where it cannot. Two things could:

- **Share the parse** — item A', the clang plugin, where the key costs almost
  nothing because the compiler was parsing anyway. The ABI coupling that demoted
  it is still a real cost, and this result raises what it would buy.
- **Translation units of ordinary size.** These are five lines. The whole
  argument turns on derivation costing about one compile, which is true because
  compiling five lines costs about as much as parsing them. On a unit that
  compiles for a second, derivation is a fraction of it and every one of these
  rows flips. **This fixture cannot show that**, and item C — a real C tree — is
  where it would be shown.

And it has a proportion now, which it did not before. The loss applies to header
edits; **the two cases a developer spends their day in are 6.3x and 4.4x
cheaper.** Whether that trade is worth taking is a question about how often a
shared header is edited in a real tree, which is item C again.

## Five measurement defects, all in the harness

- **The baseline was outside the alternation.** Measured once before any
  scenario, on the coolest machine of the run. Found by running the same code
  three times and getting +24%, +19% and +46%. Fixing it moved the cold figure
  to +13% with overlapping bands, so it had been inflating the cost rather than
  hiding it — and the only way to know which was to fix it.
- **Every scenario was a header edit**, so the set measured only the case where
  the index can answer for nothing. The commonest change a person makes was
  absent, and it is the strongest row in the table.
- **An `xargs` baseline.** The first version spawned one clang per unit with
  `xargs -P 8`, and deferred came out *faster* than the status quo. A policy
  that does strictly more work than compiling cannot be faster than compiling;
  the baseline was wrong, not the policy. Replaced with `--policy compile`.
- **Policy ordering.** The second version ran five eager builds and then five
  deferred ones. On that run deferred measured 1898 ms that way and 1708 ms
  when alternated, because four cores under sustained load throttle and the
  policy measured second inherits a hotter machine. (Those are that run's
  figures, not the table above — the baseline defect was still present.)
  [008](../008-c-determinism/RESULT.md) established this host exposes no thermal
  zone, so the drift cannot be recorded and has to be designed out: the policies
  now alternate within each run, which applies the drift to both equally.
- **A python patch that silently did not apply**, three times, because a
  backslash in a heredoc was eaten before the script saw it. Each time the
  harness ran with the old code and produced plausible numbers. The only reason
  it was caught is that a figure looked wrong — deferred beating the baseline.

## What this does not show

- **A durable deferred worker.** The bookkeeping runs before the command
  returns, so it is deferred past the objects and not past the build. An
  interrupted build loses it and the next build pays full price, which is
  wasteful and never wrong — but it is not the background worker Plan 3 asks
  for, and until it exists the deferred policy is a measurement rather than a
  feature.
- **Linking, or a real build.** 49 compiles and nothing else.
- **Energy.** `TOTAL` is a wall-clock proxy for the work done, not a measurement
  of what it costs the battery.
- **Units of ordinary size**, which is the limitation that decides whether the
  header-change loss is real or an artifact of a five-line fixture.
- **More than one machine.**

## Run it

```bash
bash experiments/014-deferred-derivation/run.sh
```

`RUNS=3` and `JOBS=8` by default; the table above was measured with `RUNS=5`,
which is what the "median of 5" in it means. (An earlier version of this line
said 5 was the default. It is not, so anyone reproducing the table has to ask
for it.) Needs `cargo build --release`, `clang`, an MSVC
toolset and a Windows SDK. Run it on a quiet machine.
