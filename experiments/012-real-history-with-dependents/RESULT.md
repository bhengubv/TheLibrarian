# Experiment 012 — real history, with dependents

Repository: `github.com/bhengubv/CircleAI`, cloned and never modified
Root project: `src/CircleAI.Hosting/CircleAI.Hosting.csproj`
Graph: 8 projects — Core, Inference, Embeddings, Search, Memory, Skills, Tools, Hosting
Toolchain: `dotnet 10.0.401`  |  30 commits, oldest first

Plan 2 item G, and the strong form of the first kill criterion.

[Experiment 002](../002-replay-circleai-core/REPLAY.md) replayed 30 real commits
against one project and found 16 of 29 left its interface byte-identical. It had
no dependents, so it could count commits and nothing else — "55% of changes were
of the invisible kind" was as far as it reached, and a sceptic is entitled to
ask what that avoided.

This replays a whole project graph and counts the avoided work.

**28% of the dependent rebuilds the timestamp rule would do were avoided** —
29 of 102 project-builds across 29 commits of real history.

## What is being compared

**STALE** is what the timestamp rule would rebuild. Getting this right in the
other side's favour mattered more than anything else here, because it is the
number our result is divided by.

It is *not* "the whole graph every time". `git checkout` only rewrites files
that differ between two commits, so what actually goes stale is the projects the
commit touched, plus every project downstream of them — their outputs become
newer than their dependents'. That is what MSBuild and Make would rebuild.

**REBUILT** is what identity rebuilt, from the same `build::run` that
`librarian build` uses. Not a model of it, and not a count of what we predicted.

## The result

```
commits replayed        : 30
not measurable          : 0
projects in the graph   : 8
baseline commit         : 8 of 8 rebuilt, with an empty shelf

over the 29 commits after it:
  the timestamp rule rebuilds : 102 project-builds
  identity rebuilds           : 73
  avoided                     : 29

28% of the dependent rebuilds the timestamp rule would do were avoided.
```

The full per-commit table is in [REPLAY.md](REPLAY.md).

**Identity was never worse than the timestamp rule.** In all 29 commits
`REBUILT ≤ STALE` — there is no commit where keying on content rebuilt something
timestamps would have left alone. That is not guaranteed by the design and it is
worth checking rather than assuming: a project's identity includes its
dependencies' published interfaces, so an interface that moved for a reason the
timestamp rule cannot see would have shown up here as a row where we did more
work. None did.

## The rows that earn it

**`4e84b5ef` — "samples/ says what it is [skip ci]"**

```
| `4e84b5ef` | 8 | 8 | 0 | **8** | 0.4 |
```

Eight of eight stale, **nothing rebuilt, 0.4 seconds** against about 25 for the
graph. The commit touched a packaging attribute in every project and changed
nothing any of them publishes. This is the whole thesis in one row.

**`cbc8968e` — "Default to a model that answers fast"**

Four stale, one rebuilt, three avoided. `CircleAI.Inference` changed and
published the same interface, so Embeddings, Memory and Hosting were all taken
off the shelf. The rebuild stopped at the boundary, one level down, in real
history.

**`ed0f481b` — "consumer.db is the source"**

Two stale, one rebuilt. `CircleAI.Skills` changed; `CircleAI.Hosting`, which
cites it, did not move. The dependent was spared while its dependency was
rebuilt — which is exactly what [experiment 006](../006-propagation/RESULT.md)
demonstrated synthetically, now on a commit somebody actually made.

**Three commits left the entire graph recognised**: `4e84b5ef`, `cfa69cb1` and
`9b570ee2`, each in under half a second.

## The rows that do not, and why

**Fourteen of 29 commits avoided at least one project-build. Fifteen avoided
none.** The reasons are worth more than the average.

**Version numbers are genuinely public.** `502ed44e` "Cut CircleAI.Inference
3.6.0" is 4 stale and 4 rebuilt; `060bc68e` "Strip per-project `<Version>`" is
8 and 8. A `<Version>` lands in the assembly's metadata and therefore in the
reference assembly, so bumping it really does change what dependents can see.
This is not the SourceLink problem that
[002](../002-replay-circleai-core/REPLAY.md) hit — that was provenance
masquerading as content, and it was lifted into declared environment. A version
is content. **Packaging churn defeats interface-level identity, correctly**, and
a repository that bumps versions on every release will see less of this saving
than one that does not.

**The root absorbs everything.** `CircleAI.Hosting` rebuilt in 25 of 29 commits,
because it is the leaf consumer and nearly every change in the graph reaches it.
The ceiling on what can be avoided is set by the shape of the graph, not by the
mechanism: a wide graph with many independent leaves would avoid far more than a
narrow chain ending in one consumer. **This fixture is close to the worst case
for the measurement**, which is worth saying because it would have been easy to
pick a shape that flattered the number.

## Two harness bugs, both found before the number was believed

**An empty pathspec is not a pathspec that matches nothing.** The first run
reported commits that touch nothing in the graph. `citations::graph` strips the
Windows extended-length path prefix and `canonicalize` adds it, so every
`strip_prefix` failed, the project-directory list came out empty, and
`git log --` with no pathspec listed the entire history. It reported 0 avoided,
which is why it was noticed — the same bug flattering the result would have been
far harder to see. There is now a refusal if the located directories do not
number exactly the projects in the graph.

**`git diff --name-only` hides a rename's source.** With rename detection on, a
moved file is reported once, at its destination — so a file moved *out* of a
project leaves that project looking untouched. Commit `2f4b8420` moves
`Arithmetic.cs` from `CircleAI.Tools` to `CircleAI.Assistant`, and Tools was
recorded as unchanged while its build genuinely moved. The fix is
`--no-renames`, which is what a timestamp rule sees: a deletion and an addition.

That one was costing us: it under-reported STALE, so the first corrected figure
moved from 100 project-builds to 102 and from 27 avoided to 29. **Both bugs were
in the direction of understating the result**, which is luck rather than virtue —
and the reason the harness now refuses rather than defaults when it cannot read
what it asked for.

## What this does not show

- **Seconds.** This is a count of project-builds, which is what item G asks for,
  and it is what the claim is made in. Identity's own wall time was 274.7 s over
  the 29 commits; the timestamp rule's was **not measured**, because that would
  mean building the stale set at every commit as well. Converting 102 builds
  into seconds by multiplying an average would be arithmetic, not evidence, so
  no ratio is claimed.
- **One graph of eight, in a repository of 207 projects.** Chosen because it is
  plain .NET, builds cleanly at every commit in range, and is small enough to
  replay 30 times. `CircleAI.Device` was ruled out for targeting Android only.
- **Thirty commits of recent history**, which in this repository is unusually
  heavy with packaging and version work. A different window would give a
  different number, and the honest form of the claim is "28% on this graph over
  these 30 commits", not "28% of C# rebuilds".
- **A cold shelf costs full price.** The baseline commit rebuilt 8 of 8. Nothing
  here measures how long a catalogue takes to become worth having.
- **Nothing about C.** This is the managed path, where the toolchain hands over
  an interface artifact. The native line is
  [010](../010-native-interface-extraction/RESULT.md) and
  [011](../011-when-to-derive/RESULT.md), and no replay of a real C project has
  been done.

## Run it

```bash
librarian replay --graph \
  --repo /path/to/CircleAI \
  --project src/CircleAI.Hosting/CircleAI.Hosting.csproj \
  --commits 30 \
  --work /tmp/replay --catalogue /tmp/replay-catalogue
```

The repository is cloned locally and never modified; every checkout happens in
the clone.
