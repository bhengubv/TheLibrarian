# Experiment 028 — what discarding the unread JSON can save

Fixture: `https://github.com/libuv/libuv` at `33395d14`, AST dumps of
`src/fs-poll.c` (27 MB) and `src/unix/linux.c` (48 MB)
Toolchain: AOSP prebuilt `clang 21.0.0` (r574158), Ubuntu 24.04.4 under WSL 2
Best of 5 per arm, scan and build alternating

[Plan 5](../../docs/PLAN-5.md) item B. It proposes streaming the AST dump and
**discarding** the declarations that are not the project's — 90% of them on
Windows, 75% on Linux — instead of building them and throwing them away.
[021](../021-derivation-phases/RESULT.md) priced it at **161–209%** of a compile.

## The answer: at most 34% of the read-back, so 228–266% of a compile

| | `fs-poll.c` | `unix/linux.c` |
| --- | --- | --- |
| dump | 27 MB | 48.2 MB |
| JSON objects | — | 315,463 |
| top-level declarations | — | 24,603 |
| scan only | 31 ms | 55 ms |
| scan + per-node allocation | 47 ms | 84 ms |
| **the scan is** | **66%** | **66%** |
| **so discarding can remove at most** | **34%** | **34%** |

**A streaming parser cannot avoid the scan.** To skip a subtree it has to find
where the subtree ends, and finding the end means looking at every byte in
between. What it saves is *building* the discarded nodes, and that is a third of
the read-back, not all of it.

Two dumps of very different sizes give the same 66%, which is what makes it
usable as a bound rather than a sample.

Carried through the shares the other experiments measured:

| | read-back share | item B removes | derivation after |
| --- | --- | --- | --- |
| Windows ([021](../021-derivation-phases/RESULT.md)) | 44.5% of a derivation | 0.34 × 44.5% = **15.1%** | 268.8% → **≈228%** of a compile |
| Linux ([022](../022-linux-derivation/RESULT.md)) | 33.8% | 0.34 × 33.8% = **11.5%** | 300.6% → **≈266%** |

**Against the 77.1% bar, item B is not close.** 021 priced it at 161–209%
because it assumed 90% of the read-back could go; the scan floor says a third
can. The real ceiling is **228–266%**.

And nothing else moves: the compiler still serialises the whole dump, because
`-ast-dump=json` has no filter. That is the cost
[026](../026-native-extractor/RESULT.md)'s extractor avoids by not using JSON at
all.

## 021's route arithmetic is now 0 for 4, and every error favoured us

| prediction | measured | direction |
| --- | --- | --- |
| the plugin route at 49–62% of a compile | **46–91%** ([026](../026-native-extractor/RESULT.md)) | optimistic on the typical unit |
| parallelism explains 014's noise floor | ordering **inverted** under alternation ([025](../025-machine-resolution/RESULT.md)) | withdrawn |
| a precompiled header reduces the loss | **raises** the ratio 80% → 94% ([027](../027-precompiled-header/RESULT.md)) | optimistic |
| item B at 161–209% | **228–266%** | optimistic |

Four predictions from the same decomposition, four wrong, and **three of the
four in the project's own favour.** The decomposition itself is sound — 021's
four shares are measured and they reconcile — but the step from shares to
"what a route would cost" has a systematic bias, and the bias points the way
every other error in this sequence has pointed.

That is worth more than item B's answer: **a route priced by arithmetic on
measured shares is a hypothesis, and this one has never once been right.**

## What this does not show

- **`src/json.rs`**, which is the parser that would actually change. This is C,
  so the absolute times do not carry across languages. The **ratio** of scanning
  to building does, because both parsers scan the same bytes and both allocate
  per node, and the ratio is what bounds the saving.
- **A real streaming implementation.** The build arm models allocation only —
  one string copy per key and per string value — where a real parser also
  builds maps and vectors. So it is a *floor* on the build cost, which makes
  34% an **over-estimate** of item B's ceiling, and the figures above
  correspondingly generous.
- **The serialisation.** 021 measured writing the AST out at 25.7% of a
  derivation on Windows and 51.8% on Linux. Item B touches none of it.
- **A floor.** Best-of-5 per arm on a machine 025 measured at 21–129% spread,
  though two dumps agreeing to the percentage point on 66% is stronger than
  either run alone.

## Run it

```bash
bash experiments/028-discard-unread/run.sh
```

Inside WSL, or on any Linux with a clang and `gcc`. Override `P`, `SRC`, `OUT`
or `RUNS`. It holds a run lock, installs nothing, reads the toolchain and libuv
read-only, and writes only under `/tmp`.

The two arms must agree on the object and declaration counts or the run aborts:
they are meant to be two measurements of one document, and a scan that skipped
a brace inside a string literal would be both faster and wrong.
