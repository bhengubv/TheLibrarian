//! A Rust front end: source in, the register form out.
//!
//! Named `rustfe` and not `rust` because this tree is written in Rust and a
//! module called `rust` inside it reads as the language it is written in
//! rather than the language it reads.
//!
//! ## What makes this row Rust rather than Go
//!
//! [`crate::go`] builds its format string from the ARGUMENT TYPES, because
//! Go's `print` has no format. Rust's `println!` has one, written by the
//! programmer, with `{}` where the arguments go - so this front end reads
//! that literal, counts the holes, and checks there are as many arguments as
//! holes. A mismatch is a compile error in Rust and this reports it as one.
//!
//! That is a genuinely different binder from Go's and from Java's, on a
//! program of the same size: Java decides what `+` means, Go refuses to mix
//! the operand types, and this one matches a format against an argument
//! list.
//!
//! ## `println!` is a macro and this is not a macro expander
//!
//! It is read as a call with a format literal in front. A real `println!`
//! expands to `std::io::_print` with a `fmt::Arguments` built by
//! `format_args!`, and nothing here builds one - the call goes to the C
//! library's `printf`, as [`crate::go`]'s does, for the same reason: an
//! object this tree links has libc behind it and not Rust's standard
//! library. Stated rather than hidden.
//!
//! ## What it accepts
//!
//! ```text
//! #![allow(...)]           as many as follow, the lint family only
//! fn main() {
//!     println!("TEXT {} TEXT", EXPR, ...);
//!     ... as many as you like
//! }
//! ```
//!
//! where EXPR is integer arithmetic over `+ - * /` with the usual
//! precedence and parentheses.

use crate::lowering::{Reg, RegOp, RegisterProgram};
use crate::tokens::{describe, Token};

/// The punctuation a Rust program in this subset uses. `!` is the one no
/// other front end here declares.
///
/// `#`, `[` AND `]` ARE THE ATTRIBUTE, and `#` is the character G-01 of the
/// gap register named: it is on line 1 of nearly every real `.rs`, and the
/// lexer stopped on it before the parser saw anything. The brackets come with
/// it - an attribute is `#[...]` and there is nothing else in this subset that
/// indexes.
/// `>` IS THE SECOND HALF OF `->`, which is how Rust writes a return type.
/// G-10 of the register stopped here: the lexer refused `>` on line 1 of
/// `fn seven() -> i32`, so the row about declarations was answered by a
/// character.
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
pub const PUNCT: &str = "{}()[]+-*/%&|^<>=!:;,.#?@$~";

/// THE ESCAPES Rust HAS, and no others.
///
/// Rust's set, which is the SMALLEST of the seven: no `\a`, no `\f`, no `\v`,
/// no `\e`, no `\U`. `rustc` refuses every one of them, so reading them here
/// would compile a file that compiles nowhere else - and a lexer generous
/// across languages is exactly the fault the module header names.
///
/// AND A BACKSLASH BEFORE A LINE BREAK IS AN ESCAPE HERE. Rust joins the two
/// lines and eats the next line's leading whitespace, which is why the
/// newline is in this string: see the note on it in [`crate::tokens::Dialect`].
pub const ESCAPES: &str = "nrt\\\"'0xu\n";

/// Turn Rust source into tokens.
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
    /// An `f64`.
    ///
    /// AND RUST PROMOTES NOTHING, which makes this the strictest of the
    /// seven: `3 + 3.5` is `cannot add {float} to {integer}` there, so a
    /// mixed operation is a refusal here rather than a conversion. Java and
    /// Kotlin both compile the same characters.
    Float,
}

/// What a type is called in a message.
fn name_of(t: Ty) -> &'static str {
    match t {
        Ty::Int => "number",
        Ty::Str => "string",
        Ty::Float => "f64",
    }
}

struct Reader<'a> {
    t: &'a [Token],
    at: usize,
    ops: Vec<RegOp>,
    next: Reg,
    /// Which register holds each binding, and what it holds.
    vars: std::collections::BTreeMap<String, (Reg, Ty)>,
    /// Which of them were bound with `mut`. RUST REFUSES AN ASSIGNMENT TO A
    /// BINDING WITHOUT IT, by name, and a front end that let both through
    /// would be reading a language that is not Rust.
    mutable: std::collections::BTreeSet<String>,
    /// `let mut n;` - DECLARED AND NOT YET WRITTEN, which is the form the
    /// assignment row's own program uses. The register exists from here so
    /// the assignment has somewhere to write; the TYPE is not known until
    /// something is assigned, which is also Rust's rule - it infers the type
    /// of such a binding from the first assignment.
    declared: std::collections::BTreeMap<String, Reg>,
    /// For each `String` buffer, the register holding the text read into it.
    /// Rust's read is three statements - make a buffer, read into it, parse
    /// it - and this is what carries the text from the second to the third.
    buffers: std::collections::BTreeMap<String, Option<Reg>>,
    /// The program, which statements append to.
    ///
    /// SEPARATE FROM `ops`, WHICH IS ONE STATEMENT'S EXPRESSIONS. The format
    /// string for a `println!` has to be written to v0 BEFORE the arguments
    /// are computed, and the arguments are only known after they are read -
    /// so a statement builds its expressions aside and then lands them here
    /// in the right order.
    out: Vec<RegOp>,
    /// The next unused label number.
    labels: u32,
    /// HOW LONG EACH ARRAY IS, by the name bound to it.
    ///
    /// The register form carries the length too - that is what makes a
    /// constant index provable - and this is the front end's copy, which is
    /// what turns `xs[2]` on an array of two into a message in Rust's terms
    /// rather than one about virtual registers.
    arrays: std::collections::BTreeMap<String, usize>,
    /// WHERE THIS FUNCTION'S FORMAT STRING GOES, which used to be v0 for
    /// every program here. A function's parameters are v0 upwards - that is
    /// what the register form's `params` means - so a one-argument function
    /// whose `println!` wrote v0 would print over its own argument. One
    /// field, and the collision cannot happen.
    fmt: Reg,
    /// Every function this unit declares, with its parameter types and what
    /// it hands back.
    ///
    /// COLLECTED BEFORE ANY BODY IS READ, because Rust puts no constraint on
    /// the order: `fn main` may call `fn seven` declared below it, and the
    /// probe program for G-10 is written the other way round. A one-pass
    /// parser would be inventing a rule the language has not got.
    funcs: std::collections::BTreeMap<String, (Vec<Ty>, Ty)>,
}

/// The type a Rust type name means here, or nothing for one outside the set.
///
/// THREE NAMES AND EVERY OTHER REFUSED BY NAME. `u8`, `usize`, `f32`, `&str`
/// and the rest are real types with real rules - a width, a sign, a borrow -
/// and this form has three kinds. Reading `-> u8` as `-> i32` would compile a
/// function whose result wraps at 256 in Rust and does not here.
fn type_named(w: &str) -> Option<Ty> {
    match w {
        "i32" => Some(Ty::Int),
        "f64" => Some(Ty::Float),
        "String" => Some(Ty::Str),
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
            .ok_or("more than 256 virtual registers")?;
        Ok(r)
    }

    /// The constant inside `[...]`, checked against the array's length.
    ///
    /// A LITERAL AND NOT AN EXPRESSION. See
    /// [`crate::lowering::RegOp::Index`]: this form has no bounds check to
    /// emit and nothing to panic with, so an index it cannot prove is inside
    /// the array is refused where it is written. Rust itself panics with a
    /// message naming the length; that machinery is a runtime this compiler
    /// does not link.
    fn index(&mut self, name: &str) -> Result<usize, String> {
        let at = match self.peek().cloned() {
            Some(Token::Int(v)) if v >= 0 => {
                self.at += 1;
                v as usize
            }
            other => {
                return Err(format!(
                    "`{name}[` wants a number this compiler can read now, and found {}. \
Rust checks an index at run time and panics with the length; this form has \
no panic to reach, so the index has to be one that can be checked here",
                    crate::tokens::describe(other.as_ref())
                ))
            }
        };
        let len = *self.arrays.get(name).ok_or_else(|| {
            format!("`{name}` is indexed and is not an array this program bound")
        })?;
        if at >= len {
            return Err(format!(
                "`{name}[{at}]` and `{name}` holds {len}. Rust refuses this one \
at compile time too, for an array whose length it knows"
            ));
        }
        Ok(at)
    }

    /// `[3, 4]` - the elements into a run of registers, then their address.
    ///
    /// THE RUN IS RESERVED BEFORE THE ELEMENTS ARE READ, so an element whose
    /// expression needs registers of its own gets them above the array rather
    /// than inside it. Each element is then MOVED into its slot, which is one
    /// instruction more than writing it there directly and the only way that
    /// does not depend on what an element's expression happens to allocate.
    fn array_literal(&mut self, name: &str) -> Result<(Reg, usize), String> {
        self.punct('[')?;
        // HOW MANY, COUNTED OFF THE TOKENS FIRST, because the run has to be
        // reserved before the first element is read and its length is what
        // says how big the run is.
        let len = {
            let mut i = self.at;
            let mut depth = 0usize;
            let mut n = 1usize;
            let mut empty = true;
            loop {
                match self.t.get(i) {
                    Some(Token::Punct('[')) => depth += 1,
                    Some(Token::Punct(']')) if depth == 0 => break,
                    Some(Token::Punct(']')) => depth -= 1,
                    Some(Token::Punct(',')) if depth == 0 => n += 1,
                    None => return Err(format!("`{name}`'s literal has no closing `]`")),
                    _ => {}
                }
                empty = false;
                i += 1;
            }
            if empty {
                return Err(format!(
                    "`let {name} = [];`. Rust cannot infer the element type of \
an empty array either, and this form has no length to give it"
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
                    "`{name}`'s literal holds {}. This form has an array of \
numbers and no other",
                    name_of(ty)
                ));
            }
            let dst = base + k as Reg;
            self.ops.push(RegOp::Move { dst, src });
        }
        self.punct(']')?;
        let dst = self.fresh()?;
        self.ops.push(RegOp::Array { dst, base, len });
        Ok((dst, len))
    }

    /// The next unused label number.
    fn label(&mut self) -> u32 {
        let n = self.labels;
        self.labels += 1;
        n
    }

    fn primary(&mut self) -> Result<(Reg, Ty), String> {
        match self.peek().cloned() {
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
            Some(Token::Str(text)) => {
                self.at += 1;
                let dst = self.fresh()?;
                self.ops.push(RegOp::Str { dst, text });
                Ok((dst, Ty::Str))
            }
            // `xs[0]`, BEFORE THE PLAIN BINDING ARM: an array's name is in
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
                Ok((dst, Ty::Int))
            }
            // AN ARRAY WITH NOTHING AFTER IT. Rust would print it with `{:?}`
            // and compare two with `==`; this form has no operation over a
            // whole array, so it says so here rather than handing an address
            // to something that wants a number.
            Some(Token::Word(w)) if self.arrays.contains_key(&w) => Err(format!(
                "`{w}` is an array and this subset has nothing that takes a whole one - no \
`len()`, no slice, no `{{:?}}`. Index it: `{w}[0]`"
            )),
            Some(Token::Word(w)) if self.vars.contains_key(&w) => {
                self.at += 1;
                Ok(self.vars[&w])
            }
            // A CALL ON A FUNCTION THIS UNIT DECLARES.
            //
            // THE ARGUMENTS ARE CHECKED AGAINST THE DECLARATION HERE, by
            // count and by type, because this is where both are known. The
            // register form checks the count again when it checks the unit -
            // which is not a duplicate: that check is about what an encoder
            // can be asked to emit, and this one is about what the language
            // accepts, and it is the one that can name the parameter.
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
                Ok((dst, ret))
            }
            Some(Token::Punct('(')) => {
                self.at += 1;
                let v = self.expr()?;
                self.punct(')')?;
                Ok(v)
            }
            // `if` IS AN EXPRESSION IN RUST, and this is the only one of the
            // seven languages where that is true. `let n = if c { 1 } else {
            // 0 };` is the ordinary way to write it - there is no ternary
            // operator in the language, because this is it - so a front end
            // that only knew `if` as a statement could not read the program
            // G-22 asks for.
            Some(Token::Word(w)) if w == "if" => self.if_expression(),
            other => Err(format!(
                "expected a literal, `(` or `if`, found {}",
                describe(other.as_ref())
            )),
        }
    }

    /// `*`, `/` and `%`, which bind tighter than `+` and `-`.
    ///
    /// TWO FUNCTIONS AND NOT ONE LOOP, because that is what precedence IS. A
    /// single loop over all four operators reads `7 + 5 * 2` as `(7 + 5) * 2`
    /// and gets 24 where Rust gets 17 - and both numbers look like answers.
    /// `EXPR as i32` and `EXPR as f64`, which bind TIGHTER than `*`.
    ///
    /// RUST'S OWN PRECEDENCE, and the reason this is a rung of its own rather
    /// than something `primary` does: `d as i32 * 2` is `(d as i32) * 2`
    /// there, and a cast that swallowed the multiplication would convert the
    /// product instead of the operand. Rust's reference puts `as` directly
    /// above the arithmetic, which is where this sits.
    ///
    /// TWO TYPE NAMES ONLY. `as u8`, `as f32`, `as usize` and the rest are
    /// real casts with real truncation rules and this form has no kind for
    /// any of them, so each is refused BY NAME - reading `as f32` as `as f64`
    /// would change the precision of everything after it, which no output of
    /// these programs would show.
    fn casts(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.primary()?;
        while matches!(self.peek(), Some(Token::Word(w)) if w == "as") {
            self.at += 1;
            let to = match self.peek().cloned() {
                Some(Token::Word(w)) if w == "i32" => Ty::Int,
                Some(Token::Word(w)) if w == "f64" => Ty::Float,
                other => {
                    return Err(format!(
                        "`as` is read before `i32` and `f64` here, and found {}. Every other \
numeric type has a truncation rule of its own and this form has no kind for it",
                        describe(other.as_ref())
                    ))
                }
            };
            self.at += 1;
            let dst = self.fresh()?;
            match (ta, to) {
                // A CAST TO THE SAME TYPE IS LEGAL RUST AND EMITS A MOVE
                // RATHER THAN NOTHING, because this form hands a register
                // back and the caller may write to it.
                (Ty::Int, Ty::Int) | (Ty::Float, Ty::Float) => {
                    self.ops.push(RegOp::Move { dst, src: a })
                }
                // `d as i32` TRUNCATES TOWARD ZERO, and Rust goes further
                // than the instruction does: a value outside `i32` SATURATES
                // there rather than being undefined, which `cvttsd2si` does
                // not do - it produces the indefinite integer. Said rather
                // than hidden; the programs this row compiles are in range.
                (Ty::Float, Ty::Int) => self.ops.push(RegOp::FloatToInt { dst, src: a }),
                (Ty::Int, Ty::Float) => self.ops.push(RegOp::IntToFloat { dst, src: a }),
                (Ty::Str, _) | (_, Ty::Str) => {
                    return Err("`as` between a string and a number is not a cast Rust has \
either - a `&str` to a number is `parse()`, which returns a `Result` this subset cannot hold".into())
                }
            }
            a = dst;
            ta = to;
        }
        Ok((a, ta))
    }

    fn term(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.casts()?;
        loop {
            let op = match self.peek() {
                Some(Token::Punct('*')) => '*',
                Some(Token::Punct('/')) => '/',
                Some(Token::Punct('%')) => '%',
                _ => break,
            };
            self.at += 1;
            let (b, tb) = self.casts()?;
            // TWO f64 OPERANDS ARE A DOUBLE OPERATION, and one of each is a
            // refusal rather than a promotion: Rust has no implicit numeric
            // conversion, so `d * 2` there is an error asking for `2.0`.
            if ta == Ty::Float && tb == Ty::Float {
                let dst = self.fresh()?;
                self.ops.push(match op {
                    '*' => RegOp::MulF { dst, a, b },
                    '%' => {
                        return Err("`%` on two `f64` is `fmod`, a library call rather than an \
instruction, and this form has no call to it".into())
                    }
                    _ => RegOp::DivF { dst, a, b },
                });
                a = dst;
                ta = Ty::Float;
                continue;
            }
            self.ints(ta, tb, op)?;
            let dst = self.fresh()?;
            self.ops.push(match op {
                '*' => RegOp::Mul { dst, a, b },
                // `%` IS NOT IN THE REGISTER FORM. It is in the stack form
                // because ArkTS needs it to divide integers at all, and
                // nothing on this side has asked for it - so it is refused by
                // name rather than quietly turned into a division.
                '%' => {
                    return Err("`%` is not an operator this front end lowers \
yet. The register form has no remainder, and turning it into a division would \
compute something else"
                        .into())
                }
                _ => RegOp::Div { dst, a, b },
            });
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// The one type rule these operators have, in one place so that four
    /// operators cannot end up with three different messages about it.
    fn ints(&self, ta: Ty, tb: Ty, op: char) -> Result<(), String> {
        if ta != tb || ta == Ty::Str {
            return Err(format!(
                "`{op}` on anything but two integers. Rust has no implicit \
conversion either, and `String + &str` needs an owned left operand this \
subset cannot make"
            ));
        }
        Ok(())
    }

    /// `+` and `-`, the loosest arithmetic and no longer the top.
    ///
    /// FIVE RUNGS SIT ABOVE THIS SINCE G-22, in Rust's order: `&&`, then the
    /// comparisons, then `|`, then `&`, then `<<`. Rust puts the bit
    /// operators BETWEEN the arithmetic and the comparisons, where Go puts
    /// them inside the arithmetic and Swift puts `<<` above `*` - three
    /// languages that share one encoder and disagree about this.
    fn additive(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.term()?;
        loop {
            let op = match self.peek() {
                Some(Token::Punct('+')) => '+',
                Some(Token::Punct('-')) => '-',
                _ => break,
            };
            self.at += 1;
            let (b, tb) = self.term()?;
            if ta == Ty::Float && tb == Ty::Float {
                let dst = self.fresh()?;
                self.ops.push(if op == '+' {
                    RegOp::AddF { dst, a, b }
                } else {
                    RegOp::SubF { dst, a, b }
                });
                a = dst;
                ta = Ty::Float;
                continue;
            }
            self.ints(ta, tb, op)?;
            let dst = self.fresh()?;
            self.ops.push(if op == '+' {
                RegOp::Add { dst, a, b }
            } else {
                RegOp::Sub { dst, a, b }
            });
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// `<<`, tighter than `&` and looser than `+`.
    ///
    /// TWO CHARACTERS HANDED OVER SEPARATELY, so both are looked at before
    /// either is taken - a lone `<` is the comparison three rungs up.
    fn shift(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.additive()?;
        while matches!(self.peek(), Some(Token::Punct('<')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('<')))
        {
            self.at += 2;
            let (b, tb) = self.additive()?;
            self.ints(ta, tb, '<')?;
            let dst = self.fresh()?;
            self.ops.push(RegOp::Shl { dst, a, b });
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// `&`, the bitwise one, which in Rust is TIGHTER than `==`.
    ///
    /// AND IT LOOKS AT THE SECOND CHARACTER FIRST, because `&&` is two of
    /// these - and because a single `&` in this language is also the
    /// reference operator, which `primary` reads where an operand is
    /// expected rather than where an operator is.
    fn bitand(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.shift()?;
        while matches!(self.peek(), Some(Token::Punct('&')))
            && !matches!(self.t.get(self.at + 1), Some(Token::Punct('&')))
        {
            self.at += 1;
            let (b, tb) = self.shift()?;
            self.ints(ta, tb, '&')?;
            let dst = self.fresh()?;
            self.ops.push(RegOp::And { dst, a, b });
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// `|`, looser than `&` and tighter than a comparison.
    fn bitor(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.bitand()?;
        loop {
            if !matches!(self.peek(), Some(Token::Punct('|'))) {
                return Ok((a, ta));
            }
            if matches!(self.t.get(self.at + 1), Some(Token::Punct('|'))) {
                return Err("`||` is not read here. `&&` is, and so is the \
bitwise `|` - the short-circuiting or is named rather than mis-parsed as two \
bitwise ones"
                    .into());
            }
            self.at += 1;
            let (b, tb) = self.bitand()?;
            self.ints(ta, tb, '|')?;
            let dst = self.fresh()?;
            self.ops.push(RegOp::Or { dst, a, b });
            a = dst;
            ta = Ty::Int;
        }
    }

    /// `==` or `<`, and AT MOST ONE OF THEM - which is Rust's own rule.
    ///
    /// THE COMPARISON OPERATORS ARE NON-ASSOCIATIVE IN RUST: `a < b < c` is
    /// a syntax error there, with a message suggesting brackets. So refusing
    /// a second one is reading the language rather than declining to.
    fn comparison(&mut self) -> Result<(Reg, Ty), String> {
        let (a, ta) = self.bitor()?;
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
                format!("a single `=` is an assignment and not a comparison, and {e}")
            })?;
        }
        let (b, tb) = self.bitor()?;
        if !equals {
            self.ints(ta, tb, '<')?;
            let dst = self.fresh()?;
            self.ops.push(RegOp::Lt { dst, a, b });
            if matches!(self.peek(), Some(Token::Punct('<'))) {
                return Err("two `<` in a row round three operands. Rust's \
comparison operators are non-associative, so this is a syntax error there \
too - refused rather than read left to right"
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
            return Err("`==` is given something that is not a string slice. \
This subset compares text and nothing else"
                .into());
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
    /// one writes them, where the stack form has
    /// [`crate::lowering::Op::AndAlso`] because its control flow is
    /// structured.
    ///
    /// THE DESTINATION IS WRITTEN BEFORE THE FIRST JUMP.
    /// [`RegisterProgram::check`] refuses a register written only on a path a
    /// jump can skip, and the short-circuiting path skips everything after
    /// the test - so the zero goes down first and the one overwrites it when
    /// both operands held.
    ///
    /// AND THE RIGHT OPERAND'S OPERATIONS GO AFTER THE JUMP, which is the
    /// whole point of the operator: `n != 0 && 7 / n == 1` divides only when
    /// the divisor is not zero, and on this side a wrong order is a processor
    /// fault rather than a wrong answer.
    fn expr(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.comparison()?;
        while matches!(self.peek(), Some(Token::Punct('&')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('&')))
        {
            self.at += 2;
            if ta != Ty::Int {
                return Err("the left side of `&&` is not a `bool`. Rust has \
no conversion to one, so this does not compile there either"
                    .into());
            }
            let dst = self.fresh()?;
            let end = self.label();
            self.flush();
            self.out.push(RegOp::Int { dst, value: 0 });
            self.out.push(RegOp::JumpIfZero { cond: a, to: end });
            let (b, tb) = self.comparison()?;
            if tb != Ty::Int {
                return Err("the right side of `&&` is not a `bool`".into());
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

    /// `if COND { EXPR } else { EXPR }` - the language's conditional
    /// expression, and the reason it has no ternary operator.
    ///
    /// BOTH ARMS ARE REQUIRED AND BOTH LEAVE THE SAME TYPE, which is Rust's
    /// rule: an `if` with no `else` has type `()` and cannot be the value of
    /// a `let`, and two arms of different types is the error `rustc` reports
    /// as `if and else have incompatible types`.
    ///
    /// AN ARM IS `{ EXPR }` AND NOT A BLOCK OF STATEMENTS. Rust's arms are
    /// blocks whose tail expression is the value; reading statements before
    /// that tail is a thing this subset does not do, and an arm that starts
    /// with one gets the expression reader's own refusal naming what it
    /// found.
    ///
    /// THE DESTINATION IS ZEROED BEFORE THE BRANCH, AND THAT STORE IS DEAD.
    /// Exactly one arm runs, so the zero is overwritten on every path - and
    /// it is here because [`RegisterProgram::check`] reasons about one write
    /// at a time: both of the arms' writes sit on a path a jump can skip, so
    /// neither of them alone satisfies a read after the branch, and the check
    /// refuses the program. The alternative was teaching that check to reason
    /// over paths, which would have meant loosening the guard that catches
    /// reading a register nothing wrote - a real failure this shape can have
    /// and the stack form cannot. One dead instruction is the cheaper of the
    /// two, and what makes the program right is this function's own shape
    /// rather than the check.
    fn if_expression(&mut self) -> Result<(Reg, Ty), String> {
        self.word("if")?;
        // ANYTHING ALREADY STAGED BELONGS BEFORE THE BRANCH. An `if` can sit
        // inside a larger expression, and its operands' operations are in
        // `ops` waiting to be flushed - so they go out first, in the order
        // they were written.
        self.flush();
        let dst = self.fresh()?;
        let other = self.label();
        let end = self.label();
        let cond = self.condition()?;
        self.out.push(RegOp::Int { dst, value: 0 });
        self.out.push(RegOp::JumpIfZero { cond, to: other });
        let (a, ta) = self.arm("the `if`")?;
        self.out.push(RegOp::Move { dst, src: a });
        self.out.push(RegOp::Jump { to: end });
        self.out.push(RegOp::Label(other));
        self.word("else").map_err(|e| {
            format!(
                "an `if` used as a value needs an `else`: without one its \
type is `()` in Rust and there is nothing to bind. {e}"
            )
        })?;
        let (b, tb) = self.arm("the `else`")?;
        if ta != tb {
            return Err(format!(
                "the `if` leaves a {} and the `else` leaves a {}. Rust \
refuses that too - `if and else have incompatible types`",
                name_of(ta),
                name_of(tb)
            ));
        }
        self.out.push(RegOp::Move { dst, src: b });
        self.out.push(RegOp::Label(end));
        Ok((dst, ta))
    }

    /// One arm of an `if` expression: `{ EXPR }`.
    fn arm(&mut self, which: &str) -> Result<(Reg, Ty), String> {
        self.punct('{')
            .map_err(|e| format!("{which} arm of a conditional wants `{{`, and {e}"))?;
        let v = self.expr()?;
        self.flush();
        self.punct('}')
            .map_err(|e| format!("{which} arm holds one expression, and {e}"))?;
        Ok(v)
    }

    /// Move the statement's expression operations into the program.
    ///
    /// `std::mem::take` RATHER THAN A DRAIN, because draining one field into
    /// another borrows `self` twice and the compiler is right to refuse it.
    fn flush(&mut self) {
        let taken = std::mem::take(&mut self.ops);
        self.out.extend(taken);
    }

    /// What an `if` or a `while` tests, left in a register.
    ///
    /// ANY EXPRESSION THAT LEAVES A `bool`, which is Rust's rule and wider
    /// than what this read before G-22: one `==` and nothing else.
    fn condition(&mut self) -> Result<Reg, String> {
        self.ops.clear();
        let (a, ta) = self.expr()?;
        if ta != Ty::Int {
            return Err("a condition leaves a string slice and the test wants \
a `bool`. Rust has no conversion between them, so this does not compile there \
either"
                .into());
        }
        self.flush();
        Ok(a)
    }

    /// `{ ... }` - statements until the brace closes.
    ///
    /// NOTHING COMES BACK OUT, unlike the stack form's blocks. Control flow
    /// here is labels and jumps, so an arm is a stretch of the one
    /// instruction list rather than a program of its own - which is the
    /// difference [`crate::lowering::RegisterForm`] has always described.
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
    /// NO PARENTHESES ROUND THE CONDITION, which is Rust's rule and the
    /// reason this parser is not Java's: `if (x)` would be a condition in
    /// parentheses, which Rust's own compiler warns about.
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

    /// `while COND { ... }`.
    ///
    /// NO PARENTHESES, the same as the `if` above and for the same reason:
    /// that is what the language does, and `rustfmt` takes them out.
    ///
    /// THE CONDITION IS EMITTED BELOW THE LABEL. `condition` writes its
    /// comparison into the program where it is called, so putting the label
    /// first is what makes the comparison part of the round - it reads the
    /// variable again every time. Above the label it would test the value the
    /// variable held before the loop, which the body cannot change, and the
    /// program would spin.
    ///
    /// RUST'S OWN `while` NEEDS NOTHING ELSE: `loop` and `for` are separate
    /// keywords in the language rather than spellings of this one, and a
    /// subset that read `while` as all three would be claiming an iterator
    /// protocol it has no way to lower.
    fn while_statement(&mut self) -> Result<(), String> {
        self.word("while")?;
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

    /// The body of a function that hands a value back.
    ///
    /// A TAIL EXPRESSION IS ONE WITH NO SEMICOLON AFTER IT, which is Rust's
    /// own rule and the whole of what makes `fn seven() -> i32 { 3 + 4 }` a
    /// function and not an error. It is read by TRYING, and that is not
    /// laziness: `if c { 1 } else { 0 }` begins a statement and begins an
    /// expression with the same token, and the thing that tells them apart is
    /// the `;` that is or is not after the WHOLE of it. So the expression is
    /// attempted from a saved position and undone if what follows is not the
    /// closing brace.
    ///
    /// `return EXPR;` IS READ TOO, because Rust has it and a programmer uses
    /// it - and six of the other front ends here have nothing else.
    fn func_body(&mut self, ret: Ty) -> Result<(), String> {
        self.punct('{')?;
        loop {
            match self.peek() {
                None => return Err("the program ends inside a function".into()),
                Some(Token::Punct('}')) => {
                    return Err(
                        "a function declaring a result ends without handing one \
back. Rust refuses that too - `expected i32, found ()`"
                            .into(),
                    )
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
                    self.punct(';')?;
                    self.flush();
                    self.out.push(RegOp::ReturnValue { src });
                    self.punct('}')?;
                    return Ok(());
                }
                _ => {}
            }
            let save = (
                self.at,
                self.ops.clone(),
                self.next,
                self.out.len(),
                self.labels,
            );
            self.ops.clear();
            if let Ok((src, ty)) = self.expr() {
                if matches!(self.peek(), Some(Token::Punct('}'))) {
                    if ty != ret {
                        return Err(format!(
                            "this function hands back {} and declares {}",
                            name_of(ty),
                            name_of(ret)
                        ));
                    }
                    self.at += 1;
                    self.flush();
                    self.out.push(RegOp::ReturnValue { src });
                    return Ok(());
                }
            }
            // NOT THE TAIL AFTER ALL, so everything the attempt did is put
            // back: the position, the expression's registers, the label
            // numbers it took, and anything it had already landed in the
            // program.
            self.at = save.0;
            self.ops = save.1;
            self.next = save.2;
            self.out.truncate(save.3);
            self.labels = save.4;
            self.statement()?;
        }
    }

    /// One statement.
    fn statement(&mut self) -> Result<(), String> {
        // AN ATTRIBUTE CAN SIT ON A STATEMENT TOO - `#[allow(unused)] let x =
        // 1;` is legal Rust - so the same reader runs here and at the top of
        // the file. One call, both positions.
        self.attributes()?;
        if matches!(self.peek(), Some(Token::Word(w)) if w == "if") {
            return self.if_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "while") {
            return self.while_statement();
        }
        // `let mut NAME = String::new();` - a buffer to read into. Nothing is
        // emitted: what the buffer is FOR is the read on the next line.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "let")
            && matches!(self.t.get(self.at + 1), Some(Token::Word(m)) if m == "mut")
        {
            // WHICH `let mut` THIS IS, DECIDED BEFORE ANYTHING IS CONSUMED.
            // Three forms share the keyword: a buffer to read into, a variable
            // with no value yet, and a variable bound to an expression. The
            // first is `= String::new()` and the token after the `=` says so.
            let is_buffer = matches!(self.t.get(self.at + 3), Some(Token::Punct('=')))
                && matches!(self.t.get(self.at + 4), Some(Token::Word(w)) if w == "String");
            if !is_buffer {
                self.at += 2;
                let name = self.binding("`let mut`")?;
                // `let mut NAME;` - declared, unwritten, and its type decided
                // by the first assignment, which is what Rust does with it.
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                    let dst = self.fresh()?;
                    self.mutable.insert(name.clone());
                    self.declared.insert(name, dst);
                    return Ok(());
                }
                // `let mut NAME = EXPR;`
                self.punct('=')?;
                self.ops.clear();
                let (src, ty) = self.expr()?;
                self.punct(';')?;
                // A REGISTER OF THE VARIABLE'S OWN, written from the
                // expression's. The expression's register belongs to the
                // expression; an assignment later has to write the
                // VARIABLE's, and a variable that shared a register with the
                // expression that first filled it would have nowhere of its
                // own to be written to.
                let dst = self.fresh()?;
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                self.mutable.insert(name.clone());
                self.vars.insert(name, (dst, ty));
                return Ok(());
            }
            self.at += 2;
            let name = self.binding("`let mut`")?;
            self.punct('=')?;
            self.word("String")?;
            self.punct(':')?;
            self.punct(':')?;
            self.word("new")?;
            self.punct('(')?;
            self.punct(')')?;
            self.punct(';')?;
            self.buffers.insert(name, None);
            return Ok(());
        }

        // `std::io::stdin().read_line(&mut NAME).unwrap();` - THE READ, and
        // what it reads is TEXT. The `&mut` is not decoration: `read_line`
        // appends into a buffer you own, and Rust will not let it be borrowed
        // any other way. `.unwrap()` is where a Rust programmer says what
        // should happen if the read fails; this lowers to a `scanf` that has
        // no way to raise, so the difference is recorded rather than hidden.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "std") {
            self.at += 1;
            self.punct(':')?;
            self.punct(':')?;
            self.word("io")?;
            self.punct(':')?;
            self.punct(':')?;
            self.word("stdin")?;
            self.punct('(')?;
            self.punct(')')?;
            self.punct('.')?;
            self.word("read_line")?;
            self.punct('(')?;
            self.punct('&')?;
            self.word("mut")?;
            let name = self.binding("`read_line`")?;
            self.punct(')')?;
            self.punct('.')?;
            self.word("unwrap")?;
            self.punct('(')?;
            self.punct(')')?;
            self.punct(';')?;
            if !self.buffers.contains_key(&name) {
                return Err(format!(
                    "`read_line` is given `{name}`, which no `let mut \
{name} = String::new();` declared"
                ));
            }
            let dst = self.fresh()?;
            self.out.push(RegOp::ReadStr { dst });
            self.buffers.insert(name, Some(dst));
            return Ok(());
        }

        // `let NAME: i32 = BUFFER.trim().parse().unwrap();` and
        // `let NAME = BUFFER.trim();` - THE PARSE, OR NOT.
        //
        // THE TYPE ANNOTATION IS WHAT DECIDES, which is what it does in Rust
        // too: `.parse()` is generic in its return type and `: i32` is how
        // the programmer says which. Without the annotation the binding is
        // the `&str` that `.trim()` returns, and reading an operator is
        // exactly that.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "let") {
            // `let NAME = EXPR;` - AN IMMUTABLE BINDING, which is the same
            // statement as the `let mut` above without the keyword. Added
            // with the assignment rather than after it: `let mut n = 0` and
            // `let n = 0` differing in whether they compile at all would be
            // an asymmetry in this front end and not in Rust.
            //
            // WHICH `let` THIS IS, decided before anything is consumed: the
            // read pipeline below is `= BUFFER.trim()`, so a `=` followed by
            // the name of a buffer this program declared and then a `.` is
            // that, and anything else is an expression.
            let pipeline = {
                let mut i = self.at + 2;
                if matches!(self.t.get(i), Some(Token::Punct(':'))) {
                    i += 2;
                }
                matches!(self.t.get(i), Some(Token::Punct('=')))
                    && matches!(self.t.get(i + 1), Some(Token::Word(b)) if self.buffers.contains_key(b))
                    && matches!(self.t.get(i + 2), Some(Token::Punct('.')))
            };
            if !pipeline {
                self.at += 1;
                let name = self.binding("`let`")?;
                self.punct('=')?;
                self.ops.clear();
                // `let xs = [3, 4];` - READ HERE AND NOT BY `expr`, because
                // what it produces is a run of registers and an address
                // rather than one value. See `array_literal`.
                if matches!(self.peek(), Some(Token::Punct('['))) {
                    let (dst, len) = self.array_literal(&name)?;
                    self.punct(';')?;
                    self.flush();
                    self.vars.insert(name.clone(), (dst, Ty::Int));
                    self.arrays.insert(name, len);
                    return Ok(());
                }
                let (src, ty) = self.expr()?;
                self.punct(';')?;
                let dst = self.fresh()?;
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                self.vars.insert(name, (dst, ty));
                return Ok(());
            }
            self.at += 1;
            let name = self.binding("`let`")?;
            let number = if matches!(self.peek(), Some(Token::Punct(':'))) {
                self.at += 1;
                self.word("i32")?;
                true
            } else {
                false
            };
            self.punct('=')?;
            let buffer = self.binding("this `let`")?;
            self.punct('.')?;
            self.word("trim")?;
            self.punct('(')?;
            self.punct(')')?;
            if number {
                self.punct('.')?;
                self.word("parse")?;
                self.punct('(')?;
                self.punct(')')?;
                self.punct('.')?;
                self.word("unwrap")?;
                self.punct('(')?;
                self.punct(')')?;
            }
            self.punct(';')?;
            let text = match self.buffers.get(&buffer).copied() {
                Some(Some(reg)) => reg,
                Some(None) => {
                    return Err(format!(
                        "`{buffer}` is used before anything was read into it"
                    ))
                }
                None => {
                    return Err(format!(
                        "`{buffer}` is not a buffer this program declared"
                    ))
                }
            };
            if number {
                // `.parse()` IS A STEP OF ITS OWN, because it is one in the
                // language: `read_line` gave text and this turns text into a
                // number. Lowering the read itself to `scanf("%d")` - which
                // is what this used to do - made a program reading into a
                // String look like one reading a number, and left no way to
                // read a word at all.
                let dst = self.fresh()?;
                self.out.push(RegOp::StrToInt { dst, src: text });
                self.vars.insert(name, (dst, Ty::Int));
            } else {
                self.vars.insert(name, (text, Ty::Str));
            }
            return Ok(());
        }

        // `NAME = EXPR;` - AN ASSIGNMENT, to a binding that was declared
        // `mut`. The variable's own register is written again and the name
        // keeps it; see [`crate::lowering::RegOp::Move`].
        if let Some(Token::Word(w)) = self.peek().cloned() {
            let known = self.vars.contains_key(&w) || self.declared.contains_key(&w);
            if known
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')))
                && !matches!(self.t.get(self.at + 2), Some(Token::Punct('=')))
            {
                if !self.mutable.contains(&w) {
                    return Err(format!(
                        "`{w}` is not declared `mut` and cannot be assigned to. Rust refuses that by name too - `cannot assign twice to immutable variable`"
                    ));
                }
                self.at += 2;
                self.ops.clear();
                let (src, ty) = self.expr()?;
                self.punct(';')?;
                // A BINDING WITH NO VALUE YET TAKES ITS TYPE FROM HERE, which
                // is Rust's own rule for `let mut n;`. One that already has a
                // type keeps it, and a second assignment of the other type is
                // refused.
                let dst = match self.declared.remove(&w) {
                    Some(dst) => dst,
                    None => {
                        let (dst, want) = self.vars[&w];
                        if ty != want {
                            return Err(format!(
                                "`{w}` holds a {} and is assigned a {}. Rust has no implicit conversion between them",
                                name_of(want),
                                name_of(ty)
                            ));
                        }
                        dst
                    }
                };
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                self.vars.insert(w, (dst, ty));
                return Ok(());
            }
        }
        self.println()
    }

    /// `#[NAME]`, `#[NAME(...)]` and the inner `#![...]`, as many as follow.
    ///
    /// ONLY THE LINT FAMILY IS READ, AND EVERY OTHER ATTRIBUTE IS REFUSED BY
    /// NAME. An attribute is not decoration: `#[cfg(unix)]` DELETES the item it
    /// is on when the predicate is false, `#[derive(Clone)]` WRITES an impl
    /// that was not in the file, `#[no_mangle]` changes the symbol the linker
    /// sees, and `#[inline]` asks an optimiser this tree has not got (G-16).
    /// Reading any of those as nothing would compile a different program from
    /// the one on the page - which is the one thing this chain of front ends
    /// will not do.
    ///
    /// WHY THE LINT FAMILY IS DIFFERENT, AND IT IS NOT A LOOPHOLE.
    /// `#[allow(unused)]` adjusts which DIAGNOSTICS a compiler emits; it
    /// changes no code, no symbol and no item. This compiler emits no
    /// diagnostics at all - G-37 of the register is exactly that - so there is
    /// nothing for the attribute to adjust and its honest effect here is
    /// nothing. That is a different statement from `-Wall` being accepted and
    /// ignored, which G-38 is about: that flag PROMISES warnings and gives
    /// none, where this one asks for fewer and there are none to begin with.
    fn attributes(&mut self) -> Result<(), String> {
        while matches!(self.peek(), Some(Token::Punct('#'))) {
            self.at += 1;
            // `#![...]` IS THE INNER FORM, which applies to the enclosing item
            // rather than the next one - the crate, at the top of a file, which
            // is where most of them are. The `!` is the same character
            // `println!` ends with and there is no ambiguity: this one follows
            // a `#`.
            if matches!(self.peek(), Some(Token::Punct('!'))) {
                self.at += 1;
            }
            self.punct('[')
                .map_err(|e| format!("`#` opens an attribute, and {e}"))?;
            let name = self.binding("an attribute")?;
            if !matches!(
                name.as_str(),
                "allow" | "deny" | "warn" | "forbid" | "expect"
            ) {
                return Err(format!(
                    "`#[{name}]` is not an attribute this front end reads. \
The lint family - `allow`, `deny`, `warn`, `forbid`, `expect` - changes which \
diagnostics a compiler emits and this one emits none, so reading those as \
nothing is honest. Every other attribute changes the program: `cfg` removes \
the item, `derive` writes an impl the file does not contain, `no_mangle` \
renames the symbol, `inline` asks for an optimiser. Skipping one would \
compile something other than what is written"
                ));
            }
            // THE ARGUMENT LIST, WHATEVER IS IN IT, read as balanced
            // parentheses. A lint name can be a path - `allow(clippy::all)` -
            // and what is inside has no meaning here beyond being matched, so
            // counting the brackets is the whole of the job.
            if matches!(self.peek(), Some(Token::Punct('('))) {
                let mut depth = 0i32;
                loop {
                    match self.peek() {
                        Some(Token::Punct('(')) => depth += 1,
                        Some(Token::Punct(')')) => depth -= 1,
                        None => {
                            return Err("an attribute's argument list is \
opened and never closed"
                                .into())
                        }
                        _ => {}
                    }
                    self.at += 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            self.punct(']')
                .map_err(|e| format!("an attribute is `#[...]`, and {e}"))?;
        }
        Ok(())
    }

    /// A name, or an error naming what wanted one.
    fn binding(&mut self, what: &str) -> Result<String, String> {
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

    /// `println!("TEXT {} TEXT", EXPR, ...);`
    fn println(&mut self) -> Result<(), String> {
        self.word("println")?;
        // THE `!` IS THE POINT. Without it this is a call to a function
        // called `println`, which Rust does not have, and the error should
        // say so rather than compiling something else.
        self.punct('!').map_err(|_| {
            "`println` without `!`. It is a macro, and a function of that \
name does not exist"
                .to_string()
        })?;
        self.punct('(')?;

        let template = match self.peek().cloned() {
            Some(Token::Str(s)) => {
                self.at += 1;
                s
            }
            other => {
                return Err(format!(
                    "`println!` wants a format literal first, found {}",
                    describe(other.as_ref())
                ))
            }
        };

        self.ops.clear();
        let mut args: Vec<(Reg, Ty)> = Vec::new();
        while matches!(self.peek(), Some(Token::Punct(','))) {
            self.at += 1;
            args.push(self.expr()?);
        }
        self.punct(')')?;
        self.punct(';')?;

        // THE FORMAT IS THE PROGRAMMER'S AND THE HOLES ARE COUNTED. A `{}`
        // with no argument, or an argument with no `{}`, is a compile error
        // in Rust and is one here.
        let holes = template.matches("{}").count();
        if holes != args.len() {
            return Err(format!(
                "the format has {holes} `{{}}` and {} argument(s) follow it. \
Rust checks this at compile time and so does this",
                args.len()
            ));
        }
        let mut format = String::new();
        let mut rest = template.as_str();
        for (_, ty) in &args {
            let at = rest.find("{}").expect("counted above");
            format.push_str(&rest[..at]);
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
            rest = &rest[at + 2..];
        }
        format.push_str(rest);
        // `println!` ends the line; `print!` would not, and this subset has
        // only the one.
        format.push('\n');

        self.out.push(RegOp::Str {
            dst: self.fmt,
            text: format,
        });
        self.flush();
        let mut call_args = vec![0u8];
        call_args.extend(args.iter().map(|(r, _)| *r));
        self.out.push(RegOp::Call {
            name: "printf".into(),
            args: call_args,
        });
        Ok(())
    }
}

/// Every `fn` the file declares, with its parameter types and its result.
///
/// A PASS OVER THE TOKENS AND NOT OVER THE SYNTAX TREE, because what it is
/// for is to exist before the first body is read: Rust puts no constraint on
/// the order of declarations, and the program G-10 asks for declares the
/// helper above `main`. Reading signatures as it went would have worked for
/// that file and refused the other arrangement, which is a rule the language
/// has not got.
///
/// THE DEPTH COUNT IS WHAT MAKES IT A TOP-LEVEL PASS. A `fn` nested inside
/// another function's body is legal Rust, and this subset has no way to
/// compile one - so it is left to the parser to refuse rather than collected
/// here as if it were a sibling.
fn signatures(t: &[Token]) -> Result<std::collections::BTreeMap<String, (Vec<Ty>, Ty)>, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < t.len() {
        match &t[i] {
            Token::Punct('{') => depth += 1,
            Token::Punct('}') => depth -= 1,
            Token::Word(w) if w == "fn" && depth == 0 => {
                let name = match t.get(i + 1) {
                    Some(Token::Word(n)) => n.clone(),
                    other => {
                        return Err(format!("`fn` wants a name, found {}", describe(other)))
                    }
                };
                i += 2;
                if !matches!(t.get(i), Some(Token::Punct('('))) {
                    return Err(format!(
                        "`fn {name}` wants `(`, found {}",
                        describe(t.get(i))
                    ));
                }
                i += 1;
                let mut params = Vec::new();
                while !matches!(t.get(i), Some(Token::Punct(')'))) {
                    if !params.is_empty() {
                        if !matches!(t.get(i), Some(Token::Punct(','))) {
                            return Err(format!(
                                "`fn {name}`'s parameters want `,`, found {}",
                                describe(t.get(i))
                            ));
                        }
                        i += 1;
                    }
                    // `NAME: TYPE`, and the name is the body's business.
                    if !matches!(t.get(i), Some(Token::Word(_))) {
                        return Err(format!(
                            "`fn {name}`'s parameter wants a name, found {}",
                            describe(t.get(i))
                        ));
                    }
                    i += 1;
                    if !matches!(t.get(i), Some(Token::Punct(':'))) {
                        return Err(format!(
                            "`fn {name}`'s parameter wants `:` and its type, found {}",
                            describe(t.get(i))
                        ));
                    }
                    i += 1;
                    let ty = match t.get(i) {
                        Some(Token::Word(w)) => type_named(w).ok_or_else(|| {
                            format!(
                                "`{w}` is not a type this reads. `i32`, `f64` and \
`String` are, and the rest are refused by name rather than read as the nearest \
one - a width or a borrow this form has no kind for"
                            )
                        })?,
                        other => {
                            return Err(format!(
                                "`fn {name}`'s parameter wants a type, found {}",
                                describe(other)
                            ))
                        }
                    };
                    i += 1;
                    params.push(ty);
                }
                i += 1;
                // `-> TYPE`, AND ITS ABSENCE MEANS `()`, which this subset
                // has no kind for: a function that hands nothing back cannot
                // be called from an expression, and an expression is the only
                // place these programs call anything.
                let ret = if matches!(t.get(i), Some(Token::Punct('-')))
                    && matches!(t.get(i + 1), Some(Token::Punct('>')))
                {
                    i += 2;
                    let ty = match t.get(i) {
                        Some(Token::Word(w)) => type_named(w).ok_or_else(|| {
                            format!("`{w}` is not a type this reads")
                        })?,
                        other => {
                            return Err(format!(
                                "`fn {name} ->` wants a type, found {}",
                                describe(other)
                            ))
                        }
                    };
                    i += 1;
                    ty
                } else if name == "main" {
                    // `fn main` HANDS BACK NOTHING AND IS NOT CALLED, so it
                    // is not in this table at all - the entry point is read
                    // by `compile` and the type below is never used.
                    Ty::Int
                } else {
                    return Err(format!(
                        "`fn {name}` declares no result. A function handing \
nothing back cannot be called from an expression, and an expression is the \
only place a program in this subset calls anything"
                    ));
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

/// Read a Rust file: every item in it, and nothing required of the whole.
///
/// ONE `fn main` AND AS MANY OTHER FUNCTIONS AS THE FILE DECLARES, IN ANY
/// ORDER. What used to be here read `fn main` and nothing else, which is the
/// whole of what G-10 of the register was about.
///
/// THE OTHER HALF OF WHAT `compile` USED TO BE - see
/// [`crate::lowering::RegisterReading`] for why the question was split. G-01
/// is measured here.
pub fn read(src: &str) -> Result<crate::lowering::RegisterReading, String> {
    let tokens = lex(src)?;
    let funcs = signatures(&tokens)?;
    let mut at = 0usize;
    let mut entry: Option<(Vec<RegOp>, usize)> = None;
    let mut others: Vec<crate::lowering::Func> = Vec::new();

    while at < tokens.len() {
        let mut r = reader(&tokens, at, &funcs, 0);
        // THE ATTRIBUTES AT THE TOP OF THE FILE AND ON EACH `fn`, before
        // anything else is read: `#![allow(...)]` applies to the crate and
        // `#[allow(...)]` to the item below it, and both are written here.
        // This is the position G-01 of the register is about - line 1 of
        // nearly every real `.rs`.
        r.attributes()?;
        r.word("fn")?;
        let name = match r.peek().cloned() {
            Some(Token::Word(w)) => {
                r.at += 1;
                w
            }
            other => {
                return Err(format!(
                    "`fn` wants a name, found {}",
                    describe(other.as_ref())
                ))
            }
        };
        if name == "main" {
            r.punct('(')?;
            r.punct(')')?;
            // ONE STATEMENT AT A TIME UNTIL `main` CLOSES, and a statement
            // may be a block: `statement` is a method on the reader rather
            // than this loop's body, because an `if` arm is a list of
            // statements and one of those can be another `if`.
            //
            // THE FORMAT STRING IS REUSED PER STATEMENT. The operations run
            // in order and each `Call` reads it immediately after the `Str`
            // that wrote it, so one slot serves every line; `fresh` starts
            // above it and the argument registers are never reused, which
            // keeps `check` able to say that nothing reads an unwritten
            // register.
            r.punct('{')?;
            // COUNTED, AND NOT MEASURED BY THE OPERATIONS THAT CAME OUT.
            // The gate above this one used to be `ops.is_empty()`, which
            // asks the same thing of a statement reader that always emits -
            // and `compile` now puts the question from outside, where it has
            // the reader no longer.
            let mut statements = 0usize;
            while !matches!(r.peek(), Some(Token::Punct('}'))) {
                if r.peek().is_none() {
                    return Err("the program ends inside `main`".into());
                }
                r.statement()?;
                statements += 1;
            }
            r.punct('}')?;
            at = r.at;
            let mut ops = r.out;
            ops.push(RegOp::Return { status: 0 });
            if entry.replace((ops, statements)).is_some() {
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
        // the body starts. So the reader is built with its format slot above
        // them and its names already bound.
        let params = want.len() as Reg;
        r = reader(&tokens, r.at, &funcs, params);
        r.punct('(')?;
        let mut i = 0usize;
        while !matches!(r.peek(), Some(Token::Punct(')'))) {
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
            r.punct(':')?;
            r.at += 1; // the type, already read by the first pass
            if r.vars.insert(pname.clone(), (i as Reg, want[i])).is_some() {
                return Err(format!("`{name}` declares two parameters called `{pname}`"));
            }
            i += 1;
        }
        r.punct(')')?;
        if matches!(r.peek(), Some(Token::Punct('-'))) {
            r.at += 2;
            r.at += 1; // the result type, already read by the first pass
        }
        r.func_body(ret)?;
        at = r.at;
        others.push(crate::lowering::Func {
            name: name.clone(),
            params,
            ops: r.out,
        });
    }

    Ok(crate::lowering::RegisterReading {
        entry,
        functions: others,
    })
}

/// Read a Rust file AND require a program of it.
///
/// The two requirements below are what tells this from [`read`], and both
/// are the ones this function has always made: a runtime needs something to
/// start, and a gate over what a program printed must not pass on a file
/// that prints nothing.
pub fn compile(src: &str) -> Result<RegisterProgram, String> {
    let file = read(src)?;
    let (ops, statements) = file.entry.ok_or(
        "this file declares no `fn main`, so there is nothing for a runtime to \
start",
    )?;
    if statements == 0 {
        return Err("`main` has no statements, so this program prints \
nothing and a gate over its output would pass on an empty file"
            .into());
    }
    Ok(RegisterProgram {
        name: "main".into(),
        ops,
        functions: file.functions,
    })
}

/// A reader over `t` from `at`, for a function with `params` parameters.
///
/// THE FORMAT SLOT SITS JUST ABOVE THE PARAMETERS and the first free register
/// above that. For `main` the parameters are none, so the format string is v0
/// and this is exactly what the three register-form front ends did before -
/// which is why the one-function programs come out byte for byte as they did.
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
        mutable: std::collections::BTreeSet::new(),
        declared: std::collections::BTreeMap::new(),
        buffers: std::collections::BTreeMap::new(),
        out: Vec::new(),
        labels: 0,
        fmt: params,
        funcs: funcs.clone(),
        arrays: std::collections::BTreeMap::new(),
    }
}

/// The program the Rust row of `tools/emitter.sh` compiles.
pub const DEMO: &str = "fn main() {\n    println!(\"librarian {}\", 3 + 4);\n}\n";

#[cfg(test)]
mod tests {
    use super::*;

    /// THE EVERYDAY OPERATORS, AND `if` AS AN EXPRESSION - which is why this
    /// row's Rust program looks different from the other six: the language
    /// has no ternary operator because this IS it.
    ///
    /// AND THE SHORT-CIRCUIT IS JUMPS HERE RATHER THAN AN OPERATION. The
    /// register form carries no `AndAlso`, so what this asserts is that the
    /// program `check` accepts came out - which is the thing that would be
    /// wrong if the destination were written after the first jump.
    #[test]
    fn the_everyday_operators_and_an_if_that_is_an_expression() {
        let p = compile(r#"fn main() {
    let n = if 3 < 4 && (3 & 1) == 1 { (3 | 4) + ((1 << 3) - 8) } else { 0 };
    println!("librarian {}", n);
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
        // THREE MOVES: one per arm of the `if`, and one more for the `let`
        // that binds its value. The two arms are what make the `if` an
        // expression rather than a statement, and they write the SAME
        // register - which is what makes the two paths one value as far as
        // everything after the branch is concerned.
        assert_eq!(
            p.ops.iter().filter(|o| matches!(o, RegOp::Move { .. })).count(),
            3,
            "{:?}",
            p.ops
        );
        // AND THE ANSWER IS NOT IN THE PROGRAM.
        assert!(!p.ops.iter().any(|o| matches!(o, RegOp::Int { value, .. } if *value == 7)));

        // AN `if` USED AS A VALUE NEEDS ITS `else`, which is Rust's rule: a
        // one-armed `if` has type `()` and there is nothing to bind.
        let e = compile("fn main() {
 let n = if 3 < 4 { 7 };
 println!(\"{}\", n);
}
")
            .expect_err("no else");
        assert!(e.contains("needs an `else`"), "{e}");

        // AND BOTH ARMS LEAVE THE SAME TYPE.
        let e = compile(
            "fn main() {
 let n = if 3 < 4 { 7 } else { \"a\" };
 println!(\"{}\", n);
}
",
        )
        .expect_err("two types");
        assert!(e.contains("incompatible types"), "{e}");
    }

    #[test]
    fn the_demo_compiles_and_the_format_comes_from_the_programmer() {
        let p = compile(DEMO).expect("the demo is in the subset");
        p.check().expect("balanced");
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Str { dst: 0, text } if text == "librarian %d\n")),
            "{:?}",
            p.ops
        );
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Add { .. })));
        assert!(!p.ops.iter().any(|o| matches!(o, RegOp::Int { value: 7, .. })));
    }

    /// THE BINDER'S OWN JOB HERE, and it is neither Java's nor Go's: match
    /// the format's holes against the argument list.
    #[test]
    fn a_format_with_the_wrong_number_of_holes_is_refused() {
        let e = compile("fn main() {\n    println!(\"a {} b {}\", 1);\n}\n")
            .expect_err("two holes, one argument");
        assert!(e.contains("2 `{}` and 1 argument"), "{e}");

        let e = compile("fn main() {\n    println!(\"a\", 1);\n}\n")
            .expect_err("no holes, one argument");
        assert!(e.contains("0 `{}` and 1 argument"), "{e}");

        compile("fn main() {\n    println!(\"a\");\n}\n").expect("none and none");
    }

    #[test]
    fn println_without_its_bang_is_refused_by_name() {
        let e = compile("fn main() {\n    println(\"a\");\n}\n")
            .expect_err("it is a macro");
        assert!(e.contains("does not exist"), "{e}");
    }

    /// `!` is Rust's and no other front end here declares it.
    #[test]
    fn the_attribute_sigil_belongs_to_this_language_alone() {
        // THIS TEST USED TO BE ABOUT `!` AND IS NOT ANY MORE. The bang was
        // Rust's alone while `println!` was the only thing using one; G-22
        // gave four of the other six `!=`, so four more lexers read the
        // character now and the old claim is simply false. What is still
        // Rust's alone here is `#`, the attribute sigil: Python's `#` opens
        // a comment and never reaches a parser, and no other front end
        // declares it.
        lex("#[allow(unused)]").expect("Rust has it");
        crate::go::lex("#[allow(unused)]").expect_err("Go does not");
        crate::java::lex("#[allow(unused)]").expect_err("Java does not");
        crate::arkts::lex("#[allow(unused)]").expect_err("ArkTS does not");
        // And the bang is four languages' now, which is what changed.
        lex("a!").expect("Rust has it");
        crate::go::lex("a != b").expect("Go's inequality");
        crate::java::lex("a != b").expect("Java's inequality");
    }

    #[test]
    fn a_rust_program_is_not_a_go_one() {
        crate::go::compile(DEMO).expect_err("a Rust macro is not Go");
        compile(crate::go::DEMO).expect_err("a Go package is not Rust");
    }

    /// THE READ GIVES TEXT AND `.parse()` MAKES IT A NUMBER, which is two
    /// steps in Rust and is now two operations here. It used to be one: a
    /// `read_line` into a `String` lowered straight to `scanf("%d")`, so a
    /// program reading text looked like one reading a number and there was no
    /// way to read a word at all.
    #[test]
    fn a_read_is_text_and_the_parse_is_a_step_of_its_own() {
        let p = compile(
            "fn main() {\n let mut s = String::new();\n \
std::io::stdin().read_line(&mut s).unwrap();\n let n: i32 = \
s.trim().parse().unwrap();\n println!(\"{}\", n);\n}\n",
        )
        .expect("the three-statement read");
        p.check().expect("every operand is written before it is read");
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::ReadStr { .. })), "{:?}", p.ops);
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::StrToInt { .. })), "{:?}", p.ops);
        assert!(
            !p.ops.iter().any(|o| matches!(o, RegOp::ReadInt { .. })),
            "a `read_line` is not a numeric read: {:?}",
            p.ops
        );

        // WITHOUT THE TYPE ANNOTATION the binding is the `&str` that `.trim()`
        // returns, which is what reading an operator is - and no conversion
        // is emitted.
        let p = compile(
            "fn main() {\n let mut s = String::new();\n \
std::io::stdin().read_line(&mut s).unwrap();\n let op = s.trim();\n \
println!(\"{}\", op);\n}\n",
        )
        .expect("a word");
        assert!(!p.ops.iter().any(|o| matches!(o, RegOp::StrToInt { .. })), "{:?}", p.ops);
    }

    /// A BRANCH IS LABELS AND JUMPS HERE, which is what the register form
    /// is - against the stack form, where the arms live inside the operation.
    #[test]
    fn a_chain_of_conditions_becomes_labels_and_jumps_that_hold_together() {
        let p = compile(
            "fn main() {\n let mut s = String::new();\n \
std::io::stdin().read_line(&mut s).unwrap();\n let op = s.trim();\n \
if op == \"+\" {\n println!(\"a\");\n } else if op == \"-\" {\n \
println!(\"b\");\n } else {\n println!(\"c\");\n }\n}\n",
        )
        .expect("a chain");
        // `check` IS THE ASSERTION THAT MATTERS: it refuses a register
        // written only on a path a jump can skip, and every format string
        // here is written inside an arm.
        p.check().expect("no arm reads what another arm wrote");
        assert_eq!(
            p.ops.iter().filter(|o| matches!(o, RegOp::EqStr { .. })).count(),
            2,
            "{:?}",
            p.ops
        );
        let labels: Vec<u32> = p
            .ops
            .iter()
            .filter_map(|o| match o {
                RegOp::Label(n) => Some(*n),
                _ => None,
            })
            .collect();
        assert_eq!(labels.len(), 4, "two branches, two labels each: {labels:?}");
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), labels.len(), "a label is reused: {labels:?}");
    }

    #[test]
    fn anything_outside_the_subset_is_refused_and_says_what_it_found() {
        // A FUNCTION HANDING NOTHING BACK IS THE REFUSAL NOW, and it used
        // to be `expected `main``: this file reads as many declarations as
        // it has, so `fn other` is no longer the wrong NAME - it is a
        // function with no result, which this subset has no kind for and
        // nowhere to call from. Rust itself takes the file and fails at the
        // link with `main function not found`, so the refusal is a narrowing
        // and says which one it is.
        let e = compile("fn other() { println!(\"a\"); }").expect_err("no result");
        assert!(e.contains("declares no result"), "{e}");
        // AND A FILE WITH A DECLARATION AND NO `main` IS STILL REFUSED, by
        // the thing that is actually missing.
        let e = compile("fn seven() -> i32 { 3 + 4 }").expect_err("no main");
        assert!(e.contains("no `fn main`"), "{e}");
        let e = compile("fn main() { println!(\"{}\", \"a\" + \"b\"); }")
            .expect_err("string addition");
        assert!(e.contains("two integers"), "{e}");
        // And in the format position the parser objects earlier, which is a
        // different refusal and also right.
        let e = compile("fn main() { println!(\"a\" + \"b\"); }")
            .expect_err("the format literal stands alone");
        assert!(e.contains("expected `)`"), "{e}");
        let e = compile("fn main() { println!(1); }").expect_err("no format literal");
        assert!(e.contains("format literal first"), "{e}");
    }

    /// `#` IS THE CHARACTER G-01 OF THE REGISTER NAMED, and the lexer stopped
    /// on it - so a file whose first line was an attribute got no further than
    /// its first line.
    ///
    /// WHAT IS ASSERTED IS THE SPLIT, not that attributes are swallowed: the
    /// lint family is read because it changes diagnostics this compiler does
    /// not emit, and every other attribute is refused BY NAME because it
    /// changes the program.
    #[test]
    fn the_lint_attributes_are_read_and_every_other_one_is_refused_by_name() {
        let p = compile(
            "#[allow(unused)]\nfn main() {\n    println!(\"librarian {}\", 3 + 4);\n}\n",
        )
        .expect("an attribute on the function");
        p.check().expect("balanced");
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Add { .. })),
            "the attribute swallowed the program: {:?}",
            p.ops
        );

        // THE INNER FORM, at the top of the file, which is where most of them
        // are - and several of them, which is also ordinary.
        compile(
            "#![allow(dead_code)]\n#![deny(clippy::all)]\n#[warn(unused)]\nfn main() {\n    println!(\"a\");\n}\n",
        )
        .expect("inner and outer, and a path inside the parentheses");

        // ON A STATEMENT, which Rust allows too.
        compile("fn main() {\n    #[allow(unused)]\n    let n = 1;\n    println!(\"{}\", n);\n}\n")
            .expect("an attribute on a statement");

        // AND THE ONES THAT CHANGE THE PROGRAM ARE NAMED. Each of these would
        // be silent if it were skipped, and each would compile something other
        // than the file.
        for attribute in ["cfg(unix)", "derive(Clone)", "no_mangle", "inline"] {
            let e = compile(&format!(
                "#[{attribute}]\nfn main() {{\n    println!(\"a\");\n}}\n"
            ))
            .expect_err("that one changes the program");
            assert!(
                e.contains("is not an attribute this front end reads"),
                "{attribute}: {e}"
            );
        }

        // AN UNCLOSED ATTRIBUTE IS REFUSED rather than read to the end of the
        // file.
        let e = compile("#[allow(unused]\nfn main() { println!(\"a\"); }\n")
            .expect_err("the bracket never closes");
        assert!(e.contains("never closed") || e.contains("`#[...]`"), "{e}");
    }

    /// AN ASSIGNMENT WRITES THE VARIABLE'S OWN REGISTER, and a binding
    /// without `mut` refuses one by name - which is Rust's rule and not this
    /// subset's convenience.
    #[test]
    fn an_assignment_writes_the_binding_and_an_immutable_one_refuses() {
        let p = compile("fn main() {\n    let mut n;\n    n = 3 + 4;\n    println!(\"librarian {}\", n);\n}\n")
            .expect("`let mut n;` then an assignment");
        p.check().expect("every operand is written before it is read");
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Move { .. })),
            "the assignment emitted no write: {:?}",
            p.ops
        );
        assert!(
            !p.ops.iter().any(|o| matches!(o, RegOp::Int { value: 7, .. })),
            "the answer is in the program rather than computed by it"
        );

        // `let mut n = 0;` as well, which is the form this row's own sentence
        // quoted as the refusal.
        compile("fn main() {\n    let mut n = 0;\n    n = 3 + 4;\n    println!(\"librarian {}\", n);\n}\n")
            .expect("a mutable binding with an initialiser");

        let e = compile("fn main() {\n    let n = 0;\n    n = 3 + 4;\n    println!(\"librarian {}\", n);\n}\n")
            .expect_err("no `mut`");
        assert!(e.contains("not declared `mut`"), "{e}");
    }
}
