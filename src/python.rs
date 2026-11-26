//! A Python front end: source in, the stack form out.
//!
//! [`crate::pycode`] encodes [`crate::lowering::StackProgram`] into CPython
//! bytecode and the interpreter runs it. What was missing is anything that
//! produces that program from Python.
//!
//! ## What tells this row from the others
//!
//! Python's `+` DOES NOT COERCE. `"a" + 1` is a `TypeError`, and the
//! programmer has to write `str(...)` - which is why the demo below has a
//! call in it that no other row's does. [`crate::arkts`] accepts the same
//! characters and produces a string, so those two rows are the same syntax
//! with opposite answers.
//!
//! ## What this subset does not have, and it is Python's own feature
//!
//! Indentation. INDENT and DEDENT are what make Python's lexer different
//! from every other one here, and a one-line program never produces either.
//! So this shares [`crate::tokens`] honestly for what it covers and would
//! not for a program with a block in it - which is refused rather than
//! mis-read, because there is no `:` in the punctuation it declares.
//!
//! ## What it accepts
//!
//! ```text
//! print(EXPR)
//! ```
//!
//! where EXPR is string literals, integer literals joined by `+`, and
//! `str(EXPR)`. One argument: Python's `print` separates several with a
//! space the way Swift's does, and this subset takes one. `print` converts
//! what it is given, as Python's does - it is `+` that refuses to, which is
//! the whole distinction. Anything else is refused by name.

use crate::lowering::StackProgram;
use crate::tokens::Token;

/// The punctuation a Python program in this subset uses.
///
/// No `;` and no `:`. The colon's absence is deliberate: it is how a block
/// opens, and a program with one is outside this subset, so it is refused at
/// the character rather than parsed into something else.
pub const PUNCT: &str = "()+-*/%,.=";

/// Turn Python source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    // `#` COMMENTS AND `//` AS AN OPERATOR, which is one decision and not
        // two: the shared lexer reads `//` as a line comment for every other
        // language here, and in Python it is floor division.
    crate::tokens::lex_with(src, PUNCT, crate::tokens::Comments::Hash)
}

/// What an expression evaluates to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
}

struct Reader<'a> {
    t: &'a [Token],
    at: usize,
    ops: Vec<crate::lowering::Op>,
    /// What each name holds, and the reason this is a map rather than a set:
    /// `print(a)` has to know whether `a` needs `str()` round it, and Python
    /// decides that from the value rather than from a declaration.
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
            other => Err(format!(
                "expected `{want}`, found {}",
                crate::tokens::describe(other)
            )),
        }
    }

    fn punct(&mut self, want: char) -> Result<(), String> {
        match self.peek() {
            Some(Token::Punct(c)) if *c == want => {
                self.at += 1;
                Ok(())
            }
            other => Err(format!(
                "expected `{want}`, found {}",
                crate::tokens::describe(other)
            )),
        }
    }

    fn primary(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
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
            // `int(input())`, WHICH IS HOW A PYTHON PROGRAMMER READS A
            // NUMBER. Two builtins, not a statement of its own: `input()`
            // gives a line and `int()` makes it a number, and refusing either
            // half would mean inventing a spelling this language does not
            // have.
            Some(Token::Word(w)) if w == "int" => {
                self.at += 1;
                self.punct('(')?;
                match self.peek().cloned() {
                    Some(Token::Word(i)) if i == "input" => {
                        self.at += 1;
                        self.punct('(')?;
                        self.punct(')')?;
                    }
                    other => {
                        return Err(format!(
                            "`int(` is read only round `input()` here, and \
found {}. Converting anything else needs the rest of Python's numeric tower",
                            crate::tokens::describe(other.as_ref())
                        ))
                    }
                }
                self.punct(')')?;
                self.ops.push(Op::ReadInt);
                Ok(Ty::Int)
            }
            // A NAME THAT HAS BEEN ASSIGNED. Python has no declarations, so a
            // name is a variable exactly when something has already stored
            // into it - and a name that has not is `NameError` at run time
            // there and a refusal here, which is the better of the two.
            Some(Token::Word(w)) if self.vars.contains_key(&w) => {
                self.at += 1;
                let ty = self.vars[&w];
                self.ops.push(Op::Load(w));
                Ok(ty)
            }
            // `str(...)` IS THE PROGRAM'S OWN CONVERSION, which is the whole
            // reason this language's demo has a call in it and nobody
            // else's does.
            Some(Token::Word(w)) if w == "str" => {
                self.at += 1;
                self.punct('(')?;
                let inner = self.expr()?;
                self.punct(')')?;
                if inner == Ty::Int {
                    self.ops.push(Op::IntToStr);
                }
                Ok(Ty::Str)
            }
            Some(Token::Punct('(')) => {
                self.at += 1;
                let t = self.expr()?;
                self.punct(')')?;
                Ok(t)
            }
            other => Err(format!(
                "expected a literal, `str(` or `(`, found {}",
                crate::tokens::describe(other.as_ref())
            )),
        }
    }

    /// `*`, `//` and `%`, which bind tighter than `+` and `-`.
    ///
    /// `//` IS ONE OPERATOR SPELLED WITH TWO CHARACTERS and the lexer hands
    /// them over separately, because in Python `//` is not a comment.
    ///
    /// A LONE `/` IS REFUSED BY NAME. Python's `/` is true division and
    /// returns a float - `7 / 5` is 1.4 - and the stack form holds integers
    /// only. Truncating it silently would compile a program that prints 1
    /// where Python prints 1.4, which is a different program wearing the same
    /// source.
    fn term(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.primary()?;
        loop {
            let which = match self.peek() {
                Some(Token::Punct('*')) => '*',
                Some(Token::Punct('/')) => '/',
                Some(Token::Punct('%')) => '%',
                _ => break,
            };
            self.at += 1;
            if which == '/' {
                if matches!(self.peek(), Some(Token::Punct('/'))) {
                    self.at += 1;
                } else {
                    return Err("`/` is true division in Python and gives a \
float, which this form has no room for. `//` is the integer one, and \
truncating `/` quietly would print 1 where Python prints 1.4"
                        .into());
                }
            }
            let right = self.primary()?;
            if left != Ty::Int || right != Ty::Int {
                return Err(format!(
                    "`{which}` is given a {} and a {}. Python has no such \
operator between them",
                    name_of(left),
                    name_of(right)
                ));
            }
            self.ops.push(match which {
                '*' => Op::MulInt,
                '%' => Op::RemInt,
                _ => Op::DivInt,
            });
            left = Ty::Int;
        }
        Ok(left)
    }

    fn expr(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.term()?;
        loop {
            let plus = match self.peek() {
                Some(Token::Punct('+')) => true,
                Some(Token::Punct('-')) => false,
                _ => break,
            };
            self.at += 1;
            let right = self.term()?;
            if !plus {
                if left != Ty::Int || right != Ty::Int {
                    return Err(format!(
                        "`-` is given a {} and a {}, which is a TypeError in \
Python",
                        name_of(left),
                        name_of(right)
                    ));
                }
                self.ops.push(Op::SubInt);
                left = Ty::Int;
                continue;
            }
            // PYTHON DOES NOT COERCE, and the refusal names the remedy
            // because the remedy is what the programmer has to type.
            if left != right {
                return Err(format!(
                    "`+` is given a {} and a {}, which is a TypeError in \
Python - there is no implicit conversion. Write `str(...)` round the number. \
ArkTS accepts these same characters and produces a string, which is the \
difference between the two front ends",
                    name_of(left),
                    name_of(right)
                ));
            }
            left = match left {
                Ty::Int => {
                    self.ops.push(Op::AddInt);
                    Ty::Int
                }
                Ty::Str => {
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
            };
        }
        Ok(left)
    }
}

fn name_of(t: Ty) -> &'static str {
    match t {
        Ty::Int => "number",
        Ty::Str => "string",
    }
}

/// Read a Python program and produce the stack form.
pub fn compile(src: &str) -> Result<StackProgram, String> {
    use crate::lowering::Op;
    let tokens = lex(src)?;
    let mut r = Reader {
        t: &tokens,
        at: 0,
        ops: Vec::new(),
        vars: std::collections::BTreeMap::new(),
    };

    // ONE STATEMENT PER LINE UNTIL THE TOKENS RUN OUT. This read exactly
    // one `print` and refused anything after it, which is what stopped a
    // five-line calculator from compiling with a front end that had every
    // operator it needed.
    //
    // No indentation handling, because nothing in this subset opens a block:
    // every statement is a `print` at the left margin, and a program that
    // indents one gets the lexer's own error about the token it found.
    let mut statements = 0usize;
    while r.at < tokens.len() {
        // AN ASSIGNMENT OR A PRINT, decided by what follows the name. Two
        // tokens of lookahead and no more: `a = ...` is an assignment and
        // `print(...)` is a call, and nothing else is a statement here.
        let assigning = match (r.peek().cloned(), r.t.get(r.at + 1)) {
            (Some(Token::Word(w)), Some(Token::Punct('='))) if w != "print" => Some(w),
            _ => None,
        };
        if let Some(name) = assigning {
            r.at += 2;
            let ty = r.expr()?;
            // THE TYPE IS RECORDED AFTER THE EXPRESSION, not before, so that
            // `a = a + 1` reads the OLD `a` - which is what Python does, and
            // recording it first would let the right-hand side see a name
            // being defined by the statement defining it.
            r.vars.insert(name.clone(), ty);
            r.ops.push(Op::Store(name));
            statements += 1;
            continue;
        }
        r.word("print")?;
        r.punct('(')?;
        let t = r.expr()?;
        if matches!(r.peek(), Some(Token::Punct(','))) {
            return Err("`print` is given more than one argument. Python's \
separates several with a space, as Swift's does, and this subset takes one"
                .into());
        }
        r.punct(')')?;
        // `print` CONVERTS WHAT IT IS GIVEN - Python's calls str() on it. It
        // is `+` that refuses to, and that is not the same rule.
        if t == Ty::Int {
            r.ops.push(Op::IntToStr);
        }
        r.ops.push(Op::PrintLine);
        statements += 1;
    }
    if statements == 0 {
        return Err("the program has no statements, so it prints nothing and \
a gate over its output would pass on an empty file"
            .into());
    }
    let mut ops = r.ops;
    ops.push(Op::Return);
    Ok(StackProgram {
        name: "python".into(),
        ops,
    })
}

/// The program the Python row of `tools/emitter.sh` compiles.
///
/// `str(...)` is not decoration: without it this does not run.
pub const DEMO: &str = "print(\"librarian \" + str(3 + 4))\n";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lowering::Op;

    #[test]
    fn the_demo_compiles_to_the_program_the_encoder_wants() {
        let p = compile(DEMO).expect("the demo is in the subset");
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

    /// THE REFUSAL IS THE LANGUAGE. `"a" + 1` is a TypeError in Python and a
    /// string in ArkTS, on the same characters.
    #[test]
    fn plus_refuses_to_coerce_where_arkts_accepts_it() {
        let e = compile("print(\"a\" + 1)").expect_err("TypeError");
        assert!(e.contains("str"), "the refusal must name the remedy: {e}");
        crate::arkts::compile("print(\"a\" + 1)").expect("ArkTS coerces");
    }

    /// And `str(...)` is what makes it legal, so the conversion is in the
    /// program rather than inserted by the binder.
    #[test]
    fn the_conversion_is_written_by_the_programmer() {
        let p = compile("print(\"a\" + str(1))").expect("with str it compiles");
        assert!(p.ops.contains(&Op::IntToStr));
        // Java inserts the same operation without being asked, which is the
        // difference between the two binders.
        let j = crate::java::compile(
            "public class T { public static void main(String[] a) { \
System.out.println(\"a\" + 1); } }",
        )
        .expect("Java converts");
        assert!(j.ops.contains(&Op::IntToStr));
    }

    /// A block is outside the subset and is refused at the character, not
    /// parsed into something else.
    #[test]
    fn a_colon_is_not_in_the_punctuation_this_declares() {
        let e = lex("if x:").expect_err("no blocks here");
        assert!(e.contains("not a character this reads"), "{e}");
    }

    #[test]
    fn a_python_program_is_not_one_of_the_others() {
        crate::arkts::compile(DEMO).expect_err("ArkTS has no `str` call here");
        compile(crate::swift::DEMO).expect_err("Swift separates its arguments");
        compile(crate::arkts::DEMO).expect_err("a semicolon is not Python's");
    }

    #[test]
    fn anything_outside_the_subset_is_refused_and_says_what_it_found() {
        let e = compile("puts(\"x\")").expect_err("not `print`");
        assert!(e.contains("expected `print`"), "{e}");

        // TWO STATEMENTS NOW COMPILE, and this assertion used to be that
        // they could not. A test of a limit has to go when the limit does,
        // or the suite asserts the absence of work that is finished.
        let two = compile("print(\"x\")\nprint(\"y\")").expect("two statements");
        assert_eq!(
            two.ops.iter().filter(|o| matches!(o, Op::PrintLine)).count(),
            2,
            "two statements have to become two: {:?}",
            two.ops
        );

        // `print` CONVERTS ITS ARGUMENT - Python's calls str() on it - so
        // this is legal, and only `+` refuses to.
        let p = compile("print(3 + 4)").expect("print converts");
        assert!(p.ops.contains(&Op::IntToStr), "{:?}", p.ops);

        let e = compile("print(\"a\", \"b\")").expect_err("one argument");
        assert!(e.contains("one argument"), "{e}");
    }
}
