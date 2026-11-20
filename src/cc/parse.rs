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
use super::lex::{self, FileId, Kind, Loc, Sources, Token};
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
    attrs: Attrs,
}

/// WHAT AN `__attribute__` DOES TO A TYPE, which for layout is two things.
///
/// Everything else gcc accepts here affects diagnostics or optimisation, and
/// this compiler does neither, so the rest are dropped by name rather than by
/// a catch-all - the same discipline the qualifier list uses. The ones that
/// WOULD change a layout or a type and are not implemented are refused instead
/// of dropped, because a dropped layout attribute is a silent miscompile and
/// this project has now paid for that twice.
#[derive(Clone, Copy, Default, Debug)]
struct Attrs {
    /// `packed`: every member at the next byte, and no tail padding.
    packed: bool,
    /// `aligned(n)`: the record's alignment is at least n.
    aligned: Option<u64>,
}

impl Attrs {
    fn merge(&mut self, other: Attrs) {
        self.packed |= other.packed;
        if let Some(a) = other.aligned {
            self.aligned = Some(self.aligned.unwrap_or(1).max(a));
        }
    }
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
    /// The unit being compiled, as opposed to the headers it opened. A
    /// declaration's origin is what splits the published surface into what this
    /// unit DECLARES and what it DEPENDS ON.
    primary: FileId,
    /// Names already DEFINED at file scope - a function with a body, or an
    /// object with an initialiser. A second definition of either is an error,
    /// and nothing else in the parser would notice.
    defined: std::collections::HashSet<String>,
    /// HOW DEEP INSIDE A PARAMETER LIST THE DECLARATOR IS.
    ///
    /// A parameter of array type is adjusted to a pointer - 6.7.6.3p7 - so its
    /// bound does not reach the type at all, and `void f(int n, char p[n])` is
    /// ordinary C that every real compiler takes. This parser evaluated that
    /// bound like any other and refused the function with "`n` has not been
    /// declared", blaming the program for naming its own parameter.
    ///
    /// A depth rather than a flag, because a parameter list can contain a
    /// function pointer whose own parameters contain another array.
    in_parameters: usize,
    /// Whether a function body is being parsed. A compound literal needs
    /// somewhere to put its object, and inside a function that is a frame
    /// slot; at file scope it would need a static, which is a different
    /// mechanism and is refused rather than handed a local that cannot exist.
    in_func: bool,
    /// THE SYMBOL NAME AN `__asm__` LABEL GAVE THE LAST DECLARATOR, if any.
    ///
    /// `extern FILE *fopen (...) __asm__ ("fopen64");` declares `fopen` and
    /// says the object file must name `fopen64`. It is glibc's large-file
    /// mechanism and it only became visible here once `__GNUC__` was defined,
    /// because `__REDIRECT` expands to nothing without it.
    ///
    /// Skipping the label would compile and link - on x86-64 the two symbols
    /// are usually aliases - and would be wrong wherever they are not, which
    /// is the sort of difference that shows up as a wrong answer years later.
    /// It lives on the parser rather than in `declarator`'s return because
    /// every caller of that would otherwise have to carry a value it does not
    /// use; `declarator` clears it on entry, so it always describes the
    /// declarator that has just been read.
    asm_label: Option<String>,
    /// THE ATTRIBUTES THE LAST DECLARATOR CARRIED, for the same reason
    /// `asm_label` is here: a struct member's `aligned(n)` is written on the
    /// member's own declarator, and threading it through every caller's
    /// return type would cost more than it is worth. `declarator` clears it
    /// on entry.
    last_attrs: Attrs,
    /// WHETHER A BOUND THAT IS NOT A CONSTANT MAY BE ACCEPTED HERE.
    ///
    /// A variable-length array needs somewhere to take storage from and
    /// somewhere to keep its length, and only an ordinary local declaration
    /// has both. Everywhere else a declarator is read - a cast, a
    /// `sizeof(type)`, a typedef, a file-scope declaration - an array whose
    /// size is not a constant has no answer, and the old behaviour there was
    /// to report `size_of` as zero, which is a wrong number rather than a
    /// refusal. So the acceptance is switched on around exactly one call and
    /// the refusal stands everywhere else.
    vla_ok: bool,
    /// The bound of the variable-length array just read, if the declarator had
    /// one. It lives here for the same reason `asm_label` does: threading it
    /// through `declarator_suffixes`' return would cost every caller a value
    /// that only one of them can use.
    vla_bound: Option<(Loc, Expr)>,
}

const KEYWORDS: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
    "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register",
    "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef",
    "union", "unsigned", "void", "volatile", "while", "_Bool", "_Alignof", "_Noreturn",
    "_Static_assert", "_Thread_local", "_Atomic",
];

impl<'a> Parser<'a> {
    pub fn new(toks: Vec<Token>, src: &'a Sources, primary: FileId) -> Parser<'a> {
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
        // Every identifier the unit itself writes, for the use set's seed. One
        // pass over tokens that have already been produced - the cheap half of
        // identity, again.
        let mut mentions: Vec<String> = Vec::new();
        {
            let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
            for t in &toks {
                if t.kind == Kind::Ident && t.loc.file == primary && seen.insert(&t.text) {
                    mentions.push(t.text.clone());
                }
            }
        }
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
            in_parameters: 0,
            in_func: false,
            asm_label: None,
            last_attrs: Attrs::default(),
            vla_ok: false,
            vla_bound: None,
            defined: std::collections::HashSet::new(),
            primary,
        };
        p.unit.mentions = mentions;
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
            Field { name: "gp_offset".into(), ty: uint, offset: 0, bit_width: None, bit_offset: 0, align: None },
            Field { name: "fp_offset".into(), ty: uint, offset: 4, bit_width: None, bit_offset: 0, align: None },
            Field {
                name: "overflow_arg_area".into(),
                ty: vptr,
                offset: 8,
                bit_width: None,
                bit_offset: 0,
                align: None,
            },
            Field {
                name: "reg_save_area".into(),
                ty: vptr,
                offset: 16,
                bit_width: None,
                bit_offset: 0,
                align: None,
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

    /// Forward to the `]` that closes the bracket already consumed, leaving it
    /// unconsumed for the caller to expect.
    ///
    /// Nested brackets are counted, because a parameter may be an array of
    /// arrays and a bound may itself subscript something.
    fn skip_to_bracket_close(&mut self) {
        let mut depth = 0i32;
        while !self.done() {
            if self.peek().is_punct("[") {
                depth += 1;
            } else if self.peek().is_punct("]") {
                if depth == 0 {
                    return;
                }
                depth -= 1;
            }
            self.bump();
        }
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

    /// `__attribute__ ((...))`, as many as are written, in any of the places
    /// gcc allows one.
    ///
    /// UNTIL THIS EXISTED, GLIBC DELETED THEM FIRST. `sys/cdefs.h` says
    ///
    ///   GCC and clang have various useful declarations that can be made with
    ///   the '__attribute__' syntax.  All of the ways we use this do fine if
    ///   they are omitted for compilers that don't understand it.
    ///
    /// and then `#define __attribute__(xyz)` to nothing unless `__GNUC__` or
    /// `__clang__` is defined. That claim is false for at least one of its own
    /// uses: `bits/epoll.h` packs `struct epoll_event` through it, so with the
    /// attribute omitted the struct is 16 bytes with `data` at offset 8 where
    /// the KERNEL writes 12 bytes with `data` at offset 4. Every event read
    /// back was shifted, and libuv's `uv__io_poll` died on
    /// `assert((unsigned) fd < loop->nwatchers)` with a field of an adjacent
    /// event in `fd`.
    ///
    /// So this compiler now answers the question that guard is really asking -
    /// it predefines `__GNUC__`, see `pp::define_builtins` - and has to
    /// understand what comes through.
    fn attributes(&mut self) -> Result<Attrs, Error> {
        let mut out = Attrs::default();
        while self.peek().is_ident("__attribute__") || self.peek().is_ident("__attribute") {
            let kw = self.bump();
            self.expect("(")?;
            self.expect("(")?;
            // A list, possibly empty, possibly with a trailing comma.
            while !self.peek().is_punct(")") {
                if self.done() {
                    return Err(err(kw.loc, "unterminated __attribute__"));
                }
                if self.eat(",") {
                    continue;
                }
                let name = self.bump();
                // Both spellings are the same attribute: a header that must
                // work in a translation unit where `packed` is a macro writes
                // `__packed__`.
                let bare = name.text.trim_matches('_').to_string();
                // `aligned`'s ARGUMENT IS A CONSTANT EXPRESSION, not a
                // number. gcc's own stddef.h writes
                // `__attribute__((__aligned__(__alignof__(long long))))` for
                // `max_align_t`, and reading that as a literal refused every
                // unit that includes stddef.h - which is all of them: 35 of
                // libuv's units went to 1 on the first run after attributes
                // started arriving here.
                if bare == "aligned" {
                    let n = if self.peek().is_punct("(") {
                        self.bump();
                        let v = self.const_expr()?;
                        self.expect(")")?;
                        if v <= 0 {
                            return Err(err(kw.loc, format!("aligned({v}) is not positive")));
                        }
                        v as u64
                    } else {
                        // `aligned` bare means the largest alignment this
                        // target uses for any type.
                        16
                    };
                    if !n.is_power_of_two() {
                        return Err(err(kw.loc, format!("aligned({n}) is not a power of two")));
                    }
                    out.aligned = Some(out.aligned.unwrap_or(1).max(n));
                    continue;
                }
                // Every other attribute's arguments are skipped as balanced
                // parentheses: none of the ones this compiler acts on takes
                // any, and the rest may hold anything at all - a format
                // string, a symbol name, a list of argument indices.
                let mut args: Vec<Token> = Vec::new();
                if self.peek().is_punct("(") {
                    self.bump();
                    let mut depth = 1;
                    while depth > 0 {
                        if self.done() {
                            return Err(err(kw.loc, "unterminated __attribute__ argument"));
                        }
                        let t = self.bump();
                        if t.is_punct("(") {
                            depth += 1;
                        } else if t.is_punct(")") {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        args.push(t);
                    }
                }
                match bare.as_str() {
                    "packed" => out.packed = true,
                    // THESE WOULD CHANGE A TYPE AND ARE NOT IMPLEMENTED, so
                    // they are refused by name. Dropping one silently is the
                    // defect this whole function exists because of.
                    "mode" | "vector_size" | "transparent_union" | "may_alias"
                    | "ext_vector_type" => {
                        return Err(err(
                            kw.loc,
                            format!("__attribute__(({bare})) changes the type and is not implemented"),
                        ));
                    }
                    // Everything else gcc takes here affects diagnostics,
                    // linkage hints or optimisation. This compiler does none
                    // of those, so dropping them changes nothing it emits.
                    _ => {}
                }
            }
            self.expect(")")?;
            self.expect(")")?;
        }
        Ok(out)
    }

    /// COMPLETE AN ARRAY FROM WHAT INITIALISES IT. C11 6.7.9p22: the length of
    /// `char s[] = "abc"` or `int a[] = { 1, 2, 3 }` comes from the
    /// initialiser, and until it does the type is incomplete.
    ///
    /// Leaving it incomplete is not a missing feature, it is wrong code with
    /// no diagnostic. `size_of` of an incomplete array is 0, and every
    /// consumer rounds that off in a different direction:
    ///
    ///   - a static object emits `.byte` clamped to `max(1)`, so
    ///     `static const char fmt[] = "%u.%u.%u.%u";` becomes ONE BYTE in
    ///     `.data` and the program's format string is `"%"`.
    ///   - an automatic object gets a frame slot of no size, so its elements
    ///     are written over whatever is next to it.
    ///   - `sizeof` answers 0, and a loop bounded by `sizeof a / sizeof a[0]`
    ///     runs zero times.
    ///
    /// libuv is where this surfaced: `inet_ntop4` formats through a
    /// function-scope `static const char fmt[]`, so `uv_inet_ntop` returned
    /// `UV_ENOSPC` for every address, and 191 of libuv's own tests failed -
    /// every one that formats, binds or connects. Nothing in 317 control
    /// cases wrote an array without its length.
    fn complete_array(&mut self, ty: TypeId, init: &Init) -> TypeId {
        let TyKind::Array(elem, None) = *self.types.kind(ty) else {
            return ty;
        };
        let esz = self.types.size_of(elem).max(1);
        let n = match init {
            // A string's bytes, including the terminator the parser appended.
            Init::Bytes(b) => (b.len() as u64).div_ceil(esz),
            // The furthest element any part reaches, not the number of parts:
            // `int a[] = { [3] = 1 }` is four elements from one initialiser.
            Init::Parts(parts) => {
                parts.iter().map(|(off, _)| off / esz + 1).max().unwrap_or(0)
            }
            Init::Addr(..) => 1,
            Init::None => return ty,
        };
        self.types.array(elem, Some(n))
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

    /// Record a declaration in the published surface.
    ///
    /// This is the cheap half of identity: the parse has already happened, and
    /// all this does is write down what it found. Nothing here parses, reads a
    /// file, or runs a second pass - which is the entire difference between
    /// this and the 78-94% that 030 measured.
    fn publish_row(
        &mut self,
        names: Vec<String>,
        ty: TypeId,
        kind: RowKind,
        storage: &'static str,
        is_typedef: bool,
        loc: Loc,
    ) {
        let names: Vec<String> = names.into_iter().filter(|n| !n.is_empty()).collect();
        if names.is_empty() {
            self.unit.anon += 1;
            return;
        }
        let is_unit = loc.file == self.primary;
        self.unit.decls.push(DeclRow {
            names,
            ty,
            kind,
            storage,
            is_typedef,
            is_unit,
            // Filled in by `function_body` for a definition, which is parsed
            // after its declarator has already been published.
            body: None,
            body_mentions: Vec::new(),
            // The C front end renders from the type, which is the finer
            // answer. Only C++ supplies its own.
            rendered: None,
        });
    }

    /// The digest of the tokens between two positions in the stream.
    ///
    /// Text, kind and the file each token came from. Not its line or column: a
    /// body that moved down a header because something above it grew has not
    /// changed, and 017's fourth defect - four times over - was a position
    /// leaking into a key.
    fn digest_tokens(&self, from: usize, to: usize) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(b"librarian-body-v1");
        for t in &self.toks[from..to.min(self.toks.len())] {
            h.update(t.text.as_bytes());
            h.update([0x1f]);
        }
        format!("{:x}", h.finalize())
    }

    /// Every identifier written between two positions in the stream.
    fn identifiers_in(&self, from: usize, to: usize) -> Vec<String> {
        let mut out: Vec<String> = self.toks[from..to.min(self.toks.len())]
            .iter()
            .filter(|t| t.kind == Kind::Ident)
            .map(|t| t.text.clone())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Record a body digest and the body's identifiers against the row this
    /// definition's declarator published.
    ///
    /// BY NAME, NOT BY POSITION. The first version wrote to `decls.last_mut()`,
    /// which is the declarator's row only as long as nothing else publishes in
    /// between - and a `struct` defined inside the body does exactly that, so
    /// the digest would land on the wrong declaration. A row found by the name
    /// being defined cannot be the wrong row.
    fn attach_body(&mut self, name: &str, digest: String, mentions: Vec<String>) {
        if let Some(row) = self
            .unit
            .decls
            .iter_mut()
            .rev()
            .find(|r| r.body.is_none() && r.names.iter().any(|n| n == name))
        {
            row.body = Some(digest);
            row.body_mentions = mentions;
        }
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
                | "__signed"
                | "__signed__"
                | "__const"
                | "__const__"
                | "__volatile"
                | "__volatile__"
                | "__restrict"
                | "__restrict__"
                | "__inline"
                | "__inline__"
                | "typeof"
                | "__typeof"
                | "__typeof__"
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
            // Top-level `__asm__ (...)`, which is a declaration rather than a
            // statement. Read and refused, like the statement form - except
            // that there is no statement list to put it in, so the refusal has
            // to happen here.
            if self.peek().is_ident("__asm__")
                || self.peek().is_ident("__asm")
                || self.peek().is_ident("asm")
            {
                let loc = self.here();
                let st = self.asm_statement()?;
                let Stmt::Asm(a) = st else {
                    return Err(err(loc, "expected inline assembly"));
                };
                if !a.outputs.is_empty() || !a.inputs.is_empty() {
                    return Err(err(
                        loc,
                        "file-scope inline assembly cannot have operands: nothing at file scope exists for one to refer to",
                    ));
                }
                self.unit.file_asm.push(a.template.clone());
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
            let dloc = self.here();
            let (name, ty) = self.declarator(base)?;
            // EVERY FILE-SCOPE DECLARATION IS PUBLISHED, including a prototype
            // and including a `static` one. A prototype is what a dependent
            // unit is compiled against, and a declaration that changes from
            // `static` to `extern` changes which object the linker resolves -
            // so the storage class is part of the rendering rather than a
            // reason to leave the row out.
            //
            // A typedef publishes the LAYOUT of what it names, not just the
            // name: `typedef struct { ... } uv_buf_t;` is the only citable name
            // for that struct, and a key that rendered it as "uv_buf_t" would
            // not move when a field did.
            if let Some(n) = &name {
                let (kind, storage) = if specs.is_typedef {
                    (RowKind::Layout, "")
                } else if specs.is_static {
                    (RowKind::Object, "static ")
                } else if specs.is_extern {
                    (RowKind::Object, "extern ")
                } else {
                    (RowKind::Object, "")
                };
                self.publish_row(
                    vec![n.clone()],
                    ty,
                    kind,
                    storage,
                    specs.is_typedef,
                    dloc,
                );
            }
            // THE LABEL RENAMES THE SYMBOL, NOT THE DECLARATION. `fopen`
            // stays the name this unit writes and the name the published row
            // carries; `fopen64` is what the object file has to say. So it is
            // carried in the symbol string held by the scope entry, which is
            // what every reference and every call emits.
            let sym_label = self.asm_label.take();
            let Some(name) = name else {
                return Err(err(loc, "a declaration at file scope needs a name"));
            };

            // A SECOND DECLARATION MUST AGREE WITH THE FIRST. Without this,
            // `long uv_run(uv_loop_t*, uv_run_mode);` followed by a definition
            // returning `int` compiled silently, with the definition's own
            // signature governing the code - a wrong program accepted, and the
            // reason 032's M5 moved no object and therefore proved nothing.
            //
            // Only file scope is checked. An inner declaration that shadows an
            // outer one is legal, and `lookup` walks outwards, so doing this
            // inside a function would reject correct code.
            match self.lookup(&name) {
                Some(Sym::Global(_, prev)) => {
                    let prev = *prev;
                    if specs.is_typedef {
                        return Err(err(
                            dloc,
                            format!("`{name}` was declared as a value and is now a typedef"),
                        ));
                    }
                    if !self.types.compatible(prev, ty) {
                        return Err(err(
                            dloc,
                            format!(
                                "conflicting types for `{name}`: it was declared as {} and is now {}",
                                self.types.render_for_key(prev),
                                self.types.render_for_key(ty)
                            ),
                        ));
                    }
                }
                Some(Sym::Typedef(prev)) => {
                    let prev = *prev;
                    if !specs.is_typedef {
                        return Err(err(
                            dloc,
                            format!("`{name}` is a typedef and is now declared as a value"),
                        ));
                    }
                    if !self.types.compatible(prev, ty) {
                        return Err(err(
                            dloc,
                            format!(
                                "conflicting typedefs for `{name}`: {} and now {}",
                                self.types.render_for_key(prev),
                                self.types.render_for_key(ty)
                            ),
                        ));
                    }
                }
                _ => {}
            }

            if specs.is_typedef {
                self.declare(&name, Sym::Typedef(ty));
            } else if first && self.types.as_func(ty).is_some() && self.peek().is_punct("{") {
                if !self.defined.insert(name.clone()) {
                    return Err(err(dloc, format!("redefinition of `{name}`")));
                }
                self.declare(&name, Sym::Global(name.clone(), ty));
                // The body's token range, taken around the parse that consumes
                // it. `{` is the current token here and the parse stops after
                // the matching `}`.
                let body_from = self.i;
                let defined = name.clone();
                self.function_body(name, ty, specs.is_static, loc)?;
                let digest = self.digest_tokens(body_from, self.i);
                let mentions = self.identifiers_in(body_from, self.i);
                self.attach_body(&defined, digest, mentions.clone());
                // The same list on the function itself, which is what decides
                // whether it is emitted at all.
                let from_header = loc.file != self.primary;
                if let Some(f) = self
                    .unit
                    .functions
                    .iter_mut()
                    .rev()
                    .find(|f| f.name == defined)
                {
                    f.mentions = mentions;
                    f.from_header = from_header;
                }
                return Ok(());
            } else if self.types.as_func(ty).is_some() {
                let sym = sym_label.clone().unwrap_or_else(|| name.clone());
                self.declare(&name, Sym::Global(sym, ty));
            } else {
                let sym = sym_label.clone().unwrap_or_else(|| name.clone());
                self.declare(&name, Sym::Global(sym, ty));
                let init = if self.eat("=") {
                    // A tentative definition may be repeated; one WITH an
                    // initialiser may not. C11 6.9.2.
                    if !self.defined.insert(name.clone()) {
                        return Err(err(dloc, format!("redefinition of `{name}`")));
                    }
                    self.global_initialiser(ty)?
                } else {
                    Init::None
                };
                // The length may have come from the initialiser, and the name
                // was declared before it was parsed, so the completed type has
                // to replace what the scope holds: `sizeof g` after
                // `int g[] = {1,2,3};` is read through that entry.
                let ty = self.complete_array(ty, &init);
                self.declare(&name, Sym::Global(name.clone(), ty));
                // TENTATIVE DEFINITIONS COALESCE INTO ONE OBJECT. `int x;`
                // twice at file scope declares the same object twice, which
                // C11 6.9.2 allows and this emitted as two definitions of the
                // same symbol - so `as` refused the output with "symbol `x' is
                // already defined". The declaration check added above was
                // right to allow the program; the bug was further down.
                //
                // A later declaration WITH an initialiser, or with a complete
                // type where the first was incomplete, replaces what is held:
                // `extern int a[];` followed by `int a[4];` is one object of
                // four ints, and `extern int v; int v = 9;` is one object
                // holding 9.
                match self.unit.globals.iter().position(|g| g.name == name) {
                    Some(slot) => {
                        let has_init = !matches!(init, Init::None);
                        let bigger = self.types.size_of(ty)
                            > self.types.size_of(self.unit.globals[slot].ty);
                        if has_init {
                            self.unit.globals[slot].init = init;
                        }
                        if has_init || bigger {
                            self.unit.globals[slot].ty = ty;
                            self.unit.globals[slot].is_extern = false;
                        }
                    }
                    None => self.unit.globals.push(Global {
                        is_comdat: false,
                        name,
                        ty,
                        init,
                        is_static: specs.is_static,
                        is_extern: specs.is_extern,
                        loc,
                    }),
                }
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
            self.locals.push(Local {
                name: pname.clone(),
                ty: pty,
                offset: 0,
                is_param: true,
                vla_size: None,
            });
            self.declare(&pname, Sym::Local(idx));
        }
        let nparams = self.locals.len();
        // `__func__` IS NOT A MACRO. C99 6.4.2.2 has the compiler declare it at
        // the top of every function body, as if by
        // `static const char __func__[] = "name";` - so the preprocessor never
        // sees it and cannot supply it. libuv's assert macro uses it, and its
        // absence stopped eleven of the 62 units. The two GNU spellings name
        // the same object.
        let mut bytes = name.as_bytes().to_vec();
        bytes.push(0);
        let label = format!(".Lfunc{}", self.strings);
        self.strings += 1;
        self.unit.strings.push((label.clone(), bytes.clone()));
        let ch = self.types.char_t();
        let nty = self.types.array(ch, Some(bytes.len() as u64));
        for spelling in ["__func__", "__FUNCTION__", "__PRETTY_FUNCTION__"] {
            self.declare(spelling, Sym::Global(label.clone(), nty));
        }
        let was_in_func = self.in_func;
        self.in_func = true;
        let body = self.compound_statement()?;
        self.in_func = was_in_func;
        self.pop_scope();
        self.unit.functions.push(Function {
            is_comdat: false,
            aliases: Vec::new(),
            // Filled in by the caller once the body's tokens are known.
            mentions: Vec::new(),
            from_header: false,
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
                | "_Noreturn" | "_Thread_local"
                // The double-underscore spellings are the SAME KEYWORDS, and a
                // compiler sees them because a header that must work under
                // `-std=c99` cannot write the plain ones. glibc's `cdefs.h`
                // defines most of them away when `__GNUC__` is undefined - as
                // it is here, because claiming to be gcc would be a lie - but
                // the kernel's headers use them as keywords regardless.
                | "__const" | "__const__" | "__volatile" | "__volatile__"
                | "__restrict" | "__restrict__" | "__inline" | "__inline__"
                | "__extension__" => {
                    self.bump();
                }
                // `struct __attribute__((packed)) s { ... }` puts it here,
                // before the tag, and `int __attribute__((aligned(16))) x;`
                // puts it in the same place for an object.
                "__attribute__" | "__attribute" => {
                    let a = self.attributes()?;
                    s.attrs.merge(a);
                }
                // And these two ARE type specifiers, which is why they are not
                // in the list above. `typedef __signed__ char __s8;` is line 20
                // of `asm-generic/int-ll64.h`, and it stopped five of libuv's
                // units - every one that reaches a kernel header.
                // `__signed__` and `__signed` are real alternate keywords.
                // There is NO `__unsigned__`: an earlier version of this list
                // had one, and `cc` rejected the test case that used it. An
                // invented keyword is worse than a missing one - it accepts a
                // program no other compiler will.
                "__signed" | "__signed__" => {
                    signed = Some(true);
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
                // `__typeof__(x)` IS A TYPE SPECIFIER. C11's own
                // `<stdatomic.h>` is written with it - `atomic_load_explicit`
                // expands to a statement expression declaring
                // `__typeof__ ((void)0, *__atomic_load_ptr) tmp;` - so a
                // compiler without it cannot compile a program that uses C11
                // atomics, which was three of libuv's units.
                //
                // The `(void)0,` in front is deliberate on glibc's part: the
                // type of a comma expression drops the qualifiers, which is how
                // the macro gets a plain `int` out of an `_Atomic int`.
                "typeof" | "__typeof" | "__typeof__" => {
                    if named.is_some() || base.is_some() {
                        return Err(err(t.loc, "two type names in one declaration"));
                    }
                    self.bump();
                    self.expect("(")?;
                    named = Some(if self.is_typename(self.peek()) {
                        self.type_name()?
                    } else {
                        // The operand is NOT evaluated - only its type is
                        // taken - and an array keeps its array type here,
                        // unlike in an ordinary expression.
                        let e = self.expression()?;
                        e.ty
                    });
                    self.expect(")")?;
                }
                "struct" | "union" => {
                    if named.is_some() || base.is_some() {
                        return Err(err(t.loc, "two type names in one declaration"));
                    }
                    // Any attribute already read in this specifier list
                    // belongs to the record: `struct __attribute__((packed))
                    // s { ... }` writes it before the tag. It is handed over
                    // rather than left on `s` because it changes the LAYOUT,
                    // which the record owns, not the declaration.
                    let outer = std::mem::take(&mut s.attrs);
                    named = Some(self.record_specifier(outer)?);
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

    /// `outer` carries any attribute written BEFORE the tag, which the
    /// specifier loop has already read by the time it gets here.
    fn record_specifier(&mut self, outer: Attrs) -> Result<TypeId, Error> {
        let kw = self.bump();
        let is_union = kw.text == "union";
        // `struct __attribute__((packed)) s { ... }` writes it BETWEEN the
        // keyword and the tag, where it would otherwise be read as the tag.
        let mut outer = outer;
        outer.merge(self.attributes()?);
        let name = if self.peek().kind == Kind::Ident && !self.is_typename(self.peek()) {
            Some(self.ident()?)
        } else if self.peek().kind == Kind::Ident && !self.peek().is_punct("{") {
            // A tag may be spelled the same as a typedef name; the tag
            // namespace is separate - C11 6.2.3.
            Some(self.bump().text)
        } else {
            None
        };

        // And `struct s __attribute__((packed)) { ... }` writes it after the
        // tag, which gcc also accepts.
        outer.merge(self.attributes()?);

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
                // AN ANONYMOUS STRUCT OR UNION MEMBER - C11 6.7.2.1p13.
                //
                // This used to splice the inner fields in as if they were
                // members of the outer record, which lays each of them out
                // separately: the three members of
                // `union { uint32_t rw_flags; uint32_t fsync_flags; ... };`
                // took twelve bytes instead of four, and
                // `struct uv__io_uring_sqe` came out 88 bytes rather than 64.
                // Nothing in this compiler noticed. libuv's own
                // `STATIC_ASSERT(64 == sizeof(struct uv__io_uring_sqe))` did,
                // which is the whole argument for pointing a compiler at real
                // code: a wrong struct layout is a silent miscompile, and no
                // test I would have thought to write was going to find it.
                //
                // So the member is ONE field of the inner type, laid out as a
                // unit, and its members become aliases afterwards - see below.
                if matches!(self.types.kind(fbase), TyKind::Record(_)) {
                    fields.push(Field {
                        name: String::new(),
                        ty: fbase,
                        offset: 0,
                        bit_width: None,
                        bit_offset: 0,
                        align: None,
                    });
                }
                continue;
            }
            loop {
                let (fname, fty) = self.declarator(fbase)?;
                let mut fattrs = self.last_attrs;
                // `int x : 3 __attribute__((packed));` - after the width, too.
                let bits = if self.eat(":") {
                    let w = Some(self.const_expr()? as u32);
                    fattrs.merge(self.attributes()?);
                    w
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
                    // A `packed` on one member means that member alone is
                    // byte-aligned; `aligned(n)` raises it. Both are read
                    // from the declarator that has just been parsed.
                    align: if fattrs.packed { Some(1) } else { fattrs.aligned },
                });
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(";")?;
        }

        // `} __attribute__((packed));` is the other half of the same thing,
        // and it is the spelling glibc uses: `__EPOLL_PACKED` expands here.
        // It has to be read BEFORE the layout runs, which is why the layout
        // call moved below it.
        let mut attrs = self.attributes()?;
        attrs.merge(outer);
        self.layout(r, fields, is_union, attrs);

        // The members of an anonymous struct or union are NAMED IN THE
        // ENCLOSING RECORD, at their own offset inside it plus the offset the
        // layout gave the anonymous member. They are appended after the layout
        // so that it never sees them and never gives them space of their own.
        //
        // An anonymous member is recognised by having no name and a record
        // type: the only other nameless member C allows is a bit-field, and
        // that has a width. Scanning for it rather than remembering indices is
        // deliberate - the layout drops zero-width bit-fields, so an index
        // taken before it ran would point at the wrong field.
        let anon: Vec<(u64, TypeId)> = self.types.records[r]
            .fields
            .iter()
            .filter(|f| f.name.is_empty() && f.bit_width.is_none())
            .filter(|f| matches!(self.types.kind(f.ty), TyKind::Record(_)))
            .map(|f| (f.offset, f.ty))
            .collect();
        let mut aliases: Vec<Field> = Vec::new();
        for (at, inner) in anon {
            let TyKind::Record(ir) = *self.types.kind(inner) else { continue };
            for f in self.types.records[ir].fields.clone() {
                // The inner record's own anonymous members are skipped: their
                // members are already present in it as aliases, with offsets
                // relative to it, so one pass per level is enough.
                if f.name.is_empty() {
                    continue;
                }
                aliases.push(Field {
                    name: f.name,
                    ty: f.ty,
                    offset: at + f.offset,
                    bit_width: f.bit_width,
                    bit_offset: f.bit_offset,
                    align: f.align,
                });
            }
        }
        self.types.records[r].fields.extend(aliases);

        // A tagged definition is citable by its tag. An untagged one is not
        // citable at all on its own - it is reached through the typedef that
        // owns it, which publishes the same layout under its own name - so it
        // is not published here rather than being published nameless and
        // counted as a refusal.
        if let Some(n) = &name {
            self.publish_row(vec![n.clone()], id, RowKind::Layout, "", false, kw.loc);
        }
        Ok(id)
    }

    /// System V struct layout: each member at the next offset satisfying its
    /// alignment, the whole padded to its own alignment. Bit-fields are packed
    /// into the current storage unit until it cannot hold the next one.
    fn layout(&mut self, r: usize, fields: Vec<Field>, is_union: bool, attrs: Attrs) {
        let mut offset: u64 = 0;
        // PACKED MEANS EVERY MEMBER IS BYTE-ALIGNED, so the running alignment
        // starts and stays at 1 and `align_to` below becomes a no-op. The
        // record's own alignment is 1 too, which is what removes the tail
        // padding: `struct { uint32_t; union { ... 8 bytes ... }; }` is 12
        // bytes packed and 16 unpacked.
        let mut align: u64 = 1;
        let mut bit_unit_start: u64 = 0;
        let mut bits_used: u32 = 0;
        let mut out: Vec<Field> = Vec::with_capacity(fields.len());

        for mut f in fields {
            let fsize = self.types.size_of(f.ty);
            let falign = match (attrs.packed, f.align) {
                // A record-level `packed` wins over the member's own type,
                // and a member-level `aligned(n)` wins over the record-level
                // `packed` - which is gcc's rule and the only one that makes
                // `struct __attribute__((packed)) { char c; int i
                // __attribute__((aligned(4))); }` mean anything.
                (_, Some(n)) => n,
                (true, None) => 1,
                (false, None) => self.types.align_of(f.ty),
            };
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

        // `aligned(n)` raises the record's alignment, and therefore its
        // size, and it may be combined with `packed`: the members sit at
        // their byte offsets and the whole is padded out to n.
        if let Some(n) = attrs.aligned {
            align = align.max(n);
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

        // AN ENUM IS CITED THROUGH ITS CONSTANTS and essentially never through
        // its tag: a unit writes `UV_HANDLE_CLOSING` and the enum's own name
        // appears nowhere in it. 017 found that as a shipped silent failure - a
        // unit that used an enum constant was not rebuilt when the constant's
        // value changed - so every enumerator is a name this row answers to.
        let mut names: Vec<String> = Vec::new();
        if let Some(n) = &name {
            names.push(n.clone());
        }
        for (cn, _) in &self.types.enums[e].values {
            names.push(cn.clone());
        }
        self.publish_row(names, id, RowKind::Layout, "", false, kw.loc);
        Ok(id)
    }

    // ------------------------------------------------------- declarators

    /// `*`, then the direct declarator. Returns the name, if any, and the type
    /// built from the inside out.
    fn declarator(&mut self, base: TypeId) -> Result<(Option<String>, TypeId), Error> {
        let mut ty = base;
        self.asm_label = None;
        self.last_attrs = Attrs::default();
        // AN ATTRIBUTE CAN APPEAR AT EVERY SEAM OF A DECLARATOR, and once
        // glibc stopped deleting them this parser met all of them at once:
        // `extern int sprintf (...) __attribute__ ((__format__ (...)));` is
        // line 387 of stdio.h and was the first to arrive.
        //
        // Only `packed` and `aligned` reach a layout, and a layout belongs to
        // a record rather than to a declarator - so what is collected here is
        // read for its refusals and otherwise dropped. The parse has to
        // accept them wherever they are written even so, which is what these
        // three calls are for: before the pointers, after each `*`, and after
        // the whole declarator.
        let mut attrs = self.attributes()?;
        while self.eat("*") {
            ty = self.types.ptr(ty);
            // Qualifiers after a `*` belong to the pointer, and none of them
            // changes anything this compiler does yet.
            while self.eat("const") || self.eat("volatile") || self.eat("restrict") {}
            attrs.merge(self.attributes()?);
        }
        let out = self.direct_declarator(ty)?;
        // The label and any attributes may come in either order and both may
        // repeat: `... __asm__ ("fopen64") __attribute__ ((__malloc__))`.
        attrs.merge(self.attributes()?);
        self.asm_label = self.read_asm_label()?;
        attrs.merge(self.attributes()?);
        self.last_attrs = attrs;
        Ok(out)
    }

    /// `__asm__ ("name")` after a declarator: the symbol the object file must
    /// use. The string may be written as several adjacent literals, which is
    /// how glibc writes it - `__asm__ ("" "fopen64")`.
    fn read_asm_label(&mut self) -> Result<Option<String>, Error> {
        if !(self.peek().is_ident("__asm__") || self.peek().is_ident("__asm")) {
            return Ok(None);
        }
        // Only a PARENTHESISED string is a label. `__asm__ (...)` with
        // operands is a statement and is parsed elsewhere, and at this point
        // in a declaration it cannot appear.
        if !self.at(1).is_punct("(") || self.at(2).kind != Kind::Str {
            return Ok(None);
        }
        let kw = self.bump();
        self.expect("(")?;
        let mut name = String::new();
        while self.peek().kind == Kind::Str {
            let t = self.bump();
            name.push_str(&String::from_utf8_lossy(&string_bytes(&t.text)));
        }
        self.expect(")")?;
        if name.is_empty() {
            return Err(err(kw.loc, "an __asm__ label needs a symbol name"));
        }
        Ok(Some(name))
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
            } else if self.in_parameters > 0 {
                // A PARAMETER'S BOUND NEVER REACHES ITS TYPE - 6.7.6.3p7
                // adjusts the parameter to a pointer - so a bound that does
                // not fold is skipped rather than evaluated. `char p[n]` names
                // the preceding PARAMETER, which is not a value in any scope
                // this expression can see, so evaluating it refused the
                // function with "`n` has not been declared" and blamed the
                // program for naming its own argument.
                //
                // A bound that DOES fold is kept, so `char p[4]` is still the
                // type it always was and nothing that compiled before changes.
                let save = self.i;
                match self.conditional().ok().and_then(|e| fold(&e)) {
                    Some(v) => Some(v as u64),
                    None => {
                        self.i = save;
                        self.skip_to_bracket_close();
                        None
                    }
                }
            } else {
                // A BOUND THAT IS NOT CONSTANT IS A VARIABLE-LENGTH ARRAY.
                //
                // It used to be refused, and the refusal at least named the
                // feature - "expected a constant expression" sends whoever
                // reads it hunting for a typo in a program that is correct
                // C99. Naming it was not enough: the control builds these and
                // this front end did not, so a file of libuv's own
                // documentation was a failure with the paperwork filled in.
                //
                // The bound is kept rather than folded. `local_declaration`
                // takes it, puts its value in a local of its own and emits a
                // `Stmt::Alloca`; the type becomes an array with NO length,
                // which is what it is - the length is not a property of the
                // type here, it is a value the program computes.
                //
                // A malformed bound is still a parse error, because the
                // expression is parsed before anything is done with it.
                let loc = self.here();
                let e = self.conditional()?;
                match fold(&e) {
                    Some(v) => Some(v as u64),
                    None if self.vla_ok && self.vla_bound.is_none() => {
                        let e = self.rvalue(e);
                        self.vla_bound = Some((loc, e));
                        None
                    }
                    None => {
                        return Err(err(
                            loc,
                            "a variable-length array is not implemented here: only the \
outermost dimension of an ordinary local declaration may have a size the program \
computes, because that is the only place with somewhere to take the storage from",
                        ))
                    }
                }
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
        self.in_parameters += 1;
        let result = (|| -> Result<(), Error> {
            loop {
                if self.eat("...") {
                    variadic = true;
                    return Ok(());
                }
                let specs = self.declaration_specifiers()?;
                let base = specs.ty.unwrap_or_else(|| self.types.int_t());
                let (name, ty) = self.declarator(base)?;
                params.push(Param { name, ty });
                if !self.eat(",") {
                    return Ok(());
                }
            }
        })();
        self.in_parameters -= 1;
        result?;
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
        if self.peek().is_ident("__asm__")
            || self.peek().is_ident("__asm")
            || self.peek().is_ident("asm")
        {
            return self.asm_statement();
        }
        // `__auto_type x = e;` takes its type FROM the initialiser, so it
        // cannot go through the ordinary path, which needs the type before it
        // reads the declarator. GNU allows exactly one declarator with it, and
        // the initialiser is not optional - there would be nothing to infer
        // from. libuv uses it in three units.
        if self.peek().is_ident("__auto_type") {
            return self.auto_type_declaration();
        }
        // A declaration, if the first token can start one and it is not a
        // label. `x : ;` where x is a typedef is not valid C, so a following
        // `:` settles it.
        if self.is_typename(self.peek()) && !self.at(1).is_punct(":") {
            return self.local_declaration();
        }
        self.statement()
    }

    /// `__asm__ __volatile__ ("rep; nop" ::: "memory")`.
    ///
    /// The body is skipped as balanced parentheses rather than parsed: the
    /// operand syntax is a language of its own, and nothing here can act on it
    /// yet. What matters is that the statement is READ - so a unit containing
    /// one is a unit this compiler can parse - and that the code generator
    /// then REFUSES it. Quietly emitting nothing would drop a barrier or a
    /// hand-written instruction, and the program would be wrong in a way no
    /// diagnostic mentioned.
    fn asm_statement(&mut self) -> Result<Stmt, Error> {
        let loc = self.here();
        self.bump();
        let mut is_goto = false;
        while self.peek().kind == Kind::Ident
            && matches!(
                self.peek().text.as_str(),
                "volatile" | "__volatile" | "__volatile__" | "inline" | "__inline"
                    | "__inline__" | "goto"
            )
        {
            if self.peek().text == "goto" {
                is_goto = true;
            }
            self.bump();
        }
        self.expect("(")?;

        // The template: adjacent string literals concatenate, as everywhere
        // else in C.
        if self.peek().kind != Kind::Str {
            return Err(err(self.here(), "inline assembly needs a template string"));
        }
        let mut bytes = Vec::new();
        while self.peek().kind == Kind::Str {
            let t = self.bump();
            bytes.extend(string_bytes(&t.text));
        }
        let template = String::from_utf8_lossy(&bytes).to_string();

        let mut outputs = Vec::new();
        let mut inputs = Vec::new();
        let mut clobbers = Vec::new();
        if self.eat(":") {
            self.asm_operands(&mut outputs, false)?;
            if self.eat(":") {
                self.asm_operands(&mut inputs, true)?;
                if self.eat(":") {
                    while self.peek().kind == Kind::Str {
                        let t = self.bump();
                        clobbers.push(
                            String::from_utf8_lossy(&string_bytes(&t.text)).to_string(),
                        );
                        if !self.eat(",") {
                            break;
                        }
                    }
                    if self.eat(":") {
                        // `asm goto`'s label list. The jump leaves this
                        // statement for a label the code generator knows
                        // nothing about, so it is refused rather than guessed.
                        return Err(err(loc, "`asm goto` is not implemented"));
                    }
                }
            }
        }
        self.expect(")")?;
        let _ = self.eat(";");
        if is_goto {
            return Err(err(loc, "`asm goto` is not implemented"));
        }
        Ok(Stmt::Asm(Box::new(Asm {
            template,
            outputs,
            inputs,
            clobbers,
            loc,
        })))
    }

    /// `[name] "constraint" (expression)`, comma-separated, possibly none.
    ///
    /// AN INPUT IS AN RVALUE AND AN OUTPUT IS A PLACE, which is the difference
    /// that matters: without the conversion, `"r"(x)` loaded x's ADDRESS into
    /// the operand register and the assembly operated on a pointer. Ten of the
    /// fifteen assembly cases failed on it, and the five that passed were the
    /// ones that never needed a value - an output-only operand, an immediate,
    /// a memory operand.
    fn asm_operands(
        &mut self,
        out: &mut Vec<AsmOperand>,
        is_input: bool,
    ) -> Result<(), Error> {
        loop {
            if self.peek().kind != Kind::Str && !self.peek().is_punct("[") {
                return Ok(());
            }
            let loc = self.here();
            let name = if self.eat("[") {
                let n = self.ident()?;
                self.expect("]")?;
                Some(n)
            } else {
                None
            };
            if self.peek().kind != Kind::Str {
                return Err(err(loc, "an assembly operand needs a constraint string"));
            }
            let c = self.bump();
            let constraint =
                String::from_utf8_lossy(&string_bytes(&c.text)).to_string();
            self.expect("(")?;
            let expr = self.expression()?;
            let expr = if is_input { self.rvalue(expr) } else { expr };
            self.expect(")")?;
            out.push(AsmOperand { name, constraint, expr });
            if !self.eat(",") {
                return Ok(());
            }
        }
    }

    fn auto_type_declaration(&mut self) -> Result<Stmt, Error> {
        let loc = self.here();
        self.bump();
        let name = self.ident()?;
        if !self.eat("=") {
            return Err(err(loc, "`__auto_type` needs an initialiser to take its type from"));
        }
        let rhs = self.assignment()?;
        let rhs = self.rvalue(rhs);
        // The DECLARED type is the initialiser's after the array-to-pointer
        // and function-to-pointer conversions, which is what `rvalue` has
        // already applied - a `__auto_type` of array type would otherwise be a
        // local that cannot be assigned.
        let ty = rhs.ty;
        let idx = self.locals.len();
        self.locals.push(Local {
            name: name.clone(),
            ty,
            offset: 0,
            is_param: false,
            vla_size: None,
        });
        self.declare(&name, Sym::Local(idx));
        let place = Expr { kind: ExprKind::Local(idx), ty, loc };
        let assign = self.make_assign(place, rhs, loc)?;
        self.expect(";")?;
        Ok(Stmt::Block(vec![Stmt::Expr(assign)]))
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
            // THE ONE PLACE A SIZE THE PROGRAM COMPUTES IS ACCEPTED. See
            // `vla_ok`: everywhere else there is nowhere to put the storage,
            // so the refusal there is the right answer rather than a gap.
            self.vla_ok = true;
            let declared = self.declarator(base);
            self.vla_ok = false;
            let (name, ty) = declared?;
            let vla = self.vla_bound.take();
            let Some(name) = name else {
                return Err(err(loc, "a declaration needs a name"));
            };
            if vla.is_some() && (specs.is_typedef || specs.is_extern || specs.is_static) {
                return Err(err(
                    loc,
                    "a variable-length array is not implemented here: only the \
outermost dimension of an ordinary local declaration may have a size the program \
computes, because that is the only place with somewhere to take the storage from",
                ));
            }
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
                let ty = self.complete_array(ty, &init);
                self.unit.globals.push(Global {
                    is_comdat: false,
                    name: label.clone(),
                    ty,
                    init,
                    is_static: true,
                    is_extern: false,
                    loc,
                });
                self.declare(&name, Sym::Global(label, ty));
            } else if let Some((vloc, count)) = vla {
                // A VARIABLE-LENGTH ARRAY IS TWO LOCALS AND TWO STATEMENTS.
                //
                // The first local holds the byte count, computed here as the
                // bound times the element size - so the multiplication is
                // done once, in the program's own arithmetic, and `sizeof p`
                // is a load of it. The second holds the POINTER the allocation
                // returns, which is why its own type contributing no size
                // costs nothing.
                //
                // The two statements are an ordinary assignment and the
                // allocation, in that order, because the allocation reads what
                // the assignment wrote.
                let TyKind::Array(elem, None) = *self.types.kind(ty) else {
                    return Err(err(
                        vloc,
                        "a variable-length array is not implemented here: only the \
outermost dimension of an ordinary local declaration may have a size the program \
computes, because that is the only place with somewhere to take the storage from",
                    ));
                };
                let esz = self.types.size_of(elem);
                if esz == 0 {
                    return Err(err(
                        vloc,
                        format!(
                            "`{name}` is an array of an incomplete type, so its size \
cannot be computed"
                        ),
                    ));
                }
                if self.peek().is_punct("=") {
                    // C11 6.7.9p3. The control refuses it too, so this is not
                    // a gap - it is the rule.
                    return Err(err(
                        vloc,
                        format!("`{name}` has a size the program computes, so it \
cannot have an initialiser"),
                    ));
                }
                let ul = self.types.int(IntKind::Long, false);
                let count = self.convert(count, ul);
                let each = Expr { kind: ExprKind::Int(esz as i64), ty: ul, loc };
                let bytes = self.make_binary(BinOp::Mul, count, each, loc)?;
                let sidx = self.locals.len();
                self.locals.push(Local {
                    name: format!(".Lvlasz{sidx}"),
                    ty: ul,
                    offset: 0,
                    is_param: false,
                    vla_size: None,
                });
                let idx = self.locals.len();
                self.locals.push(Local {
                    name: name.clone(),
                    ty,
                    offset: 0,
                    is_param: false,
                    vla_size: Some(sidx),
                });
                self.declare(&name, Sym::Local(idx));
                let place = Expr { kind: ExprKind::Local(sidx), ty: ul, loc };
                let set = self.make_assign(place, bytes, loc)?;
                stmts.push(Stmt::Expr(set));
                stmts.push(Stmt::Alloca(idx));
            } else {
                let idx = self.locals.len();
                self.locals.push(Local {
                    name: name.clone(),
                    ty,
                    offset: 0,
                    is_param: false,
                    vla_size: None,
                });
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
            let rhs = self.assign_rhs(&lhs, rhs);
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
        // `__extension__` ALSO PREFIXES AN EXPRESSION. It is accepted as a
        // declaration specifier already, but glibc's `<stdatomic.h>` writes
        // every one of its macros as `(__extension__ ({ ... }))` - the keyword
        // is there to stop `-pedantic` warning about the statement expression
        // that follows it - so without this, C11 atomics do not compile.
        // It means nothing to this compiler, which warns about nothing yet.
        while self.peek().is_ident("__extension__") {
            self.bump();
        }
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
            // `sizeof` OF A VARIABLE-LENGTH ARRAY IS NOT A CONSTANT, and C99
            // 6.5.3.4p2 says so: it is evaluated, and the value is the size
            // this array actually got. The byte count is already in a local of
            // its own - see `Local::vla_size` - so the answer is that local.
            if let ExprKind::Local(i) = e.kind {
                if let Some(s) = self.locals[i].vla_size {
                    let ut = self.types.int(IntKind::Long, false);
                    return Ok(Expr { kind: ExprKind::Local(s), ty: ut, loc });
                }
            }
            let n = self.types.size_of(e.ty) as i64;
            let ut = self.types.int(IntKind::Long, false);
            return Ok(Expr { kind: ExprKind::Int(n), ty: ut, loc });
        }
        // `offsetof` is not a library function: glibc's `stddef.h` defines it
        // as `__builtin_offsetof`, so a compiler that does not provide it
        // cannot read a header that uses `offsetof` - nine of libuv's units.
        // It is a constant, computed from the layout.
        if self.peek().is_ident("__builtin_offsetof") {
            self.bump();
            self.expect("(")?;
            let ty = self.type_name()?;
            self.expect(",")?;
            let off = self.member_designator(ty)?;
            self.expect(")")?;
            let ut = self.types.int(IntKind::Long, false);
            return Ok(Expr { kind: ExprKind::Int(off as i64), ty: ut, loc });
        }
        // THE VARARGS BUILTINS. gcc's `stdarg.h` defines `va_start`,
        // `va_arg`, `va_end` and `va_copy` as calls to these, so a compiler
        // that does not provide them cannot compile any variadic function -
        // and `uv__log` and libuv's `loop.c` are two of them.
        //
        // `ap` is a `va_list`, which is `__va_list_tag[1]`, so using it as a
        // value decays it to a pointer to the one element. That is the address
        // every one of these wants, and it is why the array-of-one spelling is
        // the right one rather than a plain struct.
        if self.peek().is_ident("__builtin_va_start") {
            self.bump();
            self.expect("(")?;
            let ap = self.va_list_arg()?;
            // The second argument names the last named parameter. Nothing is
            // computed from it here: the counts come from the function's own
            // parameter list, which is where they are actually known.
            if self.eat(",") {
                let _ = self.assignment()?;
            }
            self.expect(")")?;
            return Ok(Expr { kind: ExprKind::VaStart(Box::new(ap)), ty: VOID, loc });
        }
        if self.peek().is_ident("__builtin_va_arg") {
            self.bump();
            self.expect("(")?;
            let ap = self.va_list_arg()?;
            self.expect(",")?;
            let ty = self.type_name()?;
            self.expect(")")?;
            let ty = self.types.decay(ty);
            return Ok(Expr { kind: ExprKind::VaArg(Box::new(ap)), ty, loc });
        }
        if self.peek().is_ident("__builtin_va_end") {
            self.bump();
            self.expect("(")?;
            let ap = self.va_list_arg()?;
            self.expect(")")?;
            // Nothing to release on this ABI, but the operand is still
            // evaluated: it may have side effects.
            return Ok(Expr { kind: ExprKind::Comma(
                Box::new(ap),
                Box::new(Expr { kind: ExprKind::Int(0), ty: VOID, loc }),
            ), ty: VOID, loc });
        }
        if self.peek().is_ident("__builtin_va_copy") {
            self.bump();
            self.expect("(")?;
            let dst = self.va_list_arg()?;
            self.expect(",")?;
            let src = self.va_list_arg()?;
            self.expect(")")?;
            // A `va_list` is one struct, so a copy is a struct assignment -
            // which codegen already does, byte by byte.
            let Some(inner) = self.types.target(dst.ty) else {
                return Err(err(loc, "`va_copy` needs two va_lists"));
            };
            let d = Expr { kind: ExprKind::Deref(Box::new(dst)), ty: inner, loc };
            let s = Expr { kind: ExprKind::Deref(Box::new(src)), ty: inner, loc };
            let s = self.rvalue(s);
            return self.make_assign(d, s, loc);
        }
        // THE ATOMIC BUILTINS, which C11's `<stdatomic.h>` is written in
        // terms of. `_Atomic` as a qualifier is dropped by this compiler, so
        // the atomicity has to come from here - and it does: every one of
        // these lowers to a `lock`-prefixed instruction or to `xchg`, which is
        // atomic on x86 without one.
        //
        // The generic forms (`__atomic_load`, `__atomic_store`,
        // `__atomic_exchange`, `__atomic_compare_exchange`) take POINTERS to
        // the values rather than the values, because gcc's macros have to work
        // for any type. The `_n` forms take the value directly.
        if self.peek().kind == Kind::Ident
            && (self.peek().text.starts_with("__atomic_")
                || self.peek().text.starts_with("__c11_atomic_"))
        {
            if let Some(e) = self.atomic_builtin()? {
                return Ok(e);
            }
        }
        if self.peek().is_ident("_Alignof")
            || self.peek().is_ident("__alignof__")
            || self.peek().is_ident("__alignof")
        {
            self.bump();
            self.expect("(")?;
            let ty = self.type_name()?;
            self.expect(")")?;
            let n = self.types.align_of(ty) as i64;
            let ut = self.types.int(IntKind::Long, false);
            return Ok(Expr { kind: ExprKind::Int(n), ty: ut, loc });
        }
        // A cast - or a COMPOUND LITERAL, which starts the same way and is
        // told apart by the `{` after the closing parenthesis. C99 6.5.2.5.
        if self.peek().is_punct("(") && self.is_typename(self.at(1)) {
            self.bump();
            let ty = self.type_name()?;
            self.expect(")")?;
            if self.peek().is_punct("{") {
                let lit = self.compound_literal(ty, loc)?;
                return self.postfix_suffixes(lit);
            }
            let e = self.unary()?;
            let e = self.rvalue(e);
            return Ok(self.cast(e, ty));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr, Error> {
        let e = self.primary()?;
        self.postfix_suffixes(e)
    }

    /// The `[i]`, `.m`, `->m`, `(args)` and `++`/`--` suffixes, applied to an
    /// expression that has already been parsed. Separate from `postfix` because
    /// a COMPOUND LITERAL is a postfix-expression too - C99's grammar puts it
    /// right beside an identifier - so `(int[3]){1,2,3}[1]` is valid, and
    /// returning the literal straight out of `unary` left the `[1]` for the
    /// statement parser to trip over.
    fn postfix_suffixes(&mut self, e: Expr) -> Result<Expr, Error> {
        let mut e = e;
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
                // `f().member` - the call's result needs an address before a
                // member of it can have one.
                let base = self.materialise(e);
                e = self.member(base, &name, loc)?;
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

    /// The byte offset of a member designator inside `ty`, for
    /// `__builtin_offsetof`. The designator is a member name followed by any
    /// number of `.member` and `[index]` steps, so `offsetof(struct s, a.b[2])`
    /// is one designator and not three.
    fn member_designator(&mut self, ty: TypeId) -> Result<u64, Error> {
        let loc = self.here();
        let name = self.bump();
        if name.kind != Kind::Ident {
            return Err(err(loc, "a member name was expected"));
        }
        let mut off = self.field_offset(ty, &name.text, loc)?;
        let mut cur = self.field_type(ty, &name.text, loc)?;
        loop {
            if self.eat(".") {
                let f = self.bump();
                if f.kind != Kind::Ident {
                    return Err(err(loc, "a member name was expected after `.`"));
                }
                off += self.field_offset(cur, &f.text, loc)?;
                cur = self.field_type(cur, &f.text, loc)?;
                continue;
            }
            if self.eat("[") {
                let n = self.const_expr()?;
                self.expect("]")?;
                let Some(elem) = self.types.target(cur) else {
                    return Err(err(
                        loc,
                        format!("{} cannot be indexed", self.types.name_of(cur)),
                    ));
                };
                off += self.types.size_of(elem) * n.max(0) as u64;
                cur = elem;
                continue;
            }
            return Ok(off);
        }
    }

    /// One of gcc's `__atomic_*` builtins, or `None` if the name is not one
    /// this compiler knows - in which case it is left to fail as an undeclared
    /// identifier, which is more honest than pretending to support it.
    fn atomic_builtin(&mut self) -> Result<Option<Expr>, Error> {
        let loc = self.here();
        let name = self.peek().text.clone();
        // A plain load needs no instruction of its own on x86: an aligned load
        // of at most eight bytes is atomic, and even a sequentially consistent
        // one is a plain `mov`. A STORE is not - a `mov` would allow a later
        // load to be reordered before it - so that one goes through `xchg`.
        let simple_load = name == "__atomic_load"
            || name == "__atomic_load_n"
            || name == "__c11_atomic_load";
        // CLANG'S OWN SPELLING OF THE SAME FAMILY. `<stdatomic.h>` is the
        // compiler's header, not the library's, so which spelling a unit uses
        // is decided by whose headers are on the include path - and keying a
        // build that uses clang's means reading clang's.
        //
        // Every one of these takes the VALUE rather than a pointer to it, like
        // gcc's `_n` forms, so `generic` stays false for all of them below.
        // `expected` in a compare-exchange is a pointer in both families,
        // because a failed exchange writes the current value back through it.
        let op = match name.as_str() {
            // A plain store is all `atomic_init` is: it is specified as
            // non-atomic initialisation, so `xchg` is stronger than required
            // and never weaker.
            "__c11_atomic_init" | "__c11_atomic_store" | "__c11_atomic_exchange" => {
                AtomicOp::Xchg
            }
            "__c11_atomic_fetch_add" => AtomicOp::Add,
            "__c11_atomic_fetch_sub" => AtomicOp::Sub,
            "__c11_atomic_fetch_and" => AtomicOp::And,
            "__c11_atomic_fetch_or" => AtomicOp::Or,
            "__c11_atomic_fetch_xor" => AtomicOp::Xor,
            "__c11_atomic_compare_exchange_strong"
            | "__c11_atomic_compare_exchange_weak" => AtomicOp::CompareExchange,
            // The fences have no pointer operand and no lowering here. Left to
            // fail as an undeclared identifier: a fence this compiler quietly
            // dropped would be a silent wrong answer, which is the reason
            // `__attribute__((mode))` is refused by name rather than ignored.
            _ if name.starts_with("__c11_atomic_") && !simple_load => return Ok(None),
            "__atomic_store" | "__atomic_store_n" | "__atomic_exchange"
            | "__atomic_exchange_n" => AtomicOp::Xchg,
            "__atomic_fetch_add" => AtomicOp::Add,
            "__atomic_fetch_sub" => AtomicOp::Sub,
            "__atomic_fetch_and" => AtomicOp::And,
            "__atomic_fetch_or" => AtomicOp::Or,
            "__atomic_fetch_xor" => AtomicOp::Xor,
            "__atomic_compare_exchange" | "__atomic_compare_exchange_n" => {
                AtomicOp::CompareExchange
            }
            _ if simple_load => AtomicOp::Xchg, // unused
            _ => return Ok(None),
        };
        // ONLY FOUR OF THEM HAVE A GENERIC FORM. `__atomic_load`,
        // `__atomic_store`, `__atomic_exchange` and
        // `__atomic_compare_exchange` take pointers to the values, and their
        // `_n` spellings take the values. The `__atomic_fetch_*` family has no
        // `_n` spelling at all and always takes the value, so deciding this
        // from the absence of the suffix made `__atomic_fetch_add(&v, 5, 5)`
        // demand a pointer to 5.
        let generic = !name.ends_with("_n")
            && matches!(
                name.as_str(),
                "__atomic_load" | "__atomic_store" | "__atomic_exchange"
                    | "__atomic_compare_exchange"
            );
        self.bump();
        self.expect("(")?;
        let ptr = self.assignment()?;
        let ptr = self.rvalue(ptr);
        let Some(inner) = self.types.target(ptr.ty) else {
            return Err(err(loc, format!("`{name}` needs a pointer")));
        };
        let width = self.types.size_of(inner);
        if width == 0 || width > 8 || !width.is_power_of_two() {
            return Err(err(
                loc,
                format!(
                    "`{name}` on a {}-byte object has no single instruction on this target, and a lock-free one cannot be synthesised",
                    width
                ),
            ));
        }

        if simple_load {
            // `__atomic_load(p, ret, mo)` writes through `ret`;
            // `__atomic_load_n(p, mo)` returns the value.
            if generic {
                self.expect(",")?;
                let ret = self.assignment()?;
                let ret = self.rvalue(ret);
                self.expect(",")?;
                let _ = self.assignment()?;
                self.expect(")")?;
                let Some(rinner) = self.types.target(ret.ty) else {
                    return Err(err(loc, format!("`{name}` needs a pointer to write to")));
                };
                let src = Expr { kind: ExprKind::Deref(Box::new(ptr)), ty: inner, loc };
                let src = self.rvalue(src);
                let dst = Expr { kind: ExprKind::Deref(Box::new(ret)), ty: rinner, loc };
                return Ok(Some(self.make_assign(dst, src, loc)?));
            }
            self.expect(",")?;
            let _ = self.assignment()?;
            self.expect(")")?;
            let src = Expr { kind: ExprKind::Deref(Box::new(ptr)), ty: inner, loc };
            return Ok(Some(self.rvalue(src)));
        }

        if op == AtomicOp::CompareExchange {
            // (ptr, expected, desired, weak, success_order, failure_order).
            // `_n` passes the desired value directly; the generic form passes
            // its address. `expected` is a pointer in both, because a failed
            // exchange writes the current value back through it.
            self.expect(",")?;
            let exp = self.assignment()?;
            let exp = self.rvalue(exp);
            self.expect(",")?;
            let des = self.assignment()?;
            let mut des = self.rvalue(des);
            if generic {
                let Some(dinner) = self.types.target(des.ty) else {
                    return Err(err(loc, format!("`{name}` needs a pointer to the desired value")));
                };
                let d = Expr { kind: ExprKind::Deref(Box::new(des)), ty: dinner, loc };
                des = self.rvalue(d);
            }
            while self.eat(",") {
                let _ = self.assignment()?;
            }
            self.expect(")")?;
            let bool_t = self.types.int(IntKind::Bool, false);
            return Ok(Some(Expr {
                kind: ExprKind::Atomic(op, Box::new(ptr), Box::new(des), Some(Box::new(exp))),
                ty: bool_t,
                loc,
            }));
        }

        // The remaining forms take one value and a memory order.
        self.expect(",")?;
        let val = self.assignment()?;
        let mut val = self.rvalue(val);
        // Only gcc's GENERIC `__atomic_exchange` writes the old value through
        // a third pointer. Clang's `__c11_atomic_exchange` returns it, so it
        // must not be caught by this.
        let is_exchange = name.starts_with("__atomic_exchange");
        let mut ret: Option<Expr> = None;
        if generic {
            let Some(vinner) = self.types.target(val.ty) else {
                return Err(err(loc, format!("`{name}` needs a pointer to the value")));
            };
            let v = Expr { kind: ExprKind::Deref(Box::new(val)), ty: vinner, loc };
            val = self.rvalue(v);
            if is_exchange {
                // `__atomic_exchange(ptr, val, ret, mo)` writes the old value
                // through its third argument.
                self.expect(",")?;
                let r = self.assignment()?;
                ret = Some(self.rvalue(r));
            }
        }
        while self.eat(",") {
            let _ = self.assignment()?;
        }
        self.expect(")")?;
        let val = self.convert(val, inner);
        let rmw = Expr {
            kind: ExprKind::Atomic(op, Box::new(ptr), Box::new(val), None),
            ty: inner,
            loc,
        };
        if let Some(r) = ret {
            let Some(rinner) = self.types.target(r.ty) else {
                return Err(err(loc, format!("`{name}` needs a pointer to write to")));
            };
            let dst = Expr { kind: ExprKind::Deref(Box::new(r)), ty: rinner, loc };
            return Ok(Some(self.make_assign(dst, rmw, loc)?));
        }
        Ok(Some(rmw))
    }

    /// One `va_list` argument of a varargs builtin, as a pointer to its
    /// `__va_list_tag`.
    fn va_list_arg(&mut self) -> Result<Expr, Error> {
        let loc = self.here();
        let e = self.assignment()?;
        let e = self.rvalue(e);
        if !self.types.is_ptr(e.ty) {
            return Err(err(
                loc,
                format!("a va_list was expected here, not {}", self.types.name_of(e.ty)),
            ));
        }
        Ok(e)
    }

    fn field_index(&self, ty: TypeId, name: &str, loc: Loc) -> Result<(usize, usize), Error> {
        let TyKind::Record(r) = *self.types.kind(ty) else {
            return Err(err(loc, format!("{} has no members", self.types.name_of(ty))));
        };
        let Some(i) = self.types.records[r].fields.iter().position(|f| f.name == name) else {
            return Err(err(
                loc,
                format!("{} has no member named `{}`", self.types.name_of(ty), name),
            ));
        };
        Ok((r, i))
    }

    fn field_offset(&self, ty: TypeId, name: &str, loc: Loc) -> Result<u64, Error> {
        let (r, i) = self.field_index(ty, name, loc)?;
        Ok(self.types.records[r].fields[i].offset)
    }

    fn field_type(&self, ty: TypeId, name: &str, loc: Loc) -> Result<TypeId, Error> {
        let (r, i) = self.field_index(ty, name, loc)?;
        Ok(self.types.records[r].fields[i].ty)
    }

    /// A compound literal, `(struct timespec){a, b}`.
    ///
    /// It is an UNNAMED OBJECT with the enclosing block's lifetime, so it gets
    /// a frame slot like any local. Its initialisation has to happen as part
    /// of evaluating an expression, which is what the comma operator is for:
    /// the result is `(tmp.a = x, tmp.b = y, tmp)`. Emitting the assignments
    /// as statements, the way a declaration's initialiser does, would put them
    /// outside the expression that contains them - and a compound literal in a
    /// `?:` arm would then be built whichever way the condition went.
    fn compound_literal(&mut self, ty: TypeId, loc: Loc) -> Result<Expr, Error> {
        if !self.in_func {
            return Err(err(
                loc,
                "a compound literal at file scope needs a static object, which is not \
implemented",
            ));
        }
        let idx = self.locals.len();
        self.locals.push(Local {
            name: format!(".Lcl{idx}"),
            ty,
            offset: 0,
            is_param: false,
            vla_size: None,
        });
        let place = Expr { kind: ExprKind::Local(idx), ty, loc };
        let mut steps: Vec<Expr> = Vec::new();
        self.compound_literal_parts(&place, ty, 0, &mut steps, loc)?;

        // THE RESULT MUST STILL BE A PLACE. C99 6.5.2.5p4 makes a compound
        // literal an lvalue, so `&(struct p){3, 4}` and `(int[3]){1,2,3}[1]`
        // are both legal - and libuv's `(struct timespec){UTIME_NOW, ...}` is
        // only useful because of it.
        //
        // A comma expression is not a place, so returning `(a = x, tmp)` gave
        // "this expression has no address". Producing the ADDRESS through the
        // comma chain and dereferencing it keeps both halves: the assignments
        // run when the address is computed, and `*p` is a place, so taking its
        // address again just cancels the dereference.
        let pty = self.types.ptr(ty);
        let mut out = Expr { kind: ExprKind::Addr(Box::new(place)), ty: pty, loc };
        for st in steps.into_iter().rev() {
            out = Expr { kind: ExprKind::Comma(Box::new(st), Box::new(out)), ty: pty, loc };
        }
        Ok(Expr { kind: ExprKind::Deref(Box::new(out)), ty, loc })
    }

    /// One brace level of a compound literal, as assignments into `base` at
    /// `at` bytes.
    fn compound_literal_parts(
        &mut self,
        base: &Expr,
        ty: TypeId,
        at: u64,
        out: &mut Vec<Expr>,
        loc: Loc,
    ) -> Result<(), Error> {
        self.expect("{")?;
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
        let mut k = 0usize;
        while !self.eat("}") {
            if self.done() {
                return Err(err(loc, "unterminated compound literal"));
            }
            if let Some(sel) = self.designator(ty, loc)? {
                k = sel;
            }
            let Some((off, ety)) = kinds.get(k).copied() else {
                return Err(err(self.here(), "too many initialisers"));
            };
            if self.peek().is_punct("{") {
                self.compound_literal_parts(base, ety, at + off, out, loc)?;
            } else {
                let rhs = self.assignment()?;
                let rhs = self.rvalue(rhs);
                let place = self.byte_offset_place(base, at + off, ety, loc)?;
                out.push(self.make_assign(place, rhs, loc)?);
            }
            k += 1;
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        Ok(())
    }

    /// `*(T *)((char *)&base + off)` - the place `off` bytes into an object,
    /// which is how an initialiser reaches a member without naming it.
    fn byte_offset_place(
        &mut self,
        base: &Expr,
        off: u64,
        ety: TypeId,
        loc: Loc,
    ) -> Result<Expr, Error> {
        let addr = self.address_of(base.clone(), loc)?;
        let long = self.types.long_t();
        let k = Expr { kind: ExprKind::Int(off as i64), ty: long, loc };
        let ch = self.types.char_t();
        let cptr = self.types.ptr(ch);
        let addr = self.cast(addr, cptr);
        let sum = self.make_binary(BinOp::Add, addr, k, loc)?;
        let eptr = self.types.ptr(ety);
        let sum = self.cast(sum, eptr);
        Ok(Expr { kind: ExprKind::Deref(Box::new(sum)), ty: ety, loc })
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
            // `({ ... })`, a GNU statement expression. glibc writes `CPU_SET`
            // and several `<sys/...>` macros with one, so this is the
            // difference between reading a real header and not.
            if self.at(1).is_punct("{") {
                self.bump();
                let mut body = self.compound_statement()?;
                self.expect(")")?;
                // Its value is the last statement's, if that statement is an
                // expression. If it is not, the value is void - which is what
                // GNU says too, and using it is then an error where it is used
                // rather than here.
                // THE VALUE NEEDS AN RVALUE CONVERSION, which an expression
                // STATEMENT does not: `tmp;` on its own is allowed to be the
                // place itself, because nothing reads it. Lifting it to be the
                // value of the enclosing expression makes something read it -
                // and without this, `({ ...; tmp; })` produced the ADDRESS of
                // tmp. Every C11 atomic went through that path, so
                // `atomic_load_explicit(&v, memory_order_relaxed)` on a 17
                // returned a stack address instead.
                let value = match body.pop() {
                    Some(Stmt::Expr(e)) => self.rvalue(e),
                    Some(other) => {
                        body.push(other);
                        Expr { kind: ExprKind::Int(0), ty: VOID, loc: t.loc }
                    }
                    None => Expr { kind: ExprKind::Int(0), ty: VOID, loc: t.loc },
                };
                let ty = value.ty;
                return Ok(Expr {
                    kind: ExprKind::StmtExpr(body, Box::new(value)),
                    ty,
                    loc: t.loc,
                });
            }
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
                    // AN UNDECLARED NAME CALLED AS A FUNCTION IS DECLARED
                    // `int ()`, WHICH IS C89's RULE AND WHAT `cc` STILL DOES.
                    //
                    // This was a refusal, and the reason given for it was that
                    // a call to a function nobody declared is how a
                    // wrong-sized return value gets through. That is true, and
                    // it was still the wrong trade: C99 removed the rule, gcc
                    // 13 only warns, and the refusal made this compiler
                    // stricter than the control on exactly one unit of libuv -
                    // `bsd-proctitle.c` calls `setproctitle`, which nothing on
                    // this machine declares. A front end that cannot build
                    // what the control builds is red, however carefully the
                    // difference is written down.
                    //
                    // The declaration goes in the INNERMOST BLOCK, where C89
                    // 6.3.2.2 put it, so it leaves scope with the block and a
                    // real declaration later in the file is checked against
                    // nothing stale. No prototype means every argument takes
                    // the default promotions, which is what the call path
                    // already does for a declaration somebody wrote `int f()`
                    // by hand - so this adds a declaration and no new rule.
                    None if self.peek().is_punct("(") => {
                        let ret = self.types.int_t();
                        let ty = self.types.add(TyKind::Func(FuncTy {
                            ret,
                            params: Vec::new(),
                            variadic: false,
                            has_proto: false,
                        }));
                        self.declare(&t.text, Sym::Global(t.text.clone(), ty));
                        Ok(Expr {
                            kind: ExprKind::Global(t.text.clone()),
                            ty,
                            loc: t.loc,
                        })
                    }
                    // A name that is not called is still a name nobody
                    // declared, and C89's rule never covered one.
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

    /// A CALL THAT RETURNS A STRUCT IS GIVEN SOMEWHERE TO PUT IT.
    ///
    /// Every other struct value in this tree is a PLACE - a local, a global, a
    /// member, a dereference - and codegen represents a struct value by the
    /// address of its storage, because no register is wide enough to hold one.
    /// A call's result has no storage of its own: it arrives in registers, or in
    /// a buffer the caller nominates. So the call is bound to an unnamed local,
    /// exactly as a compound literal is, and the expression becomes that local:
    ///
    ///     f(x)   ->   *(tmp = f(x), &tmp)
    ///
    /// which keeps the one invariant codegen needs - a struct value always has
    /// an address - and makes `f(x).member` work for free.
    ///
    /// THIS RUNS WHERE THE VALUE IS WANTED, not where the call is built. Doing
    /// it in `postfix_suffixes` would also make `f() = x` an assignment to a
    /// place, and `cc` rejects that: accepting it would be a program no other
    /// compiler takes. A call whose value is DISCARDED is left alone, and
    /// codegen gives it a scratch buffer if the ABI needs one.
    ///
    /// The comma's right operand is reached through as well, because
    /// `expression` builds one out of operands that were never passed through
    /// here: `(void)0, f()` as a struct value would otherwise be a call with
    /// nowhere to land.
    fn materialise(&mut self, e: Expr) -> Expr {
        if !self.in_func || !matches!(self.types.kind(e.ty), TyKind::Record(_)) {
            return e;
        }
        let ty = e.ty;
        let loc = e.loc;
        match e.kind {
            ExprKind::Comma(a, b) => {
                let b = self.materialise(*b);
                let bty = b.ty;
                Expr { kind: ExprKind::Comma(a, Box::new(b)), ty: bty, loc }
            }
            ExprKind::Call(..) => {
                let idx = self.locals.len();
                self.locals.push(Local {
                    name: format!(".Lrv{idx}"),
                    ty,
                    offset: 0,
                    is_param: false,
                    vla_size: None,
                });
                let place = Expr { kind: ExprKind::Local(idx), ty, loc };
                let assign = Expr {
                    kind: ExprKind::Assign(Box::new(place.clone()), Box::new(e)),
                    ty,
                    loc,
                };
                let pty = self.types.ptr(ty);
                let addr = Expr { kind: ExprKind::Addr(Box::new(place)), ty: pty, loc };
                let comma = Expr {
                    kind: ExprKind::Comma(Box::new(assign), Box::new(addr)),
                    ty: pty,
                    loc,
                };
                Expr { kind: ExprKind::Deref(Box::new(comma)), ty, loc }
            }
            other => Expr { kind: other, ty, loc },
        }
    }

    /// The right-hand side of an assignment.
    ///
    /// A struct-returning call is left as a CALL when the destination can
    /// receive it directly, rather than going through `materialise`: codegen can
    /// hand the call the destination itself, so binding it to an unnamed local
    /// first would cost a second copy of the struct for nothing.
    fn assign_rhs(&mut self, lhs: &Expr, rhs: Expr) -> Expr {
        if matches!(rhs.kind, ExprKind::Call(..))
            && matches!(self.types.kind(rhs.ty), TyKind::Record(_))
            && is_place(&lhs.kind)
            && self.types.compatible(lhs.ty, rhs.ty)
        {
            return rhs;
        }
        self.rvalue(rhs)
    }

    /// Wrap a place in a load, or decay an array or function to its address.
    fn rvalue(&mut self, e: Expr) -> Expr {
        let e = self.materialise(e);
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

    /// EVERY ADJACENT STRING LITERAL, JOINED, WHICH IS WHAT C MEANS BY THEM.
    ///
    /// Translation phase 6: `\"a\" \"b\"` is one literal spelled in two pieces,
    /// and a C program that wraps a long message across two lines is the common
    /// case rather than a curiosity. The expression path has always read a run
    /// of them; the two initialiser paths read exactly one and then demanded a
    /// `;`, so the whole translation unit was refused.
    ///
    /// Measured over every C file in libuv: three of its files, and all three
    /// of the shapes a real tree uses - a message continued across two lines in
    /// `test-spawn.c`, a macro argument wrapped as `\"\" input \"\"` so that it
    /// must be a literal in `test-idna.c`, and `\"\\0\" NAME \"\\0\"` building an
    /// abstract-socket name in `test-pipe-getsockname.c`. None of them is
    /// exotic and none of them compiled.
    fn string_run(&mut self) -> Vec<u8> {
        let mut bytes = Vec::new();
        while self.peek().kind == Kind::Str {
            let t = self.bump();
            bytes.extend(string_bytes(&t.text));
        }
        bytes
    }

    fn local_initialiser(
        &mut self,
        idx: usize,
        ty: TypeId,
        loc: Loc,
    ) -> Result<Vec<Stmt>, Error> {
        let mut out = Vec::new();
        if self.peek().is_punct("{") {
            // ZERO FIRST. C99 6.7.8p19: every member or element a brace
            // initialiser does not mention is initialised as if it had static
            // storage duration - that is, to zero. Only assigning the ones
            // that are named leaves the rest holding whatever the frame held,
            // which is how `struct p a = { 7 };` returned 190 where the real
            // compiler returned 7. Zeroing the whole object first is also what
            // gcc emits, and it costs nothing in the common case where the
            // initialiser is complete.
            out.push(Stmt::Zero(idx));
            let n = self.init_aggregate_local(idx, ty, 0, &mut out, loc)?;
            // `int a[] = { 5, 6, 7 }` gets its length here. Without it the
            // frame slot has no size and `sizeof a` is 0, which is the same
            // defect as for a static - see `complete_array`. The patch lands
            // after the elements are parsed, and the frame is laid out after
            // the whole function is, so the slot comes out the right size.
            if let TyKind::Array(elem, None) = *self.types.kind(ty) {
                self.locals[idx].ty = self.types.array(elem, Some(n as u64));
            }
            return Ok(out);
        }
        // `char s[] = "abc"` copies the bytes rather than pointing at them.
        if self.peek().kind == Kind::Str {
            if let TyKind::Array(elem, n) = *self.types.kind(ty) {
                if self.types.size_of(elem) == 1 {
                    let mut bytes = self.string_run();
                    bytes.push(0);
                    if n.is_none() {
                        let len = bytes.len() as u64;
                        self.locals[idx].ty = self.types.array(elem, Some(len));
                    }
                    let limit = self.types.size_of(self.locals[idx].ty);
                    // `char s[8] = "ab";` zero-fills the other five bytes, for
                    // the same reason as a brace initialiser.
                    if limit > bytes.len() as u64 {
                        out.push(Stmt::Zero(idx));
                    }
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
        let lty = self.locals[idx].ty;
        let place = Expr { kind: ExprKind::Local(idx), ty: lty, loc };
        // `uv_buf_t buf = uv_buf_init(p, n);` - the declaration's own slot is
        // the destination the call can write into, so the call is not bound to
        // a second one first. Same reason as in `assignment`.
        let rhs = self.assign_rhs(&place, rhs);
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

    /// A DESIGNATOR before an `=` in an initialiser: `.member` or `[index]`.
    ///
    /// Returns which element of the aggregate it selects, or `None` when the
    /// next element is positional. C99 6.7.8: after a designated element, the
    /// positional ones carry on from the one after it, which is why this
    /// returns an index into the same list rather than a type.
    ///
    /// libuv's `linux.c` builds a `uv_cpu_info_t` this way, and it is the last
    /// thing standing between this compiler and every unit of libuv that can
    /// compile on Linux at all.
    fn designator(&mut self, ty: TypeId, loc: Loc) -> Result<Option<usize>, Error> {
        if self.peek().is_punct(".") && self.at(1).kind == Kind::Ident {
            self.bump();
            let name = self.ident()?;
            let (_, i) = self.field_index(ty, &name, loc)?;
            if self.peek().is_punct(".") || self.peek().is_punct("[") {
                return Err(err(
                    loc,
                    "a chained designator like `.a.b =` is not implemented; nest the braces instead",
                ));
            }
            self.expect("=")?;
            return Ok(Some(i));
        }
        if self.peek().is_punct("[") {
            self.bump();
            let n = self.const_expr()?;
            self.expect("]")?;
            if self.peek().is_punct(".") || self.peek().is_punct("[") {
                return Err(err(
                    loc,
                    "a chained designator is not implemented; nest the braces instead",
                ));
            }
            self.expect("=")?;
            if n < 0 {
                return Err(err(loc, "a negative array designator"));
            }
            return Ok(Some(n as usize));
        }
        Ok(None)
    }

    /// Returns HOW MANY ELEMENTS the initialiser reaches, so that an array
    /// written without a length can be completed from it. A designator counts
    /// for its own index, not for one more than the last: `{ [3] = 1 }` is
    /// four elements.
    fn init_aggregate_local(
        &mut self,
        idx: usize,
        ty: TypeId,
        base_off: u64,
        out: &mut Vec<Stmt>,
        loc: Loc,
    ) -> Result<usize, Error> {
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
        let mut reach = 0usize;
        while !self.eat("}") {
            if self.done() {
                return Err(err(loc, "unterminated initialiser"));
            }
            if let Some(sel) = self.designator(ty, loc)? {
                k = sel;
            }
            let Some((off, ety)) = kinds.get(k).copied() else {
                return Err(err(self.here(), "too many initialisers"));
            };
            reach = reach.max(k + 1);
            if self.peek().is_punct("{") {
                self.init_aggregate_local(idx, ety, base_off + off, out, loc)?;
            } else {
                let rhs = self.assignment()?;
                let rhs = self.rvalue(rhs);
                // A STRUCT LOCAL'S INITIALISER NEEDS ITS ADDRESS, and this
                // reached for `rvalue(local)` instead. That decays an array to
                // a pointer, so `int a[3] = {1,2,3};` worked, but for a struct
                // it yields the struct itself - and adding a byte offset to it
                // failed with "invalid operands: struct uv_buf_t and long".
                // So `uv_buf_t buf = { NULL, 0 };` never worked: libuv's
                // stream.c and tcp.c each stopped on one. `byte_offset_place`
                // takes the address properly, and is the same helper the
                // compound literal uses, so there is now one way to say this
                // instead of two.
                let lty = self.locals[idx].ty;
                let base = Expr { kind: ExprKind::Local(idx), ty: lty, loc };
                let place = self.byte_offset_place(&base, base_off + off, ety, loc)?;
                out.push(Stmt::Expr(self.make_assign(place, rhs, loc)?));
            }
            k += 1;
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        Ok(reach)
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
                if let Some(sel) = self.designator(ty, loc)? {
                    k = sel;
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
            let mut bytes = self.string_run();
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
        let e = self.conditional()?;
        // A FLOAT TARGET NEEDS THE IEEE BYTES AND NOT THE INTEGER'S. This
        // folded every initialiser as an integer, so `double d = 1;` emitted
        // eight bytes of 0x01 - a double holding 5e-324, not 1.0 - and
        // `double d = 1.5;` failed as "not a constant expression" because the
        // integer fold has no Float arm. The first of those is the worse half:
        // nothing diagnosed it.
        if self.types.is_float(ty) {
            if let Some(v) = fold_float(&e) {
                let b = if self.types.size_of(ty) == 4 {
                    (v as f32).to_le_bytes().to_vec()
                } else {
                    v.to_le_bytes().to_vec()
                };
                return Ok(Init::Bytes(b));
            }
        } else if let Some(v) = fold(&e) {
            let size = self.types.size_of(ty).clamp(1, 8) as usize;
            return Ok(Init::Bytes(v.to_le_bytes()[..size].to_vec()));
        } else if let Some(v) = fold_float(&e) {
            // And the other direction: `int n = 2.9;` is 2, by truncation.
            let size = self.types.size_of(ty).clamp(1, 8) as usize;
            return Ok(Init::Bytes((v as i64).to_le_bytes()[..size].to_vec()));
        }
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

/// The same, in floating point, for a static initialiser whose target is a
/// `float` or a `double`. It is a second function rather than a mode of the
/// first because the two differ in their answers, not only their types:
/// `7 / 2` is 3 as an integer constant and 3.5 as a floating one, and which it
/// is depends on the TYPES OF THE OPERANDS and not on the target. So an
/// integer division stays integer here, exactly as C says, and only an operand
/// that is itself floating makes the result floating.
fn fold_float(e: &Expr) -> Option<f64> {
    match &e.kind {
        ExprKind::Float(v) => Some(*v),
        ExprKind::Int(v) => Some(*v as f64),
        ExprKind::Cast(inner) | ExprKind::Load(inner) => fold_float(inner),
        ExprKind::Unary(op, a) => {
            let a = fold_float(a)?;
            match op {
                UnOp::Neg => Some(-a),
                UnOp::Not => Some(((a == 0.0) as i64) as f64),
                // `~` has no floating form; C rejects it on a double.
                UnOp::BitNot => None,
            }
        }
        ExprKind::Bin(op, a, b) => {
            // If NEITHER side is floating, this is an integer expression and
            // the integer fold owns it - including its truncating division.
            let fa = is_floating_expr(a);
            let fb = is_floating_expr(b);
            if !fa && !fb {
                return fold(e).map(|v| v as f64);
            }
            let x = fold_float(a)?;
            let y = fold_float(b)?;
            match op {
                BinOp::Add => Some(x + y),
                BinOp::Sub => Some(x - y),
                BinOp::Mul => Some(x * y),
                BinOp::Div => Some(x / y),
                BinOp::Lt => Some(((x < y) as i64) as f64),
                BinOp::Le => Some(((x <= y) as i64) as f64),
                BinOp::Gt => Some(((x > y) as i64) as f64),
                BinOp::Ge => Some(((x >= y) as i64) as f64),
                BinOp::Eq => Some(((x == y) as i64) as f64),
                BinOp::Ne => Some(((x != y) as i64) as f64),
                BinOp::LogAnd => Some((((x != 0.0) && (y != 0.0)) as i64) as f64),
                BinOp::LogOr => Some((((x != 0.0) || (y != 0.0)) as i64) as f64),
                // `%`, the shifts and the bitwise operators have no floating
                // form, and C rejects them on a double rather than converting.
                BinOp::Rem
                | BinOp::Shl
                | BinOp::Shr
                | BinOp::And
                | BinOp::Or
                | BinOp::Xor => None,
            }
        }
        ExprKind::Cond(c, a, b) => {
            let cv = fold(c).map(|v| v != 0).or_else(|| fold_float(c).map(|v| v != 0.0))?;
            if cv {
                fold_float(a)
            } else {
                fold_float(b)
            }
        }
        ExprKind::Comma(_, b) => fold_float(b),
        _ => None,
    }
}

/// Whether an expression is floating, judged from the tree rather than from
/// its TypeId, which `fold_float` does not have the `Types` table to read.
fn is_floating_expr(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Float(_) => true,
        ExprKind::Cast(inner) | ExprKind::Load(inner) | ExprKind::Unary(_, inner) => {
            is_floating_expr(inner)
        }
        ExprKind::Bin(_, a, b) => is_floating_expr(a) || is_floating_expr(b),
        ExprKind::Cond(_, a, b) => is_floating_expr(a) || is_floating_expr(b),
        ExprKind::Comma(_, b) => is_floating_expr(b),
        _ => false,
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
pub fn parse(
    toks: Vec<Token>,
    src: &Sources,
    primary: FileId,
) -> Result<(Unit, Types), Error> {
    let mut p = Parser::new(toks, src, primary);
    p.translation_unit()?;
    Ok((std::mem::take(&mut p.unit), std::mem::replace(&mut p.types, Types::new())))
}
