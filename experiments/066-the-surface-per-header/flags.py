# The units and the flags, read out of the project's own compile database.
#
# ONE FLAG SET FOR EVERY UNIT, and the run prints what it used. `librarian
# unit` takes one toolchain declaration after `--` for all its sources,
# which is the right shape for the question this experiment asks - a stub
# and a unit have to be parsed under the SAME flags or a disagreement
# between them says nothing about who included the header.
#
# libuv's units differ in almost nothing. A unit that will not parse under
# these flags is a refusal the binary reports and this harness prints; it is
# never skipped, because a gate over the units that happened to parse is a
# gate that cannot fail.
import json
import os
import shlex
import sys

cdb, tree, work = sys.argv[1], sys.argv[2], sys.argv[3]
root = os.path.realpath(tree)
rows = json.load(open(cdb))

# ONE ROW PER FILE, AND THE LIBRARY ONLY.
#
# The first run of this harness reported 473 units where 037 reports 35, and
# both read the same compile database. libuv configures the same source twice
# - once for the shared object and once for the static archive - and the test
# suite and the fuzzers add hundreds more. A unit counted twice is derived
# twice and compiled twice, and the cost table would have said the derivation
# cost half what it does.
#
# 037's figure is the library at HEAD, so this takes the same set and PRINTS
# what it dropped. A harness that quietly narrows its input is a harness whose
# number cannot be compared with the one it is being compared to.
units = []
seen = set()
dropped_duplicate = 0
dropped_not_library = 0
flags = None
# Arguments that name an output or a dependency file, and the one that
# follows them. They are per-invocation and nothing to do with the parse.
takes_a_value = ("-o", "-MF", "-MT", "-MQ")
alone = ("-c", "-MD", "-MMD", "-MP")

for r in rows:
    f = os.path.realpath(os.path.join(r.get("directory", tree), r["file"]))
    if not f.endswith(".c") or not f.startswith(root):
        continue
    rel = f[len(root) + 1:].replace("\\", "/")
    if not rel.startswith("src/"):
        dropped_not_library += 1
        continue
    if f in seen:
        dropped_duplicate += 1
        continue
    seen.add(f)
    units.append(f)
    if flags is not None:
        continue
    parts = shlex.split(r["command"]) if "command" in r else list(r["arguments"])
    keep = []
    skip = 0
    for p in parts[1:]:
        if skip:
            skip -= 1
            continue
        if p in takes_a_value:
            skip = 1
            continue
        if p in alone:
            continue
        if p.endswith(".c") or p.endswith(".o"):
            continue
        keep.append(p)
    flags = keep

units.sort()
with open(os.path.join(work, "units.txt"), "w") as f:
    f.write("\n".join(units) + "\n")
with open(os.path.join(work, "flags.txt"), "w") as f:
    f.write(" ".join(flags or []) + "\n")
print(
    "units %d, flags %d, dropped %d duplicate and %d outside src/"
    % (len(units), len(flags or []), dropped_duplicate, dropped_not_library)
)
