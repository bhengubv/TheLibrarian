#!/usr/bin/env bash
# Can librarian cc compile the EXACT set of units libuv's Linux build compiles?
# Not 44 of 62 arbitrary units - the 35 that cmake lists for Linux, which is
# what "it can build libuv" has to mean.
set -u
export PATH="/home/geektrading/android/prebuilts/rust/linux-x86/1.88.0/bin:$PATH"
export CARGO_TARGET_DIR=/tmp/librarian-target
cd /mnt/c/Development/repos/TheLibrarian || exit 1
L=/tmp/librarian-target/debug/librarian
T=/mnt/c/Development/repos/reference/libuv
W=/tmp/libuv-lib
S=${S:-/mnt/c/Development/repos/TheLibrarian/experiments/033-libuv-built-and-tested}

echo "######## build ########"
cargo build 2>&1 | grep -E "^error" -A 5 | head -20
[ -x "$L" ] || { echo "NO BINARY"; exit 1; }
md5sum "$L"

mapfile -t SYS < <(bash src/cc/sysinclude.sh)
[ "${#SYS[@]}" -gt 0 ] || { echo "no system include path"; exit 1; }
FLAGS=("${SYS[@]}" -I "$T/include" -I "$T/src"
       -D_GNU_SOURCE -D_FILE_OFFSET_BITS=64 -D_LARGEFILE_SOURCE
       -D_POSIX_C_SOURCE=200112)

rm -rf "$W"; mkdir -p "$W/lib" "$W/gcc"
ok=0; fail=0
: > "$W/fails.txt"
while read -r u; do
  [ -n "$u" ] || continue
  o="$W/lib/$(basename "$u" .c).o"
  if timeout 180 "$L" cc -c -o "$o" "${FLAGS[@]}" "$T/$u" >/dev/null 2>"$W/e.txt"; then
    ok=$((ok+1))
  else
    rc=$?
    fail=$((fail+1))
    if [ "$rc" = 124 ]; then
      printf '%s\tTIMED OUT after 180s - not a refusal\n' "$u" >> "$W/fails.txt"
    else
      printf '%s\t%s\n' "$u" "$(head -1 "$W/e.txt" | sed 's/^error: //')" >> "$W/fails.txt"
    fi
  fi
done < "$S/units.txt"

objs=$(ls "$W"/lib/*.o 2>/dev/null | wc -l)
echo
echo "######## libuv Linux set: $ok of $((ok+fail)) units COMPILE, $objs objects written ########"
if [ "$fail" -gt 0 ]; then
  echo
  echo "What stopped them:"
  sed 's/^/  /' "$W/fails.txt"
fi
