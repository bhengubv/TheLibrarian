#!/usr/bin/env bash
#
# The C suite on the OTHER instruction set - G-33.
#
# There is one corpus and one set of expectations, and this is not a second
# copy of either: `src/cc/check.sh` takes `ARCH` and does the whole of the
# work, exactly as it takes `OPT` to be run twice at two optimisation levels.
# This file exists because `crate::harnesses` names each suite by a SCRIPT and
# `tools/all.sh` runs that script - so a suite that differs from another only
# by a variable still needs a name the register can hold.
#
# WHAT IS DIFFERENT ABOUT THE RUN. Each case is compiled with
# `librarian cc -S --target=aarch64-linux-gnu`, the assembly is assembled and
# linked by `aarch64-linux-gnu-gcc`, and the program runs under
# `qemu-aarch64`. The control moves with it - `aarch64-linux-gnu-gcc` building
# and running the same source the same way - so a difference between the two
# is this compiler's and not the architecture's. Borrowing the control's
# assembler and linker is deliberate: the code GENERATOR is what is measured.
#
# It aborts by name when the cross compiler or qemu is missing. The register
# declares it `PosixToolchain`, the same requirement `check` carries and not a
# lighter one, for a reason that is about the RUNNER and not about this suite:
# `tools/all.sh` hands a posix-toolchain row the `L` and `W` the script reads,
# and an own-check row `BIN` and `WORK` instead - so the lighter declaration
# would have run this with no binary to test. The two extra requirements are
# therefore checked here, and a missing one makes the row RED with the name in
# its log, which is the right colour: a tool nobody installed is not a
# question nobody asked.
#
# AND THE TALLY LINE IS PRINTED HERE RATHER THAN INHERITED. `check.sh` prints
# its own, naming itself `check`, and `tools/all.sh` reads the LAST `tally`
# line in a row's log - so without the line at the bottom of this file, this
# suite would report under another suite's name, which is exactly what the
# register's `every_gate_prints_the_one_line_the_runner_reads` is there to
# stop. The counts are re-read from what `check.sh` printed rather than
# counted again, because two places counting the same run is how the two
# disagree.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)

# BOTH WITH A DEFAULT, in the spelling the posix-toolchain branch of
# `run_row` hands a suite that runs in the distro. A default is not a choice:
# it is what makes this script runnable by hand, and the runner overrides it.
L=${L:-$ROOT/target/release/librarian}
W=${W:-$ROOT/target/check64}
export L W

# THE CAPTURE FILE GOES BESIDE THE WORK DIRECTORY AND NOT IN IT, which took
# one wasted launch to see: `check.sh` opens with `rm -rf "$W"`, so a file
# inside `$W` is unlinked underneath the redirection. The write still lands,
# because the descriptor outlives the name, and the `cat` below then finds
# nothing - so the suite would run all 450 cases and report a tally of ZERO
# asked, which `tools/all.sh` reads as a row that lost its questions. A
# silent loss of a two-hour measurement is exactly the shape of defect this
# tree keeps a register for.
HOME_DIR=$(dirname "$W")
mkdir -p "$HOME_DIR"
out=$HOME_DIR/check-aarch64.out
ARCH=aarch64 bash "$HERE/check.sh" > "$out" 2>&1
rc=$?
cat "$out"

line=$(grep '^tally ' "$out" | tail -1)
a=$(printf '%s' "$line" | sed -n 's/.*asked=\([0-9]*\).*/\1/p')
f=$(printf '%s' "$line" | sed -n 's/.*failed=\([0-9]*\).*/\1/p')
printf 'tally %s asked=%d failed=%d\n' check-aarch64 "${a:-0}" "${f:-0}"
exit $rc
