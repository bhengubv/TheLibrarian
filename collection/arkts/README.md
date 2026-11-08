# The ArkTS Collection

The same five variants as [the Swift ones](../swift), on the same shape of
program, so the two can be read side by side:

| variant | the change |
| --- | --- |
| `v0-baseline` | — |
| `v1-comment` | a `//` comment, which no declaration artifact should carry |
| `v2-body` | a method body rewritten, same signature |
| `v3-private` | a new private field |
| `v4-newpublic` | a new public method |

Written as `.ets`, which is ArkTS's own extension — and read by ArkTS's own
compiler, the patched TypeScript 4.9.5 inside the OpenHarmony SDK's
`ets-loader` (5.1.0.107, API 18). Stock `tsc` refuses the extension with
TS6054, so these files cannot be measured by a stand-in by accident.

`lib.ets` and `app.ets` are a second fixture and a different question: a
two-file module with an import across it, compiled twice, for
[043](../../experiments/043-determinism-six-languages/RESULT.md)'s determinism
gate. The five variants above are about what a change does to the surface; the
pair is about whether the same input twice gives the same bytes.

One thing to expect rather than be surprised by: a `//` comment does not reach a
`.d.ts`, but a `/** … */` doc comment does. `v1-comment` uses a plain one, as
the Swift fixture does, so the two are the same test. A doc-comment variant
would be a different and also interesting question.
