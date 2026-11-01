//! The parser, which also types what it parses.
//!
//! One pass, not two. C cannot be parsed without a symbol table - `a * b;` is
//! a multiplication or a declaration of a pointer depending on whether `a` is a
//! typedef name, and no amount of lookahead decides it. Since the table has to
//! be there, types are resolved while the tree is built rather than in a second
//! walk over an untyped one.
//!
//! The consequence worth stating: there is no untyped tree to inspect. Every
//! `Expr` this produces carries a `TypeId`, and conversions are explicit nodes
//! rather than something codegen works out. That is deliberate - an implicit
//! conversion decided twice, in two places, is how a compiler gets `-1 < 1u`
//! wrong.
//!
//! DECLARATORS ARE PARSED THE ONLY WAY THEY CAN BE: inside out. `int *f(void)`
//! is a function returning `int *`, and `int (*f)(void)` is a pointer to a
//! function returning `int`. The difference is a parenthesis, and the type is
//! built by recursion that hands a "what this returns/points to" down and gets
//! the finished type back up.

use std::collections::HashMap;

use super::ast::*;
use super::lex::{self, Kind, Loc, Sources, Token};
use super::pp;

pub type Error = lex::Error;

fn err(loc: Loc, m: impl Into<String>) -> Error {
    Error { loc, message: m.into() }
}

#[derive(Clone, Debug)]
enum Sym {
    Local(usize),
    Global(String, TypeId),
    Typedef(TypeId),
    EnumConst(i64, TypeId),
}

/// What a declaration's specifiers said, before the declarator is read.
#[derive(Default)]
struct Specs {
    ty: Option<TypeId>,
    is_typedef: bool,
    is_static: bool,
    is_extern: bool,
}

pub struct Parser<'a> {
    toks: Vec<Token>,
    i: usize,
    pub types: Types,
    pub unit: Unit,
    scopes: Vec<HashMap<String, Sym>>,
    tags: Vec<HashMap<String, TypeId>>,
    locals: Vec<Local>,
    src: &'a Sources,
    strings: usize,
    /// Case labels and the default, collected per switch while its body is
    /// parsed, because a `case` can be anywhere inside it.
    switch_cases: Vec<Vec<(i64, usize)>>,
    switch_default: Vec<Option<usize>>,
    labels: usize,
}

const KEYWORDS: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
    "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register",
    "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef",
    "union", "unsigned", "void", "volatile", "while", "_Bool", "_Alignof", "_Noreturn",
    "_Static_assert", "_Thread_local", "_Atomic",
];

impl<'a> Parser<'a> {
    pub fn new(toks: Vec<Token>, src: &'a Sources) -> Parser<'a> {
        // THE STREAM MUST END IN `Eof`, and this guarantees it rather than
        // trusting the caller.
        //
        // `peek` falls back to the last token when the index runs past the
        // end, so a stream without the sentinel makes `peek` return the final
        // real token forever: `done()` never becomes true, and the file-scope
        // loop spins. The preprocessor's output does not carry one - it
        // consumes the lexer's `Eof` when it stops - and the first symptom was
        // `int add(int a, int b) { return a + b; }` reporting "a declaration at
        // file scope needs a name" at the closing brace, followed by a hang on
        // the next input. An invariant one stage requires is one it should
        // establish.
        let mut toks = toks;
        let end = toks.last().map(|t| t.loc).unwrap_or(Loc::new(lex::FileId(0), 1, 1));
        if toks.last().map(|t| t.kind) != Some(Kind::Eof) {
            toks.push(Token::eof(end));
        }
        let mut p = Parser {
            toks,
            i: 0,
            types: Types::new(),
            unit: Unit::default(),
            scopes: vec![HashMap::new()],
            tags: vec![HashMap::new()],
            locals: Vec::new(),
            src,
            strings: 0,
            switch_cases: Vec::new(),
            switch_default: Vec::new(),
            labels: 0,
        };
        p.builtin_types();
        p
    }

    /// Types the compiler is expected to provide, not the library.
    ///
    /// `__builtin_va_list` is not optional: gcc's own `stdarg.h` is first on
    /// the include path and uses it unconditionally, so `#include <stdio.h>`
    /// fails on line 40 of `stdarg.h` without it. The layout is the real x86-64
    /// System V one - `__va_list_tag[1]` - and not a `void *` placeholder,
    /// because the day `va_arg` is implemented the offsets have to be right,
    /// and a placeholder that parses is how they would silently not be.
    fn builtin_types(&mut self) {
        let uint = self.types.int(IntKind::Int, false);
        let vptr = self.types.ptr(VOID);
        let r = self.types.new_record(Some("__va_list_tag".into()), false);
        let fields = vec![
            Field { name: "gp_offset".into(), ty: uint, offset: 0, bit_width: None, bit_offset: 0 },
            Field { name: "fp_offset".into(), ty: uint, offset: 4, bit_width: None, bit_offset: 0 },
            Field {
                name: "overflow_arg_area".into(),
                ty: vptr,
                offset: 8,
                bit_width: None,
                bit_offset: 0,
            },
            Field {
                name: "reg_save_area".into(),
                ty: vptr,
                offset: 16,
                bit_width: None,
                bit_offset: 0,
            },
        ];
        {
            let rec = &mut self.types.records[r];
            rec.fields = fields;
            rec.size = 24;
            rec.align = 8;
            rec.complete = true;
        }
        let tag = self.types.add(TyKind::Record(r));
        self.tags.last_mut().unwrap().insert("__va_list_tag".into(), tag);
        let va = self.types.array(tag, Some(1));
        self.declare("__builtin_va_list", Sym::Typedef(va));
    }

    // ------------------------------------------------------------- the stream

    fn peek(&self) -> &Token {
        self.toks.get(self.i).unwrap_or_else(|| self.toks.last().unwrap())
    }

    fn at(&self, n: usize) -> &Token {
        self.toks.get(self.i + n).unwrap_or_else(|| self.toks.last().unwrap())
    }

    fn here(&self) -> Loc {
        self.peek().loc
    }

    fn done(&self) -> bool {
        self.peek().kind == Kind::Eof
    }

    fn bump(&mut self) -> Token {
        let t = self.peek().clone();
        if !self.done() {
            self.i += 1;
        }
        t
    }

    fn eat(&mut self, s: &str) -> bool {
        let hit = if s.chars().next().map(|c| c.is_alphabetic() || c == '_') == Some(true) {
            self.peek().is_ident(s)
        } else {
            self.peek().is_punct(s)
        };
        if hit {
            self.i += 1;
        }
        hit
    }

    fn expect(&mut self, s: &str) -> Result<(), Error> {
        if self.eat(s) {
            return Ok(());
        }
        Err(err(self.here(), format!("expected `{s}`, found {}", self.peek())))
    }

    fn ident(&mut self) -> Result<String, Error> {
        let t = self.peek().clone();
        if t.kind != Kind::Ident || KEYWORDS.contains(&t.text.as_str()) {
            return Err(err(t.loc, format!("expected an identifier, found {t}")));
        }
        self.i += 1;
        Ok(t.text)
    }

    // -------------------------------------------------------------- scopes

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
        self.tags.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
        self.tags.pop();
    }

    fn declare(&mut self, name: &str, s: Sym) {
        self.scopes.last_mut().unwrap().insert(name.to_string(), s);
    }

    fn lookup(&self, name: &str) -> Option<&Sym> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    fn lookup_tag(&self, name: &str) -> Option<TypeId> {
        self.tags.iter().rev().find_map(|s| s.get(name)).copied()
    }

    /// A tag in the innermost scope only, which is what `struct s { ... }`
    /// inside a function must consult: an inner definition shadows an outer
    /// one, but `struct s;` followed by a use in the SAME scope is one type.
    fn lookup_tag_here(&self, name: &str) -> Option<TypeId> {
        self.tags.last().and_then(|s| s.get(name)).copied()
    }

    fn is_typename(&self, t: &Token) -> bool {
        if t.kind != Kind::Ident {
            return false;
        }
        matches!(
            t.text.as_str(),
            "void"
                | "char"
                | "short"
                | "int"
                | "long"
                | "float"
                | "double"
                | "signed"
                | "unsigned"
                | "_Bool"
                | "struct"
                | "union"
                | "enum"
                | "const"
                | "volatile"
                | "restrict"
                | "static"
                | "extern"
                | "typedef"
                | "auto"
                | "register"
                | "inline"
                | "_Noreturn"
                | "_Thread_local"
                | "_Atomic"
        ) || matches!(self.lookup(&t.text), Some(Sym::Typedef(_)))
    }

    // ------------------------------------------------------------ the unit

    pub fn translation_unit(&mut self) -> Result<(), Error> {
        while !self.done() {
            // A stray semicolon at file scope is legal and common.
            if self.eat(";") {
                continue;
            }
            if self.peek().is_ident("_Static_assert") {
                self.static_assert()?;
                continue;
            }
            self.external_declaration()?;
        }
        Ok(())
    }

    fn static_assert(&mut self) -> Result<(), Error> {
        let loc = self.here();
        self.bump();
        self.expect("(")?;
        let v = self.const_expr()?;
        let mut msg = String::new();
        if self.eat(",") {
            msg = self.peek().text.clone();
            self.bump();
        }
        self.expect(")")?;
        self.eat(";");
        if v == 0 {
            return Err(err(loc, format!("static assertion failed {msg}")));
        }
        Ok(())
    }

    fn external_declaration(&mut self) -> Result<(), Error> {
        let loc = self.here();
        let specs = self.declaration_specifiers()?;
        let base = specs.ty.unwrap_or_else(|| self.types.int_t());

        // `struct s { ... };` with no declarator declares only the tag.
        if self.eat(";") {
            return Ok(());
        }

        let mut first = true;
        loop {
            let (name, ty) = self.declarator(base)?;
            let Some(name) = name else {
                return Err(err(loc, "a declaration at file scope needs a name"));
            };

            if specs.is_typedef {
                self.declare(&name, Sym::Typedef(ty));
            } else if first && self.types.as_func(ty).is_some() && self.peek().is_punct("{") {
                self.declare(&name, Sym::Global(name.clone(), ty));
                self.function_body(name, ty, specs.is_static, loc)?;
                return Ok(());
            } else if self.types.as_func(ty).is_some() {
                self.declare(&name, Sym::Global(name.clone(), ty));
            } else {
                self.declare(&name, Sym::Global(name.clone(), ty));
                let init = if self.eat("=") {
                    self.global_initialiser(ty)?
                } else {
                    Init::None
                };
                self.unit.globals.push(Global {
                    name,
                    ty,
                    init,
                    is_static: specs.is_static,
                    is_extern: specs.is_extern,
                    loc,
                });
            }
            first = false;
            if self.eat(",") {
                continue;
            }
            self.expect(";")?;
            return Ok(());
        }
    }

    fn function_body(
        &mut self,
        name: String,
        ty: TypeId,
        is_static: bool,
        loc: Loc,
    ) -> Result<(), Error> {
        self.locals.clear();
        self.push_scope();
        let params = self.types.as_func(ty).map(|f| f.params.clone()).unwrap_or_default();
        for p in &params {
            let pname = p.name.clone().unwrap_or_else(|| "<unnamed>".into());
            // A parameter of array type IS a pointer - C11 6.7.6.3p7. Not
            // decaying it here makes `void f(int a[10])` allocate 40 bytes of
            // frame and then index the wrong thing.
            let pty = self.types.decay(p.ty);
            let idx = self.locals.len();
            self.locals.push(Local { name: pname.clone(), ty: pty, offset: 0, is_param: true });
            self.declare(&pname, Sym::Local(idx));
        }
        let nparams = self.locals.len();
        let body = self.compound_statement()?;
        self.pop_scope();
        self.unit.functions.push(Function {
            name,
            ty,
            locals: std::mem::take(&mut self.locals),
            params: nparams,
            body,
            is_static,
            stack_size: 0,
            loc,
        });
        Ok(())
    }

    // ------------------------------------------------------- specifiers

    fn declaration_specifiers(&mut self) -> Result<Specs, Error> {
        let mut s = Specs::default();
        // Counts rather than flags, because `long long` is a distinct type and
        // `long long long` is an error that must be caught rather than
        // silently treated as `long long`.
        let mut longs = 0;
        let mut shorts = 0;
        let mut signed: Option<bool> = None;
        let mut base: Option<&'static str> = None;
        let mut named: Option<TypeId> = None;
        let start = self.here();

        loop {
            let t = self.peek().clone();
            if t.kind != Kind::Ident {
                break;
            }
            match t.text.as_str() {
                "typedef" => {
                    s.is_typedef = true;
                    self.bump();
                }
                "static" => {
                    s.is_static = true;
                    self.bump();
                }
                "extern" => {
                    s.is_extern = true;
                    self.bump();
                }
                // Accepted and carried no further: none of them changes the
                // layout or the arithmetic, and `const` as a type qualifier is
                // a checking feature this compiler does not yet have. Silently
                // ignoring one that DID change the result would be a defect,
                // so the list is explicit rather than a catch-all.
                "auto" | "register" | "const" | "volatile" | "restrict" | "inline"
                | "_Noreturn" | "_Thread_local" => {
                    self.bump();
                }
                // `_Atomic` has two spellings. As a QUALIFIER it precedes a
                // type - `typedef _Atomic _Bool atomic_bool;`, which is
                // line 40 of gcc's stdatomic.h and stopped 41 of libuv's 62
                // units. As a SPECIFIER it takes the type in parentheses -
                // `_Atomic(int) x;`.
                //
                // Both are accepted and the atomicity is DROPPED, which is
                // honest only because this compiler generates no threaded
                // code yet: there is nothing for an atomic operation to race
                // with. The moment it does, this has to become a real
                // qualifier rather than a silent no-op, and that is why it is
                // written down here instead of folded into the list above.
                "_Atomic" => {
                    self.bump();
                    if self.peek().is_punct("(") {
                        if named.is_some() || base.is_some() {
                            return Err(err(t.loc, "two type names in one declaration"));
                        }
                        self.bump();
                        named = Some(self.type_name()?);
                        self.expect(")")?;
                    }
                }
                "void" | "char" | "int" | "float" | "double" | "_Bool" => {
                    if base.is_some() || named.is_some() {
                        return Err(err(t.loc, format!("two type names in one declaration: {t}")));
                    }
                    base = Some(match t.text.as_str() {
                        "void" => "void",
                        "char" => "char",
                        "int" => "int",
                        "float" => "float",
                        "double" => "double",
                        _ => "_Bool",
                    });
                    self.bump();
                }
                "short" => {
                    shorts += 1;
                    self.bump();
                }
                "long" => {
                    longs += 1;
                    self.bump();
                }
                "signed" => {
                    signed = Some(true);
                    self.bump();
                }
                "unsigned" => {
                    signed = Some(false);
                    self.bump();
                }
                "struct" | "union" => {
                    if named.is_some() || base.is_some() {
                        return Err(err(t.loc, "two type names in one declaration"));
                    }
                    named = Some(self.record_specifier()?);
                }
                "enum" => {
                    if named.is_some() || base.is_some() {
                        return Err(err(t.loc, "two type names in one declaration"));
                    }
                    named = Some(self.enum_specifier()?);
                }
                _ => {
                    // A typedef name is a specifier, but only if no other type
                    // has been named: in `unsigned x;` where `x` is a typedef,
                    // `x` is the declarator.
                    if named.is_none()
                        && base.is_none()
                        && longs == 0
                        && shorts == 0
                        && signed.is_none()
                    {
                        if let Some(Sym::Typedef(id)) = self.lookup(&t.text) {
                            named = Some(*id);
                            self.bump();
                            continue;
                        }
                    }
                    break;
                }
            }
        }

        if longs > 2 {
            return Err(err(start, "`long long long` is not a type"));
        }
        if shorts > 1 {
            return Err(err(start, "`short short` is not a type"));
        }
        if let Some(id) = named {
            if longs > 0 || shorts > 0 || signed.is_some() {
                return Err(err(start, "a named type cannot also be long, short or signed"));
            }
            s.ty = Some(id);
            return Ok(s);
        }

        let sgn = signed.unwrap_or(true);
        s.ty = Some(match base {
            Some("void") => VOID,
            Some("_Bool") => self.types.int(IntKind::Bool, false),
            Some("char") => self.types.int(IntKind::Char, signed.unwrap_or(true)),
            Some("float") => self.types.float(4),
            // `long double` is mapped to double. Recorded in ast.rs as a
            // narrowing rather than pretended away.
            Some("double") => self.types.float(8),
            Some("int") | None => {
                if longs == 2 {
                    self.types.int(IntKind::LongLong, sgn)
                } else if longs == 1 {
                    self.types.int(IntKind::Long, sgn)
                } else if shorts == 1 {
                    self.types.int(IntKind::Short, sgn)
                } else if base.is_none() && signed.is_none() {
                    // No specifier at all: this is not a declaration.
                    return Ok(Specs { ty: None, ..s });
                } else {
                    self.types.int(IntKind::Int, sgn)
                }
            }
            _ => unreachable!(),
        });
        Ok(s)
    }

    fn record_specifier(&mut self) -> Result<TypeId, Error> {
        let kw = self.bump();
        let is_union = kw.text == "union";
        let name = if self.peek().kind == Kind::Ident && !self.is_typename(self.peek()) {
            Some(self.ident()?)
        } else if self.peek().kind == Kind::Ident && !self.peek().is_punct("{") {
            // A tag may be spelled the same as a typedef name; the tag
            // namespace is separate - C11 6.2.3.
            Some(self.bump().text)
        } else {
            None
        };

        if !self.peek().is_punct("{") {
            // A use, not a definition. `struct s *p;` with no definition in
            // sight is legal, and the type must be the SAME one a later
            // definition completes.
            let Some(n) = name else {
                return Err(err(kw.loc, "a struct or union needs a tag or a body"));
            };
            if let Some(id) = self.lookup_tag(&n) {
                return Ok(id);
            }
            let r = self.types.new_record(Some(n.clone()), is_union);
            let id = self.types.add(TyKind::Record(r));
            self.tags.last_mut().unwrap().insert(n, id);
            return Ok(id);
        }

        // A definition. If this scope already has an incomplete tag of the
        // same name, complete THAT one rather than making a second type -
        // otherwise `struct node { struct node *next; };` ends up with two.
        let id = match name.as_ref().and_then(|n| self.lookup_tag_here(n)) {
            Some(existing) => existing,
            None => {
                let r = self.types.new_record(name.clone(), is_union);
                let id = self.types.add(TyKind::Record(r));
                if let Some(n) = &name {
                    self.tags.last_mut().unwrap().insert(n.clone(), id);
                }
                id
            }
        };
        let TyKind::Record(r) = *self.types.kind(id) else {
            return Err(err(kw.loc, "tag redeclared as a different kind of type"));
        };

        self.expect("{")?;
        let mut fields: Vec<Field> = Vec::new();
        while !self.eat("}") {
            if self.done() {
                return Err(err(kw.loc, "unterminated struct or union body"));
            }
            if self.eat(";") {
                continue;
            }
            if self.peek().is_ident("_Static_assert") {
                self.static_assert()?;
                continue;
            }
            let specs = self.declaration_specifiers()?;
            let fbase = specs
                .ty
                .ok_or_else(|| err(self.here(), "a member needs a type"))?;
            if self.eat(";") {
                // An anonymous struct or union member - a GNU/C11 feature real
                // headers use. Its fields are spliced in at this offset.
                if let TyKind::Record(inner) = *self.types.kind(fbase) {
                    let inner_fields = self.types.records[inner].fields.clone();
                    for f in inner_fields {
                        fields.push(f);
                    }
                }
                continue;
            }
            loop {
                let (fname, fty) = self.declarator(fbase)?;
                let bits = if self.eat(":") {
                    Some(self.const_expr()? as u32)
                } else {
                    None
                };
                let fname = fname.unwrap_or_default();
                fields.push(Field {
                    name: fname,
                    ty: fty,
                    offset: 0,
                    bit_width: bits,
                    bit_offset: 0,
                });
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(";")?;
        }

        self.layout(r, fields, is_union);
        Ok(id)
    }

    /// System V struct layout: each member at the next offset satisfying its
    /// alignment, the whole padded to its own alignment. Bit-fields are packed
    /// into the current storage unit until it cannot hold the next one.
    fn layout(&mut self, r: usize, fields: Vec<Field>, is_union: bool) {
        let mut offset: u64 = 0;
        let mut align: u64 = 1;
        let mut bit_unit_start: u64 = 0;
        let mut bits_used: u32 = 0;
        let mut out: Vec<Field> = Vec::with_capacity(fields.len());

        for mut f in fields {
            let fsize = self.types.size_of(f.ty);
            let falign = self.types.align_of(f.ty);
            align = align.max(falign);

            match f.bit_width {
                Some(w) => {
                    let unit_bits = (fsize * 8) as u32;
                    if w == 0 {
                        // A zero-width bit-field ends the current unit and
                        // declares nothing.
                        bits_used = unit_bits;
                        continue;
                    }
                    if bits_used == 0 || bits_used + w > unit_bits {
                        bit_unit_start = align_to(offset, falign);
                        bits_used = 0;
                    }
                    f.offset = bit_unit_start;
                    f.bit_offset = bits_used;
                    bits_used += w;
                    if !is_union {
                        offset = bit_unit_start + fsize;
                    }
                }
                None => {
                    bits_used = 0;
                    if is_union {
                        f.offset = 0;
                    } else {
                        f.offset = align_to(offset, falign);
                        offset = f.offset + fsize;
                    }
                }
            }
            if is_union {
                offset = offset.max(fsize);
            }
            out.push(f);
        }

        let rec = &mut self.types.records[r];
        rec.fields = out;
        rec.align = align;
        rec.size = align_to(offset, align);
        rec.complete = true;
    }

    fn enum_specifier(&mut self) -> Result<TypeId, Error> {
        let kw = self.bump();
        let name = if self.peek().kind == Kind::Ident && !self.peek().is_punct("{") {
            Some(self.bump().text)
        } else {
            None
        };
        if !self.peek().is_punct("{") {
            let Some(n) = name else {
                return Err(err(kw.loc, "an enum needs a tag or a body"));
            };
            if let Some(id) = self.lookup_tag(&n) {
                return Ok(id);
            }
            let e = self.types.new_enum(Some(n.clone()));
            let id = self.types.add(TyKind::Enum(e));
            self.tags.last_mut().unwrap().insert(n, id);
            return Ok(id);
        }

        let e = self.types.new_enum(name.clone());
        let id = self.types.add(TyKind::Enum(e));
        if let Some(n) = &name {
            self.tags.last_mut().unwrap().insert(n.clone(), id);
        }
        self.expect("{")?;
        let mut next = 0i64;
        while !self.eat("}") {
            if self.done() {
                return Err(err(kw.loc, "unterminated enum body"));
            }
            let cname = self.ident()?;
            if self.eat("=") {
                next = self.const_expr()?;
            }
            self.types.enums[e].values.push((cname.clone(), next));
            // An enumerator is a constant in the ENCLOSING scope, not inside
            // the enum - which is why `UV_HANDLE_CLOSING` is reachable without
            // naming the enum, and 017's silent defect.
            self.declare(&cname, Sym::EnumConst(next, id));
            next += 1;
            if !self.eat(",") {
                if self.eat("}") {
                    break;
                }
                return Err(err(self.here(), format!("expected `,` or `}}` in enum, found {}", self.peek())));
            }
        }
        self.types.enums[e].complete = true;
        Ok(id)
    }

    // ------------------------------------------------------- declarators

    /// `*`, then the direct declarator. Returns the name, if any, and the type
    /// built from the inside out.
    fn declarator(&mut self, base: TypeId) -> Result<(Option<String>, TypeId), Error> {
        let mut ty = base;
        while self.eat("*") {
            ty = self.types.ptr(ty);
            // Qualifiers after a `*` belong to the pointer, and none of them
            // changes anything this compiler does yet.
            while self.eat("const") || self.eat("volatile") || self.eat("restrict") {}
        }
        self.direct_declarator(ty)
    }

    fn direct_declarator(&mut self, ty: TypeId) -> Result<(Option<String>, TypeId), Error> {
        // `int (*f)(void)` - the parenthesised declarator. The suffixes AFTER
        // the group apply to what the group returns, so the group has to be
        // re-parsed once that is known. Recording the position and coming back
        // is how every C parser does this, and the alternative is a type
        // representation with a hole in it.
        // A `(` here is a GROUP only if what follows could start a declarator.
        // `int (*fp)(int)` is a group; `int (int)` is an abstract function
        // type whose parameter list starts immediately, and `int ()` likewise.
        if self.peek().is_punct("(")
            && !self.at(1).is_punct(")")
            && !self.is_typename(self.at(1))
        {
            // TWO PASSES OVER THE GROUP, and there is no way round it.
            //
            // The suffixes AFTER the group say what the group's declarator
            // wraps: in `int (*fp)(int, int)` the `(int, int)` makes "function
            // returning int", and only then does `*fp` make "pointer to that".
            // So the group is skipped with a throwaway type to find where it
            // ends, the suffixes are read, and the group is parsed again with
            // the real type.
            //
            // A first version tried to do it in one pass with saved indices
            // and got `int (*fp)(int, int)` wrong in a way that left the
            // parser inside a function body believing it was at file scope -
            // reported as "a declaration at file scope needs a name" pointing
            // at the closing brace, twenty lines from the cause.
            let group = self.i;
            self.bump();
            let _ = self.declarator(VOID)?;
            self.expect(")")?;
            let wrapped = self.declarator_suffixes(ty)?;
            let after = self.i;

            self.i = group + 1;
            let (name, built) = self.declarator(wrapped)?;
            self.expect(")")?;
            self.i = after;
            return Ok((name, built));
        }

        let name = if self.peek().kind == Kind::Ident && !KEYWORDS.contains(&self.peek().text.as_str())
        {
            Some(self.bump().text)
        } else {
            None
        };
        let ty = self.declarator_suffixes(ty)?;
        Ok((name, ty))
    }

    /// `[n]` and `(params)`, applied right to left so that `int a[2][3]` is an
    /// array of 2 arrays of 3.
    fn declarator_suffixes(&mut self, ty: TypeId) -> Result<TypeId, Error> {
        if self.peek().is_punct("[") {
            self.bump();
            // `static` and qualifiers inside an array parameter's brackets.
            while self.eat("static") || self.eat("const") || self.eat("volatile")
                || self.eat("restrict")
            {}
            let n = if self.peek().is_punct("]") {
                None
            } else {
                Some(self.const_expr()? as u64)
            };
            self.expect("]")?;
            let of = self.declarator_suffixes(ty)?;
            return Ok(self.types.array(of, n));
        }
        if self.peek().is_punct("(") {
            self.bump();
            let (params, variadic, has_proto) = self.parameter_list()?;
            self.expect(")")?;
            let ret = self.declarator_suffixes(ty)?;
            return Ok(self.types.add(TyKind::Func(FuncTy { ret, params, variadic, has_proto })));
        }
        Ok(ty)
    }

    fn parameter_list(&mut self) -> Result<(Vec<Param>, bool, bool), Error> {
        if self.peek().is_punct(")") {
            // `f()` - no prototype, which is not `f(void)`.
            return Ok((Vec::new(), false, false));
        }
        if self.peek().is_ident("void") && self.at(1).is_punct(")") {
            self.bump();
            return Ok((Vec::new(), false, true));
        }
        let mut params = Vec::new();
        let mut variadic = false;
        loop {
            if self.eat("...") {
                variadic = true;
                break;
            }
            let specs = self.declaration_specifiers()?;
            let base = specs.ty.unwrap_or_else(|| self.types.int_t());
            let (name, ty) = self.declarator(base)?;
            params.push(Param { name, ty });
            if !self.eat(",") {
                break;
            }
        }
        Ok((params, variadic, true))
    }

    /// A type with no declarator name: `sizeof(int *)`, `(char *)x`.
    fn type_name(&mut self) -> Result<TypeId, Error> {
        let specs = self.declaration_specifiers()?;
        let base = specs.ty.ok_or_else(|| err(self.here(), "expected a type"))?;
        let (_, ty) = self.declarator(base)?;
        Ok(ty)
    }

    // ---------------------------------------------------------- statements

    fn compound_statement(&mut self) -> Result<Vec<Stmt>, Error> {
        self.expect("{")?;
        self.push_scope();
        let mut out = Vec::new();
        while !self.eat("}") {
            if self.done() {
                self.pop_scope();
                return Err(err(self.here(), "unterminated block"));
            }
            out.push(self.block_item()?);
        }
        self.pop_scope();
        Ok(out)
    }

    fn block_item(&mut self) -> Result<Stmt, Error> {
        if self.peek().is_ident("_Static_assert") {
            self.static_assert()?;
            return Ok(Stmt::Nothing);
        }
        // A declaration, if the first token can start one and it is not a
        // label. `x : ;` where x is a typedef is not valid C, so a following
        // `:` settles it.
        if self.is_typename(self.peek()) && !self.at(1).is_punct(":") {
            return self.local_declaration();
        }
        self.statement()
    }

    fn local_declaration(&mut self) -> Result<Stmt, Error> {
        let specs = self.declaration_specifiers()?;
        let base = specs.ty.unwrap_or_else(|| self.types.int_t());
        if self.eat(";") {
            return Ok(Stmt::Nothing);
        }
        let mut stmts = Vec::new();
        loop {
            let loc = self.here();
            let (name, ty) = self.declarator(base)?;
            let Some(name) = name else {
                return Err(err(loc, "a declaration needs a name"));
            };
            if specs.is_typedef {
                self.declare(&name, Sym::Typedef(ty));
            } else if specs.is_extern || self.types.as_func(ty).is_some() {
                // An extern or a function declared inside a function refers to
                // a global; it does not make a local.
                self.declare(&name, Sym::Global(name.clone(), ty));
            } else if specs.is_static {
                // A function-static has static storage but local scope. Named
                // uniquely so two functions' statics cannot collide.
                let label = format!("{}.{}", name, self.unit.globals.len());
                let init = if self.eat("=") {
                    self.global_initialiser(ty)?
                } else {
                    Init::None
                };
                self.unit.globals.push(Global {
                    name: label.clone(),
                    ty,
                    init,
                    is_static: true,
                    is_extern: false,
                    loc,
                });
                self.declare(&name, Sym::Global(label, ty));
            } else {
                let idx = self.locals.len();
                self.locals.push(Local { name: name.clone(), ty, offset: 0, is_param: false });
                self.declare(&name, Sym::Local(idx));
                if self.eat("=") {
                    stmts.extend(self.local_initialiser(idx, ty, loc)?);
                }
            }
            if !self.eat(",") {
                break;
            }
        }
        self.expect(";")?;
        Ok(if stmts.len() == 1 {
            stmts.pop().unwrap()
        } else {
            Stmt::Block(stmts)
        })
    }

    fn statement(&mut self) -> Result<Stmt, Error> {
        let loc = self.here();
        if self.peek().is_punct("{") {
            return Ok(Stmt::Block(self.compound_statement()?));
        }
        if self.eat(";") {
            return Ok(Stmt::Nothing);
        }
        if self.eat("return") {
            if self.eat(";") {
                return Ok(Stmt::Return(None));
            }
            let e = self.expression()?;
            let e = self.rvalue(e);
            self.expect(";")?;
            return Ok(Stmt::Return(Some(e)));
        }
        if self.eat("if") {
            self.expect("(")?;
            let c = self.expression()?;
            let c = self.rvalue(c);
            self.expect(")")?;
            let then = Box::new(self.statement()?);
            let els = if self.eat("else") {
                Some(Box::new(self.statement()?))
            } else {
                None
            };
            return Ok(Stmt::If(c, then, els));
        }
        if self.eat("while") {
            self.expect("(")?;
            let c = self.expression()?;
            let c = self.rvalue(c);
            self.expect(")")?;
            return Ok(Stmt::While(c, Box::new(self.statement()?)));
        }
        if self.eat("do") {
            let body = Box::new(self.statement()?);
            self.expect("while")?;
            self.expect("(")?;
            let c = self.expression()?;
            let c = self.rvalue(c);
            self.expect(")")?;
            self.expect(";")?;
            return Ok(Stmt::DoWhile(body, c));
        }
        if self.eat("for") {
            self.expect("(")?;
            // A declaration in the init clause scopes to the loop.
            self.push_scope();
            let init = if self.eat(";") {
                None
            } else if self.is_typename(self.peek()) {
                Some(Box::new(self.local_declaration()?))
            } else {
                let e = self.expression()?;
                self.expect(";")?;
                Some(Box::new(Stmt::Expr(e)))
            };
            let cond = if self.peek().is_punct(";") {
                None
            } else {
                let c = self.expression()?;
                Some(self.rvalue(c))
            };
            self.expect(";")?;
            let step = if self.peek().is_punct(")") {
                None
            } else {
                Some(self.expression()?)
            };
            self.expect(")")?;
            let body = Box::new(self.statement()?);
            self.pop_scope();
            return Ok(Stmt::For(init, cond, step, body));
        }
        if self.eat("switch") {
            self.expect("(")?;
            let c = self.expression()?;
            let c = self.rvalue(c);
            self.expect(")")?;
            self.switch_cases.push(Vec::new());
            self.switch_default.push(None);
            let body = Box::new(self.statement()?);
            let cases = self.switch_cases.pop().unwrap();
            let dflt = self.switch_default.pop().unwrap();
            return Ok(Stmt::Switch(c, body, cases, dflt));
        }
        if self.eat("case") {
            if self.switch_cases.is_empty() {
                return Err(err(loc, "`case` outside a switch"));
            }
            let v = self.const_expr()?;
            // The GNU case range `case 1 ... 5:`, which real code uses.
            let hi = if self.eat("...") { self.const_expr()? } else { v };
            self.expect(":")?;
            let id = self.new_label();
            let last = self.switch_cases.len() - 1;
            if hi < v {
                return Err(err(loc, "an empty case range"));
            }
            if hi - v > 4096 {
                return Err(err(loc, "a case range of more than 4096 values"));
            }
            for k in v..=hi {
                if self.switch_cases[last].iter().any(|(x, _)| *x == k) {
                    return Err(err(loc, format!("duplicate case value {k}")));
                }
                self.switch_cases[last].push((k, id));
            }
            return Ok(Stmt::Case(id, Box::new(self.statement()?)));
        }
        if self.eat("default") {
            if self.switch_default.is_empty() {
                return Err(err(loc, "`default` outside a switch"));
            }
            self.expect(":")?;
            let id = self.new_label();
            let last = self.switch_default.len() - 1;
            if self.switch_default[last].is_some() {
                return Err(err(loc, "two `default` labels in one switch"));
            }
            self.switch_default[last] = Some(id);
            return Ok(Stmt::Default(id, Box::new(self.statement()?)));
        }
        if self.eat("break") {
            self.expect(";")?;
            return Ok(Stmt::Break);
        }
        if self.eat("continue") {
            self.expect(";")?;
            return Ok(Stmt::Continue);
        }
        if self.eat("goto") {
            let name = self.ident()?;
            self.expect(";")?;
            return Ok(Stmt::Goto(name));
        }
        // A label: an identifier followed by a colon.
        if self.peek().kind == Kind::Ident
            && !KEYWORDS.contains(&self.peek().text.as_str())
            && self.at(1).is_punct(":")
        {
            let name = self.bump().text;
            self.bump();
            return Ok(Stmt::Label(name, Box::new(self.statement()?)));
        }
        let e = self.expression()?;
        self.expect(";")?;
        Ok(Stmt::Expr(e))
    }

    fn new_label(&mut self) -> usize {
        self.labels += 1;
        self.labels
    }

    // --------------------------------------------------------- expressions

    pub fn expression(&mut self) -> Result<Expr, Error> {
        let mut e = self.assignment()?;
        while self.peek().is_punct(",") {
            let loc = self.bump().loc;
            let r = self.assignment()?;
            let ty = r.ty;
            e = Expr { kind: ExprKind::Comma(Box::new(e), Box::new(r)), ty, loc };
        }
        Ok(e)
    }

    fn assignment(&mut self) -> Result<Expr, Error> {
        let lhs = self.conditional()?;
        let loc = self.here();
        if self.eat("=") {
            let rhs = self.assignment()?;
            let rhs = self.rvalue(rhs);
            return self.make_assign(lhs, rhs, loc);
        }
        // The compound assignments. `a += b` is `a = a + b` with `a` evaluated
        // once, and this compiler relies on `a` being a simple place for that
        // to be true - which it is for everything except a call returning a
        // struct, and that is refused rather than silently evaluated twice.
        for (op, bop) in [
            ("+=", BinOp::Add),
            ("-=", BinOp::Sub),
            ("*=", BinOp::Mul),
            ("/=", BinOp::Div),
            ("%=", BinOp::Rem),
            ("<<=", BinOp::Shl),
            (">>=", BinOp::Shr),
            ("&=", BinOp::And),
            ("|=", BinOp::Or),
            ("^=", BinOp::Xor),
        ] {
            if self.eat(op) {
                let rhs = self.assignment()?;
                let rhs = self.rvalue(rhs);
                let cur = self.rvalue(lhs.clone());
                let combined = self.make_binary(bop, cur, rhs, loc)?;
                return self.make_assign(lhs, combined, loc);
            }
        }
        Ok(lhs)
    }

    fn conditional(&mut self) -> Result<Expr, Error> {
        let c = self.binary(0)?;
        if !self.peek().is_punct("?") {
            return Ok(c);
        }
        let loc = self.bump().loc;
        let c = self.rvalue(c);
        let a = self.expression()?;
        let a = self.rvalue(a);
        self.expect(":")?;
        let b = self.conditional()?;
        let b = self.rvalue(b);
        let ty = if self.types.is_arithmetic(a.ty) && self.types.is_arithmetic(b.ty) {
            self.usual_arithmetic(a.ty, b.ty)
        } else if self.types.is_void(a.ty) || self.types.is_void(b.ty) {
            VOID
        } else {
            a.ty
        };
        let a = self.convert(a, ty);
        let b = self.convert(b, ty);
        Ok(Expr {
            kind: ExprKind::Cond(Box::new(c), Box::new(a), Box::new(b)),
            ty,
            loc,
        })
    }

    fn binary(&mut self, min: u8) -> Result<Expr, Error> {
        let mut lhs = self.unary()?;
        loop {
            let t = self.peek().clone();
            if t.kind != Kind::Punct {
                break;
            }
            let (prec, op) = match t.text.as_str() {
                "||" => (1, BinOp::LogOr),
                "&&" => (2, BinOp::LogAnd),
                "|" => (3, BinOp::Or),
                "^" => (4, BinOp::Xor),
                "&" => (5, BinOp::And),
                "==" => (6, BinOp::Eq),
                "!=" => (6, BinOp::Ne),
                "<" => (7, BinOp::Lt),
                "<=" => (7, BinOp::Le),
                ">" => (7, BinOp::Gt),
                ">=" => (7, BinOp::Ge),
                "<<" => (8, BinOp::Shl),
                ">>" => (8, BinOp::Shr),
                "+" => (9, BinOp::Add),
                "-" => (9, BinOp::Sub),
                "*" => (10, BinOp::Mul),
                "/" => (10, BinOp::Div),
                "%" => (10, BinOp::Rem),
                _ => break,
            };
            if prec < min {
                break;
            }
            self.bump();
            let rhs = self.binary(prec + 1)?;
            let l = self.rvalue(lhs);
            let r = self.rvalue(rhs);
            lhs = self.make_binary(op, l, r, t.loc)?;
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, Error> {
        let loc = self.here();
        if self.eat("+") {
            let e = self.unary()?;
            let e = self.rvalue(e);
            return Ok(self.promote(e));
        }
        if self.eat("-") {
            let e = self.unary()?;
            let e = self.rvalue(e);
            let e = self.promote(e);
            let ty = e.ty;
            return Ok(Expr { kind: ExprKind::Unary(UnOp::Neg, Box::new(e)), ty, loc });
        }
        if self.eat("!") {
            let e = self.unary()?;
            let e = self.rvalue(e);
            let ty = self.types.int_t();
            return Ok(Expr { kind: ExprKind::Unary(UnOp::Not, Box::new(e)), ty, loc });
        }
        if self.eat("~") {
            let e = self.unary()?;
            let e = self.rvalue(e);
            let e = self.promote(e);
            let ty = e.ty;
            return Ok(Expr { kind: ExprKind::Unary(UnOp::BitNot, Box::new(e)), ty, loc });
        }
        if self.eat("&") {
            let e = self.unary()?;
            return self.address_of(e, loc);
        }
        if self.eat("*") {
            let e = self.unary()?;
            let e = self.rvalue(e);
            let Some(t) = self.types.target(e.ty) else {
                return Err(err(loc, format!("cannot dereference {}", self.types.name_of(e.ty))));
            };
            return Ok(Expr { kind: ExprKind::Deref(Box::new(e)), ty: t, loc });
        }
        if self.peek().is_punct("++") || self.peek().is_punct("--") {
            let delta = if self.bump().text == "++" { 1 } else { -1 };
            let place = self.unary()?;
            let cur = self.rvalue(place.clone());
            let one = Expr {
                kind: ExprKind::Int(delta),
                ty: self.types.int_t(),
                loc,
            };
            let sum = self.make_binary(BinOp::Add, cur, one, loc)?;
            return self.make_assign(place, sum, loc);
        }
        if self.peek().is_ident("sizeof") {
            self.bump();
            // `sizeof(type)` and `sizeof expr` are different grammars, and the
            // parenthesised form is only a type if what follows is one.
            if self.peek().is_punct("(") && self.is_typename(self.at(1)) {
                self.bump();
                let ty = self.type_name()?;
                self.expect(")")?;
                let n = self.types.size_of(ty) as i64;
                let ut = self.types.int(IntKind::Long, false);
                return Ok(Expr { kind: ExprKind::Int(n), ty: ut, loc });
            }
            let e = self.unary()?;
            let n = self.types.size_of(e.ty) as i64;
            let ut = self.types.int(IntKind::Long, false);
            return Ok(Expr { kind: ExprKind::Int(n), ty: ut, loc });
        }
        if self.peek().is_ident("_Alignof") {
            self.bump();
            self.expect("(")?;
            let ty = self.type_name()?;
            self.expect(")")?;
            let n = self.types.align_of(ty) as i64;
            let ut = self.types.int(IntKind::Long, false);
            return Ok(Expr { kind: ExprKind::Int(n), ty: ut, loc });
        }
        // A cast.
        if self.peek().is_punct("(") && self.is_typename(self.at(1)) {
            self.bump();
            let ty = self.type_name()?;
            self.expect(")")?;
            let e = self.unary()?;
            let e = self.rvalue(e);
            return Ok(self.cast(e, ty));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr, Error> {
        let mut e = self.primary()?;
        loop {
            let loc = self.here();
            if self.eat("(") {
                let callee = self.rvalue(e);
                let fty = match self.types.target(callee.ty) {
                    Some(t) if self.types.as_func(t).is_some() => t,
                    _ => {
                        if self.types.as_func(callee.ty).is_some() {
                            callee.ty
                        } else {
                            return Err(err(
                                loc,
                                format!("{} is not a function", self.types.name_of(callee.ty)),
                            ));
                        }
                    }
                };
                let f = self.types.as_func(fty).cloned().unwrap();
                let mut args = Vec::new();
                if !self.peek().is_punct(")") {
                    loop {
                        let a = self.assignment()?;
                        let a = self.rvalue(a);
                        args.push(a);
                        if !self.eat(",") {
                            break;
                        }
                    }
                }
                self.expect(")")?;
                if f.has_proto {
                    if args.len() < f.params.len() || (!f.variadic && args.len() > f.params.len()) {
                        return Err(err(
                            loc,
                            format!(
                                "this call passes {} argument{}, the declaration takes {}{}",
                                args.len(),
                                if args.len() == 1 { "" } else { "s" },
                                f.params.len(),
                                if f.variadic { " or more" } else { "" }
                            ),
                        ));
                    }
                    for (k, p) in f.params.iter().enumerate() {
                        let want = self.types.decay(p.ty);
                        args[k] = self.convert(args[k].clone(), want);
                    }
                }
                // A variadic argument is promoted: `printf("%d", c)` must pass
                // an int, and a float must be passed as a double.
                for k in f.params.len()..args.len() {
                    let a = args[k].clone();
                    args[k] = if self.types.is_float(a.ty) {
                        let d = self.types.float(8);
                        self.convert(a, d)
                    } else {
                        self.promote(a)
                    };
                }
                let ret = f.ret;
                e = Expr { kind: ExprKind::Call(Box::new(callee), args), ty: ret, loc };
                continue;
            }
            if self.eat("[") {
                let idx = self.expression()?;
                let idx = self.rvalue(idx);
                self.expect("]")?;
                let base = self.rvalue(e);
                // `a[i]` is `*(a + i)`, including when `a` is the integer -
                // `3[a]` is legal C and falls out of this for free.
                let sum = self.make_binary(BinOp::Add, base, idx, loc)?;
                let Some(t) = self.types.target(sum.ty) else {
                    return Err(err(loc, "subscripted value is not a pointer or array"));
                };
                e = Expr { kind: ExprKind::Deref(Box::new(sum)), ty: t, loc };
                continue;
            }
            if self.eat(".") {
                let name = self.ident()?;
                e = self.member(e, &name, loc)?;
                continue;
            }
            if self.eat("->") {
                let name = self.ident()?;
                let p = self.rvalue(e);
                let Some(t) = self.types.target(p.ty) else {
                    return Err(err(loc, "`->` on something that is not a pointer"));
                };
                let deref = Expr { kind: ExprKind::Deref(Box::new(p)), ty: t, loc };
                e = self.member(deref, &name, loc)?;
                continue;
            }
            if self.peek().is_punct("++") || self.peek().is_punct("--") {
                let delta = if self.bump().text == "++" { 1 } else { -1 };
                let ty = e.ty;
                e = Expr { kind: ExprKind::PostIncDec(Box::new(e), delta), ty, loc };
                continue;
            }
            return Ok(e);
        }
    }

    fn member(&mut self, base: Expr, name: &str, loc: Loc) -> Result<Expr, Error> {
        let TyKind::Record(r) = *self.types.kind(base.ty) else {
            return Err(err(
                loc,
                format!("{} has no members", self.types.name_of(base.ty)),
            ));
        };
        if !self.types.records[r].complete {
            return Err(err(loc, format!("{} is incomplete", self.types.name_of(base.ty))));
        }
        let Some(idx) = self.types.records[r].fields.iter().position(|f| f.name == name) else {
            return Err(err(
                loc,
                format!("{} has no member named `{}`", self.types.name_of(base.ty), name),
            ));
        };
        let ty = self.types.records[r].fields[idx].ty;
        Ok(Expr { kind: ExprKind::Member(Box::new(base), idx), ty, loc })
    }

    fn primary(&mut self) -> Result<Expr, Error> {
        let t = self.peek().clone();
        if t.is_punct("(") {
            self.bump();
            let e = self.expression()?;
            self.expect(")")?;
            return Ok(e);
        }
        match t.kind {
            Kind::Number => {
                self.bump();
                if t.text.contains('.')
                    || (!t.text.starts_with("0x")
                        && !t.text.starts_with("0X")
                        && (t.text.contains('e') || t.text.contains('E')))
                {
                    let body: String = t
                        .text
                        .trim_end_matches(|c| matches!(c, 'f' | 'F' | 'l' | 'L'))
                        .to_string();
                    let v: f64 = body
                        .parse()
                        .map_err(|_| err(t.loc, format!("`{}` is not a number", t.text)))?;
                    let is_f = t.text.ends_with('f') || t.text.ends_with('F');
                    let ty = self.types.float(if is_f { 4 } else { 8 });
                    return Ok(Expr { kind: ExprKind::Float(v), ty, loc: t.loc });
                }
                let v = pp::parse_int(&t.text)
                    .ok_or_else(|| err(t.loc, format!("`{}` is not an integer", t.text)))?;
                let lower = t.text.to_ascii_lowercase();
                let unsigned = lower.contains('u');
                let long = lower.contains('l') || v > i32::MAX as i64 || v < i32::MIN as i64;
                let ty = if long {
                    self.types.int(IntKind::Long, !unsigned)
                } else {
                    self.types.int(IntKind::Int, !unsigned)
                };
                return Ok(Expr { kind: ExprKind::Int(v), ty, loc: t.loc });
            }
            Kind::Char => {
                self.bump();
                let v = pp::char_value(&t.text)
                    .ok_or_else(|| err(t.loc, "unsupported character constant"))?;
                let ty = self.types.int_t();
                return Ok(Expr { kind: ExprKind::Int(v), ty, loc: t.loc });
            }
            Kind::Str => {
                // Adjacent literals concatenate - C11 5.1.1.2 phase 6.
                let mut bytes = Vec::new();
                while self.peek().kind == Kind::Str {
                    let s = self.bump();
                    bytes.extend(string_bytes(&s.text));
                }
                bytes.push(0);
                let n = bytes.len() as u64;
                let label = format!(".Lstr{}", self.strings);
                self.strings += 1;
                self.unit.strings.push((label.clone(), bytes.clone()));
                let ch = self.types.char_t();
                let ty = self.types.array(ch, Some(n));
                return Ok(Expr { kind: ExprKind::Global(label), ty, loc: t.loc });
            }
            Kind::Ident => {
                if KEYWORDS.contains(&t.text.as_str()) {
                    return Err(err(t.loc, format!("{t} cannot start an expression")));
                }
                self.bump();
                match self.lookup(&t.text) {
                    Some(Sym::Local(i)) => {
                        let i = *i;
                        let ty = self.locals[i].ty;
                        Ok(Expr { kind: ExprKind::Local(i), ty, loc: t.loc })
                    }
                    Some(Sym::Global(label, ty)) => Ok(Expr {
                        kind: ExprKind::Global(label.clone()),
                        ty: *ty,
                        loc: t.loc,
                    }),
                    Some(Sym::EnumConst(v, ty)) => {
                        Ok(Expr { kind: ExprKind::Int(*v), ty: *ty, loc: t.loc })
                    }
                    Some(Sym::Typedef(_)) => {
                        Err(err(t.loc, format!("`{}` is a type, not a value", t.text)))
                    }
                    // An undeclared identifier followed by `(` was an implicit
                    // declaration in C89 and is an error in C99 onwards.
                    // Refusing is right: a call to a function nobody declared
                    // is how a wrong-sized return value gets through.
                    None => Err(err(
                        t.loc,
                        format!("`{}` has not been declared", t.text),
                    )),
                }
            }
            _ => Err(err(t.loc, format!("{t} cannot start an expression"))),
        }
    }

    // --------------------------------------------------- types in expressions

    /// Wrap a place in a load, or decay an array or function to its address.
    fn rvalue(&mut self, e: Expr) -> Expr {
        match self.types.kind(e.ty) {
            TyKind::Array(of, _) => {
                let of = *of;
                let ty = self.types.ptr(of);
                let loc = e.loc;
                Expr { kind: ExprKind::Addr(Box::new(e)), ty, loc }
            }
            TyKind::Func(_) => {
                let ty = self.types.ptr(e.ty);
                let loc = e.loc;
                Expr { kind: ExprKind::Addr(Box::new(e)), ty, loc }
            }
            _ => {
                if is_place(&e.kind) {
                    let ty = e.ty;
                    let loc = e.loc;
                    Expr { kind: ExprKind::Load(Box::new(e)), ty, loc }
                } else {
                    e
                }
            }
        }
    }

    fn address_of(&mut self, e: Expr, loc: Loc) -> Result<Expr, Error> {
        if !is_place(&e.kind) {
            return Err(err(loc, "cannot take the address of this expression"));
        }
        let ty = self.types.ptr(e.ty);
        Ok(Expr { kind: ExprKind::Addr(Box::new(e)), ty, loc })
    }

    fn make_assign(&mut self, lhs: Expr, rhs: Expr, loc: Loc) -> Result<Expr, Error> {
        if !is_place(&lhs.kind) {
            return Err(err(loc, "cannot assign to this expression"));
        }
        if matches!(self.types.kind(lhs.ty), TyKind::Array(..)) {
            return Err(err(loc, "cannot assign to an array"));
        }
        let ty = lhs.ty;
        let rhs = self.convert(rhs, ty);
        Ok(Expr { kind: ExprKind::Assign(Box::new(lhs), Box::new(rhs)), ty, loc })
    }

    /// Integer promotion: anything narrower than `int` becomes `int`.
    fn promote(&mut self, e: Expr) -> Expr {
        if self.types.is_integer(e.ty) && self.types.size_of(e.ty) < 4 {
            let it = self.types.int_t();
            return self.convert(e, it);
        }
        if matches!(self.types.kind(e.ty), TyKind::Enum(_)) {
            let it = self.types.int_t();
            return self.convert(e, it);
        }
        e
    }

    /// C11 6.3.1.8. The rule that makes `-1 < 1u` false, which is surprising
    /// and is the language.
    fn usual_arithmetic(&mut self, a: TypeId, b: TypeId) -> TypeId {
        if self.types.is_float(a) || self.types.is_float(b) {
            let sa = if self.types.is_float(a) { self.types.size_of(a) } else { 0 };
            let sb = if self.types.is_float(b) { self.types.size_of(b) } else { 0 };
            return self.types.float(sa.max(sb).max(4));
        }
        let a = if self.types.size_of(a) < 4 || matches!(self.types.kind(a), TyKind::Enum(_)) {
            self.types.int_t()
        } else {
            a
        };
        let b = if self.types.size_of(b) < 4 || matches!(self.types.kind(b), TyKind::Enum(_)) {
            self.types.int_t()
        } else {
            b
        };
        let (sa, sb) = (self.types.size_of(a), self.types.size_of(b));
        if sa != sb {
            return if sa > sb { a } else { b };
        }
        // Same width: unsigned wins.
        if !self.types.is_signed(a) {
            a
        } else if !self.types.is_signed(b) {
            b
        } else {
            a
        }
    }

    fn cast(&mut self, e: Expr, to: TypeId) -> Expr {
        if e.ty == to {
            return e;
        }
        let loc = e.loc;
        Expr { kind: ExprKind::Cast(Box::new(e)), ty: to, loc }
    }

    fn convert(&mut self, e: Expr, to: TypeId) -> Expr {
        if e.ty == to {
            return e;
        }
        // A pointer and an integer of the same width still need the node, so
        // that codegen can see what the value is supposed to be.
        self.cast(e, to)
    }

    fn make_binary(
        &mut self,
        op: BinOp,
        l: Expr,
        r: Expr,
        loc: Loc,
    ) -> Result<Expr, Error> {
        let int_t = self.types.int_t();
        // Pointer arithmetic, which is not arithmetic: `p + 1` advances by
        // sizeof(*p), and `p - q` divides by it.
        let lp = self.types.is_ptr(l.ty);
        let rp = self.types.is_ptr(r.ty);
        if matches!(op, BinOp::Add) && (lp || rp) {
            let (ptr, idx) = if lp { (l, r) } else { (r, l) };
            let elem = self.types.target(ptr.ty).unwrap_or(VOID);
            let size = self.types.size_of(elem).max(1) as i64;
            let long = self.types.long_t();
            let idx = self.convert(idx, long);
            let scaled = if size == 1 {
                idx
            } else {
                let k = Expr { kind: ExprKind::Int(size), ty: long, loc };
                Expr {
                    kind: ExprKind::Bin(BinOp::Mul, Box::new(idx), Box::new(k)),
                    ty: long,
                    loc,
                }
            };
            let ty = ptr.ty;
            return Ok(Expr {
                kind: ExprKind::Bin(BinOp::Add, Box::new(ptr), Box::new(scaled)),
                ty,
                loc,
            });
        }
        if matches!(op, BinOp::Sub) && lp {
            let elem = self.types.target(l.ty).unwrap_or(VOID);
            let size = self.types.size_of(elem).max(1) as i64;
            let long = self.types.long_t();
            if rp {
                let diff = Expr {
                    kind: ExprKind::Bin(BinOp::Sub, Box::new(l), Box::new(r)),
                    ty: long,
                    loc,
                };
                if size == 1 {
                    return Ok(diff);
                }
                let k = Expr { kind: ExprKind::Int(size), ty: long, loc };
                return Ok(Expr {
                    kind: ExprKind::Bin(BinOp::Div, Box::new(diff), Box::new(k)),
                    ty: long,
                    loc,
                });
            }
            let idx = self.convert(r, long);
            let scaled = if size == 1 {
                idx
            } else {
                let k = Expr { kind: ExprKind::Int(size), ty: long, loc };
                Expr {
                    kind: ExprKind::Bin(BinOp::Mul, Box::new(idx), Box::new(k)),
                    ty: long,
                    loc,
                }
            };
            let ty = l.ty;
            return Ok(Expr {
                kind: ExprKind::Bin(BinOp::Sub, Box::new(l), Box::new(scaled)),
                ty,
                loc,
            });
        }

        match op {
            BinOp::LogAnd | BinOp::LogOr => Ok(Expr {
                kind: ExprKind::Bin(op, Box::new(l), Box::new(r)),
                ty: int_t,
                loc,
            }),
            BinOp::Shl | BinOp::Shr => {
                // The shift count is promoted on its own; the result's type is
                // the promoted LEFT operand's - C11 6.5.7p3. Applying the usual
                // conversions here would make `1L << x` an int when x is int.
                let l = self.promote(l);
                let r = self.promote(r);
                let ty = l.ty;
                Ok(Expr { kind: ExprKind::Bin(op, Box::new(l), Box::new(r)), ty, loc })
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                let (l, r) = if lp || rp {
                    (l, r)
                } else {
                    let c = self.usual_arithmetic(l.ty, r.ty);
                    (self.convert(l, c), self.convert(r, c))
                };
                Ok(Expr {
                    kind: ExprKind::Bin(op, Box::new(l), Box::new(r)),
                    ty: int_t,
                    loc,
                })
            }
            _ => {
                if !self.types.is_arithmetic(l.ty) || !self.types.is_arithmetic(r.ty) {
                    return Err(err(
                        loc,
                        format!(
                            "invalid operands: {} and {}",
                            self.types.name_of(l.ty),
                            self.types.name_of(r.ty)
                        ),
                    ));
                }
                let c = self.usual_arithmetic(l.ty, r.ty);
                let l = self.convert(l, c);
                let r = self.convert(r, c);
                Ok(Expr { kind: ExprKind::Bin(op, Box::new(l), Box::new(r)), ty: c, loc })
            }
        }
    }

    // ------------------------------------------------------- initialisers

    fn local_initialiser(
        &mut self,
        idx: usize,
        ty: TypeId,
        loc: Loc,
    ) -> Result<Vec<Stmt>, Error> {
        let mut out = Vec::new();
        if self.peek().is_punct("{") {
            self.init_aggregate_local(idx, ty, 0, &mut out, loc)?;
            return Ok(out);
        }
        // `char s[] = "abc"` copies the bytes rather than pointing at them.
        if self.peek().kind == Kind::Str {
            if let TyKind::Array(elem, n) = *self.types.kind(ty) {
                if self.types.size_of(elem) == 1 {
                    let s = self.bump();
                    let mut bytes = string_bytes(&s.text);
                    bytes.push(0);
                    if n.is_none() {
                        let len = bytes.len() as u64;
                        self.locals[idx].ty = self.types.array(elem, Some(len));
                    }
                    let limit = self.types.size_of(self.locals[idx].ty);
                    for (k, b) in bytes.iter().enumerate() {
                        if (k as u64) >= limit {
                            break;
                        }
                        out.push(self.store_byte(idx, k as u64, *b as i64, elem, loc)?);
                    }
                    return Ok(out);
                }
            }
        }
        let rhs = self.assignment()?;
        let rhs = self.rvalue(rhs);
        let lty = self.locals[idx].ty;
        let place = Expr { kind: ExprKind::Local(idx), ty: lty, loc };
        out.push(Stmt::Expr(self.make_assign(place, rhs, loc)?));
        Ok(out)
    }

    fn store_byte(
        &mut self,
        idx: usize,
        off: u64,
        value: i64,
        elem: TypeId,
        loc: Loc,
    ) -> Result<Stmt, Error> {
        let lty = self.locals[idx].ty;
        let base = Expr { kind: ExprKind::Local(idx), ty: lty, loc };
        let addr = self.rvalue(base);
        let long = self.types.long_t();
        let k = Expr { kind: ExprKind::Int(off as i64), ty: long, loc };
        let sum = self.make_binary(BinOp::Add, addr, k, loc)?;
        let place = Expr { kind: ExprKind::Deref(Box::new(sum)), ty: elem, loc };
        let v = Expr { kind: ExprKind::Int(value), ty: self.types.int_t(), loc };
        Ok(Stmt::Expr(self.make_assign(place, v, loc)?))
    }

    fn init_aggregate_local(
        &mut self,
        idx: usize,
        ty: TypeId,
        base_off: u64,
        out: &mut Vec<Stmt>,
        loc: Loc,
    ) -> Result<(), Error> {
        self.expect("{")?;
        let kinds: Vec<(u64, TypeId)> = match *self.types.kind(ty) {
            TyKind::Array(elem, n) => {
                let esz = self.types.size_of(elem);
                let count = n.unwrap_or(u64::MAX);
                (0..count.min(4096)).map(|k| (k * esz, elem)).collect()
            }
            TyKind::Record(r) => self.types.records[r]
                .fields
                .iter()
                .map(|f| (f.offset, f.ty))
                .collect(),
            _ => return Err(err(loc, "a braced initialiser needs an array or a struct")),
        };
        let mut k = 0usize;
        while !self.eat("}") {
            if self.done() {
                return Err(err(loc, "unterminated initialiser"));
            }
            let Some((off, ety)) = kinds.get(k).copied() else {
                return Err(err(self.here(), "too many initialisers"));
            };
            if self.peek().is_punct("{") {
                self.init_aggregate_local(idx, ety, base_off + off, out, loc)?;
            } else {
                let rhs = self.assignment()?;
                let rhs = self.rvalue(rhs);
                let lty = self.locals[idx].ty;
                let b = Expr { kind: ExprKind::Local(idx), ty: lty, loc };
                let addr = self.rvalue(b);
                let long = self.types.long_t();
                let kk = Expr {
                    kind: ExprKind::Int((base_off + off) as i64),
                    ty: long,
                    loc,
                };
                let sum = self.make_binary(BinOp::Add, addr, kk, loc)?;
                let eptr = self.types.ptr(ety);
                let sum = self.cast(sum, eptr);
                let place = Expr { kind: ExprKind::Deref(Box::new(sum)), ty: ety, loc };
                out.push(Stmt::Expr(self.make_assign(place, rhs, loc)?));
            }
            k += 1;
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        Ok(())
    }

    fn global_initialiser(&mut self, ty: TypeId) -> Result<Init, Error> {
        let loc = self.here();
        if self.peek().is_punct("{") {
            self.bump();
            let kinds: Vec<(u64, TypeId)> = match *self.types.kind(ty) {
                TyKind::Array(elem, n) => {
                    let esz = self.types.size_of(elem);
                    (0..n.unwrap_or(4096)).map(|k| (k * esz, elem)).collect()
                }
                TyKind::Record(r) => self.types.records[r]
                    .fields
                    .iter()
                    .map(|f| (f.offset, f.ty))
                    .collect(),
                _ => return Err(err(loc, "a braced initialiser needs an array or a struct")),
            };
            let mut parts = Vec::new();
            let mut k = 0usize;
            while !self.eat("}") {
                if self.done() {
                    return Err(err(loc, "unterminated initialiser"));
                }
                let Some((off, ety)) = kinds.get(k).copied() else {
                    return Err(err(self.here(), "too many initialisers"));
                };
                parts.push((off, self.global_initialiser(ety)?));
                k += 1;
                if !self.eat(",") {
                    self.expect("}")?;
                    break;
                }
            }
            return Ok(Init::Parts(parts));
        }
        if self.peek().kind == Kind::Str {
            let s = self.bump();
            let mut bytes = string_bytes(&s.text);
            bytes.push(0);
            if matches!(self.types.kind(ty), TyKind::Array(..)) {
                return Ok(Init::Bytes(bytes));
            }
            let label = format!(".Lstr{}", self.strings);
            self.strings += 1;
            self.unit.strings.push((label.clone(), bytes));
            return Ok(Init::Addr(label, 0));
        }
        // A static initialiser must be a constant expression. `&x` and
        // `"s"` are constants here; anything that needs the program to be
        // running is refused rather than silently emitted as zero.
        let save = self.i;
        if let Ok(v) = self.const_expr() {
            let size = self.types.size_of(ty).clamp(1, 8) as usize;
            return Ok(Init::Bytes(v.to_le_bytes()[..size].to_vec()));
        }
        self.i = save;
        let e = self.conditional()?;
        if let ExprKind::Addr(inner) = &e.kind {
            if let ExprKind::Global(name) = &inner.kind {
                return Ok(Init::Addr(name.clone(), 0));
            }
        }
        if let ExprKind::Global(name) = &e.kind {
            return Ok(Init::Addr(name.clone(), 0));
        }
        Err(err(loc, "this initialiser is not a constant expression"))
    }

    // --------------------------------------------------- constant folding

    pub fn const_expr(&mut self) -> Result<i64, Error> {
        let loc = self.here();
        let e = self.conditional()?;
        fold(&e).ok_or_else(|| err(loc, "expected a constant expression"))
    }
}

fn is_place(k: &ExprKind) -> bool {
    matches!(
        k,
        ExprKind::Local(_) | ExprKind::Global(_) | ExprKind::Deref(_) | ExprKind::Member(..)
    )
}

fn align_to(n: u64, a: u64) -> u64 {
    let a = a.max(1);
    (n + a - 1) / a * a
}

/// Constant folding, for array sizes, enum values, case labels and static
/// initialisers. Returns `None` for anything that needs the program running -
/// which is a refusal, not a zero.
fn fold(e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Int(v) => Some(*v),
        ExprKind::Cast(inner) | ExprKind::Load(inner) => fold(inner),
        ExprKind::Unary(op, a) => {
            let a = fold(a)?;
            Some(match op {
                UnOp::Neg => a.wrapping_neg(),
                UnOp::Not => (a == 0) as i64,
                UnOp::BitNot => !a,
            })
        }
        ExprKind::Bin(op, a, b) => {
            let x = fold(a)?;
            let y = fold(b)?;
            Some(match op {
                BinOp::Add => x.wrapping_add(y),
                BinOp::Sub => x.wrapping_sub(y),
                BinOp::Mul => x.wrapping_mul(y),
                BinOp::Div => {
                    if y == 0 {
                        return None;
                    } else {
                        x.wrapping_div(y)
                    }
                }
                BinOp::Rem => {
                    if y == 0 {
                        return None;
                    } else {
                        x.wrapping_rem(y)
                    }
                }
                BinOp::Shl => x.wrapping_shl(y as u32),
                BinOp::Shr => x.wrapping_shr(y as u32),
                BinOp::And => x & y,
                BinOp::Or => x | y,
                BinOp::Xor => x ^ y,
                BinOp::Lt => (x < y) as i64,
                BinOp::Le => (x <= y) as i64,
                BinOp::Gt => (x > y) as i64,
                BinOp::Ge => (x >= y) as i64,
                BinOp::Eq => (x == y) as i64,
                BinOp::Ne => (x != y) as i64,
                BinOp::LogAnd => (x != 0 && y != 0) as i64,
                BinOp::LogOr => (x != 0 || y != 0) as i64,
            })
        }
        ExprKind::Cond(c, a, b) => {
            if fold(c)? != 0 {
                fold(a)
            } else {
                fold(b)
            }
        }
        ExprKind::Comma(_, b) => fold(b),
        _ => None,
    }
}

/// The bytes a string literal denotes, escapes interpreted, quotes and any
/// prefix removed.
fn string_bytes(text: &str) -> Vec<u8> {
    let body = text.trim_start_matches(|c| matches!(c, 'L' | 'u' | 'U' | '8'));
    let inner = body.strip_prefix('"').unwrap_or(body);
    let inner = inner.strip_suffix('"').unwrap_or(inner);
    let mut out = Vec::new();
    let mut cs = inner.chars().peekable();
    while let Some(c) = cs.next() {
        if c != '\\' {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            continue;
        }
        let Some(e) = cs.next() else { break };
        match e {
            'n' => out.push(b'\n'),
            't' => out.push(b'\t'),
            'r' => out.push(b'\r'),
            'a' => out.push(7),
            'b' => out.push(8),
            'f' => out.push(12),
            'v' => out.push(11),
            '\\' => out.push(b'\\'),
            '\'' => out.push(b'\''),
            '"' => out.push(b'"'),
            '?' => out.push(b'?'),
            '0'..='7' => {
                let mut v = e as u32 - '0' as u32;
                for _ in 0..2 {
                    match cs.peek() {
                        Some(d) if d.is_digit(8) => {
                            v = v * 8 + (cs.next().unwrap() as u32 - '0' as u32);
                        }
                        _ => break,
                    }
                }
                out.push(v as u8);
            }
            'x' => {
                let mut v = 0u32;
                while let Some(d) = cs.peek() {
                    if let Some(h) = d.to_digit(16) {
                        v = v * 16 + h;
                        cs.next();
                    } else {
                        break;
                    }
                }
                out.push(v as u8);
            }
            other => out.push(other as u8),
        }
    }
    out
}

/// Parse a whole translation unit from preprocessed tokens.
pub fn parse(toks: Vec<Token>, src: &Sources) -> Result<(Unit, Types), Error> {
    let mut p = Parser::new(toks, src);
    p.translation_unit()?;
    Ok((std::mem::take(&mut p.unit), std::mem::replace(&mut p.types, Types::new())))
}
