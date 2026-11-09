"""Write the toolchain's own tsconfig for an ArkTS tree, for `--base-config`.

The product's ArkTS route reads its settings from a config file because three
of them have no command-line flag, and this writes the one the caller declares.
Everything in it is a fact about the SDK or about the project, never about the
route:

  1. `compilerOptions`, lifted whole out of the SDK's own
     `ets-loader/tsconfig.json`. The `ets` block is the one that matters: it is
     the table of ArkUI component names, decorators and builder forms, and the
     patched compiler needs it to parse `Column() {` inside `build()`.
  2. `baseUrl`, over a directory holding the SDK's three declaration sets -
     `api` for `@ohos.*`, `kits` for `@kit.*`, `arkts` for `@arkts.*`. tsc
     takes one baseUrl and the real build maps all three through `paths`.
  3. `paths` for the project's OWN module aliases, read out of its
     `oh-package.json5` files, which is what `ohpm` resolves. Reading them is
     mechanical; guessing them would not be.
  4. `files` holding ArkUI's global declarations, which are script files rather
     than modules and so have to be inputs. The route appends each unit's
     sources to this list.

Usage:
  python arkts-base-config.py <out.json> <sdk-tsconfig> <tree> <decls> <globals>
"""

import io
import json
import os
import re
import sys


def aliases_of(tree):
    """Every module name the project declares, mapped to where it is.

    BOTH manifests, because a history spans the change. `oh-package.json5` is
    the modern one; before it, an OpenHarmony module declared itself in a plain
    `package.json`, with the same `"name"` and `"main"` keys. Reading only the
    modern file left the older era of a tree unresolvable, and that is not a
    small effect: 14 of 14 sampled refusals in one slice of 058's first proper
    ArkTS replay were `Cannot find module '@ohos/utils/…'` - a module the tree
    declared all along, in the file this did not read.
    """
    paths, names = {}, []
    for root, dirs, files in os.walk(tree):
        dirs[:] = [d for d in dirs if d not in ("oh_modules", "node_modules", ".git")]
        manifest = ("oh-package.json5" if "oh-package.json5" in files
                    else "package.json" if "package.json" in files else None)
        if manifest is None:
            continue
        text = io.open(os.path.join(root, manifest), encoding="utf-8",
                       errors="replace").read()
        name = re.search(r'"name"\s*:\s*"([^"]+)"', text)
        if not name:
            continue
        name = name.group(1)
        here = root.replace("\\", "/")
        entry = re.search(r'"main"\s*:\s*"([^"]+)"', text)
        paths[name + "/*"] = [here + "/*"]
        paths[name] = [here + "/" + (entry.group(1) if entry else "index.ets")]
        names.append(name)
    return paths, names


def relaxed(text):
    """A tsconfig is JSON5, and the SDKs differ on how much of it they use.

    API 18's `ets-loader/tsconfig.json` is strict JSON and parsed straight
    away; API 26's is not, and reading it with `json.loads` threw. So line
    comments and trailing commas are removed before parsing - the two
    extensions that actually appear - rather than taking a JSON5 dependency
    for one file. String contents are left alone, which is why this walks the
    text instead of running a regex over it.
    """
    out, i, n, in_str, esc = [], 0, len(text), False, False
    while i < n:
        c = text[i]
        if in_str:
            out.append(c)
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                in_str = False
            i += 1
            continue
        if c == '"':
            in_str = True
            out.append(c)
            i += 1
            continue
        if text.startswith("//", i):
            while i < n and text[i] != "\n":
                i += 1
            continue
        if text.startswith("/*", i):
            end = text.find("*/", i + 2)
            i = n if end < 0 else end + 2
            continue
        out.append(c)
        i += 1
    cleaned = "".join(out)
    # A trailing comma before } or ] is the other extension in use.
    cleaned = re.sub(r",(\s*[}\]])", r"\1", cleaned)
    return json.loads(cleaned)


def main():
    out, sdk_tsconfig, tree, decls, globals_ = sys.argv[1:6]

    options = relaxed(io.open(sdk_tsconfig, encoding="utf-8").read())["compilerOptions"]
    paths, names = aliases_of(tree)
    options["baseUrl"] = decls.replace("\\", "/")
    options["paths"] = paths

    config = {"compilerOptions": options, "files": [globals_.replace("\\", "/")]}
    io.open(out, "w", encoding="utf-8").write(json.dumps(config, indent=1))

    print("  base config  %s" % out)
    print("  ets block    %s" % ("present" if "ets" in options else "MISSING - it will not parse"))
    print("  aliases      %d read out of the project's own oh-package.json5 files" % len(names))


if __name__ == "__main__":
    main()
