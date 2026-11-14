# The change patterns, one fixture per language

Ten fixtures, one per language in the range, each holding the same four things
so that the same seven change patterns can be asked of all ten:

- a **public function** that calls a **private** one, so there is something a
  dependent cannot see,
- the **private function** itself,
- a **public constant**, because a constant's value is folded into dependents
  in some of these languages and not in others, and that difference turned out
  to be three different right answers,
- and a second public function, so that adding one is not the only thing in
  the file.

The patterns and the expectation for each are in
[`tools/patterns.sh`](../../tools/patterns.sh), which is a table rather than
code because what matters about it is that a person can read every row and
check it against the language.

## Why these are new fixtures and not the ones next door

`collection/<language>/` already holds a fixture per language, written for
experiment [043](../../experiments/043-determinism-six-languages/RESULT.md)'s
determinism gate, and three of them (`java`, `swift`, `arkts`) carry `vN-`
variants for the experiments that needed them. Those are frozen, and
[BENCHMARKING.md](../../docs/BENCHMARKING.md) is why: a measurement against a
moving input measures nothing, so changing one invalidates everything taken
against it. Go's had to be changed once and it cost a re-run of 043's Go arm
and a record in two places.

None of them has a public constant, four of them have no variants at all, and
`collection/c/` and `collection/cpp/` are multi-file trees whose variants are
whole directories. Asking seven uniform patterns of all ten meant a uniform
fixture, so these are additive: nothing here is read by any existing
experiment, and nothing existing was touched to add them.

## What reads them

| | |
| --- | --- |
| [`tools/scanner.sh`](../../tools/scanner.sh) | the text scanner, ten languages, seven patterns, no toolchain |
| [`tools/declared.sh`](../../tools/declared.sh) | the six declared routes, against their real toolchains |
| [`tools/replay.sh`](../../tools/replay.sh) | a git history built from the patterns, replayed, with the answers known in advance |

The first two differ in exactly one thing — who answers "what does this unit
publish" — which is what makes a row where they disagree a measurement of
rung 5's word *better* rather than an adjective. Two such rows exist today:
Java's private body, which the scanner moves on and `javap -package` does
not, and Python's constant, which the scanner moves on and the `ast` route
does not.

## Every variant compiles

Not politeness: the declared routes run the language's own compiler, and a
variant that does not compile measures the compiler's error recovery instead
of the route. It is why the signature pattern **adds a parameter the body
ignores** rather than changing a return type — a return type cannot be
changed in nine of these ten without changing the body with it, and then two
things moved at once.
