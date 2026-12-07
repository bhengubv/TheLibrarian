//! The C++ parser.
//!
//! IT PRODUCES SYNTAX AND NOTHING ELSE. The C parser in this project types as
//! it goes, because C's grammar needs the symbol table anyway. C++ cannot:
//!
//!     struct C { int f() { return n; } int n; };
//!
//! `n` is in scope throughout the class, so a member function's body cannot
//! be typed when it is read. Every body is kept as tokens-turned-syntax and
//! resolved afterwards, which is also exactly what a template needs - so one
//! mechanism serves both instead of two.
//!
//! THE THREE PLACES C++'s GRAMMAR IS GENUINELY AMBIGUOUS, and what is done
//! about each:
//!
//!   - `A * b;` is a declaration or a multiplication, as in C, and the answer
//!     is still the symbol table. Type NAMES are tracked while parsing - not
//!     their definitions, just whether the name is a type - which is the
//!     minimum the grammar needs.
//!   - `C x(1);` is a variable with a constructor argument and `C x();` is a
//!     function declaration. The standard resolves it as a function; this
//!     takes a declaration with a non-empty parenthesised argument list as a
//!     variable, which is what the author meant in every case that matters,
//!     and refuses nothing either way.
//!   - `a < b > c` is a comparison or a template-id. The decision is made by
//!     SPECULATION: try the argument list, and require what follows the `>`
//!     to be something that can follow one. That is what Roslyn does for C#
//!     in `cs/parse.rs` and what clang does here.
//!
//! `>>` IS ONE TOKEN AND TWO CLOSING ANGLES. `List<List<int>>` lexes with a
//! shift operator in the middle of it, so the closing step splits the token
//! in place rather than the lexer guessing which one a `>>` is.

use crate::cc::lex::{Dialect, Error, FileId, Kind, Loc, Sources, Token};

use super::ast::*;
use super::ty::Ty;

fn err(loc: Loc, m: impl Into<String>) -> Error {
    Error { loc, message: m.into() }
}

/// THE GNU SPELLINGS, which are the same keywords.
///
/// A header that must compile under `-std=c++17` cannot write the plain ones,
/// so glibc writes `__restrict` and `__const` and the kernel's headers use
/// them unconditionally. `const char *__restrict __filename` is line 264 of
/// `stdio.h` and the first thing `#include <cstdio>` reaches inside it.
///
/// Every one of these is ACCEPTED AND DROPPED, and each is here because it
/// changes nothing this compiler emits: `restrict` is a promise about
/// aliasing and there is no optimiser to believe it, `inline` is a hint, and
/// the qualifier spellings are handled where `const` is. The list is explicit
/// rather than a catch-all for the reason `cc::parse` gives: one that DID
/// change the result and was dropped silently would be a wrong program.
const GNU_NOISE: &[&str] = &[
    "restrict", "__restrict", "__restrict__",
    "__const", "__const__",
    "__volatile", "__volatile__",
    "__inline", "__inline__",
    "__extension__",
    "__nonnull", "__wur", "__THROW", "__nothrow",
];

/// The keywords, which are not identifiers once preprocessing is over.
const KEYWORDS: &[&str] = &[
    "alignas", "alignof", "asm", "auto", "bool", "break", "case", "catch", "char", "char16_t",
    "char32_t", "class", "const", "const_cast", "constexpr", "continue", "decltype", "default",
    "delete", "do", "double", "dynamic_cast", "else", "enum", "explicit", "export", "extern",
    "false", "float", "for", "friend", "goto", "if", "inline", "int", "long", "mutable",
    "namespace", "new", "noexcept", "nullptr", "operator", "private", "protected", "public",
    "register", "reinterpret_cast", "return", "short", "signed", "sizeof", "static",
    "static_assert", "static_cast", "struct", "switch", "template", "this", "throw", "true",
    "try", "typedef", "typeid", "typename", "union", "unsigned", "using", "virtual", "void",
    "volatile", "wchar_t", "while",
];

pub struct Parser<'a> {
    toks: Vec<Token>,
    i: usize,
    src: &'a Sources,
    /// Names that are TYPES, by scope. Only whether, not what: the grammar
    /// needs no more than that, and what a name means is decided later.
    types: Vec<std::collections::HashSet<String>>,
    /// Names that are class TEMPLATES, so `List<int>` is read as a type and
    /// `a<b>` as two comparisons.
    templates: std::collections::HashSet<String>,
    /// The template parameters currently in scope, which are types.
    tparams: Vec<String>,
    /// The PARAMETERS of the function type just read, with their names.
    ///
    /// `TypeExpr::Func` carries only types, because a type has no names in
    /// it - and a body needs the names. They were being dropped here, so
    /// every parameter of every function was invisible inside it and the
    /// first body reported its own arguments as undeclared.
    last_params: Vec<Param>,
    /// HOW DEEP THE RECURSION IS. G-58, and `crate::cc::parse::Parser::depth`
    /// says what it is for at length: a recursive-descent parser killed by its
    /// input has not read it. MEASURED on this parser: 2,000 nested
    /// parentheses parse and 20,000 end the process with no message at all,
    /// which is the same defect the C parser had, ten times further out.
    depth: usize,
    /// Classes and enums DEFINED INSIDE A TYPE POSITION, waiting to be
    /// hoisted to where a declaration can hold them.
    ///
    /// `typedef struct { int __val[2]; } __fsid_t;` is glibc's `bits/types.h`
    /// line 155, and `struct { ... }` as a TYPE is how most of its typedefs
    /// are written. The definition is a declaration of its own, and the
    /// typedef refers to it by name - a generated one where the source gave
    /// none, because nothing can cite an anonymous struct and the key needs
    /// something to point at.
    pending: Vec<Item>,
    anon: usize,
    /// The symbol an `__asm__` label gave the declarator just read.
    last_asm: Option<String>,
    /// Whether the function type just read was declared `const`.
    ///
    /// It lives here for the reason the C parser's `asm_label` does: every
    /// caller of `suffixes` would otherwise have to carry a value it does
    /// not use, and `declarator_q` clears it on entry so it always describes
    /// the declarator just read.
    last_const: bool,
    /// How deep inside a class body this is.
    ///
    /// Non-zero means a member function's body must be SET ASIDE rather than
    /// parsed where it stands - see `Stmt::Deferred`.
    in_class: usize,
    /// Non-zero inside a template argument list, where `>` closes the list
    /// instead of comparing.
    no_gt: usize,
    /// Whether the declaration being read said `inline`.
    ///
    /// It matters because an inline definition is emitted by every unit that
    /// uses it and merged by the linker, so it has to be a weak comdat group
    /// rather than an ordinary global - see `cc::ast::Function::is_comdat`.
    last_inline: bool,
    /// The file being compiled, so a declaration can be told from one that
    /// came out of a header.
    primary: FileId,
    /// The published surface so far - see `SurfaceRow`. This is the cheap
    /// half of identity: the parse is happening anyway and this writes down
    /// what it found.
    surface: Vec<SurfaceRow>,
    /// Declarations with no citable name.
    unnamed: usize,
}

pub fn parse(
    toks: Vec<Token>,
    src: &Sources,
    primary: FileId,
) -> Result<Unit, Error> {
    let mut p = Parser::new(toks, src, primary);
    p.unit()
}

/// Tokenise and preprocess one file in the C++ dialect, then parse it.
pub fn tokenise(text: &str, file: FileId) -> Result<Vec<Token>, Error> {
    crate::cc::lex::tokenise_as(file, text, Dialect::Cxx)
}

impl<'a> Parser<'a> {
    pub fn new(toks: Vec<Token>, src: &'a Sources, primary: FileId) -> Parser<'a> {
        let mut toks = toks;
        // The stream must end in Eof, for the same reason the C parser
        // guarantees it rather than trusting its caller: `peek` falls back to
        // the last token, so a stream without one spins.
        let end = toks.last().map(|t| t.loc).unwrap_or(Loc::new(FileId(0), 1, 1));
        if toks.last().map(|t| t.kind) != Some(Kind::Eof) {
            toks.push(Token::eof(end));
        }
        let mut builtin = std::collections::HashSet::new();
        // The names every C++ program may use as types without declaring
        // them. `size_t` and friends come from headers, so they are not here.
        for n in ["__builtin_va_list"] {
            builtin.insert(n.to_string());
        }
        Parser {
            toks,
            i: 0,
            depth: 0,
            src,
            types: vec![builtin],
            templates: std::collections::HashSet::new(),
            tparams: Vec::new(),
            last_params: Vec::new(),
            pending: Vec::new(),
            anon: 0,
            last_asm: None,
            last_const: false,
            in_class: 0,
            primary,
            surface: Vec::new(),
            unnamed: 0,
            no_gt: 0,
            last_inline: false,
        }
    }

    // ----------------------------------------------------------- the stream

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

    fn show(&self) -> String {
        format!("{}", self.peek())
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

    fn want(&mut self, s: &str) -> Result<(), Error> {
        if self.eat(s) {
            return Ok(());
        }
        Err(err(
            self.here(),
            format!("expected `{s}`, found {}", self.show()),
        ))
    }

    /// `__attribute__((...))`, `[[...]]`, `alignas(...)` and `__declspec(...)`,
    /// as many as are written, wherever one is written.
    ///
    /// AN ATTRIBUTE CAN APPEAR AT EVERY SEAM, and real headers use all of
    /// them: `bits/c++config.h` line 318 is
    ///
    ///     extern "C++" __attribute__ ((__noreturn__, __always_inline__))
    ///
    /// which is the first thing `#include <cstdio>` reaches after the
    /// conditionals.
    ///
    /// THE ONES THAT CHANGE A TYPE ARE REFUSED BY NAME, exactly as
    /// `cc::parse::attributes` refuses them: dropping a layout attribute
    /// silently is the defect that cost the C compiler every epoll event, and
    /// this compiler does not act on any of them yet. Everything else gcc
    /// takes there affects diagnostics, linkage hints or optimisation, and
    /// this compiler does none of those.
    fn skip_attributes(&mut self) -> Result<(), Error> {
        loop {
            let loc = self.here();
            if self.peek().is_ident("__attribute__")
                || self.peek().is_ident("__attribute")
                || self.peek().is_ident("__declspec")
            {
                self.bump();
                self.want("(")?;
                let start = self.i;
                let depth = self.skip_balanced(loc)?;
                let _ = depth;
                self.refuse_type_attributes(start, loc)?;
                continue;
            }
            if self.peek().is_ident("alignas") {
                self.bump();
                self.want("(")?;
                self.skip_balanced(loc)?;
                continue;
            }
            // `[[nodiscard]]`, `[[noreturn]]`, `[[deprecated("...")]]`. Two
            // brackets, and the inner list may itself hold brackets.
            if self.peek().is_punct("[") && self.at(1).is_punct("[") {
                self.bump();
                self.bump();
                let mut depth = 2;
                while depth > 0 {
                    if self.done() {
                        return Err(err(loc, "unterminated `[[` attribute"));
                    }
                    let t = self.bump();
                    if t.is_punct("[") {
                        depth += 1;
                    } else if t.is_punct("]") {
                        depth -= 1;
                    }
                }
                continue;
            }
            return Ok(());
        }
    }

    /// Everything up to the parenthesis matching the one already consumed.
    /// Returns where the contents ended.
    fn skip_balanced(&mut self, loc: Loc) -> Result<usize, Error> {
        let mut depth = 1;
        while depth > 0 {
            if self.done() {
                return Err(err(loc, "unterminated attribute argument"));
            }
            let t = self.bump();
            if t.is_punct("(") {
                depth += 1;
            } else if t.is_punct(")") {
                depth -= 1;
            }
        }
        Ok(self.i)
    }

    /// The attributes that would change a type, refused rather than dropped.
    fn refuse_type_attributes(&mut self, from: usize, loc: Loc) -> Result<(), Error> {
        for k in from..self.i {
            let t = &self.toks[k];
            if t.kind != Kind::Ident {
                continue;
            }
            let bare = t.text.trim_matches('_');
            if matches!(
                bare,
                "mode" | "vector_size" | "transparent_union" | "may_alias" | "ext_vector_type"
            ) {
                return Err(err(
                    loc,
                    format!("__attribute__(({bare})) changes the type and is not implemented"),
                ));
            }
        }
        Ok(())
    }

    /// `__asm__ ("name")` after a declarator. The string may be written as
    /// several adjacent literals, which is how glibc writes it:
    /// `__asm__ ("" "fopen64")`.
    fn read_asm_label(&mut self) -> Result<Option<String>, Error> {
        if !(self.peek().is_ident("__asm__")
            || self.peek().is_ident("__asm")
            || self.peek().is_ident("asm"))
        {
            return Ok(None);
        }
        // Only a PARENTHESISED STRING is a label. `asm (...)` with operands is
        // a statement, and at this point in a declaration cannot appear.
        if !self.at(1).is_punct("(") || self.at(2).kind != Kind::Str {
            return Ok(None);
        }
        let kw = self.bump();
        self.want("(")?;
        let mut name = String::new();
        while self.peek().kind == Kind::Str {
            let t = self.bump();
            name.push_str(&String::from_utf8_lossy(&string_bytes(&t.text)));
        }
        self.want(")")?;
        if name.is_empty() {
            return Err(err(kw.loc, "an __asm__ label needs a symbol name"));
        }
        Ok(Some(name))
    }

    fn at_noise(&self) -> bool {
        self.peek().kind == Kind::Ident && GNU_NOISE.contains(&self.peek().text.as_str())
    }

    fn eat_noise(&mut self) -> bool {
        if self.at_noise() {
            // THE GNU SPELLINGS OF `inline` ARE NOISE TO THE GRAMMAR AND NOT
            // TO THE LINKAGE. `static __inline __uint16_t __bswap_16 (...)`
            // in `<byteswap.h>` is an inline definition like any other, and
            // emitting it as a strong global makes two units that both
            // include the header unlinkable.
            if matches!(self.peek().text.as_str(), "__inline" | "__inline__") {
                self.last_inline = true;
            }
            self.i += 1;
            return true;
        }
        false
    }

    fn name(&mut self) -> Result<String, Error> {
        let t = self.peek().clone();
        if t.kind != Kind::Ident || KEYWORDS.contains(&t.text.as_str()) {
            return Err(err(t.loc, format!("expected a name, found {t}")));
        }
        self.i += 1;
        Ok(t.text)
    }

    /// A `>` that may be the first half of a `>>` or a `>>=`.
    ///
    /// `List<List<int>>` lexes the two closing angles as one shift token. The
    /// token is rewritten in place rather than the lexer being asked to
    /// guess, because at the point it lexes there is no way to know.
    fn close_angle(&mut self) -> bool {
        let t = self.peek().clone();
        if t.kind != Kind::Punct {
            return false;
        }
        match t.text.as_str() {
            ">" => {
                self.i += 1;
                true
            }
            ">>" => {
                self.toks[self.i].text = ">".to_string();
                true
            }
            ">>=" => {
                self.toks[self.i].text = ">=".to_string();
                true
            }
            ">=" => {
                self.toks[self.i].text = "=".to_string();
                true
            }
            _ => false,
        }
    }

    // ----------------------------------------------------------- the scopes

    fn push_types(&mut self) {
        self.types.push(std::collections::HashSet::new());
    }

    fn pop_types(&mut self) {
        self.types.pop();
    }

    fn declare_type(&mut self, name: &str) {
        self.types
            .last_mut()
            .expect("a scope is always open")
            .insert(name.to_string());
    }

    fn is_type_name(&self, name: &str) -> bool {
        self.tparams.iter().any(|p| p == name)
            || self.types.iter().any(|s| s.contains(name))
    }

    /// Whether the token at `n` can begin a type.
    fn starts_type(&self, n: usize) -> bool {
        let t = self.at(n);
        if t.kind != Kind::Ident {
            return false;
        }
        // A QUALIFIED NAME: `std::size_t`. The qualifier is a namespace or a
        // class and is not a type name itself, so it is the LAST component
        // that decides. Without this, `operator new(std::size_t)` was not a
        // parameter list at all, and libstdc++'s `<new>` - the header every
        // `new` expression needs - was unparseable.
        if self.at(n + 1).is_punct("::") {
            let mut k = n;
            while self.at(k + 1).is_punct("::") && self.at(k + 2).kind == Kind::Ident {
                k += 2;
            }
            if k != n {
                let last = &self.at(k).text;
                return !KEYWORDS.contains(&last.as_str()) && self.is_type_name(last);
            }
        }
        matches!(
            t.text.as_str(),
            "void"
                | "bool"
                | "char"
                | "char16_t"
                | "char32_t"
                | "wchar_t"
                | "short"
                | "int"
                | "long"
                | "float"
                | "double"
                | "signed"
                | "unsigned"
                | "const"
                | "volatile"
                | "struct"
                | "class"
                | "union"
                | "enum"
                | "auto"
                | "decltype"
                | "typename"
                | "static"
                | "extern"
                | "inline"
                | "virtual"
                | "typedef"
                | "constexpr"
                | "explicit"
                | "mutable"
                | "register"
                | "__signed"
                | "__signed__"
                | "__typeof"
                | "__typeof__"
                | "typeof"
        ) || GNU_NOISE.contains(&t.text.as_str())
            || self.is_type_name(&t.text)
    }

    // ------------------------------------------------------------- the unit

    pub fn unit(&mut self) -> Result<Unit, Error> {
        // Every identifier the file being compiled writes, for the use set's
        // seed. One pass over tokens that have already been produced.
        let mut mentions: Vec<String> = Vec::new();
        {
            let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
            for t in &self.toks {
                if t.kind == Kind::Ident && t.loc.file == self.primary && seen.insert(&t.text) {
                    mentions.push(t.text.clone());
                }
            }
        }
        let mut items = Vec::new();
        while !self.done() {
            if self.eat(";") {
                continue;
            }
            let got = self.item()?;
            items.extend(std::mem::take(&mut self.pending));
            items.extend(got);
        }
        Ok(Unit {
            items,
            surface: std::mem::take(&mut self.surface),
            anon: self.unnamed,
            mentions,
        })
    }

    /// One top-level declaration, and its row of the published surface.
    ///
    /// The row is recorded HERE rather than in `unit`, so that a declaration
    /// inside a `namespace` or an `extern "C"` block gets one of its own. A
    /// namespace that was one row would make every declaration in it depend on
    /// every other: `namespace std { }` as read through one libstdc++ header
    /// is thousands of declarations, and a single row over all of them would
    /// move whenever any one of them did.
    ///
    /// A container is told from a declaration by whether parsing it recorded
    /// anything: if it did, the children have already said what they are and
    /// an outer row would double-count them.
    fn item(&mut self) -> Result<Vec<Item>, Error> {
        let start = self.i;
        let before = self.surface.len();
        let got = self.item_inner()?;
        if self.surface.len() == before {
            let end = self.i;
            // The names are gathered before the row is recorded, because
            // `pending` belongs to `self` and the recording needs `self` too.
            let mut names = Vec::new();
            for it in got.iter().chain(self.pending.iter()) {
                Self::citable(it, &mut names);
            }
            // A `using` DECLARES NOTHING, so it is not an unnamed declaration -
            // it is not a declaration. Counting it as one put 172 of them in
            // tinyxml2's surface report, where the number is meant to say how
            // much of the surface nothing can cite.
            let declares = got
                .iter()
                .chain(self.pending.iter())
                .any(|it| !matches!(it, Item::Using { .. }));
            if declares {
                self.record_surface(start, end, names);
            }
        }
        Ok(got)
    }

    /// The names a unit could write to reach this declaration.
    fn citable(item: &Item, out: &mut Vec<String>) {
        match item {
            Item::Class(c) => out.push(c.name.clone()),
            // AN ENUMERATOR IS CITABLE ON ITS OWN. `XML_SUCCESS` names no
            // type, and a unit that writes it depends on the enum it came
            // from - so the enum's row has to answer to that name too.
            Item::Enum(e) => {
                out.push(e.name.clone());
                for (n, _) in &e.values {
                    out.push(n.clone());
                }
            }
            Item::Function(f) => out.push(f.name.clone()),
            Item::Var { name, .. } => out.push(name.clone()),
            Item::Alias { name, .. } => out.push(name.clone()),
            // `using namespace std;` declares nothing of its own.
            Item::Using { .. } => {}
            // Recorded by its children, which this is never reached for.
            Item::Namespace { .. } => {}
        }
    }

    /// Write down one declaration: what it can be cited by, a digest of its
    /// tokens, and every identifier it writes.
    fn record_surface(&mut self, start: usize, end: usize, mut names: Vec<String>) {
        if start >= end {
            return;
        }
        names.retain(|n| !n.is_empty());
        names.sort();
        names.dedup();
        if names.is_empty() {
            self.unnamed += 1;
            return;
        }
        let is_unit = self
            .toks
            .get(start)
            .map(|t| t.loc.file == self.primary)
            .unwrap_or(false);
        self.surface.push(SurfaceRow {
            names,
            digest: self.digest_tokens(start, end),
            is_unit,
            mentions: self.identifiers_in(start, end),
        });
    }

    /// The digest of the tokens of one declaration.
    ///
    /// Text only. Not the line, not the column, not the file: a declaration
    /// that moved down a header because something above it grew has not
    /// changed, and a position leaking into a key is the defect this
    /// repository has found four times.
    fn digest_tokens(&self, from: usize, to: usize) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(b"librarian-cxx-decl-v1");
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

    /// One top-level declaration, which may produce several items: `int a, b;`
    /// is two, and `struct S { } s;` is a class and a variable.
    fn item_inner(&mut self) -> Result<Vec<Item>, Error> {
        self.last_inline = false;
        self.skip_attributes()?;
        let loc = self.here();
        // `inline namespace __cxx11 { }` - the inline makes its names visible
        // in the enclosing namespace, which is already how this compiler
        // looks names up, so the keyword needs only to be accepted.
        if self.peek().is_ident("namespace")
            || (self.peek().is_ident("inline") && self.at(1).is_ident("namespace"))
        {
            self.eat("inline");
            self.bump();
            // An anonymous namespace is internal linkage and nothing else
            // here, so it is given no name and its contents are emitted
            // directly.
            let name = if self.peek().is_punct("{") {
                String::new()
            } else {
                self.name()?
            };
            // `namespace N __attribute__((__abi_tag__ ("cxx11"))) { }`.
            //
            // THE ABI TAG IS DROPPED, and the reason it is safe to drop is
            // the failure mode: a tag adds `B5cxx11` to the mangled name of
            // everything inside, so dropping it asks the linker for a symbol
            // that does not exist. That is an unresolved-symbol error at link
            // time - loud, and naming the symbol it wanted - rather than a
            // wrong program. It has to be honoured before anything in a
            // tagged namespace can be CALLED.
            self.skip_attributes()?;
            // `namespace a = b;` - an alias, accepted and dropped.
            if self.eat("=") {
                let _ = self.qualified_name()?;
                self.want(";")?;
                return Ok(Vec::new());
            }
            self.want("{")?;
            self.push_types();
            let mut inner = Vec::new();
            while !self.eat("}") {
                if self.done() {
                    return Err(err(loc, "unterminated namespace"));
                }
                if self.eat(";") {
                    continue;
                }
                let got = self.item()?;
                inner.extend(std::mem::take(&mut self.pending));
                inner.extend(got);
            }
            // The names a namespace declares are visible outside it when it is
            // named, which this parser models by keeping them: name lookup is
            // the resolver's job, and the grammar only needs to know they are
            // types.
            self.pop_types_keeping();
            return Ok(vec![Item::Namespace { name, items: inner }]);
        }
        if self.peek().is_ident("using") {
            self.bump();
            if self.eat("namespace") {
                let path = self.qualified_name()?;
                self.want(";")?;
                return Ok(vec![Item::Using { path, whole_namespace: true }]);
            }
            // `using X = T;` is an alias; `using A::b;` brings a name in.
            let path = self.qualified_name()?;
            if self.eat("=") {
                let ty = self.type_expr()?;
                self.want(";")?;
                let name = path.last().cloned().unwrap_or_default();
                self.declare_type(&name);
                return Ok(vec![Item::Alias { name, ty }]);
            }
            self.want(";")?;
            return Ok(vec![Item::Using { path, whole_namespace: false }]);
        }
        if self.peek().is_ident("extern") && self.at(1).kind == Kind::Str {
            // `extern "C"` suppresses mangling. `extern "C++"` is ORDINARY
            // C++ linkage and must not: marking it would strip the mangling
            // from every declaration in libstdc++'s own headers, which open
            // with `extern "C++"` and would then have asked the linker for
            // unmangled names.
            self.bump();
            let lang = self.bump();
            let is_c = lang.text.contains("\"C\"");
            if self.eat("{") {
                let mut inner = Vec::new();
                while !self.eat("}") {
                    if self.done() {
                        return Err(err(loc, "unterminated linkage block"));
                    }
                    if self.eat(";") {
                        continue;
                    }
                    // HOISTED DEFINITIONS DRAIN HERE, not at the top level.
                    //
                    // glibc wraps every header in `__BEGIN_DECLS`, which is
                    // `extern "C" {` under C++ - so without this drain every
                    // struct defined inside a typedef in the whole file
                    // accumulated and landed in one lump BEFORE the block's
                    // own typedefs. A struct whose members used one of them
                    // was then completed before the typedef existed, and
                    // reported its own members' types as unknown.
                    let got = self.item()?;
                    inner.extend(std::mem::take(&mut self.pending));
                    inner.extend(got);
                }
                return Ok(if is_c { mark_extern_c(inner) } else { inner });
            }
            let inner = self.item()?;
            return Ok(if is_c { mark_extern_c(inner) } else { inner });
        }
        if self.peek().is_ident("static_assert") {
            self.bump();
            self.want("(")?;
            let _ = self.expr()?;
            if self.eat(",") {
                self.bump();
            }
            self.want(")")?;
            self.eat(";");
            return Ok(Vec::new());
        }
        if self.peek().is_ident("template") {
            return self.template_item();
        }
        if self.peek().is_ident("typedef") {
            self.bump();
            let base = self.type_expr()?;
            let (name, ty) = self.declarator(base)?;
            let Some(name) = name else {
                return Err(err(loc, "a typedef needs a name"));
            };
            self.want(";")?;
            self.declare_type(&name);
            return Ok(vec![Item::Alias { name, ty }]);
        }
        // A class or enum definition, possibly followed by declarators.
        if (self.peek().is_ident("class")
            || self.peek().is_ident("struct")
            || self.peek().is_ident("union"))
            && self.class_ahead()
        {
            let d = self.class_decl(Vec::new())?;
            let mut out = vec![Item::Class(d.clone())];
            if !self.eat(";") {
                let base = TypeExpr::Path(vec![PathStep {
                    name: d.name.clone(),
                    args: Vec::new(),
                    had_args: false,
                }]);
                out.extend(self.declarator_list(base, false, false)?);
            }
            return Ok(out);
        }
        if self.peek().is_ident("enum") {
            let d = self.enum_decl()?;
            let mut out = vec![Item::Enum(d.clone())];
            if !self.eat(";") {
                let base = TypeExpr::Path(vec![PathStep {
                    name: d.name.clone(),
                    args: Vec::new(),
                    had_args: false,
                }]);
                out.extend(self.declarator_list(base, false, false)?);
            }
            return Ok(out);
        }
        // An out-of-line constructor or destructor, which has no return type.
        if self.ctor_dtor_ahead() {
            return self.ctor_dtor_definition();
        }
        // An ordinary declaration: a function or a variable.
        let mut is_static = false;
        let mut is_extern = false;
        loop {
            if self.eat("static") {
                is_static = true;
                continue;
            }
            if self.eat("extern") {
                is_extern = true;
                continue;
            }
            if self.eat("inline") {
                self.last_inline = true;
                continue;
            }
            if self.eat("constexpr") {
                self.last_inline = true;
                continue;
            }
            break;
        }
        let base = self.type_expr()?;
        if self.eat(";") {
            // `struct S;` or a type with no declarator.
            return Ok(Vec::new());
        }
        self.declarator_list(base, is_static, is_extern)
    }

    /// A namespace's names stay visible after its brace closes.
    fn pop_types_keeping(&mut self) {
        if let Some(inner) = self.types.pop() {
            if let Some(outer) = self.types.last_mut() {
                outer.extend(inner);
            }
        }
    }

    /// Where the attributes starting at `n` end, WITHOUT CONSUMING ANYTHING.
    ///
    /// `skip_attributes` does the same thing destructively, which the
    /// lookaheads cannot use: they have to decide what a construct is before
    /// committing to it. An attribute between `class` and its tag is not a
    /// corner case - it is how a library marks its exported types, and
    /// tinyxml2 writes `class TINYXML2_LIB StrPair` on every one of its
    /// seventeen classes. Reading the attribute as the tag made all
    /// seventeen an elaborated specifier followed by a syntax error.
    fn attrs_end(&self, mut n: usize) -> usize {
        loop {
            let t = self.at(n);
            if (t.is_ident("__attribute__")
                || t.is_ident("__attribute")
                || t.is_ident("__declspec")
                || t.is_ident("alignas"))
                && self.at(n + 1).is_punct("(")
            {
                let mut depth = 1;
                let mut k = n + 2;
                while depth > 0 {
                    let t = self.at(k);
                    if t.kind == Kind::Eof {
                        return n;
                    }
                    if t.is_punct("(") {
                        depth += 1;
                    } else if t.is_punct(")") {
                        depth -= 1;
                    }
                    k += 1;
                }
                n = k;
                continue;
            }
            if t.is_punct("[") && self.at(n + 1).is_punct("[") {
                let mut depth = 2;
                let mut k = n + 2;
                while depth > 0 {
                    let t = self.at(k);
                    if t.kind == Kind::Eof {
                        return n;
                    }
                    if t.is_punct("[") {
                        depth += 1;
                    } else if t.is_punct("]") {
                        depth -= 1;
                    }
                    k += 1;
                }
                n = k;
                continue;
            }
            return n;
        }
    }

    /// Whether a `class`/`struct`/`union` keyword here begins a DEFINITION
    /// rather than an elaborated type specifier like `struct S *p;`.
    fn class_ahead(&self) -> bool {
        let mut n = self.attrs_end(1);
        // The name, if any.
        if self.at(n).kind == Kind::Ident && !KEYWORDS.contains(&self.at(n).text.as_str()) {
            n += 1;
            n = self.attrs_end(n);
        }
        // `struct __byte_operand<bool> { ... }` - a specialisation's
        // arguments stand between the name and the body.
        if self.at(n).is_punct("<") {
            if let Some(k) = self.angles_end(n) {
                n = k;
            }
        }
        self.at(n).is_punct("{") || self.at(n).is_punct(":")
    }

    /// Whether an `enum` keyword here begins a definition.
    fn enum_ahead(&self) -> bool {
        let mut n = 1;
        if self.at(n).is_ident("class") || self.at(n).is_ident("struct") {
            n += 1;
        }
        n = self.attrs_end(n);
        if self.at(n).kind == Kind::Ident && !KEYWORDS.contains(&self.at(n).text.as_str()) {
            n += 1;
            n = self.attrs_end(n);
        }
        self.at(n).is_punct("{") || self.at(n).is_punct(":")
    }

    /// A TEMPLATE PARAMETER'S NAME, OR NO NAME AT ALL - G-13.
    ///
    /// `template<typename>` IS LEGAL AND IS WHAT LIBSTDC++ WRITES. A
    /// parameter nothing refers to needs no name, and the library uses that
    /// constantly: `bits/memoryfwd.h` opens with `template<typename>` for a
    /// forward declaration whose definition names the parameter, and the
    /// SFINAE idiom `template<typename, typename = void>` relies on it.
    /// Requiring a name here stopped `<string>`, `<vector>`, `<map>`,
    /// `<memory>` and `<algorithm>` on the first declaration they reach, with
    /// `expected a name, found >` - a message about this compiler and not
    /// about the header.
    ///
    /// THE NAME IS EMPTY RATHER THAN INVENTED. Substitution is by name
    /// (`exprs::deduce` matches a written type against a list of them), so an
    /// empty name can never be matched by anything on the page - which is
    /// exactly the behaviour an unnamed parameter has. Inventing `__T0`
    /// instead would put a name in scope that a header could also write.
    fn tparam_name(&mut self) -> Result<String, Error> {
        // `>`, `,` and `=` are the three things that can follow a parameter
        // that has no name: the end of the list, the next parameter, and a
        // default argument.
        // `>>`, `>>=` and `>=` are among them because the lexer makes each of
        // those ONE token and `close_angle` splits it - see there.
        if self.peek().is_punct(">")
            || self.peek().is_punct(">>")
            || self.peek().is_punct(">>=")
            || self.peek().is_punct(">=")
            || self.peek().is_punct(",")
            || self.peek().is_punct("=")
        {
            return Ok(String::new());
        }
        self.name()
    }

    fn template_item(&mut self) -> Result<Vec<Item>, Error> {
        let loc = self.here();
        self.bump();
        // `template <>` is an explicit specialisation, and `template struct
        // Box<int>;` an explicit instantiation. Both are accepted and the
        // specialisation is refused by name, because choosing between a
        // primary template and a specialisation is a matching problem this
        // compiler does not implement.
        if !self.peek().is_punct("<") {
            // An explicit instantiation. Nothing to do: an instantiation
            // happens where it is used.
            while !self.done() && !self.peek().is_punct(";") {
                self.bump();
            }
            self.eat(";");
            return Ok(Vec::new());
        }
        self.want("<")?;
        // `template <>` - AN EXPLICIT (FULL) SPECIALISATION. It has no
        // parameters of its own: every argument is written out, so selecting
        // it is a lookup by exact arguments rather than the matching problem
        // that a PARTIAL specialisation is. The partial form is refused
        // below, where the two can be told apart.
        if self.close_angle() {
            // A BODY IS NOT REQUIRED - G-13, measured 2026-12-06. This
            // branch used to ask `class_ahead()`, which looks for a `{` or a
            // `:`, so `template<> class allocator<void>;` - a specialisation
            // DECLARED and defined elsewhere - fell through to the error
            // below and was reported as a specialisation of a FUNCTION,
            // which it is not. `bits/memoryfwd.h:67` is exactly that line,
            // and it is what libstdc++ stops on now that the unnamed
            // parameter two lines above it reads. The keyword is enough to
            // tell a class specialisation from a function one, and
            // `class_decl` already returns `forward: true` for a declaration
            // with no body.
            if self.peek().is_ident("class")
                || self.peek().is_ident("struct")
                || self.peek().is_ident("union")
            {
                let d = self.class_decl(Vec::new())?;
                self.eat(";");
                if d.spec.is_none() {
                    return Err(err(
                        loc,
                        format!("`template <> struct {}` names no arguments", d.name),
                    ));
                }
                self.templates.insert(d.name.clone());
                return Ok(vec![Item::Class(d)]);
            }
            return Err(err(
                loc,
                "an explicit specialisation of a function is not implemented",
            ));
        }
        let mut params: Vec<TParam> = Vec::new();
        loop {
            // `class T`, `typename T`, and `int N` for a non-type parameter.
            if self.eat("class") || self.eat("typename") {
                params.push(TParam { name: self.tparam_name()?, ty: None });
            } else {
                // A NON-TYPE PARAMETER, AND ITS TYPE IS KEPT. It used to be
                // read and dropped, on the grounds that only type parameters
                // are substituted - and the ABI writes a non-type argument
                // as `L <type> <value> E`, so dropping the type left the
                // sign to guess from and made every such mangled name
                // differ from every other compiler's. See `ast::TParam`.
                let t = self.type_expr()?;
                params.push(TParam { name: self.tparam_name()?, ty: Some(t) });
            }
            if self.eat("=") {
                // A default argument, read and dropped.
                let _ = self.type_expr().map(|_| ()).or_else(|_| self.expr().map(|_| ()))?;
            }
            if !self.eat(",") {
                break;
            }
        }
        if !self.close_angle() {
            return Err(err(self.here(), "expected `>` after template parameters"));
        }
        let names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        let saved = std::mem::replace(&mut self.tparams, names);
        self.tparams.extend(saved.clone());
        let out = (|| -> Result<Vec<Item>, Error> {
            // AND A FORWARD DECLARATION IS ONE - G-13, measured 2026-12-06.
            // `class_ahead()` looks for a `{` or a `:`, so
            // `template<typename, typename, typename> class basic_string;`
            // was not read as a class template at all: it fell through to the
            // function-template path below and the NAME WAS NEVER REGISTERED
            // as a template. `stringfwd.h:77` then read
            // `typedef basic_string<char> string;` with `<` as a less-than,
            // and reported "a typedef needs a name" about a line that has
            // one. A declaration without a body still says the name is a
            // class template taking these parameters, which is the whole of
            // what `self.templates` is for, and `class_decl` returns
            // `forward: true` for it.
            if self.peek().is_ident("class")
                || self.peek().is_ident("struct")
                || self.peek().is_ident("union")
            {
                let mut d = self.class_decl(params.clone())?;
                d.tparams = params.clone();
                self.templates.insert(d.name.clone());
                self.eat(";");
                // A PARTIAL SPECIALISATION - `template<class T> struct A<T*>`
                // - has both parameters of its own and written arguments. It
                // is ACCEPTED HERE and refused where it would be chosen:
                // `<cstddef>` declares three of them for `std::byte` and
                // nothing outside `<cstddef>` instantiates them, so refusing
                // the declaration refused the header to every program.
                return Ok(vec![Item::Class(d)]);
            }
            // AN ALIAS TEMPLATE: `template<class T> using X = ...;`. The
            // name is recorded as a type so the rest of the header parses,
            // and nothing is emitted - a use of `X<int>` then fails in
            // lowering with "is not a class template", which is loud and
            // names the thing. libstdc++ writes several, and none of them is
            // reachable from a program that does not name them.
            if self.peek().is_ident("using") {
                self.bump();
                let n = self.name()?;
                self.declare_type(&n);
                // It takes arguments, so `X<int>` must read as a template-id
                // rather than as a comparison.
                self.templates.insert(n.clone());
                if self.eat("=") {
                    let _ = self.type_expr()?;
                    let _ = self.abstract_declarator(TypeExpr::Auto)?;
                }
                while !self.done() && !self.peek().is_punct(";") {
                    self.bump();
                }
                self.eat(";");
                return Ok(Vec::new());
            }
            // A function template, or an out-of-line member of a class
            // template.
            let base = self.type_expr()?;
            let items = self.declarator_list(base, false, false)?;
            Ok(items
                .into_iter()
                .map(|it| match it {
                    Item::Function(mut f) => {
                        f.tparams = params.clone();
                        // A FUNCTION TEMPLATE'S NAME TAKES ARGUMENTS, so
                        // `CreateUnlinkedNode<XMLElement, sizeof(XMLElement)>(
                        // _elementPool)` must read its `<` as an argument
                        // list. Without this it read as a comparison, and the
                        // call became a chain of relational operators on a
                        // type name.
                        self.templates.insert(f.name.clone());
                        Item::Function(f)
                    }
                    other => other,
                })
                .collect())
        })();
        self.tparams = saved;
        out
    }

    // ------------------------------------------------------------- classes

    fn class_decl(&mut self, tparams: Vec<TParam>) -> Result<ClassDecl, Error> {
        let loc = self.here();
        let kw = self.bump();
        let is_union = kw.text == "union";
        let is_class = kw.text == "class";
        // `class __attribute__((packed)) C { ... }` writes it between the
        // keyword and the tag, where it would otherwise be read as the tag.
        self.skip_attributes()?;
        let name = if self.peek().is_punct("{") || self.peek().is_punct(":") {
            String::new()
        } else {
            self.name()?
        };
        if !name.is_empty() {
            self.declare_type(&name);
            // A TEMPLATE IS A TEMPLATE INSIDE ITS OWN BODY. Registering the
            // name only after the body was parsed meant a member that named
            // its own class as a template-id - `MemPoolT< ITEM_SIZE
            // >::Clear()`, which is how tinyxml2 writes its destructor - read
            // the `<` as a comparison.
            if !tparams.is_empty() {
                self.templates.insert(name.clone());
            }
        }
        // `struct __byte_operand<bool>` - the declaration of a
        // SPECIALISATION names the arguments it is for.
        let spec = if self.peek().is_punct("<") {
            self.bump();
            Some(self.template_args()?)
        } else {
            None
        };
        let mut bases = Vec::new();
        if self.eat(":") {
            loop {
                // The access specifier on a base is read and dropped.
                let _ = self.eat("public") || self.eat("private") || self.eat("protected");
                self.eat("virtual");
                bases.push(self.type_expr()?);
                if !self.eat(",") {
                    break;
                }
            }
        }
        if !self.peek().is_punct("{") {
            return Ok(ClassDecl {
                name,
                is_union,
                is_class,
                bases,
                members: Vec::new(),
                tparams,
                forward: true,
                spec,
                loc,
            });
        }
        self.want("{")?;
        self.push_types();
        // The class's own name is a type inside it, which a constructor's
        // return-typeless declaration needs.
        if !name.is_empty() {
            self.declare_type(&name);
        }
        let mut members = Vec::new();
        self.in_class += 1;
        let read = (|| -> Result<(), Error> {
            while !self.eat("}") {
                if self.done() {
                    return Err(err(loc, "unterminated class body"));
                }
                if self.eat(";") {
                    continue;
                }
                let got = self.member(&name)?;
                for it in std::mem::take(&mut self.pending) {
                    members.push(match it {
                        Item::Class(c) => Member::Class(c),
                        Item::Enum(e) => Member::Enum(e),
                        _ => Member::Access(Access::Public),
                    });
                }
                members.extend(got);
            }
            Ok(())
        })();
        self.in_class -= 1;
        read?;
        // THE CLASS IS COMPLETE HERE, and its scope is still open.
        self.parse_deferred(&mut members)?;
        // A NESTED TYPE'S NAME STAYS VISIBLE, because `XMLDocument::
        // DepthTracker tracker(_document);` has to read as a declaration and
        // this parser's type table is flat - one set of names per scope, with
        // the qualifier checked nowhere. Lowering resolves a qualified name
        // by its last component for the same reason. The effect is that a
        // nested name can also be written bare, which ACCEPTS a program
        // another compiler would reject; the alternative - not knowing the
        // name at all - REFUSES programs that are correct, and tinyxml2
        // writes eleven of them.
        self.pop_types_keeping();
        self.skip_attributes()?;
        Ok(ClassDecl { name, is_union, is_class, bases, members, tparams, forward: false, spec, loc })
    }

    fn member(&mut self, owner: &str) -> Result<Vec<Member>, Error> {
        self.last_inline = false;
        self.skip_attributes()?;
        let loc = self.here();
        // `public:` and friends. WHICH ONE IS KEPT - see `ast::Member`.
        for a in ["public", "private", "protected"] {
            if self.peek().is_ident(a) && self.at(1).is_punct(":") {
                self.bump();
                self.bump();
                let which = match a {
                    "public" => Access::Public,
                    "protected" => Access::Protected,
                    _ => Access::Private,
                };
                return Ok(vec![Member::Access(which)]);
            }
        }
        if self.peek().is_ident("static_assert") {
            self.bump();
            self.want("(")?;
            let _ = self.expr()?;
            if self.eat(",") {
                self.bump();
            }
            self.want(")")?;
            self.eat(";");
            return Ok(Vec::new());
        }
        if self.peek().is_ident("friend") {
            // Access control changes nothing this compiler emits, so a friend
            // declaration is read and dropped - including a definition, which
            // is a non-member function written inside a class.
            self.bump();
            let items = self.item()?;
            return Ok(items
                .into_iter()
                .filter_map(|it| match it {
                    Item::Function(f) => Some(Member::Method(f)),
                    _ => None,
                })
                .collect());
        }
        if self.peek().is_ident("template") {
            let items = self.template_item()?;
            return Ok(items
                .into_iter()
                .filter_map(|it| match it {
                    Item::Function(f) => Some(Member::Method(f)),
                    Item::Class(c) => Some(Member::Class(c)),
                    _ => None,
                })
                .collect());
        }
        if self.peek().is_ident("using") {
            let kw = self.here();
            self.bump();
            let path = self.qualified_name()?;
            if self.eat("=") {
                let ty = self.type_expr()?;
                self.want(";")?;
                let name = path.last().cloned().unwrap_or_default();
                self.declare_type(&name);
                return Ok(vec![Member::Alias { name, ty }]);
            }
            self.want(";")?;
            // `using Base::f;` BRINGS THE BASE'S OVERLOADS BACK INTO SCOPE,
            // and a derived declaration of the same name otherwise hides
            // them. Dropping it was harmless while this compiler collected
            // the whole chain into one overload set; now that it hides
            // properly, dropping it would silently lose the overloads and a
            // call could pick a different function. Refused by name.
            if path.len() > 1 {
                return Err(err(
                    kw,
                    format!(
                        "`using {}::{};` in a class is not implemented: it un-hides the \
                         base's overloads of that name, and this compiler would lose them",
                        path[..path.len() - 1].join("::"),
                        path[path.len() - 1]
                    ),
                ));
            }
            return Ok(Vec::new());
        }
        if self.peek().is_ident("typedef") {
            self.bump();
            let base = self.type_expr()?;
            let (name, ty) = self.declarator(base)?;
            self.want(";")?;
            let Some(name) = name else {
                return Err(err(loc, "a typedef needs a name"));
            };
            self.declare_type(&name);
            return Ok(vec![Member::Alias { name, ty }]);
        }
        if (self.peek().is_ident("class")
            || self.peek().is_ident("struct")
            || self.peek().is_ident("union"))
            && self.class_ahead()
        {
            let d = self.class_decl(Vec::new())?;
            self.eat(";");
            return Ok(vec![Member::Class(d)]);
        }
        if self.peek().is_ident("enum") {
            let d = self.enum_decl()?;
            self.eat(";");
            return Ok(vec![Member::Enum(d)]);
        }

        let mut is_static = false;
        let mut is_virtual = false;
        let mut explicit = false;
        loop {
            if self.eat("static") {
                is_static = true;
                continue;
            }
            if self.eat("virtual") {
                is_virtual = true;
                continue;
            }
            if self.eat("explicit") {
                explicit = true;
                continue;
            }
            if self.eat("inline") {
                self.last_inline = true;
                continue;
            }
            if self.eat("constexpr") {
                self.last_inline = true;
                continue;
            }
            if self.eat("mutable") {
                continue;
            }
            break;
        }
        let _ = explicit;

        // A DESTRUCTOR: `~C()`.
        if self.peek().is_punct("~") {
            self.bump();
            let n = self.name()?;
            if n != owner {
                return Err(err(loc, format!("`~{n}` in a definition of `{owner}`")));
            }
            self.want("(")?;
            self.want(")")?;
            let (body, is_pure) = self.fn_tail()?;
            return Ok(vec![Member::Method(FnDecl {
                // DEFINED INSIDE ITS CLASS is implicitly inline.
                inline: body.is_some(),
                name: format!("~{owner}"),
                ret: TypeExpr::Builtin(Ty::Void),
                params: Vec::new(),
                variadic: false,
                body,
                is_static: false,
                is_virtual,
                is_ctor: false,
                is_dtor: true,
                konst: false,
                is_override: false,
                is_pure,
                extern_c: false,
                tparams: Vec::new(),
                inits: Vec::new(),
                qualifier: Vec::new(),
                asm_label: None,
                loc,
            })]);
        }

        // A CONSTRUCTOR: the class's own name followed by `(`.
        if self.peek().is_ident(owner) && self.at(1).is_punct("(") {
            self.bump();
            let (params, variadic) = self.param_list()?;
            // `= delete` and `= default`, both accepted: a deleted function is
            // one nobody may call, and nothing here checks that; a defaulted
            // one is what this compiler would have generated anyway.
            let inits = self.ctor_inits()?;
            let (body, is_pure) = self.fn_tail()?;
            return Ok(vec![Member::Method(FnDecl {
                inline: body.is_some(),
                name: owner.to_string(),
                ret: TypeExpr::Builtin(Ty::Void),
                params,
                variadic,
                body,
                is_static: false,
                is_virtual: false,
                is_ctor: true,
                is_dtor: false,
                konst: false,
                is_override: false,
                is_pure,
                extern_c: false,
                tparams: Vec::new(),
                inits,
                qualifier: Vec::new(),
                asm_label: None,
                loc,
            })]);
        }

        let base = self.type_expr()?;
        let items = self.declarator_list(base, is_static, false)?;
        Ok(items
            .into_iter()
            .map(|it| match it {
                Item::Function(mut f) => {
                    f.is_virtual = f.is_virtual || is_virtual;
                    f.is_static = is_static;
                    Member::Method(f)
                }
                Item::Var { ty, name, init, is_static, .. } => {
                    Member::Field { ty, name, init, is_static }
                }
                Item::Class(c) => Member::Class(c),
                Item::Enum(e) => Member::Enum(e),
                Item::Alias { name, ty } => Member::Alias { name, ty },
                _ => Member::Access(Access::Public),
            })
            .collect())
    }

    /// A constructor's mem-initialiser list: `: a(1), b{2}, Base(x)`.
    ///
    /// One reader for both places a constructor can be written - inside the
    /// class and out of line - because two readers of the same syntax is two
    /// chances for them to accept different programs.
    fn ctor_inits(&mut self) -> Result<Vec<(String, Vec<Expr>)>, Error> {
        let mut inits = Vec::new();
        if !self.eat(":") {
            return Ok(inits);
        }
        loop {
            let n = self.name()?;
            // `Base<T>(x)` - a base class named with its arguments.
            if self.peek().is_punct("<") {
                let save = self.i;
                self.bump();
                if self.template_args().is_err() {
                    self.i = save;
                }
            }
            let args = if self.eat("(") {
                let mut a = Vec::new();
                while !self.peek().is_punct(")") {
                    a.push(self.assignment()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.want(")")?;
                a
            } else if self.eat("{") {
                let mut a = Vec::new();
                while !self.peek().is_punct("}") {
                    a.push(self.assignment()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.want("}")?;
                a
            } else {
                Vec::new()
            };
            inits.push((n, args));
            if !self.eat(",") {
                break;
            }
        }
        Ok(inits)
    }

    /// Whether what follows is an OUT-OF-LINE CONSTRUCTOR OR DESTRUCTOR
    /// definition - `StrPair::StrPair()`, `StrPair::~StrPair()`.
    ///
    /// Neither has a return type, so the ordinary path read the class name
    /// as the type and then found a declarator with no name - which it
    /// DROPPED, silently, leaving every such definition out of the object
    /// file. tinyxml2 writes thirty of them.
    fn ctor_dtor_ahead(&self) -> bool {
        if self.at(0).kind != Kind::Ident || KEYWORDS.contains(&self.at(0).text.as_str()) {
            return false;
        }
        let mut n = 0;
        let mut prev = String::new();
        loop {
            if self.at(n).kind != Kind::Ident {
                return false;
            }
            let cur = self.at(n).text.clone();
            n += 1;
            if self.at(n).is_punct("<") {
                match self.angles_end(n) {
                    Some(k) => n = k,
                    None => return false,
                }
            }
            if !self.at(n).is_punct("::") {
                return !prev.is_empty() && cur == prev && self.at(n).is_punct("(");
            }
            n += 1;
            if self.at(n).is_punct("~") {
                return self.at(n + 1).kind == Kind::Ident && self.at(n + 2).is_punct("(");
            }
            prev = cur;
        }
    }

    /// Read what `ctor_dtor_ahead` saw.
    fn ctor_dtor_definition(&mut self) -> Result<Vec<Item>, Error> {
        let loc = self.here();
        let mut parts: Vec<String> = Vec::new();
        loop {
            let n = self.name()?;
            if self.peek().is_punct("<") {
                let save = self.i;
                self.bump();
                if self.template_args().is_err() {
                    self.i = save;
                }
            }
            parts.push(n);
            if !self.peek().is_punct("::") {
                break;
            }
            self.bump();
            if self.peek().is_punct("~") {
                self.bump();
                let n = self.name()?;
                parts.push(format!("~{n}"));
                break;
            }
        }
        let name = parts.pop().unwrap_or_default();
        let is_dtor = name.starts_with('~');
        let owner = parts.last().cloned().unwrap_or_default();
        let is_ctor = !is_dtor && name == owner;
        let (params, variadic) = self.param_list()?;
        let inits = self.ctor_inits()?;
        let (body, is_pure) = self.fn_tail()?;
        Ok(vec![Item::Function(FnDecl {
            inline: self.last_inline,
            name,
            ret: TypeExpr::Builtin(Ty::Void),
            params,
            variadic,
            body,
            is_static: false,
            is_virtual: false,
            is_ctor,
            is_dtor,
            konst: false,
            is_override: false,
            is_pure,
            extern_c: false,
            tparams: Vec::new(),
            inits,
            qualifier: parts,
            asm_label: None,
            loc,
        })])
    }

    /// What follows a member function's parameter list: `const`, `override`,
    /// `noexcept`, then a body, `= 0`, `= default` or `= delete`.
    fn fn_tail(&mut self) -> Result<(Option<Vec<Stmt>>, bool), Error> {
        loop {
            // `void operator delete(void*) noexcept
            // __attribute__((__externally_visible__));` is line 127 of
            // libstdc++'s `<new>`, so an attribute HERE is not a corner case.
            let before = self.i;
            self.skip_attributes()?;
            if self.i != before {
                continue;
            }
            // `noexcept(false)` - the CONDITIONAL form, which is what
            // `_GLIBCXX_THROW(std::bad_alloc)` expands to under C++17. The
            // condition is dropped: nothing here unwinds, so a function's
            // exception specification changes nothing it emits. Not
            // consuming the parenthesis left `(false)` in the stream and the
            // declaration after it unparseable.
            if self.peek().is_ident("noexcept") {
                let loc = self.here();
                self.bump();
                if self.peek().is_punct("(") {
                    self.bump();
                    self.skip_balanced(loc)?;
                }
                continue;
            }
            if self.eat("const") || self.eat("volatile") {
                continue;
            }
            if self.peek().is_ident("override") || self.peek().is_ident("final") {
                self.bump();
                continue;
            }
            if self.peek().is_ident("throw") && self.at(1).is_punct("(") {
                // A dynamic exception specification, removed from the
                // language in C++17 and still present in older headers.
                self.bump();
                let mut depth = 0;
                loop {
                    if self.done() {
                        break;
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
                }
                continue;
            }
            break;
        }
        if self.eat("=") {
            // `= 0` is pure virtual; `= default` and `= delete` are accepted.
            if self.peek().kind == Kind::Number {
                self.bump();
                self.eat(";");
                return Ok((None, true));
            }
            self.bump();
            self.eat(";");
            return Ok((None, false));
        }
        if self.peek().is_punct("{") {
            // Inside a class body the tokens are set aside - see
            // `Stmt::Deferred` - and parsed once the class is complete.
            if self.in_class > 0 {
                let loc = self.here();
                let start = self.i;
                let mut depth = 0;
                loop {
                    if self.done() {
                        return Err(err(loc, "unterminated member function body"));
                    }
                    let t = self.bump();
                    if t.is_punct("{") {
                        depth += 1;
                    } else if t.is_punct("}") {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
                return Ok((Some(vec![Stmt::Deferred(start, self.i)]), false));
            }
            return Ok((Some(self.block()?), false));
        }
        self.eat(";");
        Ok((None, false))
    }

    /// Parse the bodies set aside while the class body was read.
    ///
    /// The caller has just consumed the class's closing brace and has NOT yet
    /// popped its type scope, so every nested type the class declares is in
    /// scope here no matter where in the body it was written. `in_class` is
    /// cleared for the duration: a body nested inside one of these is parsed
    /// where it stands, because by then the class is complete.
    fn parse_deferred(&mut self, members: &mut [Member]) -> Result<(), Error> {
        let save_i = self.i;
        let save_depth = std::mem::replace(&mut self.in_class, 0);
        let save_tparams = self.tparams.clone();
        let mut out = Ok(());
        for m in members.iter_mut() {
            let Member::Method(f) = m else { continue };
            let Some(body) = &f.body else { continue };
            let [Stmt::Deferred(start, end)] = body[..] else { continue };
            // A MEMBER TEMPLATE'S OWN PARAMETERS ARE TYPES IN ITS BODY.
            //
            // `template<class T, int N> T* make(Pool<N>& pool) { T* n = new
            // (pool.Alloc()) T(this); ... }` is tinyxml2's
            // `CreateUnlinkedNode`, and by the time the body is read here
            // `template_item` has already put `self.tparams` back - so `T`
            // was not a type, `T* n = ...` was not a declaration, and the
            // body silently became a chain of multiplications. It compiled.
            self.tparams = f.tparams.iter().map(|p| p.name.clone()).collect();
            self.tparams.extend(save_tparams.iter().cloned());
            self.i = start;
            match self.block() {
                Ok(stmts) => f.body = Some(stmts),
                Err(e) => {
                    out = Err(e);
                    break;
                }
            }
            let _ = end;
        }
        self.tparams = save_tparams;
        self.in_class = save_depth;
        self.i = save_i;
        out
    }

    fn enum_decl(&mut self) -> Result<EnumDecl, Error> {
        let loc = self.here();
        self.want("enum")?;
        // `enum class E : int { }` - the scoped form. Accepted, and its
        // enumerators are put in the enclosing scope like an unscoped one,
        // which is laxer than the language and refuses nothing.
        self.eat("class");
        self.eat("struct");
        self.skip_attributes()?;
        let name = if self.peek().is_punct("{") || self.peek().is_punct(":") {
            String::new()
        } else {
            self.name()?
        };
        if !name.is_empty() {
            self.declare_type(&name);
        }
        if self.eat(":") {
            let _ = self.type_expr()?;
        }
        let mut values = Vec::new();
        if self.eat("{") {
            while !self.eat("}") {
                if self.done() {
                    return Err(err(loc, "unterminated enum body"));
                }
                let n = self.name()?;
                let v = if self.eat("=") { Some(self.conditional()?) } else { None };
                values.push((n, v));
                if !self.eat(",") {
                    self.want("}")?;
                    break;
                }
            }
        }
        Ok(EnumDecl { name, values, loc })
    }

    // --------------------------------------------------------- declarators

    /// One or more declarators sharing a type: `int a, *b, c[3];`
    fn declarator_list(
        &mut self,
        base: TypeExpr,
        is_static: bool,
        is_extern: bool,
    ) -> Result<Vec<Item>, Error> {
        let mut out = Vec::new();
        loop {
            let loc = self.here();
            // An out-of-line member definition: `void C::f() { }`.
            let mut qualifier = Vec::new();
            let (name, ty) = self.declarator_q(base.clone(), &mut qualifier)?;
            let Some(name) = name else {
                self.eat(";");
                return Ok(out);
            };
            // A function, if the declarator ended in a parameter list.
            let asm_label = self.last_asm.take();
            if let TypeExpr::Func { ret, params, variadic } = ty.clone() {
                let named = std::mem::take(&mut self.last_params);
                let params: Vec<Param> = if named.len() == params.len() {
                    named
                } else {
                    params
                        .into_iter()
                        .map(|t| Param { ty: t, name: None, default: None })
                        .collect()
                };
                let (body, is_pure) = self.fn_tail()?;
                out.push(Item::Function(FnDecl {
                    // Inside a class body a definition is implicitly inline;
                    // elsewhere only the keyword says so.
                    inline: body.is_some() && (self.in_class > 0 || self.last_inline),
                    name,
                    ret: *ret,
                    params,
                    variadic,
                    body,
                    is_static,
                    is_virtual: false,
                    is_ctor: false,
                    is_dtor: false,
                    konst: self.last_const,
                    is_override: false,
                    is_pure,
                    extern_c: false,
                    tparams: Vec::new(),
                    inits: Vec::new(),
                    qualifier,
                    asm_label,
                    loc,
                }));
                return Ok(out);
            }
            // `int x __attribute__((aligned(16))) = 0;` - an attribute after
            // the declarator and before the initialiser.
            self.skip_attributes()?;
            let init = if self.eat("=") {
                if self.peek().is_punct("{") {
                    Some(Init::Brace(self.braced()?))
                } else {
                    Some(Init::Eq(self.assignment()?))
                }
            } else if self.peek().is_punct("(") {
                // `C c(1, 2);` - a constructor's arguments.
                self.bump();
                let mut args = Vec::new();
                while !self.peek().is_punct(")") {
                    args.push(self.assignment()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.want(")")?;
                Some(Init::Paren(args))
            } else if self.peek().is_punct("{") {
                Some(Init::Brace(self.braced()?))
            } else {
                None
            };
            out.push(Item::Var {
                ty,
                name,
                init,
                is_static,
                is_extern,
                qualifier: std::mem::take(&mut qualifier),
                inline: self.last_inline,
            });
            if !self.eat(",") {
                break;
            }
        }
        self.want(";")?;
        Ok(out)
    }

    fn braced(&mut self) -> Result<Vec<Expr>, Error> {
        self.want("{")?;
        let mut out = Vec::new();
        while !self.peek().is_punct("}") {
            if self.done() {
                return Err(err(self.here(), "unterminated braced initialiser"));
            }
            out.push(self.assignment()?);
            if !self.eat(",") {
                break;
            }
        }
        self.want("}")?;
        Ok(out)
    }

    fn declarator(&mut self, base: TypeExpr) -> Result<(Option<String>, TypeExpr), Error> {
        let mut q = Vec::new();
        self.declarator_q(base, &mut q)
    }

    /// A declarator, collecting any `C::` qualifier the name carried.
    fn declarator_q(
        &mut self,
        base: TypeExpr,
        qualifier: &mut Vec<String>,
    ) -> Result<(Option<String>, TypeExpr), Error> {
        let mut ty = base;
        self.last_const = false;
        self.skip_attributes()?;
        loop {
            if self.eat("*") {
                ty = TypeExpr::Ptr(Box::new(ty));
                loop {
                    if self.eat("const") || self.eat("__const") || self.eat("__const__") {
                        ty = TypeExpr::Const(Box::new(ty));
                        continue;
                    }
                    if self.eat("volatile")
                        || self.eat("__volatile")
                        || self.eat("__volatile__")
                        || self.eat_noise()
                    {
                        continue;
                    }
                    break;
                }
                self.skip_attributes()?;
                continue;
            }
            if self.peek().is_punct("&&") {
                self.bump();
                ty = TypeExpr::RvalueRef(Box::new(ty));
                continue;
            }
            if self.eat("&") {
                ty = TypeExpr::Ref(Box::new(ty));
                continue;
            }
            break;
        }
        // `operator+`, `operator()`, `operator delete` - a name, not a path.
        if self.peek().is_ident("operator") {
            let name = self.operator_name()?;
            let ty = self.suffixes(ty)?;
            return Ok((Some(name), ty));
        }
        // A parenthesised declarator: `int (*f)(void)`. Two passes, as in the
        // C parser, for the same reason - what follows the group says what the
        // group wraps.
        if self.peek().is_punct("(")
            && !self.at(1).is_punct(")")
            && !self.starts_type(1)
        {
            let group = self.i;
            self.bump();
            let _ = self.declarator(TypeExpr::Builtin(Ty::Void))?;
            self.want(")")?;
            let wrapped = self.suffixes(ty)?;
            let after = self.i;
            self.i = group + 1;
            let (name, built) = self.declarator_q(wrapped, qualifier)?;
            self.want(")")?;
            self.i = after;
            return Ok((name, built));
        }
        let name = if self.peek().kind == Kind::Ident
            && !KEYWORDS.contains(&self.peek().text.as_str())
        {
            // A qualified name: `C::f`, `ns::C::f`.
            let mut parts = vec![self.bump().text];
            while self.peek().is_punct("::") {
                self.bump();
                if self.peek().is_punct("~") {
                    // An out-of-line destructor: `C::~C()`.
                    self.bump();
                    let n = self.name()?;
                    parts.push(format!("~{n}"));
                    continue;
                }
                if self.peek().is_ident("operator") {
                    parts.push(self.operator_name()?);
                    continue;
                }
                // A template argument list on a qualifier:
                // `Box<T>::get`.
                if self.peek().is_punct("<") {
                    let save = self.i;
                    self.bump();
                    if self.template_args().is_err() {
                        self.i = save;
                    }
                    continue;
                }
                parts.push(self.name()?);
            }
            let last = parts.pop().unwrap_or_default();
            *qualifier = parts;
            Some(last)
        } else {
            None
        };
        let ty = self.suffixes(ty)?;
        self.skip_attributes()?;
        self.last_asm = self.read_asm_label()?;
        self.skip_attributes()?;
        Ok((name, ty))
    }

    fn operator_name(&mut self) -> Result<String, Error> {
        self.want("operator")?;
        // `operator new[]`, `operator()`, `operator[]`, and every symbol.
        if self.eat("new") {
            if self.eat("[") {
                self.want("]")?;
                return Ok("operator new[]".into());
            }
            return Ok("operator new".into());
        }
        if self.eat("delete") {
            if self.eat("[") {
                self.want("]")?;
                return Ok("operator delete[]".into());
            }
            return Ok("operator delete".into());
        }
        if self.eat("(") {
            self.want(")")?;
            return Ok("operator()".into());
        }
        if self.eat("[") {
            self.want("]")?;
            return Ok("operator[]".into());
        }
        // A conversion operator, `operator int()`. Refused by name: it is a
        // conversion the overload resolver would have to consider everywhere,
        // and one that is read and dropped would change which overload wins.
        if self.starts_type(0) {
            let t = self.type_expr()?;
            let _ = t;
            return Err(err(
                self.here(),
                "a conversion operator is not implemented",
            ));
        }
        let t = self.bump();
        if t.kind != Kind::Punct {
            return Err(err(t.loc, format!("`operator {t}` is not an operator")));
        }
        // `operator->*` and the compound assignments arrive as one token
        // already, because the C++ punctuator table has them.
        Ok(format!("operator{}", t.text))
    }

    /// `[n]` and `(params)`, right to left.
    fn suffixes(&mut self, ty: TypeExpr) -> Result<TypeExpr, Error> {
        if self.peek().is_punct("[") {
            self.bump();
            let n = if self.peek().is_punct("]") {
                None
            } else {
                Some(Box::new(self.conditional()?))
            };
            self.want("]")?;
            let of = self.suffixes(ty)?;
            return Ok(TypeExpr::Array(Box::new(of), n));
        }
        // A `(` HERE IS A PARAMETER LIST ONLY IF SOMETHING THAT CAN START A
        // PARAMETER FOLLOWS IT. `Counter d(40);` is a variable with a
        // constructor argument, and reading it as a declarator made `40` a
        // parameter declaration and failed with "expected a type, found
        // `40`" - the most vexing parse, resolved the way the standard
        // resolves it: a parenthesised thing that cannot be a parameter is an
        // initialiser.
        if self.peek().is_punct("(") && self.param_list_ahead() {
            self.bump();
            let (params, variadic) = self.param_list_open()?;
            // A trailing `const` belongs to the function, and the caller
            // reads it off `last_const`.
            let mut konst = false;
            loop {
                if self.peek().is_ident("const") {
                    konst = true;
                    self.bump();
                    continue;
                }
                if self.peek().is_ident("volatile") || self.peek().is_ident("noexcept") {
                    self.bump();
                    // `noexcept(expr)` carries a condition.
                    if self.peek().is_punct("(") {
                        let loc = self.here();
                        self.bump();
                        self.skip_balanced(loc)?;
                    }
                    continue;
                }
                if self.eat_noise() {
                    continue;
                }
                break;
            }
            self.last_const = konst;
            self.last_params = params.clone();
            let ret = self.suffixes(ty)?;
            return Ok(TypeExpr::Func {
                ret: Box::new(ret),
                params: params.into_iter().map(|p| p.ty).collect(),
                variadic,
            });
        }
        Ok(ty)
    }

    /// Whether the `(` at the cursor opens a parameter list rather than an
    /// initialiser.
    fn param_list_ahead(&self) -> bool {
        self.at(1).is_punct(")") || self.at(1).is_punct("...") || self.starts_type(1)
    }

    fn param_list(&mut self) -> Result<(Vec<Param>, bool), Error> {
        self.want("(")?;
        self.param_list_open()
    }

    /// The parameters, with the `(` already consumed.
    fn param_list_open(&mut self) -> Result<(Vec<Param>, bool), Error> {
        let mut out = Vec::new();
        let mut variadic = false;
        if self.eat(")") {
            return Ok((out, variadic));
        }
        // `(void)` is an empty list, as in C.
        if self.peek().is_ident("void") && self.at(1).is_punct(")") {
            self.bump();
            self.bump();
            return Ok((out, variadic));
        }
        loop {
            if self.eat("...") {
                variadic = true;
                break;
            }
            let base = self.type_expr()?;
            let (name, ty) = self.declarator(base)?;
            let default = if self.eat("=") { Some(self.assignment()?) } else { None };
            out.push(Param { ty, name, default });
            if !self.eat(",") {
                break;
            }
        }
        self.want(")")?;
        Ok((out, variadic))
    }

    // --------------------------------------------------------------- types

    fn qualified_name(&mut self) -> Result<Vec<String>, Error> {
        let mut out = Vec::new();
        self.eat("::");
        out.push(self.name()?);
        while self.peek().is_punct("::") {
            self.bump();
            out.push(self.name()?);
        }
        Ok(out)
    }

    pub fn type_expr(&mut self) -> Result<TypeExpr, Error> {
        let loc = self.here();
        let mut konst = false;
        let mut vol = false;
        loop {
            if self.eat("const") || self.eat("__const") || self.eat("__const__") {
                konst = true;
                continue;
            }
            if self.eat("volatile") || self.eat("__volatile") || self.eat("__volatile__") {
                vol = true;
                continue;
            }
            if self.eat("inline") {
                self.last_inline = true;
                continue;
            }
            // `constexpr` ON A FUNCTION IMPLIES `inline`, which is why
            // libstdc++'s `constexpr std::operator|(byte, byte)` is emitted
            // by every unit that includes `<cstddef>`.
            if self.eat("constexpr") {
                self.last_inline = true;
                continue;
            }
            if self.eat("typename") {
                continue;
            }
            if self.eat_noise() {
                continue;
            }
            // `[[__gnu__::__always_inline__]] constexpr T f()` - an
            // attribute may come BEFORE the other specifiers, so consuming
            // one has to send the loop round again rather than fall out of
            // it. libstdc++ writes exactly this in `<cstddef>`.
            let before = self.i;
            self.skip_attributes()?;
            if self.i != before {
                continue;
            }
            if self.at_noise() || self.peek().is_ident("const") {
                continue;
            }
            break;
        }
        let mut base = self.type_core(loc)?;
        loop {
            if self.eat("const") || self.eat("__const") || self.eat("__const__") {
                konst = true;
                continue;
            }
            if self.eat("volatile") || self.eat("__volatile") || self.eat("__volatile__") {
                vol = true;
                continue;
            }
            if self.eat_noise() {
                continue;
            }
            break;
        }
        if vol {
            base = TypeExpr::Volatile(Box::new(base));
        }
        if konst {
            base = TypeExpr::Const(Box::new(base));
        }
        Ok(base)
    }

    fn type_core(&mut self, loc: Loc) -> Result<TypeExpr, Error> {
        // The built-in combinations: `unsigned long long`, `signed char`.
        let mut longs = 0;
        let mut shorts = 0;
        let mut signed: Option<bool> = None;
        let mut core: Option<&'static str> = None;
        let start = self.i;
        loop {
            let t = self.peek().clone();
            if t.kind != Kind::Ident {
                break;
            }
            match t.text.as_str() {
                "long" => {
                    longs += 1;
                    self.bump();
                }
                "short" => {
                    shorts += 1;
                    self.bump();
                }
                // `__signed__` IS A REAL ALTERNATE KEYWORD, and
                // `typedef __signed__ char __s8;` is line 20 of
                // `asm-generic/int-ll64.h`. There is no `__unsigned__`: an
                // invented keyword is worse than a missing one, because it
                // accepts a program no other compiler will.
                "signed" | "__signed" | "__signed__" => {
                    signed = Some(true);
                    self.bump();
                }
                "unsigned" => {
                    signed = Some(false);
                    self.bump();
                }
                "void" | "bool" | "char" | "int" | "float" | "double" | "wchar_t"
                | "char16_t" | "char32_t" => {
                    if core.is_some() {
                        break;
                    }
                    core = Some(match t.text.as_str() {
                        "void" => "void",
                        "bool" => "bool",
                        "char" => "char",
                        "int" => "int",
                        "float" => "float",
                        "wchar_t" => "wchar_t",
                        "char16_t" => "char16_t",
                        "char32_t" => "char32_t",
                        _ => "double",
                    });
                    self.bump();
                }
                _ => break,
            }
        }
        if self.i > start {
            let sgn = signed.unwrap_or(true);
            let ty = match core {
                Some("void") => Ty::Void,
                Some("bool") => Ty::Bool,
                Some("char") => match signed {
                    None => Ty::Char,
                    Some(true) => Ty::SChar,
                    Some(false) => Ty::UChar,
                },
                Some("wchar_t") | Some("char32_t") => {
                    if sgn {
                        Ty::Int
                    } else {
                        Ty::UInt
                    }
                }
                Some("char16_t") => Ty::UShort,
                Some("float") => Ty::Float,
                Some("double") => {
                    if longs >= 1 {
                        Ty::LongDouble
                    } else {
                        Ty::Double
                    }
                }
                _ => {
                    if longs >= 2 {
                        if sgn { Ty::LongLong } else { Ty::ULongLong }
                    } else if longs == 1 {
                        if sgn { Ty::Long } else { Ty::ULong }
                    } else if shorts == 1 {
                        if sgn { Ty::Short } else { Ty::UShort }
                    } else if sgn {
                        Ty::Int
                    } else {
                        Ty::UInt
                    }
                }
            };
            return Ok(TypeExpr::Builtin(ty));
        }
        if self.eat("auto") {
            return Ok(TypeExpr::Auto);
        }
        // `__typeof__(x)` is a type specifier, and glibc writes it.
        if self.peek().is_ident("typeof")
            || self.peek().is_ident("__typeof")
            || self.peek().is_ident("__typeof__")
        {
            self.bump();
            self.want("(")?;
            let e = self.expr()?;
            self.want(")")?;
            return Ok(TypeExpr::DeclType(Box::new(e)));
        }
        if self.eat("decltype") {
            self.want("(")?;
            let e = self.expr()?;
            self.want(")")?;
            return Ok(TypeExpr::DeclType(Box::new(e)));
        }
        // A DEFINITION in a type position: `struct { ... }`, or
        // `struct S { ... }` where the type is the thing being defined.
        if (self.peek().is_ident("struct")
            || self.peek().is_ident("class")
            || self.peek().is_ident("union"))
            && self.class_ahead()
        {
            let mut d = self.class_decl(Vec::new())?;
            if d.name.is_empty() {
                self.anon += 1;
                d.name = format!("<anon{}>", self.anon);
                self.declare_type(&d.name);
            }
            let name = d.name.clone();
            self.pending.push(Item::Class(d));
            return Ok(TypeExpr::Path(vec![PathStep {
                name,
                args: Vec::new(),
                had_args: false,
            }]));
        }
        if self.peek().is_ident("enum") && self.enum_ahead() {
            let mut d = self.enum_decl()?;
            if d.name.is_empty() {
                self.anon += 1;
                d.name = format!("<anon{}>", self.anon);
                self.declare_type(&d.name);
            }
            let name = d.name.clone();
            self.pending.push(Item::Enum(d));
            return Ok(TypeExpr::Path(vec![PathStep {
                name,
                args: Vec::new(),
                had_args: false,
            }]));
        }
        // An elaborated specifier: `struct S`, `class C`, `enum E`.
        //
        // IT DECLARES THE TAG. `struct _IO_marker;` on its own, and
        // `struct _IO_marker *_markers;` as a member, are both a declaration
        // of an incomplete type - and a pointer to one is legal before the
        // definition exists. Producing nothing for the first form left
        // `_IO_marker` unknown, and glibc's `struct_FILE.h` has three of them.
        if self.peek().is_ident("struct")
            || self.peek().is_ident("class")
            || self.peek().is_ident("union")
            || self.peek().is_ident("enum")
        {
            let kw = self.bump();
            let loc = kw.loc;
            // `struct __attribute__((packed)) S *p;` puts it here too.
            self.skip_attributes()?;
            let steps = self.path()?;
            if let Some(first) = steps.first() {
                if steps.len() == 1 && !self.is_type_name(&first.name) {
                    self.declare_type(&first.name);
                    if kw.text == "enum" {
                        self.pending.push(Item::Enum(EnumDecl {
                            name: first.name.clone(),
                            values: Vec::new(),
                            loc,
                        }));
                    } else {
                        self.pending.push(Item::Class(ClassDecl {
                            name: first.name.clone(),
                            is_union: kw.text == "union",
                            is_class: kw.text == "class",
                            bases: Vec::new(),
                            members: Vec::new(),
                            tparams: Vec::new(),
                            forward: true,
                            spec: None,
                            loc,
                        }));
                    }
                }
            }
            return Ok(TypeExpr::Path(steps));
        }
        if self.peek().kind == Kind::Ident && !KEYWORDS.contains(&self.peek().text.as_str()) {
            let steps = self.path()?;
            return Ok(TypeExpr::Path(steps));
        }
        if self.peek().is_punct("::") {
            self.bump();
            let steps = self.path()?;
            return Ok(TypeExpr::Path(steps));
        }
        Err(err(loc, format!("expected a type, found {}", self.show())))
    }

    /// `A::B<int>::C`, with the arguments at each step.
    fn path(&mut self) -> Result<Vec<PathStep>, Error> {
        let mut out = Vec::new();
        loop {
            let name = self.name()?;
            let mut args = Vec::new();
            let mut had = false;
            if self.peek().is_punct("<") && self.templates.contains(&name) {
                self.bump();
                args = self.template_args()?;
                had = true;
            }
            out.push(PathStep { name, args, had_args: had });
            if self.peek().is_punct("::") && self.at(1).kind == Kind::Ident {
                self.bump();
                continue;
            }
            break;
        }
        Ok(out)
    }

    /// The arguments of a template-id, with the `<` already consumed.
    fn template_args(&mut self) -> Result<Vec<TypeExpr>, Error> {
        let mut out = Vec::new();
        if self.close_angle() {
            return Ok(out);
        }
        loop {
            // A TYPE OR A VALUE, and the grammar does not say which from the
            // first token: `ITEM_SIZE` is a name like a type's and
            // `sizeof(XMLElement)` is not. So a type-id is TRIED, and what
            // does not end cleanly at a `,` or a `>` is re-read as a
            // constant expression instead.
            let save = self.i;
            let mut done = false;
            if self.starts_type(0) || self.peek().is_punct("::") {
                if let Ok(base) = self.type_expr() {
                    if let Ok((_, ty)) = self.abstract_declarator(base) {
                        if self.peek().is_punct(",")
                            || self.peek().is_punct(">")
                            || self.peek().is_punct(">>")
                            || self.peek().is_punct(">=")
                        {
                            out.push(ty);
                            done = true;
                        }
                    }
                }
            }
            if !done {
                self.i = save;
                // `>` ENDS THE LIST AND IS NOT A COMPARISON here, which the
                // expression grammar has no way to know on its own.
                self.no_gt += 1;
                let e = self.conditional();
                self.no_gt -= 1;
                out.push(TypeExpr::Value(Box::new(e?)));
            }
            if self.eat(",") {
                continue;
            }
            break;
        }
        if !self.close_angle() {
            return Err(err(
                self.here(),
                format!("expected `>` in a template argument list, found {}", self.show()),
            ));
        }
        Ok(out)
    }

    // ---------------------------------------------------------- statements

    fn block(&mut self) -> Result<Vec<Stmt>, Error> {
        self.want("{")?;
        self.push_types();
        let mut out = Vec::new();
        while !self.eat("}") {
            if self.done() {
                self.pop_types();
                return Err(err(self.here(), "unterminated block"));
            }
            out.push(self.stmt()?);
        }
        self.pop_types();
        Ok(out)
    }

    /// Whether what follows is a declaration rather than an expression.
    ///
    /// `A * b;` needs the symbol table, as in C. `A(b);` is a declaration of
    /// `b` only if `A` is a type, and a call otherwise.
    fn declaration_ahead(&self) -> bool {
        if !self.starts_type(0) {
            return false;
        }
        // A type name followed by `(` at statement level is a call unless the
        // whole thing is a declaration - `C c(1);` - which is told apart by
        // the name after the type.
        let t = self.peek();
        if t.kind == Kind::Ident && self.is_type_name(&t.text) {
            // Walk the whole nested name - `A::B`, `A<T>`, `A<T>::B` - and
            // then look at what comes after it. THE TEMPLATE ARGUMENTS HAVE
            // TO BE WALKED OVER rather than treated as the end of the scan:
            // `MemPoolT< ITEM_SIZE >::Clear();` is a CALL of an inherited
            // member, and stopping at the `<` read it as a declaration of
            // nothing. tinyxml2's destructor is one line and that is the
            // line.
            let mut n = 1;
            loop {
                if self.at(n).is_punct("<") {
                    match self.angles_end(n) {
                        Some(k) => {
                            n = k;
                            continue;
                        }
                        None => break,
                    }
                }
                if self.at(n).is_punct("::") {
                    n += 2;
                    continue;
                }
                break;
            }
            // `A::b = 1;` is an assignment and `A<T>::f()` a call, not a
            // declaration.
            if self.at(n).is_punct("(")
                || self.at(n).is_punct(".")
                || self.at(n).is_punct("=")
                || self.at(n).is_punct("->")
            {
                return false;
            }
        }
        true
    }

    /// Where the template argument list opening at `n` ends, WITHOUT
    /// CONSUMING ANYTHING, or `None` if it never closes.
    ///
    /// Angles do not nest like parentheses - `>>` is one token - so the depth
    /// moves by two when that token appears. Anything inside parentheses or
    /// brackets is skipped whole, so a `>` in `A<(a > b)>` is not counted.
    fn angles_end(&self, n: usize) -> Option<usize> {
        let mut depth = 0i32;
        let mut k = n;
        loop {
            let t = self.at(k);
            if t.kind == Kind::Eof {
                return None;
            }
            if t.is_punct("(") || t.is_punct("[") {
                let close = if t.is_punct("(") { ")" } else { "]" };
                let open = if t.is_punct("(") { "(" } else { "[" };
                let mut d = 1;
                k += 1;
                while d > 0 {
                    let t = self.at(k);
                    if t.kind == Kind::Eof {
                        return None;
                    }
                    if t.is_punct(open) {
                        d += 1;
                    } else if t.is_punct(close) {
                        d -= 1;
                    }
                    k += 1;
                }
                continue;
            }
            if t.is_punct("<") {
                depth += 1;
            } else if t.is_punct(">") {
                depth -= 1;
            } else if t.is_punct(">>") {
                depth -= 2;
            } else if t.is_punct(";") || t.is_punct("{") {
                // A `<` that was a comparison after all.
                return None;
            }
            k += 1;
            if depth <= 0 {
                return Some(k);
            }
        }
    }

    fn stmt(&mut self) -> Result<Stmt, Error> {
        self.deeper()?;
        let r = self.stmt_inner();
        self.depth -= 1;
        r
    }

    fn stmt_inner(&mut self) -> Result<Stmt, Error> {
        self.skip_attributes()?;
        let loc = self.here();
        if self.peek().is_punct("{") {
            return Ok(Stmt::Block(self.block()?));
        }
        if self.eat(";") {
            return Ok(Stmt::Empty);
        }
        if self.peek().is_ident("static_assert") {
            self.bump();
            self.want("(")?;
            let _ = self.expr()?;
            if self.eat(",") {
                self.bump();
            }
            self.want(")")?;
            self.eat(";");
            return Ok(Stmt::Empty);
        }
        if self.eat("return") {
            if self.eat(";") {
                return Ok(Stmt::Return(None));
            }
            let e = if self.peek().is_punct("{") {
                let items = self.braced()?;
                Expr { kind: ExprKind::Braced(items), loc }
            } else {
                self.expr()?
            };
            self.want(";")?;
            return Ok(Stmt::Return(Some(e)));
        }
        if self.eat("if") {
            // `if constexpr` is accepted and behaves as `if`.
            self.eat("constexpr");
            self.want("(")?;
            let cond = Box::new(self.condition()?);
            self.want(")")?;
            let then = Box::new(self.stmt()?);
            let other = if self.eat("else") {
                Some(Box::new(self.stmt()?))
            } else {
                None
            };
            return Ok(Stmt::If { cond, then, other });
        }
        if self.eat("while") {
            self.want("(")?;
            let cond = Box::new(self.condition()?);
            self.want(")")?;
            return Ok(Stmt::While { cond, body: Box::new(self.stmt()?) });
        }
        if self.eat("do") {
            let body = Box::new(self.stmt()?);
            self.want("while")?;
            self.want("(")?;
            let cond = self.expr()?;
            self.want(")")?;
            self.want(";")?;
            return Ok(Stmt::DoWhile { body, cond });
        }
        if self.eat("for") {
            self.want("(")?;
            self.push_types();
            // A RANGE FOR is told from an ordinary one by the `:` after the
            // declarator, which means the init clause has to be parsed as a
            // declaration first.
            let save = self.i;
            if self.declaration_ahead() {
                if let Ok(r) = self.try_range_for() {
                    self.pop_types();
                    return Ok(r);
                }
                self.i = save;
            }
            let init = if self.eat(";") {
                None
            } else if self.declaration_ahead() {
                Some(Box::new(self.declaration_stmt()?))
            } else {
                let e = self.expr()?;
                self.want(";")?;
                Some(Box::new(Stmt::Expr(e)))
            };
            let cond = if self.peek().is_punct(";") {
                None
            } else {
                Some(self.expr()?)
            };
            self.want(";")?;
            let step = if self.peek().is_punct(")") {
                None
            } else {
                Some(self.expr()?)
            };
            self.want(")")?;
            let body = Box::new(self.stmt()?);
            self.pop_types();
            return Ok(Stmt::For { init, cond, step, body });
        }
        if self.eat("switch") {
            self.want("(")?;
            let on = self.expr()?;
            self.want(")")?;
            return Ok(Stmt::Switch { on, body: Box::new(self.stmt()?) });
        }
        if self.eat("case") {
            let v = self.conditional()?;
            self.want(":")?;
            return Ok(Stmt::Case(Some(v), Box::new(self.stmt()?)));
        }
        if self.eat("default") {
            self.want(":")?;
            return Ok(Stmt::Case(None, Box::new(self.stmt()?)));
        }
        if self.eat("break") {
            self.want(";")?;
            return Ok(Stmt::Break);
        }
        if self.eat("continue") {
            self.want(";")?;
            return Ok(Stmt::Continue);
        }
        if self.eat("goto") {
            let n = self.name()?;
            self.want(";")?;
            return Ok(Stmt::Goto(n));
        }
        if self.eat("try") {
            let body = self.block()?;
            let mut catches = Vec::new();
            while self.eat("catch") {
                self.want("(")?;
                let (ty, name) = if self.eat("...") {
                    (None, None)
                } else {
                    let base = self.type_expr()?;
                    let (n, t) = self.declarator(base)?;
                    (Some(t), n)
                };
                self.want(")")?;
                catches.push(Catch { ty, name, body: self.block()? });
            }
            return Ok(Stmt::Try { body, catches });
        }
        // A label.
        if self.peek().kind == Kind::Ident
            && !KEYWORDS.contains(&self.peek().text.as_str())
            && self.at(1).is_punct(":")
            && !self.at(1).is_punct("::")
        {
            let n = self.bump().text;
            self.bump();
            return Ok(Stmt::Label(n, Box::new(self.stmt()?)));
        }
        if self.declaration_ahead() {
            return self.declaration_stmt();
        }
        let e = self.expr()?;
        self.want(";")?;
        Ok(Stmt::Expr(e))
    }

    /// `if (T x = e)` and `while (e)` - a condition may declare.
    fn condition(&mut self) -> Result<Stmt, Error> {
        if self.declaration_ahead() {
            let save = self.i;
            if let Ok(s) = self.condition_decl() {
                return Ok(s);
            }
            self.i = save;
        }
        Ok(Stmt::Expr(self.expr()?))
    }

    fn condition_decl(&mut self) -> Result<Stmt, Error> {
        let base = self.type_expr()?;
        let (name, ty) = self.declarator(base)?;
        let Some(name) = name else {
            return Err(err(self.here(), "a condition's declaration needs a name"));
        };
        self.want("=")?;
        let init = Some(Init::Eq(self.assignment()?));
        if !self.peek().is_punct(")") {
            return Err(err(self.here(), "a condition declares exactly one name"));
        }
        Ok(Stmt::Local { ty, name, init, is_static: false })
    }

    fn try_range_for(&mut self) -> Result<Stmt, Error> {
        let base = self.type_expr()?;
        let (name, ty) = self.declarator(base)?;
        let Some(name) = name else {
            return Err(err(self.here(), "a range for needs a name"));
        };
        self.want(":")?;
        let over = self.expr()?;
        self.want(")")?;
        let body = Box::new(self.stmt()?);
        Ok(Stmt::RangeFor { ty, name, over, body })
    }

    fn declaration_stmt(&mut self) -> Result<Stmt, Error> {
        let mut is_static = false;
        loop {
            if self.eat("static") {
                is_static = true;
                continue;
            }
            if self.eat("register") || self.eat("auto_") {
                continue;
            }
            break;
        }
        // A local class or enum.
        if (self.peek().is_ident("class")
            || self.peek().is_ident("struct")
            || self.peek().is_ident("union"))
            && self.class_ahead()
        {
            return Err(err(self.here(), "a class defined inside a function is not implemented"));
        }
        if self.peek().is_ident("typedef") {
            self.bump();
            let base = self.type_expr()?;
            let (name, _) = self.declarator(base)?;
            self.want(";")?;
            if let Some(n) = name {
                self.declare_type(&n);
            }
            return Ok(Stmt::Empty);
        }
        let base = self.type_expr()?;
        let mut out = Vec::new();
        loop {
            let (name, ty) = self.declarator(base.clone())?;
            let Some(name) = name else {
                return Err(err(self.here(), "a declaration needs a name"));
            };
            let init = if self.eat("=") {
                if self.peek().is_punct("{") {
                    Some(Init::Brace(self.braced()?))
                } else {
                    Some(Init::Eq(self.assignment()?))
                }
            } else if self.peek().is_punct("(") {
                self.bump();
                let mut args = Vec::new();
                while !self.peek().is_punct(")") {
                    args.push(self.assignment()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.want(")")?;
                Some(Init::Paren(args))
            } else if self.peek().is_punct("{") {
                Some(Init::Brace(self.braced()?))
            } else {
                None
            };
            out.push(Stmt::Local { ty, name, init, is_static });
            if !self.eat(",") {
                break;
            }
        }
        self.want(";")?;
        Ok(if out.len() == 1 {
            out.pop().unwrap()
        } else {
            // NOT A `Block`: see `ast::Stmt::Decls`.
            Stmt::Decls(out)
        })
    }

    // --------------------------------------------------------- expressions

    pub fn expr(&mut self) -> Result<Expr, Error> {
        // A PARENTHESISED OR BRACKETED GROUP IS NOT THE ARGUMENT LIST, so a
        // `>` inside one is a comparison again. Every nested group in this
        // grammar is read through `expr` or `assignment`, so clearing the
        // flag in those two places covers all of them.
        let save = std::mem::take(&mut self.no_gt);
        let out = self.expr_inner();
        self.no_gt = save;
        out
    }

    fn expr_inner(&mut self) -> Result<Expr, Error> {
        let mut e = self.assignment()?;
        while self.peek().is_punct(",") {
            let loc = self.bump().loc;
            let r = self.assignment()?;
            e = Expr { kind: ExprKind::Comma(Box::new(e), Box::new(r)), loc };
        }
        Ok(e)
    }

    pub fn assignment(&mut self) -> Result<Expr, Error> {
        // See `expr`: a call argument is a group of its own, so `f(a > b)`
        // inside a template argument list is still a comparison.
        let save = std::mem::take(&mut self.no_gt);
        let out = self.assignment_inner();
        self.no_gt = save;
        out
    }

    fn assignment_inner(&mut self) -> Result<Expr, Error> {
        if self.peek().is_ident("throw") {
            let loc = self.bump().loc;
            let v = if self.peek().is_punct(";") || self.peek().is_punct(")") {
                None
            } else {
                Some(Box::new(self.assignment()?))
            };
            return Ok(Expr { kind: ExprKind::Throw(v), loc });
        }
        let lhs = self.conditional()?;
        let loc = self.here();
        for op in ["=", "+=", "-=", "*=", "/=", "%=", "<<=", ">>=", "&=", "|=", "^="] {
            if self.peek().is_punct(op) {
                self.bump();
                let rhs = if self.peek().is_punct("{") {
                    let items = self.braced()?;
                    Expr { kind: ExprKind::Braced(items), loc }
                } else {
                    self.assignment()?
                };
                return Ok(Expr {
                    kind: ExprKind::Assign(op.into(), Box::new(lhs), Box::new(rhs)),
                    loc,
                });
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
        let a = self.assignment()?;
        self.want(":")?;
        let b = self.assignment()?;
        Ok(Expr {
            kind: ExprKind::Cond(Box::new(c), Box::new(a), Box::new(b)),
            loc,
        })
    }

    /// Precedence as a table, as in the C# parser, rather than one function
    /// per level.
    fn binary(&mut self, min: u8) -> Result<Expr, Error> {
        let mut lhs = self.unary()?;
        loop {
            let t = self.peek().clone();
            if t.kind != Kind::Punct {
                break;
            }
            // Inside a template argument list, `>` CLOSES THE LIST. The
            // grammar is genuinely ambiguous and every C++ compiler resolves
            // it this way; a program that means the comparison writes
            // parentheses, and the parentheses clear this flag.
            if self.no_gt > 0 && (t.text == ">" || t.text == ">>" || t.text == ">=") {
                break;
            }
            let (prec, op) = match t.text.as_str() {
                "||" => (1, "||"),
                "&&" => (2, "&&"),
                "|" => (3, "|"),
                "^" => (4, "^"),
                "&" => (5, "&"),
                "==" => (6, "=="),
                "!=" => (6, "!="),
                "<" => (7, "<"),
                "<=" => (7, "<="),
                ">" => (7, ">"),
                ">=" => (7, ">="),
                "<<" => (8, "<<"),
                ">>" => (8, ">>"),
                "+" => (9, "+"),
                "-" => (9, "-"),
                "*" => (10, "*"),
                "/" => (10, "/"),
                "%" => (10, "%"),
                ".*" => (11, ".*"),
                "->*" => (11, "->*"),
                _ => break,
            };
            if prec < min {
                break;
            }
            self.bump();
            let rhs = self.binary(prec + 1)?;
            lhs = Expr {
                kind: ExprKind::Binary(op.into(), Box::new(lhs), Box::new(rhs)),
                loc: t.loc,
            };
        }
        Ok(lhs)
    }

    /// The ceiling, and the refusal that replaces the crash.
    /// `crate::cc::parse::Parser::MAX_DEPTH` is the same number for the same
    /// reason, and `crate::STACK` is the room it is measured against.
    const MAX_DEPTH: usize = 1000;

    fn deeper(&mut self) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > Self::MAX_DEPTH {
            let loc = self.here();
            return Err(Error {
                loc,
                message: format!(
                    "this file nests deeper than {} levels, which is as far as this compiler reads",
                    Self::MAX_DEPTH
                ),
            });
        }
        Ok(())
    }

    fn unary(&mut self) -> Result<Expr, Error> {
        self.deeper()?;
        let r = self.unary_inner();
        self.depth -= 1;
        r
    }

    fn unary_inner(&mut self) -> Result<Expr, Error> {
        let loc = self.here();
        for op in ["+", "-", "!", "~", "*", "&"] {
            if self.peek().is_punct(op) {
                self.bump();
                let of = self.unary()?;
                return Ok(Expr {
                    kind: ExprKind::Unary(op.into(), Box::new(of)),
                    loc,
                });
            }
        }
        if self.peek().is_punct("++") || self.peek().is_punct("--") {
            let op = self.bump().text;
            let of = self.unary()?;
            return Ok(Expr {
                kind: ExprKind::Unary(op, Box::new(of)),
                loc,
            });
        }
        if self.peek().is_ident("sizeof") {
            self.bump();
            if self.peek().is_punct("(") && self.starts_type(1) {
                self.bump();
                let t = self.type_expr()?;
                let (_, t) = self.abstract_declarator(t)?;
                self.want(")")?;
                return Ok(Expr { kind: ExprKind::SizeofType(t), loc });
            }
            let of = self.unary()?;
            return Ok(Expr { kind: ExprKind::SizeofExpr(Box::new(of)), loc });
        }
        if self.peek().is_ident("alignof") || self.peek().is_ident("_Alignof") {
            self.bump();
            self.want("(")?;
            let t = self.type_expr()?;
            self.want(")")?;
            return Ok(Expr { kind: ExprKind::SizeofType(t), loc });
        }
        // A FUNCTIONAL CAST ON A BUILT-IN TYPE: `void(0)`, `int(x)`,
        // `unsigned(n)`. tinyxml2's `TIXML_FALLTHROUGH` is `(void(0))` when
        // no fallthrough attribute is available, which is the branch this
        // compiler takes, so the idiom is not optional here.
        if matches!(
            self.peek().text.as_str(),
            "void"
                | "bool"
                | "char"
                | "short"
                | "int"
                | "long"
                | "float"
                | "double"
                | "signed"
                | "unsigned"
                | "wchar_t"
                | "char16_t"
                | "char32_t"
        ) {
            let save = self.i;
            let parsed = self.type_expr();
            match parsed {
                Ok(t) if self.peek().is_punct("(") => {
                    self.bump();
                    let e = if self.peek().is_punct(")") {
                        // `int()` - value-initialised, which for a built-in
                        // is zero.
                        Expr { kind: ExprKind::Int(0), loc }
                    } else {
                        self.expr()?
                    };
                    self.want(")")?;
                    return self
                        .postfix_from(Expr { kind: ExprKind::Cast(t, Box::new(e)), loc });
                }
                _ => self.i = save,
            }
        }
        for (kw, reinterpret) in [
            ("static_cast", false),
            ("const_cast", true),
            ("reinterpret_cast", true),
            ("dynamic_cast", true),
        ] {
            if self.peek().is_ident(kw) {
                self.bump();
                self.want("<")?;
                let t = self.type_expr()?;
                let (_, t) = self.abstract_declarator(t)?;
                if !self.close_angle() {
                    return Err(err(loc, format!("expected `>` after {kw}'s type")));
                }
                self.want("(")?;
                let e = self.expr()?;
                self.want(")")?;
                let kind = if reinterpret {
                    ExprKind::Reinterpret(t, Box::new(e))
                } else {
                    ExprKind::Cast(t, Box::new(e))
                };
                return self.postfix_from(Expr { kind, loc });
            }
        }
        if self.peek().is_ident("new") {
            self.bump();
            if self.peek().is_punct("(") && self.starts_type(1) && self.paren_is_type() {
                // `new (T)(args)` - the parenthesised type form.
                self.bump();
                let t = self.type_expr()?;
                let (_, t) = self.abstract_declarator(t)?;
                self.want(")")?;
                let args = self.new_args()?;
                return Ok(Expr {
                    kind: ExprKind::New { ty: t, args, count: None, place: None },
                    loc,
                });
            }
            // `new (p) T(args)` - A PLACEMENT NEW, which tinyxml2 uses for
            // every node it creates: the pools hand out the memory and the
            // object is built in it.
            let mut place = None;
            if self.peek().is_punct("(") {
                self.bump();
                let mut ps = Vec::new();
                while !self.peek().is_punct(")") {
                    ps.push(self.assignment()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.want(")")?;
                if ps.len() != 1 {
                    return Err(err(
                        loc,
                        format!(
                            "a placement `new` with {} argument(s) names an `operator new` \
                             overload this compiler does not have; only `new (p) T` is \
                             implemented",
                            ps.len()
                        ),
                    ));
                }
                place = Some(Box::new(ps.remove(0)));
            }
            let t = self.type_expr()?;
            // THE POINTERS COME BEFORE THE BOUND. `new void*[10]` is an
            // array of pointers, and checking for `[` first read `void` as
            // the whole type and then found a `[` where an argument list was
            // expected. DynArray grows with exactly this.
            let mut t = t;
            loop {
                if self.eat("*") {
                    t = TypeExpr::Ptr(Box::new(t));
                    continue;
                }
                break;
            }
            // `new T[n]` and `new T(args)`.
            if self.peek().is_punct("[") {
                self.bump();
                let n = self.expr()?;
                self.want("]")?;
                return Ok(Expr {
                    kind: ExprKind::New {
                        ty: t,
                        args: Vec::new(),
                        count: Some(Box::new(n)),
                        place,
                    },
                    loc,
                });
            }
            let args = self.new_args()?;
            return Ok(Expr { kind: ExprKind::New { ty: t, args, count: None, place }, loc });
        }
        if self.peek().is_ident("delete") {
            self.bump();
            let array = if self.peek().is_punct("[") {
                self.bump();
                self.want("]")?;
                true
            } else {
                false
            };
            let of = self.unary()?;
            return Ok(Expr { kind: ExprKind::Delete { of: Box::new(of), array }, loc });
        }
        // A C-style cast, told from a parenthesised expression by whether the
        // parentheses hold a type.
        if self.peek().is_punct("(") && self.starts_type(1) && self.paren_is_type() {
            let save = self.i;
            self.bump();
            if let Ok(t) = self.type_expr() {
                if let Ok((_, t)) = self.abstract_declarator(t) {
                    if self.eat(")") {
                        // `(T){...}` is a compound literal, not a cast.
                        if !self.peek().is_punct("{") {
                            let e = self.unary()?;
                            return Ok(Expr {
                                kind: ExprKind::Cast(t, Box::new(e)),
                                loc,
                            });
                        }
                    }
                }
            }
            self.i = save;
        }
        self.postfix()
    }

    /// Whether the parentheses starting here hold a type and nothing else.
    ///
    /// `(x)` with `x` a type name is a cast; `(x)` with `x` a variable is a
    /// parenthesised expression; and `(T*)` is always a cast. The decision
    /// needs the closing parenthesis, so this scans for it.
    fn paren_is_type(&self) -> bool {
        let mut n = 1;
        let mut depth = 1;
        while depth > 0 {
            let t = self.at(n);
            if t.kind == Kind::Eof {
                return false;
            }
            if t.is_punct("(") {
                depth += 1;
            } else if t.is_punct(")") {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            n += 1;
        }
        // What follows the `)`. A cast is followed by something that starts an
        // expression; `(a) + b` is ambiguous in C++ too and the standard reads
        // it as a cast only when `a` is a type - which `starts_type` decided.
        let after = self.at(n + 1);
        !(after.is_punct(")")
            || after.is_punct(";")
            || after.is_punct(",")
            || after.is_punct("]")
            || after.kind == Kind::Eof)
    }

    fn new_args(&mut self) -> Result<Vec<Expr>, Error> {
        if self.eat("(") {
            let mut out = Vec::new();
            while !self.peek().is_punct(")") {
                out.push(self.assignment()?);
                if !self.eat(",") {
                    break;
                }
            }
            self.want(")")?;
            return Ok(out);
        }
        if self.peek().is_punct("{") {
            return self.braced();
        }
        Ok(Vec::new())
    }

    /// A type with no name, for a cast or `sizeof`.
    fn abstract_declarator(
        &mut self,
        base: TypeExpr,
    ) -> Result<(Option<String>, TypeExpr), Error> {
        let mut ty = base;
        loop {
            if self.eat("*") {
                ty = TypeExpr::Ptr(Box::new(ty));
                while self.eat("const") || self.eat("volatile") || self.eat_noise() {}
                continue;
            }
            if self.peek().is_punct("&&") {
                self.bump();
                ty = TypeExpr::RvalueRef(Box::new(ty));
                continue;
            }
            if self.eat("&") {
                ty = TypeExpr::Ref(Box::new(ty));
                continue;
            }
            break;
        }
        if self.peek().is_punct("[") {
            self.bump();
            let n = if self.peek().is_punct("]") {
                None
            } else {
                Some(Box::new(self.conditional()?))
            };
            self.want("]")?;
            ty = TypeExpr::Array(Box::new(ty), n);
        }
        Ok((None, ty))
    }

    fn postfix(&mut self) -> Result<Expr, Error> {
        let e = self.primary()?;
        self.postfix_from(e)
    }

    /// The postfix suffixes - call, index, member, `++` - applied to an
    /// expression that has already been read.
    ///
    /// A NAMED CAST IS A POSTFIX EXPRESSION, so a member may follow it
    /// directly: `const_cast<const XMLNode*>(this)->FirstChildElement(name)`
    /// is tinyxml2's idiom for writing a const and a non-const accessor once,
    /// and it appears sixteen times in that header. Returning the cast
    /// without looking for suffixes made every one of them a syntax error.
    fn postfix_from(&mut self, e: Expr) -> Result<Expr, Error> {
        let mut e = e;
        loop {
            let loc = self.here();
            if self.eat("(") {
                let mut args = Vec::new();
                while !self.peek().is_punct(")") {
                    if self.peek().is_punct("{") {
                        let items = self.braced()?;
                        args.push(Expr { kind: ExprKind::Braced(items), loc });
                    } else {
                        args.push(self.assignment()?);
                    }
                    if !self.eat(",") {
                        break;
                    }
                }
                self.want(")")?;
                e = Expr { kind: ExprKind::Call(Box::new(e), args), loc };
                continue;
            }
            if self.eat("[") {
                let idx = self.expr()?;
                self.want("]")?;
                e = Expr { kind: ExprKind::Index(Box::new(e), Box::new(idx)), loc };
                continue;
            }
            if self.peek().is_punct(".") || self.peek().is_punct("->") {
                let arrow = self.bump().text == "->";
                // `p->~C()` - an explicit destructor call.
                if self.peek().is_punct("~") {
                    self.bump();
                    let n = self.name()?;
                    e = Expr {
                        kind: ExprKind::Member {
                            of: Box::new(e),
                            arrow,
                            name: format!("~{n}"),
                            args: Vec::new(),
                            had_args: false,
                        },
                        loc,
                    };
                    continue;
                }
                self.eat("template");
                let name = if self.peek().is_ident("operator") {
                    self.operator_name()?
                } else {
                    self.name()?
                };
                let mut args = Vec::new();
                let mut had = false;
                if self.peek().is_punct("<") && self.templates.contains(&name) {
                    self.bump();
                    args = self.template_args()?;
                    had = true;
                }
                e = Expr {
                    kind: ExprKind::Member { of: Box::new(e), arrow, name, args, had_args: had },
                    loc,
                };
                continue;
            }
            if self.peek().is_punct("++") || self.peek().is_punct("--") {
                let op = self.bump().text;
                e = Expr { kind: ExprKind::PostIncDec(op, Box::new(e)), loc };
                continue;
            }
            break;
        }
        Ok(e)
    }

    /// `[captures](params) mutable -> R { body }`.
    ///
    /// A `[` CAN START AN EXPRESSION, and only this one. C++ has no other
    /// prefix `[`, which is why the introducer can be recognised from the
    /// token alone with no speculation - unlike `(`, which may open a cast,
    /// a parenthesis or a function-style conversion.
    ///
    /// The parser does no desugaring. It would have to invent a class name,
    /// and the name has to be unique per enclosing FUNCTION, which the parser
    /// does not know it is inside of; worse, `[=]` and `[&]` capture whatever
    /// the body names AND the enclosing function owns, and the parser has no
    /// symbol table to ask. Both of those are facts lowering has, so the
    /// syntax is kept and `lower::lambda` builds the closure.
    fn lambda(&mut self) -> Result<Expr, Error> {
        let loc = self.here();
        self.want("[")?;
        let mut captures: Vec<Capture> = Vec::new();
        let mut default = None;
        let mut first = true;
        while !self.eat("]") {
            if !first {
                self.want(",")?;
            }
            first = false;
            let here = self.here();
            // A DEFAULT IS ONLY THE FIRST ITEM, and `&` is a default only
            // when nothing follows it: `[&]` is a default and `[&x]` is a
            // by-reference capture of `x`.
            if self.peek().is_punct("=") && captures.is_empty() && default.is_none() {
                self.bump();
                default = Some(CaptureDefault::Copy);
                continue;
            }
            if self.peek().is_punct("&")
                && (self.at(1).is_punct("]") || self.at(1).is_punct(","))
                && captures.is_empty()
                && default.is_none()
            {
                self.bump();
                default = Some(CaptureDefault::Ref);
                continue;
            }
            if self.peek().is_punct("...") {
                return Err(err(here, "a pack expansion in a lambda capture list is not implemented"));
            }
            let by_ref = self.eat("&");
            if self.peek().is_ident("this") {
                self.bump();
                captures.push(Capture { name: "this".into(), by_ref: false, is_this: true, loc: here });
                continue;
            }
            let name = self.name()?;
            // AN INIT-CAPTURE, `[n = x]`, names a NEW variable whose type
            // comes from an initialiser. It is a different thing from a
            // capture of `n` and refusing it by name is the only honest
            // answer while it is not built.
            if self.peek().is_punct("=") {
                return Err(err(here, "an init-capture `[name = expr]` is not implemented"));
            }
            captures.push(Capture { name, by_ref, is_this: false, loc: here });
        }
        let (params, variadic) = if self.peek().is_punct("(") {
            self.param_list()?
        } else {
            (Vec::new(), false)
        };
        let mutable = self.eat("mutable");
        // `noexcept` and an attribute say nothing this compiler acts on.
        self.eat("noexcept");
        let ret = if self.eat("->") {
            let base = self.type_expr()?;
            let (_, t) = self.abstract_declarator(base)?;
            Some(t)
        } else {
            None
        };
        if !self.peek().is_punct("{") {
            return Err(err(self.here(), "a lambda needs a body"));
        }
        let body = self.block()?;
        Ok(Expr {
            kind: ExprKind::Lambda(Box::new(Lambda {
                captures,
                default,
                params,
                variadic,
                ret,
                body,
                mutable,
                loc,
            })),
            loc,
        })
    }

    fn primary(&mut self) -> Result<Expr, Error> {
        let t = self.peek().clone();
        let loc = t.loc;
        if t.is_punct("[") {
            return self.lambda();
        }
        if t.is_punct("(") {
            self.bump();
            let e = self.expr()?;
            self.want(")")?;
            return Ok(Expr { kind: ExprKind::Paren(Box::new(e)), loc });
        }
        if t.is_punct("{") {
            let items = self.braced()?;
            return Ok(Expr { kind: ExprKind::Braced(items), loc });
        }
        match t.kind {
            Kind::Number => {
                self.bump();
                let lower = t.text.to_ascii_lowercase();
                if lower.contains('.')
                    || (!lower.starts_with("0x")
                        && (lower.contains('e') && !lower.starts_with("0b")))
                {
                    let body: String = t
                        .text
                        .trim_end_matches(|c| matches!(c, 'f' | 'F' | 'l' | 'L'))
                        .to_string();
                    let v: f64 = body
                        .parse()
                        .map_err(|_| err(loc, format!("`{}` is not a number", t.text)))?;
                    let single = lower.ends_with('f');
                    return Ok(Expr { kind: ExprKind::Float(v, single), loc });
                }
                let v = crate::cc::pp::parse_int(&t.text)
                    .ok_or_else(|| err(loc, format!("`{}` is not an integer", t.text)))?;
                // THE SUFFIX NAMES THE TYPE. `0UL` is an unsigned long and
                // not an unsigned int, and the difference is 32 bits of
                // value in anything that compares or shifts.
                let unsigned = lower.contains('u');
                let longs = lower.matches('l').count();
                if longs > 0 {
                    let t = match (longs, unsigned) {
                        (1, false) => Ty::Long,
                        (1, true) => Ty::ULong,
                        (_, false) => Ty::LongLong,
                        (_, true) => Ty::ULongLong,
                    };
                    return Ok(Expr { kind: ExprKind::IntSuffixed(v, t), loc });
                }
                if unsigned {
                    if v as u64 > u32::MAX as u64 {
                        return Ok(Expr {
                            kind: ExprKind::IntSuffixed(v, Ty::ULong),
                            loc,
                        });
                    }
                    return Ok(Expr { kind: ExprKind::UInt(v as u64), loc });
                }
                // A LITERAL TOO BIG FOR AN `int` IS NOT AN `int`. C++ gives
                // it the first of `int`, `long`, `long long` that holds it,
                // and calling every literal an int truncated
                // `-123456789012345678` to 32 bits - silently, and only at
                // the point of use, so the declared `int64_t` looked right.
                if v > i32::MAX as i64 || v < i32::MIN as i64 {
                    let hex = lower.starts_with("0x") || lower.starts_with("0b");
                    let t = if hex && v as u64 <= u32::MAX as u64 {
                        // A hexadecimal constant that does not fit a signed
                        // int takes `unsigned int` before it takes `long`.
                        Ty::UInt
                    } else {
                        Ty::Long
                    };
                    return Ok(Expr { kind: ExprKind::IntSuffixed(v, t), loc });
                }
                return Ok(Expr { kind: ExprKind::Int(v), loc });
            }
            Kind::Char => {
                self.bump();
                let v = crate::cc::pp::char_value(&t.text)
                    .ok_or_else(|| err(loc, "unsupported character constant"))?;
                let c = char::from_u32(v as u32).unwrap_or('\0');
                return Ok(Expr { kind: ExprKind::Char(c), loc });
            }
            Kind::Str => {
                let mut bytes = Vec::new();
                while self.peek().kind == Kind::Str {
                    let s = self.bump();
                    bytes.extend(string_bytes(&s.text));
                }
                return Ok(Expr { kind: ExprKind::Str(bytes), loc });
            }
            Kind::Ident => {}
            _ => return Err(err(loc, format!("{t} cannot start an expression"))),
        }
        // An identifier or a keyword that is an expression.
        if self.eat("true") {
            return Ok(Expr { kind: ExprKind::Bool(true), loc });
        }
        if self.eat("false") {
            return Ok(Expr { kind: ExprKind::Bool(false), loc });
        }
        if self.eat("nullptr") {
            return Ok(Expr { kind: ExprKind::NullPtr, loc });
        }
        if self.eat("this") {
            return Ok(Expr { kind: ExprKind::This, loc });
        }
        if KEYWORDS.contains(&t.text.as_str()) {
            return Err(err(loc, format!("{t} cannot start an expression")));
        }
        // A possibly qualified, possibly template-id name.
        self.eat("::");
        let steps = self.name_path()?;
        Ok(Expr { kind: ExprKind::Name(steps), loc })
    }

    /// A name in an expression. Unlike `path`, a `<` here is only a template
    /// argument list when the name is a known template AND the speculation
    /// closes - `a < b > c` must stay two comparisons.
    fn name_path(&mut self) -> Result<Vec<PathStep>, Error> {
        let mut out = Vec::new();
        loop {
            let name = self.name()?;
            let mut args = Vec::new();
            let mut had = false;
            if self.peek().is_punct("<") && self.templates.contains(&name) {
                let save = self.i;
                self.bump();
                match self.template_args() {
                    Ok(a) => {
                        // What follows a template-id must be something that
                        // can: `(`, `::`, `{`, or the end of the expression.
                        if self.peek().is_punct("(")
                            || self.peek().is_punct("::")
                            || self.peek().is_punct("{")
                        {
                            args = a;
                            had = true;
                        } else {
                            self.i = save;
                        }
                    }
                    Err(_) => self.i = save,
                }
            }
            out.push(PathStep { name, args, had_args: had });
            if self.peek().is_punct("::") && self.at(1).kind == Kind::Ident {
                self.bump();
                continue;
            }
            break;
        }
        Ok(out)
    }
}

/// `extern "C"` applies to everything it brackets.
fn mark_extern_c(items: Vec<Item>) -> Vec<Item> {
    items
        .into_iter()
        .map(|it| match it {
            Item::Function(mut f) => {
                f.extern_c = true;
                Item::Function(f)
            }
            other => other,
        })
        .collect()
}

/// A string literal's bytes, with its escapes interpreted.
pub fn string_bytes(text: &str) -> Vec<u8> {
    // A raw string's body is literal from the `(` to the matching `)delim"`.
    if let Some(open) = text.find('(') {
        if text[..open].contains('R') {
            let close = text.rfind(')').unwrap_or(open);
            return text[open + 1..close].as_bytes().to_vec();
        }
    }
    let inner = match (text.find('"'), text.rfind('"')) {
        (Some(a), Some(b)) if b > a => &text[a + 1..b],
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    let b: Vec<char> = inner.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] != '\\' {
            let mut buf = [0u8; 4];
            out.extend_from_slice(b[i].encode_utf8(&mut buf).as_bytes());
            i += 1;
            continue;
        }
        i += 1;
        if i >= b.len() {
            break;
        }
        let c = b[i];
        i += 1;
        out.push(match c {
            'n' => b'\n',
            't' => b'\t',
            'r' => b'\r',
            '0' => 0,
            'a' => 7,
            'b' => 8,
            'f' => 12,
            'v' => 11,
            '\\' => b'\\',
            '\'' => b'\'',
            '"' => b'"',
            'x' => {
                let mut v = 0u32;
                while i < b.len() && b[i].is_ascii_hexdigit() {
                    v = v * 16 + b[i].to_digit(16).unwrap_or(0);
                    i += 1;
                }
                v as u8
            }
            other => other as u8,
        });
    }
    out
}
