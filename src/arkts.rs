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
///
/// `:` IS THE TYPE ANNOTATION, and it is the character G-07 of the gap
/// register named. It matters more in this language than in Kotlin next door:
/// ArkTS removed TypeScript's dynamic typing and requires annotations where
/// TypeScript would infer, so `let n: number = 0` is not a style a program
/// may choose - it is how an ArkTS declaration is written.
/// `[` AND `]` ARRIVED WITH THE ARRAY - the literal `[3, 4]` and the index
/// `xs[0]`, the same two characters in both places. G-11 of the register
/// stopped on the opening one.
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
pub const PUNCT: &str = "{}()[]+-*/%&|^<>=!:;,.@?~";

/// THE ESCAPES ArkTS HAS, and no others.
///
/// ECMAScript's set, which ArkTS inherits whole, and the largest of the
/// seven. A backslash before a line break is a continuation here as it is in
/// Rust and Python.
///
/// `'` OPENS AN ORDINARY STRING, interchangeably with ``"`` - the answer
/// Python gives too and none of the other five do. `.d.ets` declaration files
/// are written with single quotes throughout, which is the character G-07 of
/// the register stopped on.
pub const ESCAPES: &str = "0bfnrtv'\"\\xu\n";

/// Turn ArkTS source into tokens.
pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    crate::tokens::lex_dialect(
        src,
        &crate::tokens::Dialect {
            punct: PUNCT,
            escapes: ESCAPES,
            quotes: crate::tokens::Quotes::Str,
            comments: crate::tokens::Comments::Slashes,
            layout: crate::tokens::Layout::Braces,
        },
    )
    .map(|(t, _)| t)
}

/// What an expression evaluates to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Str,
    /// A number WRITTEN WITH A FRACTIONAL PART.
    ///
    /// ARKTS HAS ONE NUMBER TYPE AND THIS IS NOT A SECOND ONE. A `number` is
    /// a double there, so `3` and `3.5` are the same type to the language -
    /// what this kind records is which LITERAL was on the page, because the
    /// lowered form has two and the Ark encoder needs to know which
    /// instruction to write: `ldai` carries four bytes and `fldai` eight.
    ///
    /// SO WHY NOT MAKE EVERY ArkTS NUMBER A DOUBLE, which is what the
    /// language says they are? Because this subset's integer division
    /// already divides the way TypeScript does and every program here that
    /// writes `3` means the integer: changing all of them would rewrite the
    /// instruction stream of nine working rows to make one row's program read
    /// correctly. The literal on the page is what differs, so the literal is
    /// what this follows.
    Float,
}

/// What a type is called in a message.
fn name_of(t: Ty) -> &'static str {
    match t {
        Ty::Float => "number with a fractional part",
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
    /// EVERY FUNCTION OF THE FILE, COLLECTED BEFORE ANY BODY IS READ.
    ///
    /// A pre-pass, because a `function` in ArkTS is HOISTED: a call above the
    /// declaration is the ordinary thing and not a mistake, so reading top to
    /// bottom would refuse files the language runs.
    funcs: std::collections::BTreeMap<String, (Vec<(String, Ty)>, Ty)>,
    /// HOW LONG EACH ARRAY IS, by the name bound to it.
    ///
    /// AN ECMASCRIPT ARRAY GROWS, has a `length`, and answers for an index
    /// past its end with `undefined` rather than an error - all three of
    /// which this form has not got, and that is the narrowing G-11 leaves in
    /// place: `push`, `length`, a slice and a variable index are refused by
    /// name. A CONSTANT INDEX PAST THE END IS REFUSED HERE, which is where
    /// this reader is STRICTER than the language rather than looser: ArkTS
    /// would hand back `undefined` and go on, and `undefined` is not a thing
    /// the four encoders underneath carry.
    arrays: std::collections::BTreeMap<String, usize>,
    /// EVERY CLASS THIS FILE DECLARES, with its fields in order - G-46.
    ///
    /// WHAT A CLASS IS IN THIS SUBSET: a name, and fields whose initial
    /// values are constants on the page. No methods, no constructor of its
    /// own, no inheritance, no field a program assigns to after construction,
    /// and no class inside a function - each refused by name where it is
    /// written rather than half-read. That is the record G-46 asks for, and
    /// the narrowing is here in one place so it can be read.
    classes: std::collections::BTreeMap<String, Vec<(String, Ty)>>,
    /// Which binding holds an instance, and of which class - G-46.
    ///
    /// SEPARATE FROM `vars`, which maps a binding to one of three value
    /// types: an object is not one of them. See
    /// [`crate::lowering::Op::NewObjectInto`] for why the form keeps objects
    /// in named bindings and never on the stack.
    objects: std::collections::BTreeMap<String, String>,
}

/// The type an annotation names.
///
/// `number` IS THIS READER'S `Float` AND NOT ITS `Int`, which is the one
/// decision in here worth stopping on. ArkTS has ONE numeric type and it is a
/// double; this reader has two spellings underneath that word, because the
/// form it lowers to does. A signature has to publish one of them - unlike a
/// `let`, where the initialiser says which - and `Float` is the one the word
/// actually means. An integer flowing into or out of such a function is
/// converted, and on this machine the conversion is nothing at all: an
/// `add2` dispatches on what it is given and `IntToFloat` emits no byte.
fn type_named(w: &str) -> Option<Ty> {
    match w {
        "number" => Some(Ty::Float),
        "string" => Some(Ty::Str),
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

    /// The constant inside `xs[...]`, checked against the length.
    fn index(&mut self, name: &str) -> Result<usize, String> {
        let at = match self.peek().cloned() {
            Some(Token::Int(v)) if v >= 0 => {
                self.at += 1;
                v as usize
            }
            other => {
                return Err(format!(
                    "`{name}[` wants a number this compiler can read now, and found {}. \
ArkTS answers an index it cannot reach with `undefined`, which is not a \
value any of the four encoders here carries - so the index has to be one \
that can be checked where it is written",
                    crate::tokens::describe(other.as_ref())
                ))
            }
        };
        let len = self.arrays[name];
        if at >= len {
            return Err(format!(
                "`{name}[{at}]` and `{name}` holds {len}. ArkTS would hand \
back `undefined` here and carry on; this form has no `undefined`, so it is \
refused instead"
            ));
        }
        Ok(at)
    }

    /// `[3, 4]` - the elements, each stored into the array by its index.
    ///
    /// THE ARRAY IS MADE AND STORED FIRST and the elements written into it
    /// afterwards - see [`crate::java`], which builds its literal the same
    /// way over the same shape.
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
                    // A TRAILING COMMA IS ECMASCRIPT'S OWN, and `[3, 4,]` is
                    // an array of TWO there and not of three - the one place
                    // where a dangling comma changes a length rather than
                    // nothing.
                    break;
                }
            }
            let mark = self.ops.len();
            let t = self.expr()?;
            if t == Ty::Str {
                return Err(format!(
                    "`{name}` is given a string in its literal. ArkTS takes a \
mixed array and this form has an array of numbers and no other"
                ));
            }
            items.push(self.ops.split_off(mark));
        }
        self.punct(']')?;
        if items.is_empty() {
            return Err(format!(
                "`{name} = []`. An empty array is one ArkTS grows with \
`push`, and this form has no growing array - so a length of nothing is \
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
        // A CALL TO A FUNCTION OF THIS FILE.
        if let Some(Token::Word(w)) = self.peek().cloned() {
            if let Some((params, ret)) = self.funcs.get(&w).cloned() {
                self.at += 1;
                self.punct('(')?;
                for (i, (p, want)) in params.iter().enumerate() {
                    if i > 0 {
                        self.punct(',').map_err(|e| {
                            format!("`{w}` takes {} argument(s) - and {e}", params.len())
                        })?;
                    }
                    let got = self.expr()?;
                    // AN INTEGER INTO A `number` IS CONVERTED AND NOT
                    // REFUSED. See `type_named`: the two are one type in this
                    // language, and the conversion is no instruction here.
                    //
                    // AND IT GOES AFTER THE ARGUMENT'S OPERATIONS, not before
                    // them: the whole expression IS the value, so the
                    // conversion acts on what it left. `additive` inserts at
                    // a mark instead, because there the conversion belongs to
                    // the LEFT operand and the right one's operations are
                    // already written.
                    match (want, got) {
                        (Ty::Float, Ty::Int) => {
                            self.ops.push(crate::lowering::Op::IntToFloat)
                        }
                        (a, b) if *a == b => {}
                        (a, b) => {
                            return Err(format!(
                                "`{w}` wants a {} for `{p}` and is given a {}",
                                name_of(*a),
                                name_of(b)
                            ))
                        }
                    }
                }
                if matches!(self.peek(), Some(Token::Punct(','))) {
                    return Err(format!(
                        "`{w}` is given more than the {} argument(s) it declares",
                        params.len()
                    ));
                }
                self.punct(')')?;
                self.ops.push(crate::lowering::Op::CallHere {
                    name: w,
                    args: params.len(),
                });
                return Ok(ret);
            }
            // `xs[0]`, AND `xs` ON ITS OWN REFUSED. An array's name is not
            // in `vars`, so neither reaches the plain load below; what this
            // adds is the message, since `xs` alone would otherwise be read
            // as a name the program never bound.
            if self.arrays.contains_key(&w) {
                if !matches!(self.t.get(self.at + 1), Some(Token::Punct('['))) {
                    return Err(format!(
                        "`{w}` is an array and this subset has nothing that takes a whole \
one - no `{w}.length`, no `push`, no printing it. Index it: `{w}[0]`"
                    ));
                }
                self.at += 2;
                let at = self.index(&w)?;
                self.punct(']')?;
                self.ops.push(crate::lowering::Op::IndexOf { name: w, at });
                return Ok(Ty::Int);
            }
            // `r.v` - A FIELD OF AN OBJECT A BINDING HOLDS - G-46.
            //
            // BEFORE THE PLAIN LOAD BELOW, and `r` on its own refused: an
            // object is not a value this form carries, so printing one or
            // adding to one has nothing underneath it. The refusal names what
            // is there instead of reading `r` as an unbound name.
            if let Some(class) = self.objects.get(&w).cloned() {
                if !matches!(self.t.get(self.at + 1), Some(Token::Punct('.'))) {
                    return Err(format!(
                        "`{w}` holds an instance of `{class}` and this subset has nothing that takes a whole object - no printing it, no passing it, no comparing it. Read a field: `{w}.{}`",
                        self.classes[&class]
                            .first()
                            .map(|(n, _)| n.as_str())
                            .unwrap_or("field")
                    ));
                }
                self.at += 2;
                let field = match self.peek().cloned() {
                    Some(Token::Word(f)) => {
                        self.at += 1;
                        f
                    }
                    other => {
                        return Err(format!(
                            "`{w}.` wants a field name, found {}",
                            crate::tokens::describe(other.as_ref())
                        ))
                    }
                };
                let shape = &self.classes[&class];
                let ty = shape
                    .iter()
                    .find(|(n, _)| *n == field)
                    .map(|(_, t)| *t)
                    .ok_or_else(|| {
                        format!(
                            "`class {class}` has no field `{field}`. It has {}",
                            if shape.is_empty() {
                                "none".to_string()
                            } else {
                                shape
                                    .iter()
                                    .map(|(n, _)| n.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            }
                        )
                    })?;
                self.ops.push(crate::lowering::Op::LoadFieldOf {
                    object: w,
                    field,
                });
                return Ok(ty);
            }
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
            let mark = self.ops.len();
            let right = self.primary()?;
            // A FRACTIONAL OPERAND MAKES THE WHOLE OPERATION A DOUBLE ONE,
            // and `%` goes with it: `fmod` is what JavaScript's `%` is on
            // numbers that are not whole, and the Ark machine's `mod2` is
            // that operation rather than an integer remainder.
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
                self.ops.push(match which {
                    '*' => Op::MulFloat,
                    '%' => {
                        return Err("`%` on a number with a fractional part is `fmod`, and the \
lowered form carries no double remainder - the integer one would truncate both operands and \
answer a different question".into())
                    }
                    _ => Op::DivFloat,
                });
                left = Ty::Float;
                continue;
            }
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

    /// `+` and `-`, the loosest arithmetic and no longer the top.
    ///
    /// SIX RUNGS SIT ABOVE THIS SINCE G-22, in JavaScript's order, which
    /// ArkTS keeps: `&&`, `|`, `&`, `===`, `<`, `<<`. The one worth naming is
    /// that `&` binds TIGHTER than `===` here and LOOSER than it in Java - so
    /// `3 & 1 === 1` means `3 & (1 === 1)` in ArkTS and `3 & (1 == 1)` in
    /// Java, and the two languages reach the same wrong place by opposite
    /// routes. The program this row compiles brackets it either way.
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
                // `"librarian " + 7.0` IS `"librarian 7"` HERE, and that is
                // the one place this row's ten programs do not agree: Java
                // and Python both print `7.0` for the same value, because
                // `String.valueOf(double)` and `str()` keep the point.
                // JavaScript's ToString drops a trailing `.0`, the Ark
                // machine follows JavaScript, and all three are right about
                // their own language.
                (Ty::Str, Ty::Float) => {
                    self.ops.push(Op::FloatToStr);
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
                (Ty::Float, Ty::Str) => {
                    self.ops.insert(mark, Op::FloatToStr);
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
                (Ty::Str, Ty::Str) => {
                    self.ops.push(Op::Concat);
                    Ty::Str
                }
                // THE THREE PAIRS WITH NO STRING IN THEM WERE TAKEN ABOVE,
                // by the branch that coerces to a double and `continue`s. So
                // these are not cases this reaches - and saying so is better
                // than a fourth copy of the arithmetic that would silently
                // become the live one if that branch's condition ever
                // narrowed.
                (Ty::Int, Ty::Float) | (Ty::Float, Ty::Int) | (Ty::Float, Ty::Float) => {
                    unreachable!("the double branch above takes every pair with no string in it")
                }
            };
        }
        Ok(left)
    }

    /// `<<`, tighter than `<` and looser than `+`.
    ///
    /// TWO CHARACTERS HANDED OVER SEPARATELY, so both are looked at before
    /// either is taken - a lone `<` is the comparison one rung up.
    ///
    /// ARKTS SHIFTS AS A 32-BIT INTEGER, which is a real difference from the
    /// `number` its operands are: `1 << 31` is negative there, and `1 << 32`
    /// is 1 because the count is masked to five bits. This form's integers
    /// are 32-bit, so the two agree - and they would stop agreeing the day
    /// G-19 gives this language the double its `number` actually is.
    fn shift(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.additive()?;
        while matches!(self.peek(), Some(Token::Punct('<')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('<')))
        {
            self.at += 2;
            let right = self.additive()?;
            Self::ints("<<", left, right)?;
            self.ops.push(Op::ShlInt);
            left = Ty::Int;
        }
        Ok(left)
    }

    /// `a < b`, and only one of them.
    ///
    /// A CHAIN IS REFUSED BY NAME. `1 < 2 < 3` is legal JavaScript and means
    /// `(1 < 2) < 3`, which is `true < 3`, which coerces the boolean to 1 and
    /// answers true - so the program runs, prints a plausible answer and is
    /// not the comparison anybody wrote. That is the worst kind of accepted
    /// program, and it is why this one is named rather than read.
    fn comparison(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let left = self.shift()?;
        if !(matches!(self.peek(), Some(Token::Punct('<')))
            && !matches!(self.t.get(self.at + 1), Some(Token::Punct('<'))))
        {
            return Ok(left);
        }
        self.at += 1;
        let right = self.shift()?;
        Self::ints("<", left, right)?;
        self.ops.push(Op::LtInt);
        if matches!(self.peek(), Some(Token::Punct('<'))) {
            return Err("two `<` in a row round three operands. ArkTS reads \
that left to right and coerces the first answer to a number, so it compiles \
and means something nobody wrote - refused rather than guessed at"
                .into());
        }
        Ok(Ty::Int)
    }

    /// `A === B`, on numbers or on strings.
    ///
    /// THREE CHARACTERS AND NOT TWO, AND ARKTS IS WHY. `==` coerces - `1 ==
    /// "1"` is true in JavaScript and in ArkTS - so `===`, which compares
    /// without converting, is the operator a program that means it uses. Our
    /// two operands are both strings and the two would agree here; reading
    /// the loose one anyway would teach the wrong habit in the one language
    /// of the ten where it matters.
    fn equality(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let left = self.comparison()?;
        // `!==` IS THE STRICT INEQUALITY, three characters like its opposite
        // - and `!=` is the loose one, refused below for the same reason
        // `==` is: it converts one operand before it compares.
        let negated = matches!(self.peek(), Some(Token::Punct('!')));
        if negated {
            self.at += 1;
        } else if !matches!(self.peek(), Some(Token::Punct('='))) {
            return Ok(left);
        }
        for _ in 0..(if negated { 2 } else { 3 }) {
            self.punct('=').map_err(|e| {
                format!(
                    "a comparison here is `A === B` or `A !== B`. ArkTS has \
`==` and `!=` too and each of them coerces, so this reads the strict ones \
only - and \
{e}"
                )
            })?;
        }
        let right = self.comparison()?;
        // `===` OVER BOTH KINDS, and the strict operator is what makes the
        // two-kind rule mean anything: `==` would have accepted a number
        // against a string by converting one of them, which is the whole
        // reason this front end refuses the loose spelling.
        if left == Ty::Int && right == Ty::Int {
            self.ops.push(Op::EqInt);
            self.negate(negated);
            return Ok(Ty::Int);
        }
        if left != Ty::Str || right != Ty::Str {
            return Err("`===` is given something that is not a string. This \
subset compares text and nothing else"
                .into());
        }
        self.ops.push(Op::EqStr);
        self.negate(negated);
        Ok(Ty::Int)
    }

    /// Turn the comparison just pushed into its opposite, for `!==`.
    ///
    /// THE EQUALITY FOLLOWED BY A TEST AGAINST ZERO, and neither form grew an
    /// operation for it: the comparison leaves 1 or 0, and `x === 0` over
    /// that is exactly `!x`.
    fn negate(&mut self, yes: bool) {
        if yes {
            self.ops.push(crate::lowering::Op::Int(0));
            self.ops.push(crate::lowering::Op::EqInt);
        }
    }

    /// `&`, the bitwise one, tighter than `===` in this language.
    fn bitand(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.equality()?;
        while matches!(self.peek(), Some(Token::Punct('&')))
            && !matches!(self.t.get(self.at + 1), Some(Token::Punct('&')))
        {
            self.at += 1;
            let right = self.equality()?;
            Self::ints("&", left, right)?;
            self.ops.push(Op::AndInt);
            left = Ty::Int;
        }
        Ok(left)
    }

    /// `|`, looser than `&` and tighter than `&&`.
    ///
    /// `||` IS REFUSED BY NAME rather than read as two of these - it is the
    /// one operator of this family G-22 did not ask for.
    fn bitor(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.bitand()?;
        loop {
            if !matches!(self.peek(), Some(Token::Punct('|'))) {
                return Ok(left);
            }
            if matches!(self.t.get(self.at + 1), Some(Token::Punct('|'))) {
                return Err("`||` is not read here. `&&` is, and so is the \
bitwise `|` - the short-circuiting or is named rather than mis-parsed as two \
bitwise ones"
                    .into());
            }
            self.at += 1;
            let right = self.bitand()?;
            Self::ints("|", left, right)?;
            self.ops.push(Op::OrInt);
            left = Ty::Int;
        }
    }

    /// `&&`, the top of the ladder and the only rung that is control flow.
    ///
    /// ARKTS'S `&&` RETURNS AN OPERAND, not a boolean - `0 && x` is `0` - and
    /// that is exactly what [`Op::AndAlso`] does with two numbers, because an
    /// ArkTS number is falsey when it is zero. The same reasoning makes
    /// [`crate::python`]'s `and` the same operation.
    fn expr(&mut self) -> Result<Ty, String> {
        use crate::lowering::Op;
        let mut left = self.bitor()?;
        while matches!(self.peek(), Some(Token::Punct('&')))
            && matches!(self.t.get(self.at + 1), Some(Token::Punct('&')))
        {
            self.at += 2;
            let mark = self.ops.len();
            let right = self.bitor()?;
            Self::ints("&&", left, right)?;
            let rhs = self.ops.split_off(mark);
            self.ops.push(Op::AndAlso { rhs });
            left = Ty::Int;
        }
        Ok(left)
    }

    /// Insist on two numbers for an operator that has no other reading.
    fn ints(what: &str, left: Ty, right: Ty) -> Result<(), String> {
        if left != Ty::Int || right != Ty::Int {
            return Err(format!(
                "`{what}` is given a {} and a {}. ArkTS converts both to \
numbers and would answer NaN or 0, which this form has no room for",
                name_of(left),
                name_of(right)
            ));
        }
        Ok(())
    }

    /// What an `if` or a `while` tests.
    fn condition(&mut self) -> Result<(), String> {
        let ty = self.expr()?;
        if ty != Ty::Int {
            return Err(format!(
                "a condition leaves a {} and the test wants a number. ArkTS \
would take a string's truthiness - every non-empty one is true - which is a \
test that cannot fail, so it is refused rather than compiled",
                name_of(ty)
            ));
        }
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

    /// `{ ... return EXPR; }`, which is what a `function` body is here.
    ///
    /// THE `return` MUST BE LAST AND MUST BE THERE. ArkTS allows an early
    /// `return` inside a branch and a function with none at all - that one
    /// gives `undefined` - and neither is available in the form underneath:
    /// its `If` carries its arms as lists, so there is no leaving one, and it
    /// has no `undefined` for a caller to read. Both refused by name rather
    /// than compiled into something that falls through.
    fn function_body(&mut self, ret: Ty) -> Result<Vec<crate::lowering::Op>, String> {
        use crate::lowering::Op;
        self.punct('{')?;
        let mark = self.ops.len();
        let mut returned = false;
        while !matches!(self.peek(), Some(Token::Punct('}'))) {
            if self.peek().is_none() {
                return Err("the program ends inside a `function` body".into());
            }
            if returned {
                return Err("a statement after the `return`, which would never \
run. ArkTS compiles it and this does not, because dead code in a body this \
small is a mistake rather than a style"
                    .into());
            }
            if matches!(self.peek(), Some(Token::Word(w)) if w == "return") {
                self.at += 1;
                let got = self.expr()?;
                match (ret, got) {
                    // AFTER THE EXPRESSION'S OPERATIONS - see the call arm in
                    // `primary` on why this is a push and not an insert.
                    (Ty::Float, Ty::Int) => self.ops.push(Op::IntToFloat),
                    (a, b) if a == b => {}
                    (a, b) => {
                        return Err(format!(
                            "this `return` hands back a {} where the signature says {}",
                            name_of(b),
                            name_of(a)
                        ))
                    }
                }
                // THE SEMICOLON IS OPTIONAL, as it is everywhere else in this
                // reader - see the test that says so.
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                }
                self.ops.push(Op::ReturnValue);
                returned = true;
                continue;
            }
            self.statement()?;
        }
        self.punct('}')?;
        if !returned {
            return Err(format!(
                "a `function` that declares `: {}` and never returns. ArkTS \
would give `undefined`; see this reader's note on why that is not available \
here",
                name_of(ret)
            ));
        }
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

    /// `try { ... } catch (NAME) { ... }`.
    ///
    /// NO CLASS, AND THAT IS THE LANGUAGE RATHER THAN THIS SUBSET. TypeScript
    /// has no typed catch clause: the only annotations a `catch` parameter
    /// accepts are `any` and `unknown`, and `catch (e: Error)` is a
    /// compile-time error there - which is why the ArkTS front end is the one
    /// that reaches only [`crate::lowering::Caught::Any`], and why that is
    /// COMPLETE for this language rather than a part of it. A program that
    /// wants to tell exceptions apart tests inside the handler, with
    /// `instanceof`.
    ///
    /// AND THE CATCH-ALL IS THE ONLY KIND THIS MACHINE HAS ANYWAY.
    /// `crate::arkbc` refuses the arithmetic kind by name: Ark runs
    /// JavaScript's arithmetic, so `7 / 0` is `Infinity` and there is nothing
    /// to catch. That refusal and this parser meeting in the middle is what
    /// makes the ArkTS program a `throw` where the other three divide.
    ///
    /// THE PARAMETER IS OPTIONAL in modern TypeScript - `catch { }` is legal
    /// since 4.0 - and both forms are read, because the name goes nowhere
    /// either way.
    fn try_statement(&mut self) -> Result<(), String> {
        use crate::lowering::{Caught, Op};
        self.word("try")?;
        let body = self.block()?;
        if matches!(self.peek(), Some(Token::Word(w)) if w == "finally") {
            return Err("a `finally` block runs whether the body threw or \
not, so it is a third list of operations and not a handler. The stack form \
carries a body and one handler"
                .into());
        }
        self.word("catch")?;
        if matches!(self.peek(), Some(Token::Punct('('))) {
            self.at += 1;
            match self.peek().cloned() {
                Some(Token::Word(_)) => self.at += 1,
                other => {
                    return Err(format!(
                        "`catch (` wants a name for the exception, found {}",
                        crate::tokens::describe(other.as_ref())
                    ))
                }
            }
            if matches!(self.peek(), Some(Token::Punct(':'))) {
                return Err("a `catch` parameter cannot be given a type. \
TypeScript allows `any` and `unknown` there and nothing else - `catch (e: \
Error)` does not compile in ArkTS either - so a program that wants to tell \
exceptions apart tests inside the handler"
                    .into());
            }
            self.punct(')')?;
        }
        let handler = self.block()?;
        self.ops.push(Op::Try { body, caught: Caught::Any, handler });
        Ok(())
    }

    /// `throw new Error(EXPR);`.
    ///
    /// `new` AND A CLASS, which is the JavaScript spelling - Kotlin's
    /// constructor call has no `new` and Java's does, and all three are
    /// different statements to read. `Error` is the class every one of these
    /// runtimes has an equivalent of, and the one `crate::arkbc` builds with
    /// `newobjrange` over a global it loads by name.
    ///
    /// A STRING AND NOT ANY VALUE. JavaScript lets a program `throw 7` or
    /// `throw "x"`, and this does not: the form's operation promises an error
    /// CARRYING A MESSAGE, and a bare string thrown here would be caught as
    /// a string with no `message` on it - which is a different program from
    /// the one on the page.
    fn throw_statement(&mut self) -> Result<(), String> {
        use crate::lowering::Op;
        self.word("throw")?;
        self.word("new")?;
        self.word("Error").map_err(|e| {
            format!(
                "`throw new` wants `Error`, {e}. That is the class the three \
encoders each have a counterpart for - `RuntimeException` on the JVM, \
`Exception` in CPython - and the one this machine can build from a global it \
looks up by name"
            )
        })?;
        self.punct('(')?;
        let t = self.expr()?;
        if t != Ty::Str {
            return Err(format!(
                "`new Error` is given a {} and the constructor this calls \
takes a string message",
                name_of(t)
            ));
        }
        self.punct(')')?;
        if matches!(self.peek(), Some(Token::Punct(';'))) {
            self.at += 1;
        }
        self.ops.push(Op::Throw);
        Ok(())
    }

    /// `class NAME { FIELD: TYPE = LITERAL; ... }` - G-46.
    ///
    /// A LITERAL AND NOT AN EXPRESSION for a field's initial value, and that
    /// is the restriction this whole row rests on: with constants the
    /// constructor is one load and one store per field and the encoder writes
    /// it, where an expression would need a constructor body with `this` in
    /// it - which the stack form has no kind for. `v: number = 3 + 4` is
    /// refused by name and says so.
    ///
    /// EVERY OTHER PART OF A CLASS IS REFUSED BY NAME TOO - a method, a
    /// constructor of its own, `extends`, a field with no initialiser - each
    /// where it is written. A reader that skipped them would accept a class
    /// and build a different object from the one on the page.
    fn class_declaration(&mut self) -> Result<(), String> {
        use crate::lowering::{Lit, Op};
        self.word("class")?;
        let name = match self.peek().cloned() {
            Some(Token::Word(n)) => {
                self.at += 1;
                n
            }
            other => {
                return Err(format!(
                    "`class` wants a name, found {}",
                    crate::tokens::describe(other.as_ref())
                ))
            }
        };
        if matches!(self.peek(), Some(Token::Word(w)) if w == "extends") {
            return Err(format!(
                "`class {name} extends` - this subset has no inheritance. A base class \
means a prototype chain and a constructor that calls `super`, and the encoder writes \
neither"
            ));
        }
        if self.classes.contains_key(&name) {
            return Err(format!("`class {name}` is declared twice"));
        }
        self.punct('{')?;
        let mut fields: Vec<(String, Ty)> = Vec::new();
        let mut values: Vec<(String, Lit)> = Vec::new();
        while !matches!(self.peek(), Some(Token::Punct('}'))) {
            let field = match self.peek().cloned() {
                Some(Token::Word(f)) => {
                    self.at += 1;
                    f
                }
                other => {
                    return Err(format!(
                        "`class {name}` wants a field name or `}}`, found {}. A method, a \
constructor and a getter are each a second thing this subset has not got",
                        crate::tokens::describe(other.as_ref())
                    ))
                }
            };
            if matches!(self.peek(), Some(Token::Punct('('))) {
                return Err(format!(
                    "`class {name}` declares `{field}(`, which is a method or a \
constructor. This subset holds fields with constant values and nothing else"
                ));
            }
            if fields.iter().any(|(n, _)| *n == field) {
                return Err(format!("`class {name}` declares `{field}` twice"));
            }
            // THE ANNOTATION IS NOT OPTIONAL ON A FIELD, which is ArkTS's own
            // rule and not this reader's strictness: a class member must be
            // typed there.
            self.punct(':').map_err(|e| {
                format!("`class {name}`'s field `{field}` wants `: number` or `: string` - {e}")
            })?;
            let declared = match self.peek().cloned() {
                Some(Token::Word(t)) if t == "number" => {
                    self.at += 1;
                    "number"
                }
                Some(Token::Word(t)) if t == "string" => {
                    self.at += 1;
                    "string"
                }
                other => {
                    return Err(format!(
                        "`class {name}`'s field `{field}` wants `number` or `string`, found \
{}. Those are the two types this subset has",
                        crate::tokens::describe(other.as_ref())
                    ))
                }
            };
            self.punct('=').map_err(|e| {
                format!(
                    "`class {name}`'s field `{field}` has no initialiser - {e}. A field \
with none starts as `undefined`, which is not a value the encoders underneath carry"
                )
            })?;
            // A NEGATIVE LITERAL IS TWO TOKENS and is read here rather than
            // through `expr`, which would be an expression and is refused.
            let negate = if matches!(self.peek(), Some(Token::Punct('-'))) {
                self.at += 1;
                true
            } else {
                false
            };
            let (value, got) = match self.peek().cloned() {
                Some(Token::Int(v)) => {
                    self.at += 1;
                    (Lit::Int(if negate { -v } else { v }), Ty::Int)
                }
                Some(Token::Float(v)) => {
                    self.at += 1;
                    (Lit::Float(if negate { -v } else { v }), Ty::Float)
                }
                Some(Token::Str(v)) if !negate => {
                    self.at += 1;
                    (Lit::Str(v), Ty::Str)
                }
                other => {
                    return Err(format!(
                        "`class {name}`'s field `{field}` is given {}, and this subset \
wants a literal there. An expression would need a constructor body with `this` in it",
                        crate::tokens::describe(other.as_ref())
                    ))
                }
            };
            // THE ANNOTATION IS CHECKED AGAINST THE LITERAL, the same way a
            // `let`'s is: `v: string = 7` is an error in ArkTS, and a reader
            // that kept the annotation and ignored the value would write a
            // number into a slot the rest of the file reads as a string.
            let agrees = match (declared, got) {
                ("number", Ty::Int) | ("number", Ty::Float) => true,
                ("string", Ty::Str) => true,
                _ => false,
            };
            if !agrees {
                return Err(format!(
                    "`class {name}`'s field `{field}` is declared `{declared}` and given a \
{}. ArkTS refuses that too",
                    name_of(got)
                ));
            }
            fields.push((field.clone(), got));
            values.push((field, value));
            if matches!(self.peek(), Some(Token::Punct(';'))) {
                self.at += 1;
            }
        }
        self.punct('}')?;
        if matches!(self.peek(), Some(Token::Punct(';'))) {
            self.at += 1;
        }
        self.ops.push(Op::DefineClass {
            name: name.clone(),
            fields: values,
        });
        self.classes.insert(name, fields);
        Ok(())
    }

    /// One statement: a `const`, a `let`, a `class`, an `if`, a `while`, a
    /// `try`, a `throw`, an assignment or a `print`.
    fn statement(&mut self) -> Result<(), String> {
        use crate::lowering::Op;
        // `class NAME { ... }` - G-46.
        if matches!(self.peek(), Some(Token::Word(w)) if w == "class") {
            return self.class_declaration();
        }
        // `const NAME = EXPR;` and `let NAME = EXPR;` - ArkTS insists on one
        // of the two, and BOTH ARE READ NOW WITH THE DIFFERENCE KEPT: a
        // `const` cannot be assigned to, which TypeScript reports by name, so
        // the assignment below refuses it rather than writing the slot.
        //
        // AND THE TYPE ANNOTATION IS READ NOW, which this comment used to say
        // was G-07 and G-09 waiting: `let n: number = 0` is the form an ArkTS
        // declaration takes, and the front end stopped on the colon.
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
            // `: number` AND `: string` - THE ANNOTATION, AND IT IS CHECKED
            // AGAINST THE INITIALISER rather than believed. `let n: string =
            // 4` is an error in ArkTS, and a front end that recorded the
            // annotation and ignored the expression would accept it and then
            // print a number through a string slot.
            //
            // IT IS OPTIONAL HERE AND NOT IN THE LANGUAGE. ArkTS requires an
            // annotation in places TypeScript infers, and accepting the
            // inferred form is what lets the rest of the register's ArkTS
            // programs - written before this - keep compiling. The stricter
            // rule belongs with the declarations G-10 is about.
            // A CLASS NAME IS A THIRD ANNOTATION - `let r: R = new R();` -
            // and it is kept apart from the two value types rather than
            // folded in with them, because what agrees with it is one
            // initialiser and not a kind: only `new R()` does.
            let mut declared_class: Option<String> = None;
            let declared = if matches!(self.peek(), Some(Token::Punct(':'))) {
                self.at += 1;
                // THE ANNOTATION IS KEPT AS THE WORD AND NOT AS A `Ty`,
                // because `number` IS NOT ONE OF THE TWO: ArkTS has a single
                // numeric type and it is a double, so `let a: number = 7` and
                // `let a: number = 3.5` are both correct, and this reader's
                // `Ty::Int` and `Ty::Float` are two spellings underneath one
                // annotation. Mapping the word to a `Ty` - which is what this
                // did while the row was open - refused the second of those
                // two programs and said ArkTS refuses it too, which is the
                // one thing about it that is not true.
                match self.peek().cloned() {
                    // `number[]` - THE ARRAY ANNOTATION, AND ARKTS WANTS IT
                    // where TypeScript would infer it. It is read before the
                    // bare `number` below, because `number` matches the
                    // first two tokens of it.
                    Some(Token::Word(t))
                        if t == "number"
                            && matches!(self.t.get(self.at + 1), Some(Token::Punct('[')))
                            && matches!(self.t.get(self.at + 2), Some(Token::Punct(']'))) =>
                    {
                        self.at += 3;
                        Some("number[]")
                    }
                    // `string[]`, REFUSED BY NAME rather than read as the
                    // array this form has.
                    Some(Token::Word(t))
                        if t == "string"
                            && matches!(self.t.get(self.at + 1), Some(Token::Punct('['))) =>
                    {
                        return Err(format!(
                            "`{keyword} {name}: string[]`. This form has an array of numbers \
and no other"
                        ))
                    }
                    Some(Token::Word(t)) if t == "number" => {
                        self.at += 1;
                        Some("number")
                    }
                    Some(Token::Word(t)) if t == "string" => {
                        self.at += 1;
                        Some("string")
                    }
                    // A DECLARED CLASS - G-46.
                    Some(Token::Word(t)) if self.classes.contains_key(&t) => {
                        self.at += 1;
                        declared_class = Some(t);
                        None
                    }
                    other => {
                        return Err(format!(
                            "`{keyword} {name}:` wants `number` or `string`, \
found {}. Those are the two types this subset has",
                            crate::tokens::describe(other.as_ref())
                        ))
                    }
                }
            } else {
                None
            };
            self.punct('=')?;
            // `new NAME()` - G-46. An object, which is a fourth thing a
            // binding can hold here beside a number, a string and an array,
            // and it is read HERE rather than in `expr` on purpose: this
            // subset has no expression that carries a whole object, so the
            // only place one can appear is as a binding's initialiser, and
            // the store is part of the same operation as the construction.
            if matches!(self.peek(), Some(Token::Word(w)) if w == "new") {
                self.at += 1;
                let class = match self.peek().cloned() {
                    Some(Token::Word(c)) => {
                        self.at += 1;
                        c
                    }
                    other => {
                        return Err(format!(
                            "`new` wants a class name, found {}",
                            crate::tokens::describe(other.as_ref())
                        ))
                    }
                };
                if !self.classes.contains_key(&class) {
                    return Err(format!(
                        "`new {class}()` - nothing above it declares `class {class}`. \
This subset constructs the classes the program itself declares and has no library of \
its own to reach for"
                    ));
                }
                if let Some(want) = declared_class.as_deref() {
                    if want != class {
                        return Err(format!(
                            "`{name}` is declared `{want}` and given `new {class}()`. \
ArkTS refuses that too"
                        ));
                    }
                } else if let Some(want) = declared {
                    return Err(format!(
                        "`{name}` is declared `{want}` and given `new {class}()`. \
ArkTS refuses that too - the annotation and the initialiser have to agree"
                    ));
                }
                self.punct('(')?;
                // NO CONSTRUCTOR ARGUMENTS, refused by name: every field's
                // value is written on the class declaration, so there is
                // nothing for an argument to reach.
                if !matches!(self.peek(), Some(Token::Punct(')'))) {
                    return Err(format!(
                        "`new {class}(` is given an argument. The classes in this subset \
have no constructor of their own to take one - each field's value is on the declaration"
                    ));
                }
                self.punct(')')?;
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                }
                if self.vars.contains_key(&name)
                    || self.arrays.contains_key(&name)
                    || self.objects.contains_key(&name)
                {
                    return Err(format!(
                        "`{name}` is bound a second time. ArkTS refuses that by name for \
a `const` or a `let`"
                    ));
                }
                if is_let {
                    self.mutable.insert(name.clone());
                }
                self.ops.push(Op::NewObjectInto {
                    class: class.clone(),
                    local: name.clone(),
                });
                self.objects.insert(name, class);
                return Ok(());
            }
            // AND A CLASS ANNOTATION WITH ANYTHING ELSE AFTER IT, refused
            // the way the array annotation above is.
            if let Some(want) = declared_class {
                return Err(format!(
                    "`{name}` is declared `{want}` and given something that is not \
`new {want}()`. That is the one initialiser this subset has for an object"
                ));
            }
            // `const xs = [3, 4];`, WHICH BINDS A LENGTH AS WELL AS A NAME.
            if matches!(self.peek(), Some(Token::Punct('['))) {
                if declared.is_some_and(|w| w != "number[]") {
                    return Err(format!(
                        "`{name}` is declared `{}` and given an array. \
ArkTS refuses that too - the annotation and the initialiser have to agree",
                        declared.expect("tested")
                    ));
                }
                if self.vars.contains_key(&name) || self.arrays.contains_key(&name) {
                    return Err(format!(
                        "`{name}` is bound a second time. ArkTS refuses that \
by name for a `const` or a `let`"
                    ));
                }
                let len = self.array_literal(&name)?;
                if matches!(self.peek(), Some(Token::Punct(';'))) {
                    self.at += 1;
                }
                if is_let {
                    self.mutable.insert(name.clone());
                }
                self.arrays.insert(name, len);
                return Ok(());
            }
            // AND THE ARRAY ANNOTATION WITH NO ARRAY AFTER IT. ArkTS
            // refuses `let xs: number[] = 3` by name and so does this.
            if declared == Some("number[]") {
                return Err(format!(
                    "`{name}` is declared `number[]` and given something that is not an \
array literal. ArkTS refuses that too"
                ));
            }
            let ty = self.expr()?;
            if let Some(want) = declared {
                let agrees = match want {
                    // BOTH OF THIS READER'S NUMBERS ANSWER TO `number`. See
                    // the note on the annotation above.
                    "number" => ty != Ty::Str,
                    _ => ty == Ty::Str,
                };
                if !agrees {
                    return Err(format!(
                        "`{name}` is declared `{want}` and given a {}. ArkTS \
refuses that too - the annotation and the initialiser have to agree",
                        name_of(ty)
                    ));
                }
            }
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
        if matches!(self.peek(), Some(Token::Word(w)) if w == "try") {
            return self.try_statement();
        }
        if matches!(self.peek(), Some(Token::Word(w)) if w == "throw") {
            return self.throw_statement();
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

/// Read an ArkTS file: every statement and every function in it, and
/// nothing required of the whole.
///
/// THE OTHER HALF OF WHAT `compile` USED TO BE - see
/// [`crate::lowering::StackReading`] for why the question was split. G-07 is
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
        mutable: std::collections::BTreeSet::new(),
        funcs,
        arrays: std::collections::BTreeMap::new(),
        classes: std::collections::BTreeMap::new(),
        objects: std::collections::BTreeMap::new(),
    };

    // TOP LEVEL, like Swift's and unlike the other eight - and ONE STATEMENT
    // AFTER ANOTHER. This read exactly one `print` and refused whatever
    // followed, which is what stopped a five-line calculator from compiling
    // with a front end that had every operator it needed.
    // A `function` IS READ HERE AND NOT IN `statement`, because what it
    // produces is not an operation: it is a second body, with its own
    // registers and its own stack, and a statement reader that returned one
    // would be returning two different things.
    let mut statements = 0usize;
    let mut functions: Vec<crate::lowering::StackFunc> = Vec::new();
    while r.at < tokens.len() {
        if matches!(r.peek(), Some(Token::Word(w)) if w == "function") {
            r.at += 1;
            let name = match r.peek().cloned() {
                Some(Token::Word(w)) => w,
                other => {
                    return Err(format!(
                        "`function` wants a name, found {}",
                        crate::tokens::describe(other.as_ref())
                    ))
                }
            };
            r.at += 1;
            let (params, ret) = r.funcs[&name].clone();
            // THE HEADER IS SKIPPED RATHER THAN READ AGAIN - `signatures`
            // already read it, and reading it twice is two places to get the
            // same thing wrong.
            r.punct('(')?;
            let mut depth = 1usize;
            while depth > 0 {
                match r.peek() {
                    Some(Token::Punct('(')) => depth += 1,
                    Some(Token::Punct(')')) => depth -= 1,
                    None => return Err(format!("`function {name}` has no closing `)`")),
                    _ => {}
                }
                r.at += 1;
            }
            r.punct(':')?;
            r.at += 1;
            // THE PARAMETERS ARE THE BODY'S OWN BINDINGS AND THE TOP LEVEL'S
            // ARE NOT VISIBLE. A `let` at the top level is a global here, and
            // this subset reads no globals from inside a function - so a body
            // sees its parameters and whatever it declares.
            let outer_vars = std::mem::take(&mut r.vars);
            let outer_mut = std::mem::take(&mut r.mutable);
            for (p, t) in &params {
                r.vars.insert(p.clone(), *t);
                // A PARAMETER IS ASSIGNABLE, which is JavaScript's rule: it
                // is neither a `const` nor frozen.
                r.mutable.insert(p.clone());
            }
            let ops = r.function_body(ret)?;
            r.vars = outer_vars;
            r.mutable = outer_mut;
            functions.push(crate::lowering::StackFunc {
                name,
                params: params.iter().map(|(n, t)| (n.clone(), kind_of(*t))).collect(),
                returns: Some(kind_of(ret)),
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
        name: "arkts".into(),
        entry: Some((ops, statements)),
        functions,
    })
}

/// Read an ArkTS file AND require a program of it.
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

/// Which operand kind a reader type is.
fn kind_of(t: Ty) -> crate::lowering::Kind {
    match t {
        Ty::Int => crate::lowering::Kind::Int,
        Ty::Float => crate::lowering::Kind::Float,
        Ty::Str => crate::lowering::Kind::Str,
    }
}

/// Every `function` of the file, read before any body is.
///
/// AT BRACE DEPTH ZERO AND NOWHERE ELSE. A `function` inside a `function` is
/// a closure over the outer frame, which needs a lexical environment this
/// encoder does not write, and one inside an `if` is a binding that exists on
/// one path. Both are refused by the body readers that meet them; this pass
/// simply does not collect them.
fn signatures(
    t: &[Token],
) -> Result<std::collections::BTreeMap<String, (Vec<(String, Ty)>, Ty)>, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut depth = 0usize;
    let mut at = 0usize;
    while at < t.len() {
        match &t[at] {
            Token::Punct('{') => depth += 1,
            Token::Punct('}') => depth = depth.saturating_sub(1),
            Token::Word(w) if w == "function" && depth == 0 => {
                let name = match t.get(at + 1) {
                    Some(Token::Word(n)) => n.clone(),
                    other => {
                        return Err(format!(
                            "`function` wants a name, found {}",
                            crate::tokens::describe(other)
                        ))
                    }
                };
                if name == "print" || name == "readInt" || name == "readStr" {
                    return Err(format!(
                        "`function {name}` takes the name of something this environment \
provides. The call would reach the declaration, which is the language's own rule and a thing \
to do on purpose rather than by the way"
                    ));
                }
                let mut i = at + 2;
                if !matches!(t.get(i), Some(Token::Punct('('))) {
                    return Err(format!(
                        "`function {name}` wants `(`, found {}",
                        crate::tokens::describe(t.get(i))
                    ));
                }
                i += 1;
                let mut params: Vec<(String, Ty)> = Vec::new();
                while !matches!(t.get(i), Some(Token::Punct(')'))) {
                    if !params.is_empty() {
                        if !matches!(t.get(i), Some(Token::Punct(','))) {
                            return Err(format!(
                                "`function {name}` wants `,` or `)` after a parameter, found {}",
                                crate::tokens::describe(t.get(i))
                            ));
                        }
                        i += 1;
                    }
                    let p = match t.get(i) {
                        Some(Token::Word(w)) => w.clone(),
                        other => {
                            return Err(format!(
                                "`function {name}` wants a parameter name, found {}",
                                crate::tokens::describe(other)
                            ))
                        }
                    };
                    i += 1;
                    // THE ANNOTATION IS REQUIRED, AND ARKTS REQUIRES IT TOO.
                    // This is the one place the subset is not narrower than
                    // the language: ArkTS - unlike TypeScript - insists on a
                    // parameter's type, so a program without one is refused
                    // by both.
                    if !matches!(t.get(i), Some(Token::Punct(':'))) {
                        return Err(format!(
                            "`{p}` of `function {name}` has no `: number` or `: string`. \
ArkTS requires the annotation; so does this"
                        ));
                    }
                    i += 1;
                    let ty = match t.get(i) {
                        Some(Token::Word(w)) => type_named(w).ok_or_else(|| {
                            format!(
                                "`{w}` is not a type this subset reads. The two are `number` \
and `string`"
                            )
                        })?,
                        other => {
                            return Err(format!(
                                "`{p}` of `function {name}` wants a type, found {}",
                                crate::tokens::describe(other)
                            ))
                        }
                    };
                    i += 1;
                    if params.iter().any(|(q, _)| *q == p) {
                        return Err(format!("`function {name}` declares `{p}` twice"));
                    }
                    params.push((p, ty));
                }
                i += 1;
                // `: TYPE` IS REQUIRED, AND ARKTS REQUIRES IT TOO - this is
                // the other place the subset is as strict as the language and
                // not stricter.
                if !matches!(t.get(i), Some(Token::Punct(':'))) {
                    return Err(format!(
                        "`function {name}` has no result type. ArkTS requires one on a \
declared function; so does this"
                    ));
                }
                i += 1;
                let ret = match t.get(i) {
                    Some(Token::Word(w)) => type_named(w).ok_or_else(|| {
                        format!(
                            "`{w}` is not a result type this subset reads. The two are \
`number` and `string`; `void` is absent because the form has no value for a function that \
gives none"
                        )
                    })?,
                    other => {
                        return Err(format!(
                            "`function {name}` wants a result type after `:`, found {}",
                            crate::tokens::describe(other)
                        ))
                    }
                };
                if out.insert(name.clone(), (params, ret)).is_some() {
                    return Err(format!(
                        "`function {name}` twice. ArkTS lets the second one win; one of the \
two is certainly not the one that was meant"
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

/// The program the ArkTS row of `tools/emitter.sh` compiles.
pub const DEMO: &str = "print(\"librarian \" + (3 + 4));\n";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lowering::Op;

    /// THE EVERYDAY OPERATORS, IN JAVASCRIPT'S PRECEDENCE ORDER, which ArkTS
    /// keeps - and where `&` binds TIGHTER than `===`, the opposite way
    /// round from Java's.
    #[test]
    fn the_everyday_operators_read_in_javascripts_precedence_order() {
        let p = compile(r#"let n: number = 0;
if (3 < 4 && (3 & 1) === 1) {
    n = (3 | 4) + ((1 << 3) - 8);
}
print("librarian " + n);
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

        // THE STRICT INEQUALITY IS `!==` AND THE LOOSE ONE IS REFUSED, the
        // same decision this front end already made about `==`.
        let p = compile("print(\"\" + (3 !== 4));\n").expect("the strict one");
        let order: Vec<String> = p.ops.iter().map(|o| format!("{o:?}")).collect();
        assert_eq!(
            order.iter().filter(|o| *o == "EqInt").count(),
            2,
            "an inequality is an equality and a zero test: {order:?}"
        );
        let e = compile("print(\"\" + (3 != 4));\n").expect_err("the loose one coerces");
        assert!(e.contains("coerces"), "{e}");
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
        // `!` IS ARKTS'S NOW, and this test used to assert the lexer
        // stopped on it. `!==` is the strict inequality and arrived with
        // G-22, so a test of that limit has to go with the limit - or the
        // suite asserts that finished work is absent.
        lex("a !== b").expect("`!==` is the strict inequality");
        let e = lex("#[allow(unused)]").expect_err("`#` is Rust's");
        assert!(e.contains("not a character this reads"), "{e}");
    }

    /// THE TYPE ANNOTATION IS READ AND CHECKED, which is the character G-07
    /// of the register named - the lexer stopped on it, and in this language
    /// the annotation is not optional style but how a declaration is written.
    #[test]
    fn a_declaration_may_state_its_type_and_the_two_have_to_agree() {
        let p = compile("let n: number = 3 + 4;\nprint(\"librarian \" + n);\n")
            .expect("the annotated form is how ArkTS declares");
        p.depth().expect("it balances");
        assert_eq!(
            p.locals().expect("the kinds work out"),
            vec![("n".to_string(), crate::lowering::Kind::Int)]
        );

        compile("const s: string = \"librarian \";\nprint(s + 7);\n")
            .expect("`string` is the other one");

        // AND THE TWO HAVE TO AGREE.
        let e = compile("let n: string = 4;\nprint(n);\n")
            .expect_err("the annotation disagrees with the initialiser");
        assert!(e.contains("have to agree"), "{e}");

        // A TYPE THIS SUBSET HAS NOT GOT IS NAMED.
        let e = compile("let n: boolean = 4;\nprint(\"\" + n);\n")
            .expect_err("two types");
        assert!(e.contains("`number` or `string`"), "{e}");

        // AND `number` COVERS BOTH OF THIS READER'S NUMBERS, because ArkTS
        // has ONE numeric type and it is a double. This assertion used to be
        // that the message named `number` as half true - an integer here
        // against a double there - and G-19 closing is what makes the whole
        // of it true: `let a: number = 3.5` is a correct ArkTS declaration
        // and was refused in this reader's own words until that row closed.
        compile("let a: number = 3.5;\nprint(\"librarian \" + a);\n")
            .expect("one numeric type, and 3.5 is in it");
        compile("let a: number = 7;\nprint(\"librarian \" + a);\n")
            .expect("the same annotation over a whole number");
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

    /// NO TYPED CATCH, AND THAT IS THE LANGUAGE RATHER THAN THIS SUBSET.
    /// TypeScript's `catch` parameter accepts `any` and `unknown` and nothing
    /// else, so `catch (e: Error)` does not compile in ArkTS either - which
    /// makes this the one front end whose single kind is COMPLETE rather than
    /// a part of what the language can say.
    #[test]
    fn a_catch_takes_a_name_or_nothing_and_never_a_type() {
        use crate::lowering::{Caught, Op};
        for src in [
            "let n = 0;\ntry {\n    throw new Error(\"x\");\n} catch (e) {\n    n = 3 + 4;\n}\nprint(\"librarian \" + n);\n",
            "let n = 0;\ntry {\n    throw new Error(\"x\");\n} catch {\n    n = 3 + 4;\n}\nprint(\"librarian \" + n);\n",
        ] {
            let p = compile(src).expect("a catch with and without a name compiles");
            assert!(
                p.ops
                    .iter()
                    .any(|o| matches!(o, Op::Try { caught: Caught::Any, .. })),
                "{src:?} is not a try"
            );
            assert!(
                p.every().iter().any(|o| matches!(o, Op::Throw)),
                "{src:?} throws nothing"
            );
        }
        let why = compile(
            "try {\n    throw new Error(\"x\");\n} catch (e: Error) {\n    print(\"x\");\n}\n",
        )
        .err()
        .unwrap_or_default();
        assert!(
            why.contains("cannot be given a type"),
            "a typed catch parameter is not refused by name: {why:?}"
        );
        let why = compile("throw new Error(7);\n").err().unwrap_or_default();
        assert!(
            why.contains("string message"),
            "`new Error` took a number: {why:?}"
        );
    }

}
