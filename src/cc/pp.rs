//! The preprocessor.
//!
//! This is the stage that decides whether a C compiler can read real code.
//! Everything else in the language is written down in a grammar; this is the
//! part where headers do things.
//!
//! THE ONE RULE THAT IS EASY TO GET WRONG AND SILENTLY WRONG.
//!
//! A macro is not expanded inside its own expansion - C11 6.10.3.4. The
//! standard's wording is per TOKEN, not per expansion: when `F` expands to
//! something containing `F`, that inner `F` is painted blue forever, even if it
//! later ends up somewhere `F` would otherwise expand. So the set of macros a
//! token must not be expanded by travels ON the token (`Token::no_expand`) and
//! not on a stack of "currently expanding" names. A stack gets
//!
//!     #define F(x) x
//!     F(F)(1)
//!
//! wrong, and gets infinite recursion on anything self-referential.
//!
//! A FUNCTION-LIKE MACRO INVOCATION CROSSES LINES. `UV_ERRNO_MAP(XX)` in
//! libuv's `uv.h` spans dozens of them. So expansion cannot work on one line at
//! a time: it reads from a pushback queue first and then from the main stream,
//! skipping newlines while collecting arguments.
//!
//! INCLUDES ARE PROCESSED BY RECURSION, which is what gives each file its own
//! conditional stack for free while leaving `#define`s in the shared table -
//! exactly the asymmetry the standard describes.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use super::lex::{self, FileId, Kind, Loc, Sources, Token};

pub type Error = lex::Error;

/// WHERE THE PREPROCESSOR'S TIME GOES, counted in the preprocessor itself.
///
/// 038 measured that 81-105% of a derivation is headers every other unit in the
/// same build has already read, and named a path-to-tokens cache as the lever -
/// on the grounds that lexing is context-free. That reasoning is sound and says
/// nothing about SIZE: if lexing is a tenth of preprocessing, a perfect token
/// cache removes a tenth. So this counts the three things a cache could remove
/// (the read, the intern, the lex) separately from the one it cannot (expansion
/// and conditionals), before anything is built on top of them.
///
/// Process-global and additive, which is right for a build that compiles its
/// units one after another in one process, and is reset between measurements.
/// Nothing decides anything from these numbers - principle 3.
pub mod stats {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    pub static READ_NS: AtomicU64 = AtomicU64::new(0);
    pub static INTERN_NS: AtomicU64 = AtomicU64::new(0);
    pub static LEX_NS: AtomicU64 = AtomicU64::new(0);
    pub static FILES: AtomicU64 = AtomicU64::new(0);
    pub static BYTES: AtomicU64 = AtomicU64::new(0);
    pub static TOKENS: AtomicU64 = AtomicU64::new(0);
    pub static HITS: AtomicU64 = AtomicU64::new(0);
    pub static HIT_NS: AtomicU64 = AtomicU64::new(0);
    /// SEARCHING the include path, which is `is_file` once per directory per
    /// `#include` and has nothing to do with macro expansion. It was inside the
    /// expansion bucket until a control measured the same unit on two
    /// filesystems: 893 ms on a 9p mount against 100 ms on the local disk, with
    /// the difference sitting in a bucket labelled "conditionals and macros".
    /// A measurement that attributes a thousand stat calls to the macro
    /// expander is 017's defect again.
    pub static FIND_NS: AtomicU64 = AtomicU64::new(0);
    pub static FINDS: AtomicU64 = AtomicU64::new(0);

    #[derive(Clone, Copy, Debug, Default)]
    pub struct Snapshot {
        pub read_ns: u64,
        pub intern_ns: u64,
        pub lex_ns: u64,
        pub files: u64,
        pub bytes: u64,
        pub tokens: u64,
        pub hits: u64,
        pub hit_ns: u64,
        pub find_ns: u64,
        pub finds: u64,
    }

    pub fn reset() {
        for c in [
            &READ_NS, &INTERN_NS, &LEX_NS, &FILES, &BYTES, &TOKENS, &HITS, &HIT_NS, &FIND_NS,
            &FINDS,
        ] {
            c.store(0, Ordering::Relaxed);
        }
    }

    pub fn snapshot() -> Snapshot {
        Snapshot {
            read_ns: READ_NS.load(Ordering::Relaxed),
            intern_ns: INTERN_NS.load(Ordering::Relaxed),
            lex_ns: LEX_NS.load(Ordering::Relaxed),
            files: FILES.load(Ordering::Relaxed),
            bytes: BYTES.load(Ordering::Relaxed),
            tokens: TOKENS.load(Ordering::Relaxed),
            hits: HITS.load(Ordering::Relaxed),
            hit_ns: HIT_NS.load(Ordering::Relaxed),
            find_ns: FIND_NS.load(Ordering::Relaxed),
            finds: FINDS.load(Ordering::Relaxed),
        }
    }

    pub(super) fn add(c: &AtomicU64, d: Duration) {
        c.fetch_add(d.as_nanos() as u64, Ordering::Relaxed);
    }

    pub(super) fn bump(c: &AtomicU64, n: u64) {
        c.fetch_add(n, Ordering::Relaxed);
    }
}

fn err(loc: Loc, message: impl Into<String>) -> Error {
    Error { loc, message: message.into() }
}

#[derive(Clone, Debug)]
pub struct Macro {
    pub name: String,
    /// `None` for an object-like macro. The distinction is a space before the
    /// parenthesis in the definition and nothing else.
    pub params: Option<Vec<String>>,
    pub variadic: bool,
    pub body: Vec<Token>,
    /// Built in rather than defined in a file. `#undef` of one is allowed and
    /// `__FILE__`-style ones are expanded specially.
    pub builtin: bool,
    /// A digest of everything about this definition that can change what a file
    /// using it preprocesses to. Computed once, at definition.
    ///
    /// The shelf compares macro states a few thousand names at a time, once per
    /// cached include, and comparing two definitions by rendering them to
    /// strings would allocate on every comparison. `space_before` is in it
    /// because `#` stringisation reproduces the body's spacing, so two bodies
    /// that differ only in a space are two different macros.
    pub sig: u64,
}

impl Macro {
    pub fn new(
        name: String,
        params: Option<Vec<String>>,
        variadic: bool,
        body: Vec<Token>,
        builtin: bool,
    ) -> Macro {
        let sig = signature(&name, &params, variadic, &body, builtin);
        Macro { name, params, variadic, body, builtin, sig }
    }
}

/// FNV-1a over a definition. Not a cryptographic digest and does not need to be:
/// a collision here would mean two different definitions of the SAME macro name
/// hashing alike, and the published key - which is a sha256 over the rendered
/// definition - is what identity rests on.
fn signature(
    name: &str,
    params: &Option<Vec<String>>,
    variadic: bool,
    body: &[Token],
    builtin: bool,
) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    };
    eat(name.as_bytes());
    eat(&[0x1f]);
    match params {
        None => eat(b"object"),
        Some(ps) => {
            eat(b"function");
            for p in ps {
                eat(p.as_bytes());
                eat(&[0x1e]);
            }
        }
    }
    eat(if variadic { b"variadic" } else { b"fixed" });
    eat(if builtin { b"builtin" } else { b"defined" });
    for t in body {
        eat(if t.space_before { b" " } else { b"" });
        eat(t.text.as_bytes());
        eat(&[0x1f]);
    }
    h
}

pub struct Pp {
    /// Which language's lexical grammar the files are read in. C unless the
    /// C++ driver says otherwise, so nothing about the C compiler moves.
    pub dialect: lex::Dialect,
    pub macros: HashMap<String, Macro>,
    /// ONE ordered search list, `-I` entries first, then `-isystem`.
    ///
    /// It is one list rather than two because of `#include_next`, which means
    /// "search the path from after wherever the current file was found". That
    /// is impossible to answer with two independent lists, and clang's own
    /// resource headers use it on their first line: `vadefs.h` does
    /// `#include_next <vadefs.h>` to reach the platform's copy after providing
    /// its own. A preprocessor without it cannot read the system headers of
    /// the toolchain it is standing next to.
    dirs: Vec<PathBuf>,
    /// Where the file being preprocessed right now was found in `dirs`. `None`
    /// for the main file, or one found via the including file's own directory -
    /// gcc makes `#include_next` behave like `#include` in that case.
    cur_dir: Option<usize>,
    pragma_once: HashSet<PathBuf>,
    /// Every file actually opened, in order, so a unit's identity can name what
    /// it read. This is the list `units.rs` gets from `cc -H` today.
    pub opened: Vec<PathBuf>,
    /// The unit being compiled, as opposed to the headers it opened.
    pub primary: Option<FileId>,
    /// EVERY MACRO THIS COMPILATION ACTUALLY EXPANDED, with its definition.
    ///
    /// A macro is not a declaration and appears nowhere in the published
    /// surface, so a key built from declarations alone cannot see a change to
    /// one - and `#define UV__POLLIN 1` becoming 2 changes what every unit
    /// that expands it compiles to. These are recorded as they are expanded,
    /// which is both exact and free: the expansion had to happen anyway.
    pub used_macros: Vec<(String, String)>,
    /// The same names, for the membership test.
    ///
    /// A LIST WOULD BE SCANNED ON EVERY EXPANSION. A unit that includes glibc's
    /// headers expands tens of thousands of macros against a few hundred
    /// distinct ones, so a linear scan here is millions of string comparisons -
    /// paid by `--publish` and by nothing else, which is exactly the cost this
    /// experiment is trying to measure. The list stays, because the ORDER
    /// macros were first expanded in is worth keeping; the set is beside it.
    seen_macros: HashSet<String>,
    /// Every macro name a CONDITIONAL asked about, and whether it was defined
    /// at the time.
    ///
    /// A unit that took the `#else` branch of `#ifdef HAVE_X` depends on
    /// HAVE_X not being defined just as much as it would depend on its value.
    /// Nothing is expanded in that case, so the use list above cannot see it.
    pub tested_macros: Vec<(String, bool)>,
    seen_tests: HashSet<String>,
    depth: usize,
    /// The includes being processed right now, innermost last, each recording
    /// what it read and what it did so that it can be replayed in another unit.
    /// Empty unless this process has a shelf - see [`Shelf`].
    frames: Vec<Frame>,
}

const MAX_INCLUDE_DEPTH: usize = 200;

impl Pp {
    /// The same, reading C++.
    pub fn new_cxx() -> Pp {
        let mut pp = Pp::new();
        pp.dialect = lex::Dialect::Cxx;
        // `__cplusplus` is what every header tests to decide whether it is
        // being read by a C++ compiler, and the value is the standard's
        // version. C++17's is 201703.
        pp.define_simple("__cplusplus", "201703L");
        pp.define_simple("__GXX_EXPERIMENTAL_CXX0X__", "1");
        pp
    }

    pub fn new() -> Pp {
        let mut pp = Pp {
            dialect: lex::Dialect::C,
            macros: HashMap::new(),
            dirs: Vec::new(),
            cur_dir: None,
            pragma_once: HashSet::new(),
            opened: Vec::new(),
            primary: None,
            used_macros: Vec::new(),
            seen_macros: HashSet::new(),
            tested_macros: Vec::new(),
            seen_tests: HashSet::new(),
            depth: 0,
            frames: Vec::new(),
        };
        pp.define_builtins();
        pp
    }

    pub fn add_quote_dir(&mut self, p: impl Into<PathBuf>) {
        let p = p.into();
        if !self.dirs.contains(&p) {
            self.dirs.push(p);
        }
    }

    pub fn add_system_dir(&mut self, p: impl Into<PathBuf>) {
        let p = p.into();
        if !self.dirs.contains(&p) {
            self.dirs.push(p);
        }
    }

    /// `-D name` or `-D name=value`, the command line's own definitions.
    pub fn define_from_arg(&mut self, arg: &str, src: &mut Sources) -> Result<(), Error> {
        let (name, value) = match arg.split_once('=') {
            Some((n, v)) => (n, v),
            None => (arg, "1"),
        };
        let file = src.add(format!("<command line: -D{name}>"), value.to_string());
        let body = strip_ends(lex::tokenise(file, value)?);
        self.define(
            name.to_string(),
            Macro::new(name.to_string(), None, false, body, false),
        );
        Ok(())
    }

    pub fn undefine(&mut self, name: &str) {
        self.undef_name(name);
    }

    /// EVERY definition goes through here and every removal through
    /// `undef_name`, so that an open frame can record the macro table's delta.
    /// A `#define` that bypassed this would be invisible to a replay, and the
    /// replay would then serve a file preprocessed against a table that never
    /// existed.
    fn define(&mut self, name: String, m: Macro) {
        if !self.frames.is_empty() {
            let f = self.frames.last_mut().unwrap();
            f.local.insert(name.clone());
            f.facts.mutations.push((name.clone(), Some(m.clone())));
        }
        self.macros.insert(name, m);
    }

    fn undef_name(&mut self, name: &str) {
        if !self.frames.is_empty() {
            let f = self.frames.last_mut().unwrap();
            f.local.insert(name.to_string());
            f.facts.mutations.push((name.to_string(), None));
        }
        self.macros.remove(name);
    }

    /// Note that the macro table was READ under this name, which is what makes
    /// a cached include replayable at all.
    ///
    /// The state a file preprocesses against is every macro it consulted, and
    /// "consulted" includes **a name that turned out not to be a macro**: an
    /// identifier that expands to itself today expands to something else in a
    /// unit where it is defined. So the dependency is the name and its
    /// signature-or-absence, recorded on first consultation, and skipped for
    /// anything this include defined itself - a file that defines `X` and then
    /// uses it does not depend on `X`'s value at entry.
    fn consult(&mut self, name: &str) {
        if self.frames.is_empty() {
            return;
        }
        let sig = self.macros.get(name).map(|m| m.sig);
        let f = self.frames.last_mut().unwrap();
        if f.local.contains(name) {
            return;
        }
        if f.seen_dep.insert(name.to_string()) {
            f.facts.deps.push((name.to_string(), sig));
        }
    }

    /// One object-like macro with a value, for the few a dialect adds.
    pub fn define_simple(&mut self, name: &str, value: &str) {
        let body = match lex::tokenise(FileId(0), value) {
            Ok(t) => strip_ends(t),
            Err(_) => vec![number_token(value)],
        };
        self.macros.insert(
            name.to_string(),
            Macro::new(name.to_string(), None, false, body, true),
        );
    }

    fn define_builtins(&mut self) {
        // Values, not behaviour. `__FILE__` and `__LINE__` are handled where
        // they are expanded, because their value depends on the token's own
        // location rather than on the definition.
        for (name, value) in [
            ("__STDC__", "1"),
            ("__STDC_VERSION__", "201112L"),
            ("__STDC_HOSTED__", "1"),
            ("__librarian__", "1"),
            ("__x86_64__", "1"),
            ("__LP64__", "1"),
            ("__CHAR_BIT__", "8"),
            ("__SIZEOF_INT__", "4"),
            ("__SIZEOF_LONG__", "8"),
            ("__SIZEOF_POINTER__", "8"),
            // gcc's own `stdatomic.h` builds `memory_order` out of these, so a
            // unit that includes it - libuv's do - needs them from the
            // compiler. The numbering is gcc's, because the header is gcc's.
            ("__ATOMIC_RELAXED", "0"),
            ("__ATOMIC_CONSUME", "1"),
            ("__ATOMIC_ACQUIRE", "2"),
            ("__ATOMIC_RELEASE", "3"),
            ("__ATOMIC_ACQ_REL", "4"),
            ("__ATOMIC_SEQ_CST", "5"),
            // THE TARGET ABI, which is the compiler's to state and not the
            // library's. glibc and gcc's own headers build `size_t`,
            // `ptrdiff_t`, `intmax_t`, `char16_t` and the whole of
            // <stdint.h> out of these. Without them the identifiers survive
            // into the parser as unknown names and the typedef fails - which
            // is how 42 of libuv's 62 units stopped at line 55 of
            // stdatomic.h on `__CHAR16_TYPE__`.
            //
            // The values are x86-64 System V's, written down rather than
            // taken from the host, for the reason ast.rs gives about sizes: a
            // fact that depends on the machine running the compiler is the
            // kind of ambient state identity.rs exists to refuse.
            ("__SIZE_TYPE__", "long unsigned int"),
            ("__PTRDIFF_TYPE__", "long int"),
            ("__WCHAR_TYPE__", "int"),
            ("__WINT_TYPE__", "unsigned int"),
            ("__INTMAX_TYPE__", "long int"),
            ("__UINTMAX_TYPE__", "long unsigned int"),
            ("__CHAR16_TYPE__", "short unsigned int"),
            ("__CHAR32_TYPE__", "unsigned int"),
            ("__INT8_TYPE__", "signed char"),
            ("__INT16_TYPE__", "short int"),
            ("__INT32_TYPE__", "int"),
            ("__INT64_TYPE__", "long int"),
            ("__UINT8_TYPE__", "unsigned char"),
            ("__UINT16_TYPE__", "short unsigned int"),
            ("__UINT32_TYPE__", "unsigned int"),
            ("__UINT64_TYPE__", "long unsigned int"),
            ("__INT_LEAST8_TYPE__", "signed char"),
            ("__INT_LEAST16_TYPE__", "short int"),
            ("__INT_LEAST32_TYPE__", "int"),
            ("__INT_LEAST64_TYPE__", "long int"),
            ("__UINT_LEAST8_TYPE__", "unsigned char"),
            ("__UINT_LEAST16_TYPE__", "short unsigned int"),
            ("__UINT_LEAST32_TYPE__", "unsigned int"),
            ("__UINT_LEAST64_TYPE__", "long unsigned int"),
            ("__INT_FAST8_TYPE__", "signed char"),
            ("__INT_FAST16_TYPE__", "long int"),
            ("__INT_FAST32_TYPE__", "long int"),
            ("__INT_FAST64_TYPE__", "long int"),
            ("__UINT_FAST8_TYPE__", "unsigned char"),
            ("__UINT_FAST16_TYPE__", "long unsigned int"),
            ("__UINT_FAST32_TYPE__", "long unsigned int"),
            ("__UINT_FAST64_TYPE__", "long unsigned int"),
            ("__INTPTR_TYPE__", "long int"),
            ("__UINTPTR_TYPE__", "long unsigned int"),
            ("__SIG_ATOMIC_TYPE__", "int"),
            ("__SCHAR_MAX__", "127"),
            ("__SHRT_MAX__", "32767"),
            ("__INT_MAX__", "2147483647"),
            ("__LONG_MAX__", "9223372036854775807L"),
            ("__LONG_LONG_MAX__", "9223372036854775807LL"),
            ("__WCHAR_MAX__", "2147483647"),
            ("__WCHAR_MIN__", "(-2147483647 - 1)"),
            ("__WINT_MAX__", "4294967295U"),
            ("__WINT_MIN__", "0U"),
            ("__SIZE_MAX__", "18446744073709551615UL"),
            ("__PTRDIFF_MAX__", "9223372036854775807L"),
            ("__INTMAX_MAX__", "9223372036854775807L"),
            ("__UINTMAX_MAX__", "18446744073709551615UL"),
            ("__INTPTR_MAX__", "9223372036854775807L"),
            ("__UINTPTR_MAX__", "18446744073709551615UL"),
            ("__SIG_ATOMIC_MAX__", "2147483647"),
            ("__SIG_ATOMIC_MIN__", "(-2147483647 - 1)"),
            ("__INT8_MAX__", "127"),
            ("__INT16_MAX__", "32767"),
            ("__INT32_MAX__", "2147483647"),
            ("__INT64_MAX__", "9223372036854775807L"),
            ("__UINT8_MAX__", "255"),
            ("__UINT16_MAX__", "65535"),
            ("__UINT32_MAX__", "4294967295U"),
            ("__UINT64_MAX__", "18446744073709551615UL"),
            ("__SIZEOF_SHORT__", "2"),
            ("__SIZEOF_LONG_LONG__", "8"),
            ("__SIZEOF_FLOAT__", "4"),
            ("__SIZEOF_DOUBLE__", "8"),
            ("__SIZEOF_LONG_DOUBLE__", "8"),
            ("__SIZEOF_SIZE_T__", "8"),
            ("__SIZEOF_PTRDIFF_T__", "8"),
            ("__SIZEOF_WCHAR_T__", "4"),
            ("__SIZEOF_WINT_T__", "4"),
            ("__BYTE_ORDER__", "1234"),
            ("__ORDER_LITTLE_ENDIAN__", "1234"),
            ("__ORDER_BIG_ENDIAN__", "4321"),
            ("__ORDER_PDP_ENDIAN__", "3412"),
            ("__linux__", "1"),
            ("__unix__", "1"),
            ("__ELF__", "1"),
            // `__GNUC__`, AND DELIBERATELY NOT `__GNUC_MINOR__`.
            //
            // An earlier version of this file said that claiming to be gcc
            // would be a lie, and left both undefined. The cost of that was
            // not a missing feature, it was a WRONG LAYOUT: glibc's
            // `sys/cdefs.h` does
            //
            //   #if !(defined __GNUC__ || defined __clang__)
            //   # define __attribute__(xyz)  /* Ignore */
            //
            // on the stated grounds that "all of the ways we use this do fine
            // if they are omitted". They do not. `bits/epoll.h` packs
            // `struct epoll_event` with it, so omitted, the struct became 16
            // bytes with `data` at offset 8 while the kernel writes 12 with
            // `data` at 4 - and libuv read every epoll event shifted by four
            // bytes, which showed up as its own assertion failing on an `fd`
            // taken from the next event along.
            //
            // So the guard is not asking "are you gcc", it is asking "do you
            // understand `__attribute__` syntax", and since `parse` now does,
            // the honest answer is yes. `__GNUC_MINOR__` stays undefined
            // because glibc's own `__GNUC_PREREQ(maj, min)` is defined as 0
            // unless BOTH exist: the attributes survive and not one
            // version-gated gcc path opens. That is the smallest answer that
            // is true, and every unit still has to compile with it - which is
            // what the sweep measures.
            ("__GNUC__", "4"),
            // AND THE ONE `__GNUC__` MAKES NECESSARY. glibc builds the symbol
            // name for a redirection out of it -
            //
            //   #define __ASMNAME(cname) __ASMNAME2 (__USER_LABEL_PREFIX__, cname)
            //   #define __ASMNAME2(prefix, cname) __STRING (prefix) cname
            //
            // - so an undefined `__USER_LABEL_PREFIX__` is stringified as its
            // own spelling and the object asked the linker for
            // `__USER_LABEL_PREFIX__fstat64`. It is the prefix the target puts
            // in front of every C symbol, and on ELF there is none, so the
            // right value is nothing at all.
            ("__USER_LABEL_PREFIX__", ""),
        ] {
            // LEXED, not wrapped in a single token.
            //
            // A first version used `number_token(value)` for every builtin,
            // which is right for `1` and silently wrong for `long int`: the
            // body became ONE token of kind Number whose text was "long int",
            // so `typedef __PTRDIFF_TYPE__ ptrdiff_t;` reached the parser as a
            // number followed by a name and failed with "a declaration at file
            // scope needs a name" - pointing at stddef.h, four stages away
            // from the cause.
            let body = match lex::tokenise(FileId(0), value) {
                Ok(t) => strip_ends(t),
                Err(_) => vec![number_token(value)],
            };
            self.macros.insert(
                name.to_string(),
                Macro::new(name.to_string(), None, false, body, true),
            );
        }
        for name in ["__FILE__", "__LINE__"] {
            self.macros.insert(
                name.to_string(),
                Macro::new(name.to_string(), None, false, Vec::new(), true),
            );
        }
    }

    /// Preprocess one file and return its tokens, expanded, with no newlines
    /// and no directives left.
    pub fn run(&mut self, path: &Path, src: &mut Sources) -> Result<Vec<Token>, Error> {
        self.run_found(path, None, src)
    }

    /// `found_in` is the index in `dirs` this file was found under, which is
    /// what `#include_next` from inside it needs.
    fn run_found(
        &mut self,
        path: &Path,
        found_in: Option<usize>,
        src: &mut Sources,
    ) -> Result<Vec<Token>, Error> {
        let t_read = std::time::Instant::now();
        let text = std::fs::read_to_string(path)
            .map_err(|e| err(Loc::new(FileId(0), 0, 0), format!("{}: {e}", path.display())))?;
        stats::add(&stats::READ_NS, t_read.elapsed());
        let t_intern = std::time::Instant::now();
        let file = src.add(path.display().to_string(), text.clone());
        stats::add(&stats::INTERN_NS, t_intern.elapsed());
        if self.primary.is_none() {
            // The first file opened is the unit itself; everything after it is
            // a header. That distinction is what splits the published surface
            // into what this unit DECLARES and what it DEPENDS ON.
            self.primary = Some(file);
        }
        self.opened.push(path.to_path_buf());
        let t_lex = std::time::Instant::now();
        let toks = lex::tokenise_as(file, &text, self.dialect)?;
        stats::add(&stats::LEX_NS, t_lex.elapsed());
        stats::bump(&stats::FILES, 1);
        stats::bump(&stats::BYTES, text.len() as u64);
        stats::bump(&stats::TOKENS, toks.len() as u64);
        let saved = self.cur_dir;
        self.cur_dir = found_in;
        let r = self.run_tokens(toks, path, src);
        self.cur_dir = saved;
        r
    }

    /// Preprocess an in-memory source, for tests and for `-D` bodies.
    pub fn run_text(
        &mut self,
        name: &str,
        text: &str,
        src: &mut Sources,
    ) -> Result<Vec<Token>, Error> {
        let file = src.add(name.to_string(), text.to_string());
        let toks = lex::tokenise_as(file, text, self.dialect)?;
        self.run_tokens(toks, Path::new(name), src)
    }

    fn run_tokens(
        &mut self,
        toks: Vec<Token>,
        path: &Path,
        src: &mut Sources,
    ) -> Result<Vec<Token>, Error> {
        let mut st = Stream { toks, i: 0, back: VecDeque::new() };
        let mut out = Vec::new();
        let mut conds: Vec<Cond> = Vec::new();
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();

        loop {
            // Skipping: inside a false conditional only directives are read,
            // and only the ones that can change the state. Everything else -
            // including nonsense and unbalanced quotes - is skipped, which is
            // what `#if 0` is for.
            if conds.iter().any(|c| !c.taking) {
                match st.next_raw() {
                    None => break,
                    Some(t) if t.kind == Kind::Eof => break,
                    Some(t) if t.is_punct("#") && t.at_bol => {
                        let line = st.rest_of_line();
                        // ONLY the conditional directives. A first version
                        // passed every directive here and crashed on the first
                        // `#define` inside an `#if 0` - which is most headers.
                        // A `#define`, `#include` or `#error` in a skipped
                        // branch must do nothing at all, not be interpreted.
                        if matches!(
                            line.first().map(|t| t.text.as_str()),
                            Some("if" | "ifdef" | "ifndef" | "elif" | "else" | "endif")
                        ) {
                            self.conditional(&t, &line, &mut conds, &dir, src, true)?;
                        }
                    }
                    Some(_) => {}
                }
                continue;
            }

            let t = match st.next_raw() {
                None => break,
                Some(t) => t,
            };
            if t.kind == Kind::Eof {
                break;
            }
            if t.kind == Kind::Newline {
                continue;
            }
            if t.is_punct("#") && t.at_bol {
                let line = st.rest_of_line();
                self.directive(&t, &line, &mut conds, &dir, &mut out, src)?;
                continue;
            }
            // The lexer could not refuse an unterminated literal, because the
            // whole file is tokenised before `#if 0` gets a say. Here the token
            // is live, so it is refused - otherwise `char *s = "oops;` would
            // quietly become a string literal and compile.
            if lex::unterminated(&t) {
                return Err(err(
                    t.loc,
                    format!(
                        "unterminated {}",
                        if t.kind == Kind::Str { "string literal" } else { "character constant" }
                    ),
                ));
            }
            st.push_front(t);
            self.expand_one(&mut st, &mut out, src)?;
        }

        if let Some(c) = conds.last() {
            return Err(err(c.loc, "unterminated #if"));
        }
        Ok(out)
    }

    // ------------------------------------------------------------ directives

    fn directive(
        &mut self,
        hash: &Token,
        line: &[Token],
        conds: &mut Vec<Cond>,
        dir: &Path,
        out: &mut Vec<Token>,
        src: &mut Sources,
    ) -> Result<(), Error> {
        let Some(name) = line.first() else {
            return Ok(()); // `#` alone is a null directive
        };
        match name.text.as_str() {
            "define" => self.do_define(line),
            "undef" => {
                let Some(n) = line.get(1) else {
                    return Err(err(name.loc, "#undef needs a name"));
                };
                let n = n.text.clone();
                self.undef_name(&n);
                Ok(())
            }
            "include" => self.do_include(name, &line[1..], dir, out, src, false),
            "include_next" => self.do_include(name, &line[1..], dir, out, src, true),
            "if" | "ifdef" | "ifndef" | "elif" | "else" | "endif" => {
                self.conditional(hash, line, conds, dir, src, false)
            }
            "error" => Err(err(name.loc, format!("#error {}", join(&line[1..])))),
            "warning" => {
                eprintln!("warning: #warning {}", join(&line[1..]));
                Ok(())
            }
            "pragma" => {
                if line.get(1).map(|t| t.text.as_str()) == Some("once") {
                    if let Some(p) = self.opened.last().cloned() {
                        let c = canon(&p);
                        if let Some(f) = self.frames.last_mut() {
                            f.facts.once_added.push(c.clone());
                        }
                        self.pragma_once.insert(c);
                    }
                }
                Ok(())
            }
            "line" => Ok(()), // accepted and ignored: it moves diagnostics only
            other => Err(err(name.loc, format!("unknown directive #{other}"))),
        }
    }

    fn do_define(&mut self, line: &[Token]) -> Result<(), Error> {
        let Some(name) = line.get(1) else {
            return Err(err(line[0].loc, "#define needs a name"));
        };
        if name.kind != Kind::Ident {
            return Err(err(name.loc, "a macro name must be an identifier"));
        }
        let rest = &line[2..];

        // THE SPACE IS THE WHOLE DISTINCTION. `F(x)` is function-like; `F (x)`
        // is an object-like macro whose body begins with a parenthesis.
        let function_like =
            matches!(rest.first(), Some(t) if t.is_punct("(") && !t.space_before);

        if !function_like {
            self.define(
                name.text.clone(),
                Macro::new(name.text.clone(), None, false, trim_space(rest.to_vec()), false),
            );
            return Ok(());
        }

        let mut params = Vec::new();
        let mut variadic = false;
        let mut i = 1; // past the '('
        loop {
            let Some(t) = rest.get(i) else {
                return Err(err(name.loc, "unterminated macro parameter list"));
            };
            if t.is_punct(")") {
                i += 1;
                break;
            }
            if t.is_punct("...") {
                variadic = true;
                params.push("__VA_ARGS__".to_string());
                i += 1;
                continue;
            }
            if t.kind == Kind::Ident {
                // `#define F(a...)` - the GNU named-variadic form, which real
                // headers use. The name takes the place of __VA_ARGS__.
                if rest.get(i + 1).map(|n| n.is_punct("...")) == Some(true) {
                    variadic = true;
                    params.push(t.text.clone());
                    i += 2;
                    continue;
                }
                params.push(t.text.clone());
                i += 1;
                if rest.get(i).map(|n| n.is_punct(",")) == Some(true) {
                    i += 1;
                }
                continue;
            }
            if t.is_punct(",") {
                i += 1;
                continue;
            }
            return Err(err(t.loc, format!("unexpected {t} in a macro parameter list")));
        }

        self.define(
            name.text.clone(),
            Macro::new(
                name.text.clone(),
                Some(params),
                variadic,
                trim_space(rest[i..].to_vec()),
                false,
            ),
        );
        Ok(())
    }

    fn do_include(
        &mut self,
        name: &Token,
        rest: &[Token],
        dir: &Path,
        out: &mut Vec<Token>,
        src: &mut Sources,
        next: bool,
    ) -> Result<(), Error> {
        if self.depth >= MAX_INCLUDE_DEPTH {
            return Err(err(name.loc, "#include nested too deeply"));
        }
        // The header name may itself come from a macro: `#include FOO`. So the
        // line is expanded first unless it already looks like a header name.
        let (want, angled) = match self.header_name(rest, src)? {
            Some(x) => x,
            None => {
                let expanded = self.expand_tokens(rest.to_vec(), src)?;
                match self.header_name(&expanded, src)? {
                    Some(x) => x,
                    None => {
                        return Err(err(name.loc, "#include needs \"a header\" or <a header>"))
                    }
                }
            }
        };

        // `#include_next` starts after the directory the CURRENT file came
        // from; a plain `#include` starts at the beginning.
        let from = if next { self.cur_dir.map(|i| i + 1).unwrap_or(0) } else { 0 };
        let Some((found, found_in)) = self.find_header(&want, angled || next, dir, from) else {
            return Err(err(
                name.loc,
                format!("{want}: no such file on the include path"),
            ));
        };
        let found_canon = canon(&found);
        if self.pragma_once.contains(&found_canon) {
            // A SKIP IS A DEPENDENCY. The file we are inside is only replayable
            // somewhere this header has already been seen: in a unit where it
            // had not, the replay would be missing its tokens entirely. Not a
            // dependency when this subtree is what put it there, which is the
            // ordinary case of one header including another twice.
            if let Some(f) = self.frames.last_mut() {
                if !f.facts.once_added.contains(&found_canon) {
                    f.facts.once_required.push(found_canon);
                }
            }
            return Ok(());
        }
        // THE SHELF: has this file, found in this directory, already been
        // preprocessed against a macro state that matches the one we are in?
        if sharing() && self.replay(&found_canon, found_in, out, src) {
            return Ok(());
        }
        self.depth += 1;
        let framed = sharing();
        if framed {
            self.frames.push(Frame::new(found_canon, found_in, self.opened.len()));
        }
        let toks = self.run_found(&found, found_in, src);
        // Popped before the `?`, so a file that failed leaves no frame behind
        // and is not recorded. A failed include is not a result to cache.
        let frame = if framed { self.frames.pop() } else { None };
        self.depth -= 1;
        let toks = toks?;
        if let Some(f) = frame {
            self.keep(f, &toks, src);
        }
        out.extend(toks);
        Ok(())
    }

    /// `"stdio.h"` or `<stdio.h>` from a token line. `None` if it is neither,
    /// which means the line has to be macro-expanded first.
    fn header_name(&self, line: &[Token], src: &Sources) -> Result<Option<(String, bool)>, Error> {
        let line: Vec<&Token> = line.iter().filter(|t| t.kind != Kind::Newline).collect();
        let Some(first) = line.first() else {
            return Ok(None);
        };
        if first.kind == Kind::Str && first.text.starts_with('"') {
            return Ok(Some((first.text.trim_matches('"').to_string(), false)));
        }
        if first.is_punct("<") {
            // `<sys/types.h>` lexes as many tokens, and reassembling them from
            // their text would lose the spacing that `< a / b >` needs. The
            // source line between the angle brackets is the header name - C11
            // 6.4.7 says the sequence of characters, not of tokens.
            let last = line.iter().rposition(|t| t.is_punct(">"));
            let Some(last) = last else {
                return Err(err(first.loc, "unterminated <header> name"));
            };
            // WHERE THE BRACKETS ARE IS THE TOKENS' ANSWER, NOT THE LINE'S.
            // Reading the raw line and taking its last `>` read the comment
            // too, and libstdc++'s `<string>` carries
            //
            //   #include <bits/localefwd.h>    // For operators >>, and getline.
            //
            // so the header name came out as `bits/localefwd.h>    // For
            // operators >` and `<string>` could not be opened at all - every
            // standard header that reaches it, `<stdexcept>` included.
            // Comments are gone from the token stream, so the closing
            // bracket's own column is the one place that cannot be fooled.
            let text = src.line_text(first.loc);
            let a = first.loc.col.saturating_sub(1) as usize;
            let b = line[last].loc.col.saturating_sub(1) as usize;
            if b > a && b <= text.len() && text[a..].starts_with('<') {
                return Ok(Some((text[a + 1..b].to_string(), true)));
            }
            // Fall back to joining tokens, which is right for a single-token
            // name and wrong only for one with spaces in it.
            let joined: String = line[1..last].iter().map(|t| t.text.as_str()).collect();
            return Ok(Some((joined, true)));
        }
        Ok(None)
    }

    /// Returns the file and the index in `dirs` it was found under, which is
    /// `None` when it was found relative to the including file or absolutely.
    ///
    /// Timed separately from everything else: this is one `is_file` per
    /// directory per `#include`, and on a filesystem where a stat is expensive
    /// it is most of what a preprocessor does.
    fn find_header(
        &self,
        want: &str,
        angled: bool,
        dir: &Path,
        from: usize,
    ) -> Option<(PathBuf, Option<usize>)> {
        let t = std::time::Instant::now();
        let r = self.find_header_inner(want, angled, dir, from);
        stats::add(&stats::FIND_NS, t.elapsed());
        stats::bump(&stats::FINDS, 1);
        r
    }

    fn find_header_inner(
        &self,
        want: &str,
        angled: bool,
        dir: &Path,
        from: usize,
    ) -> Option<(PathBuf, Option<usize>)> {
        let w = Path::new(want);
        if w.is_absolute() && w.is_file() {
            return Some((w.to_path_buf(), None));
        }
        if !angled && from == 0 {
            // The directory of the including file first - C11 6.4.7. Skipped
            // for `#include_next`, which is explicitly asking not to find the
            // file it is standing in.
            let p = dir.join(w);
            if p.is_file() {
                return Some((p, None));
            }
        }
        for (i, d) in self.dirs.iter().enumerate().skip(from) {
            let p = d.join(w);
            if p.is_file() {
                return Some((p, Some(i)));
            }
        }
        None
    }

    fn conditional(
        &mut self,
        _hash: &Token,
        line: &[Token],
        conds: &mut Vec<Cond>,
        dir: &Path,
        src: &mut Sources,
        skipping: bool,
    ) -> Result<(), Error> {
        let name = &line[0];
        match name.text.as_str() {
            "if" | "ifdef" | "ifndef" => {
                // Inside a skipped region the nesting still has to be tracked,
                // or the matching #endif closes the wrong #if. The condition
                // itself is NOT evaluated there: `#if 0` is how a header hides
                // code that does not even parse.
                let taking = if skipping {
                    false
                } else {
                    match name.text.as_str() {
                        "ifdef" | "ifndef" => {
                            let yes = self.defined(line.get(1), name)?;
                            if let Some(t) = line.get(1) {
                                let n = t.text.clone();
                                self.note_test(&n, yes);
                            }
                            if name.text == "ifdef" {
                                yes
                            } else {
                                !yes
                            }
                        }
                        _ => self.eval_cond(&line[1..], dir, src)? != 0,
                    }
                };
                conds.push(Cond { loc: name.loc, taking, taken: taking, seen_else: false });
                Ok(())
            }
            "elif" => {
                if conds.is_empty() {
                    return Err(err(name.loc, "#elif without #if"));
                }
                // An #elif inside an outer FALSE branch must stay false, and
                // its condition must not be evaluated. Read the outer state
                // before taking a mutable borrow of the innermost.
                let outer_false = conds[..conds.len() - 1].iter().any(|c| !c.taking);
                let c = conds.last_mut().unwrap();
                if c.seen_else {
                    return Err(err(name.loc, "#elif after #else"));
                }
                if outer_false || c.taken {
                    c.taking = false;
                    return Ok(());
                }
                let taking = self.eval_cond(&line[1..], dir, src)? != 0;
                let c = conds.last_mut().unwrap();
                c.taking = taking;
                c.taken = taking;
                Ok(())
            }
            "else" => {
                let outer_false = conds.len() > 1
                    && conds[..conds.len() - 1].iter().any(|c| !c.taking);
                let Some(c) = conds.last_mut() else {
                    return Err(err(name.loc, "#else without #if"));
                };
                if c.seen_else {
                    return Err(err(name.loc, "#else after #else"));
                }
                c.seen_else = true;
                c.taking = !c.taken && !outer_false;
                Ok(())
            }
            "endif" => {
                if conds.pop().is_none() {
                    return Err(err(name.loc, "#endif without #if"));
                }
                Ok(())
            }
            // Not unreachable, as a first version asserted: the skipping path
            // used to route every directive here. A compiler must not panic on
            // its input, whatever its author believes about the call sites.
            other => Err(err(name.loc, format!("#{other} is not a conditional directive"))),
        }
    }

    /// Note that a conditional asked about a macro, and what the answer was.
    ///
    /// Recorded into the open frame as well, deduplicated separately, for the
    /// reason `expand_one` gives: a frame that recorded only what was globally
    /// new would replay into another unit with part of its key missing.
    fn note_test(&mut self, name: &str, yes: bool) {
        if let Some(f) = self.frames.last_mut() {
            if f.tested_seen.insert(name.to_string()) {
                f.facts.tested.push((name.to_string(), yes));
            }
        }
        if !self.seen_tests.insert(name.to_string()) {
            return;
        }
        self.tested_macros.push((name.to_string(), yes));
    }

    fn defined(&mut self, t: Option<&Token>, at: &Token) -> Result<bool, Error> {
        let Some(t) = t else {
            return Err(err(at.loc, format!("#{} needs a name", at.text)));
        };
        let name = t.text.clone();
        self.consult(&name);
        Ok(self.macros.contains_key(&name))
    }

    /// Evaluate an `#if` condition. `defined X` is resolved before expansion,
    /// every remaining identifier becomes 0, and the result is a signed 64-bit
    /// integer - C11 6.10.1.
    fn eval_cond(
        &mut self,
        line: &[Token],
        dir: &Path,
        src: &mut Sources,
    ) -> Result<i64, Error> {
        let at = line.first().map(|t| t.loc).unwrap_or(Loc::new(FileId(0), 0, 0));
        // `defined` first, because expanding it would lose the name.
        let mut pre: Vec<Token> = Vec::new();
        let mut i = 0;
        while i < line.len() {
            let t = &line[i];
            if t.is_ident("defined") {
                let (name, next) = if line.get(i + 1).map(|t| t.is_punct("(")) == Some(true) {
                    let n = line.get(i + 2).ok_or_else(|| err(t.loc, "defined( needs a name"))?;
                    if line.get(i + 3).map(|t| t.is_punct(")")) != Some(true) {
                        return Err(err(t.loc, "defined( needs a closing parenthesis"));
                    }
                    (n, i + 4)
                } else {
                    let n = line.get(i + 1).ok_or_else(|| err(t.loc, "defined needs a name"))?;
                    (n, i + 2)
                };
                let probe = name.text.clone();
                self.consult(&probe);
                let yes = self.macros.contains_key(&probe);
                // `#if defined(FOO)` is the form glibc actually uses - far
                // more than `#ifdef` - so recording only `#ifdef` would leave
                // most of this dimension out. A unit that took the other
                // branch depends on FOO's absence exactly as much as on its
                // value.
                let n = name.text.clone();
                self.note_test(&n, yes);
                pre.push(number_token(if yes { "1" } else { "0" }));
                i = next;
                continue;
            }
            if t.kind == Kind::Ident {
                let probe = t.text.clone();
                self.consult(&probe);
            }
            pre.push(t.clone());
            i += 1;
        }

        let mut expanded = self.expand_tokens(pre, src)?;
        expanded.retain(|t| t.kind != Kind::Newline && t.kind != Kind::Eof);
        // AND AGAIN, ON WHAT EXPANSION PRODUCED.
        //
        // The pass above catches `__has_include` as it is WRITTEN. libstdc++
        // hides it behind a macro:
        //
        //     #define _GLIBCXX_USE_TBB_PAR_BACKEND __has_include(<tbb/tbb.h>)
        //     #if _GLIBCXX_USE_TBB_PAR_BACKEND
        //
        // so the predicate only appears after the macro is expanded, and its
        // argument list was left behind to fail parsing - "unexpected `(` in
        // #if", 873 lines into `bits/c++config.h`, which is the first thing
        // `#include <cstdio>` reaches.
        //
        // `defined` is NOT re-run here, and that is deliberate: expanding it
        // loses the name it was asking about, so it can only be resolved
        // before expansion.
        expanded = self.has_predicates(&expanded, dir, src)?;
        expanded.retain(|t| t.kind != Kind::Newline && t.kind != Kind::Eof);
        if expanded.is_empty() {
            return Err(err(at, "#if with no condition"));
        }
        let mut ev = CondEval { toks: &expanded, i: 0, live: true };
        let v = ev.ternary()?;
        if ev.i != ev.toks.len() {
            return Err(err(expanded[ev.i].loc, format!("unexpected {} in #if", expanded[ev.i])));
        }
        Ok(v)
    }

    /// Answer the `__has_*` predicates in a token list.
    ///
    /// Run BEFORE and AFTER expansion: `bits/c++config.h` line 873 is
    /// `#if _GLIBCXX_HAS_BUILTIN(...)`, a macro whose body is
    /// `__has_builtin`, so the predicate only exists once the macro has
    /// been expanded - and before that pass there was nothing to answer.
    ///
    // THE `__has_*` FAMILY.
    //
    // clang's own resource headers open with
    //
    //     #if defined(__MVS__) && __has_include_next(<stddef.h>)
    //
    // and use `__has_builtin`, `__has_attribute`, `__has_feature` and
    // `__has_extension` throughout. An unknown identifier evaluates to
    // 0, which is right, but its ARGUMENT LIST is left behind and then
    // fails to parse - so the whole family has to be consumed here
    // whether or not it is understood.
    //
    // `__has_include` is answered for real, because a header that asks
    // whether a header exists and is told "no" when it does will take a
    // different branch and produce a different program.
    //
    // The rest answer 0: this compiler does not have those builtins,
    // attributes or extensions, and claiming otherwise would make a
    // header compile code against a feature that is not there.
    // The rule is general rather than a list of names, because a list
    // is whack-a-mole: `__has_include_next` was followed by
    // `__has_feature`, then by `__building_module`, each one a separate
    // failure three headers deeper than the last.
    //
    // An identifier in an `#if` that is NOT a known macro and IS
    // followed by `(` can only be a compiler predicate. The standard
    // already says the identifier is 0; the argument list is what is
    // left behind to fail parsing. Checking the macro table first is
    // what keeps a real function-like macro call from being swallowed.
    fn has_predicates(
        &mut self,
        toks: &[Token],
        dir: &Path,
        src: &mut Sources,
    ) -> Result<Vec<Token>, Error> {
        let mut out: Vec<Token> = Vec::new();
        let mut i = 0;
        while i < toks.len() {
            let t = &toks[i];
            if t.kind == Kind::Ident && !self.macros.contains_key(&t.text) {
                let has_args = toks.get(i + 1).map(|n| n.is_punct("(")) == Some(true);
                if has_args {
                    let (inner, after) = balanced(toks, i + 1).ok_or_else(|| {
                        err(t.loc, format!("unterminated {} argument", t.text))
                    })?;
                    let v = match t.text.as_str() {
                        "__has_include" | "__has_include_next" => {
                            let next = t.text == "__has_include_next";
                            match self.header_name(inner, src)? {
                                Some((want, angled)) => {
                                    let from = if next {
                                        self.cur_dir.map(|i| i + 1).unwrap_or(0)
                                    } else {
                                        0
                                    };
                                    let found =
                                        self.find_header(&want, angled || next, dir, from);
                                    if found.is_some() {
                                        "1"
                                    } else {
                                        "0"
                                    }
                                }
                                None => "0",
                            }
                        }
                        _ => "0",
                    };
                    out.push(number_token(v));
                    i = after;
                    continue;
                }
            }
            out.push(t.clone());
            i += 1;
        }
        Ok(out)
    }

    // ------------------------------------------------------------- expansion

    /// Take one token from the stream and either expand it or emit it.
    fn expand_one(
        &mut self,
        st: &mut Stream,
        out: &mut Vec<Token>,
        src: &mut Sources,
    ) -> Result<(), Error> {
        let Some(t) = st.next_raw() else { return Ok(()) };
        if t.kind == Kind::Newline || t.kind == Kind::Eof {
            return Ok(());
        }
        if t.kind != Kind::Ident || t.no_expand.contains(&t.text) {
            out.push(t);
            return Ok(());
        }
        // THE MACRO TABLE IS BEING READ, whether or not this name is in it.
        // An identifier that is not a macro here is a macro in a unit that
        // defined it, so the absence is as much a dependency as a definition -
        // see `consult`.
        self.consult(&t.text);
        // Recorded on first expansion, with the definition rendered
        // canonically: the parameter list, then the body's tokens. A builtin is
        // left out - `__LINE__` is a property of the compiler, not of any
        // header, and recording it would put a line number in the key, which is
        // the defect this repository has found four times.
        //
        // RECORDED TWICE WHEN A FRAME IS OPEN, once for this compilation and
        // once for the include being recorded, and the two are deduplicated
        // separately. A frame that recorded only what was globally new would
        // omit every macro some earlier file in THIS unit had already expanded,
        // and the replay of that frame in another unit would leave those macros
        // out of its key - a missed change, which is the one outcome that
        // matters.
        let note = match self.macros.get(&t.text) {
            Some(m) if !m.builtin => {
                let globally_new = !self.seen_macros.contains(&t.text);
                let frame_new = match self.frames.last() {
                    Some(f) => !f.used_seen.contains(&t.text),
                    None => false,
                };
                if globally_new || frame_new {
                    Some((render_definition(m), globally_new, frame_new))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some((render, globally_new, frame_new)) = note {
            if frame_new {
                let f = self.frames.last_mut().unwrap();
                f.used_seen.insert(t.text.clone());
                f.facts.used.push((t.text.clone(), render.clone()));
            }
            if globally_new {
                self.seen_macros.insert(t.text.clone());
                self.used_macros.push((t.text.clone(), render));
            }
        }
        let Some(m) = self.macros.get(&t.text).cloned() else {
            out.push(t);
            return Ok(());
        };

        if m.builtin && (m.name == "__FILE__" || m.name == "__LINE__") {
            let tok = if m.name == "__LINE__" {
                number_token(&t.loc.line.to_string())
            } else {
                let mut s = String::from("\"");
                s.push_str(&src.name(t.loc.file).replace('\\', "\\\\"));
                s.push('"');
                Token { kind: Kind::Str, text: s, ..t.clone() }
            };
            out.push(Token { loc: t.loc, space_before: t.space_before, ..tok });
            return Ok(());
        }

        let body = match &m.params {
            None => m.body.clone(),
            Some(params) => {
                // A function-like macro name not followed by `(` is just an
                // identifier - C11 6.10.3p10. The lookahead may have to cross
                // newlines, and must be put back untouched if it is not a call.
                if !st.peek_is_lparen() {
                    out.push(t);
                    return Ok(());
                }
                let args = st.collect_args(&t, params.len(), m.variadic)?;
                self.substitute(&m, params, &args, &t, src)?
            }
        };

        // Paint every token of the expansion, and push it back to be
        // rescanned. The painting is per token and permanent, which is what
        // makes self-reference terminate.
        //
        // THE SET IS INHERITED, not just extended. A first version pushed only
        // this macro's own name, and
        //
        //     #define f(x) g(x)
        //     #define g(x) f(x)
        //     f(1)
        //
        // never terminated: the `f` inside g's body was painted `g` alone, so
        // it looked expandable, and the `g` inside f's body was painted `f`
        // alone, so it did too. The invoking token already knew it was inside
        // an `f`, and that knowledge has to travel into the expansion -
        // Prosser's hide set, C11 6.10.3.4.
        let mut hide = t.no_expand.clone();
        if !hide.contains(&m.name) {
            hide.push(m.name.clone());
        }
        let mut painted: Vec<Token> = Vec::with_capacity(body.len());
        for (k, b) in body.into_iter().enumerate() {
            let mut b = b;
            for h in &hide {
                if !b.no_expand.contains(h) {
                    b.no_expand.push(h.clone());
                }
            }
            b.loc = t.loc;
            if k == 0 {
                b.space_before = t.space_before;
                b.at_bol = t.at_bol;
            } else {
                b.at_bol = false;
            }
            painted.push(b);
        }
        st.push_front_all(painted);
        Ok(())
    }

    /// Expand a whole token vector until nothing more expands.
    fn expand_tokens(
        &mut self,
        toks: Vec<Token>,
        src: &mut Sources,
    ) -> Result<Vec<Token>, Error> {
        let mut st = Stream { toks, i: 0, back: VecDeque::new() };
        let mut out = Vec::new();
        while st.peek_raw().is_some() {
            self.expand_one(&mut st, &mut out, src)?;
        }
        Ok(out)
    }

    /// Replace parameters in a body, then run `#` and `##`.
    ///
    /// AN ARGUMENT IS MACRO-EXPANDED BEFORE IT IS SUBSTITUTED - C11 6.10.3.1p1
    /// - EXCEPT as an operand of `#` or `##`, which see it raw. A first version
    /// substituted every argument raw and rescanned afterwards, which looks
    /// equivalent and is not: the two-level stringisation idiom
    ///
    ///     #define STR(x) #x
    ///     #define XSTR(x) STR(x)
    ///     XSTR(VERSION)
    ///
    /// gave `"VERSION"` instead of `"3"`, because by the time `STR` saw its
    /// argument it was still the token `VERSION`. That idiom is in every
    /// non-trivial header, and nothing about the output looked wrong.
    fn substitute(
        &mut self,
        m: &Macro,
        params: &[String],
        args: &[Vec<Token>],
        at: &Token,
        src: &mut Sources,
    ) -> Result<Vec<Token>, Error> {
        let index = |name: &str| params.iter().position(|p| p == name);
        // Expanded lazily: an argument used only by `#` is never expanded, and
        // one used twice is expanded once.
        let mut expanded: Vec<Option<Vec<Token>>> = vec![None; args.len()];
        let mut out: Vec<Token> = Vec::new();
        let mut i = 0;
        while i < m.body.len() {
            let t = &m.body[i];

            // `#param` - stringise the argument's tokens BEFORE expansion.
            if t.is_punct("#") && m.params.is_some() {
                let Some(next) = m.body.get(i + 1) else {
                    return Err(err(t.loc, "# with nothing after it in a macro body"));
                };
                let Some(p) = index(&next.text) else {
                    return Err(err(next.loc, "# must be followed by a macro parameter"));
                };
                let empty = Vec::new();
                let a = args.get(p).unwrap_or(&empty);
                out.push(Token {
                    kind: Kind::Str,
                    text: stringise(a),
                    loc: t.loc,
                    space_before: t.space_before,
                    at_bol: false,
                    no_expand: Vec::new(),
                });
                i += 2;
                continue;
            }

            // `a ## b ## c` - paste, before expansion, and a CHAIN.
            //
            // A first version handled one `##` and advanced by three, so
            // libuv's `#define XX(u, l) int u##_##l;` produced `A_##b`: the
            // second `##` was left in the output as a punctuator. The result
            // also came out as `intA_` because the pasted token took its
            // spacing from the ARGUMENT rather than from the body token it
            // replaced, so `int` and `A_` ran together. Both are fixed by
            // treating the whole run as one operation.
            if m.body.get(i + 1).map(|n| n.is_punct("##")) == Some(true) {
                // An operand is a parameter's argument tokens, or itself.
                let operand = |tok: &Token| -> Vec<Token> {
                    match index(&tok.text) {
                        Some(p) => args.get(p).cloned().unwrap_or_default(),
                        None => vec![tok.clone()],
                    }
                };
                let lead_space = t.space_before;
                let mut acc: Vec<Token> = operand(t);
                let mut j = i + 1;
                while m.body.get(j).map(|n| n.is_punct("##")) == Some(true) {
                    let Some(rhs_tok) = m.body.get(j + 1) else {
                        return Err(err(t.loc, "## with nothing after it"));
                    };
                    let rhs = operand(rhs_tok);
                    let variadic_rhs = index(&rhs_tok.text)
                        .map(|p| m.variadic && p + 1 == params.len())
                        == Some(true);

                    if variadic_rhs {
                        // `, ## __VA_ARGS__` is a comma-DELETER, not a paste.
                        // With an empty tail the comma goes; with a non-empty
                        // one both sides are emitted untouched. Pasting them
                        // instead refused `p(1, ##__VA_ARGS__)` on `L(1,2)`,
                        // because `,` and `2` do not form one token - which is
                        // true, and not what the construct means.
                        if rhs.is_empty() {
                            if acc.last().map(|l| l.is_punct(",")) == Some(true) {
                                acc.pop();
                            }
                        } else {
                            acc.extend(rhs);
                        }
                        j += 2;
                        continue;
                    }
                    if rhs.is_empty() {
                        j += 2;
                        continue; // pasting with nothing leaves the left side
                    }
                    match acc.pop() {
                        None => acc.extend(rhs),
                        Some(last) => {
                            let mut text = last.text.clone();
                            text.push_str(&rhs[0].text);
                            // The paste must produce a single valid token.
                            // Re-lexing it is the only way to find out, and a
                            // paste that does not is undefined behaviour the
                            // standard says to diagnose.
                            let probe = lex::tokenise(last.loc.file, &text)?;
                            let real: Vec<&Token> = probe
                                .iter()
                                .filter(|p| p.kind != Kind::Newline && p.kind != Kind::Eof)
                                .collect();
                            if real.len() != 1 {
                                return Err(err(
                                    last.loc,
                                    format!(
                                        "`{}` ## `{}` does not paste into one token",
                                        last.text, rhs[0].text
                                    ),
                                ));
                            }
                            acc.push(Token {
                                kind: real[0].kind,
                                text,
                                loc: last.loc,
                                space_before: last.space_before,
                                at_bol: false,
                                no_expand: Vec::new(),
                            });
                            acc.extend(rhs[1..].iter().cloned());
                        }
                    }
                    j += 2;
                }
                // The spacing of the body token this run started at, not of
                // whatever argument was substituted into it.
                if let Some(first) = acc.first_mut() {
                    first.space_before = lead_space;
                }
                out.extend(acc);
                i = j;
                continue;
            }

            if let Some(p) = index(&t.text) {
                if expanded.get(p).map(|e| e.is_none()) == Some(true) {
                    let raw = args.get(p).cloned().unwrap_or_default();
                    let e = self.expand_tokens(raw, src)?;
                    expanded[p] = Some(e);
                }
                let empty = Vec::new();
                let a = expanded.get(p).and_then(|e| e.as_ref()).unwrap_or(&empty);
                let mut first = true;
                for x in a {
                    let mut x = x.clone();
                    if first {
                        x.space_before = t.space_before;
                        first = false;
                    }
                    out.push(x);
                }
                i += 1;
                continue;
            }

            let mut t = t.clone();
            t.loc = at.loc;
            out.push(t);
            i += 1;
        }
        Ok(out)
    }
}

impl Pp {
    /// Serve this include from the shelf if some unit has already preprocessed
    /// it against a macro state that matches ours. True when it was served.
    fn replay(
        &mut self,
        found: &Path,
        found_in: Option<usize>,
        out: &mut Vec<Token>,
        src: &mut Sources,
    ) -> bool {
        let key = Key { path: found.to_path_buf(), cur_dir: found_in };
        let started = std::time::Instant::now();
        // `with_shelf` is `None` when there is no shelf and the probe is `None`
        // when it missed; both mean the same thing here.
        let entry = with_shelf(|s| s.probe(&key, &self.macros, &self.pragma_once)).flatten();
        let Some(e) = entry else {
            return false;
        };

        // The tokens, with their file ids pointed at this compilation's
        // `Sources`. An entry's token locations are indices into its OWN list
        // of files, because a FileId is only meaningful inside the compilation
        // that interned it.
        let mut map: Vec<FileId> = Vec::with_capacity(e.files.len());
        for (name, text) in &e.files {
            map.push(src.add(name.clone(), text.clone()));
        }
        let base = out.len();
        out.extend(e.toks.iter().cloned());
        for t in out[base..].iter_mut() {
            t.loc.file = map[t.loc.file.0 as usize];
        }

        // The macro table's delta, in the order it happened. These are absolute
        // assignments - a definition or a removal - so applying them to a
        // matching entry state reproduces the exit state exactly.
        for (name, to) in &e.facts.mutations {
            match to {
                Some(m) => {
                    self.macros.insert(name.clone(), m.clone());
                }
                None => {
                    self.macros.remove(name);
                }
            }
        }
        for p in &e.facts.once_added {
            self.pragma_once.insert(p.clone());
        }
        self.opened.extend(e.opened.iter().cloned());
        for (n, r) in &e.facts.used {
            if self.seen_macros.insert(n.clone()) {
                self.used_macros.push((n.clone(), r.clone()));
            }
        }
        for (n, y) in &e.facts.tested {
            if self.seen_tests.insert(n.clone()) {
                self.tested_macros.push((n.clone(), *y));
            }
        }
        // The including file inherits everything this one read and did, or it
        // could be cached as though it had read nothing.
        if let Some(f) = self.frames.last_mut() {
            f.absorb(&e.facts);
        }
        stats::bump(&stats::HITS, 1);
        stats::add(&stats::HIT_NS, started.elapsed());
        true
    }

    /// Close a frame: hand what it read and did to the including file, and put
    /// it on the shelf if it is big enough to be worth the memory.
    fn keep(&mut self, f: Frame, toks: &[Token], src: &Sources) {
        if let Some(p) = self.frames.last_mut() {
            p.absorb(&f.facts);
        }
        let min = with_shelf(|s| s.min_tokens).unwrap_or(usize::MAX);
        if toks.len() < min {
            return;
        }
        let opened: Vec<PathBuf> = self.opened[f.opened_from..].to_vec();
        let entry = Entry::record(&f, toks, src, opened);
        let key = Key { path: f.path.clone(), cur_dir: f.cur_dir };
        with_shelf(|s| s.insert(key, entry));
    }
}

impl Default for Pp {
    fn default() -> Self {
        Pp::new()
    }
}

/// `#define NAME(a,b) body`, canonically, for the published key.
fn render_definition(m: &Macro) -> String {
    let mut render = String::from("#define ");
    render.push_str(&m.name);
    if let Some(ps) = &m.params {
        render.push('(');
        render.push_str(&ps.join(","));
        if m.variadic {
            if !ps.is_empty() {
                render.push(',');
            }
            render.push_str("...");
        }
        render.push(')');
    }
    for b in &m.body {
        render.push(' ');
        render.push_str(&b.text);
    }
    render
}

// ---------------------------------------------------------------- the shelf
//
// SHARING ONE INCLUDE'S WORK ACROSS THE UNITS OF ONE BUILD.
//
// [039](../../experiments/039-sharing-the-headers/RESULT.md) measured a whole
// build of libuv on a local disk: of a compile, lexing is 26%, conditionals
// and macro expansion are 58%, the parse is 12% - and 98.5% of the bytes read
// are read again by another unit. [038](../../experiments/038-wiring-the-own-parse-key/RESULT.md)
// named a path-to-tokens cache as the lever, on the sound grounds that lexing
// is context-free. 039 priced that cache at 27% and this one at 86%, which is
// why this is the one that got built.
//
// WHAT MAKES IT SOUND. A file's preprocessed output is a function of its bytes
// and of the state it was entered with. The bytes are the key's path. The state
// is every macro the file CONSULTED - defined or not, since an identifier that
// is not a macro here is one in a unit that defined it - plus which files had
// already been seen under `#pragma once`. Both are recorded while the file is
// being processed, by `consult` and by `do_include`, and a replay happens only
// when every one of them still holds.
//
// WHAT IT ASSUMES, STATED RATHER THAN HOPED. Within one build the include path
// does not change underneath us: a `__has_include` answered yes stays yes, and
// a header's bytes stay put. A build that rewrote its own headers while running
// would need the file hashed as well, which is a read and a hash per include
// and would spend most of what this saves.
//
// WHAT IT DOES NOT DO. `#warning` inside a replayed include does not print a
// second time, because the replay does not re-run directives. That is a
// diagnostic, not a result.

/// Everything an include read and did, which is what has to be checked before
/// a replay and applied afterwards.
#[derive(Default, Clone)]
struct Facts {
    /// A macro name and its signature at the time this subtree first consulted
    /// it, or `None` for "not defined then". The replay condition.
    deps: Vec<(String, Option<u64>)>,
    /// The macro table delta, in order. `None` is a `#undef`.
    mutations: Vec<(String, Option<Macro>)>,
    /// Files this subtree skipped because `#pragma once` had already seen them,
    /// and which must therefore have been seen before a replay too.
    once_required: Vec<PathBuf>,
    /// Files this subtree marked `#pragma once`.
    once_added: Vec<PathBuf>,
    /// The macros this subtree expanded, and their definitions, in order.
    used: Vec<(String, String)>,
    /// The macros its conditionals asked about, and the answers.
    tested: Vec<(String, bool)>,
}

struct Frame {
    path: PathBuf,
    cur_dir: Option<usize>,
    /// Where this subtree's entries start in `Pp::opened`.
    opened_from: usize,
    facts: Facts,
    seen_dep: HashSet<String>,
    /// Names this subtree defined or undefined itself, which are therefore not
    /// dependencies on the state it was entered with.
    local: HashSet<String>,
    used_seen: HashSet<String>,
    tested_seen: HashSet<String>,
}

impl Frame {
    fn new(path: PathBuf, cur_dir: Option<usize>, opened_from: usize) -> Frame {
        Frame {
            path,
            cur_dir,
            opened_from,
            facts: Facts::default(),
            seen_dep: HashSet::new(),
            local: HashSet::new(),
            used_seen: HashSet::new(),
            tested_seen: HashSet::new(),
        }
    }

    /// Take on what an inner include read and did. Without this, a file that
    /// includes another would be recorded as depending on nothing the inner one
    /// depended on - and would then be replayed where the inner one's
    /// conditions do not hold.
    fn absorb(&mut self, c: &Facts) {
        for (n, sig) in &c.deps {
            if self.local.contains(n) {
                continue;
            }
            if self.seen_dep.insert(n.clone()) {
                self.facts.deps.push((n.clone(), *sig));
            }
        }
        for (n, m) in &c.mutations {
            self.local.insert(n.clone());
            self.facts.mutations.push((n.clone(), m.clone()));
        }
        for p in &c.once_required {
            if !self.facts.once_added.contains(p) {
                self.facts.once_required.push(p.clone());
            }
        }
        for p in &c.once_added {
            self.facts.once_added.push(p.clone());
        }
        for (n, r) in &c.used {
            if self.used_seen.insert(n.clone()) {
                self.facts.used.push((n.clone(), r.clone()));
            }
        }
        for (n, y) in &c.tested {
            if self.tested_seen.insert(n.clone()) {
                self.facts.tested.push((n.clone(), *y));
            }
        }
    }
}

#[derive(Hash, PartialEq, Eq, Clone, Debug)]
struct Key {
    path: PathBuf,
    /// Where the file was found on the include path, because `#include_next`
    /// from inside it searches from after that point - so the same file found
    /// under a different `-I` can preprocess to something else.
    cur_dir: Option<usize>,
}

struct Entry {
    facts: Facts,
    /// Every file this subtree opened, in order, for `Pp::opened`.
    opened: Vec<PathBuf>,
    /// The same list canonicalised and deduplicated, for the `#pragma once`
    /// check. Canonicalising at record time rather than at probe time, because
    /// a probe happens once per unit per include and `canonicalize` is a
    /// syscall.
    opened_canon: Vec<PathBuf>,
    /// The files this entry's token locations point at, in local id order.
    files: Vec<(String, String)>,
    toks: Vec<Token>,
}

impl Entry {
    fn record(f: &Frame, toks: &[Token], src: &Sources, opened: Vec<PathBuf>) -> Entry {
        // Token locations are rewritten to indices into this entry's own file
        // list, so that a replay can re-point them at whatever ids the next
        // compilation hands out.
        let mut files: Vec<(String, String)> = Vec::new();
        let mut map: HashMap<u32, u32> = HashMap::new();
        let mut kept: Vec<Token> = Vec::with_capacity(toks.len());
        for t in toks {
            let local = match map.get(&t.loc.file.0) {
                Some(i) => *i,
                None => {
                    let i = files.len() as u32;
                    files.push((
                        src.name(t.loc.file).to_string(),
                        src.text(t.loc.file).to_string(),
                    ));
                    map.insert(t.loc.file.0, i);
                    i
                }
            };
            let mut t = t.clone();
            t.loc.file = FileId(local);
            kept.push(t);
        }
        let mut opened_canon: Vec<PathBuf> = opened.iter().map(|p| canon(p)).collect();
        opened_canon.sort();
        opened_canon.dedup();
        Entry {
            facts: f.facts.clone(),
            opened,
            opened_canon,
            files,
            toks: kept,
        }
    }

    /// Does this entry describe what would happen if the file were preprocessed
    /// here, now?
    fn matches(&self, macros: &HashMap<String, Macro>, once: &HashSet<PathBuf>) -> bool {
        for (name, sig) in &self.facts.deps {
            if macros.get(name).map(|m| m.sig) != *sig {
                return false;
            }
        }
        for p in &self.facts.once_required {
            if !once.contains(p) {
                return false;
            }
        }
        // The other direction, and it is just as fatal: a file this subtree
        // READ which has since been marked `#pragma once` would be skipped by a
        // fresh run, so replaying its tokens would include a header twice.
        for p in &self.opened_canon {
            if once.contains(p) {
                return false;
            }
        }
        true
    }
}

/// An include smaller than this is not worth an entry. The thousands of tiny
/// headers in a glibc tree are most of the FILES and little of the time, and
/// caching every one of them would hold the whole include tree in memory
/// several times over - once per level, since an entry holds its subtree's
/// output.
const MIN_TOKENS: usize = 4096;

/// The same floor when the shelf is a FILE. The 4096 above buys back the
/// memory an entry costs for the rest of a run; a file costs that memory
/// only while the entry is being written and read, and the re-parse it
/// saves is the WHOLE of the next process's work on that header rather
/// than a second visit inside one. So the two numbers are not the same
/// number, and a header too small to be worth a slot in RAM is still worth
/// the bytes on disk. This one is still a floor and not zero, because a
/// one-line header is cheaper to read than to look up.
const FILE_MIN_TOKENS: usize = 256;

/// How many tokens the shelf may hold. About 16 bytes of `Token` plus its text,
/// so this is a few hundred megabytes at worst and is reported rather than
/// assumed - `Shelf::report` says what was actually held.
const DEFAULT_BUDGET: usize = 4_000_000;

pub struct Shelf {
    entries: HashMap<Key, Vec<std::sync::Arc<Entry>>>,
    held_tokens: usize,
    budget: usize,
    /// The smallest include worth an entry. Tunable so that a test can shelve a
    /// four-line header, which is the only way to check the refusal path on
    /// something a person can read.
    min_tokens: usize,
    hits: usize,
    misses: usize,
    kept: usize,
    refused: usize,
}

/// What the shelf did, for the build to print. Reporting only.
#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    pub hits: usize,
    pub misses: usize,
    pub entries: usize,
    pub kept: usize,
    pub refused: usize,
    pub held_tokens: usize,
}

impl Shelf {
    pub fn new(budget: usize) -> Shelf {
        Shelf {
            entries: HashMap::new(),
            held_tokens: 0,
            budget,
            min_tokens: MIN_TOKENS,
            hits: 0,
            misses: 0,
            kept: 0,
            refused: 0,
        }
    }

    fn probe(
        &mut self,
        key: &Key,
        macros: &HashMap<String, Macro>,
        once: &HashSet<PathBuf>,
    ) -> Option<std::sync::Arc<Entry>> {
        let found = self
            .entries
            .get(key)
            .and_then(|v| v.iter().find(|e| e.matches(macros, once)).cloned());
        match &found {
            Some(_) => self.hits += 1,
            None => self.misses += 1,
        }
        found
    }

    fn insert(&mut self, key: Key, entry: Entry) {
        if self.held_tokens + entry.toks.len() > self.budget {
            self.refused += 1;
            return;
        }
        self.held_tokens += entry.toks.len();
        self.kept += 1;
        self.entries.entry(key).or_default().push(std::sync::Arc::new(entry));
    }

    pub fn report(&self) -> Report {
        Report {
            hits: self.hits,
            misses: self.misses,
            entries: self.entries.values().map(|v| v.len()).sum(),
            kept: self.kept,
            refused: self.refused,
            held_tokens: self.held_tokens,
        }
    }
}

/// THE SHELF IS PROCESS-WIDE, and that is the honest shape for what it is.
///
/// A build compiles its units one after another in this process, and the whole
/// point is that unit 2 reuses what unit 1 read. Threading it through
/// `driver::Options`, `interface::own_parse` and `native::build` as a parameter
/// would be four signatures changed to express the same thing. It is off unless
/// a caller turns it on, so a single `librarian cc` behaves exactly as it did.
static SHELF: std::sync::Mutex<Option<Shelf>> = std::sync::Mutex::new(None);
static SHARING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn sharing() -> bool {
    SHARING.load(std::sync::atomic::Ordering::Relaxed)
}

fn with_shelf<T>(f: impl FnOnce(&mut Shelf) -> T) -> Option<T> {
    let mut guard = SHELF.lock().ok()?;
    guard.as_mut().map(f)
}

/// Turn header sharing on for this process, discarding anything already held.
pub fn share_headers(budget_tokens: usize) {
    share_headers_tuned(budget_tokens, MIN_TOKENS)
}

/// The same, with the smallest shelvable include stated. For tests.
pub fn share_headers_tuned(budget_tokens: usize, min_tokens: usize) {
    let budget = if budget_tokens == 0 { DEFAULT_BUDGET } else { budget_tokens };
    if let Ok(mut g) = SHELF.lock() {
        let mut s = Shelf::new(budget);
        s.min_tokens = min_tokens;
        *g = Some(s);
    }
    SHARING.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Turn it off and free what it held. A build that wants the two arms measured
/// against each other runs one of them through here.
pub fn stop_sharing() {
    SHARING.store(false, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut g) = SHELF.lock() {
        *g = None;
    }
}

pub fn shelf_report() -> Option<Report> {
    with_shelf(|s| s.report())
}

// ---------------------------------------------------------------------------
// G-28: THE SHELF OUTLIVES THE PROCESS.
//
// The row said "no compiler state outlives a process", and it was right: the
// shelf above is a `static` and a process is where a static ends. What
// follows writes it to a file and reads it back, in the primitives
// `crate::cc::shelf` provides - which is where the format's version, its
// magic and the reason a file is validated by CONTENT rather than by a
// timestamp are all written down.
//
// THE ENCODERS LIVE HERE, BESIDE THE TYPES, and that is deliberate: an
// encoder written away from the thing it encodes goes stale the moment a
// field is added. What stops it going stale SILENTLY is `shelf::VERSION`, so
// a changed field is a cold start and never a wrong replay - and
// `a_field_added_without_the_version_is_caught` below is the test that says
// the fields this writes are the fields the types have.

/// What `save_shelf` wrote.
#[derive(Clone, Copy, Debug, Default)]
pub struct Written {
    pub entries: usize,
    pub tokens: usize,
    pub bytes: usize,
}

/// Write this process's shelf where the next process will look for it.
///
/// NOTHING IS WRITTEN IF NOTHING WAS SHELVED, because an empty file is a
/// file the next run has to open, read and discard in order to learn
/// nothing.
pub fn save_shelf(path: &std::path::Path) -> Result<Written, String> {
    let shelved = with_shelf(|s| {
        let mut body = crate::cc::shelf::Writer::new();
        let mut entries = 0usize;
        let mut tokens = 0usize;
        for (key, versions) in &s.entries {
            // ONE RECORD PER VERSION AND NOT PER KEY. The same header
            // preprocesses to different things under different macro states,
            // which is why `Shelf::entries` holds a LIST for each key - and
            // a format that wrote one of them would turn a hit into a miss
            // for every unit that needed another.
            for e in versions {
                entries += 1;
                tokens += e.toks.len();
                put_key(&mut body, key);
                put_entry(&mut body, e);
            }
        }
        (entries, tokens, body.into_bytes())
    });
    let (entries, tokens, body) = match shelved {
        Some(v) => v,
        None => return Ok(Written::default()),
    };
    if entries == 0 {
        return Ok(Written::default());
    }
    let mut out = Vec::with_capacity(body.len() + 16);
    out.extend_from_slice(crate::cc::shelf::MAGIC);
    let mut head = crate::cc::shelf::Writer::new();
    head.u32(crate::cc::shelf::VERSION);
    head.u32(entries as u32);
    out.extend_from_slice(&head.into_bytes());
    out.extend_from_slice(&body);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, &out).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Written { entries, tokens, bytes: out.len() })
}


/// Read a shelf another process wrote, keep the entries whose files still
/// hash the same, and turn sharing on with those already on it.
///
/// A MISSING FILE IS NOT AN ERROR. The first run of a build has no shelf to
/// read and that is the ordinary case, so this reports zero and leaves an
/// empty shelf behind it. A file that is THERE and cannot be read IS
/// reported, because a corrupt cache is worth knowing about even though the
/// answer to it is the same: preprocess again.
pub fn load_shelf(
    path: &std::path::Path,
    budget_tokens: usize,
) -> Result<crate::cc::shelf::Loaded, String> {
    use crate::cc::shelf::{digest_of, Loaded, Reader, VERSION};
    share_headers_tuned(budget_tokens, FILE_MIN_TOKENS);
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(_) => return Ok(Loaded::default()),
    };
    let mut r = Reader::new(&bytes);
    r.magic()?;
    let version = r.u32()?;
    if version != VERSION {
        return Err(format!(
            "this shelf was written by format {version} and this is format {VERSION}, \
so it is a cold start rather than a guess"
        ));
    }
    let held = r.u32()? as usize;
    let mut out = Loaded { held, ..Loaded::default() };
    // ONE DIGEST PER FILE PER LOAD AND NOT PER ENTRY, because the same header
    // appears in the `opened` list of every entry above it in the tree.
    let mut seen: HashMap<PathBuf, Option<String>> = HashMap::new();
    for _ in 0..held {
        let key = get_key(&mut r)?;
        let (entry, digests) = get_entry(&mut r)?;
        let fresh = digests.iter().all(|(p, want)| {
            let got = seen
                .entry(p.clone())
                .or_insert_with(|| digest_of(p))
                .clone();
            got.as_deref() == Some(want.as_str())
        });
        if !fresh {
            out.stale += 1;
            continue;
        }
        out.kept += 1;
        out.tokens += entry.toks.len();
        with_shelf(|s| s.insert(key, entry));
    }
    Ok(out)
}

fn put_key(w: &mut crate::cc::shelf::Writer, k: &Key) {
    w.path(&k.path);
    w.option(k.cur_dir.as_ref(), |w, v| w.u64(*v as u64));
}

fn get_key(r: &mut crate::cc::shelf::Reader) -> Result<Key, String> {
    Ok(Key {
        path: r.path()?,
        cur_dir: r.option(|r| r.u64())?.map(|v| v as usize),
    })
}

fn put_token(w: &mut crate::cc::shelf::Writer, t: &Token) {
    w.u8(match t.kind {
        Kind::Ident => 0,
        Kind::Number => 1,
        Kind::Char => 2,
        Kind::Str => 3,
        Kind::Punct => 4,
        Kind::Newline => 5,
        Kind::Eof => 6,
    });
    w.str(&t.text);
    w.u32(t.loc.file.0);
    w.u32(t.loc.line);
    w.u32(t.loc.col);
    w.bool(t.space_before);
    w.bool(t.at_bol);
    w.list(&t.no_expand, |w, n| w.str(n));
}

fn get_token(r: &mut crate::cc::shelf::Reader) -> Result<Token, String> {
    let kind = match r.u8()? {
        0 => Kind::Ident,
        1 => Kind::Number,
        2 => Kind::Char,
        3 => Kind::Str,
        4 => Kind::Punct,
        5 => Kind::Newline,
        6 => Kind::Eof,
        other => return Err(format!("{other} is not a token kind")),
    };
    let text = r.str()?;
    let loc = Loc {
        file: FileId(r.u32()?),
        line: r.u32()?,
        col: r.u32()?,
    };
    Ok(Token {
        kind,
        text,
        loc,
        space_before: r.bool()?,
        at_bol: r.bool()?,
        no_expand: r.list(|r| r.str())?,
    })
}

fn put_macro(w: &mut crate::cc::shelf::Writer, m: &Macro) {
    w.str(&m.name);
    w.option(m.params.as_ref(), |w, ps| w.list(ps, |w, p| w.str(p)));
    w.bool(m.variadic);
    w.list(&m.body, put_token);
    w.bool(m.builtin);
    // `sig` IS NOT WRITTEN. It is a digest of the five fields above it,
    // computed at definition, so writing it would be writing the same fact
    // twice and reading it would be trusting a file about something this
    // program can work out - `Macro::new` recomputes it on the way in.
}

fn get_macro(r: &mut crate::cc::shelf::Reader) -> Result<Macro, String> {
    let name = r.str()?;
    let params = r.option(|r| r.list(|r| r.str()))?;
    let variadic = r.bool()?;
    let body = r.list(get_token)?;
    let builtin = r.bool()?;
    Ok(Macro::new(name, params, variadic, body, builtin))
}

fn put_facts(w: &mut crate::cc::shelf::Writer, f: &Facts) {
    w.list(&f.deps, |w, (n, sig)| {
        w.str(n);
        w.option(sig.as_ref(), |w, v| w.u64(*v));
    });
    w.list(&f.mutations, |w, (n, m)| {
        w.str(n);
        w.option(m.as_ref(), put_macro);
    });
    w.list(&f.once_required, |w, p| w.path(p));
    w.list(&f.once_added, |w, p| w.path(p));
    w.list(&f.used, |w, (a, b)| {
        w.str(a);
        w.str(b);
    });
    w.list(&f.tested, |w, (n, v)| {
        w.str(n);
        w.bool(*v);
    });
}

fn get_facts(r: &mut crate::cc::shelf::Reader) -> Result<Facts, String> {
    Ok(Facts {
        deps: r.list(|r| Ok((r.str()?, r.option(|r| r.u64())?)))?,
        mutations: r.list(|r| Ok((r.str()?, r.option(get_macro)?)))?,
        once_required: r.list(|r| r.path())?,
        once_added: r.list(|r| r.path())?,
        used: r.list(|r| Ok((r.str()?, r.str()?)))?,
        tested: r.list(|r| Ok((r.str()?, r.bool()?)))?,
    })
}

fn put_entry(w: &mut crate::cc::shelf::Writer, e: &Entry) {
    put_facts(w, &e.facts);
    w.list(&e.opened, |w, p| w.path(p));
    w.list(&e.opened_canon, |w, p| w.path(p));
    w.list(&e.files, |w, (name, text)| {
        w.str(name);
        w.str(text);
    });
    w.list(&e.toks, put_token);
    // AND THE DIGEST OF EVERY FILE THIS ENTRY READ, which is what makes the
    // entry checkable on the way back in. The list is `opened` and not
    // `files`: `files` holds only the ones this entry's TOKENS point at, and
    // a header that contributed nothing but a `#define` is not among them
    // while a change to it still changes what this entry should be.
    let digests: Vec<(std::path::PathBuf, String)> = e
        .opened
        .iter()
        .filter_map(|p| crate::cc::shelf::digest_of(p).map(|d| (p.clone(), d)))
        .collect();
    w.list(&digests, |w, (p, d)| {
        w.path(p);
        w.str(d);
    });
}

#[allow(clippy::type_complexity)]
fn get_entry(
    r: &mut crate::cc::shelf::Reader,
) -> Result<(Entry, Vec<(std::path::PathBuf, String)>), String> {
    let entry = Entry {
        facts: get_facts(r)?,
        opened: r.list(|r| r.path())?,
        opened_canon: r.list(|r| r.path())?,
        files: r.list(|r| Ok((r.str()?, r.str()?)))?,
        toks: r.list(get_token)?,
    };
    let digests = r.list(|r| Ok((r.path()?, r.str()?)))?;
    Ok((entry, digests))
}

struct Cond {
    loc: Loc,
    /// Taking tokens from this branch right now.
    taking: bool,
    /// Some branch of this #if has already been taken, so no later #elif or
    /// #else may be.
    taken: bool,
    seen_else: bool,
}

/// A token stream with pushback, so an expansion can be rescanned and a
/// lookahead can be returned untouched.
struct Stream {
    toks: Vec<Token>,
    i: usize,
    back: VecDeque<Token>,
}

impl Stream {
    fn next_raw(&mut self) -> Option<Token> {
        if let Some(t) = self.back.pop_front() {
            return Some(t);
        }
        let t = self.toks.get(self.i).cloned();
        if t.is_some() {
            self.i += 1;
        }
        t
    }

    fn peek_raw(&self) -> Option<&Token> {
        if let Some(t) = self.back.front() {
            return Some(t);
        }
        self.toks.get(self.i)
    }

    fn push_front(&mut self, t: Token) {
        self.back.push_front(t);
    }

    fn push_front_all(&mut self, ts: Vec<Token>) {
        for t in ts.into_iter().rev() {
            self.back.push_front(t);
        }
    }

    /// Everything up to and including the next newline, newline dropped.
    fn rest_of_line(&mut self) -> Vec<Token> {
        let mut out = Vec::new();
        while let Some(t) = self.next_raw() {
            if t.kind == Kind::Newline {
                break;
            }
            if t.kind == Kind::Eof {
                self.push_front(t);
                break;
            }
            out.push(t);
        }
        out
    }

    /// Is the next non-newline token a `(`? Newlines are consumed only if it
    /// is, so a function-like macro name at the end of a line is left alone.
    fn peek_is_lparen(&mut self) -> bool {
        let mut skipped = Vec::new();
        loop {
            match self.next_raw() {
                None => {
                    self.push_front_all(skipped);
                    return false;
                }
                Some(t) if t.kind == Kind::Newline => skipped.push(t),
                Some(t) => {
                    let is = t.is_punct("(");
                    self.push_front(t);
                    if !is {
                        self.push_front_all(skipped);
                    }
                    return is;
                }
            }
        }
    }

    /// The arguments of a function-like macro call. Commas inside parentheses
    /// and brackets do not separate arguments; newlines inside a call are
    /// whitespace.
    fn collect_args(
        &mut self,
        at: &Token,
        nparams: usize,
        variadic: bool,
    ) -> Result<Vec<Vec<Token>>, Error> {
        // The '(' itself.
        match self.next_raw() {
            Some(t) if t.is_punct("(") => {}
            _ => return Err(err(at.loc, "expected ( after a function-like macro")),
        }
        let mut args: Vec<Vec<Token>> = Vec::new();
        let mut cur: Vec<Token> = Vec::new();
        let mut depth = 0usize;
        loop {
            let Some(t) = self.next_raw() else {
                return Err(err(at.loc, format!("unterminated call to `{}`", at.text)));
            };
            if t.kind == Kind::Eof {
                return Err(err(at.loc, format!("unterminated call to `{}`", at.text)));
            }
            if t.kind == Kind::Newline {
                if let Some(last) = cur.last_mut() {
                    let _ = last;
                }
                // A newline inside a call is whitespace before the next token.
                if let Some(next) = self.back.front_mut() {
                    next.space_before = true;
                }
                continue;
            }
            if t.is_punct("(") || t.is_punct("[") {
                depth += 1;
            } else if t.is_punct(")") && depth == 0 {
                // The last argument may be empty, and `F()` on a one-parameter
                // macro is one empty argument rather than none.
                if !cur.is_empty() || !args.is_empty() || nparams > 0 {
                    args.push(trim_space(cur));
                }
                break;
            } else if t.is_punct(")") || t.is_punct("]") {
                depth -= 1;
            } else if t.is_punct(",") && depth == 0 {
                // Inside the variadic tail a comma is part of the argument.
                let in_tail = variadic && args.len() + 1 >= nparams;
                if !in_tail {
                    args.push(trim_space(cur));
                    cur = Vec::new();
                    continue;
                }
            }
            cur.push(t);
        }

        if variadic {
            while args.len() < nparams {
                args.push(Vec::new());
            }
        }
        if args.len() != nparams {
            return Err(err(
                at.loc,
                format!(
                    "`{}` takes {} argument{}, given {}",
                    at.text,
                    nparams,
                    if nparams == 1 { "" } else { "s" },
                    args.len()
                ),
            ));
        }
        Ok(args)
    }
}

/// `#if` arithmetic. Signed 64-bit, every unknown identifier zero.
struct CondEval<'a> {
    toks: &'a [Token],
    i: usize,
    /// False while parsing a short-circuited operand. The tokens still have to
    /// be consumed to find where the expression ends, but nothing they say may
    /// cause an error - `#if defined(X) && (1/X)` is the ordinary idiom, and
    /// `1/X` is `1/0` whenever the guard is doing its job.
    live: bool,
}

impl<'a> CondEval<'a> {
    fn peek(&self) -> Option<&Token> {
        self.toks.get(self.i)
    }

    fn eat(&mut self, s: &str) -> bool {
        if self.peek().map(|t| t.is_punct(s)) == Some(true) {
            self.i += 1;
            return true;
        }
        false
    }

    fn here(&self) -> Loc {
        self.peek()
            .map(|t| t.loc)
            .or_else(|| self.toks.last().map(|t| t.loc))
            .unwrap_or(Loc::new(FileId(0), 0, 0))
    }

    fn ternary(&mut self) -> Result<i64, Error> {
        let c = self.binary(0)?;
        if self.eat("?") {
            let a = self.ternary()?;
            if !self.eat(":") {
                return Err(err(self.here(), "expected : in #if"));
            }
            let b = self.ternary()?;
            return Ok(if c != 0 { a } else { b });
        }
        Ok(c)
    }

    /// Precedence climbing, so the table is the grammar rather than ten
    /// near-identical functions.
    fn binary(&mut self, min: u8) -> Result<i64, Error> {
        let mut lhs = self.unary()?;
        loop {
            let Some(t) = self.peek() else { break };
            if t.kind != Kind::Punct {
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
                ">" => (7, ">"),
                "<=" => (7, "<="),
                ">=" => (7, ">="),
                "<<" => (8, "<<"),
                ">>" => (8, ">>"),
                "+" => (9, "+"),
                "-" => (9, "-"),
                "*" => (10, "*"),
                "/" => (10, "/"),
                "%" => (10, "%"),
                _ => break,
            };
            if prec < min {
                break;
            }
            let loc = t.loc;
            self.i += 1;
            // Short circuit properly: `#if defined(X) && X > 2` must not
            // evaluate the right side when X is undefined, and division by a
            // zero that is never reached must not be an error.
            if (op == "||" && lhs != 0) || (op == "&&" && lhs == 0) {
                let was = self.live;
                self.live = false;
                let r = self.binary(prec + 1);
                self.live = was;
                r?;
                lhs = if op == "||" { 1 } else { 0 };
                continue;
            }
            let rhs = self.binary(prec + 1)?;
            lhs = match op {
                "||" => (lhs != 0 || rhs != 0) as i64,
                "&&" => (lhs != 0 && rhs != 0) as i64,
                "|" => lhs | rhs,
                "^" => lhs ^ rhs,
                "&" => lhs & rhs,
                "==" => (lhs == rhs) as i64,
                "!=" => (lhs != rhs) as i64,
                "<" => (lhs < rhs) as i64,
                ">" => (lhs > rhs) as i64,
                "<=" => (lhs <= rhs) as i64,
                ">=" => (lhs >= rhs) as i64,
                "<<" => lhs.wrapping_shl(rhs as u32),
                ">>" => lhs.wrapping_shr(rhs as u32),
                "+" => lhs.wrapping_add(rhs),
                "-" => lhs.wrapping_sub(rhs),
                "*" => lhs.wrapping_mul(rhs),
                "/" | "%" => {
                    if rhs == 0 {
                        // Not reachable in a live expression without being an
                        // error, and not an error in a short-circuited one.
                        if self.live {
                            return Err(err(loc, "division by zero in #if"));
                        }
                        0
                    } else if op == "/" {
                        lhs.wrapping_div(rhs)
                    } else {
                        lhs.wrapping_rem(rhs)
                    }
                }
                _ => unreachable!(),
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<i64, Error> {
        if self.eat("!") {
            return Ok((self.unary()? == 0) as i64);
        }
        if self.eat("-") {
            return Ok(self.unary()?.wrapping_neg());
        }
        if self.eat("+") {
            return self.unary();
        }
        if self.eat("~") {
            return Ok(!self.unary()?);
        }
        if self.eat("(") {
            let v = self.ternary()?;
            if !self.eat(")") {
                return Err(err(self.here(), "expected ) in #if"));
            }
            return Ok(v);
        }
        let Some(t) = self.peek().cloned() else {
            return Err(err(self.here(), "#if ended in the middle of an expression"));
        };
        self.i += 1;
        match t.kind {
            Kind::Number => parse_int(&t.text).ok_or_else(|| {
                err(t.loc, format!("`{}` is not an integer constant in #if", t.text))
            }),
            // An identifier that survived expansion is zero - C11 6.10.1p4.
            // This is also how `#if __GNUC__ > 4` is false rather than an error
            // on a compiler that is not gcc.
            Kind::Ident => Ok(0),
            Kind::Char => char_value(&t.text)
                .ok_or_else(|| err(t.loc, "unsupported character constant in #if")),
            _ => Err(err(t.loc, format!("unexpected {t} in #if"))),
        }
    }
}

// ------------------------------------------------------------------- helpers

/// The tokens inside a parenthesised group starting at `open`, and the index
/// just past its closing parenthesis. `None` if it never closes.
fn balanced(line: &[Token], open: usize) -> Option<(&[Token], usize)> {
    if !line.get(open)?.is_punct("(") {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open;
    while i < line.len() {
        if line[i].is_punct("(") {
            depth += 1;
        } else if line[i].is_punct(")") {
            depth -= 1;
            if depth == 0 {
                return Some((&line[open + 1..i], i + 1));
            }
        }
        i += 1;
    }
    None
}

fn number_token(s: &str) -> Token {
    Token {
        kind: Kind::Number,
        text: s.to_string(),
        loc: Loc::new(FileId(0), 0, 0),
        space_before: true,
        at_bol: false,
        no_expand: Vec::new(),
    }
}

fn strip_ends(mut t: Vec<Token>) -> Vec<Token> {
    t.retain(|t| t.kind != Kind::Newline && t.kind != Kind::Eof);
    t
}

fn trim_space(mut t: Vec<Token>) -> Vec<Token> {
    t.retain(|t| t.kind != Kind::Newline && t.kind != Kind::Eof);
    if let Some(first) = t.first_mut() {
        first.space_before = false;
    }
    t
}

fn join(t: &[Token]) -> String {
    let mut s = String::new();
    for (i, x) in t.iter().filter(|t| t.kind != Kind::Newline).enumerate() {
        if i > 0 && x.space_before {
            s.push(' ');
        }
        s.push_str(&x.text);
    }
    s
}

/// `#x` - the argument's spelling, with `\` and `"` escaped inside string and
/// character literals only. C11 6.10.3.2.
fn stringise(arg: &[Token]) -> String {
    let mut s = String::from("\"");
    for (i, t) in arg.iter().enumerate() {
        if i > 0 && t.space_before {
            s.push(' ');
        }
        if t.kind == Kind::Str || t.kind == Kind::Char {
            for c in t.text.chars() {
                if c == '"' || c == '\\' {
                    s.push('\\');
                }
                s.push(c);
            }
        } else {
            s.push_str(&t.text);
        }
    }
    s.push('"');
    s
}

fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// An integer constant with its base and suffix. Used by `#if` and by the
/// parser, so it lives here and is shared rather than written twice.
pub fn parse_int(text: &str) -> Option<i64> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let body: &str = lower.trim_end_matches(|c| matches!(c, 'u' | 'l'));
    if body.is_empty() {
        return None;
    }
    let (digits, radix) = if let Some(h) = body.strip_prefix("0x") {
        (h, 16)
    } else if let Some(b) = body.strip_prefix("0b") {
        (b, 2)
    } else if body.len() > 1 && body.starts_with('0') {
        (&body[1..], 8)
    } else {
        (body, 10)
    };
    if digits.is_empty() {
        return if radix == 8 { Some(0) } else { None };
    }
    match u64::from_str_radix(digits, radix) {
        Ok(v) => Some(v as i64),
        Err(_) => None,
    }
}

/// The value of a character constant, for `#if 'a' == 97`.
pub fn char_value(text: &str) -> Option<i64> {
    let body = text.trim_start_matches(|c| matches!(c, 'L' | 'u' | 'U' | '8'));
    let inner = body.strip_prefix('\'')?.strip_suffix('\'')?;
    let mut chars = inner.chars();
    let c = chars.next()?;
    if c != '\\' {
        // A NON-ASCII CHARACTER CONSTANT IS ITS SOURCE BYTES, PACKED, which is
        // what the control does: gcc reads a two-byte character as those two
        // bytes and gives 0xC39F with a multi-character-constant warning, not
        // the code point 0xDF. It matters here because `cc::lex::bump_char` now
        // carries one CHARACTER where it used to carry one byte: without this,
        // a program that read 195 before that change would read 223, and the
        // control reads 50079. The private-use mapping is undone first, for the
        // same reason `cc::parse::string_bytes` undoes it.
        if !c.is_ascii() {
            let mut v: i64 = 0;
            let mut buf = [0u8; 4];
            for ch in std::iter::once(c).chain(chars) {
                if ('\u{e000}'..='\u{e0ff}').contains(&ch) {
                    v = (v << 8) | i64::from((u32::from(ch) - 0xe000) as u8);
                    continue;
                }
                for b in ch.encode_utf8(&mut buf).as_bytes() {
                    v = (v << 8) | i64::from(*b);
                }
            }
            return Some(v as i32 as i64);
        }
        return Some(c as i64);
    }
    let e = chars.next()?;
    Some(match e {
        'n' => 10,
        't' => 9,
        'r' => 13,
        '0' => 0,
        'a' => 7,
        'b' => 8,
        'f' => 12,
        'v' => 11,
        '\\' => 92,
        '\'' => 39,
        '"' => 34,
        '?' => 63,
        'x' => {
            let hex: String = chars.take_while(|c| c.is_ascii_hexdigit()).collect();
            i64::from_str_radix(&hex, 16).ok()?
        }
        d if d.is_digit(8) => {
            let mut oct = String::from(d);
            for c in chars {
                if c.is_digit(8) {
                    oct.push(c);
                } else {
                    break;
                }
            }
            i64::from_str_radix(&oct, 8).ok()?
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pp(text: &str) -> String {
        let mut src = Sources::default();
        let mut p = Pp::new();
        let toks = p.run_text("t.c", text, &mut src).expect("should preprocess");
        join(&toks)
    }

    fn pp_err(text: &str) -> String {
        let mut src = Sources::default();
        let mut p = Pp::new();
        p.run_text("t.c", text, &mut src).err().expect("should fail").message
    }

    #[test]
    fn a_comment_after_an_include_is_not_part_of_the_header_name() {
        // The header name used to be read off the raw source line, up to its
        // LAST `>`. libstdc++'s `<string>` carries
        //
        //   #include <bits/localefwd.h>    // For operators >>, <<, and getline.
        //
        // so the name came out as `bits/localefwd.h>    // For operators >`,
        // and `<string>` could not be opened at all - nor `<stdexcept>`, nor
        // anything else that includes it. The closing bracket's own token
        // column is what decides now, and comments are gone from the token
        // stream by the time this runs.
        let e = pp_err("#include <nowhere/x.h>    // For operators >>, <<, and getline.\n");
        assert!(e.starts_with("nowhere/x.h:"), "the name is not the header's: {e}");
        assert!(!e.contains("operators"), "the comment reached the name: {e}");
    }

    #[test]
    fn a_header_name_may_hold_the_characters_a_token_stream_would_lose() {
        // `< a / b >` is one header name whose spacing matters, which is why
        // the name comes from the line's characters between the brackets
        // rather than from the tokens joined back together. C11 6.4.7.
        let e = pp_err("#include <no such/dir/x.h>\n");
        assert!(e.starts_with("no such/dir/x.h:"), "{e}");
    }

    #[test]
    fn object_like_expansion() {
        assert_eq!(pp("#define X 1\nX"), "1");
    }

    #[test]
    fn the_space_decides_which_form_a_define_is() {
        assert_eq!(pp("#define F(x) x\nF(7)"), "7");
        // `F (x) x` is object-like: F expands to `(x) x`.
        assert_eq!(pp("#define F (x) x\nF"), "(x) x");
    }

    #[test]
    fn a_self_referential_macro_terminates() {
        // The painting rule. Without it this recurses forever.
        assert_eq!(pp("#define X X\nX"), "X");
        assert_eq!(pp("#define a a b\n#define b b a\na"), "a b a");
    }

    #[test]
    fn indirect_recursion_terminates() {
        assert_eq!(pp("#define f(x) g(x)\n#define g(x) f(x)\nf(1)"), "f(1)");
    }

    #[test]
    fn a_function_like_name_without_a_call_is_an_identifier() {
        assert_eq!(pp("#define F(x) x\nF"), "F");
        assert_eq!(pp("#define F(x) x\nF + 1"), "F + 1");
    }

    #[test]
    fn a_call_may_span_lines() {
        // libuv's uv.h does this across dozens of lines.
        assert_eq!(pp("#define F(a,b) a b\nF(1,\n  2)"), "1 2");
    }

    #[test]
    fn stringise_keeps_spelling() {
        assert_eq!(pp("#define S(x) #x\nS(a + b)"), "\"a + b\"");
        assert_eq!(pp("#define S(x) #x\nS(\"q\")"), "\"\\\"q\\\"\"");
    }

    #[test]
    fn paste_makes_one_token() {
        assert_eq!(pp("#define C(a,b) a##b\nC(fo,o)"), "foo");
        assert_eq!(pp("#define C(a,b) a##b\nC(1,2)"), "12");
    }

    #[test]
    fn a_paste_that_is_not_one_token_is_refused() {
        // Undefined behaviour the standard says to diagnose, rather than
        // silently emitting two tokens.
        assert!(pp_err("#define C(a,b) a##b\nC(1,+)").contains("one token"));
    }

    #[test]
    fn the_xx_map_pattern_works() {
        // This is uv.h's shape, and the reason the preprocessor exists.
        let out = pp(
            "#define MAP(XX) XX(A, a) XX(B, b)\n\
             #define XX(u, l) int u##_##l;\n\
             MAP(XX)",
        );
        assert_eq!(out, "int A_a; int B_b;");
    }

    #[test]
    fn variadic_macros() {
        // __VA_ARGS__ is the whole tail INCLUDING its commas. This test first
        // expected "1 2 3", which is what the construct looks like it should
        // do rather than what it does.
        assert_eq!(pp("#define F(a, ...) a __VA_ARGS__\nF(1, 2, 3)"), "1 2, 3");
        assert_eq!(pp("#define F(...) __VA_ARGS__\nF(1, 2)"), "1, 2");
    }

    #[test]
    fn gnu_comma_swallowing() {
        // `, ## __VA_ARGS__` drops the comma when the tail is empty. Real
        // headers rely on it for logging macros.
        assert_eq!(pp("#define L(f, ...) p(f, ##__VA_ARGS__)\nL(1)"), "p(1)");
        assert_eq!(pp("#define L(f, ...) p(f, ##__VA_ARGS__)\nL(1,2)"), "p(1,2)");
    }

    #[test]
    fn gnu_named_variadic() {
        assert_eq!(pp("#define F(a, rest...) a rest\nF(1, 2, 3)"), "1 2, 3");
    }

    #[test]
    fn conditionals() {
        assert_eq!(pp("#if 1\na\n#else\nb\n#endif"), "a");
        assert_eq!(pp("#if 0\na\n#else\nb\n#endif"), "b");
        assert_eq!(pp("#if 0\na\n#elif 1\nb\n#else\nc\n#endif"), "b");
        assert_eq!(pp("#ifdef X\na\n#endif\nb"), "b");
        assert_eq!(pp("#define X\n#ifdef X\na\n#endif"), "a");
        assert_eq!(pp("#ifndef X\na\n#endif"), "a");
    }

    #[test]
    fn if_zero_hides_code_that_does_not_lex() {
        // Real headers put prose inside `#if 0`, apostrophes and all. The
        // whole file is tokenised before any directive runs, so an unterminated
        // literal cannot be fatal in the lexer.
        assert_eq!(pp("#if 0\nthis ' is not C \"\n#endif\nok"), "ok");
    }

    #[test]
    fn an_unterminated_literal_in_live_code_is_still_refused() {
        // The other half of that decision. Having made it survive lexing, it
        // must not survive into a program.
        assert!(pp_err("char *s = \"hello;\n").contains("unterminated"));
        assert!(pp_err("int c = 'a;\n").contains("unterminated"));
    }

    #[test]
    fn only_one_branch_is_taken() {
        assert_eq!(pp("#if 1\na\n#elif 1\nb\n#endif"), "a");
    }

    #[test]
    fn nested_conditionals_track_the_outer_state() {
        assert_eq!(pp("#if 0\n#if 1\na\n#endif\n#endif\nb"), "b");
        assert_eq!(pp("#if 0\n#else\n#if 0\na\n#else\nb\n#endif\n#endif"), "b");
    }

    #[test]
    fn if_arithmetic_and_precedence() {
        assert_eq!(pp("#if 2 + 3 * 4 == 14\nok\n#endif"), "ok");
        assert_eq!(pp("#if (1 << 4) == 16\nok\n#endif"), "ok");
        assert_eq!(pp("#if 1 ? 2 : 3\nok\n#endif"), "ok");
        assert_eq!(pp("#if -1 < 0\nok\n#endif"), "ok");
        assert_eq!(pp("#if 'a' == 97\nok\n#endif"), "ok");
        assert_eq!(pp("#if 0x10 == 16 && 010 == 8\nok\n#endif"), "ok");
    }

    #[test]
    fn an_unknown_identifier_in_if_is_zero() {
        assert_eq!(pp("#if __GNUC__ > 4\na\n#else\nb\n#endif"), "b");
    }

    #[test]
    fn short_circuit_protects_the_right_hand_side() {
        // `#if defined(X) && 1/X` must not divide by zero.
        assert_eq!(pp("#if defined(X) && (1/X)\na\n#else\nb\n#endif"), "b");
    }

    #[test]
    fn defined_survives_expansion() {
        assert_eq!(pp("#define X 1\n#if defined X\nok\n#endif"), "ok");
        assert_eq!(pp("#define X 1\n#if defined(X)\nok\n#endif"), "ok");
    }

    #[test]
    fn undef() {
        assert_eq!(pp("#define X 1\n#undef X\n#ifdef X\na\n#else\nb\n#endif"), "b");
    }

    #[test]
    fn line_and_file() {
        assert_eq!(pp("__LINE__"), "1");
        assert_eq!(pp("\n\n__LINE__"), "3");
        assert_eq!(pp("__FILE__"), "\"t.c\"");
    }

    #[test]
    fn error_is_an_error() {
        assert!(pp_err("#error nope").contains("nope"));
    }

    #[test]
    fn an_unterminated_conditional_is_refused() {
        assert!(pp_err("#if 1\na").contains("unterminated"));
        assert!(pp_err("#endif").contains("without"));
    }

    #[test]
    fn an_unknown_directive_is_refused() {
        // Silently ignoring one would change the program.
        assert!(pp_err("#nonsense").contains("unknown directive"));
    }

    #[test]
    fn wrong_argument_count_is_refused() {
        assert!(pp_err("#define F(a,b) a\nF(1)").contains("takes 2"));
    }

    #[test]
    fn empty_arguments_are_arguments() {
        assert_eq!(pp("#define F(a) [a]\nF()"), "[]");
        assert_eq!(pp("#define F(a,b) [a|b]\nF(,)"), "[|]");
    }

    #[test]
    fn commas_inside_parentheses_do_not_split_arguments() {
        assert_eq!(pp("#define F(a) [a]\nF(g(1,2))"), "[g(1,2)]");
    }

    #[test]
    fn a_macro_in_an_argument_is_expanded() {
        assert_eq!(pp("#define X 9\n#define F(a) [a]\nF(X)"), "[9]");
    }

    #[test]
    fn an_argument_is_expanded_before_substitution() {
        // The two-level stringisation idiom, which is in every non-trivial
        // header and which a raw substitution gets wrong while looking right.
        assert_eq!(
            pp("#define STR(x) #x
#define XSTR(x) STR(x)
#define V 3
XSTR(V)"),
            "\"3\""
        );
        assert_eq!(pp("#define ID(x) x
#define V 3
#define F(a) [ID(a)]
F(V)"), "[3]");
    }

    #[test]
    fn stringise_does_not_expand_its_argument() {
        assert_eq!(pp("#define X 9\n#define S(a) #a\nS(X)"), "\"X\"");
    }

    // ------------------------------------------------------------- the shelf
    //
    // THE SHELF IS PROCESS-WIDE, so these tests take a lock. Two of them
    // running at once would share one shelf and each would see the other's
    // entries, which is a harness inventing a result.
    static SHELF_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn pp_file(path: &Path) -> String {
        let mut src = Sources::default();
        let mut p = Pp::new();
        let toks = p.run(path, &mut src).expect("should preprocess");
        join(&toks)
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir()
            .join(format!("librarian-pp-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("a scratch directory");
        d
    }

    #[test]
    fn a_replay_is_refused_when_a_macro_the_include_tested_has_moved() {
        // THE ONE THAT MATTERS. A cached include replayed into a unit that
        // defines one of the macros its conditionals asked about would compile
        // the wrong branch, and the object would look perfectly healthy.
        let _lock = SHELF_TESTS.lock().unwrap();
        let d = scratch("refused");
        std::fs::write(
            d.join("h.h"),
            "#ifdef FLAVOUR\nint flavoured;\n#else\nint plain;\n#endif\n",
        )
        .unwrap();
        std::fs::write(d.join("a.c"), "#include \"h.h\"\n").unwrap();
        std::fs::write(d.join("b.c"), "#define FLAVOUR 1\n#include \"h.h\"\n").unwrap();

        share_headers_tuned(0, 0);
        let a = pp_file(&d.join("a.c"));
        let b = pp_file(&d.join("b.c"));
        let r = shelf_report().unwrap();
        stop_sharing();

        assert_eq!(a.trim(), "int plain;", "the plain branch");
        assert_eq!(b.trim(), "int flavoured;", "the shelf served the wrong branch");
        assert!(r.kept >= 1, "the header should have been shelved: {r:?}");
        assert_eq!(r.hits, 0, "a different macro state must not hit: {r:?}");
    }

    #[test]
    fn a_replay_of_a_matching_state_produces_the_same_tokens() {
        let _lock = SHELF_TESTS.lock().unwrap();
        let d = scratch("same");
        std::fs::write(
            d.join("h.h"),
            "#ifndef H\n#define H\n#define TWICE(x) ((x)+(x))\nint shared;\n#endif\n",
        )
        .unwrap();
        for u in ["a.c", "b.c"] {
            std::fs::write(d.join(u), "#include \"h.h\"\nint v = TWICE(2);\n").unwrap();
        }

        // Without the shelf first, so there is something to compare against.
        stop_sharing();
        let cold_a = pp_file(&d.join("a.c"));
        let cold_b = pp_file(&d.join("b.c"));
        share_headers_tuned(0, 0);
        let warm_a = pp_file(&d.join("a.c"));
        let warm_b = pp_file(&d.join("b.c"));
        let r = shelf_report().unwrap();
        stop_sharing();

        assert_eq!(cold_a, warm_a);
        assert_eq!(cold_b, warm_b, "the second unit is the one that was replayed");
        assert_eq!(r.hits, 1, "the second unit should have hit: {r:?}");
    }

    #[test]
    fn a_macro_the_include_expanded_is_still_in_the_key_after_a_replay() {
        // A replay that did not report the macros the include expanded would
        // leave them out of the published key, and a change to one of them
        // would then move no key at all - a missed change, which is the only
        // fatal outcome of the four.
        let _lock = SHELF_TESTS.lock().unwrap();
        let d = scratch("macros");
        std::fs::write(
            d.join("h.h"),
            "#ifndef H\n#define H\n#define SIZE 4\nint a[SIZE];\n#endif\n",
        )
        .unwrap();
        for u in ["a.c", "b.c"] {
            std::fs::write(d.join(u), "#include \"h.h\"\n").unwrap();
        }

        share_headers_tuned(0, 0);
        let mut src = Sources::default();
        let mut first = Pp::new();
        first.run(&d.join("a.c"), &mut src).unwrap();
        let mut src2 = Sources::default();
        let mut second = Pp::new();
        second.run(&d.join("b.c"), &mut src2).unwrap();
        let r = shelf_report().unwrap();
        stop_sharing();

        assert_eq!(r.hits, 1, "the second unit should have hit: {r:?}");
        let used: Vec<&str> = second.used_macros.iter().map(|(n, _)| n.as_str()).collect();
        assert!(used.contains(&"SIZE"), "a replay must report what it expanded: {used:?}");
        let tested: Vec<&str> =
            second.tested_macros.iter().map(|(n, _)| n.as_str()).collect();
        assert!(tested.contains(&"H"), "and what its conditionals asked: {tested:?}");
        assert_eq!(second.opened.len(), first.opened.len(), "and what it opened");
    }
}
