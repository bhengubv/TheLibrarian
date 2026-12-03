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
//! ## Indentation, which is this language's own lexer problem
//!
//! INDENT and DEDENT are what make Python's lexer different from every other
//! one here: nine of the ten mark a block with `{`, which a lexer can see
//! without counting, and Python marks it with the COLUMN a line starts in.
//! That needs a count and a stack of the enclosing blocks' columns, so
//! [`crate::tokens::Layout`] is a parameter and this is the only front end
//! that passes `Indentation`.
//!
//! Both of Python's block forms are read:
//!
//! ```text
//! if op == "+": print(str(a + b))
//! elif op == "/":
//!     if b == 0: print("cannot divide by zero")
//!     else: print(str(a // b))
//! else: print("I do not know that operator")
//! ```
//!
//! A SAME-LINE BODY TAKES ONE SIMPLE STATEMENT, which is Python's rule rather
//! than this subset's: `if a: if b: x` is a syntax error in Python too,
//! because a compound statement needs a block. So a branch inside a branch
//! has to be indented, and now can be.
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
/// No `;`. The colon arrived with `if`, and what it opens here is a
/// SAME-LINE body rather than an indented block - see the note on
/// indentation in the module header, which is the one Python feature this
/// subset still does not have.
pub const PUNCT: &str = "()+-*/%,.=:<&|!";

/// Turn Python source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    // `#` COMMENTS AND `//` AS AN OPERATOR, which is one decision and not
        // two: the shared lexer reads `//` as a line comment for every other
        // language here, and in Python it is floor division.
    crate::tokens::lex_all(
        src,
        PUNCT,
        crate::tokens::Comments::Hash,
        crate::tokens::Layout::Indentation,
    )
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
            // `input()` ON ITS OWN, which is the same builtin as above
            // without `int()` round it - and in Python that is the whole
            // difference between reading a number and reading a word.
            Some(Token::Word(w)) if w == "input" => {
                self.at += 1;
                self.punct('(')?;
                self.punct(')')?;
                self.ops.push(Op::ReadStr);
                Ok(Ty::Str)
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

    /// `+` and `-`, which bind tighter than every operator added for G-22
    /// and looser than `*`.
    ///
    /// THIS USED TO BE `expr` AND THE RENAME IS THE WHOLE OF WHAT G-22 DID
    /// TO THIS FILE'S SHAPE. `expr` is now the top of a ladder - `and`, then
    /// a comparison, then `|`, then `&`, then `<<`, then this - and Python's
    /// own precedence table is what the rungs are in that order. A front end
    /// that had bolted `&` on beside `+` would compile `3 | 4 + 1` as
    /// `(3 | 4) + 1`, which is 8 where Python says 7.
    fn additive(&mut self) -> Result<Ty, String> {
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

    /// `<<`, which binds tighter than `&`.
    ///
    /// TWO CHARACTERS AND THE LEXER HANDS THEM OVER SEPARATELY, the same way
    /// `//` arrives - so this has to look at BOTH before it takes either. A
    /// lone `<` is a comparison four rungs up, and a shift level that
    /// consumed the first `<` would eat it.
    fn shift(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.additive()?;
        while matches!(self.peek(), Some(Token::Punct('<')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('<')))
        {
            self.at += 2;
            let right = self.additive()?;
            self.ints("<<", left, right)?;
            self.ops.push(Op::ShlInt);
            left = Ty::Int;
        }
        Ok(left)
    }

    /// `&`, which binds tighter than `|` and looser than `<<`.
    ///
    /// THE BITWISE ONE. Python spells the logical one `and`, a word, so these
    /// two cannot be confused here the way they can in the four languages
    /// that spell them `&` and `&&` - which is why [`crate::java`] refuses
    /// a lone `&` between two conditions and this does not have to.
    fn bitand(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.shift()?;
        while matches!(self.peek(), Some(Token::Punct('&'))) {
            self.at += 1;
            let right = self.shift()?;
            self.ints("&", left, right)?;
            self.ops.push(Op::AndInt);
            left = Ty::Int;
        }
        Ok(left)
    }

    /// `|`, the loosest of the bitwise operators and still tighter than a
    /// comparison.
    fn bitor(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.bitand()?;
        while matches!(self.peek(), Some(Token::Punct('|'))) {
            self.at += 1;
            let right = self.bitand()?;
            self.ints("|", left, right)?;
            self.ops.push(Op::OrInt);
            left = Ty::Int;
        }
        Ok(left)
    }

    /// `==` or `<`, and AT MOST ONE OF THEM.
    ///
    /// PYTHON CHAINS COMPARISONS AND THIS REFUSES TO, by name, which is the
    /// one place in this ladder where reading the obvious thing would be a
    /// wrong answer rather than a missing feature: `1 < 2 < 3` in Python
    /// means `1 < 2 and 2 < 3`, and a left-associative read makes it
    /// `(1 < 2) < 3` - `True < 3` - which is `1 < 3`, which is also True. The
    /// program compiles, runs, prints the right answer and is a different
    /// program. So a second comparison operator is refused where it is seen.
    ///
    /// `==` COMPARES TEXT IN PYTHON, and the identity comparison a Java
    /// programmer has to avoid is spelled `is` here - so the two cannot be
    /// confused, which is exactly the confusion [`crate::java`] refuses by
    /// name on the same two characters.
    fn comparison(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let left = self.bitor()?;
        let which = match self.peek() {
            Some(Token::Punct('=')) => '=',
            Some(Token::Punct('!')) => '!',
            // A LONE `<`. The shift level below has already taken `<<`, so
            // one here is the comparison and nothing else.
            Some(Token::Punct('<')) => '<',
            _ => return Ok(left),
        };
        self.at += 1;
        let negated = which == '!';
        if which != '<' {
            self.punct('=').map_err(|e| {
                format!(
                    "`{which}` alone is not a comparison in Python: a single \
`=` is an assignment and a single `!` is nothing at all, so this wants \
`{which}=` - and {e}"
                )
            })?;
        }
        let right = self.bitor()?;
        if which == '<' {
            self.ints("<", left, right)?;
            self.ops.push(Op::LtInt);
        } else {
            // ONE SPELLING OVER BOTH KINDS, which is Python's - and two
            // operations underneath, because ONE of the four encoders cannot
            // do it with one instruction. The front end picks from the
            // operand types; the interpreter would decide at run time from
            // the values.
            match (left, right) {
                (Ty::Int, Ty::Int) => self.ops.push(Op::EqInt),
                (Ty::Str, Ty::Str) => self.ops.push(Op::EqStr),
                _ => {
                    return Err(format!(
                        "`==` is given a {} and a {}. Python answers False \
rather than refusing, which makes it a test that can never pass - so it is \
refused here instead of compiled into a branch nothing takes",
                        name_of(left),
                        name_of(right)
                    ))
                }
            }
            if negated {
                // `!=` IS THE EQUALITY FOLLOWED BY A TEST AGAINST ZERO, and
                // neither form grew an operation for it. The comparison
                // leaves 1 or 0, and `x == 0` over that is exactly `not x` -
                // exact rather than close, because the form has no other
                // values for it to get wrong. The alternative was a `NeInt`
                // in both shapes and four more opcodes to confirm against
                // four machines; two instructions that are already encoded
                // and already run cost less and can be checked on the page.
                self.ops.push(Op::Int(0));
                self.ops.push(Op::EqInt);
            }
        }
        if matches!(self.peek(), Some(Token::Punct('<')))
            || (matches!(self.peek(), Some(Token::Punct('!')))
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('='))))
            || (matches!(self.peek(), Some(Token::Punct('=')))
                && matches!(self.t.get(self.at + 1), Some(Token::Punct('='))))
        {
            return Err("two comparisons in a row. Python CHAINS them - \
`a < b < c` means `a < b and b < c` - and reading them left to right instead \
would compile a program that prints the right answer for the wrong reason, so \
the chain is refused rather than guessed at"
                .into());
        }
        Ok(Ty::Int)
    }

    /// Insist on two numbers for an operator that has no other reading.
    fn ints(&mut self, what: &str, left: Ty, right: Ty) -> Result<(), String> {
        if left != Ty::Int || right != Ty::Int {
            return Err(format!(
                "`{what}` is given a {} and a {}. Python has no such operator \
between them",
                name_of(left),
                name_of(right)
            ));
        }
        Ok(())
    }

    /// The top of the ladder: `and`, which short-circuits.
    ///
    /// A WORD AND NOT A CHARACTER, which is Python's spelling and the reason
    /// the lexer needs nothing new for it.
    ///
    /// AND IT DOES NOT EVALUATE THE RIGHT SIDE WHEN THE LEFT IS FALSE, which
    /// is what [`Op::AndAlso`] carries into the form rather than something
    /// this front end can arrange with an `AndInt`. `n != 0 and 7 // n == 1`
    /// is a correct Python program and a ZeroDivisionError in a compiler that
    /// evaluated both sides.
    fn expr(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.comparison()?;
        while matches!(self.peek(), Some(Token::Word(w)) if w == "and") {
            self.at += 1;
            if left != Ty::Int {
                return Err(format!(
                    "the left side of `and` is a {}. Python would answer with \
the operand itself rather than a truth value, which this form has no room for",
                    name_of(left)
                ));
            }
            // THE RIGHT SIDE IS TAKEN BACK OUT, the same way a loop's body
            // is: it has to sit INSIDE the operation, or it runs before the
            // test that decides whether it should run at all.
            let mark = self.ops.len();
            let right = self.comparison()?;
            if right != Ty::Int {
                return Err(format!(
                    "the right side of `and` is a {}, and the test wants a \
number",
                    name_of(right)
                ));
            }
            let rhs = self.ops.split_off(mark);
            self.ops.push(Op::AndAlso { rhs });
            left = Ty::Int;
        }
        Ok(left)
    }

    /// The expression an `if` or a `while` tests.
    ///
    /// ANY EXPRESSION THAT LEAVES A NUMBER, which is Python's rule and is
    /// wider than what this read before G-22: `A == B` and nothing else. A
    /// condition is now the whole ladder, so `3 < 4 and (3 & 1) == 1` is one
    /// expression rather than three refusals.
    fn condition(&mut self) -> Result<(), String> {
        let ty = self.expr()?;
        if ty != Ty::Int {
            return Err(format!(
                "a condition leaves a {} and the test wants a number. None of \
the machines underneath branches on text",
                name_of(ty)
            ));
        }
        Ok(())
    }

    /// Step over line ends.
    ///
    /// A PARSER THAT COUNTED THEM WOULD BE RE-DERIVING THE LEXER'S WORK. What
    /// a newline means here is "the statement is over", and the lexer already
    /// emits exactly one per logical line - so every place a statement could
    /// begin steps over them and no place has to know how many there were.
    fn line_ends(&mut self) {
        while matches!(self.peek(), Some(Token::Newline)) {
            self.at += 1;
        }
    }

    /// The body of a branch: one simple statement on the same line, or an
    /// indented block.
    ///
    /// ONE SIMPLE STATEMENT ON THE SAME LINE IS PYTHON'S OWN LIMIT. `if a: if
    /// b: x` does not compile in Python either - a compound statement needs a
    /// block - so a branch inside a branch is indented, and this is where the
    /// two forms part.
    fn body(&mut self) -> Result<Vec<crate::lowering::Op>, String> {
        let mark = self.ops.len();
        if matches!(self.peek(), Some(Token::Newline)) {
            self.line_ends();
            match self.peek() {
                Some(Token::Indent) => self.at += 1,
                other => {
                    return Err(format!(
                        "a branch with nothing after its colon wants an \
indented block, and found {}",
                        crate::tokens::describe(other)
                    ))
                }
            }
            loop {
                self.line_ends();
                if matches!(self.peek(), Some(Token::Dedent)) {
                    self.at += 1;
                    break;
                }
                if self.peek().is_none() {
                    return Err("the program ends inside an indented block".into());
                }
                self.statement()?;
            }
        } else {
            self.statement()?;
        }
        Ok(self.ops.split_off(mark))
    }

    /// `if COND: STATEMENT`, with `elif` and `else` after it.
    ///
    /// THE BODY IS ONE STATEMENT ON THE SAME LINE, which is real Python and
    /// the most this subset can read: the shared lexer emits no INDENT, so an
    /// indented block is not available to read. See the module header.
    ///
    /// `elif` IS AN `if` INSIDE THE `else`, which is what Python's own
    /// compiler makes of it too - the keyword is one word rather than two,
    /// and that is the only difference from the chain the other six write.
    fn if_statement(&mut self, keyword: &str) -> Result<(), String> {
        use crate::lowering::Op;
        self.word(keyword)?;
        self.condition()?;
        self.punct(':')?;
        let then = self.body()?;
        // THE LINE ENDS BEFORE `elif` HAVE TO BE STEPPED OVER, and the
        // dedent after a block has already been taken by `body`. So both
        // forms of body leave the reader looking at the same thing.
        self.line_ends();
        let otherwise = if matches!(self.peek(), Some(Token::Word(w)) if w == "elif") {
            let mark = self.ops.len();
            self.if_statement("elif")?;
            self.ops.split_off(mark)
        } else if matches!(self.peek(), Some(Token::Word(w)) if w == "else") {
            self.at += 1;
            self.punct(':')?;
            self.body()?
        } else {
            Vec::new()
        };
        self.ops.push(Op::If { then, otherwise });
        Ok(())
    }

    /// `while COND:` and its body, indented or on the same line.
    ///
    /// THE BODY READER IS THE BRANCH'S, UNCHANGED, which is the one thing
    /// worth saying about a loop in this language: a loop's body is a SUITE,
    /// the same thing an `if` arm is, and Python's indentation rules do not
    /// change between them. So this reads `while n == 0: n = 3 + 4` and the
    /// indented form without a second way of counting columns.
    ///
    /// THE CONDITION IS TAKEN BACK OUT BEFORE THE BODY IS READ, and the order
    /// matters: `body` marks the operation list where it starts, so the
    /// condition has to be out of the way first or the body would come back
    /// with the comparison in front of it - and the comparison would then be
    /// computed once per round AND once before the loop.
    ///
    /// NO `else` ON THE LOOP. Python has one and it means "the loop ended
    /// without `break`"; with no `break` in this subset it would be dead
    /// syntax, and it is refused by name rather than read as an arm.
    fn while_statement(&mut self) -> Result<(), String> {
        use crate::lowering::Op;
        self.word("while")?;
        let mark = self.ops.len();
        self.condition()?;
        let cond = self.ops.split_off(mark);
        self.punct(':')?;
        let body = self.body()?;
        self.ops.push(Op::While { cond, body });
        Ok(())
    }

    /// One statement: an assignment, an `if`, a `while`, or a `print`.
    fn statement(&mut self) -> Result<(), String> {
        use crate::lowering::Op;
        if matches!(self.peek(), Some(Token::Word(w)) if w == "if") {
            return self.if_statement("if");
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "while") {
            return self.while_statement();
        }
        // AN ASSIGNMENT OR A PRINT, decided by what follows the name. Two
        // tokens of lookahead and no more: `a = ...` is an assignment and
        // `print(...)` is a call, and nothing else is a statement here.
        let assigning = match (self.peek().cloned(), self.t.get(self.at + 1)) {
            (Some(Token::Word(w)), Some(Token::Punct('='))) if w != "print" => Some(w),
            _ => None,
        };
        if let Some(name) = assigning {
            self.at += 2;
            let ty = self.expr()?;
            // THE TYPE IS RECORDED AFTER THE EXPRESSION, not before, so that
            // `a = a + 1` reads the OLD `a` - which is what Python does, and
            // recording it first would let the right-hand side see a name
            // being defined by the statement defining it.
            self.vars.insert(name.clone(), ty);
            self.ops.push(Op::Store(name));
            return Ok(());
        }
        self.word("print")?;
        self.punct('(')?;
        let t = self.expr()?;
        if matches!(self.peek(), Some(Token::Punct(','))) {
            return Err("`print` is given more than one argument. Python's \
separates several with a space, as Swift's does, and this subset takes one"
                .into());
        }
        self.punct(')')?;
        // `print` CONVERTS WHAT IT IS GIVEN - Python's calls str() on it. It
        // is `+` that refuses to, and that is not the same rule.
        if t == Ty::Int {
            self.ops.push(Op::IntToStr);
        }
        self.ops.push(Op::PrintLine);
        Ok(())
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
    loop {
        r.line_ends();
        if r.at >= tokens.len() {
            break;
        }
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

    /// THE EVERYDAY OPERATORS, IN PYTHON'S OWN PRECEDENCE ORDER. The program
    /// is the one `tools/gaps.sh` gives the G-22 row, and the point of
    /// asserting the operations rather than the output is that the output is
    /// 7 either way round: `3 | 4` and `3 ^ 4` are both 7, so the suite runs
    /// it on the real interpreter and this looks at what was emitted.
    #[test]
    fn the_everyday_operators_read_in_pythons_precedence_order() {
        let p = compile(r#"n = 0
if 3 < 4 and (3 & 1) == 1:
    n = (3 | 4) + ((1 << 3) - 8)
print("librarian " + str(n))
"#)
            .expect("the operators row's own program");
        for want in ["LtInt", "AndInt", "OrInt", "ShlInt", "AndAlso"] {
            assert!(
                p.every().iter().any(|o| format!("{o:?}").starts_with(want)),
                "no {want} in {:?}",
                p.ops
            );
        }
        p.depth().expect("the short-circuit and the branch both balance");

        // PRECEDENCE, MEASURED RATHER THAN ASSUMED. `3 | 4 + 1` is `3 | 5` in
        // Python, which is 7; a front end that put `|` beside `+` would read
        // `(3 | 4) + 1` and get 8. The operation ORDER is what says which:
        // the addition has to come before the or.
        let p = compile("print(3 | 4 + 1)\n").expect("one expression");
        let order: Vec<String> = p.ops.iter().map(|o| format!("{o:?}")).collect();
        let add = order.iter().position(|o| o == "AddInt").expect("an addition");
        let or = order.iter().position(|o| o == "OrInt").expect("an or");
        assert!(add < or, "`|` bound tighter than `+`: {order:?}");

        // A CHAIN IS REFUSED BY NAME, because Python's own reading of it is
        // not left to right and the wrong reading prints a plausible answer.
        let e = compile("print(1 < 2 < 3)\n").expect_err("Python chains these");
        assert!(e.contains("CHAINS"), "{e}");

        // AND `!=` IS THE EQUALITY WITH A TEST AGAINST ZERO, not a fifth
        // operation in the form.
        let p = compile("print(str(3 != 4))\n").expect("an inequality");
        let order: Vec<String> = p.ops.iter().map(|o| format!("{o:?}")).collect();
        assert_eq!(
            order.iter().filter(|o| *o == "EqInt").count(),
            2,
            "an inequality is an equality and a zero test: {order:?}"
        );
    }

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

    /// BOTH OF PYTHON'S BLOCK FORMS, AND THE INDENTED ONE IS NEW.
    ///
    /// This test has said two different things already, and each time because
    /// the limit it asserted went away. First it asserted that `:` was not
    /// even a character this front end read. Then that an indented body was
    /// read as the next statement of the enclosing program, which was the
    /// honest state when the lexer emitted no INDENT. It emits them now, so
    /// what is left to assert is that both forms are read and that a stray
    /// indent is refused rather than absorbed.
    #[test]
    fn a_branch_takes_its_body_on_one_line_or_in_an_indented_block() {
        let same_line = compile(
            "op = input()\nif op == \"+\": print(\"plus\")\nelse: print(\"other\")\n",
        )
        .expect("a same-line body is real Python");
        assert!(
            same_line.ops.iter().any(|o| matches!(o, Op::If { .. })),
            "{:?}",
            same_line.ops
        );
        same_line.depth().expect("and it balances");

        // AN INDENTED BLOCK, AND A BRANCH INSIDE IT - which is the shape the
        // divisor check needs and which `if a: if b: x` cannot express,
        // because that is a syntax error in Python too.
        let block = compile(
            "b = int(input())\nop = input()\nif op == \"/\":\n    if b == 0: \
print(\"no\")\n    else: print(str(b))\nelse: print(\"other\")\n",
        )
        .expect("an indented block with a branch in it");
        let nested_in_then = block.ops.iter().any(|o| match o {
            Op::If { then, .. } => then.iter().any(|o| matches!(o, Op::If { .. })),
            _ => false,
        });
        assert!(nested_in_then, "the inner branch is not inside: {:?}", block.ops);
        block.depth().expect("every arm leaves the stack as it found it");

        // A STRAY INDENT IS REFUSED BY NAME. An indented line after a
        // complete statement is an error in Python, and absorbing it would
        // run it in a block it does not belong to.
        let e = compile("print(\"x\")\n    print(\"y\")\n")
            .expect_err("that indent belongs to nothing");
        assert!(e.contains("indented block"), "{e}");

        // `elif` is an `if` inside the `else`, which is what Python's own
        // compiler makes of it.
        let chain = compile(
            "op = input()\nif op == \"+\": print(\"a\")\nelif op == \"-\": print(\"b\")\nelse: print(\"c\")\n",
        )
        .expect("a chain");
        let nested = chain.ops.iter().any(|o| match o {
            Op::If { otherwise, .. } => {
                otherwise.iter().any(|o| matches!(o, Op::If { .. }))
            }
            _ => false,
        });
        assert!(nested, "`elif` did not nest: {:?}", chain.ops);
    }

    /// `b == 0` ON TWO NUMBERS IS THE OTHER COMPARISON, and Python spells it
    /// the same as the one on text - which is why the form carries two
    /// operations and the front end picks from the operand types.
    #[test]
    fn numbers_compare_as_well_as_text() {
        let p = compile("b = int(input())\nif b == 0: print(\"zero\")\n")
            .expect("numbers compare");
        assert!(p.ops.iter().any(|o| matches!(o, Op::EqInt)), "{:?}", p.ops);
        assert!(!p.ops.iter().any(|o| matches!(o, Op::EqStr)), "{:?}", p.ops);

        let e = compile("b = int(input())\nif b == \"0\": print(\"zero\")\n")
            .expect_err("a number against a string");
        assert!(e.contains("never pass"), "{e}");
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
