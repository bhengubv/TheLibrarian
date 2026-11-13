#!/usr/bin/env bash
# THE CORPUS: six C++ units over three headers, and nothing outside itself.
#
# Six rather than one because the claim being tested is about SKIPPING, and a
# one-unit tree cannot show a skip. tinyxml2 - the real C++ tree this compiler
# is proven on - is two units, so it cannot either; it is the second gate here
# for being real code, not for being many units.
#
# Nothing outside itself because the gate is about the build's decisions, and a
# unit that opens forty libstdc++ headers makes every key depend on which
# libstdc++ is installed. The headers here are the project's own, which is
# where an edit in a real build comes from anyway.
#
# Who reads what, which is the whole point of the table:
#
#   shared.h   a b c
#   maths.h    b d
#   text.h     e f
set -u
T=${1:?where to write the tree}
mkdir -p "$T"

cat > "$T/shared.h" <<'H'
struct Config {
    int width;
    int height;
};

int area_of(const Config& c);
H

cat > "$T/maths.h" <<'H'
inline int doubled(int n) { return n * 2; }
inline int squared(int n) { return n * n; }
H

cat > "$T/text.h" <<'H'
struct Counter {
    int seen;
    void bump() { seen = seen + 1; }
    int total() const { return seen; }
};
H

cat > "$T/a.cpp" <<'C'
#include "shared.h"
int area_of(const Config& c) { return c.width * c.height; }
C

cat > "$T/b.cpp" <<'C'
#include "shared.h"
#include "maths.h"
int big_area(const Config& c) { return doubled(area_of(c)); }
C

cat > "$T/c.cpp" <<'C'
#include "shared.h"
int width_of(const Config& c) { return c.width; }
C

cat > "$T/d.cpp" <<'C'
#include "maths.h"
int quadrupled(int n) { return doubled(doubled(n)); }
C

cat > "$T/e.cpp" <<'C'
#include "text.h"
int count_to(int n) {
    Counter k;
    k.seen = 0;
    for (int i = 0; i < n; i = i + 1) { k.bump(); }
    return k.total();
}
C

cat > "$T/f.cpp" <<'C'
#include "text.h"
int one_more(int start) {
    Counter k;
    k.seen = start;
    k.bump();
    return k.total();
}
C
echo "wrote 6 units and 3 headers into $T"
