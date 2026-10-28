#!/usr/bin/env python
"""Generate the change patterns for the C# collection.

Each variant is a single, named kind of edit to Api.cs. The point of the set is
that most of them are invisible to a dependent, and two of them are not.

Expected, if an interface artifact is a usable identity:

    01-07 leave the reference assembly byte-identical
    08-09 change it

Run:  python make-variants.py
"""

from pathlib import Path

HERE = Path(__file__).resolve().parent
BASE = (HERE / "Library" / "Api.cs").read_text(encoding="utf-8")
OUT = HERE / "variants"


def comment(src: str) -> str:
    return src.replace(
        "public int Count => _entries.Count;",
        "// Number of entries currently held.\n    public int Count => _entries.Count;",
    )


def formatting(src: str) -> str:
    return src.replace(
        "    public void Add(string key, string value)\n    {\n        _entries[key] = value;\n    }",
        "    public void Add(string key, string value)\n    {\n\n        _entries[key] = value;\n\n    }",
    )


def body(src: str) -> str:
    """Same signature, different computation. Invisible to a dependent."""
    return src.replace("acc = acc * 31 + part.Length;", "acc = acc * 37 + part.Length + 1;")


def body_other(src: str) -> str:
    """A body change in a different member, to check the result is not an accident."""
    return src.replace(
        'return $"Catalogue with {_entries.Count} entries";',
        'var n = _entries.Count;\n        return $"Catalogue with {n} entries";',
    )


def private_member(src: str) -> str:
    return src.replace(
        "    public int Count => _entries.Count;",
        "    private int _touches;\n\n"
        "    private void Touch() => _touches++;\n\n"
        "    public int Count => _entries.Count;",
    )


def internal_type(src: str) -> str:
    return src + "\ninternal sealed class Scratch\n{\n    public int Value;\n}\n"


def doc_comment(src: str) -> str:
    """A documentation comment. Interesting because docs can be emitted into
    the interface artifact by some toolchains and not others."""
    return src.replace(
        "    public string Describe()",
        "    /// <summary>Human-readable summary of the catalogue.</summary>\n"
        "    public string Describe()",
    )


def new_public(src: str) -> str:
    """Visible. Must change the interface."""
    return src.replace(
        "    public string Describe()",
        "    public void Clear() => _entries.Clear();\n\n    public string Describe()",
    )


def signature(src: str) -> str:
    """Visible. Must change the interface."""
    return src.replace(
        "public static int Fold(IEnumerable<string> parts)",
        "public static long Fold(IEnumerable<string> parts)",
    ).replace("var acc = 17;", "var acc = 17L;")


VARIANTS = [
    ("01-comment", "comment added", comment),
    ("02-formatting", "blank lines inside a method body", formatting),
    ("03-body", "method body changed, signature untouched", body),
    ("04-body-other", "a different method body changed", body_other),
    ("05-private-member", "private field and private method added", private_member),
    ("06-internal-type", "internal type added", internal_type),
    ("07-doc-comment", "documentation comment added", doc_comment),
    ("08-new-public", "new public method added", new_public),
    ("09-signature", "public return type changed", signature),
]


def main() -> None:
    OUT.mkdir(exist_ok=True)
    (OUT / "00-baseline.cs").write_text(BASE, encoding="utf-8", newline="\n")
    for name, description, fn in VARIANTS:
        text = fn(BASE)
        if text == BASE:
            raise SystemExit(f"variant {name} changed nothing - the anchor text moved")
        (OUT / f"{name}.cs").write_text(text, encoding="utf-8", newline="\n")
        print(f"{name:20} {description}")
    print(f"\n{len(VARIANTS) + 1} files in {OUT}")


if __name__ == "__main__":
    main()
