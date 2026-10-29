# Experiment 014 — is the build somebody waits for the status-quo build?

Toolchain: `clang 21.1.6`  |  Fixture: the `large` Collection, 49 units
Machine: i7-1165G7, 4 physical cores, 8 logical  |  `--jobs 8`
5 runs per point, median with a band

Plan 3 item A.

**Three findings, and the second one corrects a committed result.**

1. **Item A succeeds.** Deferring the derivation brings the cold build's wall
   time to **1708 ms (1408–2219)** against a status quo of **1380 ms
   (1163–1700)** — bands overlapping, so not measurably different. Eager is
   **3226 ms (2656–3604)**, which does not overlap either.
2. **Experiment 011's scenario verdicts were wrong, and this is worse news than
   item A is good.** Measured against a correct baseline, the header-change
   cases **lose**: a comment added to the shared header costs 1752 ms to decide
   against 1380 ms to just rebuild everything. 011 reported those cases paying
   by 1.3–1.6x, and that margin came from comparing against a bash loop.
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

```
  49 units compiled at --jobs 8, --policy compile
  1380 ms (median of 5, 1163-1700 ms)

  SCENARIO            POLICY    RECOG  COMPILE  DERIVED  WALL (min-max)       DEFERRED   TOTAL
  cold-empty-shelf    eager     0      49       49       3226 ms (2656-3604)  0 ms       3226 ms
  cold-empty-shelf    deferred  0      49       0        1708 ms (1408-2219)  1538 ms    3304 ms
  nothing-changed     eager     49     0        0        216 ms (213-232)     0 ms       216 ms
  nothing-changed     deferred  49     0        0        197 ms (191-253)     0 ms       197 ms
  comment-in-header   eager     49     0        49       1955 ms (1807-2276)  0 ms       1955 ms
  comment-in-header   deferred  49     0        49       1752 ms (1476-2073)  0 ms       1752 ms
  declaration-added   eager     49     0        49       1601 ms (1500-1879)  0 ms       1601 ms
  declaration-added   deferred  49     0        49       1753 ms (1547-2069)  0 ms       1753 ms
  struct-reordered    eager     41     8        49       2269 ms (2075-2522)  0 ms       2269 ms
  struct-reordered    deferred  41     8        49       2073 ms (1866-3097)  0 ms       2073 ms
```

### The cold build

**Deferred: 1708 ms (1408–2219) against a status quo of 1380 ms (1163–1700).**
The bands overlap, so at the precision this host supports the build somebody
waits for is the status-quo build. That is item A's claim and it is the strongest
form available here — not "equal", but "not measurably different".

**Eager: 3226 ms (2656–3604).** No overlap with the baseline, and 2.3x it.

**Total work is unchanged, and the result says so.** Deferred's TOTAL is 3304 ms
against eager's WALL of 3226 — the same work, in a different place. On a build
server that is free. On a laptop it is heat and battery, and
[gate 3](../../docs/BENCHMARKING.md) is the reason both columns are printed
rather than the flattering one.

### Nothing is given up

`RECOG` is identical between the policies on every warm row. The struct
reordering recognises 41 of 49 under both, which is exactly
[010](../010-native-interface-extraction/RESULT.md)'s measured ground truth — 8
units genuinely move. A policy that won the cold build by abandoning recognition
would have been worse than the problem, and this is the row that rules it out.

A no-change build is **197 ms against 1380** — 7x cheaper, and the honest
end-to-end figure. Worth separating from a number this project has been quoting:
[011](../011-when-to-derive/RESULT.md)'s 0.2% was the cost of *consulting* the
index. Recognising also means **restoring 49 objects to disk**, and that is most
of the 197 ms. Consulting is 0.2% of a compile; recognising is 14%.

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
  **134%** for the eager policy. And 62% was never comparable to 013's 90%
  either, because those measure different things: 90% is extraction *divided by*
  compiling, while a cold eager build does extraction *plus* compiling. The tax
  is roughly one plus the ratio.
- **"All six change scenarios cost less to decide than they avoid."** With a
  correct baseline the header-change cases **lose on this fixture**: 1752 ms to
  decide against 1380 ms to rebuild all 49 units. Deriving a key costs about
  what compiling one of these units costs, so spending 49 derivations to avoid
  49 compiles cannot win, and the overhead makes it a 27% loss.
- **"Pays above a 72% hit rate."** Derived from the same ratio and equally
  overstated.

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
expected. **The header-change case is a loss**, because deriving a key costs
about one compile of these units. No placement of that work fixes it — deferring
only helps where the derivation can be skipped entirely, and a header change is
exactly where it cannot. Two things could:

- **Share the parse** — item A', the clang plugin, where the key costs almost
  nothing because the compiler was parsing anyway. The ABI coupling that demoted
  it is still a real cost, and this result raises what it would buy.
- **Translation units of ordinary size.** These are five lines. The whole
  argument turns on derivation costing about one compile, which is true because
  compiling five lines costs about as much as parsing them. On a unit that
  compiles for a second, derivation is a fraction of it and every one of these
  rows flips. **This fixture cannot show that**, and item C — a real C tree — is
  where it would be shown.

## Three measurement defects, all in the harness

- **An `xargs` baseline.** The first version spawned one clang per unit with
  `xargs -P 8`, and deferred came out *faster* than the status quo. A policy
  that does strictly more work than compiling cannot be faster than compiling;
  the baseline was wrong, not the policy. Replaced with `--policy compile`.
- **Policy ordering.** The second version ran five eager builds and then five
  deferred ones. Deferred measured 1898 ms that way and 1708 ms when
  alternated, because four cores under sustained load throttle and the policy
  measured second inherits a hotter machine.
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

`RUNS=5`, `JOBS=8` by default. Needs `cargo build --release`, `clang`, an MSVC
toolset and a Windows SDK. Run it on a quiet machine.
