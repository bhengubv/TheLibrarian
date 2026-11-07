# The Java Collection

The same five variants as [Swift's](../swift) and [ArkTS's](../arkts), on the
same shape of program, so the three can be read side by side:

| variant | the change |
| --- | --- |
| `v0-baseline` | — |
| `v1-comment` | a `//` comment |
| `v2-body` | a method body rewritten, same signature |
| `v3-private` | a new private field |
| `v4-newpublic` | a new public method |

Java is the only language in the range where the **scanner's unit and the
route's unit agree**: a class is a file. Everywhere else the scanner keys a file
and the language builds something larger.

`Lib.java` and `App.java` beside these are a different fixture, for the
determinism gate in
[experiment 043](../../experiments/043-determinism-six-languages/RESULT.md).
These five are for the interface route, which needs variants rather than two
files.
