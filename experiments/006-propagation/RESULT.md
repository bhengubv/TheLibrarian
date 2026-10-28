# Experiment 006 — does the rebuild stop at the interface boundary?

> **Timings superseded, 2026-10-28.** The figures below are single runs per
> pattern, and the recognition figures were dominated by two `dotnet --version`
> subprocess calls per project. Recognising this two-project tree costs
> **7.0 ms**, not ~370 ms; compiling it has a median of 10.2 s with a spread of
> 131% of that median. The result — six of nine ripples stop, with no
> disagreement against experiment 001's control — is a comparison of hashes and
> is unaffected. See [experiment 007](../007-variance/RESULT.md).

Toolchain: `dotnet 10.0.401`  |  Target: net10.0  |  Configuration: Release
Machine Description: `4b84a1069fe3`

Experiment 001 established which changes to a project leave its interface
byte-identical. Experiment 002 found that 16 of 29 real commits to a real
project were changes of that kind. Neither of them built a *dependent*, so
neither could say whether any work was actually avoided — 001 compared hashes
and 002 counted commits.

This one builds a dependent. `App` cites `Library`. For each change pattern:
is App recognised, or is it rebuilt?

```
=== Gate: an unchanged tree is recognised ===
  Library publishes  015df33c6b9b
  App identity       384fd8d1bfaf
  second run         2 of 2 works recognised
  App still runs     ok

=== Change patterns ===
  CHANGE             LIB PUBLISHES  LIB         APP         APP MS  RIPPLE
  01-comment         015df33c6b9b   built       RECOGNISED  357     stopped
  02-formatting      015df33c6b9b   built       RECOGNISED  346     stopped
  03-body            015df33c6b9b   built       RECOGNISED  376     stopped
  04-body-other      015df33c6b9b   built       RECOGNISED  369     stopped
  05-private-member  015df33c6b9b   built       RECOGNISED  385     stopped
  06-internal-type   82d26aff2b5a   built       built       5543    propagated
  07-doc-comment     015df33c6b9b   built       RECOGNISED  461     stopped
  08-new-public      ef8573ef7cd5   built       built       6044    propagated
  09-signature       260516867480   built       built       5490    propagated

=== Result ===
  change patterns          9
  rebuilds that stopped    6
  disagreements with 001   0
  verdict                  PASS
```

**Six of nine rebuilds stopped at the boundary.** In every one of those rows
the Library was recompiled — its own source had changed, so its own identity
moved — and it published the same interface, `015df33c6b9b`. App's identity
therefore did not move and App was taken off the shelf. Under the timestamp
rule all nine force an App rebuild, because the Library's output is newer than
App's every single time.

**The three that had to propagate, did.** Each published a different interface
and each dragged App with it. That is the half that must never be lost: a
missed propagation is the silent failure principle 7 exists to prevent, and a
tool that stopped ten ripples out of nine would be worthless.

**The restored App runs.** Every row was checked by executing the App and
comparing its output, not by looking for a file. A restored artifact that does
not work would be a wrong answer dressed up as a fast one.

## This fixed a correctness bug, not only a cost

Before Citations existed, a dependent's identity did not mention its
dependencies at all. Change the Library, rebuild App, and App would have been
*recognised* — because nothing in App's own key had moved. That is not a missed
saving, it is a stale artifact served as a hit.

So the same change that earns the saving closes a hole. Worth stating plainly
because the feature is easy to describe as an optimisation, and it was not one.

## What it cost

```
  App compiled, mean       5692 ms over 3 runs
  App across all patterns  19371 ms
  timestamp rule would be  ~51228 ms, if every one rebuilt
```

One machine, one run per pattern, no variance, no second axis. By
[BENCHMARKING.md](../../docs/BENCHMARKING.md)'s own gates that makes this an
indication and not a measurement, and it is quoted here in those terms.

## One propagation that was not needed

`06-internal-type` added a type no dependent can reference, and App was rebuilt
anyway.

This is 001's finding arriving as real cost. The .NET reference assembly keeps
internal types because the toolchain cannot know whether some other assembly has
been granted access to them, so the interface artifact changes when nothing
visible did. Safe, and imprecise.

The ceiling here is therefore 7 of 9, not 6. The missing row is not something
this tool decided; it is the precision of the artifact it was handed. That gap
is the argument for the Compilations contract owning interface extraction rather
than consuming whatever each toolchain happens to emit — which is the same
conclusion [OPEN-QUESTIONS.md](../../docs/OPEN-QUESTIONS.md) reaches from the
native-code direction, now with a number attached.

## The harness caught itself

The first run reported **FAIL**, with three disagreements against the control.

The cause was in the harness. Per 005's lesson it validates the Collection by
proving every variant compiles before trusting any of it — but it validated into
the same catalogue it then measured with, so every answer was already on the
shelf and the measurement loop was reading second runs. The ripples had happened
during validation, where nobody was looking.

The validation gate now uses a catalogue of its own and the measurement starts
cold. What is worth recording is not the mistake but that the control caught it
in the first run: 003's false PASS went unnoticed for days because nothing
disagreed with it.

Both harness defects so far have been the same shape — a measurement
contaminated by its own setup — and both were invisible from inside the
measurement.

## What this does not show

- **Synthetic changes.** Nine edits chosen by hand on a two-project tree. 002
  says how often a change of the invisible kind occurs in real history on one
  real project; this says the mechanism fires when it does. Multiplying the two
  would be arithmetic, not evidence.
- **Depth.** One dependent, one level. The saving should compound down a chain,
  and nothing here demonstrates that it does.
- **A language that does not hand you an interface.** C# produces a reference
  assembly. Native code produces nothing of the kind, and that remains the
  open question the project exists to answer.
