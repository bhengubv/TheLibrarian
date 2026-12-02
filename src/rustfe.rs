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
    ops: Vec<RegOp>,
    next: Reg,
    /// Which register holds each binding, and what it holds.
    vars: std::collections::BTreeMap<String, (Reg, Ty)>,
    /// Which of them were bound with `mut`. RUST REFUSES AN ASSIGNMENT TO A
    /// BINDING WITHOUT IT, by name, and a front end that let both through
    /// would be reading a language that is not Rust.
    mutable: std::collections::BTreeSet<String>,
    /// `let mut n;` - DECLARED AND NOT YET WRITTEN, which is the form the
    /// assignment row's own program uses. The register exists from here so
    /// the assignment has somewhere to write; the TYPE is not known until
    /// something is assigned, which is also Rust's rule - it infers the type
    /// of such a binding from the first assignment.
    declared: std::collections::BTreeMap<String, Reg>,
    /// For each `String` buffer, the register holding the text read into it.
    /// Rust's read is three statements - make a buffer, read into it, parse
    /// it - and this is what carries the text from the second to the third.
    buffers: std::collections::BTreeMap<String, Option<Reg>>,
    /// The program, which statements append to.
    ///
    /// SEPARATE FROM `ops`, WHICH IS ONE STATEMENT'S EXPRESSIONS. The format
    /// string for a `println!` has to be written to v0 BEFORE the arguments
    /// are computed, and the arguments are only known after they are read -
    /// so a statement builds its expressions aside and then lands them here
    /// in the right order.
    out: Vec<RegOp>,
    /// The next unused label number.
    labels: u32,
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

    /// The next unused label number.
    fn label(&mut self) -> u32 {
        let n = self.labels;
        self.labels += 1;
        n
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

    /// Move the statement's expression operations into the program.
    ///
    /// `std::mem::take` RATHER THAN A DRAIN, because draining one field into
    /// another borrows `self` twice and the compiler is right to refuse it.
    fn flush(&mut self) {
        let taken = std::mem::take(&mut self.ops);
        self.out.extend(taken);
    }

    /// `A == B` on two string slices, leaving 1 or 0 in a register.
    ///
    /// `==` ON `&str` COMPARES TEXT IN RUST, as it does in Kotlin and Python
    /// and does NOT in Java - where it compares references and
    /// [`crate::java`] refuses it by name. One operator, four languages,
    /// three different answers about what it means.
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
            return Err("`==` is given something that is not a string slice. \
This subset compares text and nothing else"
                .into());
        }
        let dst = self.fresh()?;
        self.flush();
        self.out.push(RegOp::EqStr { dst, a, b });
        Ok(dst)
    }

    /// `{ ... }` - statements until the brace closes.
    ///
    /// NOTHING COMES BACK OUT, unlike the stack form's blocks. Control flow
    /// here is labels and jumps, so an arm is a stretch of the one
    /// instruction list rather than a program of its own - which is the
    /// difference [`crate::lowering::RegisterForm`] has always described.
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
    /// NO PARENTHESES ROUND THE CONDITION, which is Rust's rule and the
    /// reason this parser is not Java's: `if (x)` would be a condition in
    /// parentheses, which Rust's own compiler warns about.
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

    /// `while COND { ... }`.
    ///
    /// NO PARENTHESES, the same as the `if` above and for the same reason:
    /// that is what the language does, and `rustfmt` takes them out.
    ///
    /// THE CONDITION IS EMITTED BELOW THE LABEL. `condition` writes its
    /// comparison into the program where it is called, so putting the label
    /// first is what makes the comparison part of the round - it reads the
    /// variable again every time. Above the label it would test the value the
    /// variable held before the loop, which the body cannot change, and the
    /// program would spin.
    ///
    /// RUST'S OWN `while` NEEDS NOTHING ELSE: `loop` and `for` are separate
    /// keywords in the language rather than spellings of this one, and a
    /// subset that read `while` as all three would be claiming an iterator
    /// protocol it has no way to lower.
    fn while_statement(&mut self) -> Result<(), String> {
        self.word("while")?;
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

    /// One statement.
    fn statement(&mut self) -> Result<(), String> {
        if matches!(self.peek(), Some(Token::Word(w)) if w == "if") {
            return self.if_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "while") {
            return self.while_statement();
        }
        // `let mut NAME = String::new();` - a buffer to read into. Nothing is
        // emitted: what the buffer is FOR is the read on the next line.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "let")
            && matches!(self.t.get(self.at + 1), Some(Token::Word(m)) if m == "mut")
        {
            // WHICH `let mut` THIS IS, DECIDED BEFORE ANYTHING IS CONSUMED.
            // Three forms share the keyword: a buffer to read into, a variable
            // with no value yet, and a variable bound to an expression. The
            // first is `= String::new()` and the token after the `=` says so.
            let is_buffer = matches!(self.t.get(self.at + 3), Some(Token::Punct('=')))
                && matches!(self.t.get(self.at + 4), Some(Token::Word(w)) if w == "String");
            if !is_buffer {
                self.at += 2;
                let name = self.binding("`let mut`")?;
                // `let mut NAME;` - declared, unwritten, and its type decided
                // by the first assignment, which is what Rust does with it.
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                    let dst = self.fresh()?;
                    self.mutable.insert(name.clone());
                    self.declared.insert(name, dst);
                    return Ok(());
                }
                // `let mut NAME = EXPR;`
                self.punct('=')?;
                self.ops.clear();
                let (src, ty) = self.expr()?;
                self.punct(';')?;
                // A REGISTER OF THE VARIABLE'S OWN, written from the
                // expression's. The expression's register belongs to the
                // expression; an assignment later has to write the
                // VARIABLE's, and a variable that shared a register with the
                // expression that first filled it would have nowhere of its
                // own to be written to.
                let dst = self.fresh()?;
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                self.mutable.insert(name.clone());
                self.vars.insert(name, (dst, ty));
                return Ok(());
            }
            self.at += 2;
            let name = self.binding("`let mut`")?;
            self.punct('=')?;
            self.word("String")?;
            self.punct(':')?;
            self.punct(':')?;
            self.word("new")?;
            self.punct('(')?;
            self.punct(')')?;
            self.punct(';')?;
            self.buffers.insert(name, None);
            return Ok(());
        }

        // `std::io::stdin().read_line(&mut NAME).unwrap();` - THE READ, and
        // what it reads is TEXT. The `&mut` is not decoration: `read_line`
        // appends into a buffer you own, and Rust will not let it be borrowed
        // any other way. `.unwrap()` is where a Rust programmer says what
        // should happen if the read fails; this lowers to a `scanf` that has
        // no way to raise, so the difference is recorded rather than hidden.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "std") {
            self.at += 1;
            self.punct(':')?;
            self.punct(':')?;
            self.word("io")?;
            self.punct(':')?;
            self.punct(':')?;
            self.word("stdin")?;
            self.punct('(')?;
            self.punct(')')?;
            self.punct('.')?;
            self.word("read_line")?;
            self.punct('(')?;
            self.punct('&')?;
            self.word("mut")?;
            let name = self.binding("`read_line`")?;
            self.punct(')')?;
            self.punct('.')?;
            self.word("unwrap")?;
            self.punct('(')?;
            self.punct(')')?;
            self.punct(';')?;
            if !self.buffers.contains_key(&name) {
                return Err(format!(
                    "`read_line` is given `{name}`, which no `let mut \
{name} = String::new();` declared"
                ));
            }
            let dst = self.fresh()?;
            self.out.push(RegOp::ReadStr { dst });
            self.buffers.insert(name, Some(dst));
            return Ok(());
        }

        // `let NAME: i32 = BUFFER.trim().parse().unwrap();` and
        // `let NAME = BUFFER.trim();` - THE PARSE, OR NOT.
        //
        // THE TYPE ANNOTATION IS WHAT DECIDES, which is what it does in Rust
        // too: `.parse()` is generic in its return type and `: i32` is how
        // the programmer says which. Without the annotation the binding is
        // the `&str` that `.trim()` returns, and reading an operator is
        // exactly that.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "let") {
            // `let NAME = EXPR;` - AN IMMUTABLE BINDING, which is the same
            // statement as the `let mut` above without the keyword. Added
            // with the assignment rather than after it: `let mut n = 0` and
            // `let n = 0` differing in whether they compile at all would be
            // an asymmetry in this front end and not in Rust.
            //
            // WHICH `let` THIS IS, decided before anything is consumed: the
            // read pipeline below is `= BUFFER.trim()`, so a `=` followed by
            // the name of a buffer this program declared and then a `.` is
            // that, and anything else is an expression.
            let pipeline = {
                let mut i = self.at + 2;
                if matches!(self.t.get(i), Some(Token::Punct(':'))) {
                    i += 2;
                }
                matches!(self.t.get(i), Some(Token::Punct('=')))
                    && matches!(self.t.get(i + 1), Some(Token::Word(b)) if self.buffers.contains_key(b))
                    && matches!(self.t.get(i + 2), Some(Token::Punct('.')))
            };
            if !pipeline {
                self.at += 1;
                let name = self.binding("`let`")?;
                self.punct('=')?;
                self.ops.clear();
                let (src, ty) = self.expr()?;
                self.punct(';')?;
                let dst = self.fresh()?;
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                self.vars.insert(name, (dst, ty));
                return Ok(());
            }
            self.at += 1;
            let name = self.binding("`let`")?;
            let number = if matches!(self.peek(), Some(Token::Punct(':'))) {
                self.at += 1;
                self.word("i32")?;
                true
            } else {
                false
            };
            self.punct('=')?;
            let buffer = self.binding("this `let`")?;
            self.punct('.')?;
            self.word("trim")?;
            self.punct('(')?;
            self.punct(')')?;
            if number {
                self.punct('.')?;
                self.word("parse")?;
                self.punct('(')?;
                self.punct(')')?;
                self.punct('.')?;
                self.word("unwrap")?;
                self.punct('(')?;
                self.punct(')')?;
            }
            self.punct(';')?;
            let text = match self.buffers.get(&buffer).copied() {
                Some(Some(reg)) => reg,
                Some(None) => {
                    return Err(format!(
                        "`{buffer}` is used before anything was read into it"
                    ))
                }
                None => {
                    return Err(format!(
                        "`{buffer}` is not a buffer this program declared"
                    ))
                }
            };
            if number {
                // `.parse()` IS A STEP OF ITS OWN, because it is one in the
                // language: `read_line` gave text and this turns text into a
                // number. Lowering the read itself to `scanf("%d")` - which
                // is what this used to do - made a program reading into a
                // String look like one reading a number, and left no way to
                // read a word at all.
                let dst = self.fresh()?;
                self.out.push(RegOp::StrToInt { dst, src: text });
                self.vars.insert(name, (dst, Ty::Int));
            } else {
                self.vars.insert(name, (text, Ty::Str));
            }
            return Ok(());
        }

        // `NAME = EXPR;` - AN ASSIGNMENT, to a binding that was declared
        // `mut`. The variable's own register is written again and the name
        // keeps it; see [`crate::lowering::RegOp::Move`].
        if let Some(Token::Word(w)) = self.peek().cloned() {
            let known = self.vars.contains_key(&w) || self.declared.contains_key(&w);
            if known
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('=')))
                && !matches!(self.t.get(self.at + 2), Some(Token::Punct('=')))
            {
                if !self.mutable.contains(&w) {
                    return Err(format!(
                        "`{w}` is not declared `mut` and cannot be assigned to. Rust refuses that by name too - `cannot assign twice to immutable variable`"
                    ));
                }
                self.at += 2;
                self.ops.clear();
                let (src, ty) = self.expr()?;
                self.punct(';')?;
                // A BINDING WITH NO VALUE YET TAKES ITS TYPE FROM HERE, which
                // is Rust's own rule for `let mut n;`. One that already has a
                // type keeps it, and a second assignment of the other type is
                // refused.
                let dst = match self.declared.remove(&w) {
                    Some(dst) => dst,
                    None => {
                        let (dst, want) = self.vars[&w];
                        if ty != want {
                            return Err(format!(
                                "`{w}` holds a {} and is assigned a {}. Rust has no implicit conversion between them",
                                name_of(want),
                                name_of(ty)
                            ));
                        }
                        dst
                    }
                };
                self.flush();
                self.out.push(RegOp::Move { dst, src });
                self.vars.insert(w, (dst, ty));
                return Ok(());
            }
        }
        self.println()
    }

    /// A name, or an error naming what wanted one.
    fn binding(&mut self, what: &str) -> Result<String, String> {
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

    /// `println!("TEXT {} TEXT", EXPR, ...);`
    fn println(&mut self) -> Result<(), String> {
        self.word("println")?;
        // THE `!` IS THE POINT. Without it this is a call to a function
        // called `println`, which Rust does not have, and the error should
        // say so rather than compiling something else.
        self.punct('!').map_err(|_| {
            "`println` without `!`. It is a macro, and a function of that \
name does not exist"
                .to_string()
        })?;
        self.punct('(')?;

        let template = match self.peek().cloned() {
            Some(Token::Str(s)) => {
                self.at += 1;
                s
            }
            other => {
                return Err(format!(
                    "`println!` wants a format literal first, found {}",
                    describe(other.as_ref())
                ))
            }
        };

        self.ops.clear();
        let mut args: Vec<(Reg, Ty)> = Vec::new();
        while matches!(self.peek(), Some(Token::Punct(','))) {
            self.at += 1;
            args.push(self.expr()?);
        }
        self.punct(')')?;
        self.punct(';')?;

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

        self.out.push(RegOp::Str {
            dst: 0,
            text: format,
        });
        self.flush();
        let mut call_args = vec![0u8];
        call_args.extend(args.iter().map(|(r, _)| *r));
        self.out.push(RegOp::Call {
            name: "printf".into(),
            args: call_args,
        });
        Ok(())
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
        mutable: std::collections::BTreeSet::new(),
        declared: std::collections::BTreeMap::new(),
        buffers: std::collections::BTreeMap::new(),
        out: Vec::new(),
        labels: 0,
    };

    r.word("fn")?;
    r.word("main")?;
    r.punct('(')?;
    r.punct(')')?;
    r.punct('{')?;

    // ONE STATEMENT AT A TIME UNTIL `main` CLOSES, and a statement may now
    // be a block: `statement` is a method on the reader rather than this
    // loop's body, because an `if` arm is a list of statements and one of
    // those can be another `if`.
    //
    // REGISTER 0 IS THE FORMAT STRING, REUSED PER STATEMENT. The operations
    // run in order and each `Call` reads 0 immediately after the `Str` that
    // wrote it, so one slot serves every line; `fresh` starts at 1 and the
    // argument registers are never reused, which keeps `check` able to say
    // that nothing reads an unwritten register.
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
    let mut ops = r.out;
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

    /// THE READ GIVES TEXT AND `.parse()` MAKES IT A NUMBER, which is two
    /// steps in Rust and is now two operations here. It used to be one: a
    /// `read_line` into a `String` lowered straight to `scanf("%d")`, so a
    /// program reading text looked like one reading a number and there was no
    /// way to read a word at all.
    #[test]
    fn a_read_is_text_and_the_parse_is_a_step_of_its_own() {
        let p = compile(
            "fn main() {\n let mut s = String::new();\n \
std::io::stdin().read_line(&mut s).unwrap();\n let n: i32 = \
s.trim().parse().unwrap();\n println!(\"{}\", n);\n}\n",
        )
        .expect("the three-statement read");
        p.check().expect("every operand is written before it is read");
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::ReadStr { .. })), "{:?}", p.ops);
        assert!(p.ops.iter().any(|o| matches!(o, RegOp::StrToInt { .. })), "{:?}", p.ops);
        assert!(
            !p.ops.iter().any(|o| matches!(o, RegOp::ReadInt { .. })),
            "a `read_line` is not a numeric read: {:?}",
            p.ops
        );

        // WITHOUT THE TYPE ANNOTATION the binding is the `&str` that `.trim()`
        // returns, which is what reading an operator is - and no conversion
        // is emitted.
        let p = compile(
            "fn main() {\n let mut s = String::new();\n \
std::io::stdin().read_line(&mut s).unwrap();\n let op = s.trim();\n \
println!(\"{}\", op);\n}\n",
        )
        .expect("a word");
        assert!(!p.ops.iter().any(|o| matches!(o, RegOp::StrToInt { .. })), "{:?}", p.ops);
    }

    /// A BRANCH IS LABELS AND JUMPS HERE, which is what the register form
    /// is - against the stack form, where the arms live inside the operation.
    #[test]
    fn a_chain_of_conditions_becomes_labels_and_jumps_that_hold_together() {
        let p = compile(
            "fn main() {\n let mut s = String::new();\n \
std::io::stdin().read_line(&mut s).unwrap();\n let op = s.trim();\n \
if op == \"+\" {\n println!(\"a\");\n } else if op == \"-\" {\n \
println!(\"b\");\n } else {\n println!(\"c\");\n }\n}\n",
        )
        .expect("a chain");
        // `check` IS THE ASSERTION THAT MATTERS: it refuses a register
        // written only on a path a jump can skip, and every format string
        // here is written inside an arm.
        p.check().expect("no arm reads what another arm wrote");
        assert_eq!(
            p.ops.iter().filter(|o| matches!(o, RegOp::EqStr { .. })).count(),
            2,
            "{:?}",
            p.ops
        );
        let labels: Vec<u32> = p
            .ops
            .iter()
            .filter_map(|o| match o {
                RegOp::Label(n) => Some(*n),
                _ => None,
            })
            .collect();
        assert_eq!(labels.len(), 4, "two branches, two labels each: {labels:?}");
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), labels.len(), "a label is reused: {labels:?}");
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

    /// AN ASSIGNMENT WRITES THE VARIABLE'S OWN REGISTER, and a binding
    /// without `mut` refuses one by name - which is Rust's rule and not this
    /// subset's convenience.
    #[test]
    fn an_assignment_writes_the_binding_and_an_immutable_one_refuses() {
        let p = compile("fn main() {\n    let mut n;\n    n = 3 + 4;\n    println!(\"librarian {}\", n);\n}\n")
            .expect("`let mut n;` then an assignment");
        p.check().expect("every operand is written before it is read");
        assert!(
            p.ops.iter().any(|o| matches!(o, RegOp::Move { .. })),
            "the assignment emitted no write: {:?}",
            p.ops
        );
        assert!(
            !p.ops.iter().any(|o| matches!(o, RegOp::Int { value: 7, .. })),
            "the answer is in the program rather than computed by it"
        );

        // `let mut n = 0;` as well, which is the form this row's own sentence
        // quoted as the refusal.
        compile("fn main() {\n    let mut n = 0;\n    n = 3 + 4;\n    println!(\"librarian {}\", n);\n}\n")
            .expect("a mutable binding with an initialiser");

        let e = compile("fn main() {\n    let n = 0;\n    n = 3 + 4;\n    println!(\"librarian {}\", n);\n}\n")
            .expect_err("no `mut`");
        assert!(e.contains("not declared `mut`"), "{e}");
    }
}
