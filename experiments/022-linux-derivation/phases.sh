#!/usr/bin/env bash
#
# Experiment 022 - is the cost problem a Windows problem?
#
# Plan 5 item D, and the largest open flank [Plan 4's verdict](../../docs/VERDICT-4.md)
# left. Every ratio in it is dominated by `windows.h`: experiment 020 measured
# this project's own declarations at 10.46% of a unit's AST, and 021 measured
# the JSON round trip at 70-80% of a derivation. Against glibc the AST should be
# a fraction of the size, and if the ratio falls with it then Plan 4's FAIL is a
# platform result rather than a native-code one, and the claim changes shape
# instead of needing a clang plugin.
#
# Four steps per unit, the same four 020 measured on Windows, so the comparison
# is like for like:
#
#   compile      -c -O2
#   parse        -fsyntax-only
#   preprocess   -E -P
#   ast dump     -Xclang -ast-dump=json -fsyntax-only, and its size
#
# `src/fs-poll.c` is compiled on both platforms, and it is the row that carries
# the comparison.
#
# WHAT THIS DOES NOT MEASURE, STATED HERE BECAUSE IT BOUNDS THE CLAIM.
#
# `librarian` is a Windows binary and is not run here, so 021's full
# decomposition - which includes OUR reading of the JSON back and OUR walk over
# it - is not reproduced. What this measures is the compiler's side: parse,
# preprocess, and writing the AST out. Our read-back scales with the size of
# that AST, so a smaller dump shrinks it; the point of the result below is that
# the compile shrinks too.
#
# TWO CONTROLS, BOTH OF WHICH CHANGED WHAT COULD BE CLAIMED.
#
# The filesystem. Reading the units over /mnt/c is a 9p mount and slow, which
# would measure the mount rather than the compiler. Both are measured.
#
# The attribution. 020 put the project's own declarations at 10.46% of a unit's
# AST on Windows. Asking the same question here is what says whether the AST is
# large for the same reason on both platforms.
#
# It installs nothing. It reads one binary from the AOSP prebuilts and libuv
# from wherever LIBUV points, and writes only under /tmp. Run it inside WSL, or
# on any Linux with clang:
#
#   bash experiments/022-linux-derivation/phases.sh
#
set -u

# An AOSP prebuilt clang, because it is already on this machine and no install
# is needed. 21.0.0 against the Windows side's 21.1.6 - a near match, and far
# closer than Ubuntu 24.04's apt clang, which is 18.
CC=${CC:-/home/geektrading/android/prebuilts/clang/host/linux-x86/clang-r574158/bin/clang}
LIBUV=${LIBUV:-/mnt/c/Development/repos/reference/libuv}
OUT=${OUT:-/tmp/librarian-022}
RUNS=${RUNS:-3}

command -v "$CC" >/dev/null 2>&1 || [ -x "$CC" ] || {
  echo "no clang at $CC; set CC to one" >&2; exit 1; }
[ -d "$LIBUV" ] || { echo "no libuv at $LIBUV; set LIBUV" >&2; exit 1; }
mkdir -p "$OUT" || exit 1

# libuv's own defines for a unix build, from its CMakeLists.
FLAGS=(-O2 -std=c11 -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64
       -D_LARGEFILE_SOURCE -DNDEBUG)

now() { date +%s%N; }

# The fastest of RUNS rather than the median: this is a shared machine, and the
# floor is the figure least polluted by whatever else was running.
best() {
  local b=999999999 i t0 t1 ms
  for i in $(seq "$RUNS"); do
    t0=$(now); "$@" >/dev/null 2>/dev/null; t1=$(now)
    ms=$(( (t1 - t0) / 1000000 ))
    [ "$ms" -lt "$b" ] && b=$ms
  done
  echo "$b"
}

measure_tree() {
  local root="$1" label="$2"
  local f=("${FLAGS[@]}" -I"$root/include" -I"$root/src")
  printf '%-22s %9s %9s %9s %9s %10s %9s\n' \
    "UNIT ($label)" COMPILE PARSE PREPROC AST-DUMP "AST MB" "RATIO"
  local rel
  for rel in src/fs-poll.c src/unix/core.c src/unix/linux.c; do
    local src="$root/$rel"
    [ -f "$src" ] || { echo "  skip $rel: not present"; continue; }
    if ! "$CC" "${f[@]}" -fsyntax-only "$src" >/dev/null 2>"$OUT/err"; then
      echo "  skip $rel: will not parse here"
      sed 's/^/    /' < "$OUT/err" | head -2
      continue
    fi
    local c p e a bytes kb
    c=$(best "$CC" "${f[@]}" -c "$src" -o "$OUT/probe.o")
    p=$(best "$CC" "${f[@]}" -fsyntax-only "$src")
    e=$(best "$CC" "${f[@]}" -E -P "$src")
    a=$(best "$CC" "${f[@]}" -Xclang -ast-dump=json -fsyntax-only "$src")
    "$CC" "${f[@]}" -Xclang -ast-dump=json -fsyntax-only "$src" \
      > "$OUT/ast.json" 2>/dev/null
    bytes=$(stat -c %s "$OUT/ast.json")
    kb=$(( $(stat -c %s "$src") / 1024 ))
    [ "$c" -gt 0 ] || { echo "  skip $rel: compile measured at 0 ms"; continue; }
    printf '%-22s %6d ms %6d ms %6d ms %6d ms %9.1f %8.2fx\n' \
      "$(basename "$rel") (${kb}K)" "$c" "$p" "$e" "$a" \
      "$(awk "BEGIN{printf \"%.1f\", $bytes/1048576}")" \
      "$(awk "BEGIN{printf \"%.2f\", ($a+$e)/$c}")"
    printf '%-22s parse/compile %sx\n' "" \
      "$(awk "BEGIN{printf \"%.2f\", $p/$c}")"
  done
}

echo "######## Experiment 022: the derivation on Linux, against glibc ########"
echo "clang:  $("$CC" --version 2>&1 | head -1)"
echo "target: $("$CC" --version 2>&1 | sed -n 2p)"
echo "runs:   $RUNS per point, fastest reported"
echo "RATIO is (ast-dump + preprocess) / compile: what a derivation costs in"
echo "compiler time alone. The bar from Plan 4's verdict is 0.77."
echo

measure_tree "$LIBUV" "over \$LIBUV"

echo
echo "=== control 1: the filesystem ==="
echo "Reading over /mnt/c is a 9p mount. If the ratio moves on a local copy,"
echo "these figures are measuring the mount rather than the compiler."
LOCAL="$OUT/libuv"
if [ ! -d "$LOCAL/src" ]; then
  mkdir -p "$LOCAL"
  cp -r "$LIBUV/include" "$LIBUV/src" "$LOCAL/" 2>/dev/null
fi
if [ -d "$LOCAL/src" ]; then
  measure_tree "$LOCAL" "local disk"
else
  echo "  could not copy the tree locally; control not run"
fi

echo
echo "=== control 2: whose declarations are in the AST ==="
echo "020 measured the project's own at 10.46% of a unit's AST on Windows."
if ! command -v python3 >/dev/null 2>&1; then
  echo "  no python3; attribution not run"
  exit 0
fi
ROOT="$LOCAL"; [ -d "$ROOT/src" ] || ROOT="$LIBUV"
"$CC" "${FLAGS[@]}" -I"$ROOT/include" -I"$ROOT/src" \
  -Xclang -ast-dump=json -fsyntax-only "$ROOT/src/fs-poll.c" \
  > "$OUT/ast.json" 2>/dev/null
python3 - "$OUT/ast.json" "$ROOT" <<'PY'
import json, os, sys
path, root = sys.argv[1], os.path.realpath(sys.argv[2])
top = json.load(open(path)).get("inner", [])
# clang delta-encodes locations: a declaration omits `file` when it is the same
# as the previous one, so the list is walked in order with the current file
# carried forward. Getting that wrong attributes everything to the first file
# and yields a precise-looking number that means nothing.
cur, by, total = "<none>", {}, 0
for d in top:
    loc = d.get("loc") or {}
    f = loc.get("file") or (d.get("range") or {}).get("begin", {}).get("file")
    if f:
        cur = f
    n = len(json.dumps(d, separators=(",", ":")))
    total += n
    row = by.setdefault(cur, [0, 0]); row[0] += n; row[1] += 1
if sum(v[1] for v in by.values()) != len(top):
    sys.exit("  the declarations do not sum to the top-level count, so the "
             "attribution is wrong")
def ours(p):
    try:
        return os.path.realpath(p).startswith(root)
    except Exception:
        return False
o = sum(v[0] for k, v in by.items() if ours(k))
on = sum(v[1] for k, v in by.items() if ours(k))
print(f"  {len(top)} top-level declarations, {total/1048576:.1f} MB re-serialised")
print(f"  libuv's own      {o/1024:>8.0f} KB  {on:>6} decls")
print(f"  everything else  {(total-o)/1048576:>8.1f} MB  {len(top)-on:>6} decls")
print(f"  libuv is {o/total*100:.2f}% of its own unit's AST"
      f"   (Windows, experiment 020: 10.46%)")
print("  largest contributors:")
for k, (sz, n) in sorted(by.items(), key=lambda kv: -kv[1][0])[:6]:
    print(f"    {sz/1048576:7.2f} MB {n:>6} decls  {os.path.basename(k)}"
          + ("   <- ours" if ours(k) else ""))
PY
