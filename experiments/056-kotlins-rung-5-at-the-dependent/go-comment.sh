#!/usr/bin/env bash
# The same question, in Go, because fixing 046's stale Go invocation made its
# table print rows nobody had read.
#
# 046's Go arm was still passing ONE tool after `--`, so after
# [052](../052-go-export-data/RESULT.md) replaced `go doc -all` with the
# compiler's export data that arm refused, and the refusal sat there. With it
# fixed, Go's export data moves on a comment (v1), on a PRIVATE body (v2) and
# on a public body — where `go doc` held and 046 scored the holds as wins.
#
# v2 and the public body are 052's finding and are CORRECT: `Add` is small
# enough to inline, so its body and `helper`'s travel into the dependent.
# The comment is the open one, and it is Kotlin's a1 in another language: does
# the dependent's compiled output depend on which LINE the inlined body was
# on?
#
# The dependent's archive cannot answer it - a Go archive carries a build id
# that hashes its dependencies, so it differs whenever the library differs,
# for any reason. So this reads what the compiler says it produced for the
# dependent: `-gcflags=-S`, which annotates each instruction with the file and
# line it came from, inlined code included.
set -u

WORK=${WORK:-"$(cygpath -u "${TEMP:-/tmp}" 2>/dev/null || echo /tmp)/librarian-056-go"}
GO=${GO:-"/c/Development/toolchains/go/bin/go.exe"}
command -v "$GO" >/dev/null || { echo "no go at $GO"; exit 1; }

rm -rf "$WORK"

for v in v0 v1; do
  mkdir -p "$WORK/$v/pkg" "$WORK/$v/app"
  printf 'module example.com/probe\n\ngo 1.21\n' > "$WORK/$v/go.mod"
  cat > "$WORK/$v/app/app.go" <<'EOF'
package app

import "example.com/probe/pkg"

func Use(a int, b int) int {
	return pkg.Add(a, b)
}
EOF
done

cat > "$WORK/v0/pkg/lib.go" <<'EOF'
package pkg

func Add(a int, b int) int {
	return helper(a) + b
}

func helper(a int) int {
	return a
}
EOF
# the same library with a comment above it, shifting every line down two
sed 's|^package pkg$|package pkg\n\n// A comment, and the question is whether it reaches a dependent.|' \
  "$WORK/v0/pkg/lib.go" > "$WORK/v1/pkg/lib.go"

echo
echo "what the compiler produced for the DEPENDENT, a comment in the library"
for v in v0 v1; do
  ( cd "$WORK/$v" && "$GO" build -trimpath -gcflags=-S ./app ) 2>"$WORK/$v.S"
  # keep the dependent's own function, which is where the inlined code lands
  grep -E '^\s+0x[0-9a-f]+' "$WORK/$v.S" | sed 's/[[:space:]]\+/ /g' > "$WORK/$v.text"
  printf '  %-4s %s instructions listed\n' "$v" "$(grep -c . "$WORK/$v.text")"
done

if cmp -s "$WORK/v0.text" "$WORK/v1.text"; then
  echo "  IDENTICAL - the comment did not reach the dependent"
else
  echo "  DIFFERS - the comment DID reach the dependent"
  echo
  echo "  what differs:"
  diff -u "$WORK/v0.text" "$WORK/v1.text" | grep -E '^[-+] ' | head -8 | sed 's/^/   /'
fi

echo
echo "and the library's export data, through the product's own route"
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BIN="$ROOT/target/debug/librarian.exe"
if [ -x "$BIN" ]; then
  for v in v0 v1; do
    d="$WORK/$v"
    s=$( cd "$d" && "$BIN" interface ./pkg --language go --module-name pkg \
           --out "$d/out" --root . --catalogue "$WORK/cat" --fresh \
           -- "$GO" -- "$GO" tool pack 2>&1 \
         | grep -m1 '^surface' | awk '{print $2}' | tr -d '\r' )
    printf '  %-4s %s\n' "$v" "${s:-REFUSED}"
  done
fi

echo
echo "everything written under $WORK"
