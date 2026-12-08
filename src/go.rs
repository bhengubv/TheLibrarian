//! A Go front end: source in, the register form out.
//!
//! The first of the three on the machine side. [`crate::x64`] encodes
//! [`crate::lowering::RegisterProgram`] and [`crate::linker`] links it; what
//! was missing was anything that produced such a program from Go.
//!
//! ## Go's `+` is not Java's, and that is the binder's whole job here
//!
//! In Java `"a" + 1` concatenates. In Go it does not compile: `+` wants two
//! operands of the same type and there is no implicit conversion. So
//! [`crate::java`]'s binder INSERTS a conversion where this one REFUSES, on
//! the same syntax, and that difference is the reason the two rows of the
//! gate are asking different questions rather than running the same parser
//! under two names.
//!
//! ## What `print` is lowered to, and the limit that states
//!
//! Go's own `print` is a runtime builtin that writes to standard error, and
//! `fmt.Println` needs the `fmt` package and the Go runtime behind it. An
//! object this tree hands to its own linker has neither: the Go runtime
//! expects a moduledata, goroutine stacks and an ABI that a C-linked object
//! does not provide - [`crate::goimage`] is what it takes to satisfy it, and
//! that is the OTHER Go path in this tree, which links Go's own objects.
//!
//! So `print` here is lowered to the C library's `printf`, with a format
//! built from the argument types. That is a real difference from the
//! language and it is stated rather than hidden: the program is Go, read by
//! this front end, and what it prints goes through libc. A row that quietly
//! called it Go's `print` would be claiming a runtime that is not there.
//!
//! ## What it accepts
//!
//! ```text
//! package main
//!
//! func main() {
//!     print(EXPR, EXPR, ...)
//! }
//! ```
//!
//! where EXPR is a string literal, or integers joined by `+` with
//! parentheses. Anything else is refused by name.

use crate::lowering::{Reg, RegOp, RegisterProgram};
use crate::tokens::{describe, Token};

/// The punctuation a Go program in this subset uses.
///
/// `=` arrived as half of `==` and is now both: a single `=` after the name of
/// a `var` is an assignment, and two are the comparison. Nothing else in this
/// subset reads a bare `=`.
///
/// `:` IS HERE FOR `:=` AND NOTHING ELSE. It is the character G-03 of the gap
/// register named: Go's short variable declaration is on nearly every line of
/// real Go, and a lexer that stopped on the colon stopped on the first line of
/// most files. The language's other colons - a label, a map literal, a slice
/// bound, a struct tag - have no production here, so a bare `:` reaches the
/// parser and is refused there rather than read as half of something.
/// `[` AND `]` ARRIVED WITH THE SLICE. Go writes `[]int{3, 4}` - the
/// brackets are part of the TYPE and the braces hold the elements, which is
/// the one literal among the seven where those are two different pairs. G-11
/// of the register stopped on the opening bracket.
/// EVERY CHARACTER THE LANGUAGE HAS, added 2026-12-06, and the reason the set
/// grew from the handful above. The gap register's rows G-01 to G-07 ask that
/// each front end READ A REAL FILE out of somebody else's tree, and a real
/// file uses the whole punctuation of its language on its first few lines: a
/// generic's angle brackets, a ternary's `?`, a bitwise `^`, a `;` nobody
/// needed in a four-line test. Each of those stopped a file dead at the
/// lexer, which is the least informative place to stop.
///
/// THIS IS NOT THE GENEROSITY THE MODULE HEADER WARNS ABOUT. Every character
/// here is this language's own - the set is still per-language, and a `#` is
/// still Rust's and not Java's. What a PARSER does with a character it has no
/// production for is refuse it by name, which is a message naming the
/// construct instead of a message naming a byte.
pub const PUNCT: &str = "{}()[]+-*/%&|^<>=!:;,.~";

/// THE ESCAPES Go HAS, and no others.
///
/// The set in the Go specification's section on rune and string literals,
/// minus the octal form - `\101` is three digits after the backslash and the
/// others here are a letter, so it needs its own reader and no real file has
/// wanted one yet. NO LINE CONTINUATION: a backslash before a line break is
/// not an escape in Go, and `gofmt` refuses one.
///
/// `'` OPENS A RUNE, which is the character G-03 of the register stopped on.
/// `shell.go` writes `'\'` on its third line.
pub const ESCAPES: &str = "abfnrtv\\\"'xuU0";

/// Turn Go source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    crate::tokens::lex_dialect(
        src,
        &crate::tokens::Dialect {
            punct: PUNCT,
            escapes: ESCAPES,
            quotes: crate::tokens::Quotes::Char,
            comments: crate::tokens::Comments::Slashes,
            layout: crate::tokens::Layout::Braces,
        },
    )
    .map(|(t, _)| t)
}

/// What an expression evaluates to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
    /// A `float64`.
    ///
    /// GO IS THE STRICTEST OF THE TEN ABOUT THIS. `3 + 3.5` compiles there -
    /// an UNTYPED CONSTANT takes the type it is used with - but `n + 3.5` for
    /// an `n` of type `int` does not, and neither does `var d float64 = 7`
    /// where the 7 came from a variable. This subset reads the second rule
    /// and not the first: a literal keeps the type it was written with, so a
    /// mixed operation is a refusal here where real Go would fold the
    /// constant. Said rather than hidden, since the difference shows only on
    /// a program that mixes a literal with a variable.
    Float,
}

struct Reader<'a> {
    t: &'a [Token],
    at: usize,
    ops: Vec<RegOp>,
    /// The next free virtual register. The register form names its operands,
    /// so the front end has to allocate - which the stack form did not.
    next: Reg,
    /// Which register holds each `var`, and what it holds.
    vars: std::collections::BTreeMap<String, (Reg, Ty)>,
    /// The program, which statements append to.
    out: Vec<RegOp>,
    /// The next unused label number.
    labels: u32,
    /// Whether the program imported `fmt`, which a Go file that reads has to.
    imported_fmt: bool,
    /// How many statements printed something.
    statements: usize,
    /// Where this function's format string goes. v0 in `main`, and above the
    /// parameters inside a function - see [`crate::rustfe`], which has the
    /// same field for the same collision.
    fmt: Reg,
    /// Every function this file declares, with its parameter types and what
    /// it hands back.
    ///
    /// COLLECTED BEFORE ANY BODY IS READ. Go has no forward declaration and
    /// no order rule at package scope - `main` above the function it calls is
    /// the ordinary arrangement - so a one-pass reader would be inventing a
    /// rule the language has not got.
    funcs: std::collections::BTreeMap<String, (Vec<Ty>, Ty)>,
    /// HOW LONG EACH SLICE IS, by the name bound to it.
    ///
    /// A GO SLICE GROWS AND THIS ONE DOES NOT, which is the narrowing G-11
    /// leaves in place: `append`, `len`, a re-slice and a variable index are
    /// all refused by name. The length is kept here so a constant index can
    /// be checked - Go's compiler checks a constant index against a known
    /// length too, and says `invalid argument: index 2 out of bounds`.
    arrays: std::collections::BTreeMap<String, usize>,
}

/// The type a Go type name means here, or nothing for one outside the set.
///
/// THREE NAMES AND EVERY OTHER REFUSED BY NAME. `int32`, `int64`, `uint`,
/// `float32`, `rune` and `byte` are real types with real widths, and this
/// form has three kinds; reading `uint` as `int` would compile a program
/// whose arithmetic wraps differently from the one on the page.
fn type_named(w: &str) -> Option<Ty> {
    match w {
        "int" => Some(Ty::Int),
        "float64" => Some(Ty::Float),
        "string" => Some(Ty::Str),
        _ => None,
    }
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<&Token> {
        self.t.get(self.at)
    }

    fn word(&mut self, want: &str) -> Result<(), String> {
        match self.peek() {
            Some(Token::Word(w)) if w == want => {
                self.at += 1;
                Ok(())
            }
            other => Err(format!("expected `{want}`, found {}", describe(other))),
        }
    }

    fn punct(&mut self, want: char) -> Result<(), String> {
        match self.peek() {
            Some(Token::Punct(c)) if *c == want => {
                self.at += 1;
                Ok(())
            }
            other => Err(format!("expected `{want}`, found {}", describe(other))),
        }
    }

    fn fresh(&mut self) -> Result<Reg, String> {
        let r = self.next;
        self.next = self
            .next
            .checked_add(1)
            .ok_or("more than 256 virtual registers, which this allocates one at a time")?;
        Ok(r)
    }

    /// A primary, leaving its value in a fresh register.
    /// The constant inside `xs[...]`, checked against the length.
    fn index(&mut self, name: &str) -> Result<usize, String> {
        let at = match self.peek().cloned() {
            Some(Token::Int(v)) if v >= 0 => {
                self.at += 1;
                v as usize
            }
            other => {
                return Err(format!(
                    "`{name}[` wants a number this compiler can read now, and found {}. \
Go panics on an out-of-range index at run time; this form has no panic to \
reach, so the index has to be one that can be checked here",
                    describe(other.as_ref())
                ))
            }
        };
        let len = *self.arrays.get(name).ok_or_else(|| {
            format!("`{name}` is indexed and is not a slice this program bound")
        })?;
        if at >= len {
            return Err(format!(
                "`{name}[{at}]` and `{name}` holds {len}. Go refuses this one \
at compile time too, for a literal whose length it knows"
            ));
        }
        Ok(at)
    }

    /// `[]int{3, 4}` - the elements into a run of registers, then their
    /// address. The `[]` and the type name are already read when this starts.
    ///
    /// THE RUN IS RESERVED BEFORE THE ELEMENTS ARE READ, for the reason
    /// [`crate::rustfe`] gives: an element whose expression needs registers
    /// of its own gets them above the array rather than inside it.
    fn slice_literal(&mut self, name: &str) -> Result<(Reg, usize), String> {
        self.punct('{')?;
        let len = {
            let mut i = self.at;
            let mut depth = 0usize;
            let mut n = 1usize;
            let mut empty = true;
            loop {
                match self.t.get(i) {
                    Some(Token::Punct('{')) => depth += 1,
                    Some(Token::Punct('}')) if depth == 0 => break,
                    Some(Token::Punct('}')) => depth -= 1,
                    Some(Token::Punct(',')) if depth == 0 => n += 1,
                    None => return Err(format!("`{name}`'s literal has no closing `}}`")),
                    _ => {}
                }
                empty = false;
                i += 1;
            }
            if empty {
                return Err(format!(
                    "`{name} := []int{{}}`. Go takes an empty literal and this \
form has no length to give it, and nothing that would grow one"
                ));
            }
            n
        };
        let base = self.next;
        for _ in 0..len {
            self.fresh()?;
        }
        for k in 0..len {
            if k > 0 {
                self.punct(',')?;
            }
            let (src, ty) = self.expr()?;
            if ty != Ty::Int {
                return Err(format!(
                    "`{name}`'s literal holds {}, and the type says `int`",
                    name_of(ty)
                ));
            }
            self.ops.push(RegOp::Move {
                dst: base + k as Reg,
                src,
            });
        }
        self.punct('}')?;
        let dst = self.fresh()?;
        self.ops.push(RegOp::Array { dst, base, len });
        Ok((dst, len))
    }

    fn primary(&mut self) -> Result<(Reg, Ty), String> {
        match self.peek().cloned() {
            // A CALL ON A FUNCTION THIS FILE DECLARES. Positional, unlike
            // Swift's: Go writes no argument labels.
            Some(Token::Word(w)) if self.funcs.contains_key(&w) => {
                self.at += 1;
                let (want, ret) = self.funcs[&w].clone();
                self.punct('(')?;
                let mut args = Vec::new();
                while !matches!(self.peek(), Some(Token::Punct(')'))) {
                    if !args.is_empty() {
                        self.punct(',')?;
                    }
                    let (r, ty) = self.expr()?;
                    let at = args.len();
                    match want.get(at) {
                        Some(k) if *k == ty => {}
                        Some(k) => {
                            return Err(format!(
                                "`{w}`'s argument {} is {} and the declaration \
says {}",
                                at + 1,
                                name_of(ty),
                                name_of(*k)
                            ))
                        }
                        None => {
                            return Err(format!(
                                "`{w}` takes {} argument(s) and is given more",
                                want.len()
                            ))
                        }
                    }
                    args.push(r);
                }
                self.punct(')')?;
                if args.len() != want.len() {
                    return Err(format!(
                        "`{w}` takes {} argument(s) and is given {}",
                        want.len(),
                        args.len()
                    ));
                }
                let dst = self.fresh()?;
                self.ops.push(RegOp::CallHere {
                    dst,
                    name: w,
                    args,
                });
                return Ok((dst, ret));
            }
            // `xs[0]`, BEFORE THE PLAIN BINDING ARM: a slice's name is in
            // `vars` as well, holding the register with its ADDRESS, and
            // reading it as a plain binding would hand an address to the
            // arithmetic.
            Some(Token::Word(w))
                if self.arrays.contains_key(&w)
                    && matches!(self.t.get(self.at + 1), Some(Token::Punct('['))) =>
            {
                self.at += 2;
                let at = self.index(&w)?;
                self.punct(']')?;
                let base = self.vars[&w].0;
                let dst = self.fresh()?;
                self.ops.push(RegOp::Index { dst, base, at });
                return Ok((dst, Ty::Int));
            }
            // A SLICE WITH NOTHING AFTER IT. Go prints one with `%v` and asks
            // for `len`; this form has no operation over a whole slice, so it
            // says so here rather than handing an address to something that
            // wants a number.
            Some(Token::Word(w)) if self.arrays.contains_key(&w) => {
                return Err(format!(
                    "`{w}` is a slice and this subset has nothing that takes a whole one - \
no `len`, no `append`, no `%v`. Index it: `{w}[0]`"
                ))
            }
            Some(Token::Word(w)) if self.vars.contains_key(&w) => {
                self.at += 1;
                let (reg, ty) = self.vars[&w];
                return Ok((reg, ty));
            }
            Some(Token::Int(value)) => {
                self.at += 1;
                let dst = self.fresh()?;
                self.ops.push(RegOp::Int { dst, value });
                Ok((dst, Ty::Int))
            }
            Some(Token::Float(value)) => {
                self.at += 1;
                let dst = self.fresh()?;
                self.ops.push(RegOp::Float { dst, value });
                Ok((dst, Ty::Float))
            }
            // `int(EXPR)` AND `float64(EXPR)`, WHICH GO CALLS A CONVERSION
            // AND NOT A CAST, and which it REQUIRES: there is no `(int) d`
            // syntax and no implicit widening anywhere in the language, so
            // these two spellings are the only way a number changes type in
            // a Go program. The type name in the call position is what tells
            // them from an ordinary call, which this subset has none of.
            Some(Token::Word(w)) if (w == "int" || w == "float64")
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('('))) =>
            {
                let to = if w == "int" { Ty::Int } else { Ty::Float };
                self.at += 2;
                let (src, from) = self.expr()?;
                self.punct(')')?;
                let dst = self.fresh()?;
                match (from, to) {
                    // A CONVERSION TO THE TYPE IT ALREADY HAS IS LEGAL GO and
                    // emits a copy rather than nothing, for the reason
                    // `RegOp::Move` exists: the result has to be storage the
                    // caller can keep.
                    (Ty::Int, Ty::Int) | (Ty::Float, Ty::Float) => {
                        self.ops.push(RegOp::Move { dst, src })
                    }
                    (Ty::Float, Ty::Int) => self.ops.push(RegOp::FloatToInt { dst, src }),
                    (Ty::Int, Ty::Float) => self.ops.push(RegOp::IntToFloat { dst, src }),
                    (Ty::Str, _) => {
                        return Err(format!(
                            "`{w}(` round a string. Go converts a string to a number through \
`strconv.Atoi`, which returns two values and needs a package this subset does not import - \
`{w}(s)` on a string is not that conversion and does not compile in Go either"
                        ))
                    }
                    (_, Ty::Str) => unreachable!("`to` is int or float64"),
                }
                Ok((dst, to))
            }
            Some(Token::Str(text)) => {
                self.at += 1;
                let dst = self.fresh()?;
                self.ops.push(RegOp::Str { dst, text });
                Ok((dst, Ty::Str))
            }
            Some(Token::Punct('(')) => {
                self.at += 1;
                let v = self.expr()?;
                self.punct(')')?;
                Ok(v)
            }
            other => Err(format!(
                "expected a literal or `(`, found {}",
                describe(other.as_ref())
            )),
        }
    }

    /// `*` and `/`, which bind tighter than `+` and `-`.
    ///
    /// TWO FUNCTIONS AND NOT ONE LOOP, because that is what precedence IS. A
    /// single loop over all four reads `7 + 5 * 2` as `(7 + 5) * 2` and gets
    /// 24 where Go gets 17 - and both numbers look like answers.
    /// `*`, `/`, `<<` and `&` - AND GO IS THE REASON THOSE LAST TWO ARE
    /// HERE RATHER THAN ON RUNGS OF THEIR OWN.
    ///
    /// Go has five binary precedence levels where C and Java have ten, and it
    /// put the bit operators in with the arithmetic they resemble: `<<`, `>>`
    /// and `&` bind like `*`, and `|` and `^` bind like `+`. So
    /// `3 | 4 + 1` is `(3 | 4) + 1` in Go - the two are the same level, read
    /// left to right - and `3 | (4 + 1)` in Java, where `|` is looser than
    /// everything. 8 and 7, two answers that both look like answers, from one
    /// line of characters. That is why this front end's ladder is shaped
    /// differently from [`crate::java`]'s rather than copied from it.
    fn term(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.primary()?;
        loop {
            // `<<` IS TWO TOKENS AND `&&` IS TOO, so each of these looks at
            // the character after the operator before it takes it: a lone `<`
            // is the comparison two rungs up, and `&&` is the top of the
            // ladder.
            let which = match self.peek() {
                Some(Token::Punct('*')) => '*',
                Some(Token::Punct('/')) => '/',
                Some(Token::Punct('<'))
                    if matches!(self.t.get(self.at + 1), Some(Token::Punct('<'))) =>
                {
                    '<'
                }
                Some(Token::Punct('&'))
                    if !matches!(self.t.get(self.at + 1), Some(Token::Punct('&'))) =>
                {
                    '&'
                }
                _ => break,
            };
            self.at += if which == '<' { 2 } else { 1 };
            let (b, tb) = self.primary()?;
            if ta == Ty::Float && tb == Ty::Float {
                let dst = self.fresh()?;
                self.ops.push(match which {
                    '*' => RegOp::MulF { dst, a, b },
                    '/' => RegOp::DivF { dst, a, b },
                    // `<<` AND `&` ON TWO float64s ARE NOT OPERATORS GO HAS.
                    // Its shifts and masks are on the integer types only, so
                    // this is a refusal and not a bit pattern.
                    _ => {
                        return Err(
                            "a shift or a mask on two `float64`s, which Go has no operator \
for - the bitwise operators are on the integer types"
                                .into(),
                        )
                    }
                });
                a = dst;
                ta = Ty::Float;
                continue;
            }
            self.ints(ta, tb)?;
            let dst = self.fresh()?;
            self.ops.push(match which {
                '*' => RegOp::Mul { dst, a, b },
                '/' => RegOp::Div { dst, a, b },
                '<' => RegOp::Shl { dst, a, b },
                _ => RegOp::And { dst, a, b },
            });
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// The one type rule these four operators share, in one place so that
    /// four operators cannot grow three different messages about it.
    fn ints(&self, ta: Ty, tb: Ty) -> Result<(), String> {
        // GO DOES NOT CONVERT. `"a" + 1` is a compile error in Go and a
        // concatenation in Java, on the same characters - which is the one
        // place this subset can show the two languages apart.
        if ta != tb {
            return Err(format!(
                "an operator is given a {} and a {}. Go has no implicit \
conversion between them, so this does not compile - Java would join them, \
which is the difference between the two front ends rather than a limit of \
this one",
                name_of(ta),
                name_of(tb)
            ));
        }
        if ta == Ty::Str {
            return Err("arithmetic on two strings needs a call into the C \
library, which this subset does not make. Integers only"
                .into());
        }
        Ok(())
    }

    /// `+`, `-` and `|`, which are one precedence level in Go.
    ///
    /// SEE THE NOTE ON [`Reader::term`] for why `|` is here and not above
    /// the comparisons where every other language in this tree puts it.
    fn additive(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.term()?;
        loop {
            let which = match self.peek() {
                Some(Token::Punct('+')) => '+',
                Some(Token::Punct('-')) => '-',
                Some(Token::Punct('|')) => {
                    if matches!(self.t.get(self.at + 1), Some(Token::Punct('|'))) {
                        return Err("`||` is not read here. `&&` is, and so is \
the bitwise `|` - the short-circuiting or is named rather than mis-parsed as \
two bitwise ones"
                            .into());
                    }
                    '|'
                }
                _ => break,
            };
            self.at += 1;
            let (b, tb) = self.term()?;
            if ta == Ty::Float && tb == Ty::Float {
                let dst = self.fresh()?;
                self.ops.push(match which {
                    '+' => RegOp::AddF { dst, a, b },
                    '-' => RegOp::SubF { dst, a, b },
                    _ => {
                        return Err(
                            "`|` on two `float64`s, which Go has no operator for either".into()
                        )
                    }
                });
                a = dst;
                ta = Ty::Float;
                continue;
            }
            self.ints(ta, tb)?;
            let dst = self.fresh()?;
            self.ops.push(match which {
                '+' => RegOp::Add { dst, a, b },
                '-' => RegOp::Sub { dst, a, b },
                _ => RegOp::Or { dst, a, b },
            });
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// `==` or `<`, and at most one of them.
    ///
    /// GO REFUSES A CHAIN ITSELF - `a < b < c` is `bool < int`, which the
    /// compiler rejects - so a second comparison is named here rather than
    /// read left to right.
    fn comparison(&mut self) -> Result<(Reg, Ty), String> {
        let (a, ta) = self.additive()?;
        // `!=` IS `!` AND ONE `=`, against two for `==`, which is the only
        // thing about it that needs care in this reader.
        let negated = matches!(self.peek(), Some(Token::Punct('!')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')));
        let equals = match self.peek() {
            Some(Token::Punct('=')) => true,
            Some(Token::Punct('!')) if negated => true,
            Some(Token::Punct('<')) => false,
            _ => return Ok((a, ta)),
        };
        if negated {
            self.at += 1;
        }
        self.at += 1;
        if equals && !negated {
            self.punct('=').map_err(|e| {
                format!("a single `=` is an assignment in Go and not a \
comparison, and {e}")
            })?;
        }
        let (b, tb) = self.additive()?;
        if !equals {
            self.ints(ta, tb)?;
            let dst = self.fresh()?;
            self.ops.push(RegOp::Lt { dst, a, b });
            if matches!(self.peek(), Some(Token::Punct('<'))) {
                return Err("two `<` in a row round three operands. The first \
leaves a bool and Go has no `<` between a bool and an int, so this is refused \
rather than read left to right"
                    .into());
            }
            return Ok((dst, Ty::Int));
        }
        // TWO OPERATIONS FOR ONE OPERATOR, because the processor has two:
        // comparing numbers is `cmpq` and comparing text is a call to
        // `strcmp`.
        if ta == Ty::Int && tb == Ty::Int {
            let dst = self.fresh()?;
            self.ops.push(RegOp::EqInt { dst, a, b });
            return self.negate(dst, negated);
        }
        if ta != Ty::Str || tb != Ty::Str {
            return Err(format!(
                "`==` is given a {} and a {}. This subset compares text and \
nothing else",
                name_of(ta),
                name_of(tb)
            ));
        }
        let dst = self.fresh()?;
        self.ops.push(RegOp::EqStr { dst, a, b });
        self.negate(dst, negated)
    }

    /// Turn the comparison in `dst` into its opposite, for `!=`.
    ///
    /// THE EQUALITY FOLLOWED BY A TEST AGAINST ZERO, and the register form
    /// grew no operation for it. The comparison leaves 1 or 0, and `x == 0`
    /// over that is exactly `!x` - exact rather than close, because there are
    /// no other values for it to get wrong. The alternative was a `Ne` in
    /// both shapes plus four more opcode numbers to confirm against four
    /// machines; instructions that are already encoded and already run cost
    /// less and can be checked on the page.
    ///
    /// THREE INSTRUCTIONS HERE AND TWO ON THE STACK SIDE, because the zero
    /// needs a register to live in - which is the same difference between the
    /// two shapes that every other operation shows.
    fn negate(&mut self, dst: Reg, yes: bool) -> Result<(Reg, Ty), String> {
        if !yes {
            return Ok((dst, Ty::Int));
        }
        let zero = self.fresh()?;
        self.ops.push(RegOp::Int { dst: zero, value: 0 });
        let flipped = self.fresh()?;
        self.ops.push(RegOp::EqInt { dst: flipped, a: dst, b: zero });
        Ok((flipped, Ty::Int))
    }

    /// `&&`, the top of the ladder - AND ON THIS SIDE IT IS JUMPS.
    ///
    /// THE REGISTER FORM CARRIES NO SHORT-CIRCUIT OPERATION, deliberately:
    /// that shape's control flow is labels and jumps, so a front end writing
    /// one writes them. The stack form has [`crate::lowering::Op::AndAlso`]
    /// because its control flow is structured. Same operator, two shapes, and
    /// this is where the difference is paid for.
    ///
    /// THE DESTINATION IS WRITTEN BEFORE THE FIRST JUMP, which is the one
    /// thing that has to be right. [`RegisterProgram::check`] refuses a
    /// register written only on a path a jump can skip - and the
    /// short-circuiting path skips everything after the test - so the zero
    /// goes down first and the one overwrites it when both operands held.
    /// Writing it the other way round produces a program that passes every
    /// test whose left operand is true.
    ///
    /// AND THE RIGHT OPERAND'S OPERATIONS GO AFTER THE JUMP, which is the
    /// whole point of the operator: `n != 0 && 7 / n == 1` divides only when
    /// the divisor is not zero, and on this side a wrong order is not a wrong
    /// answer but a processor fault.
    fn expr(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.comparison()?;
        while matches!(self.peek(), Some(Token::Punct('&')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('&')))
        {
            self.at += 2;
            if ta != Ty::Int {
                return Err(format!(
                    "the left side of `&&` is a {}. Go has no conversion to \
a bool, so this does not compile there either",
                    name_of(ta)
                ));
            }
            let dst = self.fresh()?;
            let end = self.label();
            self.flush();
            self.out.push(RegOp::Int { dst, value: 0 });
            self.out.push(RegOp::JumpIfZero { cond: a, to: end });
            let (b, tb) = self.comparison()?;
            if tb != Ty::Int {
                return Err(format!(
                    "the right side of `&&` is a {}, and the test wants a \
bool",
                    name_of(tb)
                ));
            }
            self.flush();
            self.out.push(RegOp::JumpIfZero { cond: b, to: end });
            self.out.push(RegOp::Int { dst, value: 1 });
            self.out.push(RegOp::Label(end));
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// Move the statement's expression operations into the program.
    fn flush(&mut self) {
        let taken = std::mem::take(&mut self.ops);
        self.out.extend(taken);
    }

    /// The next unused label number.
    fn label(&mut self) -> u32 {
        let n = self.labels;
        self.labels += 1;
        n
    }

    /// What an `if` or a `for` tests, left in a register.
    ///
    /// ANY EXPRESSION THAT LEAVES A BOOL, which is Go's rule and wider than
    /// what this read before G-22: one `==` and nothing else.
    ///
    /// `==` COMPARES TEXT IN GO, and that is worth saying beside this
    /// language in particular: Go refuses `+` between a string and a number,
    /// and yet `==` between two strings is the ordinary comparison. The
    /// strictness is about CONVERSION rather than about operators.
    fn condition(&mut self) -> Result<Reg, String> {
        self.ops.clear();
        let (a, ta) = self.expr()?;
        if ta != Ty::Int {
            return Err(format!(
                "a condition leaves a {} and the test wants a bool. Go has no \
conversion to one, so this does not compile there either",
                name_of(ta)
            ));
        }
        self.flush();
        Ok(a)
    }

    /// `{ ... }` - statements until the brace closes.
    fn block(&mut self) -> Result<(), String> {
        self.punct('{')?;
        while !matches!(self.peek(), Some(Token::Punct('}'))) {
            if self.peek().is_none() {
                return Err("the program ends inside a block".into());
            }
            self.statement()?;
        }
        self.punct('}')?;
        Ok(())
    }

    /// `if COND { ... } else if COND { ... } else { ... }`.
    ///
    /// NO PARENTHESES ROUND THE CONDITION, which Go does not merely allow
    /// but expects - `gofmt` takes them out.
    fn if_statement(&mut self) -> Result<(), String> {
        self.word("if")?;
        let cond = self.condition()?;
        let other = self.label();
        let end = self.label();
        self.out.push(RegOp::JumpIfZero { cond, to: other });
        self.block()?;
        self.out.push(RegOp::Jump { to: end });
        self.out.push(RegOp::Label(other));
        if matches!(self.peek(), Some(Token::Word(w)) if w == "else") {
            self.at += 1;
            if matches!(self.peek(), Some(Token::Word(w)) if w == "if") {
                self.if_statement()?;
            } else {
                self.block()?;
            }
        }
        self.out.push(RegOp::Label(end));
        Ok(())
    }

    /// `for COND { ... }`.
    ///
    /// GO HAS NO `while`, AND THAT IS NOT A GAP IN THIS SUBSET. `for` with
    /// one condition and no semicolons IS the while loop in the language -
    /// `gofmt` writes it exactly this way - so a front end that read `while`
    /// here would be reading a language Go is not, and one that read `for` as
    /// three clauses would refuse the spelling Go programs actually use.
    ///
    /// THE CONDITION IS EMITTED AFTER THE LABEL, which is the whole of what
    /// makes this a loop rather than a branch: `condition` writes its
    /// operations into the program where it is called, so calling it below
    /// the label puts the comparison inside the round and it reads the
    /// variable again every time. Called above the label it would compile to
    /// a test of the value the variable had before the loop, which never
    /// changes - and every such program spins.
    fn for_statement(&mut self) -> Result<(), String> {
        self.word("for")?;
        let top = self.label();
        let end = self.label();
        self.out.push(RegOp::Label(top));
        let cond = self.condition()?;
        self.out.push(RegOp::JumpIfZero { cond, to: end });
        self.block()?;
        self.out.push(RegOp::Jump { to: top });
        self.out.push(RegOp::Label(end));
        Ok(())
    }

    /// One statement: a `var`, a `:=`, a `fmt.Scan`, an `if`, a `for`, an
    /// assignment or a `print`.
    /// The body of a function that hands a value back.
    ///
    /// `return EXPR` IS REQUIRED AND GO REQUIRES IT TOO: a function with a
    /// result whose body can reach the closing brace is `missing return`
    /// there, which is one of the few things that language is stricter about
    /// than its neighbours. So the rule here is the language's and not a
    /// narrowing - there is no tail expression to read, because Go has none.
    fn func_body(&mut self, ret: Ty) -> Result<(), String> {
        self.punct('{')?;
        loop {
            match self.peek() {
                None => return Err("the program ends inside a function".into()),
                Some(Token::Punct('}')) => {
                    return Err("a function with a result ends without one. Go \
refuses that too - `missing return`"
                        .into())
                }
                Some(Token::Word(w)) if w == "return" => {
                    self.at += 1;
                    self.ops.clear();
                    let (src, ty) = self.expr()?;
                    if ty != ret {
                        return Err(format!(
                            "this function hands back {} and declares {}",
                            name_of(ty),
                            name_of(ret)
                        ));
                    }
                    if matches!(self.peek(), Some(Token::Punct(';'))) {
                        self.at += 1;
                    }
                    self.flush();
                    self.out.push(RegOp::ReturnValue { src });
                    self.punct('}')?;
                    return Ok(());
                }
                _ => self.statement()?,
            }
        }
    }

    fn statement(&mut self) -> Result<(), String> {
        if matches!(self.peek(), Some(Token::Word(w)) if w == "if") {
            return self.if_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "for") {
            return self.for_statement();
        }
        // `var NAME int` or `var NAME string`, which is where a Go variable
        // comes from. No initialiser: GO'S ZERO VALUE is 0 for a number and
        // the empty string for a string, and that is what the register holds
        // until something writes it - which is why both are emitted rather
        // than left as whatever the frame had.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "var") {
            self.at += 1;
            let name = self.named("`var`")?;
            let ty = match self.peek().cloned() {
                Some(Token::Word(t)) if t == "int" => Ty::Int,
                Some(Token::Word(t)) if t == "string" => Ty::Str,
                Some(Token::Word(t)) if t == "float64" => Ty::Float,
                other => {
                    return Err(format!(
                        "`var {name}` wants `int`, `string` or `float64`, found {}. \
Those are the three types this subset has",
                        describe(other.as_ref())
                    ))
                }
            };
            self.at += 1;
            let dst = self.fresh()?;
            self.out.push(match ty {
                Ty::Int => RegOp::Int { dst, value: 0 },
                Ty::Str => RegOp::Str {
                    dst,
                    text: String::new(),
                },
                // GO'S ZERO VALUE FOR A float64 IS 0.0 and not whatever the
                // frame held, the same guarantee it gives the other two.
                Ty::Float => RegOp::Float { dst, value: 0.0 },
            });
            self.vars.insert(name, (dst, ty));
            if matches!(self.peek(), Some(Token::Punct(';'))) {
                self.at += 1;
            }
            return Ok(());
        }
        // `fmt.Scan(&NAME)`. The `&` is not decoration: `fmt.Scan` writes
        // through a pointer, and Go requires the address exactly as C's
        // `scanf` does - which is what this lowers to.
        //
        // WHAT IT READS FOLLOWS THE VARIABLE'S TYPE, which is what
        // `fmt.Scan` itself does: it looks at what it was handed.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "fmt") {
            if !self.imported_fmt {
                return Err("`fmt` is used and not imported. Go refuses that \
and so does this"
                    .into());
            }
            self.at += 1;
            self.punct('.')?;
            // `fmt.Println(...)`, WHICH IS HOW GO ACTUALLY PRINTS. The
            // builtin `print` this front end started with is a runtime
            // function that writes to standard ERROR and is not what any Go
            // program uses; `Println` is, and the two differ in what they put
            // between their operands - see `print_statement`.
            if matches!(self.peek(), Some(Token::Word(w)) if w == "Println") {
                self.at += 1;
                return self.print_statement(true);
            }
            self.word("Scan")?;
            self.punct('(')?;
            self.punct('&')?;
            let name = self.named("`fmt.Scan`")?;
            self.punct(')')?;
            if matches!(self.peek(), Some(Token::Punct(';'))) {
                self.at += 1;
            }
            let (dst, ty) = *self.vars.get(&name).ok_or_else(|| {
                format!("`fmt.Scan(&{name})` names something no `var` declared")
            })?;
            self.out.push(match ty {
                Ty::Int => RegOp::ReadInt { dst },
                Ty::Str => RegOp::ReadStr { dst },
                // READING A float64 IS `%lf` TO `scanf`, which the register
                // form has no operation for: `ReadInt` and `ReadStr` are the
                // two it carries, and a third would have to reach the
                // encoders as well as this front end. Named rather than read
                // as an integer, which would store 7 where the program asked
                // for 7.5 and print a plausible wrong answer.
                Ty::Float => {
                    return Err(format!(
                        "`fmt.Scan(&{name})` reads into a `float64`, and the register form \
carries a read for an integer and a read for a word and not one for a double"
                    ))
                }
            });
            return Ok(());
        }
        // `NAME := EXPR` - A SHORT VARIABLE DECLARATION, which is how a Go
        // local is actually written: `var n int` is the spelling a program uses
        // when it wants the zero value and the type stated, and `:=` is the one
        // on nearly every other line. G-03 of the register is this character.
        //
        // IT DECLARES AND WRITES IN ONE STATEMENT, and the type comes from the
        // expression - Go infers it the same way. A REGISTER OF THE VARIABLE'S
        // OWN is still allocated and written from the expression's, for the
        // reason `RegOp::Move` exists at all: the variable has to have storage
        // an assignment can write later, and a name pointed at the expression's
        // own register has none.
        //
        // REDECLARATION IS REFUSED BY NAME, because Go refuses it by name:
        // `no new variables on left side of :=`. Reading a second `:=` as an
        // assignment would accept a program `go build` rejects.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if matches!(self.t.get(self.at + 1), Some(Token::Punct(':')))
                && matches!(self.t.get(self.at + 2), Some(Token::Punct('=')))
            {
                if self.vars.contains_key(&w) {
                    return Err(format!(
                        "`{w} :=` declares `{w}` a second time. Go refuses \
that by name - `no new variables on left side of :=` - and `{w} = ...` is the \
assignment that writes it"
                    ));
                }
                self.at += 3;
                self.ops.clear();
                // `xs := []int{3, 4}`, WHICH BINDS A LENGTH AS WELL AS A
                // REGISTER. The `[]` is read here because the type name
                // after it is part of the literal and not an expression.
                if matches!(self.peek(), Some(Token::Punct('['))) {
                    self.at += 1;
                    // `[]int{...}` IS A SLICE AND `[2]int{...}` IS AN ARRAY,
                    // AND GO MEANS TWO DIFFERENT THINGS BY THEM: the first is
                    // a header over storage somewhere else and grows, the
                    // second is the storage, a value, copied when it is
                    // assigned. BOTH ARE READ HERE, because both are written
                    // in real Go - and the difference between them is not one
                    // this form can express: it has the fixed run either way,
                    // so the slice is the NARROWER of the two readings and
                    // that is what the row records.
                    let declared = match self.peek().cloned() {
                        Some(Token::Punct(']')) => None,
                        Some(Token::Int(n)) if n > 0 => {
                            self.at += 1;
                            Some(n as usize)
                        }
                        other => {
                            return Err(format!(
                                "`{w} := [` wants `]` for a slice or a length for an array, \
and found {}. `[...]int{{3, 4}}` counts the elements itself and is a third spelling this \
form has not got",
                                describe(other.as_ref())
                            ))
                        }
                    };
                    self.punct(']')?;
                    match self.peek().cloned() {
                        Some(Token::Word(ty)) if ty == "int" => self.at += 1,
                        other => {
                            return Err(format!(
                                "`{w} := []` wants `int` here, and found {}. This form has \
an array of numbers and no other",
                                describe(other.as_ref())
                            ))
                        }
                    }
                    let (dst, len) = self.slice_literal(&w)?;
                    // THE DECLARED LENGTH IS CHECKED AGAINST THE ELEMENTS,
                    // because Go checks it: `[2]int{3, 4, 5}` is
                    // `index 2 out of bounds` there. FEWER THAN DECLARED is
                    // legal Go - the rest are zeroes - and this form has
                    // nothing that zeroes a slot, so a length that disagrees
                    // is refused by name rather than filled.
                    if let Some(n) = declared {
                        if n != len {
                            return Err(format!(
                                "`{w} := [{n}]int` and its literal holds {len}. Go takes the \
shorter one and zeroes the rest; this form writes every element from the literal and has \
nothing that zeroes a slot, so a length that disagrees is refused where it is written"
                            ));
                        }
                    }
                    self.flush();
                    self.vars.insert(w.clone(), (dst, Ty::Int));
                    self.arrays.insert(w, len);
                    if matches!(self.peek(), Some(Token::Punct(';'))) {
                        self.at += 1;
                    }
                    return Ok(());
                }
                let (src, ty) = self.expr()?;
                let dst = self.fresh()?;
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                self.vars.insert(w, (dst, ty));
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                }
                return Ok(());
            }
        }
        // `NAME = EXPR` - AN ASSIGNMENT, and the one statement in this subset
        // that writes storage rather than making it. The register the `var`
        // was given is written again; the name keeps it. See
        // [`crate::lowering::RegOp::Move`] for why that is not the same thing
        // as pointing the name at the expression's own register.
        //
        // `=` AND NOT `==`: a single `=` is an assignment in Go and the
        // comparison is two characters, so the token after it decides which
        // of the two this is before anything is consumed.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if self.vars.contains_key(&w)
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')))
                && !matches!(self.t.get(self.at + 2), Some(Token::Punct('=')))
            {
                self.at += 2;
                let (dst, want) = self.vars[&w];
                self.ops.clear();
                let (src, ty) = self.expr()?;
                // THE SAME RULE AS EVERY OPERATOR HERE, for the same reason:
                // Go converts nothing, so a number into a string variable is
                // a compile error there and here.
                if ty != want {
                    return Err(format!(
                        "`{w}` holds a {} and is assigned a {}. Go has no \
implicit conversion between them",
                        name_of(want),
                        name_of(ty)
                    ));
                }
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                }
                return Ok(());
            }
        }
        self.word("print")?;
        self.print_statement(false)
    }

    /// The operands of a `print` or a `fmt.Println`, from the `(` onwards.
    ///
    /// `spaced` IS THE WHOLE DIFFERENCE BETWEEN THE TWO, and it is a real one
    /// rather than a detail: `fmt.Println("librarian", 7)` prints
    /// `librarian 7` and `print("librarian", 7)` prints `librarian7`, because
    /// the builtin puts a space between two operands only when NEITHER is a
    /// string and `Println` puts one between every pair. A front end that
    /// read one as the other would compile a program whose output differs by
    /// a character from the one on the page.
    fn print_statement(&mut self, spaced: bool) -> Result<(), String> {
        self.punct('(')?;
        self.ops.clear();
        let mut format = String::new();
        let mut args: Vec<Reg> = Vec::new();
        loop {
            if spaced && !args.is_empty() {
                format.push(' ');
            }
            let (reg, ty) = self.expr()?;
            // THE FORMAT IS BUILT FROM THE TYPES, which is what a `print`
            // with no format has to do - Go's own builtin does the same
            // thing inside the runtime.
            format.push_str(match ty {
                Ty::Int => "%d",
                Ty::Str => "%s",
                Ty::Float => {
                    return Err("printing a double through `printf` would \
print the wrong digits. Rust, Swift and Go all format a double by SHORTEST \
ROUND TRIP - the fewest digits that read back as the same bits, which is why \
`0.1 + 0.2` prints `0.30000000000000004` and 7.0 prints `7` - and printf has \
no conversion that does it: `%g` rounds to six significant digits and \
`%.17g` pads 7.0 out to `7.0000000000000000`. The three runtime front ends \
get it right because the JVM, CPython and Ark each carry that algorithm; a \
native binary would need it compiled in. `RegOp::Call` also passes every \
argument in a general-purpose register and zeroes `%al`, so the SSE half of \
the System V convention is unwritten too - but the format is the harder half \
and the reason this is named rather than approximated. Convert first; the \
conversion is written and runs"
                        .into())
                }
            });
            args.push(reg);
            if matches!(self.peek(), Some(Token::Punct(','))) {
                self.at += 1;
                continue;
            }
            break;
        }
        self.punct(')')?;
        if matches!(self.peek(), Some(Token::Punct(';'))) {
            self.at += 1;
        }
        format.push('\n');
        self.out.push(RegOp::Str {
            dst: self.fmt,
            text: format,
        });
        self.flush();
        let mut call_args = vec![self.fmt];
        call_args.extend(args);
        self.out.push(RegOp::Call {
            name: "printf".into(),
            args: call_args,
        });
        self.statements += 1;
        Ok(())
    }

    /// A name, or an error naming what wanted one.
    fn named(&mut self, what: &str) -> Result<String, String> {
        match self.peek().cloned() {
            Some(Token::Word(n)) => {
                self.at += 1;
                Ok(n)
            }
            other => Err(format!(
                "{what} wants a name, found {}",
                describe(other.as_ref())
            )),
        }
    }
}

fn name_of(t: Ty) -> &'static str {
    match t {
        Ty::Int => "number",
        Ty::Str => "string",
        Ty::Float => "float64",
    }
}

/// Every `func` the file declares, with its parameter types and its result.
///
/// A PASS OVER THE TOKENS BEFORE ANY BODY IS READ, for the reason
/// [`crate::rustfe::signatures`] gives.
fn signatures(t: &[Token]) -> Result<std::collections::BTreeMap<String, (Vec<Ty>, Ty)>, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < t.len() {
        match &t[i] {
            Token::Punct('{') => depth += 1,
            Token::Punct('}') => depth -= 1,
            Token::Word(w) if w == "func" && depth == 0 => {
                let name = match t.get(i + 1) {
                    Some(Token::Word(n)) => n.clone(),
                    other => {
                        return Err(format!("`func` wants a name, found {}", describe(other)))
                    }
                };
                i += 2;
                if !matches!(t.get(i), Some(Token::Punct('('))) {
                    return Err(format!(
                        "`func {name}` wants `(`, found {}",
                        describe(t.get(i))
                    ));
                }
                i += 1;
                let mut params = Vec::new();
                while !matches!(t.get(i), Some(Token::Punct(')'))) {
                    if !params.is_empty() {
                        if !matches!(t.get(i), Some(Token::Punct(','))) {
                            return Err(format!(
                                "`func {name}`'s parameters want `,`, found {}",
                                describe(t.get(i))
                            ));
                        }
                        i += 1;
                    }
                    // `NAME TYPE`, WITH NO COLON, which is Go's own spelling
                    // and the one thing about this declaration that differs
                    // from the other six here.
                    if !matches!(t.get(i), Some(Token::Word(_))) {
                        return Err(format!(
                            "`func {name}`'s parameter wants a name, found {}",
                            describe(t.get(i))
                        ));
                    }
                    i += 1;
                    let ty = match t.get(i) {
                        Some(Token::Word(w)) => type_named(w).ok_or_else(|| {
                            format!(
                                "`{w}` is not a type this reads. `int`, `float64` \
and `string` are, and the rest are refused by name rather than read as the \
nearest one - a width or a sign this form has no kind for"
                            )
                        })?,
                        other => {
                            return Err(format!(
                                "`func {name}`'s parameter wants a type, found {}",
                                describe(other)
                            ))
                        }
                    };
                    i += 1;
                    params.push(ty);
                }
                i += 1;
                // THE RESULT TYPE, WITH NO ARROW AND NO PARENTHESES. Go
                // writes `func seven() int`, and a function with no result
                // type has none - which this subset has no kind for and no
                // place to call from.
                let ret = match t.get(i) {
                    Some(Token::Word(w)) if type_named(w).is_some() => {
                        let ty = type_named(w).expect("just checked");
                        i += 1;
                        ty
                    }
                    _ if name == "main" => Ty::Int,
                    other => {
                        return Err(format!(
                            "`func {name}` declares no result, and found {}. A \
function handing nothing back cannot be called from an expression, and an \
expression is the only place a program in this subset calls anything",
                            describe(other)
                        ))
                    }
                };
                if name != "main" && out.insert(name.clone(), (params, ret)).is_some() {
                    return Err(format!("`{name}` is declared twice"));
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    Ok(out)
}

/// Read a Go file: every declaration in it, and nothing required of the whole.
///
/// `package main`, AN OPTIONAL IMPORT, AND AS MANY `func` DECLARATIONS AS THE
/// FILE HAS, IN ANY ORDER. What used to be here read `func main` and nothing
/// else, which is the whole of what G-10 of the register was about.
///
/// THE OTHER HALF OF WHAT `compile` USED TO BE - see
/// [`crate::lowering::RegisterReading`] for why the question was split. G-03
/// is measured here.
pub fn read(src: &str) -> Result<crate::lowering::RegisterReading, String> {
    let tokens = lex(src)?;
    let funcs = signatures(&tokens)?;
    let mut head = reader(&tokens, 0, &funcs, 0);
    head.word("package")?;
    head.word("main")?;
    // `import "fmt"`, WHICH A GO PROGRAM THAT READS HAS TO HAVE. Nothing is
    // resolved out of it - `fmt.Scan` is recognised below and lowered to the
    // C library's `scanf` - but a Go file calling `fmt.Scan` without the
    // import does not compile in Go, so one that leaves it out should not
    // compile here either.
    let mut imported_fmt = false;
    if matches!(head.peek(), Some(Token::Word(w)) if w == "import") {
        head.at += 1;
        match head.peek().cloned() {
            Some(Token::Str(path)) if path == "fmt" => {
                head.at += 1;
                imported_fmt = true;
            }
            other => {
                return Err(format!(
                    "the only import this subset resolves is \"fmt\", and found {}",
                    describe(other.as_ref())
                ))
            }
        }
    }

    let mut at = head.at;
    let mut entry: Option<(Vec<RegOp>, usize)> = None;
    let mut others: Vec<crate::lowering::Func> = Vec::new();

    while at < tokens.len() {
        let mut r = reader(&tokens, at, &funcs, 0);
        r.imported_fmt = imported_fmt;
        r.word("func")?;
        let name = match r.peek().cloned() {
            Some(Token::Word(w)) => {
                r.at += 1;
                w
            }
            other => {
                return Err(format!(
                    "`func` wants a name, found {}",
                    describe(other.as_ref())
                ))
            }
        };
        if name == "main" {
            r.punct('(')?;
            r.punct(')')?;
            r.punct('{')?;
            // ONE CALL PER STATEMENT, and a statement may be a block - so
            // `statement` is a method on the reader rather than this loop's
            // body: an `if` arm is a list of statements and one of those can
            // be another `if`.
            //
            // THE FORMAT STRING IS REBUILT PER STATEMENT AND WRITTEN AGAIN,
            // and because the operations run in order each call reads it
            // straight after the `Str` that wrote it.
            while !matches!(r.peek(), Some(Token::Punct('}'))) {
                if r.peek().is_none() {
                    return Err("the program ends inside `main`".into());
                }
                r.statement()?;
            }
            r.punct('}')?;
            at = r.at;
            let mut ops = r.out;
            ops.push(RegOp::Return { status: 0 });
            if entry.replace((ops, r.statements)).is_some() {
                return Err("`main` is declared twice".into());
            }
            continue;
        }

        let (want, ret) = funcs
            .get(&name)
            .cloned()
            .ok_or_else(|| format!("`{name}` was not collected by the first pass"))?;
        // THE PARAMETERS ARE THE LOWEST REGISTERS, IN ORDER, which is what
        // the register form's `params` means: the caller writes them before
        // the body starts.
        let params = want.len() as Reg;
        let here = r.at;
        r = reader(&tokens, here, &funcs, params);
        r.imported_fmt = imported_fmt;
        r.punct('(')?;
        for (i, ty) in want.iter().enumerate() {
            if i > 0 {
                r.punct(',')?;
            }
            let pname = match r.peek().cloned() {
                Some(Token::Word(w)) => {
                    r.at += 1;
                    w
                }
                other => {
                    return Err(format!(
                        "a parameter wants a name, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.at += 1; // its type, read by the first pass
            if r.vars.insert(pname.clone(), (i as Reg, *ty)).is_some() {
                return Err(format!(
                    "`{name}` declares two parameters called `{pname}`"
                ));
            }
        }
        r.punct(')')?;
        r.at += 1; // the result type, read by the first pass
        r.func_body(ret)?;
        at = r.at;
        others.push(crate::lowering::Func {
            name,
            params,
            ops: r.out,
        });
    }

    Ok(crate::lowering::RegisterReading {
        entry,
        functions: others,
    })
}

/// Read a Go file AND require a program of it.
///
/// The two requirements below are what tells this from [`read`], and both
/// are the ones this function has always made: a runtime needs something to
/// start, and a gate over what a program printed must not pass on a file
/// that prints nothing.
pub fn compile(src: &str) -> Result<RegisterProgram, String> {
    let file = read(src)?;
    let (ops, statements) = file.entry.ok_or(
        "this file declares no `func main`, so there is nothing for a runtime \
to start",
    )?;
    if statements == 0 {
        return Err("`main` is empty, so the program prints nothing and the \
row it would satisfy asks what it printed"
            .into());
    }

    Ok(RegisterProgram {
        name: "main".into(),
        ops,
        functions: file.functions,
    })
}

/// A reader over `t` from `at`, for a function with `params` parameters.
fn reader<'a>(
    t: &'a [Token],
    at: usize,
    funcs: &std::collections::BTreeMap<String, (Vec<Ty>, Ty)>,
    params: Reg,
) -> Reader<'a> {
    Reader {
        t,
        at,
        ops: Vec::new(),
        next: params + 1,
        vars: std::collections::BTreeMap::new(),
        out: Vec::new(),
        labels: 0,
        imported_fmt: false,
        statements: 0,
        fmt: params,
        funcs: funcs.clone(),
        arrays: std::collections::BTreeMap::new(),
    }
}

/// The program the Go row of `tools/emitter.sh` compiles.
pub const DEMO: &str =
    "package main\n\nfunc main() {\n\tprint(\"librarian \", 3+4)\n}\n";

#[cfg(test)]
mod tests {
    use super::*;

    /// THE EVERYDAY OPERATORS, IN GO'S FIVE PRECEDENCE LEVELS - where `|`
    /// binds like `+` and `&` and `<<` bind like `*`. Go has five levels
    /// where C and Java have ten, and that is not a simplification with the
    /// same answers: `3 | 4 + 1` is `(3 | 4) + 1` here and `3 | (4 + 1)`
    /// there.
    #[test]
    fn the_everyday_operators_read_in_gos_five_precedence_levels() {
        let p = compile(r#"package main

func main() {
	n := 0
	if 3 < 4 && (3 & 1) == 1 {
		n = (3 | 4) + ((1 << 3) - 8)
	}
	print("librarian ", n)
}
"#)
            .expect("the operators row's own program");
        p.check().expect("every operand is written before it is read");
        for want in ["Lt", "And", "Or", "Shl"] {
            assert!(
                p.ops.iter().any(|o| format!("{o:?}").starts_with(want)),
                "no {want} in {:?}",
                p.ops
            );
        }

        // `|` IS THE SAME LEVEL AS `+` AND READ LEFT TO RIGHT, so the or
        // comes FIRST - the opposite of every other language in this tree.
        let p = compile(
            "package main

func main() {
	n := 3 | 4 + 1
	print(\"librarian \", n)
}
",
        )
        .expect("an or beside an addition");
        let order: Vec<String> = p.ops.iter().map(|o| format!("{o:?}")).collect();
        let or = order.iter().position(|o| o.starts_with("Or")).expect("an or");
        let add = order.iter().position(|o| o.starts_with("Add")).expect("an addition");
        assert!(or < add, "`|` was read looser than `+`: {order:?}");
    }

    #[test]
    fn the_demo_compiles_and_every_operand_is_written_before_it_is_read() {
        let p = compile(DEMO).expect("the demo is in the subset");
        p.check().expect("balanced");
        assert_eq!(p.name, "main");
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Add { .. })));
        // The format is derived from the types, not typed in.
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Str { dst: 0, text } if text == "%s%d\n")),
            "{:?}",
            p.ops
        );
        assert!(
            !p.ops.iter().any(|o| matches!(o, RegOp::Int { value: 7, .. })),
            "the answer is in the program rather than computed"
        );
    }

    /// GO'S `+` IS NOT JAVA'S, on the same characters.
    #[test]
    fn mixing_a_string_and_a_number_is_a_go_error_and_a_java_concatenation() {
        let e = compile("package main\nfunc main() { print(\"a\" + 1) }")
            .expect_err("Go has no implicit conversion");
        assert!(e.contains("no implicit"), "{e}");

        // The same expression, in Java, joins them.
        let j = crate::java::compile(
            "public class T { public static void main(String[] a) { \
System.out.println(\"a\" + 1); } }",
        )
        .expect("Java converts");
        assert!(j.ops.contains(&crate::lowering::Op::IntToStr));
    }

    #[test]
    fn a_go_program_is_not_a_java_one() {
        crate::java::compile(DEMO).expect_err("a Go file is not Java");
        compile(&crate::java::demo("Demo")).expect_err("a Java class is not Go");
    }

    #[test]
    fn anything_outside_the_subset_is_refused_and_says_what_it_found() {
        let e = compile("func main() { print(\"x\") }").expect_err("no package clause");
        assert!(e.contains("expected `package`"), "{e}");

        let e = compile("package main\nfunc main() { print(\"a\" + \"b\") }")
            .expect_err("string addition needs a call");
        assert!(e.contains("Integers only"), "{e}");

        // TWO STATEMENTS NOW COMPILE, and this assertion used to be that
        // they could not. A test of a limit has to go when the limit does,
        // or the suite asserts the absence of work that is finished.
        let two = compile("package main\nfunc main() { print(\"x\") print(\"y\") }").expect("two statements");
        assert_eq!(
            two.ops.iter().filter(|o| matches!(o, RegOp::Call { .. })).count(),
            2,
            "two statements have to become two: {:?}",
            two.ops
        );

        let e = compile("package main\nfunc main() { }").expect_err("prints nothing");
        assert!(e.contains("prints nothing"), "{e}");

        // TRAILING JUNK IS NOW `expected `func``, and it used to be
        // "after `main` closes": a Go file holds as many declarations as it
        // has, so what follows a closing brace is the next declaration or
        // nothing at all.
        let e = compile("package main\nfunc main() { print(\"x\") } extra")
            .expect_err("trailing");
        assert!(e.contains("expected `func`"), "{e}");
    }

    /// WHAT `fmt.Scan` READS FOLLOWS THE VARIABLE'S TYPE, which is what
    /// `fmt.Scan` itself does - it looks at what it was handed - and `var`
    /// gives each one Go's zero value first.
    #[test]
    fn a_scan_reads_what_the_variable_is() {
        let p = compile(
            "package main\nimport \"fmt\"\nfunc main() {\n var n int\n \
fmt.Scan(&n)\n var op string\n fmt.Scan(&op)\n print(op, n)\n}\n",
        )
        .expect("one of each");
        p.check().expect("balanced");
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::ReadInt { .. })), "{:?}", p.ops);
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::ReadStr { .. })), "{:?}", p.ops);
        // The zero values, emitted rather than left to the frame: 0 and "".
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Int { value: 0, .. })));
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Str { text, .. } if text.is_empty())));

        // A TYPE THIS SUBSET HAS NOT GOT. `float64` USED TO BE THIS TEST'S
        // EXAMPLE and G-19 closing took it away: it is a type here now, so
        // the example moved to one that is still outside and the old
        // assertion would have passed on a message about the wrong thing.
        let e = compile(
            "package main\nimport \"fmt\"\nfunc main() {\n var x bool\n \
fmt.Scan(&x)\n print(x)\n}\n",
        )
        .expect_err("three types, and that is not one of them");
        assert!(e.contains("`int`, `string` or `float64`"), "{e}");

        // AND A READ INTO A `float64` IS REFUSED BY NAME, which is what G-19
        // left behind rather than what it closed: the arithmetic and the
        // conversions are written, and the register form carries a read for
        // an integer and a read for a word and no third one.
        let e = compile(
            "package main\nimport \"fmt\"\nfunc main() {\n var x float64\n \
fmt.Scan(&x)\n print(int(x))\n}\n",
        )
        .expect_err("no read for a double");
        assert!(e.contains("not one for a double"), "{e}");

        // THE SAME PROGRAM WITHOUT THE READ COMPILES, which is the control
        // for the assertion above: it has to be the read that is refused and
        // not the declaration or the conversion.
        compile(
            "package main\n\nfunc main() {\n var x float64\n x = 3.5 + 3.5\n \
print(int(x))\n}\n",
        )
        .expect("a double declared, assigned and converted");
    }

    /// GO REFUSES CONVERSION AND NOT COMPARISON, which is worth a test beside
    /// this language: `"a" + 1` does not compile and `op == "+"` is the
    /// ordinary operator.
    #[test]
    fn strings_compare_even_though_they_do_not_convert() {
        let p = compile(
            "package main\nimport \"fmt\"\nfunc main() {\n var op string\n \
fmt.Scan(&op)\n if op == \"+\" {\n print(\"a\")\n } else if op == \"-\" {\n \
print(\"b\")\n } else {\n print(\"c\")\n }\n}\n",
        )
        .expect("a chain");
        p.check().expect("no arm reads what another arm wrote");
        assert_eq!(
            p.ops.iter().filter(|o| matches!(o, RegOp::EqStr { .. })).count(),
            2,
            "{:?}",
            p.ops
        );
        assert_eq!(
            p.ops.iter().filter(|o| matches!(o, RegOp::Label(_))).count(),
            4,
            "{:?}",
            p.ops
        );
        // And the conversion rule is unchanged.
        let e = compile("package main\nfunc main() { print(\"a\" + 1) }")
            .expect_err("still no implicit conversion");
        assert!(e.contains("no implicit"), "{e}");
    }

    /// `:=` IS THE DECLARATION REAL GO USES, and the character it is spelled
    /// with is the one G-03 of the register named: the lexer stopped on it, so
    /// most real files stopped on their first statement.
    #[test]
    fn a_short_variable_declaration_declares_and_writes() {
        let p = compile(
            "package main\n\nfunc main() {\n\tn := 3 + 4\n\tprint(\"librarian \", n)\n}\n",
        )
        .expect("`:=` is how a Go local is written");
        p.check().expect("every operand is written before it is read");
        // STORAGE OF ITS OWN, written from the expression's register - the same
        // thing `var n int` plus an assignment produces, which is what makes a
        // later assignment to `n` possible.
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Move { .. })),
            "the declaration bound the name to the expression's own register: {:?}",
            p.ops
        );
        assert!(
            !p.ops.iter().any(|o| matches!(o, RegOp::Int { value: 7, .. })),
            "the answer is in the program rather than computed by it"
        );

        // THE TYPE COMES FROM THE EXPRESSION, as Go's inference does, and the
        // format `print` builds is what says which it decided.
        let s = compile(
            "package main\n\nfunc main() {\n\ts := \"librarian \"\n\tprint(s, 7)\n}\n",
        )
        .expect("a string by inference");
        assert!(
            s.ops.iter().any(|o| matches!(o, RegOp::Str { dst: 0, text } if text == "%s%d\n")),
            "{:?}",
            s.ops
        );

        // AND THEN AN ASSIGNMENT TO IT, which is the pair G-18's loop needs.
        let both = compile(
            "package main\n\nfunc main() {\n\tn := 0\n\tfor n == 0 {\n\t\tn = 3 + 4\n\t}\n\tprint(\"librarian \", n)\n}\n",
        )
        .expect("a `:=` and a loop that writes it");
        both.check().expect("the loop holds together");

        // A SECOND `:=` IS REFUSED BY NAME, because Go refuses it by name.
        let e = compile(
            "package main\n\nfunc main() {\n\tn := 0\n\tn := 4\n\tprint(\"librarian \", n)\n}\n",
        )
        .expect_err("no new variables on the left");
        assert!(e.contains("a second time"), "{e}");

        // A COLON THAT IS NOT `:=` REACHES THE PARSER rather than the lexer,
        // which is the difference between declaring the character and reading
        // every construct Go spells with it. A label is not in this subset.
        let e = compile("package main\n\nfunc main() {\n\tloop:\n\tprint(\"x\")\n}\n")
            .expect_err("a label is not read here");
        assert!(!e.contains("not a character this reads"), "{e}");
    }

    #[test]
    fn several_arguments_build_several_conversions() {
        let p = compile("package main\nfunc main() { print(\"a\", 1, \"b\") }")
            .expect("compiles");
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Str { dst: 0, text } if text == "%s%d%s\n")),
            "{:?}",
            p.ops
        );
    }
}
