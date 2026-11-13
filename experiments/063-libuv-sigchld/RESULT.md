# The one libuv test that differed

## The question

Experiment 033's Windows harness reported one test failing under librarian's
build of libuv and passing under gcc's:

    gcc        pass=398 fail=85 timeout=1
    lib        pass=397 fail=86 timeout=1

    ######## failing under one and not the other ########
      > spawn_exercise_sigchld_issue

Three full suite runs said the same thing, and `order.sh`, written for
exactly this doubt, ran the same two already-linked binaries with the running
order REVERSED and still put the failure on our side. The test program is
built by gcc in both runs, so only the libuv library inside differs. That is
as clean a finger as a comparison harness can point.

So: is it a defect in what `librarian cc` emits, or is it this machine?

## What the test does

`test/test-spawn.c:2297`. It spawns one child that exits, then **a hundred**
children whose executable does not exist, closes all hundred handles, and
runs the loop until it has seen one `exit_cb` and 101 `close_cb`s. Its own
comment says why:

> This test exercises a bug in the darwin kernel that causes SIGCHLD not to
> be delivered sometimes.

It is a test written to provoke a kernel into losing a signal. That is worth
knowing before reading anything into one run of it.

## The measurements

**The real test, alone, twenty runs each, alternating between the builds so
that a machine which drifts drifts across both** (`suite-tally.sh`):

| | pass | fail | hang |
|---|---|---|---|
| gcc | 0 | 20 | 0 |
| lib | 0 | 20 | 0 |

**A cut-down body of the same shape, compiled by gcc both times and linked
against each archive** (`repro.c`, `run.sh`): with a twenty-second deadline
the outcome alternated, gcc passing, then ours failing, then gcc failing
twice while ours passed. With a five-second deadline (`tally.sh`, twenty runs
each, alternating) neither build passed once. The failure is bimodal: either
the exit is reported in milliseconds or it never arrives at all. Every
failing run printed

    WATCHDOG: exit_called=0 close_called=0 bad_closed=0

which is not one callback of the 101, so `uv_run` never completed a single
iteration. It blocked in its poll and the child's exit never woke it. That is
the lost SIGCHLD the test was written to provoke, and it is the same under
both libraries.

**The suite context does not rescue it either.** `context.sh` runs the
forty-one other `spawn_*` tests in the suite's own order and then the failing
one. Three runs, both builds, six FAILs.

**And then the harness that raised it took it back.** 033's run stage, the
same binaries, run again at the end of all this:

    gcc        pass=397 fail=86 timeout=1
    lib        pass=397 fail=86 timeout=1

    ######## failing under one and not the other ########
    none - the same tests fail in both builds

gcc has gone from 398 to 397: `spawn_exercise_sigchld_issue` is in its fail
list too now, and the two lists are identical, test for test. Nothing was
rebuilt between that run and the three before it. The archives, the test
objects and both linked binaries are the same files.

## What this is

The difference reported by 033's harness is **not compiler-correlated, and
the harness no longer reports it.** Two facts carry that. The real test,
through libuv's own runner, which is the same oracle the suite uses, fails
twenty times out of twenty under **gcc's** library as well as ours, and a
defect in librarian's output cannot make gcc's build fail. And the suite
itself, run again with the same binaries, now fails the test on both sides
and prints "none - the same tests fail in both builds".

What the suite caught is a test that is marginal on this machine. WSL2 does
not reliably deliver SIGCHLD after a hundred failed `posix_spawn`s, and that
landed on our side of the diff three times before landing on both. Three in a
row is uncomfortable, and is why this is an experiment rather than a one-line
note; the answer is that the test went from working-sometimes to
working-never while it was being investigated, and took the asymmetry with
it.

`src/cc` has not changed since 033 last recorded 426/57/1 with nothing
differing, and the C path never enters `src/cxx`, so there is also no change
to blame.

## What is NOT claimed

- Not that librarian's libuv is as good as gcc's. The archives differ in size
  (681,410 bytes against 495,290) and this experiment measured one test, not
  the compiler.
- Not that `spawn_exercise_sigchld_issue` would be green on a kernel that
  delivers SIGCHLD properly. Nothing here ran on one.
- Not that the three suite runs were random rather than caused. Why gcc's
  build managed it three times and ours never did is unexplained. What is
  established is that the cause is not a difference between the two
  libraries: the test fails under both, and the suite now says so itself.
- **This is a test the comparison can no longer see past on this machine.**
  It fails on both sides, so it can hide a real difference as easily as it
  invented one. If it ever matters, it wants a kernel that delivers the
  signal, not more runs here.

## How to run it

```
bash suite-tally.sh    # the real test, N runs each, alternating
bash tally.sh          # the cut-down body, N runs each, alternating
bash run.sh            # the cut-down body once per build, with its counts
bash context.sh        # a prefix of the suite first, then the test
```

All four reuse the archives and test binaries `experiments/033` already
built, and all four expect `gcc` and WSL. `N=` and `PRE=` override the run
count and the context filter.
