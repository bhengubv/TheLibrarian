# THE CHANGE PATTERNS, FOR ALL TEN LANGUAGES, IN ONE PLACE.
#
# Sourced by the harnesses that ask the three questions this project exists to
# answer. It is a table rather than code because what matters about it is that
# a person can read every row and check it against the language.
#
# Each row is   language | pattern | expectation | before | after
#
# `before` is text that must appear EXACTLY ONCE in the fixture and is
# replaced by `after`; the literal `+` means append `after` to the end
# instead. `\n` and `\t` in `after` are interpreted.
#
# EVERY VARIANT STILL COMPILES. That is not politeness: the declared routes
# run the language's own compiler, and a variant that does not compile
# measures the compiler's error recovery instead of the route. It is why the
# signature pattern ADDS A PARAMETER the body ignores rather than changing a
# return type - a return type cannot be changed in nine of these ten without
# changing the body with it, and then two things moved.
#
# THE EXPECTATIONS, AND WHY EACH ONE IS WHAT IT IS
#
#   hold    the surface must NOT move. These are the patterns the project
#           exists for: a comment, whitespace, and a private body are changes
#           no dependent can observe, so a route that moves on one of them
#           costs a rebuild nobody owed. A `hold` that fails is a waste.
#
#   move    the surface MUST move. A new public declaration, a changed public
#           signature, and a changed public constant's VALUE - the last
#           because a constant is folded into every dependent that reads it,
#           which is the defect 051 found in Java's route and fixed with
#           `javap -constants`. A `move` that fails is a MISSED CHANGE: a
#           dependent served a stale artifact, and the one failure this
#           project cannot have. These are the rows that matter.
#
#   record  reported, not gated. A PUBLIC body is interface in some of these
#           languages and not in others - an `inline` function's body reaches
#           every caller, a Rust public item's extent includes its body in the
#           scanner's surface (048), a `.cpp` definition's body reaches
#           nobody. Both answers are correct for some route, so a gate here
#           would be asserting one language's rule about another's. The value
#           is printed per language and per route instead, which is also how
#           the difference between two routes for one language becomes
#           visible.
#
# WHY `privbody` IS `record` FOR C++, C# AND JAVA, AND `hold` FOR THE OTHER
# SEVEN. The scanner's grain is the TOP-LEVEL declaration, and in a
# class-based language that declaration is the class: `librarian surface` on
# these three fixtures publishes one row, `Lib`, whose digest covers the
# class whole, private members included. So the scanner cannot answer this
# question for them, and an expectation of `hold` would be asserting a
# precision it does not claim.
#
# For C++ that is not even a limitation of the scanner but of the language -
# `private` controls name lookup rather than object layout, so a private
# field changes the object's size and a private virtual changes the vtable.
# ARCHITECTURE.md calls it the ceiling for C++.
#
# For C# and Java it IS a limitation, and it is exactly the one the DECLARED
# route is for: `javap -package` prints member signatures without bodies, so
# a private body change leaves Java's declared surface where it was.
# PATTERN_DECLARED below says so, which makes the scanner and the declared
# route comparable on one row - rung 5's word *better*, with a pattern behind
# it rather than an adjective.

# WHY `python|constvalue` IS `hold` FOR THE DECLARED ROUTE. A constant whose
# value is folded into every dependent that reads it is the defect 051 found
# in Java, where `javap` without `-constants` left the surface unmoved while
# dependents compiled to different bytes. Python does not fold: a dependent
# holds the NAME, and resolves it at import. That was measured rather than
# argued - `app.py` doing `from lib import LIMIT` compiles to a
# BYTE-IDENTICAL `app.pyc` with LIMIT at 10 and at 11, while `lib.pyc` itself
# differs as it must. So the declared route is right to hold, and the
# scanner, which moves because the declaration's text changed, is paying for
# a rebuild nobody owed.
#
# Both overrides below are the same shape: a row where the declared route is
# measurably finer than reading the source text, which is what rung 5 asks
# for and what this pair of harnesses exists to show.

# Where a DECLARED route is expected to answer better than the scanner.
# language | pattern | the declared route's expectation
# WHY TWO GO ROWS ARE `record`. Go's export data is not a list of
# signatures: it carries the BODIES of functions eligible for inlining,
# because that is how cross-package inlining works. `helper` is two lines, so
# it is inlinable, and `Add` calls it - which puts a private body into the
# published surface legitimately, since a dependent that inlines `Add` really
# can compile differently when `helper` changes. The same data carries
# POSITIONS for those bodies, so reindenting an inlinable function moves the
# digest too.
#
# Both are therefore measured as moving, and neither is asserted. Deciding
# whether they SHOULD move needs the dependent's own object compared across
# the change - 008's rule, that a unit needs rebuilding if and only if its
# object would differ - and that is a dependent-level measurement belonging
# to 052 and 055 rather than to a seven-second harness. Named, not assumed.

# Where a DECLARED route is expected to answer better than the scanner, or
# where it cannot be gated at all.
# language | pattern | the declared route's expectation
# ARKTS IS PYTHON'S ANSWER, MEASURED THE SAME WAY. `export const LIMIT:
# number = 10` carries an explicit type, so the emitted `.d.ets` states the
# TYPE and not the value, and a dependent holds the binding rather than the
# number. Checked rather than reasoned about: `app.ets` doing `import {
# LIMIT }` compiles to a BYTE-IDENTICAL `app.js` through the SDK's own
# compiler with LIMIT at 10 and at 11, while `lib.js` differs. So the route
# is right to hold.
#
# Kotlin is the opposite and moves, correctly: `const val` is a compile-time
# constant on the JVM and really is folded into every dependent that reads
# it. Three languages, three different right answers, and the only way to
# tell them apart was to compile a dependent and compare its bytes - which
# is how all four of this project's missed changes were found.

# SWIFT HOLDS TOO, AND GETTING THAT ANSWER TOOK THREE INSTRUMENTS. The
# `.swiftinterface` prints `public let LIMIT: Swift::Int` without the value,
# so the surface holds; the question is whether a dependent folds it. Under
# `-enable-library-evolution`, which is the mode this route compiles in, it
# should not - but 005 is why a Swift claim does not rest on "should".
#
# Comparing the dependent's OBJECT across the change said DIFFERS, and the
# control said that was noise: the same source in two directories gave two
# objects, and so did the same source twice in ONE directory. swiftc's object
# is not reproducible in this configuration, so that instrument cannot ask
# this question and its answer was discarded rather than published.
#
# `-emit-sil` is reproducible - the same content twice gives identical SIL -
# and across LIMIT at 10 and at 11 the dependent's SIL is IDENTICAL. So the
# route is right to hold, measured with an instrument whose control passes.
#
# The object-level comparison is left unclaimed. It would have been the
# fifth missed change in this range had the control not been run first.

# PYTHON IS SPELLED DIFFERENTLY ON THE TWO HOSTS THIS SUITE RUNS ON.
#
# Windows has `python`, and a `python3` that is a Store alias stub which exits
# without running anything. The distro has `python3` and no `python` at all. So
# `python` first, then `python3`, and never one spelling hardcoded: the first
# run of this suite inside WSL lost 30 of 30 questions to `python: command not
# found`, and a lost question reads as nothing having failed.
PY=${PY:-$(command -v python 2>/dev/null || command -v python3 2>/dev/null)}

PATTERN_DECLARED="
java|privbody|hold
python|constvalue|hold
arkts|constvalue|hold
swift|constvalue|hold
go|whitespace|record
go|privbody|record
"

# language | directory under collection/patterns | file
PATTERN_FIXTURES="
c|c|lib.c
c++|cpp|lib.cpp
c#|csharp|Lib.cs
java|java|Lib.java
kotlin|kotlin|lib.kt
rust|rust|lib.rs
swift|swift|lib.swift
go|go|lib.go
python|python|lib.py
arkts|arkts|lib.ets
"

# The line comment each language uses. Python's `#` and ArkTS's `//` are not
# interchangeable, and a loop over one syntax gets the other silently wrong.
PATTERN_COMMENTS="
c|/* a comment nobody compiles */
c++|// a comment nobody compiles
c#|// a comment nobody compiles
java|// a comment nobody compiles
kotlin|// a comment nobody compiles
rust|// a comment nobody compiles
swift|// a comment nobody compiles
go|// a comment nobody compiles
python|# a comment nobody compiles
arkts|// a comment nobody compiles
"

PATTERN_EDITS="
c|whitespace|hold|    return helper(a) + b;|        return helper(a) + b;
c|privbody|hold|    return a;|    return a + 0;
c|pubbody|record|return helper(a) + b;|return b + helper(a);
c|newpublic|move|+|\nint added(int n) {\n    return n;\n}\n
c|signature|move|int add(int a, int b) {|int add(int a, int b, int c) {
c|constvalue|move|#define LIMIT 10|#define LIMIT 11

c++|whitespace|hold|    return helper(a) + b;|        return helper(a) + b;
c++|privbody|record|    return a;|    return a + 0;
c++|pubbody|record|return helper(a) + b;|return b + helper(a);
c++|newpublic|move|+|\nnamespace lib {\nint added(int n) {\n    return n;\n}\n}\n
c++|signature|move|int add(int a, int b) {|int add(int a, int b, int c) {
c++|constvalue|move|const int LIMIT = 10;|const int LIMIT = 11;

c#|whitespace|hold|        return Helper(a) + b;|            return Helper(a) + b;
c#|privbody|record|        return a;|        return a + 0;
c#|pubbody|record|return Helper(a) + b;|return b + Helper(a);
c#|newpublic|move|    public static int Scaled(int n)|    public static int Added(int n)\n    {\n        return n;\n    }\n\n    public static int Scaled(int n)
c#|signature|move|public static int Add(int a, int b)|public static int Add(int a, int b, int c = 0)
c#|constvalue|move|public const int Limit = 10;|public const int Limit = 11;

java|whitespace|hold|        return helper(a) + b;|            return helper(a) + b;
java|privbody|record|        return a;|        return a + 0;
java|pubbody|record|return helper(a) + b;|return b + helper(a);
java|newpublic|move|    public static int scaled(int n)|    public static int added(int n) {\n        return n;\n    }\n\n    public static int scaled(int n)
java|signature|move|public static int add(int a, int b)|public static int add(int a, int b, int c)
java|constvalue|move|public static final int LIMIT = 10;|public static final int LIMIT = 11;

kotlin|whitespace|hold|fun add(a: Int, b: Int): Int = helper(a) + b|fun add(a: Int,  b: Int): Int = helper(a) + b
kotlin|privbody|hold|private fun helper(a: Int): Int = a|private fun helper(a: Int): Int = a + 0
kotlin|pubbody|record|fun add(a: Int, b: Int): Int = helper(a) + b|fun add(a: Int, b: Int): Int = b + helper(a)
kotlin|newpublic|move|+|\nfun added(n: Int): Int = n\n
kotlin|signature|move|fun add(a: Int, b: Int): Int = helper(a) + b|fun add(a: Int, b: Int, c: Int = 0): Int = helper(a) + b
kotlin|constvalue|move|const val LIMIT: Int = 10|const val LIMIT: Int = 11

rust|whitespace|hold|    helper(a) + b|        helper(a) + b
rust|privbody|hold|fn helper(a: i32) -> i32 {\n    a\n}|fn helper(a: i32) -> i32 {\n    a + 0\n}
rust|pubbody|record|    helper(a) + b|    b + helper(a)
rust|newpublic|move|+|\npub fn added(n: i32) -> i32 {\n    n\n}\n
rust|signature|move|pub fn add(a: i32, b: i32) -> i32 {|pub fn add(a: i32, b: i32, _c: i32) -> i32 {
rust|constvalue|move|pub const LIMIT: i32 = 10;|pub const LIMIT: i32 = 11;

swift|whitespace|hold|    return helper(a) + b|        return helper(a) + b
swift|privbody|hold|    return a\n}|    return a + 0\n}
swift|pubbody|record|return helper(a) + b|return b + helper(a)
swift|newpublic|move|+|\npublic func added(_ n: Int) -> Int {\n    return n\n}\n
swift|signature|move|public func add(_ a: Int, _ b: Int) -> Int {|public func add(_ a: Int, _ b: Int, _ c: Int) -> Int {
swift|constvalue|move|public let LIMIT: Int = 10|public let LIMIT: Int = 11

go|whitespace|hold|\treturn helper(a) + b|\t\treturn helper(a) + b
go|privbody|hold|\treturn a\n}|\treturn a + 0\n}
go|pubbody|record|return helper(a) + b|return b + helper(a)
go|newpublic|move|+|\nfunc Added(n int) int {\n\treturn n\n}\n
go|signature|move|func Add(a int, b int) int {|func Add(a int, b int, c int) int {
go|constvalue|move|const Limit int = 10|const Limit int = 11

python|whitespace|hold|    return _helper(a) + b|    return _helper(a)  + b
python|privbody|hold|def _helper(a):\n    return a|def _helper(a):\n    return a + 0
python|pubbody|record|return _helper(a) + b|return b + _helper(a)
python|newpublic|move|+|\n\ndef added(n):\n    return n\n
python|signature|move|def add(a, b):|def add(a, b, c=0):
python|constvalue|move|LIMIT = 10|LIMIT = 11

arkts|whitespace|hold|  return helper(a) + b;|    return helper(a) + b;
arkts|privbody|hold|  return a;|  return a + 0;
arkts|pubbody|record|return helper(a) + b;|return b + helper(a);
arkts|newpublic|move|+|\nexport function added(n: number): number {\n  return n;\n}\n
arkts|signature|move|export function add(a: number, b: number): number {|export function add(a: number, b: number, c: number = 0): number {
arkts|constvalue|move|export const LIMIT: number = 10|export const LIMIT: number = 11
"

# The comment pattern is the same shape in every language and is generated
# from PATTERN_COMMENTS rather than written out ten times.
pattern_rows_for() {
  local want=$1
  local comment
  comment=$(printf '%s\n' "$PATTERN_COMMENTS" | awk -F'|' -v l="$want" '$1 == l { print $2 }')
  [ -n "$comment" ] && printf '%s|comment|hold|+|\\n%s\\n\n' "$want" "$comment"
  printf '%s\n' "$PATTERN_EDITS" | awk -F'|' -v l="$want" '$1 == l { print }'
}

pattern_languages() {
  printf '%s\n' "$PATTERN_FIXTURES" | awk -F'|' 'NF >= 3 { print $1 }'
}

pattern_path() {
  printf '%s\n' "$PATTERN_FIXTURES" |
    awk -F'|' -v l="$1" 'NF >= 3 && $1 == l { print "patterns/" $2 "/" $3 }'
}

# Apply one row's edit to a file, in place. Exits non-zero with a reason on
# stderr when the text it was told to find is not there exactly once, because
# a pattern that silently did nothing would be reported as `hold`.
pattern_apply() {
  local file=$1 before=$2 after=$3
  PAT_BEFORE=$before PAT_AFTER=$after "$PY" -I - "$file" <<'PY'
import os, sys
path = sys.argv[1]
before = os.environ['PAT_BEFORE'].replace('\\n', '\n').replace('\\t', '\t')
after = os.environ['PAT_AFTER'].replace('\\n', '\n').replace('\\t', '\t')
text = open(path, 'rb').read().decode('utf-8')
if before == '+':
    open(path, 'wb').write((text + after).encode('utf-8'))
    raise SystemExit(0)
n = text.count(before)
if n != 1:
    sys.stderr.write('appears %d times, needs exactly 1: %r\n' % (n, before))
    raise SystemExit(1)
open(path, 'wb').write(text.replace(before, after, 1).encode('utf-8'))
PY
}
