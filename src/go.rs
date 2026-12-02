//! A Go front end: source in, the register form out.
//!
//! The first of the three on the machine side. [`crate::x64`] encodes
//! [`crate::lowering::RegisterProgram`] and [`crate::linker`] links it; what
//! was missing was anything that produced such a program from Go.
//!
//! ## Go's `+` is not Java's, and that is the binder's whole job here
//!
//! In Java `"a" + 1` concatenates. In Go it does not compile: `+` wants two
//! operands of the same type and there is no implicit conversion. So
//! [`crate::java`]'s binder INSERTS a conversion where this one REFUSES, on
//! the same syntax, and that difference is the reason the two rows of the
//! gate are asking different questions rather than running the same parser
//! under two names.
//!
//! ## What `print` is lowered to, and the limit that states
//!
//! Go's own `print` is a runtime builtin that writes to standard error, and
//! `fmt.Println` needs the `fmt` package and the Go runtime behind it. An
//! object this tree hands to its own linker has neither: the Go runtime
//! expects a moduledata, goroutine stacks and an ABI that a C-linked object
//! does not provide - [`crate::goimage`] is what it takes to satisfy it, and
//! that is the OTHER Go path in this tree, which links Go's own objects.
//!
//! So `print` here is lowered to the C library's `printf`, with a format
//! built from the argument types. That is a real difference from the
//! language and it is stated rather than hidden: the program is Go, read by
//! this front end, and what it prints goes through libc. A row that quietly
//! called it Go's `print` would be claiming a runtime that is not there.
//!
//! ## What it accepts
//!
//! ```text
//! package main
//!
//! func main() {
//!     print(EXPR, EXPR, ...)
//! }
//! ```
//!
//! where EXPR is a string literal, or integers joined by `+` with
//! parentheses. Anything else is refused by name.

use crate::lowering::{Reg, RegOp, RegisterProgram};
use crate::tokens::{describe, Token};

/// The punctuation a Go program in this subset uses.
///
/// `=` arrived as half of `==` and is now both: a single `=` after the name of
/// a `var` is an assignment, and two are the comparison. Nothing else in this
/// subset reads a bare `=`.
pub const PUNCT: &str = "{}()+-*/,.&=";

/// Turn Go source into tokens.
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
    ops: Vec<RegOp>,
    /// The next free virtual register. The register form names its operands,
    /// so the front end has to allocate - which the stack form did not.
    next: Reg,
    /// Which register holds each `var`, and what it holds.
    vars: std::collections::BTreeMap<String, (Reg, Ty)>,
    /// The program, which statements append to.
    out: Vec<RegOp>,
    /// The next unused label number.
    labels: u32,
    /// Whether the program imported `fmt`, which a Go file that reads has to.
    imported_fmt: bool,
    /// How many statements printed something.
    statements: usize,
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
            .ok_or("more than 256 virtual registers, which this allocates one at a time")?;
        Ok(r)
    }

    /// A primary, leaving its value in a fresh register.
    fn primary(&mut self) -> Result<(Reg, Ty), String> {
        match self.peek().cloned() {
            Some(Token::Word(w)) if self.vars.contains_key(&w) => {
                self.at += 1;
                let (reg, ty) = self.vars[&w];
                self.at -= 0;
                return Ok((reg, ty));
            }
            Some(Token::Int(value)) => {
                self.at += 1;
                let dst = self.fresh()?;
                self.ops.push(RegOp::Int { dst, value });
                Ok((dst, Ty::Int))
            }
            Some(Token::Str(text)) => {
                self.at += 1;
                let dst = self.fresh()?;
                self.ops.push(RegOp::Str { dst, text });
                Ok((dst, Ty::Str))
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
    /// 24 where Go gets 17 - and both numbers look like answers.
    fn term(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.primary()?;
        loop {
            let star = match self.peek() {
                Some(Token::Punct('*')) => true,
                Some(Token::Punct('/')) => false,
                _ => break,
            };
            self.at += 1;
            let (b, tb) = self.primary()?;
            self.ints(ta, tb)?;
            let dst = self.fresh()?;
            self.ops.push(if star {
                RegOp::Mul { dst, a, b }
            } else {
                RegOp::Div { dst, a, b }
            });
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// The one type rule these four operators share, in one place so that
    /// four operators cannot grow three different messages about it.
    fn ints(&self, ta: Ty, tb: Ty) -> Result<(), String> {
        // GO DOES NOT CONVERT. `"a" + 1` is a compile error in Go and a
        // concatenation in Java, on the same characters - which is the one
        // place this subset can show the two languages apart.
        if ta != tb {
            return Err(format!(
                "an operator is given a {} and a {}. Go has no implicit \
conversion between them, so this does not compile - Java would join them, \
which is the difference between the two front ends rather than a limit of \
this one",
                name_of(ta),
                name_of(tb)
            ));
        }
        if ta == Ty::Str {
            return Err("arithmetic on two strings needs a call into the C \
library, which this subset does not make. Integers only"
                .into());
        }
        Ok(())
    }

    fn expr(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.term()?;
        loop {
            let plus = match self.peek() {
                Some(Token::Punct('+')) => true,
                Some(Token::Punct('-')) => false,
                _ => break,
            };
            self.at += 1;
            let (b, tb) = self.term()?;
            self.ints(ta, tb)?;
            let dst = self.fresh()?;
            self.ops.push(if plus {
                RegOp::Add { dst, a, b }
            } else {
                RegOp::Sub { dst, a, b }
            });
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

    /// `A == B` on two strings, leaving 1 or 0 in a register.
    ///
    /// `==` COMPARES TEXT IN GO, and that is worth saying beside this
    /// language in particular: Go refuses `+` between a string and a number,
    /// and yet `==` between two strings is the ordinary comparison. The
    /// strictness is about CONVERSION rather than about operators.
    fn condition(&mut self) -> Result<Reg, String> {
        self.ops.clear();
        let (a, ta) = self.expr()?;
        for _ in 0..2 {
            self.punct('=')
                .map_err(|e| format!("a condition here is `A == B`, and {e}"))?;
        }
        let (b, tb) = self.expr()?;
        // TWO OPERATIONS FOR ONE OPERATOR, because the processor has two:
        // comparing numbers is `cmpq` and comparing text is a call to
        // `strcmp`.
        if ta == Ty::Int && tb == Ty::Int {
            let dst = self.fresh()?;
            self.flush();
            self.out.push(RegOp::EqInt { dst, a, b });
            return Ok(dst);
        }
        if ta != Ty::Str || tb != Ty::Str {
            return Err(format!(
                "`==` is given a {} and a {}. This subset compares text and \
nothing else",
                name_of(ta),
                name_of(tb)
            ));
        }
        let dst = self.fresh()?;
        self.flush();
        self.out.push(RegOp::EqStr { dst, a, b });
        Ok(dst)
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
    /// NO PARENTHESES ROUND THE CONDITION, which Go does not merely allow
    /// but expects - `gofmt` takes them out.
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

    /// `for COND { ... }`.
    ///
    /// GO HAS NO `while`, AND THAT IS NOT A GAP IN THIS SUBSET. `for` with
    /// one condition and no semicolons IS the while loop in the language -
    /// `gofmt` writes it exactly this way - so a front end that read `while`
    /// here would be reading a language Go is not, and one that read `for` as
    /// three clauses would refuse the spelling Go programs actually use.
    ///
    /// THE CONDITION IS EMITTED AFTER THE LABEL, which is the whole of what
    /// makes this a loop rather than a branch: `condition` writes its
    /// operations into the program where it is called, so calling it below
    /// the label puts the comparison inside the round and it reads the
    /// variable again every time. Called above the label it would compile to
    /// a test of the value the variable had before the loop, which never
    /// changes - and every such program spins.
    fn for_statement(&mut self) -> Result<(), String> {
        self.word("for")?;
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

    /// One statement: a `var`, a `fmt.Scan`, an `if`, a `for`, an assignment
    /// or a `print`.
    fn statement(&mut self) -> Result<(), String> {
        if matches!(self.peek(), Some(Token::Word(w)) if w == "if") {
            return self.if_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "for") {
            return self.for_statement();
        }
        // `var NAME int` or `var NAME string`, which is where a Go variable
        // comes from. No initialiser: GO'S ZERO VALUE is 0 for a number and
        // the empty string for a string, and that is what the register holds
        // until something writes it - which is why both are emitted rather
        // than left as whatever the frame had.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "var") {
            self.at += 1;
            let name = self.named("`var`")?;
            let ty = match self.peek().cloned() {
                Some(Token::Word(t)) if t == "int" => Ty::Int,
                Some(Token::Word(t)) if t == "string" => Ty::Str,
                other => {
                    return Err(format!(
                        "`var {name}` wants `int` or `string`, found {}. \
Those are the two types this subset has",
                        describe(other.as_ref())
                    ))
                }
            };
            self.at += 1;
            let dst = self.fresh()?;
            self.out.push(match ty {
                Ty::Int => RegOp::Int { dst, value: 0 },
                Ty::Str => RegOp::Str {
                    dst,
                    text: String::new(),
                },
            });
            self.vars.insert(name, (dst, ty));
            if matches!(self.peek(), Some(Token::Punct(';'))) {
                self.at += 1;
            }
            return Ok(());
        }
        // `fmt.Scan(&NAME)`. The `&` is not decoration: `fmt.Scan` writes
        // through a pointer, and Go requires the address exactly as C's
        // `scanf` does - which is what this lowers to.
        //
        // WHAT IT READS FOLLOWS THE VARIABLE'S TYPE, which is what
        // `fmt.Scan` itself does: it looks at what it was handed.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "fmt") {
            if !self.imported_fmt {
                return Err("`fmt` is used and not imported. Go refuses that \
and so does this"
                    .into());
            }
            self.at += 1;
            self.punct('.')?;
            self.word("Scan")?;
            self.punct('(')?;
            self.punct('&')?;
            let name = self.named("`fmt.Scan`")?;
            self.punct(')')?;
            if matches!(self.peek(), Some(Token::Punct(';'))) {
                self.at += 1;
            }
            let (dst, ty) = *self.vars.get(&name).ok_or_else(|| {
                format!("`fmt.Scan(&{name})` names something no `var` declared")
            })?;
            self.out.push(match ty {
                Ty::Int => RegOp::ReadInt { dst },
                Ty::Str => RegOp::ReadStr { dst },
            });
            return Ok(());
        }
        // `NAME = EXPR` - AN ASSIGNMENT, and the one statement in this subset
        // that writes storage rather than making it. The register the `var`
        // was given is written again; the name keeps it. See
        // [`crate::lowering::RegOp::Move`] for why that is not the same thing
        // as pointing the name at the expression's own register.
        //
        // `=` AND NOT `==`: a single `=` is an assignment in Go and the
        // comparison is two characters, so the token after it decides which
        // of the two this is before anything is consumed.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if self.vars.contains_key(&w)
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')))
                && !matches!(self.t.get(self.at + 2), Some(Token::Punct('=')))
            {
                self.at += 2;
                let (dst, want) = self.vars[&w];
                self.ops.clear();
                let (src, ty) = self.expr()?;
                // THE SAME RULE AS EVERY OPERATOR HERE, for the same reason:
                // Go converts nothing, so a number into a string variable is
                // a compile error there and here.
                if ty != want {
                    return Err(format!(
                        "`{w}` holds a {} and is assigned a {}. Go has no \
implicit conversion between them",
                        name_of(want),
                        name_of(ty)
                    ));
                }
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                }
                return Ok(());
            }
        }
        self.word("print")?;
        self.punct('(')?;
        self.ops.clear();
        let mut format = String::new();
        let mut args: Vec<Reg> = Vec::new();
        loop {
            let (reg, ty) = self.expr()?;
            // THE FORMAT IS BUILT FROM THE TYPES, which is what a `print`
            // with no format has to do - Go's own builtin does the same
            // thing inside the runtime.
            format.push_str(match ty {
                Ty::Int => "%d",
                Ty::Str => "%s",
            });
            args.push(reg);
            if matches!(self.peek(), Some(Token::Punct(','))) {
                self.at += 1;
                continue;
            }
            break;
        }
        self.punct(')')?;
        if matches!(self.peek(), Some(Token::Punct(';'))) {
            self.at += 1;
        }
        format.push('\n');
        self.out.push(RegOp::Str {
            dst: 0,
            text: format,
        });
        self.flush();
        let mut call_args = vec![0u8];
        call_args.extend(args);
        self.out.push(RegOp::Call {
            name: "printf".into(),
            args: call_args,
        });
        self.statements += 1;
        Ok(())
    }

    /// A name, or an error naming what wanted one.
    fn named(&mut self, what: &str) -> Result<String, String> {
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
}

fn name_of(t: Ty) -> &'static str {
    match t {
        Ty::Int => "number",
        Ty::Str => "string",
    }
}

/// Read a Go program and produce the register form.
pub fn compile(src: &str) -> Result<RegisterProgram, String> {
    let tokens = lex(src)?;
    let mut r = Reader {
        t: &tokens,
        at: 0,
        ops: Vec::new(),
        // v0 is the format string the call needs; see below.
        next: 1,
        vars: std::collections::BTreeMap::new(),
        out: Vec::new(),
        labels: 0,
        imported_fmt: false,
        statements: 0,
    };

    r.word("package")?;
    r.word("main")?;
    // `import "fmt"`, WHICH A GO PROGRAM THAT READS HAS TO HAVE. Nothing is
    // resolved out of it - `fmt.Scan` is recognised below and lowered to the
    // C library's `scanf` - but a Go file calling `fmt.Scan` without the
    // import does not compile in Go, so one that leaves it out should not
    // compile here either.
    if matches!(r.peek(), Some(Token::Word(w)) if w == "import") {
        r.at += 1;
        match r.peek().cloned() {
            Some(Token::Str(p)) if p == "fmt" => {
                r.at += 1;
                r.imported_fmt = true;
            }
            other => {
                return Err(format!(
                    "the only import this subset resolves is \"fmt\", and found {}",
                    describe(other.as_ref())
                ))
            }
        }
    }
    r.word("func")?;
    r.word("main")?;
    r.punct('(')?;
    r.punct(')')?;
    r.punct('{')?;

    // ONE CALL PER STATEMENT, and a statement may now be a block - so
    // `statement` is a method on the reader rather than this loop's body: an
    // `if` arm is a list of statements and one of those can be another `if`.
    //
    // THE FORMAT STRING STILL LIVES IN v0, rebuilt per statement and written
    // there again, and because the operations run in order each call reads it
    // straight after the `Str` that wrote it.
    while !matches!(r.peek(), Some(Token::Punct('}'))) {
        if r.peek().is_none() {
            return Err("the program ends inside `main`".into());
        }
        r.statement()?;
    }
    r.punct('}')?;
    if r.at != tokens.len() {
        return Err(format!(
            "{} token(s) after `main` closes",
            tokens.len() - r.at
        ));
    }
    if r.statements == 0 {
        return Err("`main` is empty, so the program prints nothing and the \
row it would satisfy asks what it printed"
            .into());
    }

    let mut ops = r.out;
    ops.push(RegOp::Return { status: 0 });

    Ok(RegisterProgram {
        name: "main".into(),
        ops,
    })
}

/// The program the Go row of `tools/emitter.sh` compiles.
pub const DEMO: &str =
    "package main\n\nfunc main() {\n\tprint(\"librarian \", 3+4)\n}\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_compiles_and_every_operand_is_written_before_it_is_read() {
        let p = compile(DEMO).expect("the demo is in the subset");
        p.check().expect("balanced");
        assert_eq!(p.name, "main");
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Add { .. })));
        // The format is derived from the types, not typed in.
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Str { dst: 0, text } if text == "%s%d\n")),
            "{:?}",
            p.ops
        );
        assert!(
            !p.ops.iter().any(|o| matches!(o, RegOp::Int { value: 7, .. })),
            "the answer is in the program rather than computed"
        );
    }

    /// GO'S `+` IS NOT JAVA'S, on the same characters.
    #[test]
    fn mixing_a_string_and_a_number_is_a_go_error_and_a_java_concatenation() {
        let e = compile("package main\nfunc main() { print(\"a\" + 1) }")
            .expect_err("Go has no implicit conversion");
        assert!(e.contains("no implicit"), "{e}");

        // The same expression, in Java, joins them.
        let j = crate::java::compile(
            "public class T { public static void main(String[] a) { \
System.out.println(\"a\" + 1); } }",
        )
        .expect("Java converts");
        assert!(j.ops.contains(&crate::lowering::Op::IntToStr));
    }

    #[test]
    fn a_go_program_is_not_a_java_one() {
        crate::java::compile(DEMO).expect_err("a Go file is not Java");
        compile(&crate::java::demo("Demo")).expect_err("a Java class is not Go");
    }

    #[test]
    fn anything_outside_the_subset_is_refused_and_says_what_it_found() {
        let e = compile("func main() { print(\"x\") }").expect_err("no package clause");
        assert!(e.contains("expected `package`"), "{e}");

        let e = compile("package main\nfunc main() { print(\"a\" + \"b\") }")
            .expect_err("string addition needs a call");
        assert!(e.contains("Integers only"), "{e}");

        // TWO STATEMENTS NOW COMPILE, and this assertion used to be that
        // they could not. A test of a limit has to go when the limit does,
        // or the suite asserts the absence of work that is finished.
        let two = compile("package main\nfunc main() { print(\"x\") print(\"y\") }").expect("two statements");
        assert_eq!(
            two.ops.iter().filter(|o| matches!(o, RegOp::Call { .. })).count(),
            2,
            "two statements have to become two: {:?}",
            two.ops
        );

        let e = compile("package main\nfunc main() { }").expect_err("prints nothing");
        assert!(e.contains("prints nothing"), "{e}");

        let e = compile("package main\nfunc main() { print(\"x\") } extra")
            .expect_err("trailing");
        assert!(e.contains("after `main` closes"), "{e}");
    }

    /// WHAT `fmt.Scan` READS FOLLOWS THE VARIABLE'S TYPE, which is what
    /// `fmt.Scan` itself does - it looks at what it was handed - and `var`
    /// gives each one Go's zero value first.
    #[test]
    fn a_scan_reads_what_the_variable_is() {
        let p = compile(
            "package main\nimport \"fmt\"\nfunc main() {\n var n int\n \
fmt.Scan(&n)\n var op string\n fmt.Scan(&op)\n print(op, n)\n}\n",
        )
        .expect("one of each");
        p.check().expect("balanced");
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::ReadInt { .. })), "{:?}", p.ops);
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::ReadStr { .. })), "{:?}", p.ops);
        // The zero values, emitted rather than left to the frame: 0 and "".
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Int { value: 0, .. })));
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Str { text, .. } if text.is_empty())));

        let e = compile(
            "package main\nimport \"fmt\"\nfunc main() {\n var x float64\n \
fmt.Scan(&x)\n print(x)\n}\n",
        )
        .expect_err("two types, and that is not one of them");
        assert!(e.contains("`int` or `string`"), "{e}");
    }

    /// GO REFUSES CONVERSION AND NOT COMPARISON, which is worth a test beside
    /// this language: `"a" + 1` does not compile and `op == "+"` is the
    /// ordinary operator.
    #[test]
    fn strings_compare_even_though_they_do_not_convert() {
        let p = compile(
            "package main\nimport \"fmt\"\nfunc main() {\n var op string\n \
fmt.Scan(&op)\n if op == \"+\" {\n print(\"a\")\n } else if op == \"-\" {\n \
print(\"b\")\n } else {\n print(\"c\")\n }\n}\n",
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
        // And the conversion rule is unchanged.
        let e = compile("package main\nfunc main() { print(\"a\" + 1) }")
            .expect_err("still no implicit conversion");
        assert!(e.contains("no implicit"), "{e}");
    }

    #[test]
    fn several_arguments_build_several_conversions() {
        let p = compile("package main\nfunc main() { print(\"a\", 1, \"b\") }")
            .expect("compiles");
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Str { dst: 0, text } if text == "%s%d%s\n")),
            "{:?}",
            p.ops
        );
    }
}
