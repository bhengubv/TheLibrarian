//! A Swift front end: source in, the register form out.
//!
//! ## What makes this row Swift rather than Go
//!
//! Swift's `print` puts a SEPARATOR between its arguments - a single space
//! by default - and ends with a terminator. Go's builtin does not. So
//! `print("librarian", 3 + 4)` produces `librarian 7` in Swift and
//! `librarian7` in Go, from the same characters, and this front end builds
//! the format that Swift's rule gives.
//!
//! That is the third different binder over a one-line program:
//! [`crate::java`] decides what `+` means, [`crate::go`] refuses to mix the
//! operand types, [`crate::rustfe`] matches a format against its arguments,
//! and this one applies a separator the language documents. None of them is
//! a rename of another.
//!
//! ## Top level, with no function around it
//!
//! A Swift file called `main.swift` runs its top-level statements. There is
//! no `func main`, no `package`, no class - which is why this parser starts
//! at a statement where every other one here starts at a declaration.
//!
//! ## What it does not read
//!
//! String interpolation - `"\(x)"` - which is how a Swift programmer would
//! actually write this. The lexer resolves escapes as it goes and `\(` is
//! not one, so it is refused by name rather than read as a literal
//! backslash. Supporting it means an expression inside a literal, which is
//! a lexer that calls the parser, and this subset has not earned that.
//!
//! ```text
//! print(EXPR, EXPR, ...)
//! ```

use crate::lowering::{Reg, RegOp, RegisterProgram};
use crate::tokens::{describe, Token};

/// The punctuation a Swift program in this subset uses.
///
/// `{` and `}` arrived with `if`, which is the first thing here with a body.
/// `:`, `>` AND `@` ARRIVED WITH THE DECLARATION. `:` separates a
/// parameter from its type and labels an argument at the call, `>` is the
/// second half of `->`, and `@` is the attribute sigil - which is the
/// character G-02 and G-09 of the register both stopped on, and the reason
/// Swift was the last of the seven still being refused by its lexer.
/// `[` AND `]` ARRIVED WITH THE ARRAY. Swift writes a literal `[3, 4]` and
/// indexes `xs[0]`, the same two characters in both places, and G-11 of the
/// register stopped on the opening one.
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
pub const PUNCT: &str = "{}()[]+-*/%&|^<>=!:;,.@?~";

/// THE ESCAPES Swift HAS, and no others.
///
/// Swift's set. `\u` IS ALWAYS BRACED here - `\u{{1F600}}` - and never four bare
/// digits, which is the form Java and ArkTS use;
/// [`crate::tokens::escape_at`] reads whichever the file wrote, and a Swift
/// file cannot write the other one.
///
/// AND `'` IS NOT A SWIFT CHARACTER AT ALL, which is why the dialect below
/// says [`crate::tokens::Quotes::None`]: `swiftc` refuses `'a'` and tells the
/// programmer to use double quotes. A lexer that read it as a character
/// literal - or as a string, as Python's does - would accept a file no Swift
/// compiler takes.
pub const ESCAPES: &str = "ntr\"'\\0u";

/// Turn Swift source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    crate::tokens::lex_dialect(
        src,
        &crate::tokens::Dialect {
            punct: PUNCT,
            escapes: ESCAPES,
            quotes: crate::tokens::Quotes::None,
            comments: crate::tokens::Comments::Slashes,
            layout: crate::tokens::Layout::Braces,
        },
    )
    .map(|(t, _)| t)
}

/// What Swift's `print` puts between its arguments unless told otherwise.
pub const SEPARATOR: &str = " ";

/// And what it ends with.
pub const TERMINATOR: &str = "\n";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
    /// A `Double`.
    ///
    /// SWIFT PROMOTES NOTHING EITHER, and says so more loudly than Rust
    /// does: `3 + 3.5` is `binary operator '+' cannot be applied to operands
    /// of type 'Int' and 'Double'` there. So a mixed operation is refused
    /// here, and `Double(n)` is how the language writes the conversion.
    Float,
}

/// What a type is called in a message. Two of them, which is what this subset
/// has.
fn name_of(t: Ty) -> &'static str {
    match t {
        Ty::Int => "number",
        Ty::Str => "string",
        Ty::Float => "Double",
    }
}

struct Reader<'a> {
    t: &'a [Token],
    at: usize,
    ops: Vec<RegOp>,
    next: Reg,
    /// Which register holds each binding, and what it holds. The register form
    /// has no named locals because its registers ARE the locals, so a front
    /// end over it only has to remember which is which.
    vars: std::collections::BTreeMap<String, (Reg, Ty)>,
    /// Which of them a `var` made. SWIFT'S `let` IS A CONSTANT, and assigning
    /// to one is an error the language gives by name - so this front end has
    /// to know which keyword bound a name rather than treating both as
    /// storage. Without this the mutable keyword would just be a spelling of
    /// the immutable one, which is the kind of quiet difference this tree
    /// refuses.
    mutable: std::collections::BTreeSet<String>,
    /// The program, which statements append to.
    out: Vec<RegOp>,
    /// The next unused label number.
    labels: u32,
    /// Where this function's format string goes. v0 at the top level, and
    /// above the parameters inside a function - see [`crate::rustfe`], which
    /// has the same field for the same collision.
    fmt: Reg,
    /// Every function this file declares: each parameter's LABEL and type,
    /// and what it hands back.
    ///
    /// THE LABEL IS PART OF THE SIGNATURE IN THIS LANGUAGE AND IN NO OTHER
    /// ONE HERE. Swift calls `seven(n: 3)` and not `seven(3)` - the
    /// parameter's name is written at every call unless the declaration says
    /// `_` - so a front end that took the arguments positionally would
    /// accept a program `swiftc` refuses and refuse the one it accepts.
    funcs: std::collections::BTreeMap<String, (Vec<(String, Ty)>, Ty)>,
    /// HOW LONG EACH ARRAY IS, by the name bound to it.
    ///
    /// SWIFT'S ARRAY IS A GROWING VALUE and this one is a fixed run of
    /// registers, which is the narrowing G-11 leaves in place: `append`,
    /// `count`, a slice and a variable index are all refused by name. The
    /// length is kept here so a constant index can be checked in Swift's
    /// terms - `xs[2]` on an array of two is an index out of range there, at
    /// run time, and there is no run time here to raise it in.
    arrays: std::collections::BTreeMap<String, usize>,
}

/// The type a Swift type name means here, or nothing for one outside the set.
fn type_named(w: &str) -> Option<Ty> {
    match w {
        "Int" => Some(Ty::Int),
        "Double" => Some(Ty::Float),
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
Swift traps on an out-of-range index at run time; this form has no trap to reach, so the \
index has to be one that can be checked here",
                    describe(other.as_ref())
                ))
            }
        };
        let len = *self.arrays.get(name).ok_or_else(|| {
            format!("`{name}` is indexed and is not an array this program bound")
        })?;
        if at >= len {
            return Err(format!(
                "`{name}[{at}]` and `{name}` holds {len}"
            ));
        }
        Ok(at)
    }

    /// `[3, 4]` - the elements into a run of registers, then their address.
    ///
    /// THE RUN IS RESERVED BEFORE THE ELEMENTS ARE READ, so an element whose
    /// expression needs registers of its own gets them above the array rather
    /// than inside it. See [`crate::rustfe`], which reserves it the same way
    /// for the same reason.
    fn array_literal(&mut self, name: &str) -> Result<(Reg, usize), String> {
        self.punct('[')?;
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
                    "`let {name} = []`. Swift cannot infer the element type of an empty \
literal either, and this form has no length to give it"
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
                    "`{name}`'s literal holds {}. This form has an array of numbers and no other",
                    name_of(ty)
                ));
            }
            self.ops.push(RegOp::Move {
                dst: base + k as Reg,
                src,
            });
        }
        self.punct(']')?;
        let dst = self.fresh()?;
        self.ops.push(RegOp::Array { dst, base, len });
        Ok((dst, len))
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
            // `Double(EXPR)`, AN INITIALISER AND NOT A CAST. Swift has no
            // cast syntax for numbers at all - no `(Double) n` and no
            // `n as Double`, since `as` there is for types that are already
            // related - so the only spelling is a call on the type.
            Some(Token::Word(w)) if w == "Double" => {
                self.at += 1;
                self.punct('(')?;
                let (src, ty) = self.expr()?;
                self.punct(')')?;
                let dst = self.fresh()?;
                match ty {
                    Ty::Float => self.ops.push(RegOp::Move { dst, src }),
                    Ty::Int => self.ops.push(RegOp::IntToFloat { dst, src }),
                    Ty::Str => {
                        return Err("`Double(` round a string PARSES it and returns `Double?` \
in Swift, which is a different operation from a conversion between numbers and one this \
subset has nothing to hold".into())
                    }
                }
                Ok((dst, Ty::Float))
            }
            Some(Token::Str(text)) => {
                self.at += 1;
                let dst = self.fresh()?;
                self.ops.push(RegOp::Str { dst, text });
                Ok((dst, Ty::Str))
            }
            // `Int(readLine()!)!`, WHICH IS HOW SWIFT READS A NUMBER.
            //
            // Both `!` marks are required and neither is decoration:
            // `readLine()` returns `String?` because standard input can end,
            // and `Int(_:)` returns `Int?` because the text may not be a
            // number. A Swift programmer unwraps both, and a program that
            // left either out would not compile in Swift either.
            //
            // WHAT HAPPENS WHEN THE INPUT IS NOT A NUMBER IS NOT WHAT SWIFT
            // DOES. Swift traps on unwrapping nil; this lowers to `scanf`,
            // which leaves the value zero. Said rather than hidden: matching
            // it needs a branch, and the register form has none.
            // `readLine()!` ON ITS OWN, WHICH IS A LINE OF TEXT. One `!`
            // and not two: there is no `Int(_:)` round it to unwrap, and
            // what comes back is the `String` an operator is.
            Some(Token::Word(w)) if w == "readLine" => {
                self.at += 1;
                self.punct('(')?;
                self.punct(')')?;
                self.punct('!')?;
                let dst = self.fresh()?;
                self.ops.push(RegOp::ReadStr { dst });
                Ok((dst, Ty::Str))
            }
            Some(Token::Word(w)) if w == "Int" => {
                self.at += 1;
                self.punct('(')?;
                match self.peek().cloned() {
                    Some(Token::Word(r)) if r == "readLine" => {
                        self.at += 1;
                        self.punct('(')?;
                        self.punct(')')?;
                        self.punct('!')?;
                    }
                    // `Int(d)` ON A Double, WHICH TRUNCATES TOWARD ZERO.
                    // Swift's own rule - `Int(3.9)` is 3 - and it TRAPS for a
                    // value outside `Int`'s range rather than being
                    // undefined, which `cvttsd2si` does not do. Said rather
                    // than hidden; this row's programs are in range.
                    //
                    // AND IT RETURNS `Int` AND NOT `Int?`, unlike the one
                    // round `readLine()!` above - which is why there is no
                    // `!` after this form and there is after that one. A
                    // conversion from a Double cannot fail; a parse can.
                    _ if !matches!(self.peek(), Some(Token::Word(r)) if r == "readLine") => {
                        let (src, ty) = self.expr()?;
                        self.punct(')')?;
                        let dst = self.fresh()?;
                        match ty {
                            Ty::Int => self.ops.push(RegOp::Move { dst, src }),
                            Ty::Float => self.ops.push(RegOp::FloatToInt { dst, src }),
                            Ty::Str => {
                                return Err("`Int(` round a string PARSES it and returns \
`Int?`, which needs the `!` this form has nothing to unwrap with".into())
                            }
                        }
                        return Ok((dst, Ty::Int));
                    }
                    other => {
                        return Err(format!(
                            "`Int(` is read only round `readLine()!` here, and \
found {}. Converting anything else needs the rest of Swift's initialisers",
                            describe(other.as_ref())
                        ))
                    }
                }
                self.punct(')')?;
                self.punct('!')?;
                let dst = self.fresh()?;
                self.ops.push(RegOp::ReadInt { dst });
                Ok((dst, Ty::Int))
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
            // AN ARRAY WITH NOTHING AFTER IT. Swift prints one, compares two
            // and asks for `.count`; this form has no operation over a whole
            // array, so it says so here rather than handing an address to
            // something that wants a number.
            Some(Token::Word(w)) if self.arrays.contains_key(&w) => Err(format!(
                "`{w}` is an array and this subset has nothing that takes a whole one - no \
`count`, no slice, no printing it. Index it: `{w}[0]`"
            )),
            Some(Token::Word(w)) if self.vars.contains_key(&w) => {
                self.at += 1;
                Ok(self.vars[&w])
            }
            // A CALL, WITH THE ARGUMENT LABELS SWIFT REQUIRES.
            Some(Token::Word(w)) if self.funcs.contains_key(&w) => {
                self.at += 1;
                let (want, ret) = self.funcs[&w].clone();
                self.punct('(')?;
                let mut args = Vec::new();
                while !matches!(self.peek(), Some(Token::Punct(')'))) {
                    if !args.is_empty() {
                        self.punct(',')?;
                    }
                    let at = args.len();
                    let (label, ty) = match want.get(at) {
                        Some(p) => p.clone(),
                        None => {
                            return Err(format!(
                                "`{w}` takes {} argument(s) and is given more",
                                want.len()
                            ))
                        }
                    };
                    match self.peek().cloned() {
                        Some(Token::Word(l)) if l == label => {
                            self.at += 1;
                            self.punct(':')?;
                        }
                        other => {
                            return Err(format!(
                                "`{w}`'s argument {} wants the label `{label}:`, \
found {}. Swift writes the label at every call unless the declaration says \
`_`",
                                at + 1,
                                describe(other.as_ref())
                            ))
                        }
                    }
                    let (r, got) = self.expr()?;
                    if got != ty {
                        return Err(format!(
                            "`{w}`'s parameter `{label}` wants {} and is given {}",
                            name_of(ty),
                            name_of(got)
                        ));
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
    /// 24 where Swift gets 17 - and both numbers look like answers.
    /// `<<`, which in Swift binds TIGHTER THAN `*`.
    ///
    /// AND THAT IS SWIFT'S OWN ARRANGEMENT RATHER THAN A CHOICE HERE. The
    /// operators in this language are library declarations with a named
    /// precedence group each, and `<<` is in `BitwiseShiftPrecedence`, which
    /// sits above `MultiplicationPrecedence`. Nothing else in these ten
    /// languages puts it there: C, Java, Python and ArkTS put `<<` between
    /// `+` and the comparisons, and Go puts it with `*`. Three different
    /// answers for `a << b * c`, and Swift's is `(a << b) * c`.
    fn shift(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.primary()?;
        while matches!(self.peek(), Some(Token::Punct('<')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('<')))
        {
            self.at += 2;
            let (b, tb) = self.primary()?;
            self.ints(ta, tb)?;
            let dst = self.fresh()?;
            self.ops.push(RegOp::Shl { dst, a, b });
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// `*`, `/` and `&` - Swift's `MultiplicationPrecedence` group, which
    /// the bitwise and belongs to here as it does in Go.
    fn term(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.shift()?;
        loop {
            let which = match self.peek() {
                Some(Token::Punct('*')) => '*',
                Some(Token::Punct('/')) => '/',
                Some(Token::Punct('&'))
                    if !matches!(self.t.get(self.at + 1), Some(Token::Punct('&'))) =>
                {
                    '&'
                }
                _ => break,
            };
            self.at += 1;
            let (b, tb) = self.shift()?;
            if ta == Ty::Float && tb == Ty::Float {
                let dst = self.fresh()?;
                self.ops.push(match which {
                    '*' => RegOp::MulF { dst, a, b },
                    '/' => RegOp::DivF { dst, a, b },
                    // `&` ON TWO Doubles IS NOT AN OPERATOR SWIFT HAS, and
                    // there is no bitwise anything on a floating-point type
                    // there, so this is a refusal rather than a bit pattern.
                    _ => {
                        return Err("`&` on two `Double`s, which Swift has no operator for \
either - the bitwise operators are on the integer types".into())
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
        // AN `Int` BESIDE A `Double` GETS ITS OWN MESSAGE, because it is the
        // one pair a programmer writes BY ACCIDENT and expects to work: every
        // other language in this tree except Rust and Go promotes it. Swift
        // does not, and its own error names the two types and nothing else,
        // so this names them and the conversion that fixes it.
        if (ta == Ty::Int && tb == Ty::Float) || (ta == Ty::Float && tb == Ty::Int) {
            return Err("an operator is given an `Int` and a `Double`. Swift \
has NO implicit conversion between numeric types - not even the widening one \
Java does - so this does not compile there either. Write `Double(n)` round \
the integer, which is the conversion Swift itself asks for"
                .into());
        }
        if ta != tb || ta == Ty::Str {
            return Err("`+` on anything but two numbers of the same type. \
Swift joins two strings with `+` and that needs a call this subset does not \
make, and it refuses to mix a string with a number as Go does"
                .into());
        }
        Ok(())
    }

    /// `+`, `-` and `|` - Swift's `AdditionPrecedence` group.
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
                        return Err("`|` on two `Double`s, which Swift has no operator for \
either".into())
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

    /// `==` or `<` - Swift's `ComparisonPrecedence` group, and at most one.
    ///
    /// SWIFT REFUSES A CHAIN ITSELF: the group is declared `associativity:
    /// none`, so `a < b < c` does not compile there at all - which is the
    /// cleanest of the seven answers to that question and the one this copies.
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
                format!("a comparison here is `A == B`, and {e}")
            })?;
        }
        let (b, tb) = self.additive()?;
        if !equals {
            self.ints(ta, tb)?;
            let dst = self.fresh()?;
            self.ops.push(RegOp::Lt { dst, a, b });
            if matches!(self.peek(), Some(Token::Punct('<'))) {
                return Err("two `<` in a row round three operands. Swift's \
comparison operators are declared with no associativity, so this does not \
compile there either - it is refused rather than read left to right"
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
            return Err("`==` is given something that is not a string. This subset compares text and nothing else"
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
    /// The register form carries no short-circuit operation because its
    /// control flow IS labels and jumps; the stack form has one because its
    /// control flow is structured. The destination is written before the
    /// first jump, or [`RegisterProgram::check`] refuses it as written only
    /// on a path a jump can skip - see [`crate::go::Reader::expr`], where the
    /// same three paragraphs are set down at length.
    fn expr(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.comparison()?;
        while matches!(self.peek(), Some(Token::Punct('&')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('&')))
        {
            self.at += 2;
            if ta != Ty::Int {
                return Err("the left side of `&&` is not a truth value. \
Swift has no conversion to `Bool`, so this does not compile there either"
                    .into());
            }
            let dst = self.fresh()?;
            let end = self.label();
            self.flush();
            self.out.push(RegOp::Int { dst, value: 0 });
            self.out.push(RegOp::JumpIfZero { cond: a, to: end });
            let (b, tb) = self.comparison()?;
            if tb != Ty::Int {
                return Err("the right side of `&&` is not a truth value".into());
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

    /// What an `if` or a `while` tests, left in a register.
    ///
    /// ANY EXPRESSION THAT LEAVES A TRUTH VALUE, which is Swift's rule and
    /// wider than what this read before G-22: one `==` and nothing else.
    ///
    /// `==` COMPARES TEXT IN SWIFT, which it does in Rust, Kotlin and Python
    /// and does NOT in Java - where it compares references and
    /// [`crate::java`] refuses it by name. The same two characters, and three
    /// different answers about what they mean.
    fn condition(&mut self) -> Result<Reg, String> {
        self.ops.clear();
        let (a, ta) = self.expr()?;
        if ta != Ty::Int {
            return Err("a condition leaves a string and the test wants a \
`Bool`. Swift has no conversion from one to the other, so this does not \
compile there either"
                .into());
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
    /// NO PARENTHESES ROUND THE CONDITION, which is Swift's rule as it is
    /// Rust's and Go's, and not Java's or Kotlin's.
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
    /// NO PARENTHESES, as with the `if` above: Swift's own compiler warns
    /// about them.
    ///
    /// THE CONDITION IS EMITTED BELOW THE LABEL, which is what makes it part
    /// of every round rather than a test of what the variable held before the
    /// loop. `repeat { } while` is the other way round and a different
    /// keyword; this is not it.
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

    /// One statement: a binding, an `if`, a `while`, an assignment or a
    /// `print`.
    /// `@discardableResult` and nothing else, read and then ignored.
    ///
    /// THE LINE THIS DRAWS IS WHAT THE ATTRIBUTE CHANGES. Swift's `@` goes on
    /// a declaration and most of them change the program:
    /// `@main` names the entry point, `@objc` changes how a symbol is
    /// emitted, `@inlinable` publishes a body across a module boundary.
    /// `@discardableResult` changes ONE thing - whether the compiler warns
    /// when a caller throws the result away - and this compiler emits no
    /// diagnostics at all, which is G-37 of the register. So it is read, and
    /// every other attribute is refused BY NAME rather than skipped: an
    /// attribute read past is a program compiled under a rule nobody applied.
    fn attribute(&mut self) -> Result<(), String> {
        while matches!(self.peek(), Some(Token::Punct('@'))) {
            self.at += 1;
            match self.peek().cloned() {
                Some(Token::Word(w)) if w == "discardableResult" => {
                    self.at += 1;
                }
                Some(Token::Word(w)) => {
                    return Err(format!(
                        "`@{w}` is an attribute this does not read. \
`@discardableResult` is, because all it changes is a diagnostic and this \
compiler emits none; the rest change the program - `@main` names the entry \
point, `@objc` changes how a symbol is emitted - and reading past one would \
compile under a rule nobody applied"
                    ))
                }
                other => {
                    return Err(format!(
                        "`@` wants an attribute's name, found {}",
                        describe(other.as_ref())
                    ))
                }
            }
        }
        Ok(())
    }

    /// The body of a function that hands a value back.
    ///
    /// `return EXPR` IS REQUIRED HERE AND SWIFT ALLOWS IT TO BE LEFT OUT in a
    /// function whose body is a single expression - a rule it gained in 5.1.
    /// It is not read, and that is a narrowing said out loud rather than
    /// hidden: telling the two apart means knowing whether what follows the
    /// brace is the WHOLE body, which is a second parse of the same tokens
    /// for a spelling no program in this subset uses. `swiftc` accepts both;
    /// this accepts one and names the other.
    fn func_body(&mut self, ret: Ty) -> Result<(), String> {
        self.punct('{')?;
        loop {
            match self.peek() {
                None => return Err("the program ends inside a function".into()),
                Some(Token::Punct('}')) => {
                    return Err("a function declaring a result ends without \
handing one back. Swift refuses that too - `missing return in a function \
expected to return 'Int'`"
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
        if matches!(self.peek(), Some(Token::Word(w)) if w == "while") {
            return self.while_statement();
        }
        // A BINDING OR A PRINT. `let NAME = EXPR` binds; anything else has to
        // be a `print`, and says so if it is not.
        //
        // THE OPERATIONS GO STRAIGHT INTO THE PROGRAM, not into a per-
        // statement buffer: a binding's value has to still be in its register
        // when a later statement reads it, so a binding is part of the
        // program's sequence rather than part of one line's call.
        let binding = match self.peek() {
            Some(Token::Word(w)) if w == "let" => Some(false),
            Some(Token::Word(w)) if w == "var" => Some(true),
            _ => None,
        };
        if let Some(is_var) = binding {
            let keyword = if is_var { "var" } else { "let" };
            self.at += 1;
            let name = match self.peek().cloned() {
                Some(Token::Word(n)) => {
                    self.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`{keyword}` wants a name, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            self.punct('=')?;
            self.ops.clear();
            // `let xs = [3, 4]`, WHICH BINDS A LENGTH AS WELL AS A REGISTER.
            if matches!(self.peek(), Some(Token::Punct('['))) {
                let (dst, len) = self.array_literal(&name)?;
                self.flush();
                if is_var {
                    self.mutable.insert(name.clone());
                }
                self.vars.insert(name.clone(), (dst, Ty::Int));
                self.arrays.insert(name, len);
                return Ok(());
            }
            let value = self.expr()?;
            self.flush();
            if is_var {
                self.mutable.insert(name.clone());
            }
            self.vars.insert(name, value);
            return Ok(());
        }
        // `NAME = EXPR` - AN ASSIGNMENT. The register the binding was given is
        // written again and the name keeps it, which is what the statement
        // means in the language; see [`crate::lowering::RegOp::Move`] for why
        // pointing the name at a new register instead is wrong as soon as
        // there is a branch.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if self.vars.contains_key(&w)
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')))
                && !matches!(self.t.get(self.at + 2), Some(Token::Punct('=')))
            {
                // A `let` IS A CONSTANT AND SWIFT SAYS SO BY NAME. Refusing
                // here rather than writing the register is the difference
                // between reading Swift and reading something that looks like
                // it: `swiftc` answers `cannot assign to value: 'n' is a 'let'
                // constant`.
                if !self.mutable.contains(&w) {
                    return Err(format!(
                        "`{w}` is a `let` constant and cannot be assigned to. Swift refuses that too - `var` is the mutable binding"
                    ));
                }
                self.at += 2;
                let (dst, want) = self.vars[&w];
                self.ops.clear();
                let (src, ty) = self.expr()?;
                if ty != want {
                    return Err(format!(
                        "`{w}` holds a {} and is assigned a {}. Swift has no implicit conversion between them",
                        name_of(want),
                        name_of(ty)
                    ));
                }
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                return Ok(());
            }
        }
        self.word("print")?;
        self.punct('(')?;
        self.ops.clear();
        let mut args: Vec<(Reg, Ty)> = Vec::new();
        loop {
            args.push(self.expr()?);
            if matches!(self.peek(), Some(Token::Punct(','))) {
                self.at += 1;
                continue;
            }
            break;
        }
        self.punct(')')?;

        // THE SEPARATOR IS THE LANGUAGE'S, and it is what tells this row from
        // Go's: the same two arguments print as `librarian 7` here and
        // `librarian7` there.
        let mut format = String::new();
        for (i, (_, ty)) in args.iter().enumerate() {
            if i > 0 {
                format.push_str(SEPARATOR);
            }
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
        }
        format.push_str(TERMINATOR);

        self.out.push(RegOp::Str {
            dst: self.fmt,
            text: format,
        });
        self.flush();
        let mut call_args = vec![self.fmt];
        call_args.extend(args.iter().map(|(r, _)| *r));
        self.out.push(RegOp::Call {
            name: "printf".into(),
            args: call_args,
        });
        Ok(())
    }
}

/// Every `func` the file declares, with its parameter labels and types and
/// its result.
///
/// A PASS OVER THE TOKENS BEFORE ANY BODY IS READ, for the reason
/// [`crate::rustfe::signatures`] gives: Swift puts no constraint on the order
/// either, and a file may call a function declared below the call.
fn signatures(
    t: &[Token],
) -> Result<std::collections::BTreeMap<String, (Vec<(String, Ty)>, Ty)>, String> {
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
                let mut params: Vec<(String, Ty)> = Vec::new();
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
                    let label = match t.get(i) {
                        Some(Token::Word(l)) => l.clone(),
                        other => {
                            return Err(format!(
                                "`func {name}`'s parameter wants a name, found {}",
                                describe(other)
                            ))
                        }
                    };
                    i += 1;
                    if !matches!(t.get(i), Some(Token::Punct(':'))) {
                        return Err(format!(
                            "`func {name}`'s parameter wants `:` and its type, found {}",
                            describe(t.get(i))
                        ));
                    }
                    i += 1;
                    let ty = match t.get(i) {
                        Some(Token::Word(w)) => type_named(w).ok_or_else(|| {
                            format!(
                                "`{w}` is not a type this reads. `Int`, `Double` \
and `String` are, and the rest are refused by name rather than read as the \
nearest one"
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
                    params.push((label, ty));
                }
                i += 1;
                // `-> TYPE`. A `func` with no arrow hands back `Void`, which
                // this subset has no kind for and no place to call from: an
                // expression is the only place these programs call anything.
                if !(matches!(t.get(i), Some(Token::Punct('-')))
                    && matches!(t.get(i + 1), Some(Token::Punct('>'))))
                {
                    return Err(format!(
                        "`func {name}` declares no result. A function handing \
back `Void` cannot be called from an expression, and an expression is the only \
place a program in this subset calls anything"
                    ));
                }
                i += 2;
                let ret = match t.get(i) {
                    Some(Token::Word(w)) => type_named(w)
                        .ok_or_else(|| format!("`{w}` is not a type this reads"))?,
                    other => {
                        return Err(format!(
                            "`func {name} ->` wants a type, found {}",
                            describe(other)
                        ))
                    }
                };
                i += 1;
                if out.insert(name.clone(), (params, ret)).is_some() {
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

/// Read a Swift file: every top-level statement and every declaration in it,
/// and nothing required of the whole.
///
/// TOP-LEVEL STATEMENTS AND AS MANY `func` DECLARATIONS AS THE FILE HAS. A
/// Swift file called `main.swift` runs its top-level statements, which is why
/// there is no `func main` here and why a declaration sits AMONG the
/// statements rather than above them - the two are interleaved in the
/// language, and the entry point's reader has to survive a declaration in the
/// middle of it.
///
/// THE OTHER HALF OF WHAT `compile` USED TO BE - see
/// [`crate::lowering::RegisterReading`] for why the question was split. G-02
/// is measured here.
pub fn read(src: &str) -> Result<crate::lowering::RegisterReading, String> {
    let tokens = lex(src)?;
    let funcs = signatures(&tokens)?;
    let mut top = reader(&tokens, 0, &funcs, 0);
    let mut others: Vec<crate::lowering::Func> = Vec::new();
    // COUNTED WHERE THEY ARE READ. The gate that used to stand at the foot
    // of this function asked `ops.is_empty()`, and `compile` now asks it
    // from outside, where it has this reader no longer.
    let mut statements = 0usize;

    // ONE STATEMENT OR ONE DECLARATION AT A TIME, and `statement` is a method
    // on the reader rather than this loop's body: an `if` arm is a list of
    // statements and one of those can be another `if`.
    //
    // THE FORMAT IS REUSED PER STATEMENT: the operations run in order and
    // each call reads it straight after the `Str` that wrote it, so one slot
    // serves every line while the argument registers stay distinct.
    while top.at < tokens.len() {
        let is_decl = matches!(top.peek(), Some(Token::Punct('@')))
            || matches!(top.peek(), Some(Token::Word(w)) if w == "func");
        if !is_decl {
            top.statement()?;
            statements += 1;
            continue;
        }
        let mut r = reader(&tokens, top.at, &funcs, 0);
        r.attribute()?;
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
        r.punct('(')?;
        for (i, (label, ty)) in want.iter().enumerate() {
            if i > 0 {
                r.punct(',')?;
            }
            r.at += 2; // the label and its colon, read by the first pass
            r.at += 1; // and its type
            if r.vars.insert(label.clone(), (i as Reg, *ty)).is_some() {
                return Err(format!(
                    "`{name}` declares two parameters called `{label}`"
                ));
            }
        }
        r.punct(')')?;
        r.at += 2; // `->`
        r.at += 1; // and the result type
        r.func_body(ret)?;
        top.at = r.at;
        others.push(crate::lowering::Func {
            name,
            params,
            ops: r.out,
        });
    }

    let mut ops = top.out;
    ops.push(RegOp::Return { status: 0 });

    // ALWAYS `Some`, UNLIKE THE OTHER SIX, and that is Swift: a file's top
    // level IS the entry point, so there is no file of this language that
    // declares none. The statement count is what tells an empty one apart.
    Ok(crate::lowering::RegisterReading {
        entry: Some((ops, statements)),
        functions: others,
    })
}

/// Read a Swift file AND require a program of it.
///
/// The one requirement below is what tells this from [`read`], and it is the
/// one this function has always made: a gate over what a program printed
/// must not pass on a file that prints nothing.
pub fn compile(src: &str) -> Result<RegisterProgram, String> {
    let file = read(src)?;
    let (ops, statements) = file
        .entry
        .ok_or("a Swift file's top level is its entry point, so this cannot happen")?;
    if statements == 0 {
        return Err("the program has no statements, so it prints nothing and \
a gate over its output would pass on an empty file"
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
    funcs: &std::collections::BTreeMap<String, (Vec<(String, Ty)>, Ty)>,
    params: Reg,
) -> Reader<'a> {
    Reader {
        t,
        at,
        ops: Vec::new(),
        next: params + 1,
        vars: std::collections::BTreeMap::new(),
        mutable: std::collections::BTreeSet::new(),
        out: Vec::new(),
        labels: 0,
        fmt: params,
        funcs: funcs.clone(),
        arrays: std::collections::BTreeMap::new(),
    }
}

/// The program the Swift row of `tools/emitter.sh` compiles.
///
/// No trailing space in the string: Swift's separator supplies it, which is
/// the whole difference from the Go row.
pub const DEMO: &str = "print(\"librarian\", 3 + 4)\n";

#[cfg(test)]
mod tests {
    use super::*;

    /// THE EVERYDAY OPERATORS, IN SWIFT'S PRECEDENCE GROUPS - and `<<` is in
    /// `BitwiseShiftPrecedence`, which binds TIGHTER THAN `*`. Nothing else
    /// in these ten languages puts it there.
    #[test]
    fn the_everyday_operators_read_in_swifts_precedence_groups() {
        let p = compile(r#"var n = 0
if 3 < 4 && (3 & 1) == 1 {
    n = (3 | 4) + ((1 << 3) - 8)
}
print("librarian", n)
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

        // `1 << 2 * 3` IS `(1 << 2) * 3` IN SWIFT, which is 12, where every
        // other language here reads `1 << (2 * 3)` and gets 64. The operation
        // order is what says which was read.
        let p = compile("let n = 1 << 2 * 3
print(\"librarian\", n)
")
            .expect("a shift beside a multiplication");
        let order: Vec<String> = p.ops.iter().map(|o| format!("{o:?}")).collect();
        let shl = order.iter().position(|o| o.starts_with("Shl")).expect("a shift");
        let mul = order.iter().position(|o| o.starts_with("Mul")).expect("a product");
        assert!(shl < mul, "the multiplication bound tighter: {order:?}");
    }

    #[test]
    fn the_demo_compiles_and_the_separator_is_the_languages() {
        let p = compile(DEMO).expect("the demo is in the subset");
        p.check().expect("balanced");
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Str { dst: 0, text } if text == "%s %d\n")),
            "the separator is missing: {:?}",
            p.ops
        );
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Add { .. })));
    }

    /// THE SAME TWO ARGUMENTS, TWO LANGUAGES, TWO ANSWERS. Swift puts a
    /// space between them and Go does not.
    #[test]
    fn swift_separates_its_arguments_where_go_does_not() {
        let s = compile("print(\"a\", 1)").expect("swift");
        let g = crate::go::compile("package main\nfunc main() { print(\"a\", 1) }")
            .expect("go");
        let fmt = |p: &RegisterProgram| {
            p.ops
                .iter()
                .find_map(|o| match o {
                    RegOp::Str { dst: 0, text } => Some(text.clone()),
                    _ => None,
                })
                .expect("a format")
        };
        assert_eq!(fmt(&s), "%s %d\n");
        assert_eq!(fmt(&g), "%s%d\n");
        assert_ne!(fmt(&s), fmt(&g), "the two rows would be one question");
    }

    /// Interpolation is how a Swift programmer would write this, and it is
    /// refused by name rather than read as something else.
    #[test]
    fn interpolation_is_refused_rather_than_misread() {
        let e = compile("print(\"librarian \\(3 + 4)\")")
            .expect_err("interpolation is not in the subset");
        assert!(e.contains("not an escape this reads"), "{e}");
    }

    #[test]
    fn a_swift_program_is_not_a_go_or_rust_one() {
        crate::go::compile(DEMO).expect_err("no package clause");
        crate::rustfe::compile(DEMO).expect_err("no fn main");
        compile(crate::rustfe::DEMO).expect_err("a macro is not a statement");
    }

    /// ONE `!` READS A LINE AND TWO READ A NUMBER, which is Swift's own
    /// rule about what may be nil rather than a spelling this subset chose.
    #[test]
    fn one_unwrap_is_a_line_and_two_is_a_number() {
        let word = compile("let op = readLine()!\nprint(op)\n").expect("a line");
        assert!(word.ops.iter().any(|o| matches!(o, RegOp::ReadStr { .. })), "{:?}", word.ops);
        let number = compile("let n = Int(readLine()!)!\nprint(n)\n").expect("a number");
        assert!(number.ops.iter().any(|o| matches!(o, RegOp::ReadInt { .. })), "{:?}", number.ops);
    }

    /// A chain of conditions becomes labels and jumps, and every register an
    /// arm reads is written where that arm can see it.
    #[test]
    fn a_chain_of_conditions_holds_together() {
        let p = compile(
            "let op = readLine()!\nif op == \"+\" {\n print(\"a\")\n} else if \
op == \"-\" {\n print(\"b\")\n} else {\n print(\"c\")\n}\n",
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
    }

    #[test]
    fn anything_outside_the_subset_is_refused_and_says_what_it_found() {
        // TWO STATEMENTS NOW COMPILE, and this assertion used to be that
        // they could not. A test of a limit has to go when the limit does,
        // or the suite is asserting the absence of work that is finished.
        let two = compile("print(\"a\")\nprint(\"b\")").expect("two statements");
        assert_eq!(
            two.ops
                .iter()
                .filter(|o| matches!(o, RegOp::Call { .. }))
                .count(),
            2,
            "two statements have to become two calls: {:?}",
            two.ops
        );
        let e = compile("puts(\"a\")").expect_err("not `print`");
        assert!(e.contains("expected `print`"), "{e}");
        let e = compile("print(\"a\" + \"b\")").expect_err("string addition");
        assert!(e.contains("two numbers of the same type"), "{e}");
        // AND AN `Int` BESIDE A `Double` GETS THE OTHER MESSAGE, which is
        // the pair a Swift programmer actually writes by mistake.
        let e = compile("let d = 3.5\nprint(d + 1)").expect_err("Swift promotes nothing");
        assert!(e.contains("`Int` and a `Double`"), "{e}");
        assert!(e.contains("Double(n)"), "the conversion has to be named: {e}");
    }

    /// `var` IS THE MUTABLE BINDING AND `let` IS A CONSTANT, which is the
    /// difference `swiftc` reports by name and this one does too.
    #[test]
    fn an_assignment_writes_the_binding_and_a_let_constant_refuses() {
        let p = compile("var n = 0\nn = 3 + 4\nprint(\"librarian\", n)\n")
            .expect("a `var` and an assignment");
        p.check().expect("every operand is written before it is read");
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Move { .. })),
            "the assignment emitted no write: {:?}",
            p.ops
        );

        let e = compile("let n = 0\nn = 3 + 4\nprint(\"librarian\", n)\n")
            .expect_err("a `let` is a constant");
        assert!(e.contains("constant"), "{e}");
    }
}
