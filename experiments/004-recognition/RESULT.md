# Experiment 004 — recognition, end to end

> **Timings superseded, 2026-10-28.** The figures below are single runs, and the
> recognition figure was measuring a subprocess: `identify` asked
> `dotnet --version` on every build, twice per project, at about 400 ms a call.
> Cached per process, recognition is **4.2 ms**, not 442 ms. The conclusion — a
> changed-and-reverted tree with newer timestamps is still recognised — is a
> comparison of hashes and is unaffected. See
> [experiment 007](../007-variance/RESULT.md).

The first time TheLibrarian does the thing it exists to do.

`librarian build` works out the identity of a unit of work, asks the Catalogue
whether it is already held, and only compiles if it is not.

## The run

```
1. first build — nothing on the shelf
   identity   5536856573b7
   verdict    built — this work had not been seen before
   took       10573 ms

2. same source again
   identity   5536856573b7
   verdict    RECOGNISED — already on the shelf, nothing was compiled
   took       461 ms

3. add a comment — a real change to the source
   identity   ec6dd7128642
   verdict    built — this work had not been seen before
   took       5297 ms

4. revert — file is now NEWER than every output, content identical
   identity   5536856573b7
   verdict    RECOGNISED — already on the shelf, nothing was compiled
   took       409 ms
```

## Step 4 is the whole argument

After the revert, `Api.cs` has a modification time later than every artifact in
`bin` and `obj`. Make's 1976 rule compares those timestamps and concludes the
output is stale. Ninja, which runs our builds today, concludes the same thing.
Both are wrong, and both would recompile.

The identity returned to `5536856573b7` because the bytes returned to what they
were. Nothing was compiled. **Identity, not chronology** — stated as principle 3
and now demonstrated by a program rather than asserted in a document.

10.5 seconds to 0.4 seconds, on a project with two source files.

## What this is not

Stated plainly, because the number above is flattering and the limits are not.

- **This is work-level recognition, not interface-level propagation.** Step 3
  rebuilt because the source changed — correct, but the 55% finding in
  [experiment 002](../002-replay-circleai-core/REPLAY.md) is about *dependents*
  being rebuilt when an interface did not move. That layer does not exist yet.
  This recognises *identical* work; it does not yet stop a ripple.
- **409 ms is not free.** Hashing inputs, reading the index, and writing four
  restored files all cost something. Principle 9 demands that number be
  measured against what it saves, and on a project this small the margin would
  close quickly if the catalogue were slower.
- **Single runs.** No distribution, no variance, no second axis. By the
  project's own [benchmarking gates](../../docs/BENCHMARKING.md) this is an
  indication, not a measurement.
- **The machine is unmeasured.** The identity records `machine unmeasured`
  rather than a Description, because Assessments does not exist. That is
  recorded honestly in the canonical stream rather than silently omitted — but
  it means these results are not yet valid across machines, which is fine,
  because we are not sharing a catalogue across machines.

## The identity scheme

Readable by design. `librarian explain <project>` prints exactly what the hash
is taken over:

```
librarian-identity-v1
command	dotnet build -c Release -p:ProduceReferenceAssembly=true ...
input	Api.cs	<content identity>
input	Library.csproj	<content identity>
env	toolchain.dotnet	10.0.401
machine	unmeasured
```

Sorted, labelled, and with no clock anywhere in it. When something is
recognised that should not have been — the silent failure principle 7 exists to
prevent — this is the first thing to read.

## Provenance is lifted, not discarded

The [normalisation](../../src/normalise.rs) layer exists because of what
experiments 002 and 003 found: a commit hash stamped into a .NET assembly and a
compiler version written into a Swift interface both defeat recognition
silently.

Neither fact is dropped. Both are lifted out of the content and declared as
environment, where they are explicit and still part of the identity. A compiler
upgrade still invalidates the shelf — it should — but it does so visibly, and a
comment edit no longer does.

## Tests

16, covering the parts where being wrong is silent:

- Identity is independent of the order facts are discovered in.
- A file moved to a different path is different work.
- A toolchain version change is a different identity.
- Labels prevent an input and an environment entry serialising alike.
- A missing object, a corrupt manifest, and an absent catalogue are all **misses,
  never wrong answers**.
- Normalisation lifts provenance rather than discarding it, and a real
  declaration change still changes content.
