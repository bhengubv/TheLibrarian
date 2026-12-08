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
/// EVERY CHARACTER THE LANGUAGE HAS, added 2026-12-06, and the reason the set
/// grew from the handful above. The gap register's rows G-01 to G-07 ask that
/// each front end READ A REAL FILE out of somebody else's tree, and a real
/// file uses the whole punctuation of its language on its first few lines: a
/// generic's angle brackets, a ternary's `?`, a bitwise `^`, a `;` nobody
/// needed in a four-line test. Each of those stopped a file dead at the
/// lexer, which is the least informative place to stop.
///
/// THIS IS NOT THE GENEROSITY THE MODULE HEADER WARNS ABOUT. Every character
/// here is this language's own - the set is still per-language, and a `#` is
/// still Rust's and not Java's. What a PARSER does with a character it has no
/// production for is refuse it by name, which is a message naming the
/// construct instead of a message naming a byte.
pub const PUNCT: &str = "{}()[]+-*/%&|^<>=!:;,.@~";

/// `>` IS HERE FOR `->` AND NOT FOR GREATER-THAN, which is the whole reason
/// it needs saying. The arrow is a `def`'s result annotation, so the
/// character has to lex; `a > b` would then lex too, and the stack form has
/// no way to compute it - there is no swap, so the operands cannot be put the
/// other way round for the `<` that does exist. [`Reader::comparison`]
/// therefore refuses a lone `>` by name. BEFORE THIS IT WAS THE LEXER THAT
/// REFUSED IT, and the message is now worse by one step and better by saying
/// what to write instead.
const GREATER: char = '>';

/// Turn Python source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    // `#` COMMENTS AND `//` AS AN OPERATOR, which is one decision and not
        // two: the shared lexer reads `//` as a line comment for every other
        // language here, and in Python it is floor division.
    crate::tokens::lex_dialect(src, &dialect()).map(|(t, _)| t)
}

/// THE ESCAPES PYTHON HAS, and no others.
///
/// The largest set of the seven after ArkTS's: `\a`, `\b`, `\f`, `\v` and
/// `\U` are all Python's, where Rust has none of them. `\uXXXX` is four bare
/// digits here and not braced, which is Java's form and not Rust's.
///
/// AND A BACKSLASH BEFORE A LINE BREAK IS A CONTINUATION INSIDE A STRING
/// too, which is a second thing from the one the module already read: the
/// lexer handled a continuation BETWEEN statements, and this is one inside a
/// literal, where the line break contributes no character at all.
///
/// `\N{{GREEK SMALL LETTER ALPHA}}` IS NOT HERE. It names a character out of
/// the Unicode database, which this has no copy of, and inventing a
/// character for a name would put a different string in the program than the
/// one on the page - the fault the module header names.
pub const ESCAPES: &str = "abfnrtv\\\"'0xuU\n";

/// Python's dialect: `#` comments, indented blocks, and `'` for a string.
fn dialect() -> crate::tokens::Dialect<'static> {
    crate::tokens::Dialect {
        punct: PUNCT,
        escapes: ESCAPES,
        // `'a'` IS A STRING HERE AND A CHARACTER IN FOUR OF THE OTHERS. Python
        // has no character type at all - `'a'` and `"a"` are the same object -
        // and `stubgen.py` writes single quotes throughout.
        quotes: crate::tokens::Quotes::Str,
        comments: crate::tokens::Comments::Hash,
        layout: crate::tokens::Layout::Indentation,
    }
}

/// What an expression evaluates to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
    /// A `float`, which in Python is a double and nothing else.
    Float,
}

struct Reader<'a> {
    t: &'a [Token],
    at: usize,
    ops: Vec<crate::lowering::Op>,
    /// What each name holds, and the reason this is a map rather than a set:
    /// `print(a)` has to know whether `a` needs `str()` round it, and Python
    /// decides that from the value rather than from a declaration.
    vars: std::collections::BTreeMap<String, Ty>,
    /// EVERY FUNCTION OF THE FILE, COLLECTED BEFORE ANY BODY IS READ.
    ///
    /// A pre-pass and not a running map, because Python does not constrain
    /// the order: a `def` below `print(seven(3))` is found at run time, since
    /// the name is only looked up when the call happens. Reading top to
    /// bottom would refuse a file Python runs.
    ///
    /// THE RESULT TYPE IS OPTIONAL BECAUSE PYTHON'S `->` IS. A `def seven():`
    /// is a whole function there, and what it gives back is whatever its
    /// `return` computes - so the type is not in the header to be collected.
    /// An unannotated one is entered here with `None` and filled in when its
    /// body is read, which is why a call ABOVE such a `def` is refused by
    /// name: the reader would have to know the type before it reads it.
    funcs: std::collections::BTreeMap<String, (Vec<(String, Ty)>, Option<Ty>)>,
    /// WHICH NAMES HOLD AN ARRAY, AND HOW LONG EACH ONE IS.
    ///
    /// THE LENGTH IS HERE AND NOT IN THE FORM, which is where the two shapes
    /// part: the register form carries it so a constant index is provable,
    /// and the stack form does not, because the three machines underneath it
    /// raise at run time. A front end that reads a literal knows the length
    /// exactly, so the refusal happens here for all seven languages and the
    /// program is the same on every machine.
    arrays: std::collections::BTreeMap<String, usize>,
}

/// The type a word names, when it names one.
///
/// THE THREE THIS SUBSET HAS AND NOT PYTHON'S OWN SET, which has no fixed
/// one at all: an annotation there is any expression and nothing checks it.
/// `bool` is absent because the form has no boolean - a comparison leaves 1
/// or 0 - and a `-> bool` that quietly became a number would be a lie in the
/// one place a reader goes looking for the truth.
fn type_named(w: &str) -> Option<Ty> {
    match w {
        "int" => Some(Ty::Int),
        "float" => Some(Ty::Float),
        "str" => Some(Ty::Str),
        _ => None,
    }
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
            Some(Token::Float(v)) => {
                self.at += 1;
                self.ops.push(Op::Float(v));
                Ok(Ty::Float)
            }
            Some(Token::Str(s)) => {
                self.at += 1;
                self.ops.push(Op::Str(s));
                Ok(Ty::Str)
            }
            // `float(...)`, THE THIRD OF PYTHON'S THREE CONVERSIONS and the
            // only one that was not here: a builtin like `int` and `str`,
            // rather than a cast, because Python has no cast syntax at all.
            Some(Token::Word(w)) if w == "float" => {
                self.at += 1;
                self.punct('(')?;
                let inner = self.expr()?;
                self.punct(')')?;
                match inner {
                    Ty::Float => {}
                    Ty::Int => self.ops.push(Op::IntToFloat),
                    Ty::Str => {
                        return Err("`float(` round a string PARSES it, which is a different \
operation from a conversion between numbers and one this subset does not have"
                            .into())
                    }
                }
                Ok(Ty::Float)
            }
            // `int(input())`, WHICH IS HOW A PYTHON PROGRAMMER READS A
            // NUMBER. Two builtins, not a statement of its own: `input()`
            // gives a line and `int()` makes it a number, and refusing either
            // half would mean inventing a spelling this language does not
            // have.
            Some(Token::Word(w)) if w == "int" => {
                self.at += 1;
                self.punct('(')?;
                // `int(input())` IS ONE SHAPE AND `int(EXPR)` IS ANOTHER, and
                // the reading one is checked first because it emits a READ
                // rather than a conversion: `input()` is not an expression
                // this front end has a value for, so a general expression
                // here would refuse it.
                if matches!(self.peek(), Some(Token::Word(i)) if i == "input")
                    && matches!(self.t.get(self.at + 1), Some(Token::Punct('(')))
                {
                    self.at += 1;
                    self.punct('(')?;
                    self.punct(')')?;
                    self.punct(')')?;
                    self.ops.push(Op::ReadInt);
                    return Ok(Ty::Int);
                }
                // `int(3.5)` TRUNCATES TOWARD ZERO, which is Python's own
                // rule - `int(-3.9)` is -3 and not -4, so this is not
                // rounding and not flooring either.
                let inner = self.expr()?;
                self.punct(')')?;
                match inner {
                    Ty::Int => {}
                    Ty::Float => self.ops.push(Op::FloatToInt),
                    Ty::Str => {
                        return Err("`int(` round a string PARSES it, which needs the rest of \
Python's numeric tower and is not a conversion between numbers".into())
                    }
                }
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
            // A CALL TO A FUNCTION OF THIS FILE.
            //
            // BEFORE THE VARIABLE ARM, so that a name which is both is read
            // as the call - and `self.funcs` cannot hold a name `self.vars`
            // does, because `compile` refuses a `def` whose name a statement
            // has already stored into.
            Some(Token::Word(w)) if self.funcs.contains_key(&w) => {
                self.at += 1;
                let (params, ret) = self.funcs[&w].clone();
                let ret = ret.ok_or_else(|| {
                    format!(
                        "`{w}` is called above its own `def`, and that `def` \
has no `-> int`, `-> float` or `-> str`. Python looks the name up when the \
call runs, so the order does not matter there; here the type has to come \
either from the annotation or from a body already read"
                    )
                })?;
                self.punct('(')?;
                for (i, (p, want)) in params.iter().enumerate() {
                    if i > 0 {
                        self.punct(',').map_err(|e| {
                            format!("`{w}` takes {} arguments - and {e}", params.len())
                        })?;
                    }
                    let got = self.expr()?;
                    if got != *want {
                        return Err(format!(
                            "`{w}` wants a {} for `{p}` and is given a {}",
                            name_of(*want),
                            name_of(got)
                        ));
                    }
                }
                if matches!(self.peek(), Some(Token::Punct(','))) {
                    return Err(format!(
                        "`{w}` is given more than the {} arguments it declares",
                        params.len()
                    ));
                }
                self.punct(')')?;
                self.ops.push(Op::CallHere {
                    name: w,
                    args: params.len(),
                });
                Ok(ret)
            }
            // `xs[0]`, WHERE `xs` IS A NAME AN ARRAY WAS STORED IN.
            //
            // BEFORE THE ORDINARY NAME ARM, because an array's name is also
            // in `vars` - it has to be, since the form types it as a local -
            // and reading it as a plain load would push the array where a
            // number is wanted.
            Some(Token::Word(w))
                if self.arrays.contains_key(&w)
                    && matches!(self.t.get(self.at + 1), Some(Token::Punct('['))) =>
            {
                self.at += 2;
                let at = self.index(&w)?;
                self.punct(']')?;
                self.ops.push(Op::IndexOf { name: w, at });
                Ok(Ty::Int)
            }
            // AN ARRAY WITH NOTHING AFTER IT. Python would print the list;
            // this form has an array of numbers and no operation over a whole
            // one, so it is refused in Python's terms rather than left to the
            // form to notice.
            Some(Token::Word(w)) if self.arrays.contains_key(&w) => Err(format!(
                "`{w}` is a list and this subset has nothing that takes a whole one - no \
`len`, no slice, no printing it. Index it: `{w}[0]`"
            )),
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
                match inner {
                    Ty::Int => self.ops.push(Op::IntToStr),
                    // `str(7.0)` IS `7.0` IN PYTHON, which is the same text
                    // Java gives and not the `7` the Ark machine gives. The
                    // operation promises this machine's spelling, and all
                    // three are right about their own language.
                    Ty::Float => self.ops.push(Op::FloatToStr),
                    Ty::Str => {}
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

    /// `*`, `/`, `//` and `%`, which bind tighter than `+` and `-`.
    ///
    /// `//` IS ONE OPERATOR SPELLED WITH TWO CHARACTERS and the lexer hands
    /// them over separately, because in Python `//` is not a comment.
    ///
    /// AND `/` IS NOT `//`, WHICH IS THE WHOLE REASON BOTH ARE HERE. True
    /// division gives a FLOAT whatever it is given - `7 / 5` is 1.4 and
    /// `4 / 2` is 2.0 - so it converts both operands and divides as doubles,
    /// where `//` floors and stays an integer. A front end that read one as
    /// the other would print 1 where Python prints 1.4, which is a different
    /// program wearing the same source.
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
            // WHERE THE RIGHT OPERAND'S OPERATIONS BEGIN, because a
            // conversion belonging to the LEFT one has to be inserted before
            // them and the right operand may be any number of operations.
            let mark = self.ops.len();
            // `/` AGAINST `//`, AND THE LEXER HANDS THEM OVER AS TWO
            // CHARACTERS because `//` is not a comment in Python.
            let floor = which == '/' && matches!(self.peek(), Some(Token::Punct('/')));
            if floor {
                self.at += 1;
            }
            let true_divide = which == '/' && !floor;
            let right = self.primary()?;
            // TRUE DIVISION GIVES A FLOAT WHATEVER IT IS GIVEN, which is the
            // one place Python's arithmetic does not follow its operands:
            // `7 / 5` is 1.4 and `4 / 2` is 2.0 rather than 2. So both
            // operands are converted and the division is the double one.
            //
            // THIS ROW USED TO BE REFUSED BY NAME HERE, on the honest grounds
            // that the lowered form had no float to put the answer in -
            // "truncating `/` quietly would print 1 where Python prints 1.4".
            // G-19 is what removed the cause, and leaving the refusal in
            // place afterwards would have been a limit with nothing behind it.
            if true_divide {
                if left == Ty::Str || right == Ty::Str {
                    return Err(format!(
                        "`/` is given a {} and a {}, which is a TypeError in Python",
                        name_of(left),
                        name_of(right)
                    ));
                }
                if left == Ty::Int {
                    self.ops.insert(mark, Op::IntToFloat);
                }
                if right == Ty::Int {
                    self.ops.push(Op::IntToFloat);
                }
                self.ops.push(Op::DivFloat);
                left = Ty::Float;
                continue;
            }
            // AND THE OTHER THREE FOLLOW THEIR OPERANDS. A float on either
            // side makes the whole operation a float one, which is Python's
            // rule and the reason `3 * 2.5` is 7.5 there.
            if left == Ty::Float || right == Ty::Float {
                if left == Ty::Str || right == Ty::Str {
                    return Err(format!(
                        "`{which}` is given a {} and a {}. Python has no such operator \
between them",
                        name_of(left),
                        name_of(right)
                    ));
                }
                if left == Ty::Int {
                    self.ops.insert(mark, Op::IntToFloat);
                }
                if right == Ty::Int {
                    self.ops.push(Op::IntToFloat);
                }
                self.ops.push(match which {
                    '*' => Op::MulFloat,
                    // `%` ON FLOATS IS `fmod` AND NOT A DOUBLE OPERATION THE
                    // FORM HAS, so it is refused by name rather than lowered
                    // into the integer remainder, which would truncate both
                    // operands and answer a different question.
                    '%' => {
                        return Err("`%` on a float is `fmod`, which is a library call rather \
than an instruction, and this form has no call to it".into())
                    }
                    _ => Op::DivFloat,
                });
                left = Ty::Float;
                continue;
            }
            if left != Ty::Int || right != Ty::Int {
                return Err(format!(
                    "`{which}` is given a {} and a {}. Python has no such operator between them",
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
            let mark = self.ops.len();
            let right = self.term()?;
            // A FLOAT ON EITHER SIDE MAKES BOTH OF THESE FLOAT OPERATIONS,
            // which is Python's rule for `+` and `-` alike. The operand
            // UNDERNEATH converts where it was produced and the one on TOP
            // converts where it lies.
            if (left == Ty::Float || right == Ty::Float)
                && left != Ty::Str
                && right != Ty::Str
            {
                if left == Ty::Int {
                    self.ops.insert(mark, Op::IntToFloat);
                }
                if right == Ty::Int {
                    self.ops.push(Op::IntToFloat);
                }
                self.ops.push(if plus { Op::AddFloat } else { Op::SubFloat });
                left = Ty::Float;
                continue;
            }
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
                // A FLOAT CANNOT REACH HERE: the branch at the top of this
                // loop takes every pair with a float in it and no string, and
                // the `left != right` refusal above takes a float beside a
                // string. Said rather than given a working arm, which would
                // be a second copy of the addition and would quietly become
                // the live one if that branch's condition ever narrowed.
                Ty::Float => {
                    unreachable!("the float branch above takes every pair with a float in it")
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
            // AND A LONE `>`, WHICH LEXES AND DOES NOT COMPILE. See the note
            // on `GREATER`: the character is read so that `->` can be, and
            // the operator it would otherwise spell needs the operands the
            // other way round from the one `<` instruction there is.
            Some(Token::Punct(GREATER)) => {
                return Err("`>` is not an operator this subset computes. The form underneath \
has `<` and no way to swap what is on the stack, so `a > b` is written `b < a` - the \
character is read at all because a `def`'s `->` needs it"
                    .into())
            }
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

    /// `try:` and its suite, then `except [CLASS]:` and its suite.
    ///
    /// THE CLASS IS OPTIONAL HERE AND REQUIRED IN THE OTHER THREE, which is
    /// why this is the front end where both of the form's kinds come from one
    /// language: a bare `except:` IS the catch-all, and
    /// `except ZeroDivisionError:` is the arithmetic fault. Python's own
    /// compiler writes exactly those two shapes - a handler with
    /// `CHECK_EXC_MATCH` in it and a handler without - which is what
    /// `crate::pycode` emits.
    ///
    /// `except Exception:` IS ACCEPTED AS THE CATCH-ALL HERE AND REFUSED ON
    /// THE JVM, and the two answers are both right. Python's hierarchy is
    /// `BaseException` with `Exception` under it, and everything an ordinary
    /// program raises - `ZeroDivisionError` included - is an `Exception`;
    /// Java's `Exception` is a SIBLING of `Error`, so the same spelling means
    /// "not quite everything" there. A form carrying the class NAME instead
    /// of a kind would have had one of the two encoders wrong whichever way
    /// it was written.
    ///
    /// NO `as NAME`, NO `else`, NO `finally`, and each of the three is named
    /// rather than read as part of what is here. `as e` binds the exception,
    /// which this form has no kind for; a `try ... else` suite runs when
    /// NOTHING was raised, which is a third list; and a `finally` runs on
    /// both paths, which is a fourth.
    fn try_statement(&mut self) -> Result<(), String> {
        use crate::lowering::{Caught, Op};
        self.word("try")?;
        self.punct(':')?;
        let body = self.body()?;
        self.line_ends();
        if matches!(self.peek(), Some(Token::Word(w)) if w == "finally") {
            return Err("a `finally` suite runs whether the body raised or \
not, so it is a third list of operations and not a handler. The stack form \
carries a body and one handler"
                .into());
        }
        self.word("except")?;
        let caught = if matches!(self.peek(), Some(Token::Punct(':'))) {
            Caught::Any
        } else {
            let class = match self.peek().cloned() {
                Some(Token::Word(n)) => {
                    self.at += 1;
                    n
                }
                other => {
                    return Err(format!(
                        "`except` wants a class or a colon, and found {}",
                        crate::tokens::describe(other.as_ref())
                    ))
                }
            };
            if matches!(self.peek(), Some(Token::Word(w)) if w == "as") {
                return Err("`except ... as e` binds the exception to a name, \
and this form has no kind for one: it carries numbers, strings and doubles, \
and a local holding an exception would be typed as one of those on the JVM - \
where storing a reference into an integer slot is a class the verifier \
refuses to load. The handler can do everything else the form can do"
                    .into());
            }
            match class.as_str() {
                "ZeroDivisionError" => Caught::DivideByZero,
                // `BaseException` AND `Exception` BOTH, because in Python
                // they are both above everything a program here can raise -
                // `ZeroDivisionError` is an `ArithmeticError`, which is an
                // `Exception`, which is a `BaseException`.
                "Exception" | "BaseException" => Caught::Any,
                other => {
                    return Err(format!(
                        "`except {other}:` is not one of the two things this \
form can express. It carries a KIND and not a class name, because the three \
machines underneath share no exception hierarchy - so the kinds are the ones \
all of them have: the error a division by zero raises, which is \
`ZeroDivisionError` here, and everything, which is `Exception`, \
`BaseException` or a bare `except:`"
                    ))
                }
            }
        };
        self.punct(':')?;
        let handler = self.body()?;
        self.line_ends();
        if matches!(self.peek(), Some(Token::Word(w)) if w == "except") {
            return Err("a second `except` clause is a second exception table \
entry, tried after the first. The stack form carries one handler per `try`"
                .into());
        }
        self.ops.push(Op::Try { body, caught, handler });
        Ok(())
    }

    /// `raise Exception(EXPR)`.
    ///
    /// THE CLASS IS NAMED AND NOT INFERRED, and `Exception` is the one this
    /// reads: `raise` with no argument re-raises whatever is being handled,
    /// which is `RERAISE` rather than `RAISE_VARARGS` and only means anything
    /// inside a handler. A front end that read a bare `raise` as this would
    /// be compiling a different instruction.
    fn raise_statement(&mut self) -> Result<(), String> {
        use crate::lowering::Op;
        self.word("raise")?;
        self.word("Exception").map_err(|e| {
            format!(
                "`raise` wants `Exception`, {e}. A bare `raise` re-raises what \
is being handled and is a different instruction - `RERAISE` and not \
`RAISE_VARARGS` - and the three encoders each build their own machine's error \
class out of a message"
            )
        })?;
        self.punct('(')?;
        let t = self.expr()?;
        if t != Ty::Str {
            return Err(format!(
                "`Exception` is given a {} and this calls the constructor \
that takes a string message",
                name_of(t)
            ));
        }
        self.punct(')')?;
        self.ops.push(Op::Throw);
        Ok(())
    }

    /// The constant inside `[...]`, checked against the array's length.
    ///
    /// A LITERAL AND NOT AN EXPRESSION, and the refusal says which machine
    /// asked for that: see [`crate::lowering::RegOp::Index`]. The length is
    /// checked HERE because the stack form does not carry it, and the
    /// alternative - leaving it to the run - is an `IndexError` in Python, a
    /// raise on the JVM and the Ark machine, and a read of the frame in the
    /// register form. Three behaviours for one program is not one program.
    fn index(&mut self, name: &str) -> Result<usize, String> {
        let at = match self.peek().cloned() {
            Some(Token::Int(v)) if v >= 0 => {
                self.at += 1;
                v as usize
            }
            Some(Token::Int(v)) => {
                return Err(format!(
                    "`{name}[{v}]`. Python counts from the END with a negative \
index, which is a second kind of indexing and not this one"
                ))
            }
            other => {
                return Err(format!(
                    "`{name}[` wants a number this compiler can read now, and found {}. \
A computed index needs a bounds check, and one of the four machines \
underneath has nothing to check with and nothing to raise",
                    crate::tokens::describe(other.as_ref())
                ))
            }
        };
        let len = self.arrays[name];
        if at >= len {
            return Err(format!(
                "`{name}[{at}]` and `{name}` holds {len}. Python would raise \
`IndexError` here; this is the same answer, earlier"
            ));
        }
        Ok(at)
    }

    /// `[3, 4]` bound to a name: the array, then its elements.
    ///
    /// A STATEMENT AND NOT AN EXPRESSION, which is the one narrowing the
    /// shared form imposes on all seven front ends: an array there is a
    /// NAMED local, because the Ark machine's store wants the object in a
    /// register and the JVM's wants a reference on the stack. So
    /// `[3, 4][0]` with no name in it is refused by name.
    fn array_literal(&mut self, name: &str) -> Result<usize, String> {
        use crate::lowering::Op;
        self.punct('[')?;
        let mut items: Vec<Vec<Op>> = Vec::new();
        loop {
            if matches!(self.peek(), Some(Token::Punct(']'))) {
                break;
            }
            if !items.is_empty() {
                self.punct(',')?;
                if matches!(self.peek(), Some(Token::Punct(']'))) {
                    // A TRAILING COMMA IS PYTHON'S OWN. `[3, 4,]` is a list
                    // of two there, so it is two here.
                    break;
                }
            }
            let mark = self.ops.len();
            let t = self.expr()?;
            if t != Ty::Int {
                return Err(format!(
                    "`{name}` is given {} in its literal. This form has an \
array of numbers and no other",
                    name_of(t)
                ));
            }
            items.push(self.ops.split_off(mark));
        }
        self.punct(']')?;
        if items.is_empty() {
            return Err(format!(
                "`{name} = []`. An empty list is a list Python grows with \
`append`, and this form has no growing array - so a length of nothing is \
refused where it is written"
            ));
        }
        let len = items.len();
        self.ops.push(Op::NewArray { len });
        self.ops.push(Op::Store(name.to_string()));
        for (at, ops) in items.into_iter().enumerate() {
            self.ops.extend(ops);
            self.ops.push(Op::SetIndexOf {
                name: name.to_string(),
                at,
            });
        }
        Ok(len)
    }

    /// The indented block of a `def`, which must end in `return`.
    ///
    /// PYTHON DOES NOT REQUIRE THE `return` - a function without one gives
    /// `None` - and this subset does, because the form it lowers to has no
    /// `None`: a declared result that was never handed back would leave the
    /// caller reading whatever the stack happened to hold.
    ///
    /// AND THE `return` MUST BE LAST. Python allows an early one inside a
    /// branch; the stack form's `If` carries its arms as lists, so a return
    /// out of the middle of one would have to leave a block that nothing here
    /// can leave. Refused by name rather than compiled into a fall-through.
    fn func_body(
        &mut self,
        ret: Option<Ty>,
    ) -> Result<(Vec<crate::lowering::Op>, Ty), String> {
        use crate::lowering::Op;
        let mark = self.ops.len();
        self.punct(':')?;
        if !matches!(self.peek(), Some(Token::Newline)) {
            return Err("a `def` wants its body in an indented block. Python \
takes `def f(): return 1` on one line; this subset does not, because the one
line and the block would be two readers for one shape"
                .into());
        }
        self.line_ends();
        match self.peek() {
            Some(Token::Indent) => self.at += 1,
            other => {
                return Err(format!(
                    "a `def` wants an indented block, and found {}",
                    crate::tokens::describe(other)
                ))
            }
        }
        let mut returned: Option<Ty> = None;
        loop {
            self.line_ends();
            if matches!(self.peek(), Some(Token::Dedent)) {
                self.at += 1;
                break;
            }
            if self.peek().is_none() {
                break;
            }
            if returned.is_some() {
                return Err("a statement after the `return`, which would never \
run. Python compiles it and this does not, because dead code in a body this \
small is a mistake rather than a style"
                    .into());
            }
            if matches!(self.peek(), Some(Token::Word(w)) if w == "return") {
                self.at += 1;
                let got = self.expr()?;
                if let Some(want) = ret {
                    if got != want {
                        return Err(format!(
                            "this `return` hands back a {} where the `->` says {}",
                            name_of(got),
                            name_of(want)
                        ));
                    }
                }
                self.ops.push(Op::ReturnValue);
                returned = Some(got);
                continue;
            }
            self.statement()?;
        }
        let Some(got) = returned else {
            return Err(
                "a `def` with no `return`. Python would give `None`; the form \
underneath has no such value, so a caller would read whatever the stack \
happened to hold - see this reader's note"
                    .into(),
            );
        };
        Ok((self.ops.split_off(mark), got))
    }

    /// One statement: an assignment, an `if`, a `while`, a `try`, a `raise`
    /// or a `print`.
    fn statement(&mut self) -> Result<(), String> {
        use crate::lowering::Op;
        if matches!(self.peek(), Some(Token::Word(w)) if w == "if") {
            return self.if_statement("if");
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "while") {
            return self.while_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "try") {
            return self.try_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "raise") {
            return self.raise_statement();
        }
        // AN ASSIGNMENT OR A PRINT, decided by what follows the name. Two
        // tokens of lookahead and no more: `a = ...` is an assignment and
        // `print(...)` is a call, and nothing else is a statement here.
        let assigning = match (self.peek().cloned(), self.t.get(self.at + 1)) {
            (Some(Token::Word(w)), Some(Token::Punct('='))) if w != "print" => Some(w),
            _ => None,
        };
        // `xs[1] = EXPR`, WHICH IS A STATEMENT AND NOT AN ASSIGNMENT TO A
        // NAME. Three tokens of lookahead: the name, the `[`, and that the
        // name is one an array was stored in.
        if let (Some(Token::Word(w)), Some(Token::Punct('['))) =
            (self.peek().cloned(), self.t.get(self.at + 1))
        {
            if self.arrays.contains_key(&w) {
                self.at += 2;
                let at = self.index(&w)?;
                self.punct(']')?;
                self.punct('=')?;
                let t = self.expr()?;
                if t != Ty::Int {
                    return Err(format!(
                        "`{w}[{at}]` is given {}. This form has an array of \
numbers and no other",
                        name_of(t)
                    ));
                }
                self.ops.push(Op::SetIndexOf { name: w, at });
                return Ok(());
            }
        }
        if let Some(name) = assigning {
            self.at += 2;
            // `xs = [3, 4]`, THE ONE EXPRESSION THAT IS READ HERE RATHER THAN
            // BY `expr`. See `array_literal`.
            if matches!(self.peek(), Some(Token::Punct('['))) {
                let len = self.array_literal(&name)?;
                // THE NAME GOES IN `arrays` AND NOT IN `vars`, which is
                // deliberate: this reader's `Ty` has three members and none
                // of them is an array, so recording one as a number would let
                // `print(xs)` reach `str()` and the refusal would come from
                // the shared form rather than from the language. The arm in
                // `primary` says it in Python's own terms instead.
                self.vars.remove(&name);
                self.arrays.insert(name, len);
                return Ok(());
            }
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
        Ty::Float => "float",
    }
}

/// Read a Python file: every statement and every function in it, and
/// nothing required of the whole.
///
/// THE OTHER HALF OF WHAT `compile` USED TO BE - see
/// [`crate::lowering::StackReading`] for why the question was split. G-06 is
/// measured here.
pub fn read(src: &str) -> Result<crate::lowering::StackReading, String> {
    use crate::lowering::Op;
    let tokens = lex(src)?;
    let funcs = signatures(&tokens)?;
    let mut r = Reader {
        t: &tokens,
        at: 0,
        ops: Vec::new(),
        vars: std::collections::BTreeMap::new(),
        funcs,
        arrays: std::collections::BTreeMap::new(),
    };

    // ONE STATEMENT PER LINE UNTIL THE TOKENS RUN OUT. This read exactly
    // one `print` and refused anything after it, which is what stopped a
    // five-line calculator from compiling with a front end that had every
    // operator it needed.
    //
    // A `def` IS READ HERE AND NOT IN `statement`, because what it produces
    // is not an operation: it is a second body, with its own locals and its
    // own stack, and a statement reader that returned one would be returning
    // two different things.
    let mut statements = 0usize;
    let mut functions: Vec<crate::lowering::StackFunc> = Vec::new();
    loop {
        r.line_ends();
        if r.at >= tokens.len() {
            break;
        }
        if matches!(r.peek(), Some(Token::Word(w)) if w == "def") {
            r.at += 1;
            let name = match r.peek().cloned() {
                Some(Token::Word(w)) => w,
                other => {
                    return Err(format!(
                        "`def` wants a name, and found {}",
                        crate::tokens::describe(other.as_ref())
                    ))
                }
            };
            r.at += 1;
            let (params, ret) = r.funcs[&name].clone();
            if r.vars.contains_key(&name) {
                return Err(format!(
                    "`{name}` is a `def` and also a name a statement above \
stored into. Python lets the later one win; this refuses both readings rather \
than pick one"
                ));
            }
            // THE HEADER IS SKIPPED RATHER THAN READ AGAIN - `signatures`
            // already read it, and reading it twice is two places to get the
            // same thing wrong.
            r.punct('(')?;
            let mut depth = 1usize;
            while depth > 0 {
                match r.peek() {
                    Some(Token::Punct('(')) => depth += 1,
                    Some(Token::Punct(')')) => depth -= 1,
                    None => return Err(format!("`def {name}` has no closing `)`")),
                    _ => {}
                }
                r.at += 1;
            }
            // THE ARROW IS OPTIONAL, so this steps over one when it is
            // there and over nothing when it is not.
            if matches!(r.peek(), Some(Token::Punct('-'))) {
                r.at += 1;
                r.punct(GREATER)?;
                r.at += 1;
            }
            // THE PARAMETERS ARE THE BODY'S FIRST LOCALS AND THE MODULE'S
            // NAMES ARE NOT VISIBLE, which is Python's own scoping: a name
            // the module assigned is a global, and this subset has no `global`
            // statement, so a body reads its parameters and what it stores.
            let outer = std::mem::take(&mut r.vars);
            for (p, t) in &params {
                r.vars.insert(p.clone(), *t);
            }
            let (ops, got) = r.func_body(ret)?;
            r.vars = outer;
            // WHAT THE BODY RETURNED IS WRITTEN BACK, which is what lets a
            // call BELOW an unannotated `def` be read: the type was not in
            // the header, and now it is known.
            r.funcs.insert(name.clone(), (params.clone(), Some(got)));
            functions.push(crate::lowering::StackFunc {
                name,
                params: params.iter().map(|(n, t)| (n.clone(), kind_of(*t))).collect(),
                returns: Some(kind_of(got)),
                ops,
            });
            continue;
        }
        r.statement()?;
        statements += 1;
    }
    let mut ops = r.ops;
    ops.push(Op::Return);
    // ALWAYS `Some`, because this language has no separate entry point:
    // the file's top level IS the program. The statement count is what
    // tells an empty one apart, and `compile` is where that is refused.
    Ok(crate::lowering::StackReading {
        name: "python".into(),
        entry: Some((ops, statements)),
        functions,
    })
}

/// Read a Python file AND require a program of it.
///
/// The one requirement below is what tells this from [`read`], and it is
/// the one this function has always made: a gate over what a program
/// printed must not pass on a file that prints nothing.
pub fn compile(src: &str) -> Result<StackProgram, String> {
    let file = read(src)?;
    let (ops, statements) = file
        .entry
        .ok_or("this language's top level is its entry point, so this cannot happen")?;
    if statements == 0 {
        return Err("the program has no statements, so it prints nothing and \
a gate over its output would pass on an empty file"
            .into());
    }
    Ok(StackProgram {
        name: file.name,
        ops,
        functions: file.functions,
    })
}

/// The program the Python row of `tools/emitter.sh` compiles.
/// `str(...)` is not decoration: without it this does not run.
pub const DEMO: &str = "print(\"librarian \" + str(3 + 4))
";

/// Which operand kind a front-end type is.
fn kind_of(t: Ty) -> crate::lowering::Kind {
    match t {
        Ty::Int => crate::lowering::Kind::Int,
        Ty::Float => crate::lowering::Kind::Float,
        Ty::Str => crate::lowering::Kind::Str,
    }
}

/// Every `def` of the file, read before any body is.
///
/// AT THE LEFT MARGIN AND NOWHERE ELSE, counted off the lexer's `Indent` and
/// `Dedent`: a `def` inside a `def` is a closure, which needs a cell and a
/// `MAKE_CELL` this encoder does not write, and a `def` inside an `if` would
/// be a name that exists on one path. Both are refused by the body readers
/// that meet them; this pass simply does not collect them.
fn signatures(
    t: &[Token],
) -> Result<std::collections::BTreeMap<String, (Vec<(String, Ty)>, Option<Ty>)>, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut depth = 0usize;
    let mut at = 0usize;
    while at < t.len() {
        match &t[at] {
            Token::Indent => depth += 1,
            Token::Dedent => depth = depth.saturating_sub(1),
            Token::Word(w) if w == "def" && depth == 0 => {
                let name = match t.get(at + 1) {
                    Some(Token::Word(n)) => n.clone(),
                    other => {
                        return Err(format!(
                            "`def` wants a name, and found {}",
                            crate::tokens::describe(other)
                        ))
                    }
                };
                if name == "main" {
                    return Err("a `def main`, which nothing calls. Python has \
no entry point: the module body IS the program, so the statements at the left \
margin are what runs and a `main` would sit there unread"
                        .into());
                }
                if type_named(&name).is_some() || name == "print" || name == "input" {
                    return Err(format!(
                        "`def {name}` takes the name of a builtin this subset \
reads. The program would still compile and the call would reach the `def`, \
which is Python's own rule and a thing to do on purpose rather than by the \
way"
                    ));
                }
                let mut i = at + 2;
                if !matches!(t.get(i), Some(Token::Punct('('))) {
                    return Err(format!(
                        "`def {name}` wants `(`, and found {}",
                        crate::tokens::describe(t.get(i))
                    ));
                }
                i += 1;
                let mut params: Vec<(String, Ty)> = Vec::new();
                while !matches!(t.get(i), Some(Token::Punct(')'))) {
                    if !params.is_empty() {
                        if !matches!(t.get(i), Some(Token::Punct(','))) {
                            return Err(format!(
                                "`def {name}` wants `,` or `)` after a \
parameter, and found {}",
                                crate::tokens::describe(t.get(i))
                            ));
                        }
                        i += 1;
                    }
                    let p = match t.get(i) {
                        Some(Token::Word(w)) => w.clone(),
                        other => {
                            return Err(format!(
                                "`def {name}` wants a parameter name, and found {}",
                                crate::tokens::describe(other)
                            ))
                        }
                    };
                    i += 1;
                    // THE ANNOTATION IS REQUIRED HERE AND OPTIONAL IN PYTHON,
                    // because nothing else says what the parameter holds: the
                    // form underneath types every operation, and an
                    // unannotated parameter would make the body unreadable
                    // rather than dynamic.
                    if !matches!(t.get(i), Some(Token::Punct(':'))) {
                        return Err(format!(
                            "`{p}` of `def {name}` has no `: int`, `: float` \
or `: str`. Python does not require one; this reader has no other way to know \
what the body may do with it"
                        ));
                    }
                    i += 1;
                    let ty = match t.get(i) {
                        Some(Token::Word(w)) => type_named(w).ok_or_else(|| {
                            format!("`{w}` is not a type this subset reads")
                        })?,
                        other => {
                            return Err(format!(
                                "`{p}` of `def {name}` wants a type, and found {}",
                                crate::tokens::describe(other)
                            ))
                        }
                    };
                    i += 1;
                    if params.iter().any(|(q, _)| *q == p) {
                        return Err(format!("`def {name}` declares `{p}` twice"));
                    }
                    params.push((p, ty));
                }
                i += 1;
                // `-> TYPE` IS OPTIONAL, AS IT IS IN PYTHON. With it the
                // result type is known here, which is what lets a call sit
                // ABOVE the `def` - and that is the ordinary Python file,
                // since nothing there requires a definition first. Without
                // it the type comes from the body, so `None` goes in and
                // `compile` fills it in once the body has been read.
                let ret = if matches!(t.get(i), Some(Token::Punct('-')))
                    && matches!(t.get(i + 1), Some(Token::Punct(GREATER)))
                {
                    i += 2;
                    match t.get(i) {
                        Some(Token::Word(w)) => Some(type_named(w).ok_or_else(|| {
                            format!("`{w}` is not a type this subset reads")
                        })?),
                        other => {
                            return Err(format!(
                                "`def {name}` wants a result type after `->`, and found {}",
                                crate::tokens::describe(other)
                            ))
                        }
                    }
                } else {
                    // BACK ONE, so the `at = i` below does not step over the
                    // `:` this `def` still has to have.
                    i -= 1;
                    None
                };
                if out.insert(name.clone(), (params, ret)).is_some() {
                    return Err(format!(
                        "`def {name}` twice. Python lets the second one win; \
one of the two is certainly not the one that was meant"
                    ));
                }
                at = i;
            }
            _ => {}
        }
        at += 1;
    }
    Ok(out)
}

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

    /// BOTH OF THE FORM'S KINDS COME FROM THIS ONE LANGUAGE, which is what
    /// makes it the front end worth reading on the subject: a bare `except:`
    /// IS the catch-all and `except ZeroDivisionError:` is the arithmetic
    /// fault. And `except Exception:` is ACCEPTED here where the JVM front
    /// end refuses it - Python's `Exception` is above everything an ordinary
    /// program raises, and Java's is a sibling of `Error`. A form carrying
    /// the class NAME rather than a kind would have had one of the two wrong
    /// whichever way it was written.
    #[test]
    fn the_two_kinds_are_the_bare_except_and_the_division_error() {
        use crate::lowering::{Caught, Op};
        let typed = compile(
            "try:\n    n = 7 // 0\nexcept ZeroDivisionError:\n    n = 3 + 4\n\
print(\"librarian \" + str(n))\n",
        )
        .expect("the typed clause compiles");
        assert!(
            typed
                .ops
                .iter()
                .any(|o| matches!(o, Op::Try { caught: Caught::DivideByZero, .. })),
            "no try for the arithmetic kind: {:?}",
            typed.ops
        );
        for src in [
            "try:\n    raise Exception(\"x\")\nexcept:\n    n = 7\nprint(str(n))\n",
            "try:\n    raise Exception(\"x\")\nexcept Exception:\n    n = 7\nprint(str(n))\n",
            "try:\n    raise Exception(\"x\")\nexcept BaseException:\n    n = 7\nprint(str(n))\n",
        ] {
            let p = compile(src).expect("a catch-all compiles");
            assert!(
                p.ops
                    .iter()
                    .any(|o| matches!(o, Op::Try { caught: Caught::Any, .. })),
                "{src:?} is not read as the catch-all"
            );
            assert!(
                p.every().iter().any(|o| matches!(o, Op::Throw)),
                "{src:?} raises nothing"
            );
        }
        for (src, want) in [
            (
                "try:\n    n = 1\nexcept ZeroDivisionError as e:\n    n = 7\nprint(str(n))\n",
                "no kind for one",
            ),
            (
                "try:\n    n = 1\nexcept ValueError:\n    n = 7\nprint(str(n))\n",
                "not one of the two things",
            ),
            (
                "try:\n    n = 1\nfinally:\n    n = 7\nprint(str(n))\n",
                "third list",
            ),
        ] {
            let why = compile(src).err().unwrap_or_default();
            assert!(
                why.contains(want),
                "the refusal does not say {want:?}: {why:?}"
            );
        }
    }

}
