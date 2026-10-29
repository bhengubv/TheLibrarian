"""Produce the C++ Collection's variant files from the baseline.

Each pattern is an exact replacement asserted to match in exactly one place, so
a pattern cannot silently fail to apply. The output is committed literally: the
Collection is the control, and a control rebuilt on every run is not frozen.

Run from the repository root:  python -I <this file>
"""
import os
import sys

MED = "collection/cpp/medium"
base = open(f"{MED}/include/shape.hpp", encoding="utf-8").read()
perim = open(f"{MED}/src/perim.cpp", encoding="utf-8").read()

NL = chr(10)


def sub(text, old, new, what):
    if text.count(old) != 1:
        sys.exit(f"{what}: expected exactly one occurrence of{NL}{old!r}{NL}"
                 f"got {text.count(old)}")
    return text.replace(old, new)


V = {}

# 00 - the baseline itself, kept for diffing.
V["00-baseline/include/shape.hpp"] = base

# 01 - a comment. Nothing may move.
V["01-header-comment/include/shape.hpp"] = sub(
    base,
    "namespace shape {" + NL,
    "namespace shape {" + NL + NL
    + "// A comment added here changes the bytes of this header and nothing else."
    + NL,
    "01")

# 02 - a declaration moved, same text. Nothing may move.
DECL = ('// Declared and defined, and used by exactly one unit. The control for "a'
        + NL + '// change to a declaration nobody reads".' + NL
        + "int unused_here(int n);" + NL + NL)
CONST_COMMENT = ("// A compile-time constant, evaluated in whoever expands it. "
                 "C's macro, with a" + NL)
V["02-header-reorder/include/shape.hpp"] = sub(
    sub(base, DECL, "", "02 remove"),
    CONST_COMMENT, DECL + CONST_COMMENT, "02 insert")

# 03 - a declaration nobody calls. Nothing may move.
V["03-new-decl/include/shape.hpp"] = sub(
    base, "int unused_here(int n);" + NL,
    "int unused_here(int n);" + NL + NL
    + "// Added, declared only, called by nobody." + NL
    + "int fresh_decl(int n);" + NL,
    "03")

# 04 - the template's body. Its instantiators move.
V["04-template-body/include/shape.hpp"] = sub(
    base, "    return v + v;" + NL, "    return v + v + v;" + NL, "04")

# 05 - a private field, appended so w_ and h_ keep their offsets. Whoever
#      constructs a Rect moves; whoever only reads a field does not.
V["05-private-member/include/shape.hpp"] = sub(
    base, "    int w_;" + NL + "    int h_;" + NL,
    "    int w_;" + NL + "    int h_;" + NL + "    int tag_;" + NL, "05")

# 06 - an overload added to an existing name. No call resolves differently, so
#      no object moves - and every user of the name is rebuilt anyway.
V["06-overload-added/include/shape.hpp"] = sub(
    base, "int describe(const Rect& r);" + NL,
    "int describe(const Rect& r);" + NL + "int describe(double d);" + NL, "06")

# 07 - the constexpr function's body. Its caller moves.
V["07-constexpr-body/include/shape.hpp"] = sub(
    base, "    return n * SCALE;" + NL, "    return n * SCALE + 1;" + NL, "07")

# 08 - the constant's value. Whoever expands it moves.
V["08-constant-value/include/shape.hpp"] = sub(
    base, "constexpr int SCALE = 2;", "constexpr int SCALE = 3;", "08")

# 09 - an in-class inline body. Its callers move.
V["09-inline-method-body/include/shape.hpp"] = sub(
    base, "    int area() const { return w_ * h_; }",
    "    int area() const { return w_ * h_ * 2; }", "09")

# 10 - a body defined in a .cpp. Only that unit moves.
V["10-cpp-body/src/perim.cpp"] = sub(
    perim, "    return twice(r.width()) + twice(r.height()) + adjust;" + NL,
    "    return twice(r.width()) + twice(r.height()) + adjust + 1;" + NL, "10")

# 11 - a virtual function added to a class template. The vtable layout changes,
#      so every unit that emits that vtable moves.
TAG = "    virtual int tag() const { return 1; }" + NL
V["11-virtual-added/include/shape.hpp"] = sub(
    base, TAG, TAG + "    virtual int rank() const { return 2; }" + NL, "11")

for rel, text in V.items():
    path = os.path.join(MED, "variants", rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    # LF unconditionally: a variant differing from the baseline only in line
    # endings is a change pattern nobody wrote.
    with open(path, "w", encoding="utf-8", newline=NL) as f:
        f.write(text)
    print("wrote", rel)
