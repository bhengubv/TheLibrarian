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
///
/// `{` and `}` arrived with `if`, which is the first thing here that has a
/// body rather than an expression.
pub const PUNCT: &str = "();+-*/%,.={}";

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
    ops: Vec<crate::lowering::Op>,
    /// What each binding holds.
    vars: std::collections::BTreeMap<String, Ty>,
    /// Which of them a `let` made, so a `const` can be refused by name when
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
        // `readStr()`, the other one this environment provides, and no more
        // a language feature than `readInt` or `print`.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "readStr") {
            self.at += 1;
            self.punct('(')?;
            self.punct(')')?;
            self.ops.push(crate::lowering::Op::ReadStr);
            return Ok(Ty::Str);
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

    /// `A === B` on two strings, left as 1 or 0 for the branch.
    ///
    /// THREE CHARACTERS AND NOT TWO, AND ARKTS IS WHY. `==` coerces - `1 ==
    /// "1"` is true in JavaScript and in ArkTS - so `===`, which compares
    /// without converting, is the operator a program that means it uses. Our
    /// two operands are both strings and the two would agree here; reading
    /// the loose one anyway would teach the wrong habit in the one language
    /// of the ten where it matters.
    fn condition(&mut self) -> Result<(), String> {
        use crate::lowering::Op;
        let left = self.expr()?;
        for _ in 0..3 {
            self.punct('=').map_err(|e| {
                format!(
                    "a condition here is `A === B`. ArkTS has `==` too and \
it coerces, so this reads the strict one only - and {e}"
                )
            })?;
        }
        let right = self.expr()?;
        // `===` OVER BOTH KINDS, and the strict operator is what makes the
        // two-kind rule mean anything: `==` would have accepted a number
        // against a string by converting one of them, which is the whole
        // reason this front end refuses the loose spelling.
        if left == Ty::Int && right == Ty::Int {
            self.ops.push(Op::EqInt);
            return Ok(());
        }
        if left != Ty::Str || right != Ty::Str {
            return Err("`===` is given something that is not a string. This \
subset compares text and nothing else"
                .into());
        }
        self.ops.push(Op::EqStr);
        Ok(())
    }

    /// `{ ... }`, returning the operations inside it.
    fn block(&mut self) -> Result<Vec<crate::lowering::Op>, String> {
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
        use crate::lowering::Op;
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
    /// The condition is taken back out of the operation list because
    /// [`crate::lowering::Op::While`] holds it: a loop works it out again on
    /// every round, and a condition left outside would be computed once with
    /// the body unable to change the answer.
    ///
    /// `===` AND NOT `==`, WHICH IS THIS LANGUAGE'S OWN RULE and `condition`
    /// is where it is enforced. ArkTS inherits JavaScript's two equality
    /// operators and forbids the loose one; a loop written with `==` is
    /// refused there, so it is refused here.
    fn while_statement(&mut self) -> Result<(), String> {
        use crate::lowering::Op;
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

    /// One statement: a `const`, a `let`, an `if`, a `while`, an assignment
    /// or a `print`.
    fn statement(&mut self) -> Result<(), String> {
        use crate::lowering::Op;
        // `const NAME = EXPR;` and `let NAME = EXPR;` - ArkTS insists on one
        // of the two, and BOTH ARE READ NOW WITH THE DIFFERENCE KEPT: a
        // `const` cannot be assigned to, which TypeScript reports by name, so
        // the assignment below refuses it rather than writing the slot.
        //
        // NO TYPE ANNOTATION HERE. `let n: number = 0` is G-07 and G-09 in
        // the gap register - the front end does not read `:` at all yet - and
        // this reads the inferred form, which is what ArkTS does with a local
        // bound to a literal.
        let binding = match self.peek() {
            Some(Token::Word(w)) if w == "const" => Some(false),
            Some(Token::Word(w)) if w == "let" => Some(true),
            _ => None,
        };
        if let Some(is_let) = binding {
            let keyword = if is_let { "let" } else { "const" };
            self.at += 1;
            let name = match self.peek().cloned() {
                Some(Token::Word(n)) => {
                    self.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`{keyword}` wants a name, found {}",
                        crate::tokens::describe(other.as_ref())
                    ))
                }
            };
            self.punct('=')?;
            let ty = self.expr()?;
            if matches!(self.peek(), Some(Token::Punct(';'))) {
                self.at += 1;
            }
            if is_let {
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
        // `NAME = EXPR;` - AN ASSIGNMENT, which writes the local's slot again.
        //
        // AND IT DOES NOT COERCE. ArkTS's `+` converts - that is what tells
        // this row from Python's - but an assignment is not an operator: `n`
        // bound to a number and assigned a string changes the variable's type
        // in TypeScript, which this subset's two types cannot express, so it
        // is refused by name rather than silently storing the other kind.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if self.vars.contains_key(&w)
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')))
                && !matches!(self.t.get(self.at + 2), Some(Token::Punct('=')))
            {
                if !self.mutable.contains(&w) {
                    return Err(format!(
                        "`{w}` is a `const` and cannot be assigned to. ArkTS refuses that too - `let` is the binding that can be"
                    ));
                }
                self.at += 2;
                let want = self.vars[&w];
                let ty = self.expr()?;
                if ty != want {
                    return Err(format!(
                        "`{w}` holds a {} and is assigned a {}. This subset has two types and a variable keeps the one it was bound with",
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
        self.word("print")?;
        self.punct('(')?;
        let t = self.expr()?;
        if matches!(self.peek(), Some(Token::Punct(','))) {
            return Err("`print` is given more than one argument. This subset \
takes one, and joins with `+` where Swift separates"
                .into());
        }
        self.punct(')')?;
        // TypeScript's semicolon is optional.
        if matches!(self.peek(), Some(Token::Punct(';'))) {
            self.at += 1;
        }
        // `print` CONVERTS WHAT IT IS GIVEN, as JavaScript's does.
        if t == Ty::Int {
            self.ops.push(Op::IntToStr);
        }
        self.ops.push(Op::PrintLine);
        Ok(())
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
        mutable: std::collections::BTreeSet::new(),
    };

    // TOP LEVEL, like Swift's and unlike the other eight - and ONE STATEMENT
    // AFTER ANOTHER. This read exactly one `print` and refused whatever
    // followed, which is what stopped a five-line calculator from compiling
    // with a front end that had every operator it needed.
    let mut statements = 0usize;
    while r.at < tokens.len() {
        r.statement()?;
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

    /// `===` AND NOT `==`, WHICH IS THIS LANGUAGE'S OWN HAZARD. ArkTS
    /// inherits JavaScript's loose equality, where `1 == "1"` is true, so the
    /// strict operator is the one a program that means it uses - and the only
    /// one this reads.
    #[test]
    fn equality_is_the_strict_operator_and_the_loose_one_is_refused() {
        let p = compile(
            "const op = readStr();\nif (op === \"+\") {\n print(\"yes\");\n} \
else {\n print(\"no\");\n}\n",
        )
        .expect("`===` is the one");
        assert!(p.ops.iter().any(|o| matches!(o, Op::EqStr)), "{:?}", p.ops);
        assert!(p.ops.iter().any(|o| matches!(o, Op::ReadStr)), "{:?}", p.ops);
        p.depth().expect("both arms balance");

        let e = compile("const op = readStr();\nif (op == \"+\") { print(\"y\"); }\n")
            .expect_err("the loose one coerces");
        assert!(e.contains("coerces"), "{e}");
    }

    /// An `else if` chain nests, and the arms leave the stack as they found
    /// it - which is what the encoder is given one register count for.
    #[test]
    fn an_else_if_chain_nests() {
        let p = compile(
            "const op = readStr();\nif (op === \"+\") { print(\"a\"); } else \
if (op === \"-\") { print(\"b\"); } else { print(\"c\"); }\n",
        )
        .expect("a chain");
        let nested = p.ops.iter().any(|o| match o {
            Op::If { otherwise, .. } => otherwise.iter().any(|o| matches!(o, Op::If { .. })),
            _ => false,
        });
        assert!(nested, "{:?}", p.ops);
        p.depth().expect("balances");
    }

    #[test]
    fn arkts_declares_its_own_punctuation() {
        lex("print(\"a\" + 1);").expect("all of it is ArkTS");
        let e = lex("a!").expect_err("`!` is Rust's");
        assert!(e.contains("not a character this reads"), "{e}");
    }

    /// `let` AND `const`, AND THE DIFFERENCE KEPT. TypeScript refuses an
    /// assignment to a `const` by name.
    #[test]
    fn an_assignment_stores_again_and_a_const_refuses_one() {
        let p = compile("let n = 0;\nn = 3 + 4;\nprint(\"librarian \" + n);\n")
            .expect("a `let` and an assignment");
        p.depth().expect("it balances");
        assert_eq!(
            p.ops
                .iter()
                .filter(|o| matches!(o, crate::lowering::Op::Store(name) if name == "n"))
                .count(),
            2,
            "the binding and the assignment both store to the one slot: {:?}",
            p.ops
        );

        let e = compile("const n = 0;\nn = 3 + 4;\nprint(\"librarian \" + n);\n")
            .expect_err("a `const` cannot be assigned to");
        assert!(e.contains("`const`"), "{e}");
    }
}
