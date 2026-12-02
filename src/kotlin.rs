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

/// What a type is called in a message.
fn name_of(t: Ty) -> &'static str {
    match t {
        Ty::Int => "number",
        Ty::Str => "string",
    }
}

struct Reader<'a> {
    t: &'a [Token],
    at: usize,
    ops: Vec<Op>,
    /// What each `val` holds.
    vars: std::collections::BTreeMap<String, Ty>,
    /// Which of them a `var` made, so a `val` can be refused by name when
    /// something assigns to it.
    mutable: std::collections::BTreeSet<String>,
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

    /// `A == B` on two strings, left as 1 or 0 for the branch.
    ///
    /// `==` IS THE RIGHT SPELLING HERE AND THE WRONG ONE IN JAVA, on the same
    /// two characters, and the two languages share the encoder underneath. In
    /// Kotlin `==` calls `equals`; in Java it compares references, so
    /// [`crate::java`] refuses it by name and reads `a.equals(b)` instead.
    /// That is the sharpest difference the pair has, and it is one operator
    /// wide.
    fn condition(&mut self) -> Result<(), String> {
        let left = self.expr()?;
        self.punct('=').map_err(|e| {
            format!("a condition here is `A == B`, and {e}")
        })?;
        self.punct('=').map_err(|e| {
            format!("a single `=` is an assignment and not a comparison, and {e}")
        })?;
        let right = self.expr()?;
        // KOTLIN'S `==` IS ONE OPERATOR OVER BOTH KINDS, and the form keeps
        // them apart because the JVM underneath cannot: `if_icmpeq` reads two
        // ints off the stack and `String.equals` is a call on a reference.
        if left == Ty::Int && right == Ty::Int {
            self.ops.push(Op::EqInt);
            return Ok(());
        }
        if left != Ty::Str || right != Ty::Str {
            return Err("`==` is given something that is not a string. This \
subset compares text and nothing else"
                .into());
        }
        self.ops.push(Op::EqStr);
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

    /// One statement: a `val`, a `var`, an `if`, a `while`, an assignment or
    /// a `println`.
    fn statement(&mut self) -> Result<(), String> {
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
            self.punct('=')?;
            let ty = self.expr()?;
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
        mutable: std::collections::BTreeSet::new(),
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
        r.statement()?;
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
        assert!(e.contains("`A == B`"), "{e}");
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
}
