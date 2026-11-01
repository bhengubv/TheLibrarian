#!/usr/bin/env bash
#
# The system include path, asked of the toolchain rather than guessed.
#
# `cc -E -Wp,-v -` prints the directories the real driver searches, in order.
# Hard-coding `/usr/include` works until it does not: a distribution puts the
# multiarch headers in `/usr/include/x86_64-linux-gnu`, and gcc's own
# `stddef.h`, `stdarg.h` and `limits.h` live inside the gcc installation, which
# moves with every gcc release.
#
# So the list is read from the toolchain standing next to us. `librarian cc`
# then takes it as declared facts on its command line - never from the
# environment - which is identity.rs's rule: a toolchain path that affects the
# result is a fact in the key, not ambient state.
set -u
CC=${CC:-cc}
command -v "$CC" >/dev/null 2>&1 || { echo "no $CC" >&2; exit 1; }
"$CC" -E -Wp,-v -xc /dev/null 2>&1 \
  | sed -n '/#include <...> search starts here/,/End of search list/p' \
  | grep '^ ' \
  | sed 's/^ *//' \
  | while read -r d; do
      [ -d "$d" ] && printf -- '-isystem\n%s\n' "$d"
    done
