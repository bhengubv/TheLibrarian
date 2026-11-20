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

# The system include path, for the cases that use a real header. `cc` has it
# built in and `librarian cc` deliberately does not - a path that changes the
# result is a declared fact, not ambient state - so without this the two
# compilers are not being given the same problem, and a case that includes
# <stdatomic.h> fails as "no such file" against a control that found it.
mapfile -t SYS < <(bash "$HERE/sysinclude.sh")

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
  local name=$1 src=$2 need=${3:-}
  # A case may ask for a header. Writing `#include <stdatomic.h>` into the
  # source rather than into the case keeps the one-line-per-case shape, and
  # these cases exist to test the header's macros, not a hand-written stand-in
  # for them.
  if [ -n "$need" ]; then
    { echo "#include <$need.h>"; printf '%s' "$src"; } > "$W/$name.c"
  else
    printf '%s' "$src" > "$W/$name.c"
  fi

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

  if ! "$L" cc "${SYS[@]}" -o "$W/$name.lb" "$W/$name.c" 2>"$W/$name.lberr"; then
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

# reject <name> <source>
#
# A program that must NOT compile. Every other case here asks "does it behave
# like cc"; this asks "does it REFUSE like cc", which nothing else was testing -
# and a compiler that accepts a program every other compiler rejects is not
# checking its input at all.
#
# The control works the same way round: if `cc` accepts the program, the case is
# wrong and says nothing about this compiler, so it is reported rather than
# scored.
reject() {
  local name=$1 src=$2
  printf '%s' "$src" > "$W/$name.c"
  if "$CC" -w -o "$W/$name.cc" "$W/$name.c" 2>"$W/$name.ccerr"; then
    printf '  SKIP %-28s cc accepts it, so there is nothing to refuse\n' "$name"
    return
  fi
  if "$L" cc "${SYS[@]}" -o "$W/$name.lb" "$W/$name.c" 2>"$W/$name.lberr"; then
    fail=$((fail + 1))
    printf '  TOOK %-28s but cc refuses it\n' "$name"
    printf '%s\taccepted a program cc refuses\n' "$name" >> "$W/failures.txt"
    return
  fi
  pass=$((pass + 1))
  printf '  ok   %-28s refused: %s\n' "$name" \
    "$(head -1 "$W/$name.lberr" | sed 's/^error: //' | cut -c1-58)"
}

# names <name> <source> <what the refusal has to say>
#
# THE CASES NO CONTROL CAN JUDGE, AND THERE WERE FOUR OF THEM UNTESTED.
#
# `check` compiles and runs against `cc`, and `reject` asks whether we refuse
# what `cc` refuses - and SKIPS when cc accepts, because then there is nothing
# to refuse. A feature this compiler does not implement and cc does falls
# through both: `check` fails it and `reject` skips it. So four deliberate
# differences were carried by a comment at the bottom of this file and tested
# by nothing - `mode`, `vector_size`, the implicit-declaration rule, and
# variable-length arrays, which the compiler refused as "expected a constant
# expression" until a run over libuv found it.
#
# The expectation here is OURS rather than the control's, deliberately, and it
# is not that the compile fails. It is that the refusal NAMES THE FEATURE. A
# message saying "expected a constant expression" sends whoever reads it
# hunting for a typo in a program that is correct C99; the whole point of these
# four is that none of them can ever be dropped silently, and a refusal that
# does not name one is the same as dropping it. So a vague refusal fails here
# just as an accepted program does.
names() {
  local name=$1 src=$2 want=$3
  printf '%s' "$src" > "$W/$name.c"
  # -S RATHER THAN -fsyntax-only, and the difference is three cases. Half of
  # these refusals come from the CODE GENERATOR - a bit-field written to, an
  # assembly constraint, a floating-point operand - and a syntax-only run never
  # reaches it, so three features this list was written to cover were reported
  # as accepted. Assembly is as far as this compiler's own work goes, so it is
  # the right end to ask at and it needs no assembler.
  if "$L" cc "${SYS[@]}" -S -o "$W/$name.s" "$W/$name.c" 2>"$W/$name.lberr"; then
    fail=$((fail + 1))
    printf '  TOOK %-28s but this is not implemented\n' "$name"
    printf '%s\taccepted an unimplemented feature\n' "$name" >> "$W/failures.txt"
    return
  fi
  if ! grep -q -- "$want" "$W/$name.lberr"; then
    fail=$((fail + 1))
    printf '  VAGUE %-27s refused without naming it: %s\n' "$name" \
      "$(head -1 "$W/$name.lberr" | cut -c1-54)"
    printf '%s\trefused without naming the feature: %s\n' "$name" \
      "$(head -1 "$W/$name.lberr")" >> "$W/failures.txt"
    return
  fi
  pass=$((pass + 1))
  printf '  ok   %-28s names it: %s\n' "$name" "$want"
}

# cross <name> <callee source> <caller source>
#
# THE ONLY TEST HERE THAT CAN CATCH A WRONG ABI.
#
# Every other case compiles both sides of a call with the same compiler, so a
# classification that is wrong in the SAME WAY on both sides passes: the caller
# puts the struct wherever the callee looks for it, and they agree with each
# other while agreeing with nothing else. That is not a hypothetical - the
# caller's plan and the callee's plan come from one function in this compiler
# precisely so they cannot disagree, which is exactly what makes a shared
# mistake invisible.
#
# So each case is built twice more: once with `librarian cc` compiling the
# CALLEE and `cc` the caller, once the other way round, linked and run both
# times. Now the two halves have to agree with the ABI rather than with each
# other, and the control is still `cc` building both.
cross() {
  local name=$1 callee=$2 caller=$3
  printf '%s' "$callee" > "$W/$name.ce.c"
  printf '%s' "$caller" > "$W/$name.cr.c"
  if ! "$CC" -w -o "$W/$name.both" "$W/$name.ce.c" "$W/$name.cr.c" \
       2>"$W/$name.ccerr"; then
    printf '  SKIP %-28s cc itself rejects it: %s\n' "$name" \
      "$(head -1 "$W/$name.ccerr")"
    return
  fi
  local want_out want_rc
  want_out=$("$W/$name.both" 2>&1)
  want_rc=$?

  local half other
  for half in ce cr; do
    other=cr
    if [ "$half" = cr ]; then other=ce; fi
    if ! "$L" cc "${SYS[@]}" -c -o "$W/$name.$half.o" "$W/$name.$half.c" \
         2>"$W/$name.$half.err"; then
      fail=$((fail + 1))
      printf '  FAIL %-28s %s\n' "$name/$half" \
        "$(head -1 "$W/$name.$half.err" | cut -c1-80)"
      printf '%s\tcompile: %s\n' "$name/$half" \
        "$(head -3 "$W/$name.$half.err" | tr '\n' ' ')" >> "$W/failures.txt"
      continue
    fi
    if ! "$CC" -w -c -o "$W/$name.$other.o" "$W/$name.$other.c" \
         2>>"$W/$name.$half.err"; then
      printf '  SKIP %-28s cc cannot compile the other half on its own\n' \
        "$name/$half"
      continue
    fi
    if ! "$CC" -o "$W/$name.$half.bin" "$W/$name.ce.o" "$W/$name.cr.o" \
         2>>"$W/$name.$half.err"; then
      fail=$((fail + 1))
      printf '  FAIL %-28s link: %s\n' "$name/$half" \
        "$(tail -1 "$W/$name.$half.err" | cut -c1-70)"
      printf '%s\tlink failed\n' "$name/$half" >> "$W/failures.txt"
      continue
    fi
    local got_out got_rc
    got_out=$("$W/$name.$half.bin" 2>&1)
    got_rc=$?
    if [ "$got_rc" = "$want_rc" ] && [ "$got_out" = "$want_out" ]; then
      pass=$((pass + 1))
      printf '  ok   %-28s rc=%s (librarian built the %s)\n' \
        "$name/$half" "$got_rc" \
        "$([ "$half" = ce ] && echo callee || echo caller)"
    else
      fail=$((fail + 1))
      printf '  WRONG %-27s rc %s/%s  out %q vs %q\n' \
        "$name/$half" "$got_rc" "$want_rc" "$got_out" "$want_out"
      printf '%s\tABI disagreement: rc %s want %s, out %q want %q\n' \
        "$name/$half" "$got_rc" "$want_rc" "$got_out" "$want_out" \
        >> "$W/failures.txt"
    fi
  done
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
# A callee that is itself an expression - the case that caught the callee being
# evaluated after the argument registers were already loaded.
check func_ptr_table 'int add(int a, int b) { return a + b; } int sub(int a, int b) { return a - b; } int main(void) { int (*t[2])(int, int); t[0] = add; t[1] = sub; int i = 1; return t[i](30, 9) + t[0](3, 4); }'
check func_ptr_from_call 'int add(int a, int b) { return a + b; } int (*pick(int n))(int, int) { return add; } int main(void) { return pick(0)(20, 22); }'
check func_ptr_struct 'struct ops { int (*run)(int, int); }; int add(int a, int b) { return a + b; } int main(void) { struct ops o; o.run = add; return o.run(21, 21); }'
check func_ptr_many_args 'int f(int a, int b, int c, int d, int e, int g, int h) { return a+b+c+d+e+g+h; } int main(void) { int (*t[1])(int, int, int, int, int, int, int); t[0] = f; int i = 0; return t[i](1,2,3,4,5,6,7); }'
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

# ADJACENT STRING LITERALS, WHICH ARE ONE LITERAL SPELLED IN PIECES.
#
# Translation phase 6, and the three shapes a real tree actually writes. The
# expression path always joined a run of them; the two INITIALISER paths read
# one literal and then demanded a `;`, which refused the whole translation
# unit. Found by compiling every C file in libuv: three of its files, each one
# a different shape, and none of them exotic.
#
# `sizeof` is in every case on purpose. A fix that joined the bytes but left
# the array's length at the first piece would pass a test that only printed
# the string, because printing stops at the NUL either way.
check concat_pointer 'int printf(const char *f, ...); int main(void) { const char *p = "a" "b" "c"; printf("%s\n", p); return 0; }'
check concat_local 'int printf(const char *f, ...); int main(void) { char m[] = "wrapped " "across lines"; printf("%zu %s\n", sizeof m, m); return 0; }'
check concat_global 'int printf(const char *f, ...); char g[] = "wrapped " "across lines"; int main(void) { printf("%zu %s\n", sizeof g, g); return 0; }'
check concat_macro_forced 'int printf(const char *f, ...); static const char s[] = "" "\xC0\x80" ""; int main(void) { printf("%zu %02x %02x\n", sizeof s, (unsigned char) s[0], (unsigned char) s[1]); return 0; }'
check concat_around_nul 'int printf(const char *f, ...); int main(void) { const char e[] = "\0" "uv-test-sock" "\0"; printf("%zu %02x %02x\n", sizeof e, (unsigned char) e[0], (unsigned char) e[1]); return 0; }'
check concat_sizeof_only 'int main(void) { char m[] = "ab" "cd"; return sizeof m; }'
check char_array_init 'int main(void) { char s[4] = "abc"; return s[0] + s[3]; }'
check bool_type 'int main(void) { _Bool b = 5; int i = b; return i; }'
check comma_operator 'int main(void) { int a = (1, 2, 3); return a; }'
check nested_calls 'int id(int x) { return x; } int main(void) { return id(id(id(7))); }'
check struct_assign 'struct p { int x; int y; }; int main(void) { struct p a; struct p b; a.x = 1; a.y = 2; b = a; return b.x + b.y; }'

# ---------------------------------------------------------------- atomics
#
# These check the VALUES, which is all a single-threaded control can check:
# that `fetch_and` returns the old value and leaves the new one, that a failed
# compare-exchange writes the current value back through its expected pointer,
# and that each width works. The atomicity itself is a property of the
# instructions chosen - xchg, lock xadd, lock cmpxchg - and the assembly is
# where that is visible, not the exit status.
#
# The second group goes through <stdatomic.h>, which is the path libuv takes:
# those macros are statement expressions full of __auto_type and __typeof__, so
# they test the front end as much as the back end.
check atomic_fetch_add 'int main(void) { int v = 10; int old = __atomic_fetch_add(&v, 5, 5); return old + v; }'
check atomic_fetch_sub 'int main(void) { int v = 10; int old = __atomic_fetch_sub(&v, 3, 5); return old + v; }'
check atomic_fetch_and 'int main(void) { int v = 12; int old = __atomic_fetch_and(&v, 10, 5); return old * 10 + v; }'
check atomic_fetch_or 'int main(void) { int v = 5; int old = __atomic_fetch_or(&v, 2, 5); return old * 10 + v; }'
check atomic_fetch_xor 'int main(void) { int v = 6; int old = __atomic_fetch_xor(&v, 3, 5); return old * 10 + v; }'
check atomic_exchange_n 'int main(void) { int v = 7; int old = __atomic_exchange_n(&v, 9, 5); return old * 10 + v; }'
check atomic_store_load_n 'int main(void) { int v = 0; __atomic_store_n(&v, 42, 5); return __atomic_load_n(&v, 5); }'
check atomic_cas_success 'int main(void) { int v = 3; int want = 3; int ok = __atomic_compare_exchange_n(&v, &want, 8, 0, 5, 5); return ok * 100 + v + want; }'
check atomic_cas_failure 'int main(void) { int v = 3; int want = 4; int ok = __atomic_compare_exchange_n(&v, &want, 8, 0, 5, 5); return ok * 100 + v * 10 + want; }'
check atomic_char '_Bool b; int main(void) { unsigned char v = 200; unsigned char old = __atomic_fetch_and(&v, 15, 5); return old / 8 + v; }'
check atomic_short 'int main(void) { short v = 1000; short old = __atomic_fetch_add(&v, 24, 5); return (old + v) % 256; }'
check atomic_long 'int main(void) { long v = 1; long old = __atomic_fetch_add(&v, 100, 5); return (int)(old + v); }'
check atomic_ptr 'int main(void) { int a = 1; int b = 2; int *p = &a; int *old = __atomic_exchange_n(&p, &b, 5); return *old + *p; }'
check atomic_loop 'int main(void) { int v = 0; for (int i = 0; i < 10; i++) __atomic_fetch_add(&v, 2, 5); return v; }'
check stdatomic_load 'int main(void) { _Atomic int v = 17; return atomic_load_explicit(&v, memory_order_relaxed); }' stdatomic
check stdatomic_store 'int main(void) { _Atomic int v = 0; atomic_store_explicit(&v, 23, memory_order_relaxed); return atomic_load_explicit(&v, memory_order_relaxed); }' stdatomic
check stdatomic_fetch_and 'int main(void) { _Atomic int v = 12; int old = atomic_fetch_and(&v, 10); return old * 10 + atomic_load(&v); }' stdatomic
check stdatomic_fetch_add_explicit 'int main(void) { _Atomic int v = 1; int old = atomic_fetch_add_explicit(&v, 4, memory_order_relaxed); return old * 10 + atomic_load(&v); }' stdatomic
check stdatomic_flag 'int main(void) { _Atomic unsigned long v = 0; atomic_store(&v, 7); return (int)atomic_load(&v); }' stdatomic
check stdatomic_cas 'int main(void) { _Atomic int v = 5; int want = 5; _Bool ok = atomic_compare_exchange_strong(&v, &want, 11); return ok * 100 + atomic_load(&v); }' stdatomic
check stdatomic_exchange 'int main(void) { _Atomic int v = 4; int old = atomic_exchange(&v, 6); return old * 10 + atomic_load(&v); }' stdatomic

# ------------------------------------------- arguments past the registers
#
# Six integers and eight doubles fit in registers; everything after that goes
# on the stack, and %rsp must still be a multiple of 16 when the call happens.
# The odd counts are the ones that catch a wrong alignment, and a nested call
# inside an argument is what catches an argument evaluated straight into its
# register.
check seven_args 'int f(int a, int b, int c, int d, int e, int g, int h) { return a+b+c+d+e+g+h; } int main(void) { return f(1,2,3,4,5,6,7); }'
check eight_args 'int f(int a, int b, int c, int d, int e, int g, int h, int i) { return a+b+c+d+e+g+h+i; } int main(void) { return f(1,2,3,4,5,6,7,8); }'
check twelve_args 'int f(int a, int b, int c, int d, int e, int g, int h, int i, int j, int k, int l, int m) { return a+b+c+d+e+g+h+i+j+k+l+m; } int main(void) { return f(1,2,3,4,5,6,7,8,9,10,11,12); }'
check nine_doubles 'int f(double a, double b, double c, double d, double e, double g, double h, double i, double j) { return (int)(a+b+c+d+e+g+h+i+j); } int main(void) { return f(1,2,3,4,5,6,7,8,9); }'
check stack_args_mixed 'int f(int a, double b, int c, double d, int e, double g, int h, double i, int j, double k, int l, double m) { return a+c+e+h+j+l+(int)(b+d+g+i+k+m); } int main(void) { return f(1,1.5,2,2.5,3,3.5,4,4.5,5,5.5,6,6.5); }'
check stack_args_nested_call 'int id(int x) { return x; } int f(int a, int b, int c, int d, int e, int g, int h, int i) { return a+b+c+d+e+g+h+i; } int main(void) { return f(id(1),id(2),id(3),id(4),id(5),id(6),id(7),id(8)); }'
check stack_args_narrow 'int f(char a, short b, int c, long d, char e, short g, char h, short i) { return a+b+c+(int)d+e+g+h+i; } int main(void) { return f(1,2,3,4,5,6,7,8); }'
check stack_param_write 'int f(int a, int b, int c, int d, int e, int g, int h) { h += 10; return a+b+c+d+e+g+h; } int main(void) { return f(1,2,3,4,5,6,7); }'
check stack_args_printf 'int printf(const char *f, ...); int main(void) { printf("%d %d %d %d %d %d %d %d\n", 1, 2, 3, 4, 5, 6, 7, 8); return 0; }'

# ---------------------------------------------------------------- varargs
#
# These are the only tests in the suite that exercise the register save area.
# The seventh integer argument and the ninth double are the ones that matter:
# they arrive on the STACK, so va_arg has to walk the overflow pointer rather
# than the save area, and a compiler that only ever tested three arguments
# would never find out.
check va_sum 'int va_s(int n, ...); int va_s(int n, ...) { __builtin_va_list ap; int s = 0; __builtin_va_start(ap, n); for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, int); __builtin_va_end(ap); return s; } int main(void) { return va_s(4, 1, 2, 3, 4); }'
check va_stack_spill 'int va_s(int n, ...) { __builtin_va_list ap; int s = 0; __builtin_va_start(ap, n); for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, int); __builtin_va_end(ap); return s; } int main(void) { return va_s(10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10); }'
check va_doubles 'int va_d(int n, ...) { __builtin_va_list ap; double s = 0; __builtin_va_start(ap, n); for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, double); __builtin_va_end(ap); return (int)s; } int main(void) { return va_d(3, 1.5, 2.5, 3.0); }'
check va_doubles_spill 'int va_d(int n, ...) { __builtin_va_list ap; double s = 0; __builtin_va_start(ap, n); for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, double); __builtin_va_end(ap); return (int)s; } int main(void) { return va_d(10, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0); }'
check va_mixed 'int va_m(int n, ...) { __builtin_va_list ap; int s = 0; __builtin_va_start(ap, n); for (int i = 0; i < n; i++) { s += __builtin_va_arg(ap, int); s += (int)__builtin_va_arg(ap, double); } __builtin_va_end(ap); return s; } int main(void) { return va_m(3, 1, 1.5, 2, 2.5, 3, 3.5); }'
check va_pointers 'int plen(int n, ...) { __builtin_va_list ap; int s = 0; __builtin_va_start(ap, n); for (int i = 0; i < n; i++) { char *p = __builtin_va_arg(ap, char *); while (*p) { s++; p++; } } __builtin_va_end(ap); return s; } int main(void) { return plen(2, "abc", "de"); }'
check va_two_named 'int va_s(int a, int n, ...) { __builtin_va_list ap; int s = a; __builtin_va_start(ap, n); for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, int); __builtin_va_end(ap); return s; } int main(void) { return va_s(100, 3, 1, 2, 3); }'
check va_copy_test 'int va_s(int n, ...) { __builtin_va_list ap; __builtin_va_list bp; int s = 0; __builtin_va_start(ap, n); __builtin_va_copy(bp, ap); for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, int); for (int i = 0; i < n; i++) s += __builtin_va_arg(bp, int); __builtin_va_end(ap); __builtin_va_end(bp); return s; } int main(void) { return va_s(3, 1, 2, 3); }'
check va_stdarg 'int va_s(int n, ...);
int va_s(int n, ...) { __builtin_va_list ap; int s = 0; __builtin_va_start(ap, n); while (n-- > 0) s += __builtin_va_arg(ap, int); __builtin_va_end(ap); return s; }
int main(void) { return va_s(5, 10, 20, 30, 40, 50) % 256; }'
check va_vprintf 'int vprintf(const char *f, __builtin_va_list ap); int say(const char *f, ...) { __builtin_va_list ap; __builtin_va_start(ap, f); int r = vprintf(f, ap); __builtin_va_end(ap); return r; } int main(void) { say("%d and %.1f\n", 7, 2.5); return 0; }'

# ------------------------------------------- local aggregates with braces
#
# `uv_buf_t buf = { NULL, 0 };` is the shape that failed: a STRUCT local with
# a brace initialiser. An array one worked by accident, because decay turns an
# array local into the pointer the offset arithmetic wanted.
check local_struct_init 'struct p { int x; int y; }; int main(void) { struct p a = { 3, 4 }; return a.x * a.y; }'
check local_struct_init_partial 'struct p { int x; int y; int z; }; int main(void) { struct p a = { 7 }; return a.x + a.y + a.z; }'
# AND THE OTHER SIDE OF THE VARIABLE-LENGTH ARRAY GUARD. A bound that is a
# constant expression must still fold rather than be mistaken for a VLA, and a
# malformed bound must still be a parse error rather than be blamed on a
# feature. The guard parses the expression before folding it for that reason.
check array_bound_arithmetic 'int main(void) { char q[3 + 4]; return sizeof q; }'
check array_param_bound_names_a_parameter 'int f(int n, char p[n]) { return p[0] + n; } int main(void) { char b[4] = {7,2,3,4}; return f(4, b); }'
check array_param_bound_nested 'int g(int n, int (*h)(int, char [n])) { (void)h; return n; } int main(void) { return g(3, 0); }'
check array_param_bound_constant 'int f(char p[4]) { return p[1]; } int main(void) { char b[4] = {1,9,3,4}; return f(b); }'
check array_bound_enum 'enum E { A = 2 }; int main(void) { char c[A * 2]; return sizeof c; }'
check array_bound_sizeof 'int main(void) { char c[sizeof(long) * 2]; return sizeof c; }'
check array_bound_const_folded 'int main(void) { char c[(1 << 3) - 2]; return sizeof c; }'
check local_array_init_partial 'int main(void) { int a[6] = { 1, 2 }; int s = 0; for (int i = 0; i < 6; i++) s += a[i]; return s; }'
check local_array_init_partial_big 'int main(void) { int a[64] = { 5 }; int s = 0; for (int i = 0; i < 64; i++) s += a[i]; return s; }'
check local_char_array_partial 'int main(void) { char s[8] = "ab"; int n = 0; for (int i = 0; i < 8; i++) n += s[i]; return n; }'
check local_struct_partial_nested 'struct in { int a; int b; }; struct out { struct in i; int c; }; int main(void) { struct out v = { { 1 } }; return v.i.a + v.i.b + v.c; }'
check local_struct_init_ptr 'struct b { char *base; unsigned long len; }; int main(void) { struct b v = { 0, 5 }; return (int)v.len + (v.base == 0); }'
check local_struct_nested 'struct in { int a; int b; }; struct out { struct in i; int c; }; int main(void) { struct out v = { { 1, 2 }, 3 }; return v.i.a + v.i.b * 10 + v.c * 100; }'
check local_array_of_struct 'struct p { int x; int y; }; int main(void) { struct p t[2] = { { 1, 2 }, { 3, 4 } }; return t[0].x + t[1].y; }'
check local_struct_in_loop 'struct p { int x; int y; }; int main(void) { int s = 0; for (int i = 0; i < 3; i++) { struct p a = { i, i + 1 }; s += a.x + a.y; } return s; }'
check local_array_init 'int main(void) { int a[4] = { 1, 2, 3, 4 }; return a[0] + a[3]; }'
# ---------------------------------------------------- designated initialisers
#
# C99 6.7.8. libuv's linux.c builds a uv_cpu_info_t with them, including a
# nested compound literal, and it was the last unit of libuv that can compile
# on Linux and did not.
check designated_struct 'struct p { int x; int y; int z; }; int main(void) { struct p a = { .y = 5, .x = 2 }; return a.x * 10 + a.y + a.z; }'
check designated_then_positional 'struct p { int x; int y; int z; }; int main(void) { struct p a = { .x = 1, 2, 3 }; return a.x * 100 + a.y * 10 + a.z; }'
check designated_array 'int main(void) { int a[5] = { [1] = 7, [3] = 9 }; int s = 0; for (int i = 0; i < 5; i++) s += a[i]; return s; }'
check designated_array_then_positional 'int main(void) { int a[5] = { [1] = 7, 8 }; return a[1] * 10 + a[2]; }'
check designated_global 'struct p { int x; int y; }; struct p g = { .y = 4 }; int main(void) { return g.x * 10 + g.y; }'
check designated_global_array 'int t[4] = { [2] = 6 }; int main(void) { return t[0] + t[2]; }'
check designated_nested 'struct in { int a; int b; }; struct out { struct in i; int c; }; int main(void) { struct out v = { .i = { .b = 3 }, .c = 4 }; return v.i.a * 100 + v.i.b * 10 + v.c; }'
check designated_compound_literal 'struct p { int x; int y; }; int sum(struct p *q) { return q->x * 10 + q->y; } int main(void) { return sum(&(struct p){ .y = 7, .x = 2 }); }'
check designated_union 'union u { int i; long l; }; int main(void) { union u v = { .l = 7 }; return (int)v.l; }'
check designated_anon_member 'struct s { int a; union { int x; long y; }; }; int main(void) { struct s v = { .a = 1, .x = 6 }; return v.a * 10 + v.x; }'
check positional_with_anon_member 'struct s { int a; union { int x; long y; }; }; int main(void) { struct s v; v.a = 1; v.x = 2; return v.a * 10 + v.x; }'
check local_2d_init 'int main(void) { int a[2][2] = { { 1, 2 }, { 3, 4 } }; return a[0][0] + a[1][1]; }'
check local_struct_double 'struct v { double x; double y; }; int main(void) { struct v p = { 1.5, 2.5 }; return (int)(p.x + p.y); }'

# ----------------------------------------------------- layout, against cc
#
# Every one of these is `sizeof` or an offset, so the control is the real
# compiler's own layout. The anonymous-union case is here because libuv's
# STATIC_ASSERT caught this compiler laying one out as three separate members.
check anon_union_size 'struct s { unsigned char a; union { unsigned int x; unsigned int y; unsigned int z; }; unsigned long t; }; int main(void) { return sizeof(struct s); }'
check anon_union_access 'struct s { int a; union { int x; int y; }; }; int main(void) { struct s v; v.x = 7; return v.y + v.x; }'
check anon_struct_size 'struct s { int a; struct { int b; int c; }; int d; }; int main(void) { return sizeof(struct s); }'
check anon_struct_access 'struct s { int a; struct { int b; int c; }; }; int main(void) { struct s v; v.a = 1; v.b = 2; v.c = 4; return v.a + v.b + v.c; }'
check anon_nested 'struct s { union { struct { unsigned short lo; unsigned short hi; }; unsigned int both; }; }; int main(void) { struct s v; v.both = 0; v.hi = 1; return v.both / 65536; }'
check offsetof_basic 'int main(void) { struct s { char a; int b; double c; }; return __builtin_offsetof(struct s, c); }'
check offsetof_array 'struct s { int a; int t[4]; }; int main(void) { return __builtin_offsetof(struct s, t[3]); }'
check offsetof_nested 'struct inner { int p; int q; }; struct s { int a; struct inner i; }; int main(void) { return __builtin_offsetof(struct s, i.q); }'
check offsetof_anon 'struct s { int a; union { int x; long y; }; }; int main(void) { return __builtin_offsetof(struct s, y) + sizeof(struct s); }'
check func_name 'int puts(const char *s); int main(void) { puts(__func__); return 0; }'
check func_name_two 'int puts(const char *s); void helper(void) { puts(__func__); } int main(void) { helper(); puts(__func__); return 0; }'
check stmt_expr 'int main(void) { int n = ({ int t = 3; t * 4; }); return n; }'
check stmt_expr_nested 'int main(void) { return ({ int a = 2; ({ int b = 3; a * b; }); }) + 1; }'
check stmt_expr_in_cond 'int main(void) { int n = 0; if (({ n = 5; n > 3; })) return n; return 0; }'
check compound_literal 'struct p { int x; int y; }; int sum(struct p *q) { return q->x + q->y; } int main(void) { struct p v = (struct p){3, 4}; return sum(&v); }'
check compound_literal_addr 'struct p { int x; int y; }; int sum(struct p *q) { return q->x + q->y; } int main(void) { return sum(&(struct p){5, 6}); }'
check compound_literal_array 'int main(void) { int *t = (int[3]){7, 8, 9}; return t[0] + t[2]; }'
check auto_type 'int main(void) { __auto_type n = 3 * 4; return n; }'
check typeof_expr 'int main(void) { int v = 5; __typeof__(v) w = v * 2; return w; }'
check typeof_deref 'int main(void) { long v = 7; long *p = &v; __typeof__(*p) w = *p; return (int)w; }'
check typeof_comma 'int main(void) { int v = 9; __typeof__((void)0, v) w = v; return w; }'
check typeof_type 'int main(void) { __typeof__(short) w = 3; return w; }'
check typeof_double 'int main(void) { double d = 2.5; __typeof__(d) e = d * 2; return (int)e; }'
check auto_type_ptr 'int main(void) { int v = 7; __auto_type p = &v; return *p; }'
check auto_type_double 'int main(void) { __auto_type d = 1.5; return (int)(d * 4); }'
check auto_type_struct 'struct p { int x; }; int main(void) { struct p v; v.x = 9; __auto_type q = &v; return q->x; }'
check signed_keyword 'typedef __signed__ char s8; typedef __signed char s8b; int main(void) { s8 a = -1; s8b b = 2; return (int)a + (int)b + 42; }'
check compound_literal_lvalue 'int main(void) { return (int[3]){7, 8, 9}[1]; }'
check compound_literal_cond 'struct p { int x; }; int get(struct p *q) { return q->x; } int main(void) { int n = 1; return get(n ? &(struct p){5} : &(struct p){9}); }'

# ---------------------------------------------------------- floating point
#
# The edges are the point of these, not the arithmetic. A NaN is false under
# every comparison but `!=`, `-0.0` is not `0.0`, a `float` is not a `double`,
# and x86-64 has no unsigned 64-bit conversion instruction in either direction.
# Each of those is a place where plausible code is wrong code.
check float_constant 'int main(void) { double d = 1.5; return (int)(d * 2); }'
check float_arith 'int main(void) { double a = 7; double b = 2; return (int)((a / b) * 10); }'
check float_precision 'int main(void) { double a = 7; double b = 2; return (int)(a / b) + ((a / b) == 3.5 ? 10 : 20); }'
check float_compare 'int main(void) { double a = 1.5; double b = 2.5; return (a < b) + (a > b) * 2 + (a <= b) * 4 + (a == a) * 8; }'
check float_global 'double g = 1.5; int main(void) { return (int)(g * 4); }'
check float_global_int_init 'double g = 1; int main(void) { return g == 1.0 ? 7 : 0; }'
check float_global_array 'double t[3] = { 1.5, 2.5, 3.5 }; int main(void) { return (int)(t[0] + t[2]); }'
check float_narrow_global 'float g = 2.5f; int main(void) { return (int)(g * 4); }'
check float_is_not_double 'int main(void) { float f = 0.1f; double d = 0.1; return f == d ? 1 : 2; }'
check float_param 'int sc(double d, int n) { return (int)(d * n); } int main(void) { return sc(1.5, 8); }'
check float_mixed_args 'int m(int a, double b, int c, double d) { return a + (int)b + c + (int)d; } int main(void) { return m(1, 2.5, 3, 4.5); }'
check float_return 'double half(double d) { return d / 2; } int main(void) { return (int)(half(9.0) * 2); }'
# A real variadic prototype, which is also the only test of %al: a variadic
# callee reads it to find out how much of its register save area holds
# arguments, so printf("%f", ...) with it left at zero prints garbage.
check float_printf 'int printf(const char *f, ...); int main(void) { printf("%.3f\n", 1.0 / 8); return 0; }'
check float_printf_mixed 'int printf(const char *f, ...); int main(void) { printf("%d %.1f %d %.1f\n", 1, 2.5, 3, 4.5); return 0; }'
check float_truthy 'int main(void) { double d = 0.5; double z = 0.0; int n = 0; if (d) n += 1; if (z) n += 2; return n; }'
check float_not 'int main(void) { double z = 0.0; return !z + !1.5; }'
check float_neg 'int main(void) { double d = 2.5; return (int)(-d * -2); }'
check float_neg_zero 'int main(void) { double z = 0.0; double n = -z; return 1.0 / n < 0 ? 5 : 6; }'
check float_nan 'int main(void) { double z = 0.0; double n = z / z; return (n != n) + (n == n) * 2 + (n < 1.0) * 4 + (n >= 1.0) * 8; }'
check float_postinc 'int main(void) { double d = 1.5; double e = d++; return (int)(d * 2) + (int)(e * 2); }'
check float_compound 'int main(void) { double d = 1.0; d += 2.5; d *= 2; d -= 1; return (int)d; }'
check float_int_mix 'int main(void) { int i = 7; return (int)(i / 2.0 * 4); }'
check float_to_int_trunc 'int main(void) { double d = 2.9; double e = -2.9; return (int)d * 10 + (int)e; }'
check uint_to_double 'int main(void) { unsigned int u = 4000000000u; double d = u; return (int)(d / 1000000000); }'
check ulong_to_double 'int main(void) { unsigned long u = 18446744073709551615UL; double d = u; return (int)(d / 1000000000000000000.0); }'
check double_to_ulong 'int main(void) { double d = 10000000000000000000.0; unsigned long u = d; return (int)(u / 1000000000000000000UL); }'
check long_to_double 'int main(void) { long l = 1234567890123; double d = l; return (int)(d / 1000000000); }'
check double_to_bool 'int main(void) { double a = 0.4; double z = 0.0; _Bool x = a; _Bool y = z; return x * 2 + y; }'
check float_ternary 'int main(void) { double d = 1 > 0 ? 1.5 : 2.5; return (int)(d * 2); }'
check float_struct 'struct v { double x; double y; }; int main(void) { struct v p; p.x = 1.5; p.y = 2.5; return (int)(p.x + p.y); }'
check float_ptr 'int main(void) { double d = 1.5; double *q = &d; *q = 3.5; return (int)(d * 2); }'
check float_array_local 'int main(void) { double a[3]; for (int i = 0; i < 3; i++) a[i] = i + 0.5; return (int)(a[0] + a[1] + a[2]); }'
check float_short_circuit 'int main(void) { double z = 0.0; double d = 1.5; return (z && 1) + (d || 0) * 2 + (z || d) * 4; }'
check float_while 'int main(void) { double d = 0.0; int n = 0; while (d < 10.0) { d += 2.5; n++; } return n; }'
check float_cast_chain 'int main(void) { double d = 1e10; float f = (float)d; return (int)((double)f / 1e9); }'
check char_to_double 'int main(void) { char c = 100; double d = c; return (int)(d / 4); }'
check unsigned_char_to_double 'int main(void) { unsigned char c = 200; double d = c; return (int)(d / 8); }'

# ------------------------------------ declarations that must agree, and must not
#
# Closing 032's M5: a definition was never compared against an earlier
# declaration, so `long uv_run(...)` followed by a definition returning `int`
# compiled silently. These are the conflicts that must now be caught, and - the
# harder half - the refinements that must still be allowed, because rejecting
# correct C is worse than the gap.
reject conflict_return_type 'long f(void); int f(void) { return 1; } int main(void) { return f(); }'
reject conflict_param_type 'void g(int); void g(double); int main(void) { return 0; }'
reject conflict_param_count 'void g(int); void g(int, int); int main(void) { return 0; }'
reject conflict_object_type 'extern int x; extern long x; int main(void) { return 0; }'
reject conflict_object_vs_function 'int x; int x(void); int main(void) { return 0; }'
reject conflict_typedef 'typedef int T; typedef long T; int main(void) { return 0; }'
reject typedef_then_object 'typedef int T; int T; int main(void) { return 0; }'
reject redefine_function 'int f(void) { return 1; } int f(void) { return 2; } int main(void) { return f(); }'
reject redefine_object 'int x = 1; int x = 2; int main(void) { return x; }'
reject conflict_pointer_depth 'extern int *p; extern int **p; int main(void) { return 0; }'

check agree_no_prototype 'int f(); int f(int a) { return a; } int main(void) { return f(42) - 42; }'
check agree_tentative_array 'extern int a[]; int a[4]; int main(void) { a[0] = 7; return a[0]; }'
check agree_array_param_is_pointer 'void g(int a[10]); void g(int *a); void g(int *a) { a[0] = 3; } int main(void) { int t[2]; g(t); return t[0]; }'
check agree_tentative_object 'int x; int x; int main(void) { x = 5; return x; }'
check agree_repeated_typedef 'typedef int T; typedef int T; int main(void) { T v = 3; return v; }'
check agree_static_then_definition 'static int s(void); static int s(void) { return 7; } int main(void) { return s(); }'
check agree_prototype_then_definition 'int add(int, int); int add(int a, int b) { return a + b; } int main(void) { return add(20, 22); }'
check agree_extern_then_definition 'extern int v; int v = 9; int main(void) { return v; }'
check agree_const_qualifier 'void g(const char *s); void g(const char *s) { (void)s; } int main(void) { g("x"); return 0; }'

# ------------------------------------------------------- inline assembly
#
# The other gap: it was parsed and then refused, because emitting nothing for a
# barrier or a hand-written instruction is a silent wrong answer. Now it is
# emitted. A constraint this does not implement is still refused by name rather
# than guessed at - an operand understood wrongly puts an instruction on the
# wrong register and nothing downstream can notice.
check asm_bare 'int main(void) { __asm__ __volatile__ ("nop"); return 7; }'
check asm_file_scope '__asm__ (".globl librarian_marker\nlibrarian_marker:\n  ret"); int main(void) { return 4; }'
check asm_libuv_pause 'int main(void) { __asm__ __volatile__ ("rep; nop" ::: "memory"); return 0; }'
check asm_output 'int main(void) { int x; __asm__ ("movl $7, %0" : "=r"(x)); return x; }'
check asm_input_output 'int main(void) { int x = 5; int y; __asm__ ("movl %1, %0" : "=r"(y) : "r"(x)); return y; }'
check asm_read_write 'int main(void) { int x = 3; __asm__ ("addl $4, %0" : "+r"(x)); return x; }'
check asm_named_operands 'int main(void) { int a = 2; int b; __asm__ ("movl %[in], %[out]" : [out] "=r"(b) : [in] "r"(a)); return b; }'
check asm_immediate 'int main(void) { int x; __asm__ ("movl %1, %0" : "=r"(x) : "i"(9)); return x; }'
check asm_specific_register 'int main(void) { int x = 6; int y; __asm__ ("movl %%eax, %0" : "=r"(y) : "a"(x)); return y; }'
check asm_clobber 'int main(void) { int x = 1; __asm__ ("movl $2, %%ecx; addl %%ecx, %0" : "+r"(x) : : "ecx"); return x; }'
check asm_memory_operand 'int main(void) { int x = 4; __asm__ ("addl $3, %0" : "+m"(x)); return x; }'
check asm_two_inputs 'int main(void) { int a = 20; int b = 22; int r; __asm__ ("movl %1, %0; addl %2, %0" : "=&r"(r) : "r"(a), "r"(b)); return r; }'
check asm_long_operand 'int main(void) { long x = 100; long y; __asm__ ("movq %1, %0" : "=r"(y) : "r"(x)); return (int)y; }'
check asm_byte_modifier 'int main(void) { int x = 0; __asm__ ("movb $5, %b0" : "=r"(x)); return x & 0xff; }'
check asm_in_loop 'int main(void) { int s = 0; for (int i = 0; i < 4; i++) { int t = i; __asm__ ("addl $1, %0" : "+r"(t)); s += t; } return s; }'
check asm_percent_literal 'int printf(const char *f, ...); int main(void) { int x = 9; __asm__ ("addl $1, %0" : "+r"(x)); printf("%d\n", x); return 0; }'

# ------------------------------------------------ structs by value, both ways
#
# System V's eightbyte classification, which was the last codegen gap libuv
# reached: `uv_buf_init` returns a struct and `buf = uv_buf_init(...)` assigns
# the result.
#
# THE EDGES ARE THE POINT, not the two-int case. A struct of 16 bytes or less
# comes apart into eightbytes and each one goes in the file its own contents
# demand - so `{ double; long; }` arrives in %xmm0 and %rax, and `{ long;
# double; }` in %rax and %xmm0. Anything larger goes in memory, and a MEMORY
# return value is written through a hidden pointer that spends %rdi before the
# first argument gets a register. A struct that would need two registers when
# one is left goes wholly on the stack, not half and half. Each of those is a
# place where plausible code is wrong code, and the control is the only thing
# that can tell.
check struct_arg_pair 'struct p { int x; int y; }; int sum(struct p a) { return a.x * 10 + a.y; } int main(void) { struct p v = { 3, 4 }; return sum(v); }'
check struct_arg_small 'struct s { int x; }; int get(struct s a) { return a.x; } int main(void) { struct s v = { 7 }; return get(v); }'
check struct_arg_char3 'struct s { char a; char b; char c; }; int get(struct s v) { return v.a * 100 + v.b * 10 + v.c; } int main(void) { struct s v = { 1, 2, 3 }; return get(v); }'
check struct_arg_odd12 'struct s { int a; int b; int c; }; int get(struct s v) { return v.a * 100 + v.b * 10 + v.c; } int main(void) { struct s v = { 1, 2, 3 }; return get(v); }'
check struct_arg_memory 'struct s { long a; long b; long c; }; int get(struct s v) { return (int)(v.a * 100 + v.b * 10 + v.c); } int main(void) { struct s v = { 1, 2, 3 }; return get(v); }'
check struct_arg_memory_odd 'struct s { long a; long b; int c; }; int get(struct s v) { return (int)(v.a * 100 + v.b * 10) + v.c; } int main(void) { struct s v = { 1, 2, 3 }; return get(v); }'
check struct_arg_doubles 'struct v { double x; double y; }; int get(struct v p) { return (int)(p.x * 10 + p.y); } int main(void) { struct v p = { 1.5, 2.5 }; return get(p); }'
check struct_arg_mixed_df 'struct m { double d; long n; }; int get(struct m v) { return (int)v.d * 10 + (int)v.n; } int main(void) { struct m v = { 2.5, 3 }; return get(v); }'
check struct_arg_mixed_fd 'struct m { long n; double d; }; int get(struct m v) { return (int)v.n * 10 + (int)v.d; } int main(void) { struct m v = { 3, 2.5 }; return get(v); }'
check struct_arg_float_pair 'struct f2 { float a; float b; }; int get(struct f2 v) { return (int)(v.a * 10 + v.b); } int main(void) { struct f2 v = { 1.5f, 2.5f }; return get(v); }'
check struct_arg_float3 'struct f3 { float a; float b; float c; }; int get(struct f3 v) { return (int)(v.a + v.b + v.c); } int main(void) { struct f3 v = { 1.5f, 2.5f, 3.0f }; return get(v); }'
check struct_arg_ptr_double 'struct pd { int *p; double d; }; int get(struct pd v) { return *v.p * 10 + (int)v.d; } int main(void) { int n = 4; struct pd v = { &n, 2.5 }; return get(v); }'
check struct_arg_int_float_share 'struct s { int a; float b; }; int get(struct s v) { return v.a * 10 + (int)v.b; } int main(void) { struct s v = { 3, 4.5f }; return get(v); }'
check struct_arg_after_five 'struct s { int x; }; int f(int a, int b, int c, int d, int e, struct s g) { return a+b+c+d+e+g.x; } int main(void) { struct s v = { 6 }; return f(1,2,3,4,5,v); }'
check struct_arg_exhausts_regs 'struct p { long a; long b; }; int f(int a, int b, int c, int d, int e, struct p g) { return a+b+c+d+e+(int)(g.a*10+g.b); } int main(void) { struct p v = { 1, 2 }; return f(1,2,3,4,5,v); }'
check struct_arg_two_structs 'struct p { int x; int y; }; int f(struct p a, struct p b) { return a.x+a.y*10+b.x*100+b.y*1000; } int main(void) { struct p u = {1,2}; struct p v = {3,4}; return f(u,v) % 256; }'
check struct_arg_with_scalars 'struct p { int x; int y; }; int f(int a, struct p b, int c, double d) { return a + b.x + b.y + c + (int)d; } int main(void) { struct p v = {2,3}; return f(1,v,4,5.5); }'
check struct_arg_member 'struct in { int a; int b; }; struct out { struct in i; int c; }; int get(struct in v) { return v.a * 10 + v.b; } int main(void) { struct out o = { { 3, 4 }, 5 }; return get(o.i); }'
check struct_arg_deref 'struct p { int x; int y; }; int get(struct p v) { return v.x + v.y; } int main(void) { struct p a = { 5, 6 }; struct p *q = &a; return get(*q); }'
check struct_arg_array_member 'struct s { char c[16]; }; int get(struct s v) { return v.c[0] + v.c[15]; } int main(void) { struct s v; for (int i = 0; i < 16; i++) v.c[i] = i; return get(v); }'
check struct_arg_union 'union u { float f; int i; }; struct s { union u u; int n; }; int get(struct s v) { return v.u.i + v.n; } int main(void) { struct s v; v.u.i = 7; v.n = 2; return get(v); }'
check struct_arg_al_count 'int printf(const char *f, ...); struct v { double x; double y; }; int add(struct v a, double b) { return (int)(a.x + a.y + b); } int main(void) { struct v p = { 1.5, 2.5 }; printf("%d\n", add(p, 3.5)); return 0; }'
check struct_param_modified 'struct p { int x; int y; }; int f(struct p v) { v.x += 10; return v.x + v.y; } int main(void) { struct p a = { 1, 2 }; int r = f(a); return r + a.x; }'
check struct_param_memory_modified 'struct s { long a; long b; long c; }; int f(struct s v) { v.a += 10; return (int)(v.a + v.b + v.c); } int main(void) { struct s a = { 1, 2, 3 }; int r = f(a); return r + (int)a.a; }'
check struct_arg_compound_literal 'struct p { int x; int y; }; int sum(struct p v) { return v.x * 10 + v.y; } int main(void) { return sum((struct p){ 4, 5 }); }'
# An empty struct is GNU C rather than C, and it occupies no register and no
# stack slot - which is not the same as being passed in memory. If `cc` refuses
# it the case says so and is not scored.
check struct_empty 'struct e {}; int take(struct e v, int n) { return n; } struct e mk(void) { struct e r; return r; } int main(void) { struct e v = mk(); return take(v, 7); }'

check struct_return_pair 'struct p { int x; int y; }; struct p mk(int a, int b) { struct p r; r.x = a; r.y = b; return r; } int main(void) { struct p v = mk(3, 4); return v.x * 10 + v.y; }'
check struct_return_buf 'typedef struct { char *base; unsigned long len; } buf_t; buf_t mk(char *b, unsigned long l) { buf_t r; r.base = b; r.len = l; return r; } int main(void) { buf_t b = mk("hi", 2); return (int)b.len * 10 + (b.base[0] == 104); }'
check struct_return_memory 'struct s { long a; long b; long c; }; struct s mk(void) { struct s r; r.a = 1; r.b = 2; r.c = 3; return r; } int main(void) { struct s v = mk(); return (int)(v.a * 100 + v.b * 10 + v.c); }'
check struct_return_doubles 'struct v { double x; double y; }; struct v mk(double a, double b) { struct v r; r.x = a; r.y = b; return r; } int main(void) { struct v p = mk(1.5, 2.5); return (int)(p.x * 10 + p.y); }'
check struct_return_mixed 'struct m { double d; long n; }; struct m mk(void) { struct m r; r.d = 2.5; r.n = 3; return r; } int main(void) { struct m v = mk(); return (int)v.d * 10 + (int)v.n; }'
check struct_return_odd12 'struct s { int a; int b; int c; }; struct s mk(void) { struct s r; r.a = 1; r.b = 2; r.c = 3; return r; } int main(void) { struct s v = mk(); return v.a * 100 + v.b * 10 + v.c; }'
check struct_return_char3 'struct s { char a; char b; char c; }; struct s mk(void) { struct s r; r.a = 1; r.b = 2; r.c = 3; return r; } int main(void) { struct s v = mk(); return v.a * 100 + v.b * 10 + v.c; }'
check struct_return_float3 'struct f3 { float a; float b; float c; }; struct f3 mk(void) { struct f3 r; r.a = 1.5f; r.b = 2.5f; r.c = 3.0f; return r; } int main(void) { struct f3 v = mk(); return (int)(v.a + v.b + v.c); }'
check struct_return_member 'struct p { int x; int y; }; struct p mk(void) { struct p r; r.x = 4; r.y = 5; return r; } int main(void) { return mk().x * 10 + mk().y; }'
check struct_return_discarded 'struct s { long a; long b; long c; }; int n; struct s mk(void) { n++; struct s r; r.a = 1; r.b = 2; r.c = 3; return r; } int main(void) { mk(); mk(); return n; }'
check struct_return_discarded_small 'struct p { int x; int y; }; int n; struct p mk(void) { n += 3; struct p r; r.x = 1; r.y = 2; return r; } int main(void) { mk(); return n; }'
check struct_roundtrip 'struct p { int x; int y; }; struct p twice(struct p v) { struct p r; r.x = v.x * 2; r.y = v.y * 2; return r; } int main(void) { struct p a = { 3, 4 }; struct p b = twice(twice(a)); return b.x + b.y; }'
check struct_return_nested 'struct p { int x; int y; }; struct p mk(int a) { struct p r; r.x = a; r.y = a + 1; return r; } int sum(struct p v) { return v.x + v.y; } int main(void) { return sum(mk(10)); }'
check struct_return_through_ptr 'struct p { int x; int y; }; struct p mk(void) { struct p r; r.x = 6; r.y = 7; return r; } int main(void) { struct p a; struct p *q = &a; *q = mk(); return a.x + a.y; }'
check struct_return_in_loop 'struct p { int x; int y; }; struct p mk(int i) { struct p r; r.x = i; r.y = i * 2; return r; } int main(void) { int s = 0; for (int i = 0; i < 4; i++) { struct p v = mk(i); s += v.x + v.y; } return s; }'
check struct_return_func_ptr 'struct p { int x; int y; }; struct p mk(void) { struct p r; r.x = 20; r.y = 22; return r; } int main(void) { struct p (*fp)(void) = mk; struct p v = fp(); return v.x + v.y; }'
check struct_return_memory_param 'struct s { long a; long b; long c; }; struct s shift(struct s v) { struct s r; r.a = v.b; r.b = v.c; r.c = v.a; return r; } int main(void) { struct s v = { 1, 2, 3 }; struct s w = shift(v); return (int)(w.a * 100 + w.b * 10 + w.c); }'
check struct_return_assign_chain 'struct p { int x; int y; }; struct p mk(void) { struct p r; r.x = 1; r.y = 2; return r; } int main(void) { struct p a; struct p b; a = b = mk(); return a.x + a.y + b.x + b.y; }'
check struct_return_reassign 'struct p { int x; int y; }; struct p mk(int n) { struct p r; r.x = n; r.y = n; return r; } int main(void) { struct p v = mk(1); v = mk(20); return v.x + v.y; }'
check struct_return_void_mix 'struct p { int x; int y; }; struct p mk(void) { struct p r; r.x = 3; r.y = 4; return r; } int use(int a, struct p b, int c) { return a + b.x + b.y + c; } int main(void) { return use(1, mk(), 2); }'
check struct_return_many_args 'struct p { int x; int y; }; struct p mk(int a, int b, int c, int d, int e, int f, int g) { struct p r; r.x = a+b+c; r.y = d+e+f+g; return r; } int main(void) { struct p v = mk(1,2,3,4,5,6,7); return v.x + v.y; }'
# A MEMORY return spends %rdi on the hidden pointer, so the SIXTH integer
# argument is the first one that lands on the stack rather than the seventh.
check struct_memory_return_six_args 'struct s { long a; long b; long c; }; struct s mk(int a, int b, int c, int d, int e, int f) { struct s r; r.a = a+b; r.b = c+d; r.c = e+f; return r; } int main(void) { struct s v = mk(1,2,3,4,5,6); return (int)(v.a + v.b + v.c); }'
check struct_cond 'struct p { int x; int y; }; int main(void) { struct p a = {1,2}; struct p b = {3,4}; int n = 1; struct p c = n ? a : b; return c.x * 10 + c.y; }'
check struct_comma 'struct p { int x; int y; }; struct p mk(void) { struct p r; r.x = 2; r.y = 3; return r; } int main(void) { int n = 0; struct p v = (n = 1, mk()); return v.x * 10 + v.y + n; }'
check struct_return_recursive 'struct p { int x; int y; }; struct p walk(int n) { struct p r; if (n == 0) { r.x = 0; r.y = 1; return r; } r = walk(n - 1); r.x = r.y; r.y = r.x + n; return r; } int main(void) { struct p v = walk(4); return v.x + v.y; }'
reject struct_call_is_not_an_lvalue 'struct p { int x; }; struct p mk(void) { struct p r; r.x = 1; return r; } int main(void) { mk() = mk(); return 0; }'

# ------------------------------------- the same thing, across the ABI boundary
#
# Each of these is run twice more with the two halves built by different
# compilers - see `cross`. A struct put in %xmm0 by one side and read out of
# %rax by the other is the failure these exist to find, and nothing above can.
cross abi_pair \
  'struct p { int x; int y; }; int sum(struct p a) { return a.x * 10 + a.y; }' \
  'struct p { int x; int y; }; int sum(struct p a); int main(void) { struct p v = { 3, 4 }; return sum(v); }'
cross abi_doubles \
  'struct v { double x; double y; }; int sum(struct v a) { return (int)(a.x * 10 + a.y); }' \
  'struct v { double x; double y; }; int sum(struct v a); int main(void) { struct v v = { 1.5, 2.5 }; return sum(v); }'
cross abi_mixed_df \
  'struct m { double d; long n; }; int sum(struct m a) { return (int)a.d * 10 + (int)a.n; }' \
  'struct m { double d; long n; }; int sum(struct m a); int main(void) { struct m v = { 2.5, 3 }; return sum(v); }'
cross abi_mixed_fd \
  'struct m { long n; double d; }; int sum(struct m a) { return (int)a.n * 10 + (int)a.d; }' \
  'struct m { long n; double d; }; int sum(struct m a); int main(void) { struct m v = { 3, 2.5 }; return sum(v); }'
cross abi_memory \
  'struct s { long a; long b; long c; }; int sum(struct s v) { return (int)(v.a * 100 + v.b * 10 + v.c); }' \
  'struct s { long a; long b; long c; }; int sum(struct s v); int main(void) { struct s v = { 1, 2, 3 }; return sum(v); }'
cross abi_odd12 \
  'struct s { int a; int b; int c; }; int sum(struct s v) { return v.a * 100 + v.b * 10 + v.c; }' \
  'struct s { int a; int b; int c; }; int sum(struct s v); int main(void) { struct s v = { 1, 2, 3 }; return sum(v); }'
cross abi_char3 \
  'struct s { char a; char b; char c; }; int sum(struct s v) { return v.a * 100 + v.b * 10 + v.c; }' \
  'struct s { char a; char b; char c; }; int sum(struct s v); int main(void) { struct s v = { 1, 2, 3 }; return sum(v); }'
cross abi_float_pair \
  'struct f2 { float a; float b; }; int sum(struct f2 v) { return (int)(v.a * 10 + v.b); }' \
  'struct f2 { float a; float b; }; int sum(struct f2 v); int main(void) { struct f2 v = { 1.5f, 2.5f }; return sum(v); }'
cross abi_int_float_share \
  'struct s { int a; float b; }; int sum(struct s v) { return v.a * 10 + (int)v.b; }' \
  'struct s { int a; float b; }; int sum(struct s v); int main(void) { struct s v = { 3, 4.5f }; return sum(v); }'
cross abi_exhausts_regs \
  'struct p { long a; long b; }; int f(int a, int b, int c, int d, int e, struct p g) { return a+b+c+d+e+(int)(g.a*10+g.b); }' \
  'struct p { long a; long b; }; int f(int a, int b, int c, int d, int e, struct p g); int main(void) { struct p v = { 1, 2 }; return f(1,2,3,4,5,v); }'
cross abi_return_pair \
  'struct p { int x; int y; }; struct p mk(int a, int b) { struct p r; r.x = a; r.y = b; return r; }' \
  'struct p { int x; int y; }; struct p mk(int a, int b); int main(void) { struct p v = mk(3, 4); return v.x * 10 + v.y; }'
cross abi_return_memory \
  'struct s { long a; long b; long c; }; struct s mk(void) { struct s r; r.a = 1; r.b = 2; r.c = 3; return r; }' \
  'struct s { long a; long b; long c; }; struct s mk(void); int main(void) { struct s v = mk(); return (int)(v.a * 100 + v.b * 10 + v.c); }'
cross abi_return_doubles \
  'struct v { double x; double y; }; struct v mk(void) { struct v r; r.x = 1.5; r.y = 2.5; return r; }' \
  'struct v { double x; double y; }; struct v mk(void); int main(void) { struct v p = mk(); return (int)(p.x * 10 + p.y); }'
cross abi_return_odd12 \
  'struct s { int a; int b; int c; }; struct s mk(void) { struct s r; r.a = 1; r.b = 2; r.c = 3; return r; }' \
  'struct s { int a; int b; int c; }; struct s mk(void); int main(void) { struct s v = mk(); return v.a * 100 + v.b * 10 + v.c; }'
cross abi_return_float3 \
  'struct f3 { float a; float b; float c; }; struct f3 mk(void) { struct f3 r; r.a = 1.5f; r.b = 2.5f; r.c = 3.0f; return r; }' \
  'struct f3 { float a; float b; float c; }; struct f3 mk(void); int main(void) { struct f3 v = mk(); return (int)(v.a + v.b + v.c); }'
# `uv_buf_init`, which is the shape that stopped four of libuv's units.
cross abi_buf_init \
  'typedef struct { char *base; unsigned long len; } buf_t; buf_t mk(char *b, unsigned long l) { buf_t r; r.base = b; r.len = l; return r; }' \
  'typedef struct { char *base; unsigned long len; } buf_t; buf_t mk(char *b, unsigned long l); int main(void) { buf_t b = mk("hi", 2); return (int)b.len * 10 + (b.base[0] == 104); }'
cross abi_memory_return_six_args \
  'struct s { long a; long b; long c; }; struct s mk(int a, int b, int c, int d, int e, int f) { struct s r; r.a = a+b; r.b = c+d; r.c = e+f; return r; }' \
  'struct s { long a; long b; long c; }; struct s mk(int a, int b, int c, int d, int e, int f); int main(void) { struct s v = mk(1,2,3,4,5,6); return (int)(v.a + v.b + v.c); }'
cross abi_two_structs \
  'struct p { int x; int y; }; int f(struct p a, struct p b) { return a.x+a.y*10+b.x*100+b.y*1000; }' \
  'struct p { int x; int y; }; int f(struct p a, struct p b); int main(void) { struct p u = {1,2}; struct p v = {3,4}; return f(u,v) % 256; }'
cross abi_array_member \
  'struct s { char c[16]; }; int sum(struct s v) { return v.c[0] + v.c[15]; }' \
  'struct s { char c[16]; }; int sum(struct s v); int main(void) { struct s v; for (int i = 0; i < 16; i++) v.c[i] = i; return sum(v); }'
cross abi_roundtrip \
  'struct p { int x; int y; }; struct p twice(struct p v) { struct p r; r.x = v.x * 2; r.y = v.y * 2; return r; }' \
  'struct p { int x; int y; }; struct p twice(struct p v); int main(void) { struct p a = { 3, 4 }; struct p b = twice(twice(a)); return b.x + b.y; }'

# ------------------------------------- the address of a symbol somebody else owns
#
# WHY 317 CASES MISSED THIS. Every case above either calls an external function
# directly or takes the address of one defined in the same unit, and both work
# with a RIP-relative `lea`. Nothing took the ADDRESS of a function in libc -
# and libuv does, in `uv_pipe_getsockname`, which hands `getsockname` itself to
# a helper. That address is not known until the loader fills it in, so a
# RIP-relative lea asks the linker for something it cannot write and the link
# fails outright on a PIE, which is the default here.
#
# Linking is part of `check`, so these cases fail at the link if the form is
# wrong rather than producing a wrong answer - which is the good kind of
# failure, and exactly what was not being asked for.
check extern_fn_address 'unsigned long strlen(const char *); int main(void) { unsigned long (*f)(const char *) = strlen; return (int)f("abcd"); }'
check extern_fn_as_argument 'unsigned long strlen(const char *); static unsigned long call(unsigned long (*f)(const char *), const char *s) { return f(s); } int main(void) { return (int)call(strlen, "abcdefg"); }'
check extern_fn_address_static_init 'unsigned long strlen(const char *); static unsigned long (*f)(const char *) = strlen; int main(void) { return (int)f("ab"); }'
check extern_fn_address_compared 'unsigned long strlen(const char *); int main(void) { unsigned long (*f)(const char *) = strlen; return f == strlen ? 9 : 1; }'
check extern_data_address 'extern char **environ; int main(void) { char ***p = &environ; return *p == environ ? 7 : 1; }'
# The lea path has to keep working for this unit's own symbols, which have no
# GOT entry to go through.
check own_fn_address 'static int twice(int x) { return x * 2; } int main(void) { int (*f)(int) = twice; return f(10) + (f == twice); }'
check own_data_address 'static int x = 5; int main(void) { int *p = &x; return *p + (p == &x); }'
check own_string_address 'int main(void) { const char *s = "abc"; const char *t = s; return t[0] == 97 ? 6 : 1; }'

# --------------------------------- an array whose length comes from its initialiser
#
# WHAT THIS MISSED FOR 317 CASES: every array above was written with its
# length. C11 6.7.9p22 says `char s[] = "abc"` takes its length from the
# initialiser, and until this compiler did that, the type stayed incomplete -
# which is not a refusal but wrong code. `sizeof` answered 0, a static object
# emitted ONE byte, and an automatic one got a frame slot of no size.
#
# libuv is where it showed: `inet_ntop4` formats through a function-scope
# `static const char fmt[] = "%u.%u.%u.%u"`, which became the single byte `%`,
# so `uv_inet_ntop` returned ENOSPC for every address and 191 of libuv's own
# tests failed. Every case here prints `sizeof` as well as the contents,
# because the contents alone passed for an automatic array while its size was
# still 0.
check array_string_file_scope 'char fmt[] = "%u.%u.%u.%u"; int main(void) { return printf("[%s] %d\n", fmt, (int)sizeof(fmt)); }' stdio
check array_string_static_file_scope 'static const char fmt[] = "abcdef"; int main(void) { return printf("[%s] %d\n", fmt, (int)sizeof(fmt)); }' stdio
check array_string_function_static 'int main(void) { static const char fmt[] = "%u.%u"; return printf("[%s] %d\n", fmt, (int)sizeof(fmt)); }' stdio
check array_string_automatic 'int main(void) { char b[] = "abcdef"; return printf("[%s] %d\n", b, (int)sizeof(b)); }' stdio
check array_string_as_format 'int main(void) { static const char fmt[] = "%d.%d"; char t[16]; int l = snprintf(t, sizeof(t), fmt, 7, 8); return printf("l=%d [%s]\n", l, t); }' stdio
check array_braces_file_scope 'int g[] = { 11, 22, 33, 44 }; int main(void) { return printf("%d %d\n", (int)sizeof(g), g[0]+g[1]+g[2]+g[3]); }' stdio
check array_braces_automatic 'int main(void) { int a[] = { 5, 6, 7 }; return printf("%d %d\n", (int)sizeof(a), a[0]+a[1]+a[2]); }' stdio
check array_braces_designated 'int a[] = { [3] = 7 }; int main(void) { return printf("%d %d %d\n", (int)sizeof(a), a[0], a[3]); }' stdio
check array_braces_short 'int a[] = { 1 }; int main(void) { return printf("%d %d\n", (int)sizeof(a), a[0]); }' stdio
check array_of_pointers_no_length 'const char *v[] = { "aa", "bbb" }; int main(void) { return printf("%d %s %s\n", (int)sizeof(v), v[0], v[1]); }' stdio
check array_of_arrays_no_length 'int m[][2] = { { 1, 2 }, { 3, 4 } }; int main(void) { return printf("%d %d\n", (int)sizeof(m), m[1][0]); }' stdio
check array_of_structs_no_length 'struct p { int x; int y; }; struct p a[] = { { 1, 2 }, { 3, 4 }, { 5, 6 } }; int main(void) { return printf("%d %d\n", (int)sizeof(a), a[2].x); }' stdio
check array_length_counts_elements 'char b[] = "ab"; int main(void) { return printf("%d %d\n", (int)(sizeof(b) / sizeof(b[0])), (int)sizeof(b)); }' stdio
# The length written out has to keep working, and so does an array still
# genuinely incomplete because nothing initialises it here.
check array_string_explicit_length 'static const char fmt[16] = "%u.%u"; int main(void) { return printf("[%s] %d\n", fmt, (int)sizeof(fmt)); }' stdio
check array_extern_completed_later 'extern int a[]; int a[4] = { 1, 2, 3, 4 }; int main(void) { return printf("%d %d\n", (int)sizeof(a), a[3]); }' stdio

# ------------------------------------------------------ __attribute__ and layout
#
# WHY NONE OF THIS WAS TESTED BEFORE: glibc deleted every `__attribute__`
# before the parser saw one. `sys/cdefs.h` does
#
#   #if !(defined __GNUC__ || defined __clang__)
#   # define __attribute__(xyz)  /* Ignore */
#
# on the stated grounds that "all of the ways we use this do fine if they are
# omitted". They do not: `bits/epoll.h` packs `struct epoll_event` with it, so
# omitted, the struct was 16 bytes with `data` at offset 8 while the KERNEL
# writes 12 with `data` at 4. libuv read every epoll event shifted by four
# bytes and died inside `uv__io_poll` on an `fd` belonging to the next event.
#
# Every case prints sizeof AND an offset, because a wrong layout with the
# right first member passes anything that only reads the first member.
check packed_struct 'struct __attribute__((packed)) s { int a; long b; }; int main(void) { struct s x; return printf("%d %d\n", (int)sizeof(x), (int)((char *)&x.b - (char *)&x)); }' stdio
check packed_struct_trailing 'struct s { int a; long b; } __attribute__((packed)); int main(void) { struct s x; return printf("%d %d\n", (int)sizeof(x), (int)((char *)&x.b - (char *)&x)); }' stdio
check packed_underscored 'struct s { int a; long b; } __attribute__((__packed__)); int main(void) { struct s x; return printf("%d %d\n", (int)sizeof(x), (int)((char *)&x.b - (char *)&x)); }' stdio
check packed_tag_then_attr 'struct __attribute__((packed)) s; struct s { char c; int i; } __attribute__((packed)); int main(void) { struct s x; return printf("%d %d\n", (int)sizeof(x), (int)((char *)&x.i - (char *)&x)); }' stdio
check packed_union_member 'struct __attribute__((packed)) s { unsigned int e; union { void *p; int fd; } d; }; int main(void) { struct s x; return printf("%d %d\n", (int)sizeof(x), (int)((char *)&x.d - (char *)&x)); }' stdio
check packed_char_then_long 'struct __attribute__((packed)) s { char c; long l; short t; }; int main(void) { struct s x; return printf("%d %d %d\n", (int)sizeof(x), (int)((char *)&x.l - (char *)&x), (int)((char *)&x.t - (char *)&x)); }' stdio
check packed_array_stride 'struct __attribute__((packed)) s { unsigned int a; long b; }; struct s v[3]; int main(void) { return printf("%d %d\n", (int)sizeof(v), (int)((char *)&v[1] - (char *)&v[0])); }' stdio
check unpacked_is_unchanged 'struct s { int a; long b; }; int main(void) { struct s x; return printf("%d %d\n", (int)sizeof(x), (int)((char *)&x.b - (char *)&x)); }' stdio
check aligned_struct 'struct __attribute__((aligned(32))) s { int a; }; int main(void) { struct s x; return printf("%d %d\n", (int)sizeof(x), (int)_Alignof(struct s)); }' stdio
check aligned_member 'struct s { char c; int i __attribute__((aligned(16))); }; int main(void) { struct s x; return printf("%d %d\n", (int)sizeof(x), (int)((char *)&x.i - (char *)&x)); }' stdio
check aligned_member_beats_packed 'struct __attribute__((packed)) s { char c; int i __attribute__((aligned(4))); }; int main(void) { struct s x; return printf("%d %d\n", (int)sizeof(x), (int)((char *)&x.i - (char *)&x)); }' stdio
check aligned_expression_argument 'struct s { long long a __attribute__((aligned(__alignof__(long long)))); }; int main(void) { return printf("%d %d\n", (int)sizeof(struct s), (int)_Alignof(struct s)); }' stdio
check alignof_spellings 'int main(void) { return printf("%d %d %d\n", (int)_Alignof(long), (int)__alignof__(long), (int)__alignof__(double)); }' stdio
# The real thing, read from the real header, which is what actually broke.
check epoll_event_layout 'int main(void) { struct epoll_event e; return (int)sizeof(e) * 16 + (int)((char *)&e.data - (char *)&e); }' sys/epoll
# `max_align_t` IS NOT TESTED HERE EITHER, and for a reason that is older
# than this section: `long double` is mapped to `double` in this compiler
# (ast.rs says so), so `__alignof__(long double)` is 8 where the ABI says
# 16, and gcc's `max_align_t` - which is built out of exactly that - comes
# out 8-aligned here against 16 there. The attribute machinery is right;
# the type underneath it is not, and scoring this case would report a
# long-double gap as an attribute defect. It is named in the compiler's
# documentation instead.
# An attribute in every other place gcc allows one has to PARSE, even where
# this compiler then drops it - these were all refused the moment glibc
# stopped deleting them.
check attribute_on_function 'static int f(void) __attribute__((unused)); static int f(void) { return 3; } int main(void) { return f(); }'
check attribute_on_parameter 'static int f(int x __attribute__((unused))) { return 4; } int main(void) { return f(1); }'
check attribute_on_object 'int x __attribute__((aligned(16))) = 5; int main(void) { return x; }'
check attribute_with_arguments 'extern int p(const char *, ...) __attribute__((format(printf, 1, 2))); int main(void) { return 0; }'
check attribute_several_in_one 'struct s { int a; } __attribute__((packed, aligned(8))); int main(void) { return printf("%d %d\n", (int)sizeof(struct s), (int)_Alignof(struct s)); }' stdio
check attribute_empty_list 'int f(void) __attribute__(()); int f(void) { return 6; } int main(void) { return f(); }'
check attribute_on_typedef 'typedef struct { int a; long b; } __attribute__((packed)) t; int main(void) { return printf("%d\n", (int)sizeof(t)); }' stdio
# THE FOUR DELIBERATE DIFFERENCES, EACH ONE NOW A CASE RATHER THAN A COMMENT.
#
# This block used to be a paragraph explaining that `mode` and `vector_size`
# could not be tested: they change a type, this compiler does not implement
# them, and `cc` implements both - so `check` would fail them and `reject`
# would skip them, and the difference lived in prose. `names` is the mechanism
# that was missing, and the same hole had swallowed two more.
#
# Each of these refuses on purpose. What is asserted is that the refusal says
# WHICH feature, because that sentence is the only thing standing between a
# missing feature and a reader who thinks their program is wrong.
names attribute_mode 'typedef int qi __attribute__((mode(QI))); int main(void) { return sizeof(qi); }' 'mode'
names attribute_vector_size 'typedef int v4 __attribute__((vector_size(16))); int main(void) { return sizeof(v4); }' 'vector_size'
names variable_length_array_inner 'int main(void) { int n = 4; char p[3][n]; return p[0][0]; }' 'is not implemented here'
names variable_length_array_with_a_jump 'int main(void) { int n = 4; char p[n]; p[0] = 1; goto d; d: return p[0]; }' 'also contains a `goto`'
names asm_goto 'int main(void) { __asm__ goto ("jmp %l0" : : : : lab); lab: return 0; }' 'asm goto'
names chained_designator 'struct q { int a; }; struct p { struct q b; }; int main(void) { struct p x = { .b.a = 3 }; return x.b.a; }' 'chained designator'
names bitfield_write 'struct s { int a : 3; }; int main(void) { struct s v; v.a = 2; return v.a; }' 'assigning to, a bit-field is not implemented'
names asm_unknown_constraint 'int main(void) { int x = 1; __asm__ ("" : : "X"(x)); return x; }' 'refused rather than guessed at'
names asm_float_operand 'int main(void) { double d = 1.5; __asm__ ("" : "+r"(d)); return (int)d; }' 'floating-point operand needs an SSE constraint'
# THE PARAMETER CASE IS NOT ONE OF THESE, and it was written here first.
# `void f(int n, char p[n])` looks like a variable-length array and is not
# one: 6.7.6.3p7 adjusts a parameter of array type to a pointer, so the
# bound never reaches the type. This parser evaluated it anyway and refused
# the function with "`n` has not been declared" - blaming the program for
# naming its own argument. It is ordinary C, so it belongs with the cases
# that compile and run, above.
# TWO OF THOSE FOUR ARE NO LONGER DIFFERENCES, and they are here rather than
# above because they now compile and RUN against the control like everything
# else. Both were refusals this compiler was entitled to - C99 removed
# implicit function declarations and gcc only warns, and a variable-length
# array needs a frame sized while the program runs - and both meant a file the
# control builds and this front end could not. A refusal that names itself is
# better than a wrong answer and worse than the feature.
#
# An implicitly declared function is `int ()` in the innermost block, which is
# what C89 said. The case defines the function AFTER the call, because that is
# the shape the rule exists for.
check implicit_declaration 'int main(void) { return twice(21); } int twice(int x) { return x * 2; }'
# A NAME THAT IS NOT CALLED IS STILL UNDECLARED. C89's rule never covered one,
# and this is the case that keeps the new one from swallowing it.
reject undeclared_name 'int main(void) { return nope; }'
# A variable-length array: the storage, its length through `sizeof`, a row of
# them, and the two cases where the stack pointer has to come back - a loop
# that allocates a hundred thousand times, and a `break` out of one.
check vla_local 'static int sum(char *p, int n) { int t = 0; for (int i = 0; i < n; i++) t += p[i]; return t; } int main(void) { int n = 5; char p[n]; for (int i = 0; i < n; i++) p[i] = (char)(i + 1); return sum(p, n); }'
check vla_sizeof 'int main(void) { int n = 7; char p[n]; return (int)sizeof p; }'
check vla_of_rows 'int main(void) { int n = 3; char p[n][4]; p[2][3] = 9; return p[2][3] + (int)sizeof p; }'
check vla_in_a_loop 'static int touch(char *p, int n) { p[0] = 1; p[n - 1] = 2; return p[0] + p[n - 1]; } int main(void) { int t = 0; for (int i = 0; i < 100000; i++) { char p[1000]; t += touch(p, 1000); t %= 97; } return t; }'
check vla_nested_loops 'static int sum(char *p, int n) { int t = 0; for (int i = 0; i < n; i++) t += p[i]; return t; } int main(void) { int t = 0; for (int i = 1; i <= 4; i++) { char p[i]; for (int j = 0; j < i; j++) { char q[j + 1]; q[0] = (char)(j + 1); p[j] = q[0]; } t += sum(p, i); } int w = 0; int k = 12; while (k > 9) { char z[k]; z[0] = 1; w += z[0]; k--; } return t + w; }'
check vla_after_a_break 'int main(void) { int n = 8; int t = 0; for (int i = 0; i < 4; i++) { char p[n]; p[0] = (char)i; t += p[0]; if (i == 2) break; } return t; }'
# C11 6.7.9p3: one may not be initialised, and the control refuses it too - so
# this is `reject` rather than a refusal of our own.
reject vla_initialised 'int main(void) { int n = 4; char p[n] = { 1 }; return p[0]; }'
# `__asm__` after a declarator RENAMES THE SYMBOL. glibc redirects its
# large-file functions this way, and it only became visible once `__GNUC__`
# was defined - a skipped label links to whatever happens to share the name.
check asm_label_renames 'int real(void) { return 7; } int alias(void) __asm__("real"); int main(void) { return alias(); }'
check asm_label_concatenated 'int real(void) { return 8; } int alias(void) __asm__("" "real"); int main(void) { return alias(); }'

echo
echo "######## $pass passed, $fail failed ########"

# The one line tools/all.sh reads, in the shape every suite prints. A SKIP is
# not in `asked`: `check` and `reject` both skip when the control disagrees
# with a case's premise, and a skipped case measures nothing - so losing one
# shows up as a shortfall against the number src/harnesses.rs declares rather
# than as a smaller green run.
printf 'tally %s asked=%d failed=%d\n' check "$((pass + fail))" "$fail"
if [ "$fail" -gt 0 ]; then
  echo "  the full list: $W/failures.txt"
  exit 1
fi
