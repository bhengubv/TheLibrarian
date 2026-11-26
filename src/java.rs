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
//! public class NAME {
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

use crate::lowering::{Op, StackProgram};
pub use crate::tokens::{describe, Token};

/// The punctuation a Java program in this subset uses.
///
/// Declared rather than shared with the other front ends: `!` is Rust's and
/// `:` is Swift's, and a lexer that accepted every language's punctuation
/// would read a program none of them could have written.
pub const PUNCT: &str = "{}();[].+-*/,=";

/// Turn Java source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    crate::tokens::lex(src, PUNCT)
}

/// What an expression evaluates to.
///
/// Two of them, which is all the subset has - and all it needs for the one
/// decision this layer makes: `+` on two integers is addition and `+` with a
/// string is concatenation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
}

/// The parser and the binder, over one token list.
struct Reader<'a> {
    t: &'a [Token],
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

    /// A primary: a literal, or a parenthesised expression.
    fn primary(&mut self) -> Result<Ty, String> {
        // `in.nextInt()`, WHICH IS HOW JAVA READS A NUMBER. The receiver has
        // to be the Scanner this program declared: `nextInt` on anything else
        // is a method this front end does not know, and saying so is better
        // than reading it as a read.
        if let (Some(Token::Word(w)), Some(Token::Punct('.'))) =
            (self.peek().cloned(), self.t.get(self.at + 1))
        {
            if self.scanner.as_deref() == Some(w.as_str())
                && matches!(self.t.get(self.at + 2), Some(Token::Word(m)) if m == "nextInt")
            {
                self.at += 3;
                self.punct('(')?;
                self.punct(')')?;
                self.ops.push(Op::ReadInt);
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
            let right = self.primary()?;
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
            // `-` HAS NO SECOND MEANING, which is the whole difference from
            // `+` below: there is nothing for the binder to decide, so a
            // string operand is a refusal rather than a choice.
            if !plus {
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
}

/// Read a Java program and produce the stack form.
pub fn compile(src: &str) -> Result<StackProgram, String> {
    let tokens = lex(src)?;
    let mut r = Reader {
        t: &tokens,
        at: 0,
        ops: Vec::new(),
        vars: std::collections::BTreeMap::new(),
        scanner: None,
    };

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

    // public class NAME {
    r.word("public")?;
    r.word("class")?;
    let name = r.name()?;
    r.punct('{')?;

    // public static void main(String[] args) {
    r.word("public")?;
    r.word("static")?;
    r.word("void")?;
    r.word("main")?;
    r.punct('(')?;
    r.word("String")?;
    r.punct('[')?;
    r.punct(']')?;
    let _args = r.name()?;
    r.punct(')')?;
    r.punct('{')?;

    // Statements, until the method closes.
    let mut statements = 0usize;
    while !matches!(r.peek(), Some(Token::Punct('}'))) {
        if r.peek().is_none() {
            return Err("the program ends inside `main`".into());
        }
        // `Scanner NAME = new Scanner(System.in);` - declared once, which
        // is what the encoder does underneath for the same reason: a Scanner
        // buffers, so two of them on `System.in` means the first swallows
        // everything and the second finds nothing.
        if matches!(r.peek(), Some(Token::Word(w)) if w == "Scanner") {
            r.at += 1;
            let name = match r.peek().cloned() {
                Some(Token::Word(n)) => {
                    r.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`Scanner` wants a name, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.punct('=')?;
            r.word("new")?;
            r.word("Scanner")?;
            r.punct('(')?;
            r.word("System")?;
            r.punct('.')?;
            r.word("in")?;
            r.punct(')')?;
            r.punct(';')?;
            if r.scanner.is_some() {
                return Err("a second Scanner on `System.in`. The first one \
buffers what it reads, so the second finds nothing - this is refused rather \
than compiled into a program that reads one number and then throws"
                    .into());
            }
            r.scanner = Some(name);
            continue;
        }
        // `int NAME = EXPR;`
        if matches!(r.peek(), Some(Token::Word(w)) if w == "int") {
            r.at += 1;
            let name = match r.peek().cloned() {
                Some(Token::Word(n)) => {
                    r.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`int` wants a name, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.punct('=')?;
            let ty = r.expr()?;
            if ty != Ty::Int {
                return Err("an `int` is given something that is not one. \
Java refuses that too".into());
            }
            r.punct(';')?;
            r.vars.insert(name.clone(), Ty::Int);
            r.ops.push(Op::Store(name));
            statements += 1;
            continue;
        }
        // System.out.println(EXPR);
        r.word("System")?;
        r.punct('.')?;
        r.word("out")?;
        r.punct('.')?;
        r.word("println")?;
        r.punct('(')?;
        let t = r.expr()?;
        if t != Ty::Str {
            // `println(int)` is a real overload and this does not pick
            // overloads, so it is refused rather than printed as a string
            // that happens to look right.
            return Err("`println` is given something that is not a string. \
This front end has one overload and does not choose between them"
                .into());
        }
        r.punct(')')?;
        r.punct(';')?;
        r.ops.push(Op::PrintLine);
        statements += 1;
    }
    r.punct('}')?;
    r.punct('}')?;
    if r.at != tokens.len() {
        return Err(format!(
            "{} token(s) after the class closes",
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
    Ok(StackProgram { name, ops })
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

    #[test]
    fn the_demo_compiles_to_the_program_the_encoder_wants() {
        let p = compile(&demo("Demo")).expect("the demo is in the subset");
        assert_eq!(p.name, "Demo");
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
        let e = lex("a!").expect_err("`!` is Rust's");
        assert!(e.contains("not a character this reads"), "{e}");
        let e = lex("a @ b").expect_err("`@` is nobody's here");
        assert!(e.contains("not a character this reads"), "{e}");
    }
}
