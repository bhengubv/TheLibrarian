# Experiment 001 - interface stability

Toolchain: `10.0.401`  |  Target: net10.0  |  Configuration: Release

Determinism gate: **PASS** (two clean builds of the unchanged baseline)

| Change | Interface | Implementation | Dependent must rebuild |
| --- | --- | --- | --- |
| 01-comment | same | CHANGED | no |
| 02-formatting | same | CHANGED | no |
| 03-body | same | CHANGED | no |
| 04-body-other | same | CHANGED | no |
| 05-private-member | same | CHANGED | no |
| 06-internal-type | CHANGED | CHANGED | YES |
| 07-doc-comment | same | CHANGED | no |
| 08-new-public | CHANGED | CHANGED | YES |
| 09-signature | CHANGED | CHANGED | YES |

## What this shows

**The determinism gate passes.** Two clean builds of identical input produced
byte-identical output, for both the interface artifact and the implementation.
Identity has something to key on. This was the cheapest possible test of the
most expensive assumption in the project and it had to be run first.

**Six of nine changes stop at the boundary.** A comment, whitespace, two
different method bodies, a private field with a private method, and a
documentation comment all left the interface byte-identical while changing the
implementation every time. Under the timestamp rule every one of those forces
each dependent to rebuild. Under identity, none of them do.

**The two that should propagate, do.** A new public method and a changed public
return type both changed the interface. No false negatives in this set, which is
the direction that matters - a missed propagation would be the silent failure
principle 7 exists to prevent.

## The surprise: internal types are not free

`06-internal-type` added a type that no dependent can reference, and the
interface artifact changed anyway.

The explanation is that the toolchain cannot know whether some other assembly
has been granted access to internals, so it keeps them rather than risk being
wrong. That is the conservative direction - it over-reports change and never
under-reports it - which is exactly the behaviour principle 7 demands.

But it is also value left on the shelf. A real change, genuinely invisible to
every dependent, forced a rebuild it did not need. The artifact is safe and
imprecise, and the gap between safe and precise is a thing we can measure and
eventually close.

That is the shape of the opportunity in one row.

## What this does not show

- **Synthetic changes.** These are nine edits chosen by hand. They say nothing
  yet about the distribution of changes in a real codebase, which is what
  decides whether any of this is worth having. That is a later experiment and it
  is where the first kill criterion applies.
- **A managed language with rich metadata.** C# hands you an interface artifact.
  The hard question is native code, where no such artifact exists and the
  language states almost nothing. Nothing here predicts that result.
- **No measurement of cost.** Principle 9 is untested. Hashing and comparison
  are not free and nothing here counts them.
