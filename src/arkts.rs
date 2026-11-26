//! An ArkTS front end: source in, the stack form out.
//!
//! [`crate::arkbc`] encodes [`crate::lowering::StackProgram`] into Ark
//! bytecode and the Ark virtual machine runs it. What was missing is
//! anything that produces that program from ArkTS, so the gate's ArkTS row
//! ran a program the gate itself built.
//!
//! ## What tells this row from the others
//!
//! ArkTS is TypeScript's descendant and its `+` COERCES: `"a" + 1` is
//! `"a1"`, the way JavaScript has always done it. [`crate::python`] refuses
//! the same expression, and that pair is the sharpest contrast in the ten -
//! two languages whose `print` looks identical and whose `+` disagrees.
//!
//! Its program is also top-level: no class, no `func main`, no `package`.
//! [`crate::swift`] is the only other one like that here, and Swift's
//! `print` separates its arguments where this one concatenates them.
//!
//! ## What it accepts
//!
//! ```text
//! print(EXPR);
//! ```
//!
//! where EXPR is string and integer literals joined by `+`, with
//! parentheses. The semicolon is optional, as it is in TypeScript.
//! Anything else is refused by name.

use crate::lowering::StackProgram;
use crate::tokens::Token;

/// The punctuation an ArkTS program in this subset uses.
pub const PUNCT: &str = "();+-*/%,.=";

/// Turn ArkTS source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    crate::tokens::lex(src, PUNCT)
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
    /// What each `const` holds.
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
        // `readInt()`, WHICH THIS ENVIRONMENT PROVIDES AND THE LANGUAGE DOES
        // NOT - beside `print`, which the virtual machine provides and the
        // language does not either. Both are globals, and an ArkTS file using
        // them says so in its own comment rather than implying otherwise.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "readInt") {
            self.at += 1;
            self.punct('(')?;
            self.punct(')')?;
            self.ops.push(crate::lowering::Op::ReadInt);
            return Ok(Ty::Int);
        }
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if let Some(ty) = self.vars.get(&w).copied() {
                self.at += 1;
                self.ops.push(crate::lowering::Op::Load(w));
                return Ok(ty);
            }
        }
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
            Some(Token::Punct('(')) => {
                self.at += 1;
                let t = self.expr()?;
                self.punct(')')?;
                Ok(t)
            }
            other => Err(format!(
                "expected a literal or `(`, found {}",
                crate::tokens::describe(other.as_ref())
            )),
        }
    }

    /// `*`, `/` and `%`, which bind tighter than `+` and `-`.
    ///
    /// NUMBERS ONLY. ArkTS coerces for `+` the way JavaScript does - that is
    /// the line `crate::python` refuses to write - but `"a" * 2` is NaN
    /// rather than a string, and this form has no NaN, so it is refused.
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
            let right = self.primary()?;
            if left != Ty::Int || right != Ty::Int {
                return Err(format!(
                    "`{which}` is given something that is not a number. \
ArkTS would make it NaN, and this form has no NaN to hold"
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
            // WHERE THE RIGHT OPERAND'S OPERATIONS BEGIN. A conversion that
            // belongs to the LEFT operand has to be inserted before them,
            // and the right operand may be any number of operations -
            // `1 + ("a" + "b")` is three - so this is a mark rather than a
            // count backwards from the end.
            let mark = self.ops.len();
            let right = self.term()?;
            // `-` DOES NOT COERCE EVEN HERE. ArkTS turns `"a" - 1` into NaN
            // rather than a string, so unlike `+` there is nothing for the
            // binder to choose and a string operand is a refusal.
            if !plus {
                if left != Ty::Int || right != Ty::Int {
                    return Err("`-` is given something that is not a \
number. ArkTS would make it NaN, and this form has no NaN to hold"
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
                // ARKTS COERCES, as JavaScript does. This is the line
                // crate::python refuses to write.
                (Ty::Str, Ty::Int) => {
                    self.ops.push(Op::IntToStr);
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
                (Ty::Int, Ty::Str) => {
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

/// Read an ArkTS program and produce the stack form.
pub fn compile(src: &str) -> Result<StackProgram, String> {
    use crate::lowering::Op;
    let tokens = lex(src)?;
    let mut r = Reader {
        t: &tokens,
        at: 0,
        ops: Vec::new(),
        vars: std::collections::BTreeMap::new(),
    };

    // TOP LEVEL, like Swift's and unlike the other eight - and ONE STATEMENT
    // AFTER ANOTHER. This read exactly one `print` and refused whatever
    // followed, which is what stopped a five-line calculator from compiling
    // with a front end that had every operator it needed.
    let mut statements = 0usize;
    while r.at < tokens.len() {
        // `const NAME = EXPR;` - ArkTS insists on `const` or `let`, and
        // nothing here reassigns, so `const` is the honest one to read.
        if matches!(r.peek(), Some(Token::Word(w)) if w == "const") {
            r.at += 1;
            let name = match r.peek().cloned() {
                Some(Token::Word(n)) => {
                    r.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`const` wants a name, found {}",
                        crate::tokens::describe(other.as_ref())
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
        r.word("print")?;
        r.punct('(')?;
        let t = r.expr()?;
        if matches!(r.peek(), Some(Token::Punct(','))) {
            return Err("`print` is given more than one argument. This subset \
takes one, and joins with `+` where Swift separates"
                .into());
        }
        r.punct(')')?;
        // TypeScript's semicolon is optional.
        if matches!(r.peek(), Some(Token::Punct(';'))) {
            r.at += 1;
        }
        // `print` CONVERTS WHAT IT IS GIVEN, as JavaScript's does.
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
        name: "arkts".into(),
        ops,
    })
}

/// The program the ArkTS row of `tools/emitter.sh` compiles.
pub const DEMO: &str = "print(\"librarian \" + (3 + 4));\n";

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

    /// THE SHARPEST CONTRAST IN THE TEN. The same expression is a string in
    /// ArkTS and a TypeError in Python.
    #[test]
    fn plus_coerces_a_number_where_python_refuses_it() {
        let a = compile("print(\"a\" + 1)").expect("ArkTS coerces");
        assert!(a.ops.contains(&Op::IntToStr), "{:?}", a.ops);
        crate::python::compile("print(\"a\" + 1)")
            .expect_err("Python does not");
    }

    /// Top level, like Swift's and unlike every other row here - and the
    /// arguments are joined rather than separated, which is what tells it
    /// from Swift.
    #[test]
    fn the_program_is_top_level_and_joins_rather_than_separates() {
        compile("print(\"a\" + \"b\")").expect("one argument, joined");
        let e = compile("print(\"a\", \"b\")").expect_err("not two arguments");
        assert!(e.contains("one argument"), "{e}");
    }

    /// TypeScript's semicolon is optional and this follows it.
    #[test]
    fn the_semicolon_is_optional() {
        compile("print(\"x\")").expect("without");
        compile("print(\"x\");").expect("with");
    }

    #[test]
    fn an_arkts_program_is_not_one_of_the_others() {
        crate::python::compile(DEMO).expect_err("Python has no semicolon rule like this");
        compile(crate::kotlin::DEMO).expect_err("a Kotlin function is not ArkTS");
        compile(&crate::java::demo("Demo")).expect_err("a Java class is not ArkTS");
    }

    #[test]
    fn anything_outside_the_subset_is_refused_and_says_what_it_found() {
        let e = compile("console.log(\"x\")").expect_err("not `print`");
        assert!(e.contains("expected `print`"), "{e}");

        // TWO STATEMENTS NOW COMPILE, and this assertion used to be that
        // they could not. A test of a limit has to go when the limit does,
        // or the suite asserts the absence of work that is finished.
        let two = compile("print(\"x\");\nprint(\"y\");").expect("two statements");
        assert_eq!(
            two.ops.iter().filter(|o| matches!(o, crate::lowering::Op::PrintLine)).count(),
            2,
            "two statements have to become two: {:?}",
            two.ops
        );

        // `print` CONVERTS ITS ARGUMENT, as JavaScript's does, so a number
        // on its own is legal and the binder owes the conversion.
        let p = compile("print(3 + 4)").expect("print converts");
        assert!(p.ops.contains(&Op::IntToStr), "{:?}", p.ops);

        // AN EMPTY PROGRAM IS STILL REFUSED, and the sentence changed when
        // the statement loop arrived: there is no first `print` to expect any
        // more, there are no statements at all. The refusal is what this
        // asserts, not the wording of the old one.
        let e = compile("").expect_err("nothing at all");
        assert!(e.contains("no statements"), "{e}");
    }

    #[test]
    fn arkts_declares_its_own_punctuation() {
        lex("print(\"a\" + 1);").expect("all of it is ArkTS");
        let e = lex("a!").expect_err("`!` is Rust's");
        assert!(e.contains("not a character this reads"), "{e}");
    }
}
