//! A Java front end: source in, the stack form out.
//!
//! The layer below this one has an encoder - [`crate::jvm`] turns
//! [`crate::lowering::StackProgram`] into JVM bytecode and the JVM runs it.
//! What `tools/emitter.sh`'s Java row asked for, and what nothing here could
//! do, is produce that program from JAVA. Until something did, the row ran
//! the same hand-built program as the Kotlin row and neither could say which
//! language it was about.
//!
//! ## A lexer, a parser and a binder, in that order and in one file
//!
//! `crate::cc` and `crate::cs` each spread those three over a module with
//! several files, because each handles a whole language. This handles a
//! subset small enough to read in one sitting, and splitting it would be
//! three files of forty lines apiece with the hand-offs costing more than
//! they carry.
//!
//! The three are still three. The lexer knows nothing of expressions, the
//! parser knows nothing of types, and deciding that `"a" + 1` concatenates
//! while `1 + 1` adds is the binder's - which is the whole reason this layer
//! exists rather than the parser lowering as it goes.
//!
//! ## What it accepts, stated rather than discovered
//!
//! ```text
//! @SuppressWarnings(...)          as many as follow, and this one only
//! public class NAME {
//!     @SuppressWarnings(...)
//!     public static void main(String[] args) {
//!         System.out.println(EXPR);
//!     }
//! }
//! ```
//!
//! where EXPR is string and integer literals joined by `+`, with
//! parentheses. No other statement, no other type, no declarations, no
//! control flow, no methods but `main`.
//!
//! That is a real limit and it is the honest one: the gate asks whether this
//! tree can take a Java program and emit for it, and a subset that answers
//! yes for one program answers yes for one program. Anything it cannot read
//! is REFUSED by name - never skipped, never guessed at - so the limit is
//! visible at the point somebody hits it rather than in this comment.

use crate::lowering::{Caught, Op, StackProgram};
pub use crate::tokens::{describe, Token};

/// The punctuation a Java program in this subset uses.
///
/// Declared rather than shared with the other front ends: `!` is Rust's and
/// `@` is Swift's too but means something else there, and a lexer that
/// accepted every language's punctuation would read a program none of them
/// could have written.
///
/// `@` IS THE ANNOTATION SIGIL, and it is the character G-04 of the gap
/// register named: the lexer stopped on it, so a class with
/// `@SuppressWarnings` over it stopped before `public`.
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

/// THE ESCAPES Java HAS, and no others.
///
/// The set in the Java Language Specification's section 3.10.6, minus the
/// octal form. NO `\x` AND NO `\v`: `javac` refuses both, where C and Go have
/// them - which is the whole reason this is a per-language constant.
///
/// `\u` IS FOUR HEX DIGITS AND MAY NAME HALF A CHARACTER, which Java writes
/// as a surrogate pair of two escapes; [`crate::tokens::escape_at`] reads the
/// pair as one character and refuses half of one.
pub const ESCAPES: &str = "btnfr\"'\\u0";

/// Java's dialect.
fn dialect() -> crate::tokens::Dialect<'static> {
    crate::tokens::Dialect {
        punct: PUNCT,
        escapes: ESCAPES,
        quotes: crate::tokens::Quotes::Char,
        comments: crate::tokens::Comments::Slashes,
        layout: crate::tokens::Layout::Braces,
    }
}

/// Turn Java source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    crate::tokens::lex_dialect(src, &dialect()).map(|(t, _)| t)
}

/// What a comparison across the two types is told.
const MIXED: &str = "`==` is given a number on one side and a string on the \
other. Java refuses that too - there is no conversion to make them \
comparable";

/// What an expression evaluates to.
///
/// Two of them, which is all the subset has - and all it needs for the one
/// decision this layer makes: `+` on two integers is addition and `+` with a
/// string is concatenation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
    /// A `double`.
    ///
    /// THE THIRD, AND JAVA'S NUMERIC PROMOTION IS WHY IT CANNOT BE FOLDED
    /// INTO `Int`: `3 + 3.5` is 6.5 there, so the binder has to know which
    /// operand is which to put the conversion in - and a front end that
    /// called both of them numbers would emit an integer addition over a
    /// double's two halves, which the verifier refuses and which no reader of
    /// the program would suspect.
    Float,
}

impl Ty {
    /// How a Java programmer spells this type.
    fn word(self) -> &'static str {
        match self {
            Ty::Int => "int",
            Ty::Str => "String",
            Ty::Float => "double",
        }
    }
}

/// The parser and the binder, over one token list.
struct Reader<'a> {
    t: &'a [Token],
    /// The source line each of `t` was written on, same index, same length.
    ///
    /// BESIDE THE TOKENS RATHER THAN INSIDE THEM, which is the shape
    /// [`crate::tokens::lex_located`] hands over: `self.at` indexes both, so
    /// the line of the token about to be read is one lookup and no arm of
    /// any match below changes.
    lines: &'a [u32],
    at: usize,
    /// The operations, appended as expressions are bound. The stack form is
    /// close enough to an expression tree that lowering is walking it, which
    /// is what `crate::lowering` says about this shape.
    ops: Vec<Op>,
    /// What each declared local holds.
    vars: std::collections::BTreeMap<String, Ty>,
    /// The name the program gave its Scanner, once it declares one. A program
    /// that calls `nextInt` on anything else is refused by name rather than
    /// read as a read.
    scanner: Option<String>,
    /// Every method this class declares, with its parameter names and types
    /// and what it hands back.
    ///
    /// COLLECTED BEFORE ANY BODY IS READ. Java puts no order on a class's
    /// members - a method may call one declared below it, and the program
    /// G-10 of the register asks for is written that way round - so a
    /// one-pass reader would be inventing a rule the language has not got.
    funcs: std::collections::BTreeMap<String, (Vec<(String, Ty)>, Ty)>,
    /// HOW LONG EACH ARRAY IS, by the name declared for it.
    ///
    /// A JAVA ARRAY CARRIES ITS LENGTH AT RUN TIME and this one does not,
    /// which is the narrowing G-11 leaves in place: `xs.length`, `new int[n]`
    /// and a variable index are all refused by name. The length is kept here
    /// so a constant index can be checked where it is written - Java checks
    /// it at run time and throws `ArrayIndexOutOfBoundsException`, and there
    /// is no run time here to throw in.
    ///
    /// SEPARATE FROM `vars` AND NOT A `Ty`: the kind an array holds comes
    /// from the stack form, where `Op::NewArray` pushes it and `Op::Store`
    /// binds it - so the type is already decided underneath, and what this
    /// front end still needs is the one thing the stack form does not keep
    /// by name, the length.
    arrays: std::collections::BTreeMap<String, usize>,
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

    fn name(&mut self) -> Result<String, String> {
        match self.peek() {
            Some(Token::Word(w)) => {
                let w = w.clone();
                self.at += 1;
                Ok(w)
            }
            other => Err(format!("expected a name, found {}", describe(other))),
        }
    }

    /// `@NAME` and `@NAME(...)`, as many as follow.
    ///
    /// ONE ANNOTATION IS READ AND THE REST ARE REFUSED BY NAME, and the line
    /// between them is RETENTION. `@SuppressWarnings` is `RetentionPolicy
    /// .SOURCE`: it exists for the compiler, never reaches the class file, and
    /// what it asks for is fewer diagnostics. This compiler emits none at all -
    /// G-37 of the register - so there is nothing to suppress and its honest
    /// effect here is nothing.
    ///
    /// EVERY OTHER ANNOTATION WOULD LOSE SOMETHING. `@Deprecated` and the
    /// whole of Spring, JUnit and Jackson are kept in the class file and read
    /// at RUN time by code that reflects over them, and G-45 records that
    /// nothing here writes an annotation at all - so accepting one would drop
    /// what a reflecting program can see. `@Override` is a CHECK, and in this
    /// subset there is no supertype for anything to override, which is a
    /// `javac` error rather than a thing to wave through.
    fn annotations(&mut self) -> Result<(), String> {
        while matches!(self.peek(), Some(Token::Punct('@'))) {
            self.at += 1;
            let name = self
                .name()
                .map_err(|e| format!("`@` opens an annotation, and {e}"))?;
            if name != "SuppressWarnings" {
                return Err(format!(
                    "`@{name}` is not an annotation this front end reads. \
`@SuppressWarnings` is kept because it is RetentionPolicy.SOURCE - it asks for \
fewer diagnostics and this compiler emits none. Every other one is in the \
class file and read at run time, and nothing here writes annotations at all, \
so accepting one would drop what a reflecting program can see. `@Override` is \
a check, and this subset has no supertype for anything to override"
                ));
            }
            // THE ARGUMENTS, WHATEVER THEY ARE, as balanced parentheses: a
            // suppression is `("unused")` or `({"a", "b"})` and what is inside
            // has no meaning here beyond being matched.
            if matches!(self.peek(), Some(Token::Punct('('))) {
                let mut depth = 0i32;
                loop {
                    match self.peek() {
                        Some(Token::Punct('(')) => depth += 1,
                        Some(Token::Punct(')')) => depth -= 1,
                        None => {
                            return Err("an annotation's argument list is \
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
        }
        Ok(())
    }

    /// A primary: a literal, or a parenthesised expression.
    /// The constant inside `xs[...]`, checked against the length.
    fn index(&mut self, name: &str) -> Result<usize, String> {
        let at = match self.peek().cloned() {
            Some(Token::Int(v)) if v >= 0 => {
                self.at += 1;
                v as usize
            }
            other => {
                return Err(format!(
                    "`{name}[` wants a number this compiler can read now, and found {}. Java \
throws `ArrayIndexOutOfBoundsException` at run time; this form has nothing to throw with, so \
the index has to be one that can be checked here",
                    describe(other.as_ref())
                ))
            }
        };
        let len = self.arrays[name];
        if at >= len {
            return Err(format!(
                "`{name}[{at}]` and `{name}` holds {len}. Java would throw \
`ArrayIndexOutOfBoundsException` here; this is the same answer, earlier"
            ));
        }
        Ok(at)
    }

    /// `{3, 4}` - the elements, each stored into the array by its index.
    ///
    /// THE ARRAY IS MADE AND STORED FIRST and the elements written into it
    /// afterwards, which is what the stack form can express: an element is a
    /// value on the stack and `Op::SetIndexOf` names the array it goes into,
    /// so the name has to be bound before the first element is pushed. The
    /// JVM would build it with `dup` and no local at all; the stack form here
    /// has no `dup`, and a local is what both of the other two encoders over
    /// this shape already have.
    fn array_literal(&mut self, name: &str) -> Result<usize, String> {
        self.punct('{')?;
        let mut items: Vec<Vec<Op>> = Vec::new();
        loop {
            if matches!(self.peek(), Some(Token::Punct('}'))) {
                break;
            }
            if !items.is_empty() {
                self.punct(',')?;
                if matches!(self.peek(), Some(Token::Punct('}'))) {
                    // A TRAILING COMMA IS JAVA'S OWN. `{3, 4,}` is an array
                    // of two there, so it is two here.
                    break;
                }
            }
            let mark = self.ops.len();
            let t = self.expr()?;
            if t != Ty::Int {
                return Err(format!(
                    "`{name}` is given a {} in its literal, and it is an `int[]`",
                    t.word()
                ));
            }
            items.push(self.ops.split_off(mark));
        }
        self.punct('}')?;
        if items.is_empty() {
            return Err(format!(
                "`int[] {name} = {{}}`. Java takes an array of nothing and this form has no \
length to give it"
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
        // `in.nextInt()` AND `in.next()`, WHICH IS HOW JAVA READS. The
        // receiver has to be the Scanner this program declared: either method
        // on anything else is one this front end does not know, and saying so
        // is better than reading it as a read.
        //
        // `next()` TAKES A WORD AND `nextLine()` WOULD NOT. After `nextInt`
        // the rest of that line is still waiting, so `nextLine` returns the
        // empty string - the oldest trap in Java teaching, and the reason
        // this reads words.
        if let (Some(Token::Word(w)), Some(Token::Punct('.'))) =
            (self.peek().cloned(), self.t.get(self.at + 1))
        {
            if self.scanner.as_deref() == Some(w.as_str()) {
                let method = match self.t.get(self.at + 2) {
                    Some(Token::Word(m)) if m == "nextInt" => Some((Op::ReadInt, Ty::Int)),
                    Some(Token::Word(m)) if m == "next" => Some((Op::ReadStr, Ty::Str)),
                    _ => None,
                };
                if let Some((op, ty)) = method {
                    self.at += 3;
                    self.punct('(')?;
                    self.punct(')')?;
                    self.ops.push(op);
                    return Ok(ty);
                }
            }
        }
        // A CALL ON A METHOD OF THIS CLASS. `seven()` and not `G.seven()`,
        // which is how Java writes a call to a static method of the class
        // the call is in.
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
                        Some((pname, k)) if *k == ty => {
                            let _ = pname;
                        }
                        Some((pname, k)) => {
                            return Err(format!(
                                "`{w}`'s parameter `{pname}` wants {} and is \
given {}",
                                (*k).word(),
                                ty.word()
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
one - no `{w}.length`, no `Arrays.toString`, no `for (int v : {w})`. Index it: `{w}[0]`"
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
                return Ok(ty);
            }
        }
        match self.peek().cloned() {
            Some(Token::Int(v)) => {
                self.at += 1;
                self.ops.push(Op::Int(v));
                Ok(Ty::Int)
            }
            Some(Token::Str(s)) => {
                self.at += 1;
                self.ops.push(Op::Str(s));
                Ok(Ty::Str)
            }
            Some(Token::Float(v)) => {
                self.at += 1;
                self.ops.push(Op::Float(v));
                Ok(Ty::Float)
            }
            Some(Token::Punct('(')) => {
                // `(int) EXPR` AND `(double) EXPR`, WHICH ARE NOT
                // PARENTHESISED EXPRESSIONS. A cast and a bracket open with
                // the same character, and what tells them apart is the two
                // tokens after it: a type name and a `)`. Reading `(int) d`
                // as a bracket would look for an expression and find the
                // keyword, so the error would be about `int` rather than
                // about a cast nobody had implemented.
                let cast = match (self.t.get(self.at + 1), self.t.get(self.at + 2)) {
                    (Some(Token::Word(w)), Some(Token::Punct(')'))) if w == "int" => {
                        Some(Ty::Int)
                    }
                    (Some(Token::Word(w)), Some(Token::Punct(')'))) if w == "double" => {
                        Some(Ty::Float)
                    }
                    _ => None,
                };
                if let Some(to) = cast {
                    self.at += 3;
                    // A CAST BINDS TIGHTER THAN `*`, so its operand is a
                    // unary expression and not a whole one: `(int) d * 2` is
                    // `((int) d) * 2` in Java. Reading `self.expr()` here
                    // would take the multiplication inside the cast and
                    // convert the product instead of the operand - the same
                    // answer for this row's program and a different one as
                    // soon as the operand is not whole.
                    let from = self.primary()?;
                    return self.convert(from, to);
                }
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

    /// A cast's conversion, with the operand already on the stack.
    ///
    /// FOUR CASES AND TWO OF THEM EMIT NOTHING. `(int) n` on an int and
    /// `(double) d` on a double are legal Java and emit no operation, which
    /// is what javac does too; the other two are the conversions the form
    /// carries. A cast of a STRING is refused by name - Java has no such
    /// cast, and `(int) s` there is `incompatible types`, so accepting it
    /// would compile a program javac does not.
    fn convert(&mut self, from: Ty, to: Ty) -> Result<Ty, String> {
        match (from, to) {
            (Ty::Int, Ty::Int) | (Ty::Float, Ty::Float) => {}
            (Ty::Float, Ty::Int) => self.ops.push(Op::FloatToInt),
            (Ty::Int, Ty::Float) => self.ops.push(Op::IntToFloat),
            (Ty::Str, _) => {
                return Err(format!(
                    "`({})` is applied to a string, and Java has no cast from String to a \
number either - it is `incompatible types` there",
                    to.word()
                ))
            }
            (_, Ty::Str) => {
                return Err("`(String)` is a reference cast and this subset has no references \
to cast between".into())
            }
        }
        Ok(to)
    }

    /// Make both operands doubles when one of them is, leaving the stack as
    /// an arithmetic operation wants it.
    ///
    /// JAVA'S BINARY NUMERIC PROMOTION, AND THE SIDE IT IS ON DECIDES WHERE
    /// THE CONVERSION GOES. An int on the RIGHT is on top of the stack and
    /// converts where it lies; an int on the LEFT is underneath, so the
    /// conversion is inserted at `mark`, where that operand's operations
    /// began. That is the same problem [`Op::IntToStr`] has in `additive`
    /// below and it has the same answer - and the wrong way round converts
    /// the wrong operand, which for `3 + 3.5` means adding an integer to the
    /// two halves of a double.
    ///
    /// `None` MEANS NEITHER WAS A DOUBLE, so the caller carries on with its
    /// own rule rather than being told a type it has to interpret.
    fn promote(&mut self, left: Ty, right: Ty, mark: usize) -> Option<Ty> {
        match (left, right) {
            (Ty::Float, Ty::Float) => Some(Ty::Float),
            (Ty::Float, Ty::Int) => {
                self.ops.push(Op::IntToFloat);
                Some(Ty::Float)
            }
            (Ty::Int, Ty::Float) => {
                self.ops.insert(mark, Op::IntToFloat);
                Some(Ty::Float)
            }
            _ => None,
        }
    }

    /// `*` and `/`, which bind tighter than `+` and `-`.
    ///
    /// INTEGERS ONLY, AND THAT IS JAVA'S RULE RATHER THAN THIS SUBSET'S: `+`
    /// is the one operator Java overloads for strings, and `"a" * 2` does not
    /// compile there either.
    ///
    /// TWO FUNCTIONS AND NOT ONE LOOP, because that is what precedence IS. A
    /// single loop over all four reads `7 + 5 * 2` as `(7 + 5) * 2` and gets
    /// 24 where Java gets 17 - and both numbers look like answers.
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
            // DOUBLES FIRST, because an int beside a double is a double
            // multiplication in Java and not an integer one.
            if let Some(Ty::Float) = self.promote(left, right, mark) {
                self.ops.push(if star { Op::MulFloat } else { Op::DivFloat });
                left = Ty::Float;
                continue;
            }
            if left != Ty::Int || right != Ty::Int {
                return Err("`*` or `/` is given something that is not an \
integer. `+` is the only operator Java overloads for strings"
                    .into());
            }
            self.ops.push(if star { Op::MulInt } else { Op::DivInt });
            left = Ty::Int;
        }
        Ok(left)
    }

    /// `a + b + c`, left to right, with the binder deciding what each `+` is.
    ///
    /// THE LOOSEST ARITHMETIC AND NOT THE TOP OF THE GRAMMAR ANY MORE. Six
    /// rungs sit above this since G-22 - `&&`, `|`, `&`, `==`, `<`, `<<` -
    /// in the order Java's own precedence table puts them, which is not the
    /// order a reader would guess: `&` is LOOSER than `==` in Java, so
    /// `3 & 1 == 1` means `3 & (1 == 1)` and does not compile there at all.
    /// That is why the program this row compiles writes `(3 & 1) == 1` with
    /// the brackets, and why a front end that put `&` beside `+` would accept
    /// a program `javac` refuses.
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
            // `-` HAS NO SECOND MEANING, which is the whole difference from
            // `+` below: there is nothing for the binder to decide, so a
            // string operand is a refusal rather than a choice.
            if !plus {
                if let Some(Ty::Float) = self.promote(left, right, mark) {
                    self.ops.push(Op::SubFloat);
                    left = Ty::Float;
                    continue;
                }
                if left != Ty::Int || right != Ty::Int {
                    return Err("`-` is given something that is not an \
integer. Java does not subtract strings"
                        .into());
                }
                self.ops.push(Op::SubInt);
                left = Ty::Int;
                continue;
            }
            // THE ONE DECISION THIS LAYER MAKES, and the reason a parser
            // cannot lower as it goes: the same `+` is two different
            // operations and only the types say which.
            left = match (left, right) {
                (Ty::Int, Ty::Int) => {
                    self.ops.push(Op::AddInt);
                    Ty::Int
                }
                // A DOUBLE ON EITHER SIDE AND NO STRING: an addition, with
                // the other operand promoted if it was an int.
                (Ty::Float, Ty::Float) | (Ty::Float, Ty::Int) | (Ty::Int, Ty::Float) => {
                    self.promote(left, right, mark)
                        .expect("one of the two is a double");
                    self.ops.push(Op::AddFloat);
                    Ty::Float
                }
                // AND A DOUBLE BESIDE A STRING IS A CONCATENATION, the same
                // shape the integer pair below has and the same trap: the
                // operand on TOP converts where it lies and the one
                // UNDERNEATH has to be converted where it was produced.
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
                    // The integer is on top, which is where the conversion
                    // wants it.
                    self.ops.push(Op::IntToStr);
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
                (Ty::Int, Ty::Str) => {
                    // The integer is UNDERNEATH, so it cannot be converted
                    // where it lies. Java's own compiler has the same
                    // problem and solves it the same way: convert as the
                    // operand is produced rather than when the operator is
                    // reached.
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

    /// `<<`, which in Java binds TIGHTER than `<` and looser than `+`.
    ///
    /// TWO CHARACTERS, HANDED OVER SEPARATELY, so this looks at both before
    /// it takes either - a lone `<` is the comparison one rung up.
    fn shift(&mut self) -> Result<Ty, String> {
        let mut left = self.additive()?;
        while matches!(self.peek(), Some(Token::Punct('<')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('<')))
        {
            self.at += 2;
            let right = self.additive()?;
            Self::ints("<<", left, right)?;
            self.ops.push(Op::ShlInt);
            left = Ty::Int;
        }
        Ok(left)
    }

    /// `a < b`, and only one of them.
    ///
    /// JAVA'S OWN TYPES REFUSE A CHAIN - `a < b < c` is `boolean < int`, which
    /// `javac` will not compile - so a second one is refused here by name
    /// rather than read left to right into a program Java does not have.
    fn relational(&mut self) -> Result<Ty, String> {
        let left = self.shift()?;
        if !(matches!(self.peek(), Some(Token::Punct('<')))
            && !matches!(self.t.get(self.at + 1), Some(Token::Punct('<'))))
        {
            return Ok(left);
        }
        self.at += 1;
        let right = self.shift()?;
        Self::ints("<", left, right)?;
        self.ops.push(Op::LtInt);
        if matches!(self.peek(), Some(Token::Punct('<'))) {
            return Err("two `<` in a row round three operands. In Java the \
first one leaves a boolean and `boolean < int` does not compile, so this is \
refused rather than read left to right"
                .into());
        }
        Ok(Ty::Int)
    }

    /// `A == B` on two numbers, or `X.equals(Y)` on two strings.
    ///
    /// `equals` AND NOT `==`, AND THAT IS JAVA RATHER THAN THIS SUBSET. `==`
    /// on two strings compares REFERENCES there: `in.next() == "+"` is false
    /// however the input is spelled, and the same expression with two
    /// literals is true because the compiler pools them. So the one spelling
    /// that works is the one this reads, and `==` between strings is refused
    /// by name rather than compiled into a comparison Java does not make.
    ///
    /// THIS USED TO BE `condition` AND IS NOW A RUNG, which is what let a
    /// condition become an expression: `3 < 4 && (3 & 1) == 1` has an
    /// equality inside a `&&` inside a condition, and a reader that only knew
    /// how to read a whole condition could not see it.
    fn equality(&mut self) -> Result<Ty, String> {
        let left = self.relational()?;
        // `!=` IS ONE TOKEN FEWER THAN `==`, which is the only thing about it
        // that needs care here: `!` then one `=`, against two.
        let negated = matches!(self.peek(), Some(Token::Punct('!')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')));
        // `A == B` ON TWO INTS IS RIGHT IN JAVA and on two strings is the bug
        // below, so the operand's type decides which of the two this is
        // rather than the operator deciding on its own.
        if negated || matches!(self.peek(), Some(Token::Punct('='))) {
            if left == Ty::Str {
                return Err("`==` between two strings compares references \
in Java and not text, and `!=` compares them too, so the answer is the same \
however the input is spelled. Write `a.equals(b)`"
                    .into());
            }
            if negated {
                self.at += 2;
            } else {
                for _ in 0..2 {
                    self.punct('=').map_err(|e| {
                        format!("a comparison on numbers here is `A == B`, and {e}")
                    })?;
                }
            }
            let right = self.relational()?;
            if right != Ty::Int {
                return Err(MIXED.into());
            }
            self.ops.push(Op::EqInt);
            if negated {
                // `!=` IS THE EQUALITY FOLLOWED BY A TEST AGAINST ZERO, and
                // neither form grew an operation for it. The comparison
                // leaves 1 or 0, and `x == 0` over that is exactly `!x` -
                // exact rather than close, because there are no other values
                // for it to get wrong. The alternative was a `NeInt` in both
                // shapes plus four more opcode numbers to confirm against
                // four machines; two instructions that are already encoded
                // and already run cost less and can be checked on the page.
                self.ops.push(Op::Int(0));
                self.ops.push(Op::EqInt);
            }
            return Ok(Ty::Int);
        }
        if left == Ty::Str && matches!(self.peek(), Some(Token::Punct('.'))) {
            self.at += 1;
            self.word("equals")?;
            self.punct('(')?;
            let right = self.expr()?;
            self.punct(')')?;
            if right != Ty::Str {
                return Err("`equals` is given something that is not a \
string. This subset compares text and nothing else"
                    .into());
            }
            self.ops.push(Op::EqStr);
            return Ok(Ty::Int);
        }
        Ok(left)
    }

    /// `&`, the bitwise one, which in Java is LOOSER than `==`.
    ///
    /// AND IT HAS TO LOOK AT THE SECOND CHARACTER FIRST, because `&&` is two
    /// of these: a level that took the first one would read
    /// `3 < 4 && (3 & 1) == 1` as a bitwise and of a boolean and whatever
    /// `& 1` parsed to, which is a refusal pointing at the wrong place.
    fn bitand(&mut self) -> Result<Ty, String> {
        let mut left = self.equality()?;
        while matches!(self.peek(), Some(Token::Punct('&')))
            && !matches!(self.t.get(self.at + 1), Some(Token::Punct('&')))
        {
            self.at += 1;
            let right = self.equality()?;
            Self::ints("&", left, right)?;
            self.ops.push(Op::AndInt);
            left = Ty::Int;
        }
        Ok(left)
    }

    /// `|`, looser than `&` and tighter than `&&`.
    ///
    /// `||` IS REFUSED BY NAME rather than read as two of these. It is the
    /// one everyday operator of this family G-22 did not ask for, and a
    /// front end that silently read `a || b` as `a | (|b)` would report a
    /// missing operand where the truth is a missing operator.
    fn bitor(&mut self) -> Result<Ty, String> {
        let mut left = self.bitand()?;
        loop {
            if !matches!(self.peek(), Some(Token::Punct('|'))) {
                return Ok(left);
            }
            if matches!(self.t.get(self.at + 1), Some(Token::Punct('|'))) {
                return Err("`||` is not read here. `&&` is, and so is the \
bitwise `|`, but the short-circuiting or is not - it is named rather than \
mis-parsed as two bitwise ones"
                    .into());
            }
            self.at += 1;
            let right = self.bitand()?;
            Self::ints("|", left, right)?;
            self.ops.push(Op::OrInt);
            left = Ty::Int;
        }
    }

    /// `&&`, the top of the ladder, and the only rung that is control flow.
    ///
    /// IT DOES NOT EVALUATE THE RIGHT SIDE WHEN THE LEFT IS FALSE, which is
    /// Java's definition and not an optimisation: `n != 0 && 7 / n == 1` is
    /// a correct Java program and an ArithmeticException in a compiler that
    /// evaluated both sides. [`Op::AndAlso`] is what carries that into the
    /// form, which is why the right side is taken back out of the operation
    /// list and put inside it.
    fn expr(&mut self) -> Result<Ty, String> {
        let mut left = self.bitor()?;
        while matches!(self.peek(), Some(Token::Punct('&')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('&')))
        {
            self.at += 2;
            let mark = self.ops.len();
            let right = self.bitor()?;
            Self::ints("&&", left, right)?;
            let rhs = self.ops.split_off(mark);
            self.ops.push(Op::AndAlso { rhs });
            left = Ty::Int;
        }
        Ok(left)
    }

    /// Insist on two numbers for an operator that has no other reading.
    fn ints(what: &str, left: Ty, right: Ty) -> Result<(), String> {
        if left != Ty::Int || right != Ty::Int {
            return Err(format!(
                "`{what}` is given something that is not an integer. `+` is \
the only operator Java overloads for strings"
            ));
        }
        Ok(())
    }

    /// What an `if` or a `while` tests.
    ///
    /// ANY EXPRESSION THAT LEAVES A TRUTH VALUE, which is Java's rule - and
    /// wider than what this read before G-22, which was one comparison and
    /// nothing else.
    fn condition(&mut self) -> Result<(), String> {
        let ty = self.expr()?;
        if ty != Ty::Int {
            return Err("a condition leaves a string and the test wants a \
truth value. Java refuses this too: an `if` takes a boolean and nothing it \
can be converted from"
                .into());
        }
        Ok(())
    }

    /// `{ ... }`, returning the operations inside it.
    ///
    /// THE OPERATIONS COME BACK OUT RATHER THAN STAYING IN THE LIST, because
    /// [`Op::If`] HOLDS its arms: the stack form's control flow is
    /// structured, so an arm is a program and not a stretch between labels.
    /// `split_off` is what takes it back.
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
    ///
    /// `else if` IS AN `if` INSIDE THE `else`, which is what it is in the
    /// language too - Java has no `elif` keyword, and the chain a calculator
    /// uses to pick an operator is this nested however it is laid out.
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
    /// THE CONDITION IS TAKEN BACK OUT OF THE LIST, exactly as an arm is:
    /// [`Op::While`] holds it, because a loop has to work it out again on
    /// every round. `condition` writes into `self.ops` wherever it is called,
    /// so `split_off` is what moves it inside the loop - left where it
    /// landed, it would be computed once before the loop and the body could
    /// never change the answer.
    ///
    /// NO `do`, NO `for`, AND THEY ARE NOT THE SAME STATEMENT. `do { } while`
    /// runs its body before the first test and `for` has three clauses; both
    /// are refused by name rather than read as this.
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

    /// `try { ... } catch (CLASS NAME) { ... }`.
    ///
    /// ONE CLAUSE AND NO `finally`, and both of those are refused by name
    /// rather than read as this - a `finally` runs on BOTH paths and is a
    /// third list the form does not carry, and a second `catch` is a second
    /// table entry tried in order.
    ///
    /// THE CLASS IS READ AND THEN TRANSLATED INTO A KIND, which is where the
    /// two names this accepts come from. [`crate::lowering::Caught`] says why
    /// a kind rather than the name: the three machines share no exception
    /// hierarchy, so `"ArithmeticException"` handed to the CPython encoder is
    /// a class it cannot look up. `ArithmeticException` is what `7 / 0` throws
    /// on this machine and `Throwable` is the root, so those two are exactly
    /// the form's two kinds.
    ///
    /// `catch (Exception e)` IS REFUSED, and that is the interesting refusal
    /// rather than the obvious one. It would be easy to write it as the
    /// catch-all, and it is NOT one: `Exception` is a sibling of `Error`
    /// under `Throwable`, so a program catching it does not catch an
    /// `OutOfMemoryError` or a `StackOverflowError`. An encoder that wrote
    /// `catch_type = 0` for it would produce a class that handles strictly
    /// more than the Java source does - a wrong answer that runs, prints and
    /// passes every test with no error in it.
    ///
    /// THE CAUGHT VARIABLE IS READ AND DROPPED. Java's syntax requires the
    /// name; this form has no kind for a reference, so nothing can be done
    /// with it - said here and in [`crate::lowering::Op::Try`] rather than
    /// left for a reader to find out by using it.
    fn try_statement(&mut self) -> Result<(), String> {
        self.word("try")?;
        let body = self.block()?;
        if matches!(self.peek(), Some(Token::Word(w)) if w == "finally") {
            return Err("a `finally` runs on the path that threw AND on the \
path that did not, so it is a third list of operations and not a second \
handler. The stack form carries a body and one handler, and writing the \
block once would run it on one of the two paths - which is a program that \
silently skips its cleanup"
                .into());
        }
        self.word("catch")?;
        self.punct('(')?;
        let class = self
            .name()
            .map_err(|e| format!("`catch` wants an exception class, {e}"))?;
        let caught = match class.as_str() {
            "ArithmeticException" => Caught::DivideByZero,
            "Throwable" => Caught::Any,
            other => {
                return Err(format!(
                    "`catch ({other} ...)` is not one of the two things this \
form can express. It carries a KIND and not a class name, because the three \
machines underneath share no exception hierarchy - so the kinds are the ones \
all of them have: the arithmetic fault a division by zero raises, which is \
`ArithmeticException` here, and everything, which is `Throwable`. \
`catch (Exception e)` looks like the second and is not: `Exception` is a \
sibling of `Error`, so writing it as the catch-all would produce a class that \
handles more than the Java program does"
                ))
            }
        };
        self.name()
            .map_err(|e| format!("`catch` wants a name for the exception, {e}"))?;
        self.punct(')')?;
        let handler = self.block()?;
        if matches!(self.peek(), Some(Token::Word(w)) if w == "catch") {
            return Err("a second `catch` is a second exception table entry, \
tried after the first. The stack form carries one handler per `try`, and a \
second clause read as part of the first would catch what the program meant \
to let through"
                .into());
        }
        self.ops.push(Op::Try { body, caught, handler });
        Ok(())
    }

    /// `throw new RuntimeException(EXPR);`.
    ///
    /// THE MESSAGE IS AN EXPRESSION AND NOT A LITERAL, which costs nothing
    /// here and is what makes [`crate::lowering::Op::Throw`] take its message
    /// off the stack: `throw new RuntimeException("n was " + n)` is the form a
    /// real program uses, and an operation carrying a `String` field could not
    /// express it.
    ///
    /// `RuntimeException` AND NOT `Exception`, because `Exception` is CHECKED:
    /// a method that can throw one has to declare it, and `main` here does
    /// not. javac refuses the program this would be compiling.
    fn throw_statement(&mut self) -> Result<(), String> {
        self.word("throw")?;
        self.word("new")?;
        self.word("RuntimeException").map_err(|e| {
            format!(
                "`throw new` wants `RuntimeException`, {e}. `Exception` is \
checked - a `main` that can throw one has to declare it - and this front end \
builds the unchecked one, which is what a `throw` with no declaration means"
            )
        })?;
        self.punct('(')?;
        let t = self.expr()?;
        if t != Ty::Str {
            return Err(format!(
                "`new RuntimeException` is given {} and the constructor this \
calls takes a string message",
                t.word()
            ));
        }
        self.punct(')')?;
        self.punct(';')?;
        self.ops.push(Op::Throw);
        Ok(())
    }

    /// One statement.
    ///
    /// A METHOD RATHER THAN A LOOP BODY, because a block is a list of
    /// statements and a statement can be a block - which is the shape control
    /// flow has in every language here, and the reason this could not stay
    /// inline in `compile`.
    /// The body of a method that hands a value back.
    ///
    /// `return EXPR;` IS REQUIRED AND JAVA REQUIRES IT TOO: a method with a
    /// result whose body can reach the closing brace is `missing return
    /// statement` there. So the rule is the language's rather than a
    /// narrowing.
    fn method_body(&mut self, ret: Ty) -> Result<(), String> {
        self.punct('{')?;
        loop {
            match self.peek() {
                None => return Err("the program ends inside a method".into()),
                Some(Token::Punct('}')) => {
                    return Err("a method with a result ends without one. Java \
refuses that too - `missing return statement`"
                        .into())
                }
                Some(Token::Word(w)) if w == "return" => {
                    // THE LINE THE `return` IS ON, recorded the way every
                    // other statement here records one: the attribute maps a
                    // bytecode offset to a source line, and a method whose
                    // only statement had no marker would put its whole body
                    // on the line before it.
                    let line = self.lines.get(self.at).copied().unwrap_or(1);
                    self.at += 1;
                    let mark = self.ops.len();
                    let ty = self.expr()?;
                    if ty != ret {
                        return Err(format!(
                            "this method hands back {} and declares {}",
                            ty.word(),
                            ret.word()
                        ));
                    }
                    self.punct(';')?;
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
        // THE MARKER GOES IN FRONT OF WHAT THE STATEMENT EMITTED, and only
        // when it emitted something. A `Scanner` declaration produces no
        // operations at all, and a marker in front of nothing would attribute
        // the NEXT statement's bytes to this line - and `compile` below counts
        // operations to decide whether `main` does anything, so a marker there
        // would also make an empty method look like a program.
        //
        // INSERTED RATHER THAN PUSHED FIRST, because the line is known before
        // the statement is read but whether anything came of it is known only
        // after.
        if self.ops.len() > mark && line > 0 {
            self.ops.insert(mark, Op::Line(line));
        }
        Ok(())
    }

    /// One statement, without the position in front of it.
    fn one_statement(&mut self) -> Result<(), String> {
        // `Scanner NAME = new Scanner(System.in);` - declared once, which
        // is what the encoder does underneath for the same reason: a Scanner
        // buffers, so two of them on `System.in` means the first swallows
        // everything and the second finds nothing.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "Scanner") {
            self.at += 1;
            let name = self
                .name()
                .map_err(|e| format!("`Scanner` wants a name, {e}"))?;
            self.punct('=')?;
            self.word("new")?;
            self.word("Scanner")?;
            self.punct('(')?;
            self.word("System")?;
            self.punct('.')?;
            self.word("in")?;
            self.punct(')')?;
            self.punct(';')?;
            if self.scanner.is_some() {
                return Err("a second Scanner on `System.in`. The first one \
buffers what it reads, so the second finds nothing - this is refused rather \
than compiled into a program that reads one number and then throws"
                    .into());
            }
            self.scanner = Some(name);
            return Ok(());
        }
        // `int NAME = EXPR;` and `String NAME = EXPR;` - two types where
        // there was one, which is what remembering an operator needs.
        let declared = match self.peek() {
            Some(Token::Word(w)) if w == "int" => Some(Ty::Int),
            Some(Token::Word(w)) if w == "String" => Some(Ty::Str),
            Some(Token::Word(w)) if w == "double" => Some(Ty::Float),
            _ => None,
        };
        // `int[] NAME = {3, 4};` - AN ARRAY DECLARATION, read before the
        // plain one because `int` starts both and the brackets are what tell
        // them apart. `int NAME[]` is the other spelling Java allows and is
        // refused by name below rather than read as this one.
        if declared == Some(Ty::Int)
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('[')))
            && matches!(self.t.get(self.at + 2), Some(Token::Punct(']')))
        {
            self.at += 3;
            let name = self
                .name()
                .map_err(|e| format!("`int[]` wants a name, {e}"))?;
            if self.vars.contains_key(&name) || self.arrays.contains_key(&name) {
                return Err(format!(
                    "`{name}` is declared a second time. Java refuses that by name - \
`variable {name} is already defined`"
                ));
            }
            self.punct('=')?;
            if matches!(self.peek(), Some(Token::Word(w)) if w == "new") {
                return Err(format!(
                    "`int[] {name} = new int[...]`. This form has the literal `{{3, 4}}` and \
no `new`: a `new int[n]` is a length decided at run time and a run of zeroes, and neither \
the length nor the zeroing is something this shape carries"
                ));
            }
            let len = self.array_literal(&name)?;
            self.punct(';')?;
            self.arrays.insert(name, len);
            return Ok(());
        }
        if let Some(want) = declared {
            let keyword = want.word();
            self.at += 1;
            let name = self
                .name()
                .map_err(|e| format!("`{keyword}` wants a name, {e}"))?;
            self.punct('=')?;
            let mark = self.ops.len();
            let ty = self.expr()?;
            // `double d = 7;` IS LEGAL JAVA, and this is the widening that
            // makes it so. The narrowing the other way is NOT - `int n = 3.5;`
            // is `possible lossy conversion` there and needs a cast - so only
            // this direction is taken, and the refusal below catches the
            // other.
            let ty = if want == Ty::Float && ty == Ty::Int {
                self.ops.insert(mark, Op::IntToFloat);
                Ty::Float
            } else {
                ty
            };
            if ty != want {
                return Err(format!(
                    "a `{keyword}` is given something that is not one. Java \
refuses that too"
                ));
            }
            self.punct(';')?;
            self.vars.insert(name.clone(), want);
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
        // `NAME = EXPR;` - AN ASSIGNMENT. A Java local is storage and this
        // writes it: the stack form already has [`Op::Store`], which is what
        // a declaration lowers to, so an assignment is the same operation
        // without the type in front of it. A local's slot is decided by name
        // in `locals()`, so storing to it twice writes the same slot - which
        // is what the statement means and what a loop will need.
        //
        // `=` AND NOT `==`: the comparison is two characters, so the token
        // after decides which of the two this is before anything is consumed.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if self.vars.contains_key(&w)
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')))
                && !matches!(self.t.get(self.at + 2), Some(Token::Punct('=')))
            {
                self.at += 2;
                let want = self.vars[&w];
                let ty = self.expr()?;
                if ty != want {
                    return Err(format!(
                        "`{w}` is a {} and is assigned a {}. Java refuses that too",
                        want.word(),
                        ty.word()
                    ));
                }
                self.punct(';')?;
                self.ops.push(Op::Store(w));
                return Ok(());
            }
        }
        // System.out.println(EXPR);
        self.word("System")?;
        self.punct('.')?;
        self.word("out")?;
        self.punct('.')?;
        self.word("println")?;
        self.punct('(')?;
        let t = self.expr()?;
        if t != Ty::Str {
            // `println(int)` is a real overload and this does not pick
            // overloads, so it is refused rather than printed as a string
            // that happens to look right.
            return Err("`println` is given something that is not a string. \
This front end has one overload and does not choose between them"
                .into());
        }
        self.punct(')')?;
        self.punct(';')?;
        self.ops.push(Op::PrintLine);
        Ok(())
    }
}

/// The type a Java type name means here, or nothing for one outside the set.
///
/// `void` IS NOT ONE OF THEM AND IS NOT AN ERROR EITHER: a method handing
/// nothing back is `main`, which is read on its own, and any other such
/// method cannot be called from an expression - which is the only place a
/// program in this subset calls anything.
fn type_named(w: &str) -> Option<Ty> {
    match w {
        "int" => Some(Ty::Int),
        "double" => Some(Ty::Float),
        "String" => Some(Ty::Str),
        _ => None,
    }
}

/// Whether this word is a modifier a member may carry.
///
/// READ AND THEN IGNORED, and what makes that honest is that none of them
/// changes the program this encoder writes: every method it emits is
/// `public static`, because a class with no instances has nothing else to be.
/// `final` on a method forbids overriding and there is no subclass here;
/// `private` hides it from other classes and there is one class.
fn modifier(w: &str) -> bool {
    matches!(w, "public" | "private" | "protected" | "static" | "final")
}

/// Every method the class declares, with its parameters and its result.
///
/// A PASS OVER THE TOKENS BEFORE ANY BODY IS READ, and the DEPTH is what
/// makes it a pass over MEMBERS: a member sits at depth one, inside the
/// class's braces and outside any method's, so the scan knows a declaration
/// from a call without parsing either. `System.out.println(` at depth two is
/// not a member, and a scan that looked only for `WORD WORD (` would have
/// taken it for one.
fn signatures(
    t: &[Token],
) -> Result<std::collections::BTreeMap<String, (Vec<(String, Ty)>, Ty)>, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < t.len() {
        match &t[i] {
            Token::Punct('{') => {
                depth += 1;
                i += 1;
                continue;
            }
            Token::Punct('}') => {
                depth -= 1;
                i += 1;
                continue;
            }
            _ => {}
        }
        if depth != 1 {
            i += 1;
            continue;
        }
        // AN ANNOTATION SITS ABOVE THE MEMBER IT IS ON, so it is read past
        // here and read properly by the parser - this pass is only after the
        // signature.
        let mut j = i;
        while matches!(t.get(j), Some(Token::Punct('@'))) {
            j += 2;
            if matches!(t.get(j), Some(Token::Punct('('))) {
                let mut d = 0i32;
                while j < t.len() {
                    match t[j] {
                        Token::Punct('(') => d += 1,
                        Token::Punct(')') => {
                            d -= 1;
                            if d == 0 {
                                j += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
            }
        }
        while matches!(t.get(j), Some(Token::Word(w)) if modifier(w)) {
            j += 1;
        }
        let kind = match t.get(j) {
            Some(Token::Word(w)) => w.clone(),
            _ => {
                i += 1;
                continue;
            }
        };
        j += 1;
        // `String[] args` IS A TYPE WITH BRACKETS, and `main`'s is the only
        // one in this subset: an array is a type this form has no kind for,
        // so it is read where `main` declares it and refused anywhere else.
        while matches!(t.get(j), Some(Token::Punct('['))) {
            j += 2;
        }
        let name = match t.get(j) {
            Some(Token::Word(w)) => w.clone(),
            _ => {
                i += 1;
                continue;
            }
        };
        j += 1;
        if !matches!(t.get(j), Some(Token::Punct('('))) {
            i += 1;
            continue;
        }
        j += 1;
        let mut params: Vec<(String, Ty)> = Vec::new();
        let mut bad = false;
        while !matches!(t.get(j), Some(Token::Punct(')'))) {
            if j >= t.len() {
                return Err(format!("`{name}`'s parameters are never closed"));
            }
            if !params.is_empty() {
                if !matches!(t.get(j), Some(Token::Punct(','))) {
                    return Err(format!(
                        "`{name}`'s parameters want `,`, found {}",
                        describe(t.get(j))
                    ));
                }
                j += 1;
            }
            let pty = match t.get(j) {
                Some(Token::Word(w)) => w.clone(),
                other => {
                    return Err(format!(
                        "`{name}`'s parameter wants a type, found {}",
                        describe(other)
                    ))
                }
            };
            j += 1;
            let array = matches!(t.get(j), Some(Token::Punct('[')));
            while matches!(t.get(j), Some(Token::Punct('['))) {
                j += 2;
            }
            let pname = match t.get(j) {
                Some(Token::Word(w)) => w.clone(),
                other => {
                    return Err(format!(
                        "`{name}`'s parameter wants a name, found {}",
                        describe(other)
                    ))
                }
            };
            j += 1;
            if name == "main" {
                // `main`'s parameter is `String[] args` and nothing reads it.
                bad = true;
                params.push((pname, Ty::Str));
                continue;
            }
            if array {
                return Err(format!(
                    "`{name}`'s parameter `{pname}` is an array, which this \
form has no kind for"
                ));
            }
            let k = type_named(&pty).ok_or_else(|| {
                format!(
                    "`{pty}` is not a type this reads. `int`, `double` and \
`String` are, and the rest are refused by name rather than read as the nearest \
one - a width, a sign or a class this form has no kind for"
                )
            })?;
            params.push((pname, k));
        }
        j += 1;
        if name == "main" {
            let _ = bad;
            i = j;
            continue;
        }
        let ret = type_named(&kind).ok_or_else(|| {
            if kind == "void" {
                format!(
                    "`{name}` hands nothing back. A `void` method cannot be \
called from an expression, and an expression is the only place a program in \
this subset calls anything"
                )
            } else {
                format!("`{kind}` is not a type this reads")
            }
        })?;
        if out.insert(name.clone(), (params, ret)).is_some() {
            return Err(format!("`{name}` is declared twice. Java would call \
that an overload, and this form tells methods apart by name alone"));
        }
        i = j;
    }
    Ok(out)
}

/// Read a Java file: the class, every member it declares, and nothing
/// required of the whole.
///
/// ONE CLASS, AND AS MANY STATIC METHODS IN IT AS THE FILE DECLARES. What
/// used to be here read `public static void main` and nothing else, which is
/// the whole of what G-10 of the register was about.
///
/// THE OTHER HALF OF WHAT `compile` USED TO BE - see
/// [`crate::lowering::StackReading`] for why the question was split. G-04 is
/// measured here.
pub fn read(src: &str) -> Result<crate::lowering::StackReading, String> {
    let (tokens, lines) = crate::tokens::lex_dialect(src, &dialect())?;
    let funcs = signatures(&tokens)?;
    let mut r = reader(&tokens, &lines, 0, &funcs);

    // `import java.util.Scanner;`, WHICH JAVA REQUIRES for the short name
    // used below. Nothing is resolved out of it - the encoder knows the class
    // - but a file using `Scanner` without the import does not compile in
    // Java, so one that leaves it out should not compile here.
    if matches!(r.peek(), Some(Token::Word(w)) if w == "import") {
        r.at += 1;
        r.word("java")?;
        r.punct('.')?;
        r.word("util")?;
        r.punct('.')?;
        r.word("Scanner")?;
        r.punct(';')?;
    }

    // THE ANNOTATIONS ON THE TYPE, which is where a real file carries one -
    // above `public class`, often on line 1. This is the position G-04 of the
    // register is about.
    r.annotations()?;

    // public class NAME {
    r.word("public")?;
    r.word("class")?;
    let name = r.name()?;
    r.punct('{')?;

    let mut at = r.at;
    let mut entry: Option<(Vec<Op>, usize)> = None;
    let mut others: Vec<crate::lowering::StackFunc> = Vec::new();

    while !matches!(tokens.get(at), Some(Token::Punct('}'))) {
        if at >= tokens.len() {
            return Err("the program ends inside the class".into());
        }
        let mut m = reader(&tokens, &lines, at, &funcs);
        // AND THE ANNOTATIONS ON THE MEMBER, which is the other position: an
        // annotation is written above the member it is on.
        m.annotations()?;
        while matches!(m.peek(), Some(Token::Word(w)) if modifier(w)) {
            m.at += 1;
        }
        let kind = match m.peek().cloned() {
            Some(Token::Word(w)) => {
                m.at += 1;
                w
            }
            other => {
                return Err(format!(
                    "a member wants a type, found {}",
                    describe(other.as_ref())
                ))
            }
        };
        while matches!(m.peek(), Some(Token::Punct('['))) {
            m.at += 2;
        }
        let member = m.name()?;
        if member == "main" {
            if kind != "void" {
                return Err(format!(
                    "`main` hands back `{kind}`, and a runtime starts the one \
that hands back nothing"
                ));
            }
            m.punct('(')?;
            m.word("String")?;
            m.punct('[')?;
            m.punct(']')?;
            let _args = m.name()?;
            m.punct(')')?;
            m.punct('{')?;
            // Statements, until the method closes.
            let mut statements = 0usize;
            while !matches!(m.peek(), Some(Token::Punct('}'))) {
                if m.peek().is_none() {
                    return Err("the program ends inside `main`".into());
                }
                let before = m.ops.len();
                m.statement()?;
                // A `Scanner` DECLARATION EMITS NOTHING, which is why this
                // counts operations rather than statements: the check below
                // asks whether the program does anything, and a program that
                // only declares a Scanner does not.
                if m.ops.len() > before {
                    statements += 1;
                }
            }
            m.punct('}')?;
            at = m.at;
            let mut ops = m.ops;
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
        m.punct('(')?;
        for (i, (pname, k)) in want.iter().enumerate() {
            if i > 0 {
                m.punct(',')?;
            }
            m.at += 2; // the type and the name, read by the first pass
            if m.vars.insert(pname.clone(), *k).is_some() {
                return Err(format!(
                    "`{member}` declares two parameters called `{pname}`"
                ));
            }
        }
        m.punct(')')?;
        m.method_body(ret)?;
        at = m.at;
        others.push(crate::lowering::StackFunc {
            name: member,
            params: want.iter().map(|(n, k)| (n.clone(), kind_of(*k))).collect(),
            returns: Some(kind_of(ret)),
            ops: m.ops,
        });
    }
    at += 1; // the class's closing brace
    if at != tokens.len() {
        return Err(format!(
            "{} token(s) after the class closes",
            tokens.len() - at
        ));
    }

    Ok(crate::lowering::StackReading {
        name,
        entry,
        functions: others,
    })
}

/// Read a Java file AND require a program of it.
///
/// The two requirements below are what tells this from [`read`], and both
/// are the ones this function has always made: a runtime needs something to
/// start, and a gate over what a program printed must not pass on a file
/// that prints nothing.
pub fn compile(src: &str) -> Result<StackProgram, String> {
    let file = read(src)?;
    let (ops, statements) = file.entry.ok_or(
        "this class declares no `main`, so there is nothing for a runtime to \
start",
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
        scanner: None,
        funcs: funcs.clone(),
        arrays: std::collections::BTreeMap::new(),
    }
}

/// The program the Java row of `tools/emitter.sh` compiles.
///
/// `%s` is the class name, which a JVM requires to match its file.
pub const DEMO: &str = "public class %s {\n    \
public static void main(String[] args) {\n        \
System.out.println(\"librarian \" + (3 + 4));\n    }\n}\n";

/// [`DEMO`] with the class named.
pub fn demo(name: &str) -> String {
    DEMO.replace("%s", name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THE EVERYDAY OPERATORS, IN JAVA'S OWN PRECEDENCE ORDER - which is not
    /// the same order as Kotlin's, the language that shares this encoder.
    #[test]
    fn the_everyday_operators_read_in_javas_precedence_order() {
        let p = compile(r#"public class G {
    public static void main(String[] args) {
        int n = 0;
        if (3 < 4 && (3 & 1) == 1) {
            n = (3 | 4) + ((1 << 3) - 8);
        }
        System.out.println("librarian " + n);
    }
}
"#)
            .expect("the operators row's own program");
        for want in ["LtInt", "AndInt", "OrInt", "ShlInt", "AndAlso"] {
            assert!(
                p.every().iter().any(|o| format!("{o:?}").starts_with(want)),
                "no {want} in {:?}",
                p.ops
            );
        }
        p.depth().expect("the short-circuit and the branch both balance");

        // `||` IS NAMED RATHER THAN MIS-PARSED as two bitwise ones, which is
        // the difference between a missing operator and a missing operand.
        let e = compile(
            "public class G { public static void main(String[] a) { int n = 0; \
if (3 < 4 || 1 == 1) { n = 7; } System.out.println(\"\" + n); } }",
        )
        .expect_err("`||` is not read");
        assert!(e.contains("`||` is not read here"), "{e}");

        // AND `&` IS LOOSER THAN `==` IN JAVA, so `3 & 1 == 1` is
        // `3 & (1 == 1)` - which is what the operation order shows: the
        // equality is emitted before the and.
        //
        // JAVA ITSELF THEN REFUSES THAT PROGRAM and this front end does
        // not, which is worth setting down rather than leaving to be
        // found: `int & boolean` does not compile there, and the two
        // lowered forms have no boolean to refuse it with - a truth value
        // IS an integer in both of them, which `Op::EqStr` says in as many
        // words. So what is asserted here is the precedence, which is this
        // reader's job, and not the type rule, which is not.
        let p = compile(
            "public class G { public static void main(String[] a) { int n = 3 & 1 == 1; \
System.out.println(\"\" + n); } }",
        )
        .expect("the precedence is read; the type rule is Java's own");
        let order: Vec<String> = p.every().iter().map(|o| format!("{o:?}")).collect();
        let eq = order.iter().position(|o| o == "EqInt").expect("an equality");
        let and = order.iter().position(|o| o == "AndInt").expect("an and");
        assert!(eq < and, "`&` bound tighter than `==`: {order:?}");
    }

    #[test]
    fn the_demo_compiles_to_the_program_the_encoder_wants() {
        let p = compile(&demo("Demo")).expect("the demo is in the subset");
        assert_eq!(p.name, "Demo");
        assert_eq!(
            p.ops,
            vec![
                // THE POSITION COMES FIRST AND THE DEMO'S ONE STATEMENT IS ON
                // LINE 3, which is asserted rather than skipped past: a
                // marker carrying the wrong number writes a
                // `LineNumberTable` that sends a stack trace to the wrong
                // statement, and nothing downstream can tell.
                Op::Line(3),
                Op::Str("librarian ".into()),
                Op::Int(3),
                Op::Int(4),
                Op::AddInt,
                Op::IntToStr,
                Op::Concat,
                Op::PrintLine,
                Op::Return,
            ],
            "the lowering is not what crate::jvm reads"
        );
        p.depth().expect("and it balances");
    }

    /// THE DECISION THAT MAKES THIS A BINDER AND NOT A PARSER. The same `+`
    /// is two operations and only the types say which.
    #[test]
    fn the_same_plus_adds_or_joins_depending_on_what_it_is_given() {
        let ints = compile(
            "public class T { public static void main(String[] a) { \
System.out.println(\"\" + (1 + 2)); } }",
        )
        .expect("compiles");
        assert!(ints.ops.contains(&Op::AddInt), "{:?}", ints.ops);

        let strs = compile(
            "public class T { public static void main(String[] a) { \
System.out.println(\"a\" + \"b\"); } }",
        )
        .expect("compiles");
        assert!(!strs.ops.contains(&Op::AddInt), "{:?}", strs.ops);
        assert!(!strs.ops.contains(&Op::IntToStr), "no number to convert");
    }

    /// An integer on the LEFT has to be converted where it is produced,
    /// because by the time the operator is reached it is underneath.
    #[test]
    fn an_integer_before_a_string_is_converted_in_the_right_place() {
        let p = compile(
            "public class T { public static void main(String[] a) { \
System.out.println(1 + \"x\"); } }",
        )
        .expect("compiles");
        assert_eq!(
            p.ops,
            vec![
                // One line, because the whole program is written on one.
                Op::Line(1),
                Op::Int(1),
                Op::IntToStr,
                Op::Str("x".into()),
                Op::Concat,
                Op::PrintLine,
                Op::Return,
            ],
            "the conversion is in the wrong place: {:?}",
            p.ops
        );
        p.depth().expect("and it balances");
    }

    #[test]
    fn two_statements_print_twice() {
        let p = compile(
            "public class T { public static void main(String[] a) { \
System.out.println(\"x\"); System.out.println(\"y\"); } }",
        )
        .expect("compiles");
        assert_eq!(p.ops.iter().filter(|o| **o == Op::PrintLine).count(), 2);
    }

    /// Comments are ordinary, and a program with one is an ordinary program.
    #[test]
    fn comments_are_read_past_rather_than_refused() {
        let p = compile(
            "// a line\npublic class T { /* and a block */ public static void \
main(String[] a) { System.out.println(\"x\"); } }",
        )
        .expect("compiles");
        assert_eq!(p.name, "T");
    }

    /// WHAT IT CANNOT READ, IT REFUSES BY NAME. A front end that skipped
    /// what it did not know would compile a different program from the one
    /// on the page and nothing downstream could tell.
    /// THE ONE THAT MATTERS IN JAVA. `==` on strings compares references, so
    /// it is false however the input is spelled - and true between two
    /// literals, because the compiler pools them. So the bug passes every
    /// test written with literals. It is refused by name here, and the Kotlin
    /// file beside this one accepts the same two characters.
    #[test]
    fn equality_between_strings_is_equals_and_not_the_operator() {
        let src = |cond: &str| {
            format!(
                "import java.util.Scanner;\npublic class T {{ public static \
void main(String[] a) {{ Scanner in = new Scanner(System.in); String op = \
in.next(); if ({cond}) {{ System.out.println(\"yes\"); }} }} }}"
            )
        };
        let p = compile(&src("op.equals(\"+\")")).expect("`equals` is the Java way");
        assert!(p.ops.iter().any(|o| matches!(o, Op::EqStr)), "{:?}", p.ops);
        assert!(p.ops.iter().any(|o| matches!(o, Op::ReadStr)), "{:?}", p.ops);

        let e = compile(&src("op == \"+\"")).expect_err("that compares references");
        assert!(e.contains("compares references"), "{e}");

        // And Kotlin, which shares the encoder below this, writes the one
        // Java refuses.
        crate::kotlin::compile(
            "fun main() { val op = readLine()!!\n if (op == \"+\") { \
println(\"yes\") } }",
            "T",
        )
        .expect("Kotlin's `==` calls equals");
    }

    /// `else if` is an `if` inside the `else`, which is what the language
    /// makes of it too.
    #[test]
    fn an_else_if_chain_nests_and_every_arm_balances() {
        let p = compile(
            "import java.util.Scanner;\npublic class T { public static void \
main(String[] a) { Scanner in = new Scanner(System.in); int x = in.nextInt(); \
String op = in.next(); if (op.equals(\"+\")) { System.out.println(\"a\"); } \
else if (op.equals(\"-\")) { System.out.println(\"b\"); } else { \
System.out.println(\"c\"); } } }",
        )
        .expect("a chain");
        let nested = p.ops.iter().any(|o| match o {
            Op::If { otherwise, .. } => otherwise.iter().any(|o| matches!(o, Op::If { .. })),
            _ => false,
        });
        assert!(nested, "the chain did not nest: {:?}", p.ops);
        p.depth().expect("every arm leaves the stack as it found it");
        assert_eq!(
            p.locals().expect("the kinds work out"),
            vec![("x".to_string(), crate::lowering::Kind::Int),
                 ("op".to_string(), crate::lowering::Kind::Str)]
        );
    }

    #[test]
    fn anything_outside_the_subset_is_refused_and_says_what_it_found() {
        // A DECLARATION WITHOUT AN INITIALISER IS STILL REFUSED, and this
        // assertion used to be that no declaration could be read at all.
        // Java allows `int x;` and this subset does not: a local nothing
        // wrote is whatever the frame held, so the value has to come from the
        // program rather than from luck.
        let e = compile("public class T { public static void main(String[] a) \
{ int x; } }")
            .expect_err("a declaration needs its value");
        assert!(e.contains("expected `=`"), "{e}");

        // AND ONE WITH AN INITIALISER NOW COMPILES, which is what a
        // calculator needs in order to hold the number it read. A test of a
        // limit has to go when the limit does, or the suite is asserting that
        // finished work is absent.
        let p = compile("public class T { public static void main(String[] a) \
{ int x = 1; System.out.println(\"a\" + x); } }")
            .expect("a declaration and a use of it");
        assert!(
            p.ops.contains(&Op::Store("x".into()))
                && p.ops.contains(&Op::Load("x".into())),
            "{:?}",
            p.ops
        );

        let e = compile("class T {}").expect_err("no `public`");
        assert!(e.contains("expected `public`"), "{e}");

        let e = compile("public class T { public static void main(String[] a) \
{ System.out.println(1 + 2); } }")
            .expect_err("println of an int picks an overload");
        assert!(e.contains("does not choose between them"), "{e}");

        let e = compile("public class T { public static void main(String[] a) \
{ System.out.println(\"x\"); } } extra")
            .expect_err("trailing tokens");
        assert!(e.contains("after the class closes"), "{e}");
    }

    #[test]
    fn an_empty_main_is_refused_because_the_row_asks_what_it_printed() {
        let e = compile("public class T { public static void main(String[] a) { } }")
            .expect_err("nothing to print");
        assert!(e.contains("prints nothing"), "{e}");
    }

    /// The shared lexer is in `crate::tokens` and tested there. What is
    /// Java's own is WHICH punctuation it accepts, and that is here.
    #[test]
    fn java_accepts_its_own_punctuation_and_no_other_languages() {
        lex("a[0].b(1);").expect("all of it is Java's");
        // `!` IS JAVA'S NOW, for the same reason `@` is below: `!=` arrived
        // with G-22, so the test of that limit goes with the limit.
        lex("a != b").expect("`!=` is the inequality");
        let e = lex("#[allow(unused)]").expect_err("`#` is Rust's");
        assert!(e.contains("not a character this reads"), "{e}");
        // `@` IS JAVA'S NOW, and this test used to assert the lexer stopped on
        // it. A test of a limit has to go when the limit does, or the suite
        // asserts that finished work is absent - and what the character means
        // is asserted below rather than here.
        lex("@SuppressWarnings(\"unused\")").expect("`@` is the annotation sigil");
    }

    /// `@` IS THE CHARACTER G-04 OF THE REGISTER NAMED, and the line between
    /// the annotation that is read and the ones that are refused is RETENTION:
    /// `@SuppressWarnings` never reaches the class file, and everything else
    /// either does or is a check this subset cannot make.
    #[test]
    fn the_source_retained_annotation_is_read_and_the_rest_are_refused_by_name() {
        // ON THE TYPE, which is where a real file carries one.
        let p = compile(
            "@SuppressWarnings(\"unused\")\npublic class T { public static void \
main(String[] a) { System.out.println(\"librarian \" + (3 + 4)); } }",
        )
        .expect("an annotation above the class");
        assert_eq!(p.name, "T");
        assert!(p.ops.contains(&Op::AddInt), "the annotation swallowed the program");

        // AND ON THE METHOD, which is the other position.
        compile(
            "public class T {\n    @SuppressWarnings(\"unused\")\n    public \
static void main(String[] a) { System.out.println(\"x\"); }\n}",
        )
        .expect("an annotation above the method");

        // SEVERAL, AND AN ARGUMENT LIST WITH BRACES IN IT.
        compile(
            "@SuppressWarnings({\"unused\", \"rawtypes\"})\n@SuppressWarnings(\"all\")\n\
public class T { public static void main(String[] a) { System.out.println(\"x\"); } }",
        )
        .expect("two of them, and a brace-wrapped list");

        // THE ONES THAT WOULD LOSE SOMETHING ARE NAMED. `@Deprecated` is in
        // the class file at run time; `@Override` is a check with no supertype
        // here; a framework's annotation is read by the framework.
        for annotation in ["Deprecated", "Override", "Entity", "Test"] {
            let e = compile(&format!(
                "@{annotation}\npublic class T {{ public static void \
main(String[] a) {{ System.out.println(\"x\"); }} }}"
            ))
            .expect_err("that one is not source-retained");
            assert!(
                e.contains("is not an annotation this front end reads"),
                "{annotation}: {e}"
            );
        }
    }

    /// `catch (Exception e)` IS REFUSED, AND THAT IS THE INTERESTING REFUSAL.
    /// It would be easy to write as the catch-all and it is NOT one:
    /// `Exception` is a sibling of `Error` under `Throwable`, so a program
    /// catching it does not catch an `OutOfMemoryError`. An encoder that
    /// wrote a zero catch type for it would produce a class handling strictly
    /// more than the Java source does - which runs, prints, and is wrong.
    #[test]
    fn a_catch_names_a_class_and_the_two_it_can_mean_are_the_two_kinds() {
        let p = compile(
            "public class T { public static void main(String[] a) { int n = 0; \
try { n = 7 / 0; } catch (ArithmeticException e) { n = 3 + 4; } \
System.out.println(\"librarian \" + n); } }\n",
        )
        .expect("the arithmetic clause compiles");
        let tries = p
            .ops
            .iter()
            .filter(|o| matches!(o, Op::Try { caught: Caught::DivideByZero, .. }))
            .count();
        assert_eq!(tries, 1, "no try for the arithmetic kind: {:?}", p.ops);

        let any = compile(
            "public class T { public static void main(String[] a) { int n = 0; \
try { throw new RuntimeException(\"x\"); } catch (Throwable t) { n = 7; } \
System.out.println(\"librarian \" + n); } }\n",
        )
        .expect("`Throwable` and a throw compile");
        assert!(
            any.ops
                .iter()
                .any(|o| matches!(o, Op::Try { caught: Caught::Any, .. })),
            "`catch (Throwable t)` is not the catch-all: {:?}",
            any.ops
        );

        for (src, want) in [
            (
                "public class T { public static void main(String[] a) { \
try { int n = 1; } catch (Exception e) { } } }\n",
                "sibling of `Error`",
            ),
            (
                "public class T { public static void main(String[] a) { \
try { int n = 1; } finally { } } }\n",
                "third list",
            ),
            (
                "public class T { public static void main(String[] a) { \
try { int n = 1; } catch (Throwable t) { } catch (Throwable u) { } } }\n",
                "second `catch`",
            ),
        ] {
            let why = compile(src).err().unwrap_or_default();
            assert!(
                why.contains(want),
                "the refusal does not say {want:?}: {why:?}"
            );
        }
    }

}
