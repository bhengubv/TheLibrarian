# The C Collection

Three sizes, frozen. The control for every C measurement.

| Size | Units | Shared headers | What it is for |
| --- | --- | --- | --- |
| `small` | 1 | none | Does C compile, link, run and reproduce at all. The floor. |
| `medium` | 5 | 2 | The change-pattern instrument. Every pattern lives here. |
| `large` | 49 | 1 | What a header-wide rebuild costs, in seconds. |

## Why C's patterns are not Swift's patterns

In Swift and C# a change to a method body is the common case and the saving is
obvious: the interface artifact does not move. In C that case is already free —
change a function body in a `.c` file and nothing else recompiles, only the link
changes. C's expense is the inverse, and it is the whole reason the Collection is
shaped the way it is: **a header is a shared input, so any change to it rebuilds
every unit that includes it, whether or not that unit could possibly care.**

`medium` therefore puts one of each kind of hiding place into a single shared
header — a macro, a struct layout, a `static inline` body, and declarations that
different units use different subsets of — so that each pattern can be attributed
to exactly the units it genuinely affects.

## The ground truth is measured, not asserted

A unit genuinely needs rebuilding if and only if its object file would differ.
That is not an opinion, and with a deterministic toolchain it is not a guess
either: compile every unit before and after, and compare the bytes.

So the experiments over this Collection do not ask us to believe a table. They
compile the baseline, compile the variant, and report which objects moved. The
hand-written expectation is carried alongside as a control, and a disagreement
between the two is a finding rather than a failure of the harness.

This is only available because the determinism gate passes. Without it, "the
bytes differ" would mean nothing.

## large is generated, and verified

`large/generate.py` writes the tree — 48 units plus a `main` that calls all of
them — and `large/MANIFEST.sha256` pins every byte of it. The harness generates and then verifies, and refuses to measure if a single
file disagrees. Frozen by check rather than by assumption, and no 48 near-identical
files in the history.

The generator writes LF unconditionally. A generated file whose hash depends on
the checkout's line endings would be a pinned resource that fails its own
manifest, which has happened on this machine before.
