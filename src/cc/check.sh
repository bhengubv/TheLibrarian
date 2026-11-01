#!/usr/bin/env bash
#
# Compile and RUN, against the real compiler as the control.
#
# The only question that matters about a code generator is whether the program
# does what the program says. So every case is built twice - once by
# `librarian cc` and once by `cc` - and both are run: the exit status and the
# standard output must agree.
#
# Comparing against `cc` rather than against an expected value written by hand
# is deliberate. A hand-written expectation is the author's belief about C, and
# this project has four experiments' worth of evidence that the author's belief
# is the thing most likely to be wrong.
set -u

L=${L:-/tmp/librarian-target/debug/librarian}
CC=${CC:-cc}
W=${W:-/tmp/librarian-check}
HERE=$(cd "$(dirname "$0")" && pwd)

die() { echo "ABORTED: $*" >&2; exit 1; }
[ -x "$L" ] || die "no librarian at $L"
command -v "$CC" >/dev/null 2>&1 || die "no $CC"
command -v as >/dev/null 2>&1 || die "no as"
rm -rf "$W"; mkdir -p "$W" || die "cannot create $W"

pass=0
fail=0
: > "$W/failures.txt"

# check <name> <source>
check() {
  local name=$1 src=$2
  printf '%s' "$src" > "$W/$name.c"

  # The control first. A case the real compiler rejects is a bad case, not a
  # finding - and it would otherwise be scored as a librarian bug.
  if ! "$CC" -w -o "$W/$name.cc" "$W/$name.c" 2>"$W/$name.ccerr"; then
    printf '  SKIP %-28s cc itself rejects it: %s\n' "$name" \
      "$(head -1 "$W/$name.ccerr")"
    return
  fi
  local want_out want_rc
  want_out=$("$W/$name.cc" 2>&1)
  want_rc=$?

  if ! "$L" cc -o "$W/$name.lb" "$W/$name.c" 2>"$W/$name.lberr"; then
    fail=$((fail + 1))
    printf '  FAIL %-28s %s\n' "$name" "$(head -1 "$W/$name.lberr" | cut -c1-90)"
    printf '%s\tcompile: %s\n' "$name" "$(head -3 "$W/$name.lberr" | tr '\n' ' ')" \
      >> "$W/failures.txt"
    return
  fi
  local got_out got_rc
  got_out=$("$W/$name.lb" 2>&1)
  got_rc=$?

  if [ "$got_rc" = "$want_rc" ] && [ "$got_out" = "$want_out" ]; then
    pass=$((pass + 1))
    printf '  ok   %-28s rc=%s%s\n' "$name" "$got_rc" \
      "$([ -n "$want_out" ] && printf ' out=%q' "$want_out")"
  else
    fail=$((fail + 1))
    printf '  WRONG %-27s rc %s/%s  out %q vs %q\n' \
      "$name" "$got_rc" "$want_rc" "$got_out" "$want_out"
    printf '%s\truns but differs: rc %s want %s, out %q want %q\n' \
      "$name" "$got_rc" "$want_rc" "$got_out" "$want_out" >> "$W/failures.txt"
  fi
}

echo "######## librarian cc, against $($CC --version 2>/dev/null | head -1) ########"
echo

check return_constant 'int main(void) { return 42; }'
check arithmetic 'int main(void) { return 2 + 3 * 4 - 6 / 2; }'
check precedence 'int main(void) { return (2 + 3) * 4 % 7; }'
check unary 'int main(void) { int a = 5; return -a + ~0 + !0 + 7; }'
check locals 'int main(void) { int a = 3; int b = 4; int c = a * b; return c; }'
check assignment 'int main(void) { int a; a = 7; a += 3; a -= 2; a *= 2; return a; }'
check comparison 'int main(void) { return (1 < 2) + (3 > 4) + (5 == 5) + (6 != 6); }'
check unsigned_compare 'int main(void) { unsigned int a = 1; return -1 < a; }'
check shifts 'int main(void) { return (1 << 5) + (256 >> 4); }'
check if_else 'int main(void) { int a = 3; if (a > 2) return 10; else return 20; }'
check while_loop 'int main(void) { int i = 0; int s = 0; while (i < 5) { s += i; i++; } return s; }'
check for_loop 'int main(void) { int s = 0; for (int i = 0; i < 5; i++) s += i; return s; }'
check do_while 'int main(void) { int i = 0; do { i++; } while (i < 4); return i; }'
check break_continue 'int main(void) { int s = 0; for (int i = 0; i < 10; i++) { if (i == 3) continue; if (i > 6) break; s += i; } return s; }'
check nested_loops 'int main(void) { int s = 0; for (int i = 0; i < 3; i++) for (int j = 0; j < 3; j++) s++; return s; }'
check switch_stmt 'int main(void) { int x = 2; switch (x) { case 1: return 10; case 2: return 20; default: return 30; } }'
check switch_default 'int main(void) { int x = 9; switch (x) { case 1: return 10; default: return 30; } }'
check switch_fallthrough 'int main(void) { int s = 0; int x = 1; switch (x) { case 1: s += 1; case 2: s += 2; break; case 3: s += 4; } return s; }'
check ternary 'int main(void) { int a = 5; return a > 3 ? a * 2 : a; }'
check logical_and_or 'int main(void) { int c = 0; return (0 && (c = 1)) + (1 || (c = 2)) + c; }'
check goto_label 'int main(void) { int i = 0; loop: i++; if (i < 5) goto loop; return i; }'
check pointers 'int main(void) { int a = 7; int *p = &a; *p = 9; return a; }'
check pointer_arith 'int main(void) { int a[4]; int *p = a; *p = 1; *(p + 2) = 5; return a[0] + a[2]; }'
check arrays 'int main(void) { int a[5]; for (int i = 0; i < 5; i++) a[i] = i * i; return a[4]; }'
check array_2d 'int main(void) { int a[2][3]; a[1][2] = 7; a[0][0] = 1; return a[1][2] + a[0][0]; }'
check char_type 'int main(void) { char c = 65; char d = c + 1; return d; }'
check sizes 'int main(void) { return sizeof(char) + sizeof(short) + sizeof(int) + sizeof(long); }'
check structs 'struct p { int x; int y; }; int main(void) { struct p a; a.x = 3; a.y = 4; return a.x * a.y; }'
check struct_ptr 'struct p { int x; int y; }; int main(void) { struct p a; struct p *q = &a; q->x = 6; q->y = 7; return q->x + q->y; }'
check struct_layout 'struct s { char a; int b; char c; }; int main(void) { return sizeof(struct s); }'
check union_type 'union u { int i; char c[4]; }; int main(void) { union u x; x.i = 0; x.c[0] = 3; return x.i; }'
check enums 'enum e { A, B = 5, C }; int main(void) { return A + B + C; }'
check typedefs 'typedef int myint; typedef struct { int v; } box; int main(void) { myint a = 4; box b; b.v = 3; return a + b.v; }'
check globals 'int g = 11; int h; int main(void) { h = 5; return g + h; }'
check global_array 'int t[4] = { 1, 2, 3, 4 }; int main(void) { return t[0] + t[3]; }'
check static_global 'static int s = 8; int main(void) { return s; }'
check functions 'int add(int a, int b) { return a + b; } int main(void) { return add(20, 22); }'
check recursion 'int fact(int n) { if (n <= 1) return 1; return n * fact(n - 1); } int main(void) { return fact(5) % 256; }'
check fib 'int fib(int n) { if (n < 2) return n; return fib(n-1) + fib(n-2); } int main(void) { return fib(10); }'
check six_args 'int f(int a, int b, int c, int d, int e, int g) { return a+b+c+d+e+g; } int main(void) { return f(1,2,3,4,5,6); }'
check func_ptr 'int add(int a, int b) { return a + b; } int main(void) { int (*fp)(int, int) = add; return fp(19, 23); }'
check post_inc 'int main(void) { int i = 5; int j = i++; return i + j; }'
check pre_inc 'int main(void) { int i = 5; int j = ++i; return i + j; }'
check ptr_inc 'int main(void) { int a[3]; a[1] = 7; int *p = a; p++; return *p; }'
check casts 'int main(void) { int a = 300; char c = (char)a; return (int)(unsigned char)c; }'
check long_type 'int main(void) { long a = 1; a = a << 40; return (int)(a >> 40); }'
check division_signed 'int main(void) { int a = -7; int b = 2; return (a / b) + 100; }'
check modulo 'int main(void) { return 17 % 5; }'
check string_literal 'int puts(const char *s); int main(void) { puts("hello from librarian"); return 0; }'
check printf_call 'int printf(const char *f, int v); int main(void) { printf("%d\n", 1234); return 0; }'
check string_index 'int main(void) { char *s = "abc"; return s[1]; }'
check char_array_init 'int main(void) { char s[4] = "abc"; return s[0] + s[3]; }'
check bool_type 'int main(void) { _Bool b = 5; int i = b; return i; }'
check comma_operator 'int main(void) { int a = (1, 2, 3); return a; }'
check nested_calls 'int id(int x) { return x; } int main(void) { return id(id(id(7))); }'
check struct_assign 'struct p { int x; int y; }; int main(void) { struct p a; struct p b; a.x = 1; a.y = 2; b = a; return b.x + b.y; }'

echo
echo "######## $pass passed, $fail failed ########"
if [ "$fail" -gt 0 ]; then
  echo "  the full list: $W/failures.txt"
  exit 1
fi
