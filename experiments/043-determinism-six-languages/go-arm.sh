#!/usr/bin/env bash
# Go's arm of experiment 043, run inside WSL where the toolchain is.
#
# A script file rather than an inline `wsl.exe -- bash -c`, because wsl.exe
# drops shell variables and an empty one makes a comparison succeed for the
# wrong reason. Prints one `go|arm|result|note` line per arm, for the parent
# harness to fold into its table.
set -u

GO=/usr/local/go/bin/go
COLL=/mnt/c/Development/repos/TheLibrarian/collection/go
WORK=${WORK:-/tmp/librarian-043-go}

if [ ! -x "$GO" ]; then
  echo "go|default|could not run|no go at $GO"
  exit 0
fi

dirhash() {
  find "$1" -type f 2>/dev/null | sed "s|^$1/||" | sort | while read -r f; do
    printf '%s ' "$f"
    sha256sum "$1/$f" 2>/dev/null | awk '{print $1}'
  done | sha256sum | awk '{print $1}'
}

arm() {
  name=$1
  note=$2
  flags=$3
  d="$WORK/$name"
  rm -rf "$d"
  mkdir -p "$d/1" "$d/2"
  for n in 1 2; do
    # Copied out of the Collection, because the build directory's own path is
    # one of the things Go writes into a binary unless told not to.
    cp "$COLL"/*.go "$COLL/go.mod" "$d/$n/" 2>/dev/null || true
    if ! (cd "$d/$n" && GOFLAGS="$flags" GOCACHE=/tmp/librarian-043-gocache \
          "$GO" build -o collection . 2>err); then
      echo "go|$name|could not run|$(head -1 "$d/$n/err" 2>/dev/null | cut -c1-70)"
      return 2
    fi
    rm -f "$d/$n/err"
  done
  h1=$(dirhash "$d/1")
  h2=$(dirhash "$d/2")
  if [ "$h1" = "$h2" ]; then
    echo "go|$name|PASS|$note"
  else
    n_bytes=$(cmp -l "$d/1/collection" "$d/2/collection" 2>/dev/null | wc -l | tr -d ' ')
    off=$(cmp -l "$d/1/collection" "$d/2/collection" 2>/dev/null | head -1 | awk '{print $1}')
    echo "go|$name|FAIL|$note — $n_bytes bytes differ, first at $off"
  fi
}

arm default "$("$GO" version | awk '{print $3}'), as it ships" ""
arm flagged "-trimpath" "-trimpath"
