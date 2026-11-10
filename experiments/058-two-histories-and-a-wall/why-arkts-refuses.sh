#!/usr/bin/env bash
# Why ArkTS's replay cannot be published, measured in two arms rather than
# asserted in one sentence.
#
# The route is 045's: the OpenHarmony SDK's own patched TypeScript, which reads
# `.ets`, parses `struct` and the state decorators, and emits `.d.ets`. On
# 045's fixture - one self-contained module, no ArkUI - it works, and that is
# what ArkTS's rung 5 rests on. This points it at a real HarmonyOS application.
#
#   ARM A  the product's route exactly as it stands: `librarian interface
#          --language arkts`, which hands tsc its options as COMMAND-LINE
#          FLAGS.
#   ARM B  the same compiler, the same files, driven by a tsconfig that carries
#          the SDK's own `compilerOptions.ets` block - the table of component
#          names, decorators and builder forms that tells the patched compiler
#          ArkUI's grammar exists. There is no CLI flag for it: it can only
#          come from a config file, and the product has no way to write one.
#
# The difference between the arms is the finding. A TS1005 at
#
#     build() {
#       Column() {
#
# is the ArkUI builder body, and no combination of flags makes tsc read it;
# with the `ets` block in a tsconfig the same file parses. So ArkTS's rung 7 is
# not blocked by a fixture or by an SDK version, it is blocked by HOW the
# product invokes the compiler.
#
# Arm B is raw tsc, not the product, and is labelled as such throughout: it
# measures what the route WOULD refuse, not a surface anybody can key yet.
#
# Writes only under WORK.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN=${BIN:-"$ROOT/target/debug/librarian.exe"}
[ -x "$BIN" ] || { echo "build it first: cargo build"; exit 1; }

TREE=${TREE:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/claude-fixtures/applications_settings"}
SDK=${SDK:-/c/Development/toolchains/arkts/sdk/ets}
ETSC=${ETSC:-"$SDK/build-tools/ets-loader/node_modules/typescript/lib/tsc.js"}
SDK_TSCONFIG=${SDK_TSCONFIG:-"$SDK/build-tools/ets-loader/tsconfig.json"}
WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-058-arkts"}
N=${N:-40}
PY=${PY:-python}

[ -d "$TREE" ] || { echo "no tree at $TREE"; exit 1; }
[ -f "$ETSC" ] || { echo "no ets-loader tsc at $ETSC"; exit 1; }
[ -f "$SDK_TSCONFIG" ] || { echo "no SDK tsconfig at $SDK_TSCONFIG"; exit 1; }
command -v node >/dev/null || { echo "node is not on PATH"; exit 1; }
command -v "$PY" >/dev/null || { echo "no $PY on PATH"; exit 1; }

rm -rf "$WORK"; mkdir -p "$WORK"
DECLS="$WORK/sdk-decls"; GLOBALS="$WORK/arkui-globals.d.ts"

# THREE declaration directories, not one. `@ohos.*` is in api/, `@kit.*` in
# kits/ and `@arkts.*` in arkts/, and tsc takes a single --baseUrl. The real
# build maps all three through tsconfig `paths`.
mkdir -p "$DECLS"
for d in api kits arkts; do
  [ -d "$SDK/$d" ] && cp -r "$SDK/$d/." "$DECLS/"
done

# ArkUI's GLOBAL declarations are separate .d.ts files and are not modules, so
# they have to be inputs. One barrel of references is one argument instead of
# 122.
# TWO directories of globals, not one. `component/` holds ArkUI's component
# types; `build-tools/ets-loader/declarations/` holds `global.d.ts` - console,
# setTimeout, the things every file uses - and leaving it out produced
# `TS2584: Cannot find name` on 6 of 24 sampled files, which reads like the
# tree's fault and is the harness's.
: > "$GLOBALS"
for d in "$SDK/component" "$SDK/build-tools/ets-loader/declarations"; do
  [ -d "$d" ] || continue
  for f in "$d"/*.d.ts; do
    [ -f "$f" ] || continue
    printf '/// <reference path="%s" />\n' "$(cygpath -m "$f")" >> "$GLOBALS"
  done
done

echo
echo "tree      $TREE"
echo "compiler  $ETSC"
echo "sdk       $DECLS   ($(ls "$DECLS" | wc -l) declaration entries)"

# A fixed sample, every Nth file, so the figure is reproducible rather than a
# different N every run.
find "$TREE" -name '*.ets' -not -path '*/ohosTest/*' | sort > "$WORK/all.txt"
total=$(wc -l < "$WORK/all.txt")
step=$(( total / N ))
# `NR % 1` is always 0, so a step of 1 sampled NOTHING and the run reported
# "0 of 30 .ets files" and "surfaced 0, refused 0" - a silent zero that looks
# like a result. A tree with fewer files than the sample size takes all of
# them.
if [ "$step" -le 1 ]; then
  cp "$WORK/all.txt" "$WORK/sample.txt"
else
  awk -v s="$step" 'NR % s == 1' "$WORK/all.txt" | head -"$N" > "$WORK/sample.txt"
fi
# The same list in a form a Windows tsc can open. `find` prints /c/Users/...
# and tsc reported TS6053 "file not found" on all 24 of them, which looked
# like a result and was a path bug.
: > "$WORK/sample-m.txt"
while IFS= read -r f; do cygpath -m "$f" >> "$WORK/sample-m.txt"; done <"$WORK/sample.txt"
echo "sample    $(wc -l < "$WORK/sample.txt") of $total .ets files, every ${step}th"
echo

# ---------------------------------------------------------------- ARM A ----
# THE OPTIONS v3 PASSED, applied directly to the compiler.
#
# Not through the product, and that is not a shortcut: v4 made the ArkTS route
# read a config file, so it now REFUSES an invocation that declares none, and
# the old path cannot be exercised through today's binary at all. These are
# v3's emit flags verbatim out of src/declared.rs, plus the --baseUrl and the
# ArkUI globals barrel that the harness used to pass alongside them. What
# `librarian interface --language arkts` did on 2026-11-09 before v4, and
# nothing more.
echo "=== ARM A: the options v3 passed as flags, straight to the compiler ==="
V3_FLAGS="--declaration --emitDeclarationOnly --target ES2021 --module CommonJS"
V3_FLAGS="$V3_FLAGS --moduleResolution node --lib es2021 --skipLibCheck"
V3_FLAGS="$V3_FLAGS --noImplicitAny false --experimentalDecorators --esModuleInterop"
V3_FLAGS="$V3_FLAGS --alwaysStrict"
aok=0; abad=0
: >"$WORK/a-codes.txt"
i=0
while IFS= read -r src; do
  n=$(basename "$src" .ets)
  rm -rf "$WORK/aout"; mkdir -p "$WORK/aout"
  # shellcheck disable=SC2086
  node "$(cygpath -w "$ETSC")" $V3_FLAGS        --outDir "$(cygpath -w "$WORK/aout")"        --baseUrl "$(cygpath -w "$DECLS")"        "$(cygpath -w "$GLOBALS")" "$(cygpath -w "$src")" >"$WORK/a-$i.log" 2>&1
  # The product requires the compiler to succeed AND an artifact to exist, so
  # the same two conditions decide here.
  if [ ! -s "$WORK/a-$i.log" ] && find "$WORK/aout" -name "$n.d.ets" 2>/dev/null | grep -q .; then
    aok=$((aok + 1)); echo surfaced >>"$WORK/a-codes.txt"
  else
    abad=$((abad + 1))
    code=$(grep -oE 'error TS[0-9]+' "$WORK/a-$i.log" | head -1)
    echo "${code:-no TS code}" >>"$WORK/a-codes.txt"
  fi
  i=$((i + 1))
done <"$WORK/sample.txt"
printf '  would have surfaced %s, refused %s
' "$aok" "$abad"
echo "  by first error code:"
grep -v '^surfaced$' "$WORK/a-codes.txt" | sort | uniq -c | sort -rn | sed 's/^/    /'
echo

# ---------------------------------------------------------------- ARM B ----
# The SAME route, through the product, with the toolchain's own config
# declared. Not raw tsc: the product grew a config mode for exactly this, so
# both arms are the product and the only difference is where the compiler's
# settings came from.
echo "=== ARM B: the same route, with the toolchain's own config declared ==="
"$PY" "$HERE/arkts-base-config.py"     "$(cygpath -w "$WORK/base-tsconfig.json")" "$(cygpath -w "$SDK_TSCONFIG")"     "$(cygpath -w "$TREE")" "$(cygpath -w "$DECLS")" "$(cygpath -w "$GLOBALS")"   || { echo "  base config generation failed"; exit 1; }
echo

bok=0; bbad=0
: >"$WORK/b-codes.txt"
while IFS= read -r src; do
  n=$(basename "$src" .ets)
  rm -rf "$WORK/bout" "$WORK/bcat"; mkdir -p "$WORK/bout"
  out=$("$BIN" interface "$(cygpath -w "$src")" --language arkts           --module-name "$n" --out "$(cygpath -w "$WORK/bout")"           --root "$(cygpath -w "$TREE")" --catalogue "$(cygpath -w "$WORK/bcat")"           --fresh -- node "$(cygpath -w "$ETSC")"              --base-config "$(cygpath -w "$WORK/base-tsconfig.json")" 2>&1)
  if printf '%s' "$out" | grep -q '^surface'; then
    bok=$((bok + 1)); echo surfaced >>"$WORK/b-codes.txt"
  else
    bbad=$((bbad + 1))
    code=$(printf '%s' "$out" | grep -oE 'error TS[0-9]+' | head -1)
    echo "${code:-no TS code}" >>"$WORK/b-codes.txt"
  fi
  printf '  %-36s %s
' "$n" "$(printf '%s' "$out" | grep -oE '^surface|error TS[0-9]+' | head -1)"
done <"$WORK/sample.txt"

echo
printf '  surfaced %s, refused %s
' "$bok" "$bbad"
echo "  by first error code:"
grep -v '^surfaced$' "$WORK/b-codes.txt" | sort | uniq -c | sort -rn | sed 's/^/    /'
echo
echo "  PARSE errors are the ones that matter, because they are the ArkUI"
echo "  builder body and no flag reaches them:"
printf '    arm A   %s files of %s
'   "$(grep -cE 'TS1005|TS1128' "$WORK/a-codes.txt")" "$(wc -l < "$WORK/sample.txt")"
printf '    arm B   %s files of %s
'   "$(grep -cE 'TS1005|TS1128' "$WORK/b-codes.txt")" "$(wc -l < "$WORK/sample.txt")"
echo
printf '  surfaced through the product:  arm A %s, arm B %s, of %s
'   "$aok" "$bok" "$(wc -l < "$WORK/sample.txt")"
echo
echo
echo "everything written under $WORK"
