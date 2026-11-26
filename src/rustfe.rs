//! A Rust front end: source in, the register form out.
//!
//! Named `rustfe` and not `rust` because this tree is written in Rust and a
//! module called `rust` inside it reads as the language it is written in
//! rather than the language it reads.
//!
//! ## What makes this row Rust rather than Go
//!
//! [`crate::go`] builds its format string from the ARGUMENT TYPES, because
//! Go's `print` has no format. Rust's `println!` has one, written by the
//! programmer, with `{}` where the arguments go - so this front end reads
//! that literal, counts the holes, and checks there are as many arguments as
//! holes. A mismatch is a compile error in Rust and this reports it as one.
//!
//! That is a genuinely different binder from Go's and from Java's, on a
//! program of the same size: Java decides what `+` means, Go refuses to mix
//! the operand types, and this one matches a format against an argument
//! list.
//!
//! ## `println!` is a macro and this is not a macro expander
//!
//! It is read as a call with a format literal in front. A real `println!`
//! expands to `std::io::_print` with a `fmt::Arguments` built by
//! `format_args!`, and nothing here builds one - the call goes to the C
//! library's `printf`, as [`crate::go`]'s does, for the same reason: an
//! object this tree links has libc behind it and not Rust's standard
//! library. Stated rather than hidden.
//!
//! ## What it accepts
//!
//! ```text
//! fn main() {
//!     println!("TEXT {} TEXT", EXPR, ...);
//!     ... as many as you like
//! }
//! ```
//!
//! where EXPR is integer arithmetic over `+ - * /` with the usual
//! precedence and parentheses.

use crate::lowering::{Reg, RegOp, RegisterProgram};
use crate::tokens::{describe, Token};

/// The punctuation a Rust program in this subset uses. `!` is the one no
/// other front end here declares.
pub const PUNCT: &str = "{}();!+-*/%,.:=&";

/// Turn Rust source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    crate::tokens::lex(src, PUNCT)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
}

struct Reader<'a> {
    t: &'a [Token],
    at: usize,
    ops: Vec<RegOp>,
    next: Reg,
    /// Which register holds each binding, and what it holds.
    vars: std::collections::BTreeMap<String, (Reg, Ty)>,
    /// For each `String` buffer, the register the number read into it landed
    /// in. Rust's read is three statements - make a buffer, read into it,
    /// parse it - and this is what carries the value from the second to the
    /// third.
    buffers: std::collections::BTreeMap<String, Option<Reg>>,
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
            .ok_or("more than 256 virtual registers")?;
        Ok(r)
    }

    fn primary(&mut self) -> Result<(Reg, Ty), String> {
        match self.peek().cloned() {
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
            Some(Token::Word(w)) if self.vars.contains_key(&w) => {
                self.at += 1;
                Ok(self.vars[&w])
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

    /// `*`, `/` and `%`, which bind tighter than `+` and `-`.
    ///
    /// TWO FUNCTIONS AND NOT ONE LOOP, because that is what precedence IS. A
    /// single loop over all four operators reads `7 + 5 * 2` as `(7 + 5) * 2`
    /// and gets 24 where Rust gets 17 - and both numbers look like answers.
    fn term(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.primary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Punct('*')) => '*',
                Some(Token::Punct('/')) => '/',
                Some(Token::Punct('%')) => '%',
                _ => break,
            };
            self.at += 1;
            let (b, tb) = self.primary()?;
            self.ints(ta, tb, op)?;
            let dst = self.fresh()?;
            self.ops.push(match op {
                '*' => RegOp::Mul { dst, a, b },
                // `%` IS NOT IN THE REGISTER FORM. It is in the stack form
                // because ArkTS needs it to divide integers at all, and
                // nothing on this side has asked for it - so it is refused by
                // name rather than quietly turned into a division.
                '%' => {
                    return Err("`%` is not an operator this front end lowers \
yet. The register form has no remainder, and turning it into a division would \
compute something else"
                        .into())
                }
                _ => RegOp::Div { dst, a, b },
            });
            a = dst;
            ta = Ty::Int;
        }
        Ok((a, ta))
    }

    /// The one type rule these operators have, in one place so that four
    /// operators cannot end up with three different messages about it.
    fn ints(&self, ta: Ty, tb: Ty, op: char) -> Result<(), String> {
        if ta != tb || ta == Ty::Str {
            return Err(format!(
                "`{op}` on anything but two integers. Rust has no implicit \
conversion either, and `String + &str` needs an owned left operand this \
subset cannot make"
            ));
        }
        Ok(())
    }

    fn expr(&mut self) -> Result<(Reg, Ty), String> {
        let (mut a, mut ta) = self.term()?;
        loop {
            let op = match self.peek() {
                Some(Token::Punct('+')) => '+',
                Some(Token::Punct('-')) => '-',
                _ => break,
            };
            self.at += 1;
            let (b, tb) = self.term()?;
            self.ints(ta, tb, op)?;
            let dst = self.fresh()?;
            self.ops.push(if op == '+' {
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

/// Read a Rust program and produce the register form.
pub fn compile(src: &str) -> Result<RegisterProgram, String> {
    let tokens = lex(src)?;
    let mut r = Reader {
        t: &tokens,
        at: 0,
        ops: Vec::new(),
        next: 1,
        vars: std::collections::BTreeMap::new(),
        buffers: std::collections::BTreeMap::new(),
    };

    r.word("fn")?;
    r.word("main")?;
    r.punct('(')?;
    r.punct(')')?;
    r.punct('{')?;

    // ONE STATEMENT AT A TIME UNTIL `main` CLOSES. This read exactly one
    // `println!` and then demanded the closing brace, which is why a
    // five-line calculator could not be compiled by a front end that had
    // every operator it needed but no second statement.
    //
    // REGISTER 0 IS THE FORMAT STRING, REUSED PER STATEMENT. The operations
    // run in order and each `Call` reads 0 immediately after the `Str` that
    // wrote it, so one slot serves every line; `fresh` starts at 1 and the
    // argument registers are never reused, which keeps `check` able to say
    // that nothing reads an unwritten register.
    let mut ops: Vec<RegOp> = Vec::new();
    while !matches!(r.peek(), Some(Token::Punct('}'))) {
        // `let mut NAME = String::new();` - a buffer to read into. Nothing is
        // emitted: this form has no strings a program can mutate, and what
        // the buffer is FOR is the read on the next line.
        if matches!(r.peek(), Some(Token::Word(w)) if w == "let")
            && matches!(r.t.get(r.at + 1), Some(Token::Word(m)) if m == "mut")
        {
            r.at += 2;
            let name = match r.peek().cloned() {
                Some(Token::Word(n)) => {
                    r.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`let mut` wants a name, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.punct('=')?;
            r.word("String")?;
            r.punct(':')?;
            r.punct(':')?;
            r.word("new")?;
            r.punct('(')?;
            r.punct(')')?;
            r.punct(';')?;
            r.buffers.insert(name, None);
            continue;
        }

        // `std::io::stdin().read_line(&mut NAME).unwrap();` - THE READ. The
        // `&mut` is not decoration: `read_line` appends into a buffer you
        // own, and Rust will not let it be borrowed any other way. `.unwrap()`
        // is where a Rust programmer says what should happen if the read
        // fails; this lowers to `scanf`, which has no way to raise, so the
        // difference is recorded rather than hidden.
        if matches!(r.peek(), Some(Token::Word(w)) if w == "std") {
            r.at += 1;
            r.punct(':')?;
            r.punct(':')?;
            r.word("io")?;
            r.punct(':')?;
            r.punct(':')?;
            r.word("stdin")?;
            r.punct('(')?;
            r.punct(')')?;
            r.punct('.')?;
            r.word("read_line")?;
            r.punct('(')?;
            r.punct('&')?;
            r.word("mut")?;
            let name = match r.peek().cloned() {
                Some(Token::Word(n)) => {
                    r.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`read_line` wants a buffer, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.punct(')')?;
            r.punct('.')?;
            r.word("unwrap")?;
            r.punct('(')?;
            r.punct(')')?;
            r.punct(';')?;
            if !r.buffers.contains_key(&name) {
                return Err(format!(
                    "`read_line` is given `{name}`, which no `let mut \
{name} = String::new();` declared"
                ));
            }
            let dst = r.fresh()?;
            ops.push(RegOp::ReadInt { dst });
            r.buffers.insert(name, Some(dst));
            continue;
        }

        // `let NAME: i32 = BUFFER.trim().parse().unwrap();` - the parse,
        // which is where the number gets its name. The read already happened
        // above, so this binds rather than emits.
        if matches!(r.peek(), Some(Token::Word(w)) if w == "let") {
            r.at += 1;
            let name = match r.peek().cloned() {
                Some(Token::Word(n)) => {
                    r.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`let` wants a name, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.punct(':')?;
            r.word("i32")?;
            r.punct('=')?;
            let buffer = match r.peek().cloned() {
                Some(Token::Word(b)) => {
                    r.at += 1;
                    b
                }
                other => {
                    return Err(format!(
                        "this `let` reads a buffer's text, found {}",
                        describe(other.as_ref())
                    ))
                }
            };
            r.punct('.')?;
            r.word("trim")?;
            r.punct('(')?;
            r.punct(')')?;
            r.punct('.')?;
            r.word("parse")?;
            r.punct('(')?;
            r.punct(')')?;
            r.punct('.')?;
            r.word("unwrap")?;
            r.punct('(')?;
            r.punct(')')?;
            r.punct(';')?;
            match r.buffers.get(&buffer).copied() {
                Some(Some(reg)) => {
                    r.vars.insert(name, (reg, Ty::Int));
                }
                Some(None) => {
                    return Err(format!(
                        "`{buffer}` is parsed before anything was read into it"
                    ))
                }
                None => {
                    return Err(format!(
                        "`{buffer}` is not a buffer this program declared"
                    ))
                }
            }
            continue;
        }

        r.word("println")?;
        // THE `!` IS THE POINT. Without it this is a call to a function
        // called `println`, which Rust does not have, and the error should
        // say so rather than compiling something else.
        r.punct('!').map_err(|_| {
            "`println` without `!`. It is a macro, and a function of that \
name does not exist".to_string()
        })?;
        r.punct('(')?;

        let template = match r.peek().cloned() {
            Some(Token::Str(s)) => {
                r.at += 1;
                s
            }
            other => {
                return Err(format!(
                    "`println!` wants a format literal first, found {}",
                    describe(other.as_ref())
                ))
            }
        };

        r.ops.clear();
        let mut args: Vec<(Reg, Ty)> = Vec::new();
        while matches!(r.peek(), Some(Token::Punct(','))) {
            r.at += 1;
            args.push(r.expr()?);
        }
        r.punct(')')?;
        r.punct(';')?;

        // THE FORMAT IS THE PROGRAMMER'S AND THE HOLES ARE COUNTED. A `{}`
        // with no argument, or an argument with no `{}`, is a compile error
        // in Rust and is one here.
        let holes = template.matches("{}").count();
        if holes != args.len() {
            return Err(format!(
                "the format has {holes} `{{}}` and {} argument(s) follow it. \
Rust checks this at compile time and so does this",
                args.len()
            ));
        }
        let mut format = String::new();
        let mut rest = template.as_str();
        for (_, ty) in &args {
            let at = rest.find("{}").expect("counted above");
            format.push_str(&rest[..at]);
            format.push_str(match ty {
                Ty::Int => "%d",
                Ty::Str => "%s",
            });
            rest = &rest[at + 2..];
        }
        format.push_str(rest);
        // `println!` ends the line; `print!` would not, and this subset has
        // only the one.
        format.push('\n');

        ops.push(RegOp::Str {
            dst: 0,
            text: format,
        });
        ops.extend(r.ops.drain(..));
        let mut call_args = vec![0u8];
        call_args.extend(args.iter().map(|(r, _)| *r));
        ops.push(RegOp::Call {
            name: "printf".into(),
            args: call_args,
        });
    }
    r.punct('}')?;
    if r.at != tokens.len() {
        return Err(format!(
            "{} token(s) after `main` closes",
            tokens.len() - r.at
        ));
    }
    if ops.is_empty() {
        return Err("`main` has no statements, so this program prints nothing \
and a gate over its output would pass on an empty file"
            .into());
    }
    ops.push(RegOp::Return { status: 0 });

    Ok(RegisterProgram {
        name: "main".into(),
        ops,
    })
}

/// The program the Rust row of `tools/emitter.sh` compiles.
pub const DEMO: &str = "fn main() {\n    println!(\"librarian {}\", 3 + 4);\n}\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_compiles_and_the_format_comes_from_the_programmer() {
        let p = compile(DEMO).expect("the demo is in the subset");
        p.check().expect("balanced");
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Str { dst: 0, text } if text == "librarian %d\n")),
            "{:?}",
            p.ops
        );
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::Add { .. })));
        assert!(!p.ops.iter().any(|o| matches!(o, RegOp::Int { value: 7, .. })));
    }

    /// THE BINDER'S OWN JOB HERE, and it is neither Java's nor Go's: match
    /// the format's holes against the argument list.
    #[test]
    fn a_format_with_the_wrong_number_of_holes_is_refused() {
        let e = compile("fn main() {\n    println!(\"a {} b {}\", 1);\n}\n")
            .expect_err("two holes, one argument");
        assert!(e.contains("2 `{}` and 1 argument"), "{e}");

        let e = compile("fn main() {\n    println!(\"a\", 1);\n}\n")
            .expect_err("no holes, one argument");
        assert!(e.contains("0 `{}` and 1 argument"), "{e}");

        compile("fn main() {\n    println!(\"a\");\n}\n").expect("none and none");
    }

    #[test]
    fn println_without_its_bang_is_refused_by_name() {
        let e = compile("fn main() {\n    println(\"a\");\n}\n")
            .expect_err("it is a macro");
        assert!(e.contains("does not exist"), "{e}");
    }

    /// `!` is Rust's and no other front end here declares it.
    #[test]
    fn the_bang_belongs_to_this_language_alone() {
        lex("a!").expect("Rust has it");
        crate::go::lex("a!").expect_err("Go does not");
        crate::java::lex("a!").expect_err("Java does not");
    }

    #[test]
    fn a_rust_program_is_not_a_go_one() {
        crate::go::compile(DEMO).expect_err("a Rust macro is not Go");
        compile(crate::go::DEMO).expect_err("a Go package is not Rust");
    }

    #[test]
    fn anything_outside_the_subset_is_refused_and_says_what_it_found() {
        let e = compile("fn other() { println!(\"a\"); }").expect_err("not main");
        assert!(e.contains("expected `main`"), "{e}");
        let e = compile("fn main() { println!(\"{}\", \"a\" + \"b\"); }")
            .expect_err("string addition");
        assert!(e.contains("two integers"), "{e}");
        // And in the format position the parser objects earlier, which is a
        // different refusal and also right.
        let e = compile("fn main() { println!(\"a\" + \"b\"); }")
            .expect_err("the format literal stands alone");
        assert!(e.contains("expected `)`"), "{e}");
        let e = compile("fn main() { println!(1); }").expect_err("no format literal");
        assert!(e.contains("format literal first"), "{e}");
    }
}
