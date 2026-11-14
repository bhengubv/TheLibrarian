# The Collection, for the determinism gate

Six languages, one program each, written for
[experiment 043](../experiments/043-determinism-six-languages/RESULT.md).

Every one of them is the same shape:

- a **public** function that calls a **private** one, so there is something a
  dependent cannot see,
- a **map literal**, because hash ordering is one of the four usual sources of
  non-determinism,
- and a **second file**, because emission and link order is another.

Small, and deliberately not trivial. [015](../experiments/015-cpp/RESULT.md)
passed a determinism gate for weeks without ever reaching the construct it was
built to test, because `-O2` inlined the one-line template and emitted nothing.
A gate has to be checked for covering what it claims.

Frozen. Changing any of these invalidates the measurements taken against them,
which is the whole reason the Collection exists.

## Changes

### 2026-11-14 — Go's fixture publishes something

`go/lib.go` declared `add`, `helper` and `table`, all lowercase. Go's
visibility is its capitalisation, so the fixture exported NOTHING, and the
shape described above - a public function calling a private one - was the one
property it did not have. Every other fixture here publishes `add` and
`table` and keeps `helper` private.

The consequence was not a wrong answer but an unanswerable question. A unit
that publishes nothing has an empty surface; an empty surface is a constant,
so a change to it can never move and a surface gate over this fixture passes
the two easy rows for free and cannot pass the third at all. Found by
[`tools/ten.sh`](../tools/ten.sh), which reports a fixture that cannot answer
as UNASKED rather than as a pass - 015's lesson, a third time.

`Add` and `Table` are exported now; `helper` is not. `app.go` calls them by
their new names.

**What this invalidates.** `go build` compiles every `.go` file in a package
directory, so this changes the input to experiment
[043](../experiments/043-determinism-six-languages/RESULT.md)'s Go arm. That
arm was re-run against the new fixture and the verdict is unchanged, flag and
all: `go1.27.3` as it ships FAILS - 164811 bytes differ, the first at 3977 -
and PASSES under `-trimpath`, which is the same flag and the same reason as
before. No other experiment reads this directory, and nothing about the other
nine languages' fixtures changed, so no other measurement here is affected.
