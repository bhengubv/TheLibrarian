#!/usr/bin/env bash
#
# The path of a Linux-native build of this compiler, or nothing.
#
# WHY THIS EXISTS, and it is a measurement problem rather than a convenience.
# `crate::linker::linker_for` sends an ELF link to `OwnLinker` on a Linux host
# and to the toolchain from anywhere else, because `OwnLinker` opens the
# platform's own startup files itself and from a Windows process those are
# across the WSL boundary. So the Windows binary of this compiler, which is
# what `tools/librarian-via-windows.sh` wraps, DELEGATES every ELF link - and
# a probe that asks "does our linker do X" through that shim is answered by
# gcc. It passes, and it has measured somebody else's work.
#
# A row about our own linker therefore needs a binary that runs where the
# platform's files are. This finds one and does not build one: a suite that
# builds a compiler as a side effect of asking a question is a suite whose
# answers cost half an hour and whose failures have two causes.
#
# The one command that makes one is printed when there is none, so the
# refusal is reproducible rather than mysterious.
set -u
for c in ${NAT_BIN:-} "$HOME/lib-target/release/librarian" \
         /mnt/c/Development/repos/TheLibrarian/target/release/librarian; do
  [ -n "$c" ] || continue
  # EXECUTABLE AND NATIVE, both asked. A path that exists is not enough: the
  # Windows binary sits at `target/release/librarian.exe` beside a name that
  # could be anything, and running a PE from here answers the wrong question.
  if [ -x "$c" ] && head -c 4 "$c" 2>/dev/null | grep -q 'ELF'; then
    printf '%s\n' "$c"
    exit 0
  fi
done
cat >&2 <<'MSG'
no Linux-native build of this compiler, so nothing here can measure what its
own linker does - an ELF link from a Windows process goes to the toolchain.
Make one with:
  CARGO_TARGET_DIR=$HOME/lib-target cargo build --release
MSG
exit 1
