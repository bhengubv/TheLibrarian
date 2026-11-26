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

use crate::lowering::{Op, StackProgram};
use crate::tokens::{describe, Token};

/// The punctuation a Kotlin program in this subset uses. No `[`, `]` or `;`
/// in the grammar above, and a semicolon is accepted where Java requires
/// one - which is the difference the parser leans on.
pub const PUNCT: &str = "{}();.+-*/,=!";

/// Turn Kotlin source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    crate::tokens::lex(src, PUNCT)
}

/// What an expression evaluates to. The same two as Java's, for the same
/// reason: `+` is addition or concatenation and only the types say which.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
}

struct Reader<'a> {
    t: &'a [Token],
    at: usize,
    ops: Vec<Op>,
    /// What each `val` holds.
    vars: std::collections::BTreeMap<String, Ty>,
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
            self.punct('.')?;
            self.word("toInt")?;
            self.punct('(')?;
            self.punct(')')?;
            self.ops.push(Op::ReadInt);
            return Ok(Ty::Int);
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
            let right = self.primary()?;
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

    fn expr(&mut self) -> Result<Ty, String> {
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
}

/// Read a Kotlin program and produce the stack form.
///
/// `name` is what the entry point's class will be called. Kotlin's own
/// compiler derives it from the FILE - `main.kt` becomes `MainKt` - because
/// a top-level function has no class of its own and the JVM requires one.
/// Here the caller says, for the same reason: the name belongs to the
/// container rather than to the program.
pub fn compile(src: &str, name: &str) -> Result<StackProgram, String> {
    let tokens = lex(src)?;
    let mut r = Reader {
        t: &tokens,
        at: 0,
        ops: Vec::new(),
        vars: std::collections::BTreeMap::new(),
    };

    // fun main() {
    r.word("fun")?;
    r.word("main")?;
    r.punct('(')?;
    r.punct(')')?;
    r.punct('{')?;

    let mut statements = 0usize;
    while !matches!(r.peek(), Some(Token::Punct('}'))) {
        if r.peek().is_none() {
            return Err("the program ends inside `main`".into());
        }
        // `val NAME = EXPR`, which is how a Kotlin local comes into being.
        // `var` would be the mutable one and nothing here reassigns, so the
        // immutable keyword is the honest one to read.
        if matches!(r.peek(), Some(Token::Word(w)) if w == "val") {
            r.at += 1;
            let name = match r.peek().cloned() {
                Some(Token::Word(n)) => {
                    r.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`val` wants a name, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.punct('=')?;
            let ty = r.expr()?;
            if matches!(r.peek(), Some(Token::Punct(';'))) {
                r.at += 1;
            }
            r.vars.insert(name.clone(), ty);
            r.ops.push(Op::Store(name));
            statements += 1;
            continue;
        }
        r.word("println")?;
        r.punct('(')?;
        let t = r.expr()?;
        if t != Ty::Str {
            return Err("`println` is given something that is not a string. \
This front end has one overload and does not choose between them"
                .into());
        }
        r.punct(')')?;
        // A SEMICOLON IS OPTIONAL IN KOTLIN, which is one of the few places
        // this subset can show the two languages apart. Java's parser
        // requires one; this accepts it and does not ask for it.
        if matches!(r.peek(), Some(Token::Punct(';'))) {
            r.at += 1;
        }
        r.ops.push(Op::PrintLine);
        statements += 1;
    }
    r.punct('}')?;
    if r.at != tokens.len() {
        return Err(format!(
            "{} token(s) after `main` closes",
            tokens.len() - r.at
        ));
    }
    if statements == 0 {
        return Err("`main` is empty, so the program prints nothing and the \
row it would satisfy asks what it printed"
            .into());
    }

    let mut ops = r.ops;
    ops.push(Op::Return);
    Ok(StackProgram {
        name: name.to_string(),
        ops,
    })
}

/// The program the Kotlin row of `tools/emitter.sh` compiles.
///
/// No class, no `String[] args`, no semicolon - which is the difference
/// between this row and the Java one, since both end in the same bytecode.
pub const DEMO: &str = "fun main() {\n    println(\"librarian \" + (3 + 4))\n}\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_compiles_to_the_program_the_encoder_wants() {
        let p = compile(DEMO, "DemoKt").expect("the demo is in the subset");
        assert_eq!(p.name, "DemoKt");
        assert_eq!(
            p.ops,
            vec![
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
        let j = crate::java::compile(&crate::java::demo("Demo")).expect("java");
        let k = compile(DEMO, "Demo").expect("kotlin");
        assert_eq!(j.ops, k.ops, "one encoder, two languages");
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

        let e = compile("fun other() { println(\"x\") }", "T").expect_err("not `main`");
        assert!(e.contains("expected `main`"), "{e}");

        let e = compile("fun main() { println(1 + 2) }", "T")
            .expect_err("println of an int picks an overload");
        assert!(e.contains("does not choose between them"), "{e}");

        let e = compile("fun main() { println(\"x\") } extra", "T")
            .expect_err("trailing tokens");
        assert!(e.contains("after `main` closes"), "{e}");
    }

    #[test]
    fn an_empty_main_is_refused_because_the_row_asks_what_it_printed() {
        let e = compile("fun main() { }", "T").expect_err("nothing to print");
        assert!(e.contains("prints nothing"), "{e}");
    }
}
