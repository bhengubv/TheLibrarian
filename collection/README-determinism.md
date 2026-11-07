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
