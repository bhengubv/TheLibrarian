# Architecture

Six modules. The Catalogue is the product; the other five exist to fill it and to
keep what is in it honest.

```
        Assessments ──────── Description ────────┐
     (what the machine is)                       │
                                                 ▼
        Collection ────────────────────────▶ Compilations
     (frozen test inputs)                        │
                                                 │ work units
                                                 ▼
                                             Catalogue
                                        (identity ▸ outputs)
                                                 │
                                                 ▼
                                           Benchmarking
                                      (two axes, N runs)
                                                 │
                                                 ▼
                                            Marginalia
                                   (measurement + machine state)
```

## Assessments

Inventories every hardware resource on a device, then determines for each one
whether its limit is physical or imposed.

Output is a **Description**: the measured truth about the machine, in a form
every layer above can consume. Not a datasheet, not a vendor declaration —
measurement.

The module reports two classes of limit and never conflates them. See
[ASSESSMENTS.md](ASSESSMENTS.md).

## Benchmarking

Before-and-after measurement, for the hardware and for the compiled output.

Owns three gates that the whole project depends on, documented in
[BENCHMARKING.md](BENCHMARKING.md):

- **Determinism.** Build the same input twice; outputs must be byte-identical.
- **Variance.** Every number is N runs with a reported distribution.
- **Two axes.** Measure the cost of compiling *and* the speed of the result.

## Compilations

Front ends and lowering paths for the language range.

The contract is defined by the differences between languages, not by their
commonality. No language is the reference implementation that the others adapt
to. Specifically: C is not the shape of the system, and the fact that most
existing intermediate representations are C-shaped is a known failure to avoid,
not a precedent to follow.

A language is onboarded by supplying three things and nothing else:

1. **Identity.** How a unit of work in this language is reduced to an identity —
   what counts as its substance, and what is incidental.
2. **Interface extraction.** How to separate what dependents can see from what
   they cannot, so a change confined to the invisible part stops there.
3. **Lowering.** How the language reaches the target, consuming the Description.

If a language cannot be expressed in those three without widening them, the
contract is wrong and gets fixed. That is the point of running ten.

## Catalogue

The memory. Content-addressed, persistent, grows across runs, never starts empty.

Two properties do the work:

- A unit of work is keyed by its **identity** — the substance of its inputs, the
  command, the environment, and the Description of the machine it targets.
  Never by time, never by path, never by order of arrival.
- Something already held is **recognised**, not recomputed. A work unit whose
  identity is present is returned from the shelf.

The Description belongs in the key. A result produced for a capped machine is not
a valid result for an uncapped one, and silently reusing it is the exact mistake
the project exists to stop.

## Collection

Frozen, versioned test programs per language, at several sizes. The control.

Before-and-after is meaningless without an unchanging input. The Collection is
pinned and changes only deliberately, with a version bump that invalidates
affected measurements rather than quietly mixing them.

## Marginalia

Every measurement, bound to the exact machine state it was taken on — including
whether caps were lifted, which governor was active, and what the thermal state
was.

Without this, numbers from a capped and an uncapped machine get averaged
together and the dataset becomes worthless while still looking usable. This is
the module that makes the project honest, and it is the one most likely to be
skipped under time pressure.

## Interface

A librarian answers a query rather than processing a batch. An editor's language
server is a query interface over a program. That is the same shape — which means
the editor-facing interface is not something bolted on afterwards, it is the
interface the concept already implies.

Consequence: the query path is primary and the batch path is a caller of it, not
the other way round.

## What is deliberately not here

- No scheduler yet. Cost-in-every-dimension scheduling is principle 5 and it is
  real work, but it cannot be measured before the determinism gate passes.
- No remote or shared catalogue. Single-machine first; the identity scheme is
  what makes sharing possible later, so getting identity right is the
  prerequisite and distribution is not.
