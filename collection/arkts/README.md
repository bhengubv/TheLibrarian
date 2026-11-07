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

Written as `.ets`, which is ArkTS's own extension. **The compiler that reads
them here is `tsc`**, because no ArkTS toolchain exists on this machine and
ArkTS is extended TypeScript — the real one is a 3.4 GB OpenHarmony SDK. Every
figure taken from these is a TypeScript figure wearing an ArkTS name, and the
results say so.

One thing to expect rather than be surprised by: a `//` comment does not reach a
`.d.ts`, but a `/** … */` doc comment does. `v1-comment` uses a plain one, as
the Swift fixture does, so the two are the same test. A doc-comment variant
would be a different and also interesting question.
