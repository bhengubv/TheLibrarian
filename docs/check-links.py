"""Check every markdown link in this repository resolves.

Run every time a document changes. This project cross-references heavily - a
result that restates an earlier one links to it, and a reader who follows a
broken link to a correction reads the uncorrected claim instead. It had been
done ad hoc from the shell, which means it had been done when remembered.

Checks relative file links, and `#anchor` fragments against the headings of the
file they point into, using GitHub's slug rules.
"""
import os
import re
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                    ".."))
SKIP = {".git", "target", "node_modules", "__pycache__"}
LINK = re.compile(r"\[(?:[^\]\[]|\[[^\]]*\])*\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
HEADING = re.compile(r"^(#{1,6})\s+(.*?)\s*#*$", re.M)
# Inside a fenced block a line starting with # is a comment, not a heading.
FENCE = re.compile(r"^(?:```|~~~)")


def slug(text):
    """GitHub's heading anchor: lowercase, links unwrapped, punctuation
    dropped except hyphens, spaces to hyphens."""
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"[`*_~]", "", text)
    text = text.strip().lower()
    text = re.sub(r"[^\w\s-]", "", text, flags=re.UNICODE)
    return re.sub(r"\s+", "-", text)


def headings(path):
    out = set()
    try:
        text = open(path, encoding="utf-8").read()
    except OSError:
        return out
    fenced = False
    for line in text.splitlines():
        if FENCE.match(line.strip()):
            fenced = not fenced
            continue
        if fenced:
            continue
        m = HEADING.match(line)
        if m:
            out.add(slug(m.group(2)))
    return out


def markdown_files():
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = [d for d in dirnames if d not in SKIP]
        for fn in filenames:
            if fn.endswith(".md"):
                yield os.path.join(dirpath, fn)


def main():
    cache = {}
    broken, checked = [], 0
    for path in markdown_files():
        text = open(path, encoding="utf-8").read()
        here = os.path.dirname(path)
        for target in LINK.findall(text):
            if re.match(r"^[a-z][a-z0-9+.-]*:", target) or \
                    target.startswith("//"):
                continue        # external, not ours to check
            checked += 1
            file_part, _, anchor = target.partition("#")
            dest = path if not file_part else os.path.normpath(
                os.path.join(here, file_part))
            rel = os.path.relpath(path, ROOT)
            if not os.path.exists(dest):
                broken.append(f"{rel}: {target} -> no such file")
                continue
            if anchor and dest.endswith(".md"):
                if dest not in cache:
                    cache[dest] = headings(dest)
                if slug(anchor) not in cache[dest]:
                    broken.append(f"{rel}: {target} -> no such heading")
    print(f"{checked} local link(s) checked across "
          f"{len(list(markdown_files()))} file(s)")
    for b in broken:
        print(f"  BROKEN  {b}")
    if broken:
        sys.exit(f"{len(broken)} broken link(s)")
    print("all resolve")


if __name__ == "__main__":
    main()
