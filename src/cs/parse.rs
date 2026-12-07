//! A recursive-descent parser for C#.
//!
//! Two decisions carry the whole file.
//!
//! **`<` is resolved by speculation, not by the lexer.** `a < b` and
//! `List<int>` are the same prefix, and no finite lookahead distinguishes
//! them in general. So [`Parser::try_type_args`] saves the position, attempts
//! a type argument list, and requires the token AFTER the closing `>` to be
//! one that can legally follow a generic name. If it is not, the position is
//! restored and `<` is a comparison. This is what Roslyn does and it is the
//! only approach that does not need a type table during parsing.
//!
//! **Precedence is a table, not a function per level.** Fourteen levels of
//! binary operator written as fourteen mutually recursive functions is 400
//! lines that all say the same thing; [`BINARY`] says it once.
//!
//! What is not here, named rather than discovered later: LINQ query syntax,
//! `switch` expressions and the pattern grammar beyond `is T x`, `record`
//! declarations, `unsafe` blocks, attributes (they are parsed and dropped),
//! and local functions.

use super::ast::*;
use super::lex::{lex, Tok, Token};

/// Binary operators by precedence, loosest first. The parser walks this slice,
/// so adding a level is adding a row.
const BINARY: &[&[&str]] = &[
    &["??"],
    &["||"],
    &["&&"],
    &["|"],
    &["^"],
    &["&"],
    &["==", "!="],
    &["<", ">", "<=", ">="],
    &["<<", ">>"],
    &["+", "-"],
    &["*", "/", "%"],
];

const ASSIGN: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "??=",
];

/// The predefined type keywords, which are names the binder maps to
/// `System.*`.
const PRIMITIVE: &[&str] = &[
    "bool", "byte", "sbyte", "short", "ushort", "int", "uint", "long",
    "ulong", "float", "double", "decimal", "char", "string", "object",
];

pub struct Parser {
    t: Vec<Token>,
    i: usize,
    /// `int a, b;` is one declaration and several members. The first is
    /// returned and the rest wait here for the member loop to drain, because
    /// a function that returns one Member cannot return three.
    pending: Vec<Member>,
    /// HOW DEEP THE RECURSION IS. G-58, and `crate::cc::parse::Parser::depth`
    /// says what it is for: a recursive-descent parser killed by its input has
    /// not read it. MEASURED on this parser: 2,000 nested parentheses parse
    /// and 20,000 end the process with no message at all.
    depth: usize,
}

pub fn unit(src: &str) -> Result<Unit, String> {
    unit_with(src, &[])
}

/// Parse with the build's conditional symbols. The defines belong to the
/// build rather than to the file, so they can only come from the caller.
pub fn unit_with(src: &str, defines: &[String]) -> Result<Unit, String> {
    let mut p = Parser {
        t: super::lex::lex_with(src, defines)?,
        i: 0,
        pending: Vec::new(),
        depth: 0,
    };
    p.compilation_unit()
}

/// One expression, for an interpolated string's hole.
pub fn expression(src: &str) -> Result<Expr, String> {
    let mut p = Parser { t: lex(src)?, i: 0, pending: Vec::new(), depth: 0 };
    let e = p.expr()?;
    Ok(e)
}

impl Parser {
    fn at(&self) -> &Token {
        &self.t[self.i.min(self.t.len() - 1)]
    }
    fn ahead(&self, n: usize) -> &Token {
        &self.t[(self.i + n).min(self.t.len() - 1)]
    }
    fn done(&self) -> bool {
        matches!(self.at().tok, Tok::Eof)
    }
    fn bump(&mut self) -> Token {
        let t = self.at().clone();
        if self.i < self.t.len() - 1 {
            self.i += 1;
        }
        t
    }
    fn eat_punct(&mut self, s: &str) -> bool {
        if self.at().is_punct(s) {
            self.bump();
            return true;
        }
        false
    }
    fn eat_keyword(&mut self, s: &str) -> bool {
        if self.at().is_keyword(s) {
            self.bump();
            return true;
        }
        false
    }
    fn eat_ident(&mut self, s: &str) -> bool {
        if self.at().is_ident(s) {
            self.bump();
            return true;
        }
        false
    }
    fn want_punct(&mut self, s: &str) -> Result<(), String> {
        if self.eat_punct(s) {
            return Ok(());
        }
        Err(format!("{}: expected {s:?}, found {}", self.at().at(), self.show()))
    }
    fn show(&self) -> String {
        match &self.at().tok {
            Tok::Ident(i) => format!("{i:?}"),
            Tok::Keyword(k) => format!("keyword {k:?}"),
            Tok::Punct(p) => format!("{p:?}"),
            Tok::Int(n) | Tok::Real(n) => n.clone(),
            Tok::Str(_) | Tok::Interp { .. } => "a string".to_string(),
            Tok::Char(_) => "a character".to_string(),
            Tok::Eof => "end of file".to_string(),
        }
    }
    fn want_name(&mut self) -> Result<String, String> {
        match self.at().tok.clone() {
            Tok::Ident(i) => {
                self.bump();
                Ok(i)
            }
            _ => Err(format!("{}: expected a name, found {}", self.at().at(), self.show())),
        }
    }

    // ---------------------------------------------------------------- unit --

    fn compilation_unit(&mut self) -> Result<Unit, String> {
        let mut usings = Vec::new();
        let mut namespace = Vec::new();
        let mut types = Vec::new();
        while self.at().is_keyword("using") {
            usings.push(self.using_directive()?);
        }
        // A file-scoped namespace (`namespace X;`) and a braced one are the
        // same declaration with a different terminator.
        if self.at().is_keyword("namespace") {
            self.bump();
            namespace = self.dotted_name()?;
            if self.eat_punct("{") {
                while !self.at().is_punct("}") && !self.done() {
                    types.push(self.type_decl()?);
                }
                self.want_punct("}")?;
            } else {
                self.want_punct(";")?;
            }
        }
        while !self.done() {
            types.push(self.type_decl()?);
        }
        Ok(Unit { usings, namespace, types })
    }

    fn using_directive(&mut self) -> Result<Using, String> {
        self.bump(); // using
        let static_ = self.eat_keyword("static");
        // `using X = A.B;` — an alias, told apart by the `=` after one name.
        if matches!(self.at().tok, Tok::Ident(_)) && self.ahead(1).is_punct("=") {
            let alias = self.want_name()?;
            self.want_punct("=")?;
            let path = self.dotted_name()?;
            self.want_punct(";")?;
            return Ok(Using { path, alias: Some(alias), static_ });
        }
        let path = self.dotted_name()?;
        self.want_punct(";")?;
        Ok(Using { path, alias: None, static_ })
    }

    fn dotted_name(&mut self) -> Result<Vec<String>, String> {
        let mut out = vec![self.want_name()?];
        while self.at().is_punct(".") {
            self.bump();
            out.push(self.want_name()?);
        }
        Ok(out)
    }

    // ---------------------------------------------------------------- types --

    /// Attributes are parsed and DROPPED. They change metadata, not syntax,
    /// and keeping them without emitting them would be a tree nobody reads.
    fn skip_attributes(&mut self) -> Result<(), String> {
        while self.at().is_punct("[") {
            let mut depth = 0;
            loop {
                if self.done() {
                    return Err("unterminated attribute".to_string());
                }
                if self.at().is_punct("[") {
                    depth += 1;
                } else if self.at().is_punct("]") {
                    depth -= 1;
                    if depth == 0 {
                        self.bump();
                        break;
                    }
                }
                self.bump();
            }
        }
        Ok(())
    }

    fn modifiers(&mut self) -> Modifiers {
        let mut m = Modifiers::default();
        loop {
            let word = match &self.at().tok {
                Tok::Keyword(k) => k.clone(),
                // `async` and `partial` are contextual.
                Tok::Ident(i) if i == "async" || i == "partial" => i.clone(),
                _ => return m,
            };
            if m.set(&word) {
                self.bump();
            } else {
                return m;
            }
        }
    }

    fn type_decl(&mut self) -> Result<TypeDecl, String> {
        // The modifiers, then the same body every other caller uses. This
        // used to be a second copy of `type_decl_inner`, and the two had
        // drifted: the copy here never drained `pending`, so `int a, b;` in a
        // top-level type lost `b` while the same line in a NESTED type kept
        // it.
        self.skip_attributes()?;
        let mods = self.modifiers();
        let mut d = self.type_decl_inner()?;
        d.mods = mods;
        Ok(d)
    }

    fn type_param_list(&mut self) -> Result<Vec<String>, String> {
        if !self.at().is_punct("<") {
            return Ok(Vec::new());
        }
        self.bump();
        let mut out = Vec::new();
        loop {
            // Variance is accepted and dropped.
            self.eat_keyword("in");
            self.eat_keyword("out");
            out.push(self.want_name()?);
            if !self.eat_punct(",") {
                break;
            }
        }
        self.want_punct(">")?;
        Ok(out)
    }

    fn member(&mut self, owner: &str) -> Result<Member, String> {
        self.skip_attributes()?;
        let mods = self.modifiers();
        if matches!(
            &self.at().tok,
            Tok::Keyword(k) if k == "class"
                || k == "struct"
                || k == "interface"
                || k == "enum"
                || k == "delegate"
        ) {
            // A nested type: re-enter with the modifiers already eaten, which
            // `type_decl` tolerates because `modifiers` on no modifier is
            // empty.
            let mut d = self.type_decl_after_mods(mods)?;
            d.mods = d.mods.clone();
            return Ok(Member::Type(d));
        }
        // A constructor: the owner's name followed by `(`.
        if self.at().ident() == Some(owner) && self.ahead(1).is_punct("(") {
            self.bump();
            let params = self.param_list()?;
            let mut chain = None;
            if self.eat_punct(":") {
                let base = if self.eat_keyword("base") {
                    true
                } else if self.eat_keyword("this") {
                    false
                } else {
                    return Err(format!("{}: expected base or this", self.at().at()));
                };
                let args = self.arg_list()?;
                chain = Some((base, args));
            }
            let body = if self.at().is_punct("{") {
                self.block()?
            } else {
                self.want_punct(";")?;
                Vec::new()
            };
            return Ok(Member::Ctor { mods, params, body, chain });
        }
        // G-14: `event` sits between the modifiers and the type, and this front
        // end stopped on it with `expected a type`. It is read here rather than
        // in `modifiers` because it is not a modifier - it changes what the
        // declaration IS, not how it is reached.
        let is_event = self.eat_keyword("event");
        let ret = self.type_ref()?;
        let name = self.want_name()?;
        if is_event {
            return self.event_rest(mods, ret, name);
        }
        // A method: a name followed by `<` or `(`.
        let type_params = self.type_param_list()?;
        if self.at().is_punct("(") {
            let params = self.param_list()?;
            while self.at().is_ident("where") {
                while !self.at().is_punct("{") && !self.at().is_punct(";") && !self.done() {
                    self.bump();
                }
            }
            let body = if self.at().is_punct("{") {
                Some(self.block()?)
            } else if self.eat_punct("=>") {
                // An expression-bodied method is a block with one return.
                let e = self.expr()?;
                self.want_punct(";")?;
                Some(vec![Stmt::Return(Some(e))])
            } else {
                self.want_punct(";")?;
                None
            };
            return Ok(Member::Method { mods, ret, name, type_params, params, body });
        }
        // A property: a name followed by `{` or `=>`.
        if self.at().is_punct("{") {
            self.bump();
            let mut get = None;
            let mut set = None;
            while !self.at().is_punct("}") && !self.done() {
                self.skip_attributes()?;
                let _accessor_mods = self.modifiers();
                if self.eat_ident("get") {
                    get = Some(self.accessor_body()?);
                } else if self.eat_ident("set") || self.eat_ident("init") {
                    set = Some(self.accessor_body()?);
                } else {
                    return Err(format!(
                        "{}: expected get or set, found {}",
                        self.at().at(),
                        self.show()
                    ));
                }
            }
            self.want_punct("}")?;
            let init = if self.eat_punct("=") {
                let e = self.expr()?;
                self.want_punct(";")?;
                Some(e)
            } else {
                None
            };
            return Ok(Member::Property { mods, ty: ret, name, get, set, init });
        }
        if self.eat_punct("=>") {
            let e = self.expr()?;
            self.want_punct(";")?;
            return Ok(Member::Property {
                mods,
                ty: ret,
                name,
                get: Some(Some(vec![Stmt::Return(Some(e))])),
                set: None,
                init: None,
            });
        }
        // A field, possibly several to a declaration.
        let init = if self.eat_punct("=") { Some(self.expr()?) } else { None };
        if self.at().is_punct(",") {
            // `int a, b;` — the first is returned and the rest re-parsed as
            // their own members by the caller's loop, which cannot see them.
            // So they are flattened here into a block the caller splices.
            let mut extra = Vec::new();
            while self.eat_punct(",") {
                let n = self.want_name()?;
                let i2 = if self.eat_punct("=") { Some(self.expr()?) } else { None };
                extra.push((n, i2));
            }
            self.want_punct(";")?;
            // Only the first is returned; the others are appended to the
            // pending list, which `members` drains.
            self.pending.extend(extra.into_iter().map(|(n, i2)| Member::Field {
                mods: mods.clone(),
                ty: ret.clone(),
                name: n,
                init: i2,
            }));
            return Ok(Member::Field { mods, ty: ret, name, init });
        }
        self.want_punct(";")?;
        Ok(Member::Field { mods, ty: ret, name, init })
    }

    /// The rest of an `event` declaration, once `event`, the type and the name
    /// have been read.
    ///
    /// # G-14, and what each form of it really is
    ///
    /// C# writes an event two ways, and neither of them is a new kind of thing:
    ///
    /// - `event Action Done;` is a FIELD of the delegate type. That is not an
    ///   approximation - it is what the C# compiler itself generates, a private
    ///   backing field of exactly that type - so this returns a field and the
    ///   comma-separated form falls through to the same flattening `int a, b;`
    ///   uses.
    /// - `event Action Done { add { .. } remove { .. } }` is a PAIR OF METHODS.
    ///   `add_Done` and `remove_Done` are the names the runtime looks for and
    ///   the names every other compiler emits, each taking one parameter of the
    ///   delegate type called `value` - which is the name the accessor body
    ///   refers to, so lowering it this way is what makes the body mean what it
    ///   says.
    ///
    /// So no `Member` variant is added and no match site elsewhere has to learn
    /// a new shape. WHAT IS NOT DONE: the field form gets no `add_`/`remove_`
    /// pair synthesised round it, so a subscriber outside the declaring class
    /// has no method to call. Inside it the field is an ordinary delegate
    /// field and behaves like one.
    fn event_rest(
        &mut self,
        mods: Modifiers,
        ty: TypeRef,
        name: String,
    ) -> Result<Member, String> {
        if self.at().is_punct("{") {
            self.bump();
            let mut add = None;
            let mut remove = None;
            while !self.at().is_punct("}") && !self.done() {
                self.skip_attributes()?;
                let _accessor_mods = self.modifiers();
                if self.eat_ident("add") {
                    add = Some(self.accessor_body()?);
                } else if self.eat_ident("remove") {
                    remove = Some(self.accessor_body()?);
                } else {
                    return Err(format!(
                        "{}: expected add or remove, found {}",
                        self.at().at(),
                        self.show()
                    ));
                }
            }
            self.want_punct("}")?;
            let value = Param {
                ty: ty.clone(),
                name: "value".to_string(),
                modifier: None,
                default: None,
            };
            let mut pair = Vec::new();
            for (what, body) in [("add", add), ("remove", remove)] {
                let Some(body) = body else {
                    continue;
                };
                pair.push(Member::Method {
                    mods: mods.clone(),
                    ret: TypeRef::simple("void"),
                    name: format!("{what}_{name}"),
                    type_params: Vec::new(),
                    params: vec![value.clone()],
                    body,
                });
            }
            if pair.is_empty() {
                return Err(format!(
                    "an event with accessors needs at least an add or a remove: {name}"
                ));
            }
            // The first is returned and the rest go on the pending list, the
            // same way `int a, b;` hands its second declarator over.
            let first = pair.remove(0);
            self.pending.extend(pair);
            return Ok(first);
        }
        // THE FIELD FORM, and the comma-separated one with it: `event Action A,
        // B;` is two fields, which is what `int a, b;` is.
        if self.at().is_punct(",") {
            let mut extra = Vec::new();
            while self.eat_punct(",") {
                extra.push(self.want_name()?);
            }
            self.want_punct(";")?;
            self.pending.extend(extra.into_iter().map(|n| Member::Field {
                mods: mods.clone(),
                ty: ty.clone(),
                name: n,
                init: None,
            }));
            return Ok(Member::Field { mods, ty, name, init: None });
        }
        // An event cannot have an initialiser in C#, so a `=` here is the
        // author's mistake and is said rather than silently taken.
        if self.at().is_punct("=") {
            return Err(format!(
                "{}: an event is declared without an initialiser",
                self.at().at()
            ));
        }
        self.want_punct(";")?;
        Ok(Member::Field { mods, ty, name, init: None })
    }

    fn accessor_body(&mut self) -> Result<Option<Vec<Stmt>>, String> {
        if self.at().is_punct("{") {
            return Ok(Some(self.block()?));
        }
        if self.eat_punct("=>") {
            let e = self.expr()?;
            self.want_punct(";")?;
            return Ok(Some(vec![Stmt::Return(Some(e))]));
        }
        self.want_punct(";")?;
        Ok(None)
    }

    fn type_decl_after_mods(&mut self, mods: Modifiers) -> Result<TypeDecl, String> {
        // `type_decl` eats its own modifiers; this enters past them.
        let save = self.i;
        self.i = save;
        let mut d = self.type_decl_inner()?;
        d.mods = mods;
        Ok(d)
    }

    fn type_decl_inner(&mut self) -> Result<TypeDecl, String> {
        // The modifier-free body of `type_decl`, called when the caller has
        // already consumed them.
        let kind = if self.eat_keyword("class") {
            TypeKind::Class
        } else if self.eat_keyword("struct") {
            TypeKind::Struct
        } else if self.eat_keyword("interface") {
            TypeKind::Interface
        } else if self.eat_keyword("delegate") {
            TypeKind::Delegate
        } else if self.eat_keyword("enum") {
            TypeKind::Enum
        } else {
            return Err(format!(
                "{}: expected class, struct, interface, enum or delegate, found {}",
                self.at().at(),
                self.show()
            ));
        };
        // A delegate is `delegate RET Name<T>(params);` - the return type
        // comes before the name, which no other declaration does.
        if kind == TypeKind::Delegate {
            let ret = self.type_ref()?;
            let name = self.want_name()?;
            let type_params = self.type_param_list()?;
            let params = self.param_list()?;
            while self.at().is_ident("where") {
                while !self.at().is_punct(";") && !self.done() {
                    self.bump();
                }
            }
            self.want_punct(";")?;
            return Ok(TypeDecl {
                kind,
                mods: Modifiers::default(),
                name,
                type_params,
                bases: Vec::new(),
                members: Vec::new(),
                enum_values: Vec::new(),
                delegate_sig: Some((ret, params)),
            });
        }
        let name = self.want_name()?;
        let type_params = self.type_param_list()?;
        let mut bases = Vec::new();
        if self.eat_punct(":") {
            loop {
                bases.push(self.type_ref()?);
                if !self.eat_punct(",") {
                    break;
                }
            }
        }
        while self.at().is_ident("where") {
            while !self.at().is_punct("{") && !self.done() {
                self.bump();
            }
        }
        self.want_punct("{")?;
        let mut members = Vec::new();
        let mut enum_values = Vec::new();
        if kind == TypeKind::Enum {
            while !self.at().is_punct("}") && !self.done() {
                let n = self.want_name()?;
                let v = if self.eat_punct("=") { Some(self.expr()?) } else { None };
                enum_values.push((n, v));
                if !self.eat_punct(",") {
                    break;
                }
            }
        } else {
            while !self.at().is_punct("}") && !self.done() {
                members.push(self.member(&name)?);
                while let Some(m) = self.pending.pop() {
                    members.push(m);
                }
            }
        }
        self.want_punct("}")?;
        self.eat_punct(";");
        Ok(TypeDecl {
            kind,
            mods: Modifiers::default(),
            name,
            type_params,
            bases,
            members,
            enum_values,
            delegate_sig: None,
        })
    }

    fn param_list(&mut self) -> Result<Vec<Param>, String> {
        self.want_punct("(")?;
        let mut out = Vec::new();
        while !self.at().is_punct(")") {
            self.skip_attributes()?;
            let modifier = if self.eat_keyword("ref") {
                Some("ref".to_string())
            } else if self.eat_keyword("out") {
                Some("out".to_string())
            } else if self.eat_keyword("in") {
                Some("in".to_string())
            } else if self.eat_keyword("params") {
                Some("params".to_string())
            } else if self.eat_ident("this") {
                Some("this".to_string())
            } else {
                None
            };
            let ty = self.type_ref()?;
            let name = self.want_name()?;
            let default = if self.eat_punct("=") { Some(self.expr()?) } else { None };
            out.push(Param { ty, name, modifier, default });
            if !self.eat_punct(",") {
                break;
            }
        }
        self.want_punct(")")?;
        Ok(out)
    }

    // ----------------------------------------------------------- type refs --

    fn type_ref(&mut self) -> Result<TypeRef, String> {
        let mut base = self.type_ref_core()?;
        loop {
            if self.at().is_punct("?") {
                // `int?` versus `a ? b : c` — inside a type position the `?`
                // is always nullable.
                self.bump();
                base = TypeRef::Nullable(Box::new(base));
                continue;
            }
            if self.at().is_punct("*") {
                self.bump();
                base = TypeRef::Pointer(Box::new(base));
                continue;
            }
            if self.at().is_punct("[") && (self.ahead(1).is_punct("]") || self.ahead(1).is_punct(",")) {
                self.bump();
                let mut rank = 1;
                while self.eat_punct(",") {
                    rank += 1;
                }
                self.want_punct("]")?;
                base = TypeRef::Array { of: Box::new(base), rank };
                continue;
            }
            return Ok(base);
        }
    }

    fn type_ref_core(&mut self) -> Result<TypeRef, String> {
        if self.eat_keyword("void") {
            return Ok(TypeRef::Void);
        }
        if let Tok::Keyword(k) = self.at().tok.clone() {
            if PRIMITIVE.contains(&k.as_str()) {
                self.bump();
                return Ok(TypeRef::simple(&k));
            }
        }
        if self.at().is_ident("var") && !self.ahead(1).is_punct(".") {
            self.bump();
            return Ok(TypeRef::Inferred);
        }
        let mut path = vec![self.want_name()?];
        let mut args = Vec::new();
        loop {
            if self.at().is_punct("<") {
                if let Some(a) = self.try_type_args()? {
                    args = a;
                }
            }
            if self.at().is_punct(".") && matches!(self.ahead(1).tok, Tok::Ident(_)) {
                self.bump();
                path.push(self.want_name()?);
                continue;
            }
            break;
        }
        Ok(TypeRef::Named { path, args })
    }

    /// The speculation that makes `<` tractable.
    ///
    /// A type argument list is attempted; if the parse fails, or if the token
    /// after the closing `>` cannot follow a generic name, the position is
    /// restored and the caller treats `<` as a comparison. `(`, `)`, `]`, `}`,
    /// `>`, `,`, `;`, `.`, `:`, `?` and an identifier can all follow a generic
    /// name — an operand cannot.
    fn try_type_args(&mut self) -> Result<Option<Vec<TypeRef>>, String> {
        let save = self.i;
        self.bump(); // <
        let mut args = Vec::new();
        loop {
            match self.type_ref() {
                Ok(t) => args.push(t),
                Err(_) => {
                    self.i = save;
                    return Ok(None);
                }
            }
            if self.eat_punct(",") {
                continue;
            }
            break;
        }
        if !self.eat_punct(">") {
            self.i = save;
            return Ok(None);
        }
        let ok = match &self.at().tok {
            Tok::Punct(p) => matches!(
                p.as_str(),
                "(" | ")" | "]" | "}" | ">" | "," | ";" | "." | ":" | "?" | "=>" | "{"
            ),
            Tok::Ident(_) => true,
            Tok::Eof => true,
            _ => false,
        };
        if !ok {
            self.i = save;
            return Ok(None);
        }
        Ok(Some(args))
    }

    // ---------------------------------------------------------- statements --

    fn block(&mut self) -> Result<Vec<Stmt>, String> {
        self.want_punct("{")?;
        let mut out = Vec::new();
        while !self.at().is_punct("}") && !self.done() {
            out.push(self.stmt()?);
        }
        self.want_punct("}")?;
        Ok(out)
    }

    fn stmt(&mut self) -> Result<Stmt, String> {
        self.deeper()?;
        let r = self.stmt_inner();
        self.depth -= 1;
        r
    }

    fn stmt_inner(&mut self) -> Result<Stmt, String> {
        if self.at().is_punct("{") {
            return Ok(Stmt::Block(self.block()?));
        }
        if self.eat_punct(";") {
            return Ok(Stmt::Empty);
        }
        if self.eat_keyword("return") {
            let e = if self.at().is_punct(";") { None } else { Some(self.expr()?) };
            self.want_punct(";")?;
            return Ok(Stmt::Return(e));
        }
        if self.eat_keyword("if") {
            self.want_punct("(")?;
            let cond = self.expr()?;
            self.want_punct(")")?;
            let then = Box::new(self.stmt()?);
            let other = if self.eat_keyword("else") { Some(Box::new(self.stmt()?)) } else { None };
            return Ok(Stmt::If { cond, then, other });
        }
        if self.eat_keyword("while") {
            self.want_punct("(")?;
            let cond = self.expr()?;
            self.want_punct(")")?;
            return Ok(Stmt::While { cond, body: Box::new(self.stmt()?) });
        }
        if self.eat_keyword("do") {
            let body = Box::new(self.stmt()?);
            if !self.eat_keyword("while") {
                return Err(format!("{}: expected while", self.at().at()));
            }
            self.want_punct("(")?;
            let cond = self.expr()?;
            self.want_punct(")")?;
            self.want_punct(";")?;
            return Ok(Stmt::DoWhile { body, cond });
        }
        if self.eat_keyword("for") {
            self.want_punct("(")?;
            let mut init = Vec::new();
            if !self.at().is_punct(";") {
                loop {
                    init.push(self.simple_stmt()?);
                    if !self.eat_punct(",") {
                        break;
                    }
                }
            }
            self.want_punct(";")?;
            let cond = if self.at().is_punct(";") { None } else { Some(self.expr()?) };
            self.want_punct(";")?;
            let mut step = Vec::new();
            if !self.at().is_punct(")") {
                loop {
                    step.push(self.expr()?);
                    if !self.eat_punct(",") {
                        break;
                    }
                }
            }
            self.want_punct(")")?;
            return Ok(Stmt::For { init, cond, step, body: Box::new(self.stmt()?) });
        }
        if self.eat_keyword("foreach") {
            self.want_punct("(")?;
            let ty = self.type_ref()?;
            let name = self.want_name()?;
            if !self.eat_keyword("in") {
                return Err(format!("{}: expected in", self.at().at()));
            }
            let over = self.expr()?;
            self.want_punct(")")?;
            return Ok(Stmt::ForEach { ty, name, over, body: Box::new(self.stmt()?) });
        }
        if self.eat_keyword("break") {
            self.want_punct(";")?;
            return Ok(Stmt::Break);
        }
        if self.eat_keyword("continue") {
            self.want_punct(";")?;
            return Ok(Stmt::Continue);
        }
        // `yield return e;` and `yield break;`. `yield` is contextual, so
        // it is only one of these when `return` or `break` follows it.
        if self.at().is_ident("yield")
            && (self.ahead(1).is_keyword("return") || self.ahead(1).is_keyword("break"))
        {
            self.bump();
            if self.eat_keyword("break") {
                self.want_punct(";")?;
                return Ok(Stmt::Yield(None));
            }
            self.eat_keyword("return");
            let e = self.expr()?;
            self.want_punct(";")?;
            return Ok(Stmt::Yield(Some(e)));
        }
        if self.eat_keyword("throw") {
            let e = if self.at().is_punct(";") { None } else { Some(self.expr()?) };
            self.want_punct(";")?;
            return Ok(Stmt::Throw(e));
        }
        if self.eat_keyword("try") {
            let body = self.block()?;
            let mut catches = Vec::new();
            while self.eat_keyword("catch") {
                let mut ty = None;
                let mut name = None;
                if self.eat_punct("(") {
                    ty = Some(self.type_ref()?);
                    if !self.at().is_punct(")") {
                        name = Some(self.want_name()?);
                    }
                    self.want_punct(")")?;
                }
                // `catch (E e) when (cond)`. The filter is KEPT: a dropped
                // one catches what the source said not to catch.
                let mut filter = None;
                if self.at().is_ident("when") {
                    self.bump();
                    self.want_punct("(")?;
                    filter = Some(self.expr()?);
                    self.want_punct(")")?;
                }
                catches.push(Catch { ty, name, filter, body: self.block()? });
            }
            let finally = if self.eat_keyword("finally") { Some(self.block()?) } else { None };
            return Ok(Stmt::Try { body, catches, finally });
        }
        if self.eat_keyword("switch") {
            self.want_punct("(")?;
            let on = self.expr()?;
            self.want_punct(")")?;
            self.want_punct("{")?;
            let mut sections = Vec::new();
            while !self.at().is_punct("}") && !self.done() {
                let mut labels = Vec::new();
                loop {
                    if self.eat_keyword("case") {
                        labels.push(Some(self.expr()?));
                        self.want_punct(":")?;
                    } else if self.eat_keyword("default") {
                        labels.push(None);
                        self.want_punct(":")?;
                    } else {
                        break;
                    }
                }
                let mut body = Vec::new();
                while !self.at().is_punct("}")
                    && !self.at().is_keyword("case")
                    && !self.at().is_keyword("default")
                    && !self.done()
                {
                    body.push(self.stmt()?);
                }
                sections.push(SwitchSection { labels, body });
            }
            self.want_punct("}")?;
            return Ok(Stmt::Switch { on, sections });
        }
        if self.eat_keyword("using") {
            self.want_punct("(")?;
            let ty = self.type_ref()?;
            let name = self.want_name()?;
            self.want_punct("=")?;
            let init = self.expr()?;
            self.want_punct(")")?;
            return Ok(Stmt::Using { ty, name, init, body: Box::new(self.stmt()?) });
        }
        if self.eat_keyword("lock") {
            self.want_punct("(")?;
            let on = self.expr()?;
            self.want_punct(")")?;
            return Ok(Stmt::Lock { on, body: Box::new(self.stmt()?) });
        }
        let s = self.simple_stmt()?;
        self.want_punct(";")?;
        Ok(s)
    }

    /// A local declaration or an expression, told apart by speculation.
    ///
    /// `a.b.c x = 1;` and `a.b.c();` share a long prefix, so a type is
    /// attempted and kept only if a NAME follows it. Nothing shorter works:
    /// `List<int> x` and `a < b` differ only after the `>`.
    fn simple_stmt(&mut self) -> Result<Stmt, String> {
        let save = self.i;
        if self.at().is_keyword("const") {
            self.bump();
        }
        if let Ok(ty) = self.type_ref() {
            if matches!(self.at().tok, Tok::Ident(_)) {
                let name = self.want_name()?;
                if self.at().is_punct("=") || self.at().is_punct(";") || self.at().is_punct(",") {
                    let init = if self.eat_punct("=") {
                        Some(self.initialiser(&ty)?)
                    } else {
                        None
                    };
                    // `int a = 1, b = 2;` keeps only the first here; the rest
                    // become their own statements in the enclosing block.
                    if self.at().is_punct(",") {
                        let mut out = vec![Stmt::Local { ty: ty.clone(), name, init }];
                        while self.eat_punct(",") {
                            let n = self.want_name()?;
                            let i2 = if self.eat_punct("=") {
                                Some(self.initialiser(&ty)?)
                            } else {
                                None
                            };
                            out.push(Stmt::Local { ty: ty.clone(), name: n, init: i2 });
                        }
                        return Ok(Stmt::Decls(out));
                    }
                    return Ok(Stmt::Local { ty, name, init });
                }
            }
        }
        self.i = save;
        Ok(Stmt::Expr(self.expr()?))
    }

    // --------------------------------------------------------- expressions --

    fn expr(&mut self) -> Result<Expr, String> {
        self.assignment()
    }

    fn assignment(&mut self) -> Result<Expr, String> {
        // A lambda is checked before anything else, because `x => x` and
        // `(a, b) => a` both start where an operand would.
        if let Some(l) = self.try_lambda()? {
            return Ok(l);
        }
        let left = self.ternary()?;
        if let Tok::Punct(p) = self.at().tok.clone() {
            if ASSIGN.contains(&p.as_str()) {
                self.bump();
                let value = self.assignment()?;
                return Ok(Expr::Assign { op: p, target: Box::new(left), value: Box::new(value) });
            }
        }
        Ok(left)
    }

    fn try_lambda(&mut self) -> Result<Option<Expr>, String> {
        let save = self.i;
        let is_async = self.at().is_ident("async") && !self.ahead(1).is_punct("=>");
        if is_async {
            self.bump();
        }
        // `x => ...`
        if matches!(self.at().tok, Tok::Ident(_)) && self.ahead(1).is_punct("=>") {
            let name = self.want_name()?;
            self.bump(); // =>
            let body = self.lambda_body()?;
            return Ok(Some(Expr::Lambda {
                params: vec![Param { ty: TypeRef::Inferred, name, modifier: None, default: None }],
                body,
            }));
        }
        // `(a, b) => ...` and `(int a) => ...`
        if self.at().is_punct("(") {
            if let Ok(params) = self.param_list_lenient() {
                if self.at().is_punct("=>") {
                    self.bump();
                    let body = self.lambda_body()?;
                    return Ok(Some(Expr::Lambda { params, body }));
                }
            }
        }
        self.i = save;
        Ok(None)
    }

    /// A lambda's parameters, where types are optional.
    fn param_list_lenient(&mut self) -> Result<Vec<Param>, String> {
        self.want_punct("(")?;
        let mut out = Vec::new();
        while !self.at().is_punct(")") {
            let save = self.i;
            // `(int a)` versus `(a)`: try a type and keep it only if a name
            // follows.
            let mut ty = TypeRef::Inferred;
            if let Ok(t) = self.type_ref() {
                if matches!(self.at().tok, Tok::Ident(_)) {
                    ty = t;
                } else {
                    self.i = save;
                }
            } else {
                self.i = save;
            }
            let name = self.want_name()?;
            out.push(Param { ty, name, modifier: None, default: None });
            if !self.eat_punct(",") {
                break;
            }
        }
        self.want_punct(")")?;
        Ok(out)
    }

    fn lambda_body(&mut self) -> Result<LambdaBody, String> {
        if self.at().is_punct("{") {
            return Ok(LambdaBody::Block(self.block()?));
        }
        Ok(LambdaBody::Expr(Box::new(self.expr()?)))
    }

    fn ternary(&mut self) -> Result<Expr, String> {
        let cond = self.binary(0)?;
        if self.at().is_punct("?") {
            self.bump();
            let then = self.expr()?;
            self.want_punct(":")?;
            let other = self.expr()?;
            return Ok(Expr::Ternary {
                cond: Box::new(cond),
                then: Box::new(then),
                other: Box::new(other),
            });
        }
        Ok(cond)
    }

    fn binary(&mut self, level: usize) -> Result<Expr, String> {
        if level >= BINARY.len() {
            return self.unary();
        }
        let mut left = self.binary(level + 1)?;
        loop {
            // `is` and `as` sit at the relational level and are checked there.
            if level == 7 {
                if self.eat_keyword("is") {
                    let ty = self.type_ref()?;
                    let bind = if matches!(self.at().tok, Tok::Ident(_)) {
                        Some(self.want_name()?)
                    } else {
                        None
                    };
                    left = Expr::Is { of: Box::new(left), ty, bind };
                    continue;
                }
                if self.eat_keyword("as") {
                    let ty = self.type_ref()?;
                    left = Expr::As { of: Box::new(left), ty };
                    continue;
                }
            }
            let op = match &self.at().tok {
                Tok::Punct(p) if BINARY[level].contains(&p.as_str()) => p.clone(),
                // `>>` is two tokens; a shift is two adjacent closing angles
                // with nothing between them.
                Tok::Punct(p)
                    if level == 8
                        && p == ">"
                        && self.ahead(1).is_punct(">")
                        && self.at().line == self.ahead(1).line
                        && self.at().col + 1 == self.ahead(1).col =>
                {
                    self.bump();
                    self.bump();
                    let right = self.binary(level + 1)?;
                    left = Expr::Binary {
                        op: ">>".to_string(),
                        l: Box::new(left),
                        r: Box::new(right),
                    };
                    continue;
                }
                _ => return Ok(left),
            };
            self.bump();
            let right = self.binary(level + 1)?;
            left = Expr::Binary { op, l: Box::new(left), r: Box::new(right) };
        }
    }

    /// The ceiling, and the refusal that replaces the crash.
    /// `crate::cc::parse::Parser::MAX_DEPTH` is the same number for the same
    /// reason. This front end's errors carry no location, so the message says
    /// what it can: that the file is too deep and how deep this reads.
    const MAX_DEPTH: usize = 1000;

    fn deeper(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > Self::MAX_DEPTH {
            return Err(format!(
                "this file nests deeper than {} levels, which is as far as this compiler reads",
                Self::MAX_DEPTH
            ));
        }
        Ok(())
    }

    fn unary(&mut self) -> Result<Expr, String> {
        self.deeper()?;
        let r = self.unary_inner();
        self.depth -= 1;
        r
    }

    fn unary_inner(&mut self) -> Result<Expr, String> {
        for op in ["!", "-", "+", "~", "++", "--", "&", "*"] {
            if self.at().is_punct(op) {
                self.bump();
                let of = self.unary()?;
                return Ok(Expr::Unary { op: op.to_string(), of: Box::new(of) });
            }
        }
        if self.at().is_ident("await") && !self.ahead(1).is_punct("=") {
            // `await` is contextual: it is only this when something that can
            // start an expression follows it.
            self.bump();
            let of = self.unary()?;
            return Ok(Expr::Await(Box::new(of)));
        }
        // A cast: `(T)e`, told from `(e)` by speculation.
        if self.at().is_punct("(") {
            let save = self.i;
            self.bump();
            if let Ok(ty) = self.type_ref() {
                if self.at().is_punct(")") {
                    self.bump();
                    let next_is_operand = match &self.at().tok {
                        Tok::Ident(_) | Tok::Int(_) | Tok::Real(_) | Tok::Str(_)
                        | Tok::Char(_) | Tok::Interp { .. } => true,
                        Tok::Keyword(k) => {
                            matches!(k.as_str(), "this" | "base" | "new" | "true" | "false" | "null" | "typeof")
                        }
                        Tok::Punct(p) => matches!(p.as_str(), "(" | "!" | "~"),
                        _ => false,
                    };
                    // `(a)` followed by an operand is a cast; followed by an
                    // operator it is a parenthesised expression. `(x) - y` is
                    // the famous ambiguity and C# resolves it as subtraction.
                    let casty = matches!(&ty, TypeRef::Named { path, args }
                        if args.is_empty() && path.len() == 1 && PRIMITIVE.contains(&path[0].as_str()))
                        || !matches!(&ty, TypeRef::Named { .. })
                        || next_is_operand;
                    if casty && next_is_operand {
                        let of = self.unary()?;
                        return Ok(Expr::Cast { to: ty, of: Box::new(of) });
                    }
                }
            }
            self.i = save;
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.primary()?;
        loop {
            if self.at().is_punct(".") {
                self.bump();
                let name = self.want_name()?;
                // A generic method call's arguments are accepted and dropped:
                // the binder has no generics yet, and dropping them keeps the
                // call shape rather than failing the parse.
                if self.at().is_punct("<") {
                    let _ = self.try_type_args()?;
                }
                e = Expr::Member { of: Box::new(e), name };
                continue;
            }
            if self.at().is_punct("?.") {
                self.bump();
                let name = self.want_name()?;
                let then = Expr::Member { of: Box::new(Expr::This), name };
                e = Expr::Conditional { of: Box::new(e), then: Box::new(then) };
                continue;
            }
            if self.at().is_punct("(") {
                let args = self.arg_list()?;
                e = Expr::Call { callee: Box::new(e), args };
                continue;
            }
            if self.at().is_punct("[") {
                self.bump();
                let mut args = Vec::new();
                while !self.at().is_punct("]") {
                    args.push(self.expr()?);
                    if !self.eat_punct(",") {
                        break;
                    }
                }
                self.want_punct("]")?;
                e = Expr::Index { of: Box::new(e), args };
                continue;
            }
            if self.at().is_punct("++") || self.at().is_punct("--") {
                let op = match &self.at().tok {
                    Tok::Punct(p) => p.clone(),
                    _ => unreachable!(),
                };
                self.bump();
                e = Expr::PostIncr { op, of: Box::new(e) };
                continue;
            }
            return Ok(e);
        }
    }

    fn arg_list(&mut self) -> Result<Vec<Arg>, String> {
        self.want_punct("(")?;
        let mut out = Vec::new();
        while !self.at().is_punct(")") {
            let modifier = if self.eat_keyword("ref") {
                Some("ref".to_string())
            } else if self.eat_keyword("out") {
                Some("out".to_string())
            } else if self.eat_keyword("in") {
                Some("in".to_string())
            } else {
                None
            };
            // `f(name: 1)`: a name followed by `:` that is not `::`.
            let name = if matches!(self.at().tok, Tok::Ident(_)) && self.ahead(1).is_punct(":") {
                let n = self.want_name()?;
                self.bump();
                Some(n)
            } else {
                None
            };
            // `out var x` declares a local; it is parsed as a name and the
            // binder introduces it.
            if modifier.as_deref() == Some("out") && self.at().is_ident("var") {
                self.bump();
            }
            out.push(Arg { name, modifier, value: self.expr()? });
            if !self.eat_punct(",") {
                break;
            }
        }
        self.want_punct(")")?;
        Ok(out)
    }

    fn primary(&mut self) -> Result<Expr, String> {
        match self.at().tok.clone() {
            Tok::Int(t) => {
                self.bump();
                Ok(Expr::Lit(Lit::Int(t)))
            }
            Tok::Real(t) => {
                self.bump();
                Ok(Expr::Lit(Lit::Real(t)))
            }
            Tok::Str(s) => {
                self.bump();
                Ok(Expr::Lit(Lit::Str(s)))
            }
            Tok::Char(c) => {
                self.bump();
                Ok(Expr::Lit(Lit::Char(c)))
            }
            Tok::Interp { parts, holes } => {
                self.bump();
                // Each hole is source text; it is parsed here, which is why
                // the lexer could leave it alone.
                let mut parsed = Vec::new();
                for h in &holes {
                    parsed.push(expression(h)?);
                }
                Ok(Expr::Interp { parts, holes: parsed })
            }
            Tok::Ident(name) => {
                self.bump();
                if self.at().is_punct("<") {
                    let _ = self.try_type_args()?;
                }
                Ok(Expr::Name(name))
            }
            Tok::Keyword(k) => match k.as_str() {
                "true" => {
                    self.bump();
                    Ok(Expr::Lit(Lit::Bool(true)))
                }
                "false" => {
                    self.bump();
                    Ok(Expr::Lit(Lit::Bool(false)))
                }
                "null" => {
                    self.bump();
                    Ok(Expr::Lit(Lit::Null))
                }
                "this" => {
                    self.bump();
                    Ok(Expr::This)
                }
                "base" => {
                    self.bump();
                    Ok(Expr::Base)
                }
                "typeof" => {
                    self.bump();
                    self.want_punct("(")?;
                    let t = self.type_ref()?;
                    self.want_punct(")")?;
                    Ok(Expr::TypeOf(t))
                }
                "default" => {
                    self.bump();
                    if self.eat_punct("(") {
                        let t = self.type_ref()?;
                        self.want_punct(")")?;
                        return Ok(Expr::Default(Some(t)));
                    }
                    Ok(Expr::Default(None))
                }
                "new" => {
                    self.bump();
                    self.new_expr()
                }
                "checked" | "unchecked" => {
                    self.bump();
                    self.want_punct("(")?;
                    let e = self.expr()?;
                    self.want_punct(")")?;
                    Ok(e)
                }
                // A predefined type used as a value: `int.Parse(..)`.
                _ if PRIMITIVE.contains(&k.as_str()) => {
                    self.bump();
                    Ok(Expr::Name(k))
                }
                _ => Err(format!("{}: {} cannot start an expression", self.at().at(), self.show())),
            },
            Tok::Punct(p) if p == "(" => {
                self.bump();
                let e = self.expr()?;
                self.want_punct(")")?;
                Ok(e)
            }
            _ => Err(format!("{}: {} cannot start an expression", self.at().at(), self.show())),
        }
    }

    fn new_expr(&mut self) -> Result<Expr, String> {
        // `new[] { ... }` — an implicitly typed array.
        if self.at().is_punct("[") {
            self.bump();
            self.want_punct("]")?;
            let items = self.initializer_list()?;
            return Ok(Expr::NewArray { of: TypeRef::Inferred, sizes: Vec::new(), items });
        }
        let ty = self.type_ref_core()?;
        // `new int[3]` and `new int[] { 1 }`.
        if self.at().is_punct("[") {
            self.bump();
            let mut sizes = Vec::new();
            while !self.at().is_punct("]") {
                sizes.push(self.expr()?);
                if !self.eat_punct(",") {
                    break;
                }
            }
            self.want_punct("]")?;
            let items = if self.at().is_punct("{") { self.initializer_list()? } else { Vec::new() };
            return Ok(Expr::NewArray { of: ty, sizes, items });
        }
        let args = if self.at().is_punct("(") { self.arg_list()? } else { Vec::new() };
        let init = if self.at().is_punct("{") { self.initializer_list()? } else { Vec::new() };
        Ok(Expr::New { ty, args, init })
    }

    /// A declaration's initialiser, which is an expression unless it is a
    /// BRACE LIST.
    ///
    /// `int[] xs = { 3, 4 };` is the one place C# lets an array initialiser
    /// stand without `new int[]` in front of it, and it is only legal
    /// because the declared type says what the elements are. So this is the
    /// one place that can read it: `{` is not an expression anywhere else,
    /// which is exactly what the old message said.
    fn initialiser(&mut self, ty: &TypeRef) -> Result<Expr, String> {
        if !self.at().is_punct("{") {
            return self.expr();
        }
        let of = match ty {
            TypeRef::Array { of, .. } => (**of).clone(),
            // `var xs = { 3, 4 };` is not legal C# either: a brace list has
            // no type of its own, so there is nothing for `var` to infer.
            other => {
                return Err(format!(
                    "{}: a brace initialiser needs an array type, not {}",
                    self.at().at(),
                    other.name()
                ))
            }
        };
        let items = self.initializer_list()?;
        Ok(Expr::NewArray { of, sizes: Vec::new(), items })
    }

    fn initializer_list(&mut self) -> Result<Vec<Expr>, String> {
        self.want_punct("{")?;
        let mut out = Vec::new();
        while !self.at().is_punct("}") {
            if self.at().is_punct("{") {
                // A nested initialiser, as in a dictionary literal. Flattened:
                // the binder reads them pairwise.
                let inner = self.initializer_list()?;
                out.extend(inner);
            } else {
                out.push(self.expr()?);
            }
            if !self.eat_punct(",") {
                break;
            }
        }
        self.want_punct("}")?;
        Ok(out)
    }
}

/// Members a declaration produced beyond the first, for `int a, b;`.
impl Parser {
    #[allow(dead_code)]
    fn drain_pending(&mut self) -> Vec<Member> {
        std::mem::take(&mut self.pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_type(src: &str) -> TypeDecl {
        unit(src).unwrap().types.pop().unwrap()
    }

    #[test]
    fn a_hello_world_parses() {
        let u = unit(
            "using System;\nclass P { static void Main() { Console.WriteLine(\"hi\"); } }",
        )
        .unwrap();
        assert_eq!(u.usings.len(), 1);
        assert_eq!(u.types.len(), 1);
        assert_eq!(u.types[0].name, "P");
    }

    #[test]
    fn a_generic_type_is_not_a_comparison() {
        let t = one_type("class C { List<int> xs; }");
        match &t.members[0] {
            Member::Field { ty, .. } => assert_eq!(ty.name(), "List<int>"),
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn a_comparison_is_not_a_generic_type() {
        // `a < b` in an expression position must stay a comparison.
        let t = one_type("class C { void M() { var x = a < b; } }");
        match &t.members[0] {
            Member::Method { body: Some(b), .. } => match &b[0] {
                Stmt::Local { init: Some(Expr::Binary { op, .. }), .. } => assert_eq!(op, "<"),
                s => panic!("{s:?}"),
            },
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn nested_generics_close_with_two_angles() {
        let t = one_type("class C { Dictionary<string, List<int>> m; }");
        match &t.members[0] {
            Member::Field { ty, .. } => assert_eq!(ty.name(), "Dictionary<string,List<int>>"),
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn a_shift_is_still_a_shift() {
        let t = one_type("class C { void M() { var x = 1 >> 2; } }");
        match &t.members[0] {
            Member::Method { body: Some(b), .. } => match &b[0] {
                Stmt::Local { init: Some(Expr::Binary { op, .. }), .. } => assert_eq!(op, ">>"),
                s => panic!("{s:?}"),
            },
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn precedence_binds_multiplication_tighter() {
        let e = expression("1 + 2 * 3").unwrap();
        match e {
            Expr::Binary { op, r, .. } => {
                assert_eq!(op, "+");
                assert!(matches!(*r, Expr::Binary { .. }));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_lambda_parses_both_shapes() {
        assert!(matches!(expression("x => x + 1").unwrap(), Expr::Lambda { .. }));
        assert!(matches!(expression("(a, b) => a").unwrap(), Expr::Lambda { .. }));
        assert!(matches!(expression("(int a) => a").unwrap(), Expr::Lambda { .. }));
    }

    #[test]
    fn an_interpolated_string_holds_parsed_holes() {
        match expression(r#"$"a{1 + 2}b""#).unwrap() {
            Expr::Interp { parts, holes } => {
                assert_eq!(parts.len(), 2);
                assert!(matches!(holes[0], Expr::Binary { .. }));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_cast_is_told_from_a_parenthesised_expression() {
        assert!(matches!(expression("(int)x").unwrap(), Expr::Cast { .. }));
        // `(x) - y` is subtraction, not a cast of `-y`.
        assert!(matches!(expression("(x) - y").unwrap(), Expr::Binary { .. }));
    }

    #[test]
    fn properties_and_auto_properties() {
        let t = one_type("class C { public int A { get; set; } public int B => 1; }");
        match &t.members[0] {
            Member::Property { name, get: Some(None), set: Some(None), .. } => {
                assert_eq!(name, "A")
            }
            m => panic!("{m:?}"),
        }
        match &t.members[1] {
            Member::Property { name, get: Some(Some(_)), set: None, .. } => assert_eq!(name, "B"),
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn statements_round_trip() {
        let t = one_type(
            "class C { void M() { for (int i = 0; i < 3; i++) { if (i == 1) continue; } \
             foreach (var x in xs) {} try { } catch (Exception e) { } finally { } \
             switch (k) { case 1: break; default: break; } while (true) break; } }",
        );
        match &t.members[0] {
            Member::Method { body: Some(b), .. } => assert_eq!(b.len(), 5),
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn a_constructor_and_its_chain() {
        let t = one_type("class C { public C(int a) : base(a) { } }");
        match &t.members[0] {
            Member::Ctor { chain: Some((true, args)), params, .. } => {
                assert_eq!(params.len(), 1);
                assert_eq!(args.len(), 1);
            }
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn an_enum_keeps_its_values() {
        let t = one_type("enum E { A, B = 5, C }");
        assert_eq!(t.kind, TypeKind::Enum);
        assert_eq!(t.enum_values.len(), 3);
        assert!(t.enum_values[1].1.is_some());
    }

    #[test]
    fn a_file_scoped_namespace_works() {
        let u = unit("namespace A.B;\nclass C { }").unwrap();
        assert_eq!(u.namespace, vec!["A".to_string(), "B".to_string()]);
        assert_eq!(u.types.len(), 1);
    }

    #[test]
    fn attributes_are_skipped_rather_than_refused() {
        let t = one_type("[Serializable] class C { [Obsolete] public int A; }");
        assert_eq!(t.name, "C");
        assert_eq!(t.members.len(), 1);
    }

    #[test]
    fn is_with_a_binding_parses() {
        match expression("o is string s").unwrap() {
            Expr::Is { bind: Some(n), .. } => assert_eq!(n, "s"),
            other => panic!("{other:?}"),
        }
    }
}
