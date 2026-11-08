"""Print what a Python module publishes, and nothing else.

The parse is Python's own - `ast`, the module the interpreter itself uses - so
the question "what does this file declare" is answered by the language rather
than by a scanner that has to be taught each shape. The printing is ours, and
that is the honest difference between this route and Swift's: Swift's compiler
publishes an interface, Python's does not, so this is the strongest footing
Python offers rather than the same footing.

What is published, by Python's own rule:

  * `__all__`, when a module states one. Then that list IS the surface and
    nothing else is printed, because the module has said so.
  * otherwise every module-level name not beginning with an underscore.
  * a class publishes its non-underscore methods and its annotated fields.

What is deliberately NOT printed:

  * bodies. A function's statements are its own business.
  * docstrings. A dependent cannot see them, so a reworded docstring must not
    move the surface - the defect this whole project exists to remove.
  * default VALUES. `def f(n=1)` and `def f(n=2)` publish the same signature.
    The value changes behaviour, and behaviour is not what decides whether a
    dependent has to be rebuilt.
  * decorators' arguments, for the same reason, though the decorator's NAME is
    printed because it can change what the name means.

Output is one declaration per line, sorted, so two runs over the same bytes
print the same text in the same order. Determinism is the floor everything
else rests on.

Usage: python tools/py-surface.py <file.py>...
"""

import ast
import sys


def annotation(node):
    """A type annotation as written, or nothing."""
    if node is None:
        return ""
    try:
        return ast.unparse(node)
    except Exception:
        # An annotation this Python cannot unparse is not a reason to refuse
        # the file. Naming it as present-but-unreadable keeps the surface
        # moving when it changes, which is the safe direction.
        return "<unreadable>"


def signature(fn):
    """The parameters a caller must satisfy, without their default VALUES."""
    a = fn.args
    parts = []
    for group, prefix in ((a.posonlyargs, ""), (a.args, "")):
        for arg in group:
            ann = annotation(arg.annotation)
            parts.append(f"{prefix}{arg.arg}: {ann}" if ann else arg.arg)
    if a.posonlyargs:
        parts.insert(len(a.posonlyargs), "/")
    if a.vararg:
        parts.append("*" + a.vararg.arg)
    elif a.kwonlyargs:
        parts.append("*")
    for arg in a.kwonlyargs:
        ann = annotation(arg.annotation)
        parts.append(f"{arg.arg}: {ann}" if ann else arg.arg)
    if a.kwarg:
        parts.append("**" + a.kwarg.arg)
    # The COUNT of defaults is published, not their values: a parameter
    # becoming optional changes what callers may write, and the value it takes
    # does not.
    optional = len(a.defaults) + sum(1 for d in a.kw_defaults if d is not None)
    tail = annotation(fn.returns)
    out = "(" + ", ".join(parts) + ")"
    if optional:
        out += f" optional={optional}"
    if tail:
        out += f" -> {tail}"
    return out


def decorators(node):
    names = []
    for d in node.decorator_list:
        target = d.func if isinstance(d, ast.Call) else d
        try:
            names.append("@" + ast.unparse(target))
        except Exception:
            names.append("@<unreadable>")
    return names


def public(name, allowed):
    if allowed is not None:
        return name in allowed
    return not name.startswith("_")


def declared_names(body):
    """Every name a statement list binds, for the __all__ check."""
    out = []
    for node in body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            out.append(node.name)
        elif isinstance(node, ast.Assign):
            for t in node.targets:
                if isinstance(t, ast.Name):
                    out.append(t.id)
        elif isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name):
            out.append(node.target.id)
    return out


def dunder_all(tree):
    """The module's own statement of what it publishes, if it makes one."""
    for node in tree.body:
        targets = []
        if isinstance(node, ast.Assign):
            targets = node.targets
        elif isinstance(node, ast.AnnAssign):
            targets = [node.target]
        for t in targets:
            if isinstance(t, ast.Name) and t.id == "__all__":
                value = node.value
                if isinstance(value, (ast.List, ast.Tuple)):
                    names = set()
                    for el in value.elts:
                        if isinstance(el, ast.Constant) and isinstance(el.value, str):
                            names.add(el.value)
                    return names
    return None


def walk(body, allowed, prefix, rows):
    for node in body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            if not public(node.name, allowed):
                continue
            kind = "async def" if isinstance(node, ast.AsyncFunctionDef) else "def"
            marks = " ".join(decorators(node))
            line = f"{kind} {prefix}{node.name}{signature(node)}"
            rows.append(f"{line} {marks}".rstrip())
        elif isinstance(node, ast.ClassDef):
            if not public(node.name, allowed):
                continue
            bases = ", ".join(annotation(b) for b in node.bases)
            marks = " ".join(decorators(node))
            rows.append(f"class {prefix}{node.name}({bases}) {marks}".rstrip())
            # Inside a class every non-underscore member is published, whatever
            # the module's __all__ says: __all__ governs the module's names.
            walk(node.body, None, f"{prefix}{node.name}.", rows)
        elif isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name):
            if public(node.target.id, allowed):
                rows.append(
                    f"field {prefix}{node.target.id}: {annotation(node.annotation)}"
                )
        elif isinstance(node, ast.Assign):
            for t in node.targets:
                if isinstance(t, ast.Name) and public(t.id, allowed):
                    rows.append(f"name {prefix}{t.id}")


def surface(path):
    with open(path, "rb") as fh:
        source = fh.read()
    tree = ast.parse(source, filename=path)
    allowed = dunder_all(tree)
    rows = []
    if allowed is not None:
        # A module that states __all__ has answered the question. A name in it
        # that the module does not define is still published - it was imported
        # and re-exported, which is a surface of its own.
        here = set(declared_names(tree.body))
        for name in sorted(allowed - here):
            rows.append(f"reexport {name}")
    walk(tree.body, allowed, "", rows)
    rows.sort()
    return rows


def main(argv):
    if not argv:
        print("py-surface needs at least one file", file=sys.stderr)
        return 2
    for path in argv:
        try:
            rows = surface(path)
        except SyntaxError as e:
            # A file this Python cannot parse is a refusal, not an empty
            # surface. An empty surface would claim the file publishes
            # nothing, which is the dangerous direction.
            print(f"{path}: cannot parse: {e}", file=sys.stderr)
            return 1
        # The path is deliberately NOT printed. It is provenance - a fact about
        # the run rather than about what the module publishes - and printing it
        # made every copy of the same module a different surface. That is the
        # defect experiment 044 lifted out of Swift's interface header, arriving
        # here in a file I wrote myself.
        for row in rows:
            print(row)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
