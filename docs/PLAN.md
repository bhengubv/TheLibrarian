# Plan 1 — an answer for Swift

> **Complete, 2026-10-28.** All eight items are done and the exit condition is
> met: identity is specified and implemented, the determinism gate passes for
> Swift and C#, the contract survives C and ArkTS on paper, and a dependent
> keyed on what its dependencies publish stops six of nine rebuilds at the
> boundary ([experiment 006](../experiments/006-propagation/RESULT.md)).
>
> Continued in **[Plan 2](PLAN-2.md)**, which takes the three untested kill
> criteria — native interface extraction above all.

A plan is a graph, not a list. A list hides what could run at the same time and
flattens real structure into whatever order someone typed it in.

This plan is deliberately short. It stops at the point where we have an answer
to the keystone question for one language, because that answer is the thing most
likely to invalidate everything downstream of it. Planning past it would be
planning fiction.

## The graph

```
  A. Collection v0 ──────┬────────────▶ E. Determinism gate ──┐
     (frozen inputs)     │                 (Swift)            │
                         │                                    │
                         └──────────────▶ F. Identity v0 ─────┼──▶ G. First
                                             (Swift)          │      measurement
  B. Interface study ───────────────────▶ F                   │
     (what Swift states)                    │                 │
                                            │                 │
  C. Marginalia format ─────────────────────┼─────────────────┘
     (measurement + machine state)          │
                                            ▼
  D. Assessments v0 ─────────────────▶ H. Contract validation
     (inventory, one machine)              (C and ArkTS, on paper)
```

**Four roots, dependent on nothing: A, B, C, D.** They can be done in any order
or at the same time.

## The work

### A. Collection v0 — frozen inputs

Swift programs at three sizes, pinned and versioned. Plus a set of *change
patterns* applied to them: a comment edit, a function body edit, a signature
change, a new public declaration, a formatting-only change.

The change patterns are the actual instrument. "How much does content identity
catch" is meaningless without knowing what kind of change is being made, and the
interesting claim is specifically about changes that are invisible to dependents.

Depends on: nothing.

### B. Interface study — what Swift already states

Read Swift's generated module interface and establish three things:

1. What it contains and what it omits.
2. Whether it is **stable** — does an irrelevant change to a source file leave
   the interface byte-identical? This is the whole question. If a comment edit
   perturbs the interface, the artifact is not usable as an identity and we need
   to know on day one.
3. What it cannot express, and therefore what a general contract must carry that
   Swift happens not to need.

Depends on: nothing.

### C. Marginalia format — how a measurement is recorded

The schema binding every measurement to the exact machine state it was taken on:
Description, caps lifted, governor, thermal state, toolchain identity,
Collection version.

Early, and deliberately so. Every measurement taken before this exists is a
measurement that has to be retaken.

Depends on: nothing.

### D. Assessments v0 — inventory on one machine

The build host. Enumerate every compute unit, accelerator and clock domain;
classify each limit as imposed or physical; produce a first Description.

Not required by the Swift work, which is why it is a root rather than a
prerequisite. It is here because the Description belongs in an identity, and
because the module needs to exist before any number is quoted about hardware.

Depends on: nothing.

### E. Determinism gate — Swift

Build the Collection twice. Compare byte for byte. Record PASS or FAIL and, on
failure, locate the source — embedded timestamps, absolute paths, hash ordering,
parallelism-dependent output.

This is a gate. Everything downstream assumes it passes.

Depends on: A.

### F. Identity v0 — Swift

Define what the substance of a unit of work is, for Swift. What is included,
what is incidental, and why. Written down as a specification before anything is
implemented.

This is the keystone. Too wide and nothing is ever recognised; too narrow and we
serve a stale result and call it a hit. The second failure is silent, so
principle 7 governs every call made here.

Depends on: B, and A for testing against.

### G. First measurement

Against the Collection and its change patterns: how much work does identity
recognition actually avoid, compared with the timestamp rule?

Both axes, N runs, distribution reported, machine state recorded.

**This is where the first kill criterion applies.** If identity catches only a
marginal share on realistic change patterns, the central claim is false and the
answer is a FAIL with the measurement attached — not a pivot.

Depends on: E, F, C.

### H. Contract validation — on paper

Take the Swift contract to C and to ArkTS and answer, without implementing
either: what does each language fail to state, what would have to be recovered
by inference, and does the contract survive without widening?

On paper deliberately. The purpose is to find out whether the contract is
general before any effort is spent making it real.

Depends on: F.

## What this plan does not include

- Any work on the shared middle of a compiler. It is well-trodden and it is not
  where the contribution is.
- Any scheduler work. Principle 5 is real, but it cannot be measured before E
  passes.
- Anything for the other eight languages beyond H's paper validation.
- Any implementation of the Catalogue beyond what G needs to produce a number.

## Exit condition

An answer to "what is an identity, for Swift", with a measurement of what it
catches and a written verdict on whether it survives contact with C and ArkTS.

Then this plan is finished and the next one is written with that answer in hand.
