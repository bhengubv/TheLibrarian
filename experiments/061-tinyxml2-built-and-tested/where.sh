#!/usr/bin/env bash
# WHERE THE WORKING TREE LIVES.
#
# NOT /tmp: WSL2 shuts the distribution down when it is idle and /tmp goes
# with it, which silently threw away an instrumented copy of the source and
# made the next measurement look like the instrumentation had done nothing.
#
# Sourced by the scripts next to it; every path is derived from this file's own
# location, so the experiment runs wherever the checkout is.
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
SRC=$(cd "$HERE/../.." && pwd)
T=$HERE/tx2-src
W=$HERE/tx2-work
REF=${REF:-$(cd "$SRC/../reference/tinyxml2" 2>/dev/null && pwd)}
BIN=${BIN:-$SRC/target/debug/librarian.exe}
[ -x "$BIN" ] || BIN=$SRC/target/debug/librarian
