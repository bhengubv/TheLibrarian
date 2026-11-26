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
pub const PUNCT: &str = "{}()+-*/,.&";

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
    };

    r.word("package")?;
    r.word("main")?;
    // `import "fmt"`, WHICH A GO PROGRAM THAT READS HAS TO HAVE. Nothing is
    // resolved out of it - `fmt.Scan` is recognised below and lowered to the
    // C library's `scanf` - but a Go file calling `fmt.Scan` without the
    // import does not compile in Go, so one that leaves it out should not
    // compile here either.
    let mut imported_fmt = false;
    if matches!(r.peek(), Some(Token::Word(w)) if w == "import") {
        r.at += 1;
        match r.peek().cloned() {
            Some(Token::Str(p)) if p == "fmt" => {
                r.at += 1;
                imported_fmt = true;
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

    // ONE CALL PER STATEMENT. This refused the second `print` outright -
    // "this subset makes one call" - on the grounds that one format string
    // lived in v0. It still does: the format is rebuilt per statement and
    // written to v0 again, and because the operations run in order each call
    // reads it straight after the `Str` that wrote it.
    let mut statements = 0usize;
    let mut ops: Vec<RegOp> = Vec::new();
    while !matches!(r.peek(), Some(Token::Punct('}'))) {
        if r.peek().is_none() {
            return Err("the program ends inside `main`".into());
        }
        // `var NAME int`, which is where a Go variable comes from. No
        // initialiser: Go's zero value is 0 and that is what the register
        // holds until something writes it.
        if matches!(r.peek(), Some(Token::Word(w)) if w == "var") {
            r.at += 1;
            let name = match r.peek().cloned() {
                Some(Token::Word(n)) => {
                    r.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`var` wants a name, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.word("int")?;
            let dst = r.fresh()?;
            ops.push(RegOp::Int { dst, value: 0 });
            r.vars.insert(name, (dst, Ty::Int));
            if matches!(r.peek(), Some(Token::Punct(';'))) {
                r.at += 1;
            }
            continue;
        }
        // `fmt.Scan(&NAME)`. The `&` is not decoration: `fmt.Scan` writes
        // through a pointer, and Go requires the address exactly as C's
        // `scanf` does - which is what this lowers to.
        if matches!(r.peek(), Some(Token::Word(w)) if w == "fmt") {
            if !imported_fmt {
                return Err("`fmt` is used and not imported. Go refuses that \
and so does this".into());
            }
            r.at += 1;
            r.punct('.')?;
            r.word("Scan")?;
            r.punct('(')?;
            r.punct('&')?;
            let name = match r.peek().cloned() {
                Some(Token::Word(n)) => {
                    r.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`fmt.Scan` wants the address of a variable, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.punct(')')?;
            if matches!(r.peek(), Some(Token::Punct(';'))) {
                r.at += 1;
            }
            let (dst, _) = *r.vars.get(&name).ok_or_else(|| {
                format!("`fmt.Scan(&{name})` names something no `var` declared")
            })?;
            ops.push(RegOp::ReadInt { dst });
            continue;
        }
        r.word("print")?;
        r.punct('(')?;
        r.ops.clear();
        let mut format = String::new();
        let mut args: Vec<Reg> = Vec::new();
        loop {
            let (reg, ty) = r.expr()?;
            // THE FORMAT IS BUILT FROM THE TYPES, which is what a `print`
            // with no format has to do - Go's own builtin does the same
            // thing inside the runtime.
            format.push_str(match ty {
                Ty::Int => "%d",
                Ty::Str => "%s",
            });
            args.push(reg);
            if matches!(r.peek(), Some(Token::Punct(','))) {
                r.at += 1;
                continue;
            }
            break;
        }
        r.punct(')')?;
        if matches!(r.peek(), Some(Token::Punct(';'))) {
            r.at += 1;
        }
        format.push('\n');
        ops.push(RegOp::Str {
            dst: 0,
            text: format,
        });
        ops.extend(r.ops.drain(..));
        let mut call_args = vec![0u8];
        call_args.extend(args);
        ops.push(RegOp::Call {
            name: "printf".into(),
            args: call_args,
        });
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
