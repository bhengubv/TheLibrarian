//! A Kotlin front end: source in, the stack form out.
//!
//! The same destination as [`crate::java`] - [`crate::lowering::StackProgram`],
//! encoded by [`crate::jvm`] - and a different language in front of it. That
//! is the whole shape of this pair, and it is why `tools/emitter.sh` keeps
//! two rows for one encoder: `kotlinc` and `javac` stop at the same bytecode,
//! so what tells the two rows apart is which language was read, not what came
//! out.
//!
//! ## The lexer is Java's, and that is reuse rather than a shortcut
//!
//! Over this subset the token grammar is identical: identifiers, integer and
//! string literals, and the same punctuation. A second copy would be a second
//! thing to keep in step for no difference in behaviour.
//!
//! What is NOT shared is the parser, which is where the two languages
//! actually differ here:
//!
//! ```text
//! Java      public class NAME { public static void main(String[] a) { ... } }
//! Kotlin    fun main() { ... }
//! ```
//!
//! A Kotlin program has no class around it, its entry point is a top-level
//! function, `println` is a top-level function rather than a method on a
//! stream, and statements are ended by a line break rather than by a
//! semicolon. Each of those is a thing this parser does and Java's does not.
//!
//! Real Kotlin's lexer does diverge - string templates put expressions
//! inside literals, and `$name` interpolates - and this subset has neither,
//! so the shared lexer is honest for what it covers and would not be for
//! more.
//!
//! ## What it accepts
//!
//! ```text
//! fun main() {
//!     println(EXPR)
//! }
//! ```
//!
//! where EXPR is string and integer literals joined by `+`, with
//! parentheses. Anything else is refused by name.

use crate::lowering::{Caught, Op, StackProgram};
use crate::tokens::{describe, Token};

/// The punctuation a Kotlin program in this subset uses. No `[`, `]` or `;`
/// in the grammar above, and a semicolon is accepted where Java requires
/// one - which is the difference the parser leans on.
///
/// `:` IS THE TYPE ANNOTATION, and it is the character G-05 of the gap
/// register named. Kotlin infers a local's type from its initialiser, so a
/// program CAN leave it out - and real Kotlin writes it anyway, on the
/// declarations where it matters and on plenty where it does not, which is
/// why the lexer stopping on it stopped most files.
/// `[` AND `]` ARRIVED WITH THE ARRAY, and ONLY FOR THE INDEX. Kotlin has
/// no bracket literal at all - `intArrayOf(3, 4)` is a function call, which
/// is the one language among the seven where making an array and reading one
/// share no syntax. G-11 of the register stopped on the opening bracket.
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
pub const PUNCT: &str = "{}()[]+-*/%&|^<>=!:;,.@?";

/// THE ESCAPES Kotlin HAS, and no others.
///
/// Kotlin's set, and the one language here with `\$` in it: a bare `$` opens a
/// template in a Kotlin string, so the escape is how a program writes the
/// character itself. NO `\0`, NO `\f`, NO `\x`: `kotlinc` refuses all three,
/// and Java - the language it compiles alongside - has the first two.
pub const ESCAPES: &str = "tbnr'\"\\$u";

/// Kotlin's dialect.
fn dialect() -> crate::tokens::Dialect<'static> {
    crate::tokens::Dialect {
        punct: PUNCT,
        escapes: ESCAPES,
        quotes: crate::tokens::Quotes::Char,
        comments: crate::tokens::Comments::Slashes,
        layout: crate::tokens::Layout::Braces,
    }
}

/// Turn Kotlin source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    crate::tokens::lex_dialect(src, &dialect()).map(|(t, _)| t)
}

/// What an expression evaluates to. The same two as Java's, for the same
/// reason: `+` is addition or concatenation and only the types say which.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
    /// A `Double`.
    Float,
}

/// What a type is called in a message.
fn name_of(t: Ty) -> &'static str {
    match t {
        Ty::Float => "Double",
        Ty::Int => "number",
        Ty::Str => "string",
    }
}

struct Reader<'a> {
    t: &'a [Token],
    /// The source line each of `t` was written on, same index, same length.
    ///
    /// THE SAME SHAPE THE JAVA FRONT END USES, and for the same reason: both
    /// feed [`crate::jvm`], which writes a `LineNumberTable` from the
    /// [`Op::Line`] markers a statement puts in front of its operations.
    lines: &'a [u32],
    at: usize,
    ops: Vec<Op>,
    /// What each `val` holds.
    vars: std::collections::BTreeMap<String, Ty>,
    /// Which of them a `var` made, so a `val` can be refused by name when
    /// something assigns to it.
    mutable: std::collections::BTreeSet<String>,
    /// Every function this file declares, with its parameter names and types
    /// and what it hands back.
    ///
    /// COLLECTED BEFORE ANY BODY IS READ. Kotlin puts no order on top-level
    /// declarations, so a one-pass reader would be inventing a rule the
    /// language has not got.
    funcs: std::collections::BTreeMap<String, (Vec<(String, Ty)>, Ty)>,
    /// HOW LONG EACH ARRAY IS, by the name bound to it.
    ///
    /// AN `IntArray` CARRIES ITS SIZE AT RUN TIME and this one does not,
    /// which is the narrowing G-11 leaves in place: `xs.size`, `IntArray(n)`,
    /// `for (v in xs)` and a variable index are all refused by name. The
    /// length is kept here so a constant index can be checked where it is
    /// written - Kotlin throws `ArrayIndexOutOfBoundsException` at run time,
    /// and there is no run time here to throw in.
    ///
    /// SEPARATE FROM `vars` AND NOT A `Ty`, for the reason [`crate::java`]
    /// gives: the kind comes from the stack form, and the length is the one
    /// thing it does not keep by name.
    arrays: std::collections::BTreeMap<String, usize>,
}

/// The type a Kotlin type name means here, or nothing for one outside the
/// set.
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

    /// The source line the next token was written on, or 0 past the end.
    fn line(&self) -> u32 {
        self.lines.get(self.at).copied().unwrap_or(0)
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
Kotlin throws `ArrayIndexOutOfBoundsException` at run time; this form has \
nothing to throw with, so the index has to be one that can be checked here",
                    describe(other.as_ref())
                ))
            }
        };
        let len = self.arrays[name];
        if at >= len {
            return Err(format!(
                "`{name}[{at}]` and `{name}` holds {len}. Kotlin would throw \
`ArrayIndexOutOfBoundsException` here; this is the same answer, earlier"
            ));
        }
        Ok(at)
    }

    /// `intArrayOf(3, 4)` - the elements, each stored into the array by its
    /// index. The name is already read; the `intArrayOf` is not.
    ///
    /// THE ARRAY IS MADE AND STORED FIRST and the elements written into it
    /// afterwards, which is what the stack form can express - see
    /// [`crate::java`], which builds its literal the same way for the same
    /// reason.
    fn array_literal(&mut self, name: &str) -> Result<usize, String> {
        self.punct('(')?;
        let mut items: Vec<Vec<Op>> = Vec::new();
        loop {
            if matches!(self.peek(), Some(Token::Punct(')'))) {
                break;
            }
            if !items.is_empty() {
                self.punct(',')?;
                if matches!(self.peek(), Some(Token::Punct(')'))) {
                    // A TRAILING COMMA IS KOTLIN'S OWN, and newer than most
                    // of this language: the compiler took it in 1.4.
                    break;
                }
            }
            let mark = self.ops.len();
            let t = self.expr()?;
            if t != Ty::Int {
                return Err(format!(
                    "`intArrayOf` is given a {} for `{name}`, and it takes \
`Int`",
                    name_of(t)
                ));
            }
            items.push(self.ops.split_off(mark));
        }
        self.punct(')')?;
        if items.is_empty() {
            return Err(format!(
                "`val {name} = intArrayOf()`. Kotlin takes an array of \
nothing and this form has no length to give it"
            ));
        }
        let len = items.len();
        self.ops.push(Op::NewArray { len });
        self.ops.push(Op::Store(name.to_string()));
        for (at, ops) in items.into_iter().enumerate() {
            self.ops.extend(ops);
            self.ops.push(Op::SetIndexOf {
                name: name.to_string(),
                at,
            });
        }
        Ok(len)
    }

    fn primary(&mut self) -> Result<Ty, String> {
        // `readLine()!!.toInt()`, WHICH IS HOW KOTLIN READS A NUMBER. The
        // `!!` is not decoration: `readLine()` returns `String?` because
        // standard input can end, and Kotlin will not let you call `toInt`
        // on it until you have said what should happen - `!!` says "throw".
        if matches!(self.peek(), Some(Token::Word(w)) if w == "readLine") {
            self.at += 1;
            self.punct('(')?;
            self.punct(')')?;
            self.punct('!')?;
            self.punct('!')?;
            // `.toInt()` IS OPTIONAL, AND WHAT IT CHANGES IS THE TYPE. With
            // it the line becomes a number; without it the line IS the
            // value, which is what reading an operator wants. Kotlin says
            // the same thing: `readLine()!!` is a `String` and `.toInt()` is
            // a method on it.
            if matches!(self.peek(), Some(Token::Punct('.'))) {
                self.at += 1;
                self.word("toInt")?;
                self.punct('(')?;
                self.punct(')')?;
                self.ops.push(Op::ReadInt);
                return Ok(Ty::Int);
            }
            self.ops.push(Op::ReadStr);
            return Ok(Ty::Str);
        }
        // A CALL ON A FUNCTION THIS FILE DECLARES.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if let Some((want, ret)) = self.funcs.get(&w).cloned() {
                self.at += 1;
                self.punct('(')?;
                let mut given = 0usize;
                while !matches!(self.peek(), Some(Token::Punct(')'))) {
                    if given > 0 {
                        self.punct(',')?;
                    }
                    let ty = self.expr()?;
                    match want.get(given) {
                        Some((_, k)) if *k == ty => {}
                        Some((pname, k)) => {
                            return Err(format!(
                                "`{w}`'s parameter `{pname}` wants {} and is \
given {}",
                                name_of(*k),
                                name_of(ty)
                            ))
                        }
                        None => {
                            return Err(format!(
                                "`{w}` takes {} argument(s) and is given more",
                                want.len()
                            ))
                        }
                    }
                    given += 1;
                }
                self.punct(')')?;
                if given != want.len() {
                    return Err(format!(
                        "`{w}` takes {} argument(s) and is given {given}",
                        want.len()
                    ));
                }
                self.ops.push(Op::CallHere {
                    name: w,
                    args: given,
                });
                return Ok(ret);
            }
        }
        // `xs[0]`, AND `xs` ON ITS OWN REFUSED. An array's name is not in
        // `vars`, so neither reaches the plain load below; what this arm adds
        // is the message, since `xs` alone would otherwise be read as a name
        // the program never declared.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if self.arrays.contains_key(&w) {
                if !matches!(self.t.get(self.at + 1), Some(Token::Punct('['))) {
                    return Err(format!(
                        "`{w}` is an array and this subset has nothing that takes a whole \
one - no `{w}.size`, no `joinToString`, no `for (v in {w})`. Index it: `{w}[0]`"
                    ));
                }
                self.at += 2;
                let at = self.index(&w)?;
                self.punct(']')?;
                self.ops.push(Op::IndexOf { name: w, at });
                return Ok(Ty::Int);
            }
        }
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if let Some(ty) = self.vars.get(&w).copied() {
                self.at += 1;
                self.ops.push(Op::Load(w));
                // `d.toInt()` AND `n.toDouble()`, WHICH ARE METHODS AND NOT
                // CASTS. Kotlin has no cast syntax for numbers at all - there
                // is no `(int) d` there, and no implicit conversion either, so
                // the conversion functions on `Number` are the ONLY way the
                // language writes this. Two languages over one encoder, and
                // this is where they look least alike.
                return self.conversion(ty);
            }
        }
        match self.peek().cloned() {
            Some(Token::Int(v)) => {
                self.at += 1;
                self.ops.push(Op::Int(v));
                Ok(Ty::Int)
            }
            Some(Token::Float(v)) => {
                self.at += 1;
                self.ops.push(Op::Float(v));
                self.conversion(Ty::Float)
            }
            Some(Token::Str(s)) => {
                self.at += 1;
                self.ops.push(Op::Str(s));
                Ok(Ty::Str)
            }
            Some(Token::Punct('(')) => {
                self.at += 1;
                let t = self.expr()?;
                self.punct(')')?;
                Ok(t)
            }
            other => Err(format!(
                "expected a literal or `(`, found {}. This front end reads \
literals and `+` and nothing else",
                describe(other.as_ref())
            )),
        }
    }

    /// `.toInt()` or `.toDouble()` on the value just produced, if one
    /// follows.
    ///
    /// A LOOP, because `n.toDouble().toInt()` is two calls and Kotlin reads
    /// them left to right - and a single `if` would leave the second `.`
    /// where an operator is expected, with an error about a dot rather than
    /// about a method.
    ///
    /// ONLY THESE TWO NAMES. `toLong`, `toFloat`, `toByte` and the rest are
    /// real methods on `Number` and this form has no kind for any of them, so
    /// they are refused BY NAME rather than read as the nearest one: reading
    /// `toFloat` as `toDouble` would change the precision of every arithmetic
    /// operation after it, which no output of these programs would show.
    fn conversion(&mut self, mut ty: Ty) -> Result<Ty, String> {
        while matches!(self.peek(), Some(Token::Punct('.'))) {
            // A METHOD ON A STRING IS LEFT WHERE IT WAS. `op.equals("+")` is
            // Java's spelling of `==` and the equality rung refuses it by
            // name and says what to write instead; a loop that consumed the
            // `.` here would answer that program with a sentence about
            // numeric conversions, which is true of nothing the programmer
            // typed. The two conversions this reads are both on numbers, so
            // nothing is lost by stopping.
            if ty == Ty::Str {
                break;
            }
            let name = match self.t.get(self.at + 1) {
                Some(Token::Word(m)) if m == "toInt" => Ty::Int,
                Some(Token::Word(m)) if m == "toDouble" => Ty::Float,
                Some(Token::Word(m)) => {
                    return Err(format!(
                        "`.{m}` is not a method this reads. `toInt` and `toDouble` are the \
two conversions this subset has, and reading another as the nearest of them would change the \
number"
                    ))
                }
                other => return Err(format!("expected a method name after `.`, found {}", describe(other))),
            };
            self.at += 2;
            self.punct('(')?;
            self.punct(')')?;
            ty = match (ty, name) {
                (Ty::Int, Ty::Int) | (Ty::Float, Ty::Float) => ty,
                (Ty::Float, Ty::Int) => {
                    self.ops.push(Op::FloatToInt);
                    Ty::Int
                }
                (Ty::Int, Ty::Float) => {
                    self.ops.push(Op::IntToFloat);
                    Ty::Float
                }
                // A STRING NEVER REACHES HERE any more - the loop above
                // stops on one - and `String.toInt()` in Kotlin PARSES
                // rather than converts, which is a different operation and
                // one this subset has nothing for. Kept as the refusal it
                // was rather than deleted, because the loop's `break` is
                // what makes it dead and a narrower `break` would wake it.
                (Ty::Str, want) => {
                    return Err(format!(
                        "`.{}` is called on a string. Kotlin's `String.toInt()` PARSES, \
which is a different operation from a conversion between numbers, and this subset has no \
parse",
                        if want == Ty::Int { "toInt" } else { "toDouble" }
                    ))
                }
                (_, Ty::Str) => unreachable!("only two method names are read"),
            };
        }
        Ok(ty)
    }

    /// Make both operands Doubles when one of them is.
    ///
    /// KOTLIN PROMOTES IN AN EXPRESSION AND NOWHERE ELSE, which is the
    /// difference from Java worth setting down: `3 + 3.5` compiles there -
    /// `Int.plus(Double)` is a real overload returning Double - and
    /// `val d: Double = 7` does NOT, because Kotlin has no implicit widening
    /// in an assignment. So this is called from the arithmetic and not from
    /// the declaration, where Java calls it from both.
    fn promote(&mut self, left: Ty, right: Ty, mark: usize) -> Option<Ty> {
        match (left, right) {
            (Ty::Float, Ty::Float) => Some(Ty::Float),
            (Ty::Float, Ty::Int) => {
                self.ops.push(Op::IntToFloat);
                Some(Ty::Float)
            }
            // THE OPERAND UNDERNEATH CANNOT BE CONVERTED WHERE IT LIES, so
            // the conversion goes back to where it was produced - the same
            // trap the string concatenation below has, and the same answer.
            (Ty::Int, Ty::Float) => {
                self.ops.insert(mark, Op::IntToFloat);
                Some(Ty::Float)
            }
            _ => None,
        }
    }

    /// `*` and `/`, which bind tighter than `+` and `-`.
    ///
    /// Integers only. Kotlin's `/` on two Ints is integer division, the same
    /// as Java's, and the two share a JVM encoder below this - but the
    /// REFUSAL is this language's, and the row is about Kotlin.
    fn term(&mut self) -> Result<Ty, String> {
        let mut left = self.primary()?;
        loop {
            let star = match self.peek() {
                Some(Token::Punct('*')) => true,
                Some(Token::Punct('/')) => false,
                _ => break,
            };
            self.at += 1;
            let mark = self.ops.len();
            let right = self.primary()?;
            if let Some(Ty::Float) = self.promote(left, right, mark) {
                self.ops.push(if star { Op::MulFloat } else { Op::DivFloat });
                left = Ty::Float;
                continue;
            }
            if left != Ty::Int || right != Ty::Int {
                return Err("`*` or `/` is given something that is not an \
integer. Kotlin overloads `+` for strings and neither of these"
                    .into());
            }
            self.ops.push(if star { Op::MulInt } else { Op::DivInt });
            left = Ty::Int;
        }
        Ok(left)
    }

    /// `+` and `-`, the loosest arithmetic and no longer the top.
    ///
    /// FOUR RUNGS SIT ABOVE THIS SINCE G-22, in Kotlin's own order: `&&`,
    /// then `==`, then `<`, then the INFIX FUNCTIONS `and`, `or` and `shl`.
    /// That last rung is the one worth knowing about - a named infix function
    /// binds TIGHTER than a comparison in Kotlin and looser than `+`, so
    /// `3 and 1 == 1` means `(3 and 1) == 1` where the same characters in
    /// Java mean `3 & (1 == 1)` and do not compile. Two languages, one
    /// encoder, opposite answers.
    fn additive(&mut self) -> Result<Ty, String> {
        let mut left = self.term()?;
        loop {
            let plus = match self.peek() {
                Some(Token::Punct('+')) => true,
                Some(Token::Punct('-')) => false,
                _ => break,
            };
            self.at += 1;
            // WHERE THE RIGHT OPERAND'S OPERATIONS BEGIN, because a
            // conversion belonging to the LEFT one is inserted before them
            // and the right may be any number of operations. Counting back
            // from the end assumed it was exactly one, which `1 + ("a" +
            // "b")` is not.
            let mark = self.ops.len();
            let right = self.term()?;
            if !plus {
                if let Some(Ty::Float) = self.promote(left, right, mark) {
                    self.ops.push(Op::SubFloat);
                    left = Ty::Float;
                    continue;
                }
                if left != Ty::Int || right != Ty::Int {
                    return Err("`-` is given something that is not an \
integer. Kotlin does not subtract strings"
                        .into());
                }
                self.ops.push(Op::SubInt);
                left = Ty::Int;
                continue;
            }
            left = match (left, right) {
                (Ty::Int, Ty::Int) => {
                    self.ops.push(Op::AddInt);
                    Ty::Int
                }
                (Ty::Float, Ty::Float) | (Ty::Float, Ty::Int) | (Ty::Int, Ty::Float) => {
                    self.promote(left, right, mark)
                        .expect("one of the two is a Double");
                    self.ops.push(Op::AddFloat);
                    Ty::Float
                }
                // `"x" + d` IS `"x7.0"` IN KOTLIN, the same text Java gives,
                // because both go through `String.valueOf(double)` on the
                // platform underneath. The Ark machine prints `7` for the
                // same value, which is why the operation promises this
                // machine's text rather than one spelling.
                (Ty::Str, Ty::Float) => {
                    self.ops.push(Op::FloatToStr);
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
                (Ty::Float, Ty::Str) => {
                    self.ops.insert(mark, Op::FloatToStr);
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
                (Ty::Str, Ty::Int) => {
                    self.ops.push(Op::IntToStr);
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
                (Ty::Int, Ty::Str) => {
                    // The integer is underneath by the time the operator is
                    // reached, so the conversion goes where it was produced.
                    self.ops.insert(mark, Op::IntToStr);
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
                (Ty::Str, Ty::Str) => {
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
            };
        }
        Ok(left)
    }

    /// `and`, `or` and `shl` - WORDS, not characters.
    ///
    /// KOTLIN HAS NO BITWISE OPERATORS. `Int.and`, `Int.or` and `Int.shl`
    /// are ordinary functions marked `infix`, which is why the program this
    /// row compiles reads `3 and 1` where the Java one reads `3 & 1`. The
    /// lexer needs nothing for them: they arrive as words, the same as `val`.
    ///
    /// THEY BIND TIGHTER THAN A COMPARISON, which is where the surprise is -
    /// see the note on [`Reader::additive`].
    fn infix(&mut self) -> Result<Ty, String> {
        let mut left = self.additive()?;
        loop {
            let which = match self.peek() {
                Some(Token::Word(w)) if w == "and" => "and",
                Some(Token::Word(w)) if w == "or" => "or",
                Some(Token::Word(w)) if w == "shl" => "shl",
                _ => return Ok(left),
            };
            self.at += 1;
            let right = self.additive()?;
            Self::ints(which, left, right)?;
            self.ops.push(match which {
                "and" => Op::AndInt,
                "or" => Op::OrInt,
                _ => Op::ShlInt,
            });
            left = Ty::Int;
        }
    }

    /// `a < b`, and only one of them.
    fn comparison(&mut self) -> Result<Ty, String> {
        let left = self.infix()?;
        if !matches!(self.peek(), Some(Token::Punct('<'))) {
            return Ok(left);
        }
        self.at += 1;
        let right = self.infix()?;
        Self::ints("<", left, right)?;
        self.ops.push(Op::LtInt);
        if matches!(self.peek(), Some(Token::Punct('<'))) {
            return Err("two `<` in a row round three operands. The first one \
leaves a Boolean and Kotlin has no `<` between a Boolean and an Int, so this \
is refused rather than read left to right"
                .into());
        }
        Ok(Ty::Int)
    }

    /// `A == B`, on numbers or on strings.
    ///
    /// `==` IS THE RIGHT SPELLING HERE AND THE WRONG ONE IN JAVA, on the same
    /// two characters, and the two languages share the encoder underneath. In
    /// Kotlin `==` calls `equals`; in Java it compares references, so
    /// [`crate::java`] refuses it by name and reads `a.equals(b)` instead.
    /// That is the sharpest difference the pair has, and it is one operator
    /// wide.
    fn equality(&mut self) -> Result<Ty, String> {
        let left = self.comparison()?;
        // `.equals(...)` IS JAVA'S SPELLING AND IT IS REFUSED BY NAME.
        // Kotlin has the method too - it is where `==` goes - so a reader
        // that just stopped would leave a condition whose refusal said
        // `a condition leaves a string`, which is true and points nowhere.
        if left == Ty::Str && matches!(self.peek(), Some(Token::Punct('.'))) {
            return Err("`.equals(...)` is Java's spelling. Kotlin's `==` \
already compares text - it calls `equals` for you - so `a == b` is what \
this reads, and `a.equals(b)` is refused rather than read as the same thing"
                .into());
        }
        // `!=` IS `!` AND ONE `=`, against two for `==`. Kotlin negates the
        // `equals` call for strings as well, so both kinds take it.
        let negated = matches!(self.peek(), Some(Token::Punct('!')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')));
        if !negated && !matches!(self.peek(), Some(Token::Punct('='))) {
            return Ok(left);
        }
        if negated {
            self.at += 2;
        } else {
            self.at += 1;
            self.punct('=').map_err(|e| {
                format!("a single `=` is an assignment and not a comparison, and {e}")
            })?;
        }
        let right = self.comparison()?;
        // KOTLIN'S `==` IS ONE OPERATOR OVER BOTH KINDS, and the form keeps
        // them apart because the JVM underneath cannot: `if_icmpeq` reads two
        // ints off the stack and `String.equals` is a call on a reference.
        if left == Ty::Int && right == Ty::Int {
            self.ops.push(Op::EqInt);
            self.negate(negated);
            return Ok(Ty::Int);
        }
        if left != Ty::Str || right != Ty::Str {
            return Err("`==` is given something that is not a string. This \
subset compares text and nothing else"
                .into());
        }
        self.ops.push(Op::EqStr);
        self.negate(negated);
        Ok(Ty::Int)
    }

    /// Turn the comparison just pushed into its opposite, for `!=`.
    ///
    /// THE EQUALITY FOLLOWED BY A TEST AGAINST ZERO, and neither form grew an
    /// operation for it: the comparison leaves 1 or 0, and `x == 0` over that
    /// is exactly `!x`. The alternative was a `NeInt` in both shapes plus
    /// four more opcode numbers to confirm against four machines; two
    /// instructions that are already encoded and already run cost less.
    fn negate(&mut self, yes: bool) {
        if yes {
            self.ops.push(Op::Int(0));
            self.ops.push(Op::EqInt);
        }
    }

    /// `&&`, the top of the ladder and the only rung that is control flow.
    ///
    /// A LONE `&` IS REFUSED BY NAME, and that refusal is Kotlin's own:
    /// there is no `&` operator in the language at all - the bitwise and is
    /// the infix function two rungs down. A front end that read one would be
    /// accepting a program `kotlinc` does not.
    fn expr(&mut self) -> Result<Ty, String> {
        let mut left = self.equality()?;
        loop {
            if !matches!(self.peek(), Some(Token::Punct('&'))) {
                return Ok(left);
            }
            if !matches!(self.t.get(self.at + 1), Some(Token::Punct('&'))) {
                return Err("a single `&` is not an operator in Kotlin at \
all. The bitwise and is the infix function `and`, and `&&` is the \
short-circuiting one"
                    .into());
            }
            self.at += 2;
            // THE RIGHT SIDE GOES INSIDE THE OPERATION, because `&&` does not
            // evaluate it when the left side is false - Kotlin's definition,
            // and observable the moment the right side divides or throws.
            let mark = self.ops.len();
            let right = self.equality()?;
            Self::ints("&&", left, right)?;
            let rhs = self.ops.split_off(mark);
            self.ops.push(Op::AndAlso { rhs });
            left = Ty::Int;
        }
    }

    /// Insist on two numbers for an operator that has no other reading.
    fn ints(what: &str, left: Ty, right: Ty) -> Result<(), String> {
        if left != Ty::Int || right != Ty::Int {
            return Err(format!(
                "`{what}` is given a {} and a {}. Kotlin overloads `+` for \
strings and nothing else here",
                name_of(left),
                name_of(right)
            ));
        }
        Ok(())
    }

    /// What an `if` or a `while` tests.
    fn condition(&mut self) -> Result<(), String> {
        let ty = self.expr()?;
        if ty != Ty::Int {
            return Err(format!(
                "a condition leaves a {} and the test wants a Boolean. \
Kotlin refuses this too - there is no conversion from a String to one",
                name_of(ty)
            ));
        }
        Ok(())
    }

    /// `{ ... }`, returning the operations inside it.
    ///
    /// The operations come back out rather than staying in the list, because
    /// [`Op::If`] holds its arms: the stack form's control flow is
    /// structured, so an arm is a program and not a stretch between labels.
    fn block(&mut self) -> Result<Vec<Op>, String> {
        self.punct('{')?;
        let mark = self.ops.len();
        while !matches!(self.peek(), Some(Token::Punct('}'))) {
            if self.peek().is_none() {
                return Err("the program ends inside a block".into());
            }
            self.statement()?;
        }
        self.punct('}')?;
        Ok(self.ops.split_off(mark))
    }

    /// `if (COND) { ... } else if (COND) { ... } else { ... }`.
    fn if_statement(&mut self) -> Result<(), String> {
        self.word("if")?;
        self.punct('(')?;
        self.condition()?;
        self.punct(')')?;
        let then = self.block()?;
        let otherwise = if matches!(self.peek(), Some(Token::Word(w)) if w == "else") {
            self.at += 1;
            if matches!(self.peek(), Some(Token::Word(w)) if w == "if") {
                let mark = self.ops.len();
                self.if_statement()?;
                self.ops.split_off(mark)
            } else {
                self.block()?
            }
        } else {
            Vec::new()
        };
        self.ops.push(Op::If { then, otherwise });
        Ok(())
    }

    /// `while (COND) { ... }`.
    ///
    /// PARENTHESES, UNLIKE RUST AND SWIFT NEXT DOOR: Kotlin's `while` keeps
    /// them, which is one of the places this language follows Java rather
    /// than the languages it is usually compared to.
    ///
    /// The condition is taken back out of the operation list because
    /// [`Op::While`] holds it - it is computed again on every round, and left
    /// outside the loop it would be computed once and the body could not
    /// change the answer.
    fn while_statement(&mut self) -> Result<(), String> {
        self.word("while")?;
        self.punct('(')?;
        let mark = self.ops.len();
        self.condition()?;
        let cond = self.ops.split_off(mark);
        self.punct(')')?;
        let body = self.block()?;
        self.ops.push(Op::While { cond, body });
        Ok(())
    }

    /// `try { ... } catch (NAME: CLASS) { ... }`.
    ///
    /// THE NAME COMES FIRST HERE AND THE CLASS SECOND, which is the only
    /// difference from Java's clause and the reason this is not the same
    /// method: Kotlin writes every binding name-then-type, parameters and
    /// catch clauses included. A front end that read Java's order would
    /// refuse `catch (e: ArithmeticException)` and accept
    /// `catch (ArithmeticException e)` - which is not Kotlin at all.
    ///
    /// AND `try` IS AN EXPRESSION IN KOTLIN, which this does not read. `val n
    /// = try { 7 / 0 } catch (e: ArithmeticException) { 7 }` is legal there
    /// and the value of the whole thing is the last expression of whichever
    /// block ran - which is a THIRD stack rule, on top of the two
    /// [`crate::lowering::Op::Try`] already holds: both lists would have to
    /// leave exactly one value instead of none. It is refused by the ordinary
    /// path - a `try` is only read where a statement is expected - and named
    /// in the row.
    ///
    /// The two classes and the dropped binding are Java's, for Java's
    /// reasons: see that front end's own note. `catch (e: Exception)` is
    /// refused there and here, because `Exception` is a sibling of `Error`
    /// and writing it as the catch-all would handle more than the Kotlin
    /// program does.
    fn try_statement(&mut self) -> Result<(), String> {
        self.word("try")?;
        let body = self.block()?;
        if matches!(self.peek(), Some(Token::Word(w)) if w == "finally") {
            return Err("a `finally` runs on the path that threw AND on the \
path that did not, so it is a third list of operations and not a second \
handler. The stack form carries a body and one handler"
                .into());
        }
        self.word("catch")?;
        self.punct('(')?;
        let bound = match self.peek().cloned() {
            Some(Token::Word(n)) => {
                self.at += 1;
                n
            }
            other => {
                return Err(format!(
                    "`catch` wants a name for the exception, found {}",
                    describe(other.as_ref())
                ))
            }
        };
        let _ = bound;
        self.punct(':')?;
        let class = match self.peek().cloned() {
            Some(Token::Word(n)) => {
                self.at += 1;
                n
            }
            other => {
                return Err(format!(
                    "`catch` wants an exception class after the name, found {}",
                    describe(other.as_ref())
                ))
            }
        };
        let caught = match class.as_str() {
            "ArithmeticException" => Caught::DivideByZero,
            "Throwable" => Caught::Any,
            other => {
                return Err(format!(
                    "`catch (... : {other})` is not one of the two things \
this form can express. It carries a KIND and not a class name, because the \
three machines underneath share no exception hierarchy - so the kinds are \
the ones all of them have: the arithmetic fault a division by zero raises, \
which is `ArithmeticException` on this machine, and everything, which is \
`Throwable`. `Exception` looks like the second and is not - it is a sibling \
of `Error`"
                ))
            }
        };
        self.punct(')')?;
        let handler = self.block()?;
        if matches!(self.peek(), Some(Token::Word(w)) if w == "catch") {
            return Err("a second `catch` is a second exception table entry, \
tried after the first. The stack form carries one handler per `try`"
                .into());
        }
        self.ops.push(Op::Try { body, caught, handler });
        Ok(())
    }

    /// `throw RuntimeException(EXPR)`.
    ///
    /// NO `new`, WHICH IS THE WHOLE DIFFERENCE FROM JAVA'S FORM: Kotlin has
    /// no `new` keyword at all - a constructor is called like a function - so
    /// reading one here would refuse the Kotlin spelling and accept a Java
    /// one. The semicolon is optional, as it is everywhere else here.
    fn throw_statement(&mut self) -> Result<(), String> {
        self.word("throw")?;
        self.word("RuntimeException").map_err(|e| {
            format!(
                "`throw` wants `RuntimeException`, {e}. Kotlin has no checked \
exceptions at all, so any class would do as far as the language goes - this \
front end builds the one the JVM's own unchecked root is, which is what the \
three encoders can each make out of a message"
            )
        })?;
        self.punct('(')?;
        let t = self.expr()?;
        if t != Ty::Str {
            return Err(format!(
                "`RuntimeException` is given a {} and the constructor this \
calls takes a string message",
                name_of(t)
            ));
        }
        self.punct(')')?;
        if matches!(self.peek(), Some(Token::Punct(';'))) {
            self.at += 1;
        }
        self.ops.push(Op::Throw);
        Ok(())
    }

    /// One statement: a `val`, a `var`, an `if`, a `while`, an assignment or
    /// a `println`.
    /// The body of a function that hands a value back.
    ///
    /// `return EXPR` IS REQUIRED HERE, AND KOTLIN HAS A SECOND SPELLING:
    /// `fun seven(): Int = 3 + 4` is an expression body, which this does not
    /// read. Said out loud rather than hidden - telling the two apart is one
    /// token after the parameter list, and no program in this subset uses
    /// the second form.
    fn func_body(&mut self, ret: Ty) -> Result<(), String> {
        self.punct('{')?;
        loop {
            match self.peek() {
                None => return Err("the program ends inside a function".into()),
                Some(Token::Punct('}')) => {
                    return Err("a function declaring a result ends without \
handing one back. Kotlin refuses that too - `a 'return' expression required`"
                        .into())
                }
                Some(Token::Word(w)) if w == "return" => {
                    let line = self.lines.get(self.at).copied().unwrap_or(1);
                    self.at += 1;
                    let mark = self.ops.len();
                    let ty = self.expr()?;
                    if ty != ret {
                        return Err(format!(
                            "this function hands back {} and declares {}",
                            name_of(ty),
                            name_of(ret)
                        ));
                    }
                    self.ops.insert(mark, Op::Line(line));
                    self.ops.push(Op::ReturnValue);
                    self.punct('}')?;
                    return Ok(());
                }
                _ => self.statement()?,
            }
        }
    }

    fn statement(&mut self) -> Result<(), String> {
        let line = self.line();
        let mark = self.ops.len();
        self.one_statement()?;
        // IN FRONT OF WHAT THE STATEMENT EMITTED, and only if it emitted
        // something - the same rule the Java front end follows, and for the
        // same reason: a marker in front of nothing attributes the next
        // statement's bytes to this line.
        if self.ops.len() > mark && line > 0 {
            self.ops.insert(mark, Op::Line(line));
        }
        Ok(())
    }

    /// One statement, without the position in front of it.
    fn one_statement(&mut self) -> Result<(), String> {
        // `val NAME = EXPR` and `var NAME = EXPR`, which is how a Kotlin
        // local comes into being. BOTH KEYWORDS, AND THE DIFFERENCE IS KEPT:
        // a `val` is immutable and assigning to one is an error Kotlin gives
        // by name, so the assignment below refuses it rather than writing the
        // slot. Reading `var` as a spelling of `val` would be reading a
        // language that is not Kotlin.
        let binding = match self.peek() {
            Some(Token::Word(w)) if w == "val" => Some(false),
            Some(Token::Word(w)) if w == "var" => Some(true),
            _ => None,
        };
        if let Some(is_var) = binding {
            let keyword = if is_var { "var" } else { "val" };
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
            // `: Int` AND `: String` - THE TYPE ANNOTATION, OPTIONAL HERE
            // BECAUSE IT IS OPTIONAL IN KOTLIN. The language infers a local's
            // type from its initialiser, and a declaration that states it is
            // stating the same thing twice - so what this has to do is CHECK
            // the two agree rather than take the annotation's word for it.
            //
            // AND THAT IS WHY IT IS A CHECK AND NOT A CAST. `val n: String =
            // 4` does not compile in Kotlin; a front end that recorded the
            // annotation and ignored the expression would accept it and then
            // print a number through a `String` slot.
            let declared = if matches!(self.peek(), Some(Token::Punct(':'))) {
                self.at += 1;
                match self.peek().cloned() {
                    Some(Token::Word(t)) if t == "Int" => {
                        self.at += 1;
                        Some(Ty::Int)
                    }
                    Some(Token::Word(t)) if t == "String" => {
                        self.at += 1;
                        Some(Ty::Str)
                    }
                    other => {
                        return Err(format!(
                            "`{keyword} {name}:` wants `Int` or `String`, \
found {}. Those are the two types this subset has",
                            describe(other.as_ref())
                        ))
                    }
                }
            } else {
                None
            };
            // A DECLARATION WITH NO INITIALISER IS STILL REFUSED. Kotlin
            // allows `var n: Int` for a property and requires a local to be
            // assigned before it is read; a slot nothing wrote is whatever the
            // frame held, so the value comes from the program rather than from
            // luck.
            self.punct('=')?;
            // `val xs = intArrayOf(3, 4)`, WHICH BINDS A LENGTH. The call is
            // recognised by name here rather than in `primary`, because what
            // it produces is an array and the expression grammar above has
            // nowhere to put one.
            if matches!(self.peek(), Some(Token::Word(w)) if w == "intArrayOf") {
                if let Some(want) = declared {
                    return Err(format!(
                        "`{name}` is declared {} and given an `IntArray`. The \
annotation this form reads is `Int` or `String`, and neither is an array",
                        name_of(want)
                    ));
                }
                self.at += 1;
                if self.vars.contains_key(&name) || self.arrays.contains_key(&name) {
                    return Err(format!(
                        "`{name}` is declared a second time. Kotlin refuses \
that by name - `conflicting declarations`"
                    ));
                }
                let len = self.array_literal(&name)?;
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                }
                if is_var {
                    self.mutable.insert(name.clone());
                }
                self.arrays.insert(name, len);
                return Ok(());
            }
            let ty = self.expr()?;
            if let Some(want) = declared {
                if ty != want {
                    return Err(format!(
                        "`{name}` is declared {} and given a {}. Kotlin \
refuses that too - the annotation and the initialiser have to agree",
                        name_of(want),
                        name_of(ty)
                    ));
                }
            }
            if matches!(self.peek(), Some(Token::Punct(';'))) {
                self.at += 1;
            }
            if is_var {
                self.mutable.insert(name.clone());
            }
            self.vars.insert(name.clone(), ty);
            self.ops.push(Op::Store(name));
            return Ok(());
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "if") {
            return self.if_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "while") {
            return self.while_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "try") {
            return self.try_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "throw") {
            return self.throw_statement();
        }
        // `NAME = EXPR` - AN ASSIGNMENT, which writes the local's slot again.
        // The semicolon is optional here as it is everywhere else in Kotlin.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if self.vars.contains_key(&w)
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')))
                && !matches!(self.t.get(self.at + 2), Some(Token::Punct('=')))
            {
                if !self.mutable.contains(&w) {
                    return Err(format!(
                        "`{w}` is a `val` and cannot be reassigned. Kotlin refuses that by name too - `val cannot be reassigned`"
                    ));
                }
                self.at += 2;
                let want = self.vars[&w];
                let ty = self.expr()?;
                if ty != want {
                    return Err(format!(
                        "`{w}` holds a {} and is assigned a {}. Kotlin refuses that too",
                        name_of(want),
                        name_of(ty)
                    ));
                }
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                }
                self.ops.push(Op::Store(w));
                return Ok(());
            }
        }
        self.word("println")?;
        self.punct('(')?;
        let t = self.expr()?;
        if t != Ty::Str {
            return Err("`println` is given something that is not a string. \
This front end has one overload and does not choose between them"
                .into());
        }
        self.punct(')')?;
        // A SEMICOLON IS OPTIONAL IN KOTLIN, which is one of the few places
        // this subset can show the two languages apart. Java's parser
        // requires one; this accepts it and does not ask for it.
        if matches!(self.peek(), Some(Token::Punct(';'))) {
            self.at += 1;
        }
        self.ops.push(Op::PrintLine);
        Ok(())
    }
}

/// Every `fun` the file declares, with its parameters and its result.
///
/// A PASS OVER THE TOKENS BEFORE ANY BODY IS READ, for the reason
/// [`crate::rustfe::signatures`] gives.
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
            Token::Word(w) if w == "fun" && depth == 0 => {
                let name = match t.get(i + 1) {
                    Some(Token::Word(n)) => n.clone(),
                    other => {
                        return Err(format!("`fun` wants a name, found {}", describe(other)))
                    }
                };
                i += 2;
                if !matches!(t.get(i), Some(Token::Punct('('))) {
                    return Err(format!(
                        "`fun {name}` wants `(`, found {}",
                        describe(t.get(i))
                    ));
                }
                i += 1;
                let mut params: Vec<(String, Ty)> = Vec::new();
                while !matches!(t.get(i), Some(Token::Punct(')'))) {
                    if i >= t.len() {
                        return Err(format!("`{name}`'s parameters are never closed"));
                    }
                    if !params.is_empty() {
                        if !matches!(t.get(i), Some(Token::Punct(','))) {
                            return Err(format!(
                                "`fun {name}`'s parameters want `,`, found {}",
                                describe(t.get(i))
                            ));
                        }
                        i += 1;
                    }
                    let pname = match t.get(i) {
                        Some(Token::Word(w)) => w.clone(),
                        other => {
                            return Err(format!(
                                "`fun {name}`'s parameter wants a name, found {}",
                                describe(other)
                            ))
                        }
                    };
                    i += 1;
                    if !matches!(t.get(i), Some(Token::Punct(':'))) {
                        return Err(format!(
                            "`fun {name}`'s parameter wants `:` and its type, found {}",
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
                                "`fun {name}`'s parameter wants a type, found {}",
                                describe(other)
                            ))
                        }
                    };
                    i += 1;
                    params.push((pname, ty));
                }
                i += 1;
                // `: TYPE`, AND ITS ABSENCE MEANS `Unit` - Kotlin's name for
                // handing nothing back, which this subset has no kind for and
                // nowhere to call from.
                let ret = if matches!(t.get(i), Some(Token::Punct(':'))) {
                    i += 1;
                    let ty = match t.get(i) {
                        Some(Token::Word(w)) => type_named(w)
                            .ok_or_else(|| format!("`{w}` is not a type this reads"))?,
                        other => {
                            return Err(format!(
                                "`fun {name}:` wants a type, found {}",
                                describe(other)
                            ))
                        }
                    };
                    i += 1;
                    ty
                } else if name == "main" {
                    Ty::Int
                } else {
                    return Err(format!(
                        "`fun {name}` declares no result. A function handing \
back `Unit` cannot be called from an expression, and an expression is the only \
place a program in this subset calls anything"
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

/// Read a Kotlin file: every top-level declaration in it, and nothing
/// required of the whole.
///
/// `name` is what the entry point's class will be called. Kotlin's own
/// compiler derives it from the FILE - `main.kt` becomes `MainKt` - because
/// a top-level function has no class of its own and the JVM requires one.
/// Here the caller says, for the same reason: the name belongs to the
/// container rather than to the program.
///
/// AS MANY TOP-LEVEL `fun`s AS THE FILE DECLARES, IN ANY ORDER. What used to
/// be here read `fun main` and nothing else, which is the whole of what G-10
/// of the register was about - and all of them land in the one class Kotlin
/// gives a file's top-level functions, which is why a call between them is an
/// `invokestatic` on that class.
///
/// THE OTHER HALF OF WHAT `compile` USED TO BE - see
/// [`crate::lowering::StackReading`] for why the question was split. G-05 is
/// measured here.
pub fn read(src: &str, name: &str) -> Result<crate::lowering::StackReading, String> {
    let (tokens, lines) = crate::tokens::lex_dialect(src, &dialect())?;
    let funcs = signatures(&tokens)?;
    let mut at = 0usize;
    let mut entry: Option<(Vec<Op>, usize)> = None;
    let mut others: Vec<crate::lowering::StackFunc> = Vec::new();

    while at < tokens.len() {
        let mut r = reader(&tokens, &lines, at, &funcs);
        r.word("fun")?;
        let member = match r.peek().cloned() {
            Some(Token::Word(w)) => {
                r.at += 1;
                w
            }
            other => {
                return Err(format!(
                    "`fun` wants a name, found {}",
                    describe(other.as_ref())
                ))
            }
        };
        if member == "main" {
            r.punct('(')?;
            r.punct(')')?;
            r.punct('{')?;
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
            let mut ops = r.ops;
            ops.push(Op::Return);
            if entry.replace((ops, statements)).is_some() {
                return Err("`main` is declared twice".into());
            }
            continue;
        }

        let (want, ret) = funcs
            .get(&member)
            .cloned()
            .ok_or_else(|| format!("`{member}` was not collected by the first pass"))?;
        r.punct('(')?;
        for (i, (pname, k)) in want.iter().enumerate() {
            if i > 0 {
                r.punct(',')?;
            }
            r.at += 3; // the name, its colon and its type, read by the first pass
            if r.vars.insert(pname.clone(), *k).is_some() {
                return Err(format!(
                    "`{member}` declares two parameters called `{pname}`"
                ));
            }
        }
        r.punct(')')?;
        r.at += 2; // `: TYPE`, read by the first pass
        r.func_body(ret)?;
        at = r.at;
        others.push(crate::lowering::StackFunc {
            name: member,
            params: want.iter().map(|(n, k)| (n.clone(), kind_of(*k))).collect(),
            returns: Some(kind_of(ret)),
            ops: r.ops,
        });
    }

    Ok(crate::lowering::StackReading {
        name: name.to_string(),
        entry,
        functions: others,
    })
}

/// Read a Kotlin file AND require a program of it.
///
/// The two requirements below are what tells this from [`read`], and both
/// are the ones this function has always made: a runtime needs something to
/// start, and a gate over what a program printed must not pass on a file
/// that prints nothing.
pub fn compile(src: &str, name: &str) -> Result<StackProgram, String> {
    let file = read(src, name)?;
    let (ops, statements) = file.entry.ok_or(
        "this file declares no `fun main`, so there is nothing for a runtime \
to start",
    )?;
    if statements == 0 {
        return Err("`main` is empty, so the program prints nothing and the \
row it would satisfy asks what it printed"
            .into());
    }

    Ok(StackProgram {
        name: file.name,
        ops,
        functions: file.functions,
    })
}

/// What the stack form calls a value of this type.
fn kind_of(t: Ty) -> crate::lowering::Kind {
    match t {
        Ty::Int => crate::lowering::Kind::Int,
        Ty::Str => crate::lowering::Kind::Str,
        Ty::Float => crate::lowering::Kind::Float,
    }
}

/// A reader over `t` from `at`.
fn reader<'a>(
    t: &'a [Token],
    lines: &'a [u32],
    at: usize,
    funcs: &std::collections::BTreeMap<String, (Vec<(String, Ty)>, Ty)>,
) -> Reader<'a> {
    Reader {
        t,
        lines,
        at,
        ops: Vec::new(),
        vars: std::collections::BTreeMap::new(),
        mutable: std::collections::BTreeSet::new(),
        funcs: funcs.clone(),
        arrays: std::collections::BTreeMap::new(),
    }
}

/// The program the Kotlin row of `tools/emitter.sh` compiles.
///
/// No class, no `String[] args`, no semicolon - which is the difference
/// between this row and the Java one, since both end in the same bytecode.
pub const DEMO: &str = "fun main() {\n    println(\"librarian \" + (3 + 4))\n}\n";

#[cfg(test)]
mod tests {
    use super::*;

    /// THE EVERYDAY OPERATORS, AND IN KOTLIN THREE OF THEM ARE WORDS.
    /// `and`, `or` and `shl` are infix functions on `Int`, not operators, and
    /// they bind TIGHTER than a comparison - the opposite way round from
    /// Java's `&`, which is looser than `==`. Two languages, one encoder.
    #[test]
    fn the_everyday_operators_are_infix_words_and_bind_tighter_than_a_comparison() {
        let p = compile(r#"fun main() {
    var n = 0
    if (3 < 4 && (3 and 1) == 1) {
        n = (3 or 4) + ((1 shl 3) - 8)
    }
    println("librarian " + n)
}
"#, "G")
            .expect("the operators row's own program");
        for want in ["LtInt", "AndInt", "OrInt", "ShlInt", "AndAlso"] {
            assert!(
                p.every().iter().any(|o| format!("{o:?}").starts_with(want)),
                "no {want} in {:?}",
                p.ops
            );
        }
        p.depth().expect("the short-circuit and the branch both balance");

        // THE INFIX FUNCTION BINDS TIGHTER: `3 and 1 == 1` is
        // `(3 and 1) == 1` in Kotlin, so the `and` is emitted first.
        let p = compile(
            "fun main() { val b = 3 and 1 == 1\n println(\"x\") }",
            "G",
        )
        .expect("an infix function inside a comparison");
        let order: Vec<String> = p.every().iter().map(|o| format!("{o:?}")).collect();
        let and = order.iter().position(|o| o == "AndInt").expect("an and");
        let eq = order.iter().position(|o| o == "EqInt").expect("an equality");
        assert!(and < eq, "the comparison bound tighter: {order:?}");

        // AND A SINGLE `&` IS NOT AN OPERATOR IN KOTLIN AT ALL.
        let e = compile("fun main() { val b = 3 & 1\n println(\"x\") }", "G")
            .expect_err("`&` is not Kotlin");
        assert!(e.contains("not an operator in Kotlin"), "{e}");
    }

    #[test]
    fn the_demo_compiles_to_the_program_the_encoder_wants() {
        let p = compile(DEMO, "DemoKt").expect("the demo is in the subset");
        assert_eq!(p.name, "DemoKt");
        assert_eq!(
            p.ops,
            vec![
                // The demo's `println` is on line 2, where Java's is on 3:
                // Kotlin needs no class around the function.
                Op::Line(2),
                Op::Str("librarian ".into()),
                Op::Int(3),
                Op::Int(4),
                Op::AddInt,
                Op::IntToStr,
                Op::Concat,
                Op::PrintLine,
                Op::Return,
            ]
        );
        p.depth().expect("and it balances");
    }

    /// THE TWO ROWS END IN THE SAME BYTECODE AND READ DIFFERENT LANGUAGES,
    /// which is the only thing that makes them two rows.
    #[test]
    fn the_java_program_is_not_kotlin_and_the_kotlin_one_is_not_java() {
        compile(&crate::java::demo("Demo"), "Demo")
            .expect_err("a Java class is not a Kotlin program");
        crate::java::compile(DEMO).expect_err("a Kotlin function is not Java");

        // And both reach the same lowering, which is what lets one encoder
        // serve them.
        //
        // THE POSITIONS ARE TAKEN OUT BEFORE THEY ARE COMPARED, and that is
        // the point rather than a concession: a line number is not part of
        // what the program DOES. The two demos say the same thing on
        // different lines - Kotlin's on 2, Java's on 3, because Java needs a
        // class around it - so a comparison that kept the markers would
        // report two languages as two programs.
        let strip = |p: &StackProgram| -> Vec<Op> {
            p.ops
                .iter()
                .filter(|o| !matches!(o, Op::Line(_)))
                .cloned()
                .collect()
        };
        let j = crate::java::compile(&crate::java::demo("Demo")).expect("java");
        let k = compile(DEMO, "Demo").expect("kotlin");
        assert_eq!(strip(&j), strip(&k), "one encoder, two languages");
        // AND THE MARKERS REALLY DO DIFFER, so the filter above is hiding a
        // difference that exists rather than one that never did.
        assert_ne!(j.ops, k.ops, "the two demos are on the same line?");
    }

    /// Kotlin does not require a semicolon, and this is where the subset can
    /// actually show the two parsers apart.
    #[test]
    fn a_statement_may_end_with_or_without_a_semicolon() {
        compile("fun main() { println(\"x\") }", "T").expect("without");
        compile("fun main() { println(\"x\"); }", "T").expect("with");
        // Java's needs one, and refuses the Kotlin form.
        crate::java::compile(
            "public class T { public static void main(String[] a) { \
System.out.println(\"x\") } }",
        )
        .expect_err("Java wants the semicolon");
    }

    #[test]
    fn the_same_plus_adds_or_joins_depending_on_what_it_is_given() {
        let ints = compile("fun main() { println(\"\" + (1 + 2)) }", "T").expect("compiles");
        assert!(ints.ops.contains(&Op::AddInt));
        let strs = compile("fun main() { println(\"a\" + \"b\") }", "T").expect("compiles");
        assert!(!strs.ops.contains(&Op::AddInt));
    }

    /// THE SHARPEST DIFFERENCE THE PAIR HAS, AND IT IS ONE CHARACTER WIDE.
    /// Kotlin's `==` calls `equals`; Java's compares references, so the same
    /// two characters are right here and a bug there - and the two end in the
    /// same bytecode through the same encoder.
    #[test]
    fn equality_between_strings_is_the_operator_and_not_a_call() {
        let p = compile(
            "fun main() {\n val op = readLine()!!\n if (op == \"+\") { \
println(\"yes\") } else { println(\"no\") }\n}",
            "T",
        )
        .expect("`==` is the Kotlin way");
        assert!(p.ops.iter().any(|o| matches!(o, Op::EqStr)), "{:?}", p.ops);
        assert!(p.ops.iter().any(|o| matches!(o, Op::ReadStr)), "{:?}", p.ops);
        p.depth().expect("both arms balance");

        // `readLine()!!` WITHOUT `.toInt()` IS A STRING, which is what makes
        // the two reads in this language one idiom with a suffix.
        let kinds = p.locals().expect("the kinds work out");
        assert_eq!(kinds, vec![("op".to_string(), crate::lowering::Kind::Str)]);

        // And the Java spelling is not Kotlin's.
        let e = compile(
            "fun main() {\n val op = readLine()!!\n if (op.equals(\"+\")) { \
println(\"yes\") }\n}",
            "T",
        )
        .expect_err("`.equals` is not read here");
        assert!(e.contains("Kotlin's `==`"), "{e}");
    }

    #[test]
    fn anything_outside_the_subset_is_refused_and_says_what_it_found() {
        // A `val` NOW COMPILES, and this assertion used to be that `=` was
        // not even a character this front end read. A test of a limit has to
        // go when the limit does.
        let p = compile("fun main() { val x = 1\n println(\"a\" + x) }", "T")
            .expect("a val and a use of it");
        assert!(
            p.ops.contains(&Op::Store("x".into()))
                && p.ops.contains(&Op::Load("x".into())),
            "{:?}",
            p.ops
        );

        // THIS REFUSAL CHANGED WHEN G-10 CLOSED, and the change is the row.
        // A file is now a LIST of declarations, so `fun other()` is read as a
        // declaration rather than as the wrong name for `main` - and what is
        // wrong with it is that it hands nothing back, which is the only
        // place this subset could call it from. The file is still refused and
        // the reason is now the true one.
        let e = compile("fun other() { println(\"x\") }", "T").expect_err("not `main`");
        assert!(e.contains("declares no result"), "{e}");
        let e = compile("fun seven(): Int { return 3 + 4 }", "T").expect_err("no main");
        assert!(e.contains("declares no `fun main`"), "{e}");

        let e = compile("fun main() { println(1 + 2) }", "T")
            .expect_err("println of an int picks an overload");
        assert!(e.contains("does not choose between them"), "{e}");

        // AND SO DID THIS ONE, for the same reason: what follows a closing
        // brace is read as the next declaration, so trailing junk is now
        // "expected `fun`" rather than "after `main` closes". Still refused,
        // and the message points at what a file may hold.
        let e = compile("fun main() { println(\"x\") } extra", "T")
            .expect_err("trailing tokens");
        assert!(e.contains("expected `fun`"), "{e}");
    }

    #[test]
    fn an_empty_main_is_refused_because_the_row_asks_what_it_printed() {
        let e = compile("fun main() { }", "T").expect_err("nothing to print");
        assert!(e.contains("prints nothing"), "{e}");
    }

    /// THE TYPE ANNOTATION IS READ AND CHECKED, which is the character G-05
    /// of the register named - the lexer stopped on it.
    #[test]
    fn a_declaration_may_state_its_type_and_the_two_have_to_agree() {
        let p = compile(
            "fun main() {\n    val n: Int = 3 + 4\n    println(\"librarian \" + n)\n}\n",
            "T",
        )
        .expect("the annotation is ordinary Kotlin");
        p.depth().expect("it balances");
        assert_eq!(
            p.locals().expect("the kinds work out"),
            vec![("n".to_string(), crate::lowering::Kind::Int)]
        );

        // THE SAME PROGRAM WITHOUT IT, because Kotlin infers the type and the
        // annotation is optional - both have to be read or this front end
        // would be requiring what the language leaves to the author.
        compile(
            "fun main() {\n    val n = 3 + 4\n    println(\"librarian \" + n)\n}\n",
            "T",
        )
        .expect("inference is Kotlin too");

        // A STRING ANNOTATION, AND A MUTABLE ONE.
        compile(
            "fun main() {\n    var s: String = \"librarian \"\n    println(s + 7)\n}\n",
            "T",
        )
        .expect("`String` is the other one");

        // AND THE TWO HAVE TO AGREE, which is a check rather than a cast:
        // `val n: String = 4` does not compile in Kotlin.
        let e = compile(
            "fun main() {\n    val n: String = 4\n    println(n)\n}\n",
            "T",
        )
        .expect_err("the annotation disagrees with the initialiser");
        assert!(e.contains("have to agree"), "{e}");

        // A TYPE THIS SUBSET HAS NOT GOT IS NAMED rather than skipped.
        let e = compile(
            "fun main() {\n    val n: Long = 4\n    println(\"\" + n)\n}\n",
            "T",
        )
        .expect_err("two types");
        assert!(e.contains("`Int` or `String`"), "{e}");
    }

    /// `var` AND `val`, AND THE DIFFERENCE KEPT. Kotlin reports an assignment
    /// to a `val` by name, so reading the two keywords as one would be
    /// reading a language that is not Kotlin.
    #[test]
    fn an_assignment_stores_again_and_a_val_refuses_one() {
        let p = compile("fun main() {\n    var n = 0\n    n = 3 + 4\n    println(\"librarian \" + n)\n}\n", "T")
            .expect("a `var` and an assignment");
        p.depth().expect("it balances");
        assert_eq!(
            p.ops.iter().filter(|o| matches!(o, Op::Store(name) if name == "n")).count(),
            2,
            "the binding and the assignment both store to the one slot: {:?}",
            p.ops
        );

        let e = compile("fun main() {\n    val n = 0\n    n = 3 + 4\n    println(\"librarian \" + n)\n}\n", "T")
            .expect_err("a `val` cannot be reassigned");
        assert!(e.contains("cannot be reassigned"), "{e}");
    }

    /// THE NAME COMES FIRST AND THE CLASS SECOND, which is the only
    /// difference from Java's clause and enough to need its own reader:
    /// Kotlin writes every binding name-then-type. A front end that took
    /// Java's order would refuse `catch (e: ArithmeticException)` and accept
    /// a clause nobody can write in Kotlin.
    #[test]
    fn a_catch_clause_is_a_name_then_a_class_the_way_kotlin_writes_a_binding() {
        use crate::lowering::{Caught, Op};
        let p = compile(
            "fun main() {\n    var n = 0\n    try { n = 7 / 0 } catch (e: \
ArithmeticException) { n = 3 + 4 }\n    println(\"librarian \" + n)\n}\n",
            "GK",
        )
        .expect("the arithmetic clause compiles");
        assert!(
            p.ops
                .iter()
                .any(|o| matches!(o, Op::Try { caught: Caught::DivideByZero, .. })),
            "no try for the arithmetic kind: {:?}",
            p.ops
        );
        // AND NO `new`, WHICH IS WHERE A JAVA READER WOULD HAVE STOPPED.
        let t = compile(
            "fun main() {\n    var n = 0\n    try { throw RuntimeException(\"x\") } \
catch (t: Throwable) { n = 7 }\n    println(\"librarian \" + n)\n}\n",
            "GK",
        )
        .expect("a Kotlin throw has no `new` in front of it");
        assert!(t.every().iter().any(|o| matches!(o, Op::Throw)));
        let why = compile(
            "fun main() {\n    try { val n = 1 } catch (ArithmeticException e) { }\n}\n",
            "GK",
        )
        .err()
        .unwrap_or_default();
        assert!(
            why.contains("found") || why.contains("wants"),
            "Java's clause order was accepted: {why:?}"
        );
        let why =
            compile("fun main() {\n    try { val n = 1 } catch (e: Exception) { }\n}\n", "GK")
                .err()
                .unwrap_or_default();
        assert!(
            why.contains("sibling of `Error`"),
            "`Exception` was read as the catch-all: {why:?}"
        );
    }

}
