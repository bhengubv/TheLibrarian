#!/usr/bin/env bash
# Compile every program here and run it on the real .NET runtime.
#
# This is the gate, not the test suite. 436 unit tests say the bound tree has
# the shape it should; only the runtime says the bytes are a program. Three of
# the defects this experiment found passed every unit test and were invalid
# IL - two of them reported "Internal CLR error" rather than anything a
# reader could act on.
set -u

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BIN="${BIN:-$ROOT/target/debug/librarian}"
OUT="${OUT:-$HERE/out}"

mkdir -p "$OUT"
cat > "$OUT/x.runtimeconfig.json" <<'JSON'
{
  "runtimeOptions": {
    "tfm": "net8.0",
    "framework": { "name": "Microsoft.NETCore.App", "version": "8.0.0" }
  }
}
JSON

pass=0
fail=0
for src in "$HERE"/programs/*.cs; do
    name="$(basename "$src" .cs)"
    cp "$OUT/x.runtimeconfig.json" "$OUT/$name.runtimeconfig.json"
    if ! "$BIN" cs "$src" -o "$OUT/$name.exe" > "$OUT/$name.compile" 2>&1; then
        echo "FAIL $name: did not compile"
        sed 's/^/      /' "$OUT/$name.compile"
        fail=$((fail + 1))
        continue
    fi
    if ( cd "$OUT" && timeout 60 dotnet "$name.exe" > "$name.out" 2>&1 ); then
        echo "PASS $name"
        pass=$((pass + 1))
    else
        echo "FAIL $name: compiled, did not run"
        sed 's/^/      /' "$OUT/$name.out"
        fail=$((fail + 1))
    fi
done

echo
echo "ran      $((pass + fail))"
echo "passed   $pass"
echo "failed   $fail"
[ "$fail" -eq 0 ]
