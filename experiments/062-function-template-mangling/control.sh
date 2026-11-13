#!/usr/bin/env bash
# g++'s mangled names for the template shapes in control.cpp, then the same
# list demangled, so each spelling can be read beside the declaration it
# belongs to.
#
set -u
D=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
W=${W:-$D/work}
mkdir -p "$W"
g++ -std=c++11 -c "$D/control.cpp" -o "$W/control.o" || exit 1
nm --defined-only "$W/control.o" | awk '{print $3}' | grep -E '^_Z' | sort > "$W/names"
echo "######## mangled ########"
cat "$W/names"
echo "######## demangled, same order ########"
c++filt < "$W/names"
