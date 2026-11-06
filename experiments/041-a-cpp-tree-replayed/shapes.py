#!/usr/bin/env python3
"""Every top-level AST node a C++ tree hands the walk that has no name.

WHY THIS EXISTS, which is the method lesson of experiment 041.

`interface.rs`'s walk refuses a unit on the FIRST unnameable declaration, and a
replay prints that one error per commit. So each 100-commit run of 041
discovered exactly one node kind: run 1 found `FullComment`, run 2 found
`UsingShadowDecl`, and there was no reason to believe run 3 would be the last.

A harness that reports the first failure is a debugger, not a survey. This is
the survey: it does what the walk does - descend the transparent scopes, apply
the same two skip rules, ask each remaining top-level node for a citable name -
over every unit of the fixture at once, and prints every kind that has none.

It is NOT a second implementation of the walk, and nothing it prints is a key.
It reads the same dump, the same `ownedTagDecl` link and the same enum-constant
rule, and it answers one question: which shapes would refuse a unit. When it
prints nothing, every unit keys, and the replay is worth starting.

Usage:  python3 shapes.py <work-tree>
with <work-tree>-build holding a cmake compile_commands.json.
"""
import json
import os
import subprocess
import sys
from collections import defaultdict

CLANG = "/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158/bin/clang"
WORK = sys.argv[1] if len(sys.argv) > 1 else "/tmp/re2-shapes"
BUILD = WORK + "-build"

TRANSPARENT = {"NamespaceDecl", "LinkageSpecDecl"}


def file_of(node):
    loc = node.get("loc") or {}
    return loc.get("file")


def publish_names(node, owners):
    names = []
    n = node.get("name")
    if n:
        names.append(n)
    else:
        oid = node.get("id")
        if oid in owners:
            names.append(owners[oid])
    if node.get("kind") == "EnumDecl":
        for kid in node.get("inner", []):
            if kid.get("kind") == "EnumConstantDecl" and kid.get("name"):
                names.append(kid["name"])
    return names


def owners_of(decls):
    """typedef_owners: the ownedTagDecl link, as interface.rs reads it."""
    out = {}
    for d in decls:
        if d.get("kind") not in ("TypedefDecl", "TypeAliasDecl"):
            continue
        name = d.get("name")
        if not name:
            continue
        stack = [d.get("type", {})]
        while stack:
            t = stack.pop()
            if not isinstance(t, dict):
                continue
            owned = t.get("ownedTagDecl")
            if isinstance(owned, dict) and owned.get("id"):
                out[owned["id"]] = name
            for v in t.values():
                if isinstance(v, dict):
                    stack.append(v)
    return out


def walk(decls, root, unit, current, unnamed):
    owners = owners_of(decls)
    for d in decls:
        f = file_of(d)
        if f:
            current[0] = f
        file = current[0]
        if not file:
            continue
        kind = d.get("kind", "?")
        if kind.endswith("Comment"):
            continue
        if d.get("isImplicit") is True:
            continue
        if kind in TRANSPARENT:
            walk(d.get("inner", []), root, unit, current, unnamed)
            continue
        full = os.path.realpath(file)
        if full == unit:
            continue
        if not full.startswith(root):
            continue
        if not publish_names(d, owners):
            unnamed[kind].append((os.path.relpath(full, root), d.get("loc", {}).get("line")))


def main():
    cmds = json.load(open(os.path.join(BUILD, "compile_commands.json")))
    cmds = [c for c in cmds if "re2.dir" in c.get("output", "")]
    root = os.path.realpath(WORK)
    unnamed = defaultdict(list)
    failed = []
    for c in cmds:
        unit = os.path.realpath(c["file"])
        parts = c["command"].split()
        flags = []
        i = 1
        while i < len(parts):
            p = parts[i]
            if p in ("-o", "-MT", "-MQ", "-MF"):
                i += 2
                continue
            if p in ("-c",):
                i += 2
                continue
            if p.lower().endswith((".c", ".cc", ".cpp")):
                i += 1
                continue
            flags.append(p)
            i += 1
        r = subprocess.run(
            [CLANG] + flags + ["-Xclang", "-ast-dump=json", "-fsyntax-only", unit],
            capture_output=True, text=True)
        if r.returncode != 0 or not r.stdout:
            failed.append((os.path.basename(unit), (r.stderr or "")[:120]))
            continue
        try:
            tree = json.loads(r.stdout)
        except Exception as e:
            failed.append((os.path.basename(unit), "unreadable dump: %s" % e))
            continue
        walk(tree.get("inner", []), root, unit, [None], unnamed)

    print("units examined: %d" % (len(cmds) - len(failed)))
    for name, why in failed:
        print("  FAILED %s: %s" % (name, why))
    print()
    print("top-level nodes with no citable name, by kind:")
    if not unnamed:
        print("  none - every unit would key")
    for kind, where in sorted(unnamed.items(), key=lambda kv: -len(kv[1])):
        files = sorted({w[0] for w in where})
        print("  %-24s %5d occurrences in %s"
              % (kind, len(where), ", ".join(files[:4])))
        print("      first at %s:%s" % (where[0][0], where[0][1]))


main()
