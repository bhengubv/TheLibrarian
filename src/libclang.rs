//! A unit's view, derived by **libclang in this process**.
//!
//! The third answer to "what does this unit use", beside
//! [`crate::interface::view`] (clang's AST written out as JSON and read back)
//! and [`crate::interface::own_parse`] (our own compiler's parse).
//!
//! # Why this exists at all
//!
//! [021](../experiments/021-derivation-phases/RESULT.md) and
//! [022](../experiments/022-linux-derivation/RESULT.md) measured that **70-86%
//! of a derivation is writing an AST out as JSON and reading it back**. That is
//! not the parse. It is the serialisation, and a route that walks the AST in
//! the process that built it does not pay it.
//!
//! [026](../experiments/026-native-extractor/RESULT.md) built that route as a
//! standalone C program on libclang's C API and measured it at **parity with
//! the JSON scheme on precision**: 31 of 34 patterns caught against the JSON
//! route's 30, with the same 0 missed. This module is that program, ported, so
//! the product can compute a key with it rather than a harness.
//!
//! # Why it ships beside the JSON route rather than replacing it
//!
//! Recorded in `docs/DECISIONS.md` and summarised here, because the code is
//! where the question gets asked again:
//!
//! - **It needs a shared library the JSON route does not.** `libclang.dll` is
//!   96 MB on this machine and `libclang.so` 125 MB. The JSON route needs only
//!   a clang driver, which a C build already has by definition.
//! - **It is the only unsafe code in this program.** A dynamically loaded C
//!   API cannot be anything else. The unsafety is confined to the `ffi` module
//!   below and the walk above it is ordinary Rust.
//! - **A route is part of the key.** `unit.scheme` and `unit.rules` go into
//!   every `Work`, so a catalogue holds entries from all three routes without
//!   any of them answering for another. That is what makes "beside" cost
//!   nothing: Plan 6 and VERDICT-5 both said this route would invalidate every
//!   catalogue entry, and that was true when there was one global
//!   `EXTRACTION_RULES`. The own-parse route established the per-route rules
//!   string, so it is no longer true, and the decision was taken on the code
//!   as it is rather than on the note.
//!
//! # What it does not do
//!
//! It does not share the compile's parse. A plugin would, and the plugin route
//! is closed on these toolchains for the reason
//! [026](../experiments/026-native-extractor/RESULT.md) records: AOSP's clang
//! exports no clang symbols, so an out-of-tree plugin cannot resolve against
//! the host. This route pays its own parse, which is exactly the cost 021's
//! and 022's figures already model.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::CStr;
use std::io;
use std::os::raw::{c_char, c_int, c_uint, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::catalogue::Catalogue;
use crate::identity::{hash_bytes, Identity, Work};
use crate::interface::{fingerprint, Headers, Keyed, Phases, Published, UnitView};
use crate::units::Toolchain;

/// The extraction rules of the libclang route.
///
/// A different walk over a different representation is a different answer to
/// the same question, so this route keeps its own key space. v1: the first
/// version that is in `src/` rather than in a harness.
const LIBCLANG_RULES: &str = "libclang-v1-cursor-subtree-typedef-tags-enum-constants";

/// The rules of a HEADER's surface, which is a different question from a
/// unit's key and therefore a key space of its own.
///
/// It covers what a dependent can see through a `#include`: the declarations
/// this header publishes, each rendered as the unit route renders it, AND the
/// preprocessor definitions it provides. The macros are the half that decides
/// whether this may ever be consulted by an index. `src/interface.rs` says why,
/// where it explains what the byte fingerprint covers:
///
///   A macro-only header changes - `src/uv-common.h` adjusting a buffer size,
///   which is a real libuv commit. [...] Covered, and this is the case that
///   rules out deriving the closure from `published`.
///
/// [066](../experiments/066-the-surface-per-header/RESULT.md) measured the
/// same thing from the other side: of the ten headers libuv's units read,
/// `uv/errno.h` and `uv/version.h` publish NOTHING through this route, being
/// nothing but macros - and two of 037's eleven shared-header commits touch
/// exactly those two.
///
/// What it does NOT cover is stated here rather than discovered later: a
/// pragma that changes layout without changing a declaration's rendering, and
/// anything a header does that is neither a declaration nor a definition. So
/// this surface is not yet a thing a fingerprint may consult, and nothing in
/// this file consults it. It is derivable, and what it is worth is 066's
/// measurement: 23.8x fewer derivations for the same declarations.
const HEADER_RULES: &str =
    "libclang-header-v1-published-declarations-and-macro-definitions";

/// The note kind for this route's fingerprint index.
///
/// A kind of its own, and not `interface`'s. A note says "the bytes this
/// unit's key was computed from have not moved" - it does not say WHICH
/// route computed that key, so one index shared between routes would serve
/// a JSON-derived key to answer a libclang question. The rules string keeps
/// the keys apart; this keeps the index apart.
///
/// The value comes from `Route::fingerprints` rather than being spelled
/// here, because `src/native.rs` had its own route-blind copy and honoured
/// none of this. One function maps a route to its index; this is the
/// libclang route asking for its own.
const FINGERPRINTS: &str = crate::native::Route::Libclang.fingerprints();

/// How deep a rendered subtree may go before the walk stops descending.
///
/// A cycle would hang rather than be wrong, and hanging is not better.
const MAX_DEPTH: i32 = 64;

// ---------------------------------------------------------------------- ffi

/// The C API, loaded at run time.
///
/// Loaded rather than linked, deliberately. Linking would make `libclang` a
/// build-time requirement of a program that works without it, and the error a
/// person gets would be a link failure on a machine that has no libclang
/// rather than a sentence saying so.
mod ffi {
    use std::os::raw::{c_char, c_double, c_int, c_longlong, c_uint, c_void};

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct CXString {
        pub data: *const c_void,
        pub private_flags: c_uint,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct CXCursor {
        pub kind: c_int,
        pub xdata: c_int,
        pub data: [*const c_void; 3],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct CXType {
        pub kind: c_int,
        pub data: [*mut c_void; 2],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct CXSourceLocation {
        pub ptr_data: [*const c_void; 2],
        pub int_data: c_uint,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct CXSourceRange {
        pub ptr_data: [*const c_void; 2],
        pub begin_int_data: c_uint,
        pub end_int_data: c_uint,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct CXToken {
        pub int_data: [c_uint; 4],
        pub ptr_data: *mut c_void,
    }

    pub type CXIndex = *mut c_void;
    pub type CXTranslationUnit = *mut c_void;
    pub type CXDiagnostic = *mut c_void;
    pub type CXEvalResult = *mut c_void;
    pub type CXFile = *mut c_void;

    pub type Visitor =
        extern "C" fn(cursor: CXCursor, parent: CXCursor, data: *mut c_void) -> c_int;
    pub type InclusionVisitor = extern "C" fn(
        file: CXFile,
        stack: *mut CXSourceLocation,
        len: c_uint,
        data: *mut c_void,
    );

    // Cursor kinds, type kinds, eval kinds and severities this walk names.
    // Read out of the installed `Index.h` and `CXDiagnostic.h` rather than
    // remembered: these are ABI, and a wrong constant is a silent wrong
    // answer.
    pub const CXCURSOR_ENUM_DECL: c_int = 5;
    pub const CXCURSOR_ENUM_CONSTANT_DECL: c_int = 7;
    pub const CXCURSOR_TYPEDEF_DECL: c_int = 20;
    pub const CXCURSOR_STRING_LITERAL: c_int = 109;
    /// A `#define`, which libclang reports only when asked to keep a
    /// preprocessing record. 501, read out of the installed `Index.h`
    /// (`CXCursor_MacroDefinition`, line 2284 of clang-r574158's copy) rather
    /// than remembered: these are ABI, and a wrong constant is a silent wrong
    /// answer.
    pub const CXCURSOR_MACRO_DEFINITION: c_int = 501;
    /// A use of a macro, and an `#include` line. 502 and 503 in the same
    /// header. Both appear ONLY with a preprocessing record, and neither is a
    /// declaration - which is why they have to be named here rather than left
    /// to fall through a walk that assumes everything it sees is one.
    pub const CXCURSOR_MACRO_EXPANSION: c_int = 502;
    pub const CXCURSOR_INCLUSION_DIRECTIVE: c_int = 503;
    pub const CXTYPE_INVALID: c_int = 0;
    pub const CXEVAL_INT: c_int = 1;
    pub const CXEVAL_FLOAT: c_int = 2;
    pub const CXEVAL_STR_LITERAL: c_int = 4;
    pub const CXDIAGNOSTIC_ERROR: c_int = 3;
    /// `CXTranslationUnit_DetailedPreprocessingRecord`, line 696 of the same
    /// header. Without it the preprocessor's own definitions are not in the
    /// tree at all, so a walk looking for them finds nothing and reports an
    /// empty answer rather than an error.
    pub const DETAILED_PREPROCESSING_RECORD: c_uint = 0x01;
    pub const CHILD_VISIT_BREAK: c_int = 0;
    pub const CHILD_VISIT_CONTINUE: c_int = 1;
    pub const CHILD_VISIT_RECURSE: c_int = 2;

    /// Every entry point this module calls, and nothing else.
    #[allow(non_snake_case)]
    pub struct Lib {
        /// The loaded library every pointer below points into.
        ///
        /// Held and never read, deliberately: it must outlive the
        /// function pointers, and it is never closed. Closing it while a
        /// `CXTranslationUnit` is alive would unmap the code that owns
        /// that translation unit, and a process that has asked libclang
        /// one question will ask it another.
        #[allow(dead_code)]
        pub handle: *mut c_void,
        pub clang_createIndex: extern "C" fn(c_int, c_int) -> CXIndex,
        pub clang_disposeIndex: extern "C" fn(CXIndex),
        pub clang_parseTranslationUnit: extern "C" fn(
            CXIndex,
            *const c_char,
            *const *const c_char,
            c_int,
            *mut c_void,
            c_uint,
            c_uint,
        ) -> CXTranslationUnit,
        pub clang_disposeTranslationUnit: extern "C" fn(CXTranslationUnit),
        pub clang_getNumDiagnostics: extern "C" fn(CXTranslationUnit) -> c_uint,
        pub clang_getDiagnostic: extern "C" fn(CXTranslationUnit, c_uint) -> CXDiagnostic,
        pub clang_getDiagnosticSeverity: extern "C" fn(CXDiagnostic) -> c_int,
        pub clang_formatDiagnostic: extern "C" fn(CXDiagnostic, c_uint) -> CXString,
        pub clang_disposeDiagnostic: extern "C" fn(CXDiagnostic),
        pub clang_getTranslationUnitCursor: extern "C" fn(CXTranslationUnit) -> CXCursor,
        pub clang_visitChildren: extern "C" fn(CXCursor, Visitor, *mut c_void) -> c_uint,
        pub clang_getCursorKind: extern "C" fn(CXCursor) -> c_int,
        pub clang_getCursorKindSpelling: extern "C" fn(c_int) -> CXString,
        pub clang_getCursorSpelling: extern "C" fn(CXCursor) -> CXString,
        pub clang_getCursorType: extern "C" fn(CXCursor) -> CXType,
        pub clang_getCanonicalType: extern "C" fn(CXType) -> CXType,
        pub clang_getTypeSpelling: extern "C" fn(CXType) -> CXString,
        pub clang_getArrayElementType: extern "C" fn(CXType) -> CXType,
        pub clang_Type_getSizeOf: extern "C" fn(CXType) -> c_longlong,
        pub clang_getTypedefDeclUnderlyingType: extern "C" fn(CXCursor) -> CXType,
        pub clang_getTypeDeclaration: extern "C" fn(CXType) -> CXCursor,
        pub clang_getCursorLocation: extern "C" fn(CXCursor) -> CXSourceLocation,
        pub clang_getFileLocation: extern "C" fn(
            CXSourceLocation,
            *mut CXFile,
            *mut c_uint,
            *mut c_uint,
            *mut c_uint,
        ),
        pub clang_getFileName: extern "C" fn(CXFile) -> CXString,
        pub clang_getCursorReferenced: extern "C" fn(CXCursor) -> CXCursor,
        pub clang_equalCursors: extern "C" fn(CXCursor, CXCursor) -> c_uint,
        pub clang_Cursor_isNull: extern "C" fn(CXCursor) -> c_int,
        pub clang_isExpression: extern "C" fn(c_int) -> c_uint,
        pub clang_Cursor_Evaluate: extern "C" fn(CXCursor) -> CXEvalResult,
        pub clang_EvalResult_getKind: extern "C" fn(CXEvalResult) -> c_int,
        pub clang_EvalResult_getAsLongLong: extern "C" fn(CXEvalResult) -> c_longlong,
        pub clang_EvalResult_getAsDouble: extern "C" fn(CXEvalResult) -> c_double,
        pub clang_EvalResult_getAsStr: extern "C" fn(CXEvalResult) -> *const c_char,
        pub clang_EvalResult_dispose: extern "C" fn(CXEvalResult),
        pub clang_Cursor_getTranslationUnit: extern "C" fn(CXCursor) -> CXTranslationUnit,
        pub clang_getCursorExtent: extern "C" fn(CXCursor) -> CXSourceRange,
        pub clang_tokenize:
            extern "C" fn(CXTranslationUnit, CXSourceRange, *mut *mut CXToken, *mut c_uint),
        pub clang_getTokenSpelling: extern "C" fn(CXTranslationUnit, CXToken) -> CXString,
        pub clang_disposeTokens: extern "C" fn(CXTranslationUnit, *mut CXToken, c_uint),
        pub clang_getCString: extern "C" fn(CXString) -> *const c_char,
        pub clang_disposeString: extern "C" fn(CXString),
        pub clang_getInclusions: extern "C" fn(CXTranslationUnit, InclusionVisitor, *mut c_void),
        pub clang_getClangVersion: extern "C" fn() -> CXString,
    }

    #[cfg(windows)]
    mod plat {
        use std::os::raw::{c_char, c_void};
        extern "system" {
            fn LoadLibraryA(name: *const c_char) -> *mut c_void;
            fn GetProcAddress(lib: *mut c_void, name: *const c_char) -> *mut c_void;
        }
        /// # Safety
        /// `name` must be a NUL-terminated byte string.
        pub unsafe fn open(name: &[u8]) -> *mut c_void {
            LoadLibraryA(name.as_ptr() as *const c_char)
        }
        /// # Safety
        /// `lib` must come from `open` and `name` must be NUL-terminated.
        pub unsafe fn sym(lib: *mut c_void, name: &[u8]) -> *mut c_void {
            GetProcAddress(lib, name.as_ptr() as *const c_char)
        }
        pub const NAMES: &[&[u8]] = &[b"libclang.dll\0"];
    }

    #[cfg(not(windows))]
    mod plat {
        use std::os::raw::{c_char, c_int, c_void};
        extern "C" {
            fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
            fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
        }
        const RTLD_NOW: c_int = 2;
        /// # Safety
        /// `name` must be a NUL-terminated byte string.
        pub unsafe fn open(name: &[u8]) -> *mut c_void {
            dlopen(name.as_ptr() as *const c_char, RTLD_NOW)
        }
        /// # Safety
        /// `lib` must come from `open` and `name` must be NUL-terminated.
        pub unsafe fn sym(lib: *mut c_void, name: &[u8]) -> *mut c_void {
            dlsym(lib, name.as_ptr() as *const c_char)
        }
        /// Unversioned first, because a toolchain that ships one ships the one
        /// it means; then the versions this project has actually seen.
        pub const NAMES: &[&[u8]] = &[
            b"libclang.so\0",
            b"libclang.so.21\0",
            b"libclang.so.20\0",
            b"libclang.so.19\0",
            b"libclang-21.so\0",
        ];
    }

    /// Where to look, in order: what the caller named, then the ordinary names.
    ///
    /// `LIBRARIAN_LIBCLANG` is read because a toolchain's libclang is not
    /// always on the loader's path - on this project's Windows machine it sits
    /// inside a Swift toolchain - and a program that cannot be told where to
    /// look is a program that only works on the machine it was written on.
    fn candidates() -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        if let Ok(named) = std::env::var("LIBRARIAN_LIBCLANG") {
            if !named.is_empty() {
                let mut b = named.into_bytes();
                b.push(0);
                out.push(b);
            }
        }
        for n in plat::NAMES {
            out.push(n.to_vec());
        }
        out
    }

    macro_rules! entry {
        ($handle:expr, $name:ident) => {{
            let sym = unsafe { plat::sym($handle, concat!(stringify!($name), "\0").as_bytes()) };
            if sym.is_null() {
                return Err(format!(
                    "the libclang that loaded exports no {}; it is not a \
                     complete libclang",
                    stringify!($name)
                ));
            }
            #[allow(clippy::missing_transmute_annotations)]
            unsafe {
                std::mem::transmute(sym)
            }
        }};
    }

    impl Lib {
        /// Load libclang, or say what was tried.
        pub fn load() -> Result<Lib, String> {
            let mut tried = Vec::new();
            for name in candidates() {
                let handle = unsafe { plat::open(&name) };
                if !handle.is_null() {
                    return Lib::bind(handle);
                }
                tried.push(
                    String::from_utf8_lossy(&name[..name.len() - 1]).to_string(),
                );
            }
            Err(format!(
                "no libclang could be loaded (tried {}); name one with \
                 LIBRARIAN_LIBCLANG",
                tried.join(", ")
            ))
        }

        #[allow(non_snake_case)]
        fn bind(handle: *mut c_void) -> Result<Lib, String> {
            Ok(Lib {
                handle,
                clang_createIndex: entry!(handle, clang_createIndex),
                clang_disposeIndex: entry!(handle, clang_disposeIndex),
                clang_parseTranslationUnit: entry!(handle, clang_parseTranslationUnit),
                clang_disposeTranslationUnit: entry!(handle, clang_disposeTranslationUnit),
                clang_getNumDiagnostics: entry!(handle, clang_getNumDiagnostics),
                clang_getDiagnostic: entry!(handle, clang_getDiagnostic),
                clang_getDiagnosticSeverity: entry!(handle, clang_getDiagnosticSeverity),
                clang_formatDiagnostic: entry!(handle, clang_formatDiagnostic),
                clang_disposeDiagnostic: entry!(handle, clang_disposeDiagnostic),
                clang_getTranslationUnitCursor: entry!(handle, clang_getTranslationUnitCursor),
                clang_visitChildren: entry!(handle, clang_visitChildren),
                clang_getCursorKind: entry!(handle, clang_getCursorKind),
                clang_getCursorKindSpelling: entry!(handle, clang_getCursorKindSpelling),
                clang_getCursorSpelling: entry!(handle, clang_getCursorSpelling),
                clang_getCursorType: entry!(handle, clang_getCursorType),
                clang_getCanonicalType: entry!(handle, clang_getCanonicalType),
                clang_getTypeSpelling: entry!(handle, clang_getTypeSpelling),
                clang_getArrayElementType: entry!(handle, clang_getArrayElementType),
                clang_Type_getSizeOf: entry!(handle, clang_Type_getSizeOf),
                clang_getTypedefDeclUnderlyingType: entry!(
                    handle,
                    clang_getTypedefDeclUnderlyingType
                ),
                clang_getTypeDeclaration: entry!(handle, clang_getTypeDeclaration),
                clang_getCursorLocation: entry!(handle, clang_getCursorLocation),
                clang_getFileLocation: entry!(handle, clang_getFileLocation),
                clang_getFileName: entry!(handle, clang_getFileName),
                clang_getCursorReferenced: entry!(handle, clang_getCursorReferenced),
                clang_equalCursors: entry!(handle, clang_equalCursors),
                clang_Cursor_isNull: entry!(handle, clang_Cursor_isNull),
                clang_isExpression: entry!(handle, clang_isExpression),
                clang_Cursor_Evaluate: entry!(handle, clang_Cursor_Evaluate),
                clang_EvalResult_getKind: entry!(handle, clang_EvalResult_getKind),
                clang_EvalResult_getAsLongLong: entry!(handle, clang_EvalResult_getAsLongLong),
                clang_EvalResult_getAsDouble: entry!(handle, clang_EvalResult_getAsDouble),
                clang_EvalResult_getAsStr: entry!(handle, clang_EvalResult_getAsStr),
                clang_EvalResult_dispose: entry!(handle, clang_EvalResult_dispose),
                clang_Cursor_getTranslationUnit: entry!(handle, clang_Cursor_getTranslationUnit),
                clang_getCursorExtent: entry!(handle, clang_getCursorExtent),
                clang_tokenize: entry!(handle, clang_tokenize),
                clang_getTokenSpelling: entry!(handle, clang_getTokenSpelling),
                clang_disposeTokens: entry!(handle, clang_disposeTokens),
                clang_getCString: entry!(handle, clang_getCString),
                clang_disposeString: entry!(handle, clang_disposeString),
                clang_getInclusions: entry!(handle, clang_getInclusions),
                clang_getClangVersion: entry!(handle, clang_getClangVersion),
            })
        }
    }
}

use ffi::{CXCursor, CXSourceLocation, CXString, Lib};

/// A `CXString`, read and disposed. Every string out of libclang goes through
/// here, because every one of them has to be disposed and a leak per cursor is
/// a leak per declaration per unit.
fn text(lib: &Lib, s: CXString) -> String {
    let p = (lib.clang_getCString)(s);
    let out = if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    };
    (lib.clang_disposeString)(s);
    out
}

/// "(anonymous at /path/to/file.h:12:9)" -> "(anonymous)".
///
/// An anonymous type's spelling carries its own source position, and a key
/// must not: the same declaration moved down a line would get a new identity
/// and every dependent would rebuild.
fn scrub_positions(s: &str) -> String {
    // Mark by mark, every occurrence of one before the next is looked for.
    //
    // NOT "whichever mark appears first in the list": the first port of this
    // restarted the list after each hit, so a spelling carrying BOTH marks had
    // its `(unnamed at ...)` left intact because `(anonymous at ...)` came
    // first in the array and the scan jumped past the one before it. The C
    // original loops over the marks on the outside for exactly this reason,
    // and the two-mark case in the tests below is what caught it.
    let mut cur = s.to_string();
    for mark in ["(anonymous at ", "(unnamed at "] {
        // "(anonymous at " -> keep "(anonymous"; "(unnamed at " -> "(unnamed".
        let keep = mark.len() - 4;
        let mut out = String::with_capacity(cur.len());
        let mut rest = cur.as_str();
        while let Some(at) = rest.find(mark) {
            let Some(close) = rest[at..].find(')') else { break };
            out.push_str(&rest[..at + keep]);
            rest = &rest[at + close..];
        }
        out.push_str(rest);
        cur = out;
    }
    cur
}

/// Every identifier-shaped word in a string.
///
/// A canonical type spelling is a string - "struct rect", "unsigned long" -
/// and the only thing in it to match on is a word. `interface.rs` splits
/// identifiers the same way and for the same reason.
fn add_words(out: &mut BTreeSet<String>, text: &str) {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.insert(String::from_utf8_lossy(&b[start..i]).into_owned());
        } else {
            i += 1;
        }
    }
}

// -------------------------------------------------------------- the renderer

/// What a declaration's subtree renders to, and every name it mentions.
struct Render<'a> {
    lib: &'a Lib,
    out: String,
    mentions: BTreeSet<String>,
    depth: i32,
}

extern "C" fn render_kid(cur: CXCursor, _parent: CXCursor, data: *mut c_void) -> c_int {
    let r = unsafe { &mut *(data as *mut Render) };
    r.depth += 1;
    render_subtree(cur, r);
    r.depth -= 1;
    ffi::CHILD_VISIT_CONTINUE
}

/// The whole subtree, bodies included.
///
/// Signatures alone missed four of 010's nine patterns - an inline body
/// changing, an inline body changing its result, a macro's value changing, and
/// a .c file's own body changing - for one reason: `interface.rs` renders a
/// declaration's ENTIRE subtree, and a signature is not a subtree. An inline
/// function in a header publishes its body because the body is inlined into
/// every caller; a macro is not a declaration at all, but its value lands in
/// the expanded body of whoever uses it.
fn render_subtree(cur: CXCursor, r: &mut Render) {
    if r.depth > MAX_DEPTH {
        return;
    }
    let lib = r.lib;
    let kind = (lib.clang_getCursorKind)(cur);

    r.out.push('(');
    // Exactly what the C program renders, including an empty spelling as
    // nothing. The first port wrote "?" for an empty one; it partitions
    // declarations identically, and gratuitously diverging from the
    // harness 026 measured is how two things stop being the same scheme.
    r.out
        .push_str(&text(lib, (lib.clang_getCursorKindSpelling)(kind)));
    let sp = text(lib, (lib.clang_getCursorSpelling)(cur));
    r.out.push_str(&sp);
    add_words(&mut r.mentions, &sp);

    let t = (lib.clang_getCanonicalType)((lib.clang_getCursorType)(cur));
    if t.kind != ffi::CXTYPE_INVALID {
        r.out.push(':');
        let raw = text(lib, (lib.clang_getTypeSpelling)(t));
        let scrubbed = scrub_positions(&raw);
        r.out.push_str(&scrubbed);
        add_words(&mut r.mentions, &scrubbed);
    }

    if (lib.clang_isExpression)(kind) != 0 {
        if has_wide_literal(lib, cur) {
            // The value, from the source, because libclang will not say.
            //
            // `clang_Cursor_Evaluate` ABORTS on a string literal that is not
            // one byte per character. Not `clang_EvalResult_getAsStr` - the
            // Evaluate call itself, measured in
            // [042](../experiments/042-the-libclang-scheme-on-windows/RESULT.md)
            // on a four-line translation unit. libclang says so in an
            // assertion of its own:
            //
            //   (isUnevaluated() || getCharByteWidth() == 1) &&
            //   "This function is used in places that assume strings use char"
            //
            // An asserts-enabled libclang aborts the process; a release build
            // does not, and reads a UTF-16 buffer as bytes instead, which is
            // worse, because a key would be built out of it. Linux never
            // reached this because POSIX headers have no wide literals and
            // `windows.h` is full of them.
            r.out.push('=');
            put_tokens(cur, r);
        } else {
            let ev = (lib.clang_Cursor_Evaluate)(cur);
            if !ev.is_null() {
                let ek = (lib.clang_EvalResult_getKind)(ev);
                if ek == ffi::CXEVAL_INT {
                    r.out
                        .push_str(&format!("={}", (lib.clang_EvalResult_getAsLongLong)(ev)));
                } else if ek == ffi::CXEVAL_FLOAT {
                    r.out
                        .push_str(&format!("={:?}", (lib.clang_EvalResult_getAsDouble)(ev)));
                } else if ek == ffi::CXEVAL_STR_LITERAL {
                    let p = (lib.clang_EvalResult_getAsStr)(ev);
                    if !p.is_null() {
                        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
                        r.out.push_str(&format!("=\"{s}\""));
                    }
                }
                (lib.clang_EvalResult_dispose)(ev);
            }
        }
    }

    // A reference by NAME, never by id: an id is an address and differs
    // between runs of identical input.
    let refd = (lib.clang_getCursorReferenced)(cur);
    if (lib.clang_Cursor_isNull)(refd) == 0 && (lib.clang_equalCursors)(refd, cur) == 0 {
        r.out.push_str("->");
        let rs = text(lib, (lib.clang_getCursorSpelling)(refd));
        r.out.push_str(&rs);
        add_words(&mut r.mentions, &rs);
    }

    (lib.clang_visitChildren)(cur, render_kid, r as *mut Render as *mut c_void);
    r.out.push(')');
}

/// The literal as the source spells it, used where libclang will not say.
///
/// A token's SPELLING is text, not a position: two identical literals in
/// different files spell the same. Inside a macro expansion the extent spells
/// the macro's NAME rather than its value, so a wide string macro whose value
/// changes reaches a unit the way `interface.rs` already makes every macro
/// reach one - through the name in the mentions set and the macro's own
/// published row.
fn put_tokens(cur: CXCursor, r: &mut Render) {
    let lib = r.lib;
    let tu = (lib.clang_Cursor_getTranslationUnit)(cur);
    if tu.is_null() {
        return;
    }
    let mut toks: *mut ffi::CXToken = std::ptr::null_mut();
    let mut n: c_uint = 0;
    (lib.clang_tokenize)(tu, (lib.clang_getCursorExtent)(cur), &mut toks, &mut n);
    if toks.is_null() {
        return;
    }
    for i in 0..n as isize {
        let tok = unsafe { *toks.offset(i) };
        let s = text(lib, (lib.clang_getTokenSpelling)(tu, tok));
        r.out.push_str(&s);
        add_words(&mut r.mentions, &s);
    }
    (lib.clang_disposeTokens)(tu, toks, n);
}

struct WideProbe<'a> {
    lib: &'a Lib,
    found: bool,
}

fn wide_literal(lib: &Lib, c: CXCursor) -> bool {
    if (lib.clang_getCursorKind)(c) != ffi::CXCURSOR_STRING_LITERAL {
        return false;
    }
    let t = (lib.clang_getCanonicalType)((lib.clang_getCursorType)(c));
    let et = (lib.clang_getArrayElementType)(t);
    // A negative size is libclang refusing to answer, and a literal whose
    // width cannot be established is exactly the one not to evaluate.
    (lib.clang_Type_getSizeOf)(et) != 1
}

extern "C" fn wide_probe(cur: CXCursor, _parent: CXCursor, data: *mut c_void) -> c_int {
    let p = unsafe { &mut *(data as *mut WideProbe) };
    if wide_literal(p.lib, cur) {
        p.found = true;
        return ffi::CHILD_VISIT_BREAK;
    }
    ffi::CHILD_VISIT_RECURSE
}

/// One `#define`, by the name it is spelled and the tokens that define it.
///
/// THE TOKENS, BECAUSE THERE IS NOTHING ELSE. A macro has no type, no AST
/// subtree and no value libclang will evaluate - it is text until somebody
/// expands it. `put_tokens` above reads tokens for the same reason, and the
/// first token of a definition's extent is the macro's own name, so what
/// defines it is everything after that. A function-like macro keeps its
/// parameter list, which is how `F(x)` stays distinct from `F`.
///
/// A definition with no tokens after its name is a macro defined as nothing,
/// and that is recorded as an empty body rather than dropped: defined-as-empty
/// and not defined at all are different things to a `#ifdef`.
fn macro_row(cur: CXCursor, w: &mut Walk) -> c_int {
    let Some((file, _)) = w.attribution(cur) else {
        // Not in the project: a compiler builtin, or the toolchain's own
        // headers, which declared environment stands for.
        return ffi::CHILD_VISIT_CONTINUE;
    };
    let lib = w.lib;
    let name = text(lib, (lib.clang_getCursorSpelling)(cur));
    if name.is_empty() {
        return ffi::CHILD_VISIT_CONTINUE;
    }
    let tu = (lib.clang_Cursor_getTranslationUnit)(cur);
    if tu.is_null() {
        return ffi::CHILD_VISIT_CONTINUE;
    }
    let mut toks: *mut ffi::CXToken = std::ptr::null_mut();
    let mut n: c_uint = 0;
    (lib.clang_tokenize)(tu, (lib.clang_getCursorExtent)(cur), &mut toks, &mut n);
    let mut body = String::new();
    if !toks.is_null() {
        let list = unsafe { std::slice::from_raw_parts(toks, n as usize) };
        for tok in list.iter().skip(1) {
            if !body.is_empty() {
                body.push(' ');
            }
            body.push_str(&text(lib, (lib.clang_getTokenSpelling)(tu, *tok)));
        }
        (lib.clang_disposeTokens)(tu, toks, n);
    }
    let key = within(&w.root.clone(), Some(&file));
    w.macros.entry(key).or_default().insert(name, body);
    ffi::CHILD_VISIT_CONTINUE
}

fn has_wide_literal(lib: &Lib, cur: CXCursor) -> bool {
    if wide_literal(lib, cur) {
        return true;
    }
    let mut p = WideProbe { lib, found: false };
    (lib.clang_visitChildren)(cur, wide_probe, &mut p as *mut WideProbe as *mut c_void);
    p.found
}

// ----------------------------------------------------------------- the owners

/// Which anonymous tags a typedef names, **by the compiler's own say**.
///
/// `typedef union { ... } uv_cond_t;` is two declarations: an unnamed
/// `UnionDecl` and the `TypedefDecl` that names it. Pairing them by POSITION
/// would be a parser of our own, which is principle 4's mistake. The JSON
/// scheme reads clang's `ownedTagDecl`; here it is `clang_getTypeDeclaration`
/// on the typedef's underlying type, which is the same statement from the same
/// source.
struct Owners<'a> {
    lib: &'a Lib,
    /// The tag cursor and the name its typedef gives it. A list rather than a
    /// map because a `CXCursor` is three opaque pointers with no ordering and
    /// `clang_equalCursors` is the only way to compare two.
    pairs: Vec<(CXCursor, String)>,
}

impl Owners<'_> {
    fn find(&self, tag: CXCursor) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(c, _)| (self.lib.clang_equalCursors)(*c, tag) != 0)
            .map(|(_, n)| n.as_str())
    }
}

extern "C" fn collect_owners(cur: CXCursor, _parent: CXCursor, data: *mut c_void) -> c_int {
    let o = unsafe { &mut *(data as *mut Owners) };
    let lib = o.lib;
    if (lib.clang_getCursorKind)(cur) != ffi::CXCURSOR_TYPEDEF_DECL {
        return ffi::CHILD_VISIT_CONTINUE;
    }
    let name = text(lib, (lib.clang_getCursorSpelling)(cur));
    if !name.is_empty() {
        let under = (lib.clang_getTypedefDeclUnderlyingType)(cur);
        let tag = (lib.clang_getTypeDeclaration)(under);
        if (lib.clang_Cursor_isNull)(tag) == 0 {
            let tag_name = text(lib, (lib.clang_getCursorSpelling)(tag));
            if tag_name.is_empty() {
                // No name of its own, so the typedef's name is the only one a
                // unit could cite it by.
                o.pairs.push((tag, name));
            }
        }
    }
    ffi::CHILD_VISIT_CONTINUE
}

struct Enumerators<'a> {
    lib: &'a Lib,
    out: BTreeSet<String>,
}

extern "C" fn collect_enumerators(cur: CXCursor, _parent: CXCursor, data: *mut c_void) -> c_int {
    let e = unsafe { &mut *(data as *mut Enumerators) };
    if (e.lib.clang_getCursorKind)(cur) == ffi::CXCURSOR_ENUM_CONSTANT_DECL {
        let n = text(e.lib, (e.lib.clang_getCursorSpelling)(cur));
        if !n.is_empty() {
            e.out.insert(n);
        }
    }
    ffi::CHILD_VISIT_CONTINUE
}

/// Every name a unit could write to reach this declaration.
///
/// Empty means uncitable, which is a REFUSAL rather than a declaration quietly
/// left out of everybody's key - one nobody can cite is one nobody can be
/// excluded from, and that is a silent wrong answer waiting.
///
/// An enum is reached through its CONSTANTS and essentially never through its
/// tag: a unit writes `UV_HANDLE_CLOSING`, and the enum's own name appears
/// nowhere in it. 017 found that as a shipped silent failure - the enum was
/// published, nobody cited it, and changing a constant moved no key while the
/// object bytes changed.
fn publish_names(lib: &Lib, cur: CXCursor, owners: &Owners) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let name = text(lib, (lib.clang_getCursorSpelling)(cur));
    if !name.is_empty() {
        out.insert(name);
    } else if let Some(owner) = owners.find(cur) {
        out.insert(owner.to_string());
    }
    if (lib.clang_getCursorKind)(cur) == ffi::CXCURSOR_ENUM_DECL {
        let mut e = Enumerators {
            lib,
            out: BTreeSet::new(),
        };
        (lib.clang_visitChildren)(
            cur,
            collect_enumerators,
            &mut e as *mut Enumerators as *mut c_void,
        );
        out.extend(e.out);
    }
    out
}

// ------------------------------------------------------------------- the walk

/// One declaration, folded over its redeclarations.
#[derive(Default)]
struct Decl {
    render: String,
    mentions: BTreeSet<String>,
    file: Option<PathBuf>,
}

struct Walk<'a> {
    lib: &'a Lib,
    /// The project root, CANONICALISED.
    root: PathBuf,
    /// The unit's own path, canonicalised.
    unit: PathBuf,
    /// Every file name libclang has reported, canonicalised once.
    ///
    /// THE PREFIX TEST HAS TO COMPARE LIKE WITH LIKE, and the first
    /// version of this did not. It matched libclang's file names, which
    /// are whatever the command line spelled, against a root from
    /// `canonicalize()` - and on Windows that root begins with a verbatim
    /// prefix, which no reported name ever starts with. Every declaration would
    /// have been attributed to the toolchain, the unit would have
    /// published nothing and hashed nothing, and the key would have been
    /// a constant: the same identity for every unit in the project, with
    /// no error anywhere. `interface.rs` resolves both sides and caches
    /// the result for the same reason.
    resolved: HashMap<String, Option<PathBuf>>,
    owners: &'a Owners<'a>,
    /// Header declarations, by published name.
    published: BTreeMap<String, Decl>,
    /// The unit's own declarations, in document order, hashed as one.
    own_stream: String,
    own_names: BTreeSet<String>,
    /// The first uncitable declaration, which is a refusal.
    refused: Option<String>,
    anon: usize,
    /// Preprocessor definitions, by project file and then by name.
    ///
    /// Empty unless the parse kept a preprocessing record, which only a
    /// header surface asks for - so a unit's view is exactly the view it
    /// always was.
    macros: BTreeMap<String, BTreeMap<String, String>>,
    /// Is the file being parsed a HEADER being asked about itself?
    ///
    /// A unit's own declarations are published to nobody and are hashed
    /// wholesale into its identity - there is nothing for a dependent to cite.
    /// A header asked about itself is the opposite case: its declarations are
    /// exactly what dependents cite, so they have to publish under their
    /// names. One flag, read in one place, rather than a second walk.
    header: bool,
}

impl Walk<'_> {
    /// Where a cursor is, and whether that is the unit itself.
    ///
    /// `None` means "not in this project": a compiler builtin with no
    /// file at all, or one of the toolchain's own headers, which declared
    /// environment stands for.
    fn attribution(&mut self, cur: CXCursor) -> Option<(PathBuf, bool)> {
        let lib = self.lib;
        let loc = (lib.clang_getCursorLocation)(cur);
        let mut file: ffi::CXFile = std::ptr::null_mut();
        let mut line: c_uint = 0;
        let mut col: c_uint = 0;
        let mut off: c_uint = 0;
        (lib.clang_getFileLocation)(loc, &mut file, &mut line, &mut col, &mut off);
        if file.is_null() {
            return None;
        }
        let name = text(lib, (lib.clang_getFileName)(file));
        if name.is_empty() {
            return None;
        }
        let full = match self.resolved.get(&name) {
            Some(p) => p.clone(),
            None => {
                let p = Path::new(&name).canonicalize().ok();
                self.resolved.insert(name.clone(), p.clone());
                p
            }
        }?;
        if !full.starts_with(&self.root) {
            return None;
        }
        // In header mode nothing is "the unit": the file being parsed is being
        // asked what it publishes.
        let is_unit = !self.header && full == self.unit;
        Some((full, is_unit))
    }
}

extern "C" fn top(cur: CXCursor, _parent: CXCursor, data: *mut c_void) -> c_int {
    let w = unsafe { &mut *(data as *mut Walk) };
    // THE PREPROCESSOR'S OWN CURSORS, WHICH ARE NOT DECLARATIONS.
    //
    // All three appear only when the parse kept a preprocessing record, which
    // a unit's view does not ask for - so none of this can fire on the unit
    // path and a unit's key is the key it always was.
    //
    // MEASURED, AND IT IS WHY THE LAST TWO ARE NAMED HERE: with the record on
    // and only the definition handled, the other two fell through to the
    // declaration path and were PUBLISHED as declarations. `uv/errno.h`'s
    // surface came back with rows called `EDOM`, `__linux__` and `errno.h` -
    // a macro this header tests for, a predefined macro, and a file name -
    // and because their renders carry extents, the same header derived
    // through two different parses disagreed:
    //
    //   via src/unix/internal.h   include/uv/errno.h  7052ed8dcf20
    //   on its own                include/uv/errno.h  418e8d05dec0
    //
    // A header's surface that depends on who parsed it is not a property of
    // the header, which is the one thing this whole mechanism rests on.
    //
    // A `#define` is collected as itself. An expansion is a USE, and what a
    // header publishes is the definition, not the uses it makes. An
    // `#include` line is covered by the included file's own surface.
    let kind = (w.lib.clang_getCursorKind)(cur);
    if kind == ffi::CXCURSOR_MACRO_DEFINITION {
        return macro_row(cur, w);
    }
    if kind == ffi::CXCURSOR_MACRO_EXPANSION || kind == ffi::CXCURSOR_INCLUSION_DIRECTIVE {
        return ffi::CHILD_VISIT_CONTINUE;
    }
    let Some((file, is_unit)) = w.attribution(cur) else {
        return ffi::CHILD_VISIT_CONTINUE;
    };
    let lib = w.lib;

    // THE UNIT'S OWN DECLARATIONS NEED NO NAME, AND THAT IS NOT A SHORTCUT.
    //
    // `interface.rs` puts them straight into one `own_stream` and never calls
    // `publish_names` on them. A declaration in the .c file is published to
    // nobody - it is hashed wholesale into the unit's own identity - so there
    // is nothing for a dependent to cite and nothing to be excluded from. Only
    // HEADER declarations have to be nameable.
    //
    // 026's port applied the naming requirement to everything and libuv
    // refused 5 units over a bare `_Static_assert` in a .c file.
    let names = if is_unit {
        BTreeSet::new()
    } else {
        let n = publish_names(lib, cur, w.owners);
        if n.is_empty() {
            w.anon += 1;
            if w.refused.is_none() {
                let k = text(lib, (lib.clang_getCursorKindSpelling)((lib.clang_getCursorKind)(cur)));
                w.refused = Some(format!(
                    "an unnamed {} in a header publishes no name a unit could cite",
                    if k.is_empty() { "declaration".to_string() } else { k }
                ));
            }
            return ffi::CHILD_VISIT_CONTINUE;
        }
        n
    };

    let mut r = Render {
        lib,
        out: String::new(),
        mentions: BTreeSet::new(),
        depth: 0,
    };
    render_subtree(cur, &mut r);

    if is_unit {
        w.own_stream.push_str(&r.out);
        w.own_names.extend(r.mentions);
        return ffi::CHILD_VISIT_CONTINUE;
    }

    // FOLD REDECLARATIONS OF ONE NAME, in document order.
    //
    // `struct uv_write_s;` and its later full definition are two declarations
    // of one name, and libuv's headers are full of that shape. A row per
    // cursor made the consistency gate report 70 of 679 names as rendering two
    // ways - not because units disagreed, but because every unit produced both
    // the forward declaration and the definition.
    //
    // Then the same body is folded under EVERY name, which is what
    // `interface.rs` does: `cond_t` gets the tag's body and then the typedef's;
    // every constant of a flag enum gets the whole enum. Imprecise in the
    // direction that costs a rebuild, which is the trade the use-set already
    // makes.
    for name in names {
        let d = w.published.entry(name).or_default();
        if d.file.is_none() {
            d.file = Some(file.clone());
        }
        d.render.push_str(&r.out);
        d.mentions.extend(r.mentions.iter().cloned());
    }
    ffi::CHILD_VISIT_CONTINUE
}

// -------------------------------------------------------------- what it reads

struct Inclusions<'a> {
    lib: &'a Lib,
    /// Canonicalised, like the walk's, and for the same reason.
    root: PathBuf,
    out: BTreeSet<String>,
}

extern "C" fn include_seen(
    file: ffi::CXFile,
    _stack: *mut CXSourceLocation,
    _len: c_uint,
    data: *mut c_void,
) {
    let inc = unsafe { &mut *(data as *mut Inclusions) };
    if file.is_null() {
        return;
    }
    let name = text(inc.lib, (inc.lib.clang_getFileName)(file));
    let Ok(full) = Path::new(&name).canonicalize() else {
        return;
    };
    if let Ok(rest) = full.strip_prefix(&inc.root) {
        let r = rel(rest);
        if !r.is_empty() {
            inc.out.insert(r);
        }
    }
}

/// The arguments handed to libclang: the ones the build gave, minus anything
/// that names a file to write, plus the directory holding clang's own headers.
///
/// This route writes nothing: it asks the parse for its inclusions instead of
/// asking the driver for a depfile. A stale `-o` or `-MF` left in would have
/// us writing into somebody else's build directory, which is the reason
/// `interface.rs::own_parse` strips the same four flags.
///
/// `resource` is passed in rather than looked up here so that a test can say
/// what was found without a clang on the machine deciding the answer.
fn parse_flags(toolchain: &Toolchain, resource: Option<&Path>) -> Vec<String> {
    let mut flags: Vec<String> = Vec::with_capacity(toolchain.flags.len());
    let mut i = 0;
    while i < toolchain.flags.len() {
        let f = toolchain.flags[i].as_str();
        if matches!(f, "-o" | "-MF" | "-MT" | "-MQ") {
            i += 2; // the flag and the path it names
            continue;
        }
        if !f.is_empty() && f != "-c" {
            flags.push(f.to_string());
        }
        i += 1;
    }
    // Clang takes the LAST resource directory it is given, so a build that
    // named one has decided this and ours would silently override it.
    let told = flags.iter().any(|f| f.starts_with("-resource-dir"));
    if let (Some(dir), false) = (resource, told) {
        flags.push(format!("-resource-dir={}", dir.display()));
    }
    flags
}

/// WHERE CLANG KEEPS ITS OWN HEADERS, FOR A libclang NOBODY EXECUTED.
///
/// A clang that runs as a program finds `stddef.h`, `stdarg.h` and the rest of
/// its builtins relative to its own executable. A libclang that was *loaded*
/// has no executable of its own, so it works the path out from the program
/// that loaded it - `librarian` - and looks for them beside that. They are not
/// there, and the parse fails on the first `#include <stddef.h>`, which in C
/// is nearly the first line of nearly every unit.
///
/// That is not a theory. 037 ran with `DERIVE=libclang` against 100 commits of
/// libuv on 2026-11-23, with the 125 MB library loaded and named in the run's
/// own output, and **all 100 commits were skipped** with
/// `fatal error: 'stddef.h' file not found`. The harness then refused to
/// publish a figure - *no commit produced both numbers, so there is nothing to
/// compare and this is not a measurement* - which is the one part of that run
/// that worked as designed.
///
/// Three places are asked, in this order, and the order is the point:
///
/// 1. `LIBRARIAN_CLANG_RESOURCE_DIR`, for a machine where neither of the
///    other two is right. A program that cannot be told is a program that
///    works on one machine.
/// 2. Beside the library the loader was told to use. This costs nothing and
///    needs no process: a toolchain that ships `lib/libclang.so` ships
///    `lib/clang/<version>/include` next to it, which is where AOSP's
///    prebuilt keeps the headers that run could not find.
/// 3. The driver's own answer, `cc -print-resource-dir`. Correct by
///    definition and the only one that survives a layout nobody predicted,
///    but it spends a process, so it is last and memoised - a cost
///    measurement must not pay for this once per unit.
///
/// `None` means the question could not be answered, and then the parse fails
/// with libclang's own diagnostic rather than with a guess made here.
fn resource_dir(cc: &str) -> Option<PathBuf> {
    static SEEN: OnceLock<Mutex<BTreeMap<String, Option<PathBuf>>>> = OnceLock::new();
    let named = std::env::var("LIBRARIAN_LIBCLANG").unwrap_or_default();
    let key = format!("{cc}\n{named}");
    let cache = SEEN.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(hit) = map.get(&key) {
            return hit.clone();
        }
    }
    let found = find_resource_dir(cc, &named);
    if let Ok(mut map) = cache.lock() {
        map.insert(key, found.clone());
    }
    found
}

/// A directory is clang's resource directory if the builtins are in it. The
/// check is for the header the failing run named, so what is tested here is
/// the thing that failed rather than a directory's shape.
fn holds_builtins(dir: &Path) -> bool {
    dir.join("include/stddef.h").is_file()
}

fn find_resource_dir(cc: &str, named_library: &str) -> Option<PathBuf> {
    if let Ok(told) = std::env::var("LIBRARIAN_CLANG_RESOURCE_DIR") {
        let dir = PathBuf::from(told);
        if holds_builtins(&dir) {
            return Some(dir);
        }
    }

    // Beside the library, in the two layouts a clang installation uses.
    if !named_library.is_empty() {
        if let Some(libdir) = Path::new(named_library).parent() {
            let mut roots = vec![libdir.to_path_buf()];
            if let Some(prefix) = libdir.parent() {
                roots.push(prefix.join("lib"));
                roots.push(prefix.join("lib64"));
            }
            let mut best: Option<(u64, PathBuf)> = None;
            for root in roots {
                let Ok(entries) = std::fs::read_dir(root.join("clang")) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let dir = entry.path();
                    if !holds_builtins(&dir) {
                        continue;
                    }
                    // A toolchain can keep several releases side by side.
                    // Highest wins, read as a number: "9" sorts above "21"
                    // as text and that would pick the oldest.
                    let major = dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .and_then(|n| n.split('.').next())
                        .and_then(|n| n.parse::<u64>().ok())
                        .unwrap_or(0);
                    let better = match &best {
                        Some((m, _)) => major >= *m,
                        None => true,
                    };
                    if better {
                        best = Some((major, dir));
                    }
                }
            }
            if let Some((_, dir)) = best {
                return Some(dir);
            }
        }
    }

    // The driver's own answer. One process, memoised by the caller.
    let out = std::process::Command::new(cc)
        .arg("-print-resource-dir")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let dir = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim().to_string());
    if dir.as_os_str().is_empty() || !holds_builtins(&dir) {
        return None;
    }
    Some(dir)
}

// ------------------------------------------------------------------ the route

/// Extract one unit's view with libclang, in this process.
///
/// The same `UnitView` the JSON route produces, from the same compiler's AST,
/// without the AST ever being written down. `reads` comes from
/// `clang_getInclusions` rather than from a depfile, so this route runs **one**
/// parse and no second process at all - where the JSON route runs a compiler
/// and reads tens of megabytes back.
/// One open translation unit, and the toolchain facts the key needs from it.
struct Open {
    index: ffi::CXIndex,
    tu: ffi::CXTranslationUnit,
    /// Which builtin headers this parse read, for the key to record.
    resource: Option<PathBuf>,
    /// What the parse itself cost.
    micros: u128,
}

/// Open one translation unit, the one way this route opens them.
///
/// DECLARED ONCE because there are two callers now - a unit's view and a
/// header's surface - and the flags, the resource directory and the refusal
/// on a parse error are exactly the things that must not differ between them.
/// A header surface derived under different flags from the unit that reads it
/// would disagree with it for a reason that has nothing to do with the header.
///
/// `options` is libclang's parse option word: 0 for a unit, and
/// `DETAILED_PREPROCESSING_RECORD` for a surface, which is the only way the
/// preprocessor's own definitions appear in the tree at all. A unit's view
/// passes 0 and so is byte-for-byte the parse it always was.
fn open_tu(
    lib: &Lib,
    source: &Path,
    toolchain: &Toolchain,
    options: c_uint,
) -> io::Result<Open> {
    let start = Instant::now();
    // HELD, because it is needed twice: the parse is told where the builtin
    // headers are, and the key has to say which ones they were.
    let resource = resource_dir(&toolchain.cc);
    let flags = parse_flags(toolchain, resource.as_deref());
    let args: Vec<std::ffi::CString> = flags
        .iter()
        .map(|f| std::ffi::CString::new(f.as_str()).unwrap_or_default())
        .collect();
    let argv: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
    // THE PATH GIVEN TO LIBCLANG IS THE ONE THE BUILD GAVE US, not the
    // canonicalised one. On Windows `canonicalize()` returns a verbatim
    // path - the one with the backslash-question-mark prefix - and that is
    // not a path every consumer accepts. `interface.rs` hands the compiler
    // `source` for the same reason.
    let unit_c = std::ffi::CString::new(rel(source))
        .map_err(|_| io::Error::other("the unit's path contains a NUL"))?;

    let index = (lib.clang_createIndex)(0, 0);
    if index.is_null() {
        return Err(io::Error::other("clang_createIndex returned nothing"));
    }
    let tu = (lib.clang_parseTranslationUnit)(
        index,
        unit_c.as_ptr(),
        argv.as_ptr(),
        argv.len() as c_int,
        std::ptr::null_mut(),
        0,
        options,
    );
    if tu.is_null() {
        (lib.clang_disposeIndex)(index);
        return Err(io::Error::other(format!(
            "libclang would not parse {}",
            source.display()
        )));
    }
    let micros = start.elapsed().as_micros();

    // UNKNOWN IS NEVER "UNCHANGED". A parse with errors publishes a shorter
    // list, and every comparison built on it would be wrong in the direction
    // that ships. 003 reported a PASS for an input that never compiled by
    // looking for an output file instead of a status.
    let n = (lib.clang_getNumDiagnostics)(tu);
    let mut errors = 0usize;
    let mut first = String::new();
    for i in 0..n {
        let d = (lib.clang_getDiagnostic)(tu, i);
        if (lib.clang_getDiagnosticSeverity)(d) >= ffi::CXDIAGNOSTIC_ERROR {
            if errors == 0 {
                first = text(lib, (lib.clang_formatDiagnostic)(d, 0));
            }
            errors += 1;
        }
        (lib.clang_disposeDiagnostic)(d);
    }
    if errors > 0 {
        (lib.clang_disposeTranslationUnit)(tu);
        (lib.clang_disposeIndex)(index);
        return Err(io::Error::other(format!(
            "{} error(s) parsing {}: {}",
            errors,
            source.display(),
            first.chars().take(160).collect::<String>()
        )));
    }
    Ok(Open {
        index,
        tu,
        resource,
        micros,
    })
}


/// The facts a unit's key is built from, in one place.
///
/// Extracted from [`view`] when [`rebuild_key`] needed to produce the SAME
/// canonical from per-header surfaces. A second copy of this list would agree
/// with the first until somebody added a fact to one of them, and the symptom
/// would be a cache that serves a stale object only on the cheap path.
fn unit_work(
    source: &Path,
    toolchain: &Toolchain,
    own: &Identity,
    uses: &[(String, Identity)],
    parser: &str,
    resource: Option<&Path>,
    machine: Option<Identity>,
) -> Work {
    let mut work = Work::new(format!("{} -c {}", toolchain.cc, rel(source)));
    work.input(format!("{} (declarations)", rel(source)), own.clone());
    for (name, identity) in uses {
        work.cites(name.clone(), identity.clone());
    }
    work.environment("unit.scheme", "libclang");
    work.environment("unit.rules", LIBCLANG_RULES);
    work.environment("cc", toolchain.cc.clone());
    work.environment("cc.version", toolchain.version());
    work.environment("cc.flags", toolchain.flags.join(" "));
    // Which libclang answered. A different libclang is a different AST, and
    // this route's key is over an AST rather than over bytes.
    work.environment("key.parser", parser.to_string());
    // AND UNDER WHICH BUILTIN HEADERS. `-resource-dir=` decides which
    // `stddef.h`, `stdarg.h` and `limits.h` this parse reads, so it can change
    // the AST the key is computed over - ambient state, and
    // `src/cc/sysinclude.sh` states the rule: a toolchain path that affects
    // the result is a fact in the key.
    work.environment(
        "key.resource-dir",
        match resource {
            Some(d) => d.display().to_string().replace('\\', "/"),
            None => "none, so libclang works it out from this executable".to_string(),
        },
    );
    if let Some(m) = machine {
        work.machine(m);
    }
    work
}

pub fn view(
    source: &Path,
    toolchain: &Toolchain,
    project_root: &Path,
    machine: Option<Identity>,
) -> io::Result<UnitView> {
    let start = Instant::now();
    let lib = Lib::load().map_err(io::Error::other)?;
    let project = project_root.canonicalize()?;
    let unit = source.canonicalize()?;

    // THE ONE WAY THIS ROUTE OPENS A TRANSLATION UNIT, with the flags, the
    // builtin-header directory and the refusal on a parse error all in
    // `open_tu` - because a header's surface is now derived through the same
    // function, and those are precisely the things that must not differ
    // between the two. `0` is the option word a unit has always been parsed
    // with; a surface adds the preprocessing record and nothing else.
    let opened = open_tu(&lib, source, toolchain, 0)?;
    let index = opened.index;
    let tu = opened.tu;
    let resource = opened.resource;
    // The parse, now timed inside `open_tu` rather than from this function's
    // first line, so it no longer includes loading libclang and resolving two
    // paths. A reported phase, never part of a key.
    let parsed = opened.micros;

    let walk_start = Instant::now();
    let cursor = (lib.clang_getTranslationUnitCursor)(tu);

    // Owners first: a declaration's names can depend on a typedef that appears
    // after it, so the relation has to be known before anything is published.
    let mut owners = Owners {
        lib: &lib,
        pairs: Vec::new(),
    };
    (lib.clang_visitChildren)(
        cursor,
        collect_owners,
        &mut owners as *mut Owners as *mut c_void,
    );

    let mut walk = Walk {
        lib: &lib,
        root: project.clone(),
        unit: unit.clone(),
        resolved: HashMap::new(),
        owners: &owners,
        published: BTreeMap::new(),
        own_stream: String::new(),
        own_names: BTreeSet::new(),
        refused: None,
        anon: 0,
        // A unit's parse keeps no preprocessing record, so nothing can land
        // here. Empty, and not optional: a field that may be absent is a
        // field somebody forgets.
        macros: BTreeMap::new(),
        // A unit, so its own declarations are published to nobody.
        header: false,
    };
    (lib.clang_visitChildren)(cursor, top, &mut walk as *mut Walk as *mut c_void);

    let mut inclusions = Inclusions {
        lib: &lib,
        root: project.clone(),
        out: BTreeSet::new(),
    };
    (lib.clang_getInclusions)(
        tu,
        include_seen,
        &mut inclusions as *mut Inclusions as *mut c_void,
    );

    let version = text(&lib, (lib.clang_getClangVersion)());

    (lib.clang_disposeTranslationUnit)(tu);
    (lib.clang_disposeIndex)(index);

    if let Some(why) = walk.refused {
        return Err(io::Error::other(format!(
            "{} in {}, so it cannot be keyed precisely ({} in all)",
            why,
            source.display(),
            walk.anon
        )));
    }

    // A WALK THAT SAW NOTHING IS A CONSTANT KEY, AND A CONSTANT KEY
    // RECOGNISES EVERYTHING. If neither the unit's own declarations nor
    // any project header's reached this walk, every unit in the project
    // would hash to the same identity and the catalogue would serve the
    // first object it ever saw for all of them - with no error anywhere.
    //
    // That is not a hypothetical: it is exactly what a root resolved one
    // way and a file name resolved another produces, and it is why this
    // refuses rather than returns. Unknown is never "unchanged".
    if walk.own_stream.is_empty() && walk.published.is_empty() {
        return Err(io::Error::other(format!(
            "the walk found no declaration of {} inside {} - either the \n             unit is empty or the project root is not where this unit is, \n             and a key over nothing would recognise everything",
            source.display(),
            project.display()
        )));
    }

    // Each published declaration gets its own identity, over the rules, the
    // name and the render. The rules are in the stream and not only in the
    // Work, because a declaration's identity is quoted on its own in
    // `published_consistently` and in the catalogue.
    let published: BTreeMap<String, Published> = walk
        .published
        .iter()
        .map(|(name, d)| {
            let mut stream = String::from(LIBCLANG_RULES);
            stream.push('\n');
            stream.push_str(name);
            stream.push('\n');
            stream.push_str(&d.render);
            (
                name.clone(),
                Published {
                    name: name.clone(),
                    file: within(&project, d.file.as_deref()),
                    identity: hash_bytes(stream.as_bytes()),
                    mentions: d.mentions.clone(),
                },
            )
        })
        .collect();

    // THE SHARED CLOSURE. Written out here and in `interface::view` until a
    // third caller wanted it - a key rebuilt from per-header surfaces - and
    // three copies of a transitive closure is three chances for one to stop
    // closing.
    let used = crate::interface::close_use_set(&walk.own_names, &published);

    let own = hash_bytes(walk.own_stream.as_bytes());
    let uses: Vec<(String, Identity)> = used
        .iter()
        .map(|n| (n.clone(), published[n].identity.clone()))
        .collect();

    // THE KEY, BUILT IN ONE PLACE. `rebuild_key` has to produce a
    // byte-identical canonical from per-header surfaces instead of from this
    // parse, and two hand-written copies of a fact list agree until one of
    // them is edited.
    let work = unit_work(
        source,
        toolchain,
        &own,
        &uses,
        &version,
        resource.as_deref(),
        machine,
    );

    let walk_us = walk_start.elapsed().as_micros();
    Ok(UnitView {
        source: source.to_path_buf(),
        own,
        // WHAT A REBUILD WITHOUT A PARSE NEEDS. Not the names that were used,
        // which is `uses`, but every name this unit's own declarations write -
        // because the next build has to close the set again against the NEW
        // surfaces, and a header can newly publish a name this unit was
        // already writing.
        own_names: walk.own_names.clone(),
        reads: inclusions.out.into_iter().collect(),
        uses,
        published,
        identity: work.identity(),
        canonical: work.canonical(),
        // Nothing crossed a process boundary, which is the whole point of this
        // route. 026 measured the JSON route at 8-40 MB per unit.
        dump_bytes: 0,
        micros: start.elapsed().as_micros(),
        phases: Phases {
            // The parse, which here is libclang's and not a child process's.
            dump: parsed,
            // No serialised AST to read back. This is the 70-86% that 021 and
            // 022 measured and that this route exists to not pay.
            parse: 0,
            walk: walk_us,
        },
    })
}

/// What one project file publishes, as something that can be compared.
#[derive(Clone, Debug)]
pub struct FileSurface {
    /// The file, relative to the project root.
    pub file: String,
    /// What it publishes, by name, each over the rules, the name and the
    /// render - the same identity the unit route gives that declaration.
    pub declarations: BTreeMap<String, Identity>,
    /// What it defines, by name, with the tokens that define it.
    pub macros: BTreeMap<String, String>,
    /// For each declaration, every identifier its own render names.
    ///
    /// NOT IN THE IDENTITY, because it is derived from the render the identity
    /// already covers - and it is carried anyway, because a key rebuilt from
    /// surfaces has to close the use-set, and a closure needs the edges. A
    /// surface holding only name-to-identity would let a dependent recompute
    /// the identities of the declarations it already knew it used, and miss
    /// every one it reaches only through another.
    pub mentions: BTreeMap<String, BTreeSet<String>>,
    /// Over the MACRO rows alone, and the condition a rebuilt key rests on.
    ///
    /// A unit's `own` stream holds its declarations AFTER expansion, so a
    /// macro moving in a header it reads changes `own` - and `own` is the one
    /// thing a rebuild from surfaces cannot recompute without parsing the
    /// unit. Separated from `identity` so the question has an answer that is a
    /// comparison rather than a judgement: declarations may move freely, and
    /// `rebuild_key` refuses the moment this does.
    pub macro_identity: Identity,
    /// Over the rows and nothing else - NOT over the path.
    ///
    /// A surface that moved with its own path would move when the tree moved,
    /// which is the defect 031 found in 026's published names: a name carrying
    /// an absolute path and a line number, "the opposite of what this project
    /// keys on".
    pub identity: Identity,
}

/// Every project file one parse reached, each with its own surface.
#[derive(Clone, Debug)]
pub struct Surfaces {
    pub by_file: BTreeMap<String, FileSurface>,
    /// Every project file this parse read, relative to the root and sorted -
    /// the same list `view` reports as a unit's `reads`.
    ///
    /// The coverage set, and it is not `by_file.keys()`: a header that
    /// publishes nothing and defines nothing is reached and has no row. A
    /// rebuild that could not tell those two apart would treat an unparsed
    /// header as an empty one.
    pub reached: BTreeSet<String>,
    /// Which libclang answered. A different libclang is a different answer.
    pub parser: String,
    /// Which builtin headers this parse read, as `view` records it.
    ///
    /// Carried for the same reason `view` puts it in the key: `-resource-dir`
    /// decides which `stddef.h` the parse saw, so it can change the AST the
    /// identities were computed over. A key rebuilt from these surfaces has to
    /// state the same fact or two machines would agree while their builtins
    /// differ.
    pub resource: Option<PathBuf>,
    pub micros: u128,
}

/// The stream a file's surface is hashed from.
///
/// Sorted by name on both halves, because a dependent cites a declaration by
/// NAME and never by position - the unit route's `published` is a sorted map
/// for the same reason. The kind letter keeps the two halves apart, so a macro
/// and a declaration of one name cannot be mistaken for each other.
fn surface_stream(
    declarations: &BTreeMap<String, Identity>,
    macros: &BTreeMap<String, String>,
) -> String {
    let mut s = String::from(HEADER_RULES);
    for (name, id) in declarations {
        s.push_str("\nD\t");
        s.push_str(name);
        s.push('\t');
        s.push_str(id.full());
    }
    for (name, body) in macros {
        s.push_str("\nM\t");
        s.push_str(name);
        s.push('\t');
        s.push_str(body);
    }
    s
}

/// The macro half of a surface, hashed on its own.
///
/// The same rows `surface_stream` writes, with the same prefix, so the two
/// cannot be confused with each other; `surface_stream` itself is untouched
/// because 066's figures are measured against it and a changed stream is a
/// changed answer to the same question.
fn macro_stream(macros: &BTreeMap<String, String>) -> String {
    let mut s = String::from(HEADER_RULES);
    s.push_str("\nmacros-only");
    for (name, body) in macros {
        s.push_str("\nM\t");
        s.push_str(name);
        s.push('\t');
        s.push_str(body);
    }
    s
}

/// What a HEADER publishes, derived from a parse of that header alone.
///
/// WHY THIS EXISTS, AND WHAT IT IS NOT YET ALLOWED TO DO.
///
/// [037](../experiments/037-the-replay-on-linux/RESULT.md) measured where this
/// route loses: not the price of a question - 58.5% of a compile against a
/// 74.8% bar - but how many are asked. On the eleven commits that touch a
/// shared header the timestamp rule rebuilds 333 units and identity derives
/// for all 333 to avoid 249 compiles. On `a4d2bec8` that is 34 full unit
/// parses to answer one question about `uv/errno.h`.
///
/// [066](../experiments/066-the-surface-per-header/RESULT.md) measured the
/// alternative, with stubs the harness wrote and this product's own `unit`
/// command reading them: one parse of `src/unix/internal.h` answers for SEVEN
/// of the ten headers libuv's units read - including three that cannot be
/// parsed alone at all - and three such parses cover nine of the ten at
/// **183.9 ms against 7835.7 ms**, 23.8x fewer derivations for the same
/// declarations, with the agreement gate passing over units and stubs
/// together.
///
/// NOTHING CONSULTS THIS YET, AND THAT IS DELIBERATE. A fingerprint that
/// consulted a surface instead of header bytes would serve a stale object the
/// first time a header changed in a way the surface does not carry - a pragma
/// that changes a layout without changing a rendering is the case this route
/// has no answer for. `HEADER_RULES` says what is in, and what is in is not
/// yet everything. What earns the index change is a gate over object bytes,
/// which is 010's method and the only one this project accepts for a missed
/// change.
///
/// A header that cannot be parsed on its own is refused by `open_tu`, with the
/// compiler's own sentence: `include/uv/threadpool.h` wants `struct uv__queue`
/// from `uv.h`, and 066's table is what that refusal produces. It is not an
/// error in the header. The answer for such a header is a surface derived from
/// one that reaches it.
pub fn header_surface(
    header: &Path,
    toolchain: &Toolchain,
    project_root: &Path,
) -> io::Result<Surfaces> {
    let start = Instant::now();
    let lib = Lib::load().map_err(io::Error::other)?;
    let project = project_root.canonicalize()?;
    let this = header.canonicalize()?;

    // THE PREPROCESSING RECORD IS THE WHOLE DIFFERENCE from a unit's parse.
    // Without it libclang reports no definition at all and the macro half of
    // every surface would be silently empty.
    let opened = open_tu(&lib, header, toolchain, ffi::DETAILED_PREPROCESSING_RECORD)?;
    let cursor = (lib.clang_getTranslationUnitCursor)(opened.tu);

    let mut owners = Owners {
        lib: &lib,
        pairs: Vec::new(),
    };
    (lib.clang_visitChildren)(
        cursor,
        collect_owners,
        &mut owners as *mut Owners as *mut c_void,
    );

    let mut walk = Walk {
        lib: &lib,
        root: project.clone(),
        unit: this.clone(),
        resolved: HashMap::new(),
        owners: &owners,
        published: BTreeMap::new(),
        own_stream: String::new(),
        own_names: BTreeSet::new(),
        refused: None,
        anon: 0,
        macros: BTreeMap::new(),
        // THE HEADER IS BEING ASKED ABOUT ITSELF, so its declarations publish
        // under their names instead of being hashed into a unit's identity.
        header: true,
    };
    (lib.clang_visitChildren)(cursor, top, &mut walk as *mut Walk as *mut c_void);

    // WHICH PROJECT FILES THIS PARSE REACHED, by the same visitor `view` uses
    // for a unit's `reads`. A surface without it cannot be checked for
    // coverage: a header that publishes nothing and defines nothing produces
    // no row, so presence in `by_file` proves nothing, and a key rebuilt
    // without noticing a missing header is narrower than the one it replaces.
    let mut inclusions = Inclusions {
        lib: &lib,
        root: project.clone(),
        out: BTreeSet::new(),
    };
    (lib.clang_getInclusions)(
        opened.tu,
        include_seen,
        &mut inclusions as *mut Inclusions as *mut c_void,
    );

    let parser = text(&lib, (lib.clang_getClangVersion)());
    let resource = opened.resource.clone();
    (lib.clang_disposeTranslationUnit)(opened.tu);
    (lib.clang_disposeIndex)(opened.index);

    if let Some(why) = walk.refused {
        return Err(io::Error::other(format!(
            "{} in {}, so it cannot be keyed precisely ({} in all)",
            why,
            header.display(),
            walk.anon
        )));
    }

    // Group what the parse found by the file it came from. One parse answers
    // for every project file it reached, which is 066's measurement: a header
    // that cannot be parsed alone is still answered by one that includes it.
    let mut declarations: BTreeMap<String, BTreeMap<String, Identity>> = BTreeMap::new();
    let mut mentions: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();
    for (name, decl) in &walk.published {
        let file = within(&project, decl.file.as_deref());
        if file.is_empty() {
            continue;
        }
        let mut stream = String::from(LIBCLANG_RULES);
        stream.push('\n');
        stream.push_str(name);
        stream.push('\n');
        stream.push_str(&decl.render);
        declarations
            .entry(file.clone())
            .or_default()
            .insert(name.clone(), hash_bytes(stream.as_bytes()));
        // The edges, beside the nodes, so a dependent can close the use-set
        // again from the surfaces alone.
        mentions
            .entry(file)
            .or_default()
            .insert(name.clone(), decl.mentions.clone());
    }

    let mut by_file: BTreeMap<String, FileSurface> = BTreeMap::new();
    let empty_d: BTreeMap<String, Identity> = BTreeMap::new();
    let empty_m: BTreeMap<String, String> = BTreeMap::new();
    let empty_n: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let files: BTreeSet<String> = declarations
        .keys()
        .chain(walk.macros.keys())
        .cloned()
        .collect();
    for file in files {
        let d = declarations.get(&file).unwrap_or(&empty_d);
        let m = walk.macros.get(&file).unwrap_or(&empty_m);
        let identity = hash_bytes(surface_stream(d, m).as_bytes());
        by_file.insert(
            file.clone(),
            FileSurface {
                file: file.clone(),
                macro_identity: hash_bytes(macro_stream(m).as_bytes()),
                // HELD, NOT COUNTED. A count tells you two surfaces differ and
                // nothing about where, and the first thing anybody asks of a
                // disagreement is which row it is.
                declarations: d.clone(),
                macros: m.clone(),
                mentions: mentions.get(&file).unwrap_or(&empty_n).clone(),
                identity,
            },
        );
    }

    // A PARSE THAT FOUND NOTHING IS NOT AN ANSWER. Same reason `view` refuses
    // it: a surface over nothing would compare equal to every other surface
    // over nothing, and the first thing built on it would recognise
    // everything.
    if by_file.is_empty() {
        return Err(io::Error::other(format!(
            "nothing of {} was found inside {} - either it publishes nothing \
and defines nothing, or the project root is not where it is",
            header.display(),
            project.display()
        )));
    }

    Ok(Surfaces {
        by_file,
        reached: inclusions.out,
        parser,
        resource,
        micros: start.elapsed().as_micros(),
    })
}

/// A project file's path relative to the project root, with forward slashes.
fn within(project: &Path, file: Option<&Path>) -> String {
    match file {
        Some(p) => match p.strip_prefix(project) {
            Ok(rest) => rel(rest),
            Err(_) => rel(p),
        },
        None => String::new(),
    }
}

fn rel(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// A unit's key, rebuilt from per-header surfaces with NO parse of the unit.
///
/// WHAT THIS IS FOR. 037 measured where identity loses on C: not the price of
/// a question - 58.5% of a compile against a 74.8% bar - but how many are
/// asked. On the eleven commits that touch a shared header, the timestamp rule
/// rebuilds 333 units and this route derives for all 333 to avoid 249
/// compiles. 066 measured the alternative: three header parses answer for nine
/// of the ten headers libuv's units read, 183.9 ms against 7835.7 ms. This is
/// the function that turns the second number into a key.
///
/// WHY IT CAN BE THE SAME KEY. A unit's key is its own declarations, hashed,
/// plus one citation per published declaration it uses. The citations are
/// identities a HEADER published, and 010's gate 1 - `published_consistently`,
/// which 066 ran over 35 units and 6 stubs together - says those are a
/// property of the header. So every citation is recomputable from the header,
/// and the key itself is built by `unit_work`, the same function `view` calls.
///
/// THE THINGS IT REFUSES, because each one would make the key narrower than
/// the one it replaces while looking like an answer:
///
/// 1. **A header the unit read that no surface reached.** Checked against
///    `Surfaces::reached` and not against `by_file`, because a header that
///    publishes nothing and defines nothing is reached and has no row - so
///    presence cannot tell an unparsed header from an empty one.
/// 2. **A macro that moved.** `own` is this unit's declarations AFTER
///    expansion, so a macro moving in any header it reads changes `own`, and
///    `own` is the one input a rebuild cannot recompute. `macro_identity` is
///    that comparison. This is why a surface carries macros at all, and
///    `src/interface.rs` had already said so: a macro-only header changing is
///    "the case that rules out deriving the closure from `published`".
/// 3. **Two libclangs, or two sets of builtin headers.** `view` puts both in
///    the key, so joining identities computed under different ones would state
///    one fact and be wrong about the other.
/// 4. **A name two surfaces disagree about.** 010's gate 1 is the claim that
///    there is nothing to choose between; a disagreement here is that claim
///    failing, and picking one would hide it.
///
/// AND IT IS NOT WIRED INTO THE INDEX. What this returns has never been
/// checked against object bytes on real history, which is 010's method and the
/// only evidence this project accepts for a missed change. Agreeing with
/// `view` is necessary and is not a licence to serve an object.
#[derive(Clone, Debug)]
pub struct Rebuilt {
    pub identity: Identity,
    pub canonical: String,
    /// What the use-set closed to this time. A caller compares it against the
    /// recorded one to see whether a header newly published a name this unit
    /// was already writing.
    pub uses: Vec<(String, Identity)>,
    pub micros: u128,
}

pub fn rebuild_key(
    source: &Path,
    toolchain: &Toolchain,
    machine: Option<Identity>,
    own: &Identity,
    own_names: &BTreeSet<String>,
    reads: &[String],
    before: &BTreeMap<String, Identity>,
    surfaces: &[Surfaces],
) -> io::Result<Rebuilt> {
    let start = Instant::now();
    if surfaces.is_empty() {
        return Err(io::Error::other(
            "no surface was given, and a key over no published declaration would recognise every unit in the project",
        ));
    }

    // ONE PARSER AND ONE SET OF BUILTINS, or the identities being joined were
    // computed over different ASTs.
    let parser = &surfaces[0].parser;
    let resource = &surfaces[0].resource;
    for s in surfaces {
        if &s.parser != parser {
            return Err(io::Error::other(format!(
                "two surfaces came from different libclangs, so their declaration identities are over different ASTs: {} and {}",
                parser, s.parser
            )));
        }
        if &s.resource != resource {
            return Err(io::Error::other(
                "two surfaces were parsed under different builtin headers, so their declaration identities are over different ASTs",
            ));
        }
    }

    // COVERAGE FIRST. A missing header does not make a wrong key look wrong:
    // it makes it look like a header that published nothing.
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    for s in surfaces {
        reached.extend(s.reached.iter().map(|f| f.as_str()));
    }
    for file in reads {
        if !reached.contains(file.as_str()) {
            return Err(io::Error::other(format!(
                "{} read {}, and no surface reached it - a key rebuilt without it would be the key of a unit that never read it",
                rel(source),
                file
            )));
        }
    }

    // THEN THE MACRO HALVES, every file this unit read.
    for file in reads {
        let now = surfaces
            .iter()
            .find_map(|s| s.by_file.get(file))
            .map(|f| f.macro_identity.clone());
        let then = before.get(file).cloned();
        if now != then {
            return Err(io::Error::other(format!(
                "a macro moved in {}, so {}'s own declarations expand differently and its recorded stream is stale - this unit has to be parsed",
                file,
                rel(source)
            )));
        }
    }

    // What every surface publishes, joined.
    let mut published: BTreeMap<String, crate::interface::Published> = BTreeMap::new();
    for s in surfaces {
        for (file, surface) in &s.by_file {
            for (name, identity) in &surface.declarations {
                if let Some(seen) = published.get(name) {
                    if &seen.identity != identity {
                        return Err(io::Error::other(format!(
                            "{} is published as {} by {} and as {} by {}, so what a header publishes is not a property of the header and nothing built on it means anything",
                            name,
                            seen.identity.short(),
                            seen.file,
                            identity.short(),
                            file
                        )));
                    }
                    continue;
                }
                published.insert(
                    name.clone(),
                    crate::interface::Published {
                        name: name.clone(),
                        file: file.clone(),
                        identity: identity.clone(),
                        mentions: surface.mentions.get(name).cloned().unwrap_or_default(),
                    },
                );
            }
        }
    }

    // THE SAME CLOSURE THE PARSE WOULD HAVE RUN, over the recorded names and
    // the new surfaces - so a header that newly publishes a name this unit was
    // already writing enters the set, which reusing last build's citation list
    // would have missed.
    let used = crate::interface::close_use_set(own_names, &published);
    let uses: Vec<(String, Identity)> = used
        .iter()
        .map(|n| (n.clone(), published[n].identity.clone()))
        .collect();

    let work = unit_work(
        source,
        toolchain,
        own,
        &uses,
        parser,
        resource.as_deref(),
        machine,
    );
    Ok(Rebuilt {
        identity: work.identity(),
        canonical: work.canonical(),
        uses,
        micros: start.elapsed().as_micros(),
    })
}

/// The first line of a record, and the reason a stale one is a refusal.
pub const RECORD_VERSION: &str = "rebuild-check 1";

/// WHAT A REBUILD NEEDS FROM THE LAST BUILD, WRITTEN DOWN.
///
/// `rebuild_key` takes four things only a parse produces - `own`, `own_names`,
/// `reads`, and per file the identity of its macro half - and the reason they
/// are a file rather than four arguments is that the question the C row turns
/// on is asked ACROSS COMMITS. A record written at commit N and read at N+1 is
/// the only way to ask whether a key rebuilt from the new headers ALONE is the
/// key the parse would have computed, and 037's replay is driven by a script
/// that holds no Rust values between runs.
///
/// IT IS TEXT, one tagged row per fact, because the first thing anybody does
/// with a disagreement is read the record. Nothing else reads this format:
/// `librarian rebuild-check` writes it and reads it back, and the round trip
/// is a test rather than a hope.
///
/// THE PARSER AND THE BUILTIN HEADERS ARE IN IT because a record made under a
/// different libclang is not comparable with this run, and a run that notices
/// must say so rather than report a difference it caused itself.
#[derive(Clone, Debug, Default)]
pub struct Record {
    pub parser: String,
    pub resource: Option<String>,
    /// Per project file, the identity of its macro half, as the recorded parse
    /// saw it. This is the half `rebuild_key` compares to decide whether a
    /// unit's own declarations can still expand the way they did.
    pub macros: BTreeMap<String, Identity>,
    pub units: BTreeMap<String, Recorded>,
}

/// One unit, as the last build left it.
#[derive(Clone, Debug)]
pub struct Recorded {
    pub own: Identity,
    pub identity: Identity,
    pub own_names: BTreeSet<String>,
    pub reads: Vec<String>,
}

impl Record {
    /// REFUSES RATHER THAN MANGLES. A tab inside a value splits into two
    /// fields on the way back in, and a record that reads back as something
    /// else is worse than no record: it reports a key that moved.
    fn one_row(what: &str, value: &str) -> io::Result<()> {
        if value.contains('\t') || value.contains('\n') {
            return Err(io::Error::other(format!(
                "{what} holds a tab or a newline and this record is one row per fact, so it would not read back as itself: {value:?}"
            )));
        }
        Ok(())
    }

    pub fn render(&self) -> io::Result<String> {
        let mut out = String::new();
        out.push_str(RECORD_VERSION);
        out.push('\n');
        Self::one_row("the parser", &self.parser)?;
        out.push_str("parser\t");
        out.push_str(&self.parser);
        out.push('\n');
        let resource = self.resource.clone().unwrap_or_else(|| "-".to_string());
        Self::one_row("the resource directory", &resource)?;
        out.push_str("resource\t");
        out.push_str(&resource);
        out.push('\n');
        for (file, id) in &self.macros {
            Self::one_row("a file name", file)?;
            out.push_str("M\t");
            out.push_str(file);
            out.push('\t');
            out.push_str(id.full());
            out.push('\n');
        }
        for (source, unit) in &self.units {
            Self::one_row("a source name", source)?;
            out.push_str("U\t");
            out.push_str(source);
            out.push('\t');
            out.push_str(unit.own.full());
            out.push('\t');
            out.push_str(unit.identity.full());
            out.push('\n');
            for name in &unit.own_names {
                Self::one_row("a declared name", name)?;
                out.push_str("N\t");
                out.push_str(source);
                out.push('\t');
                out.push_str(name);
                out.push('\n');
            }
            for file in &unit.reads {
                Self::one_row("a file name", file)?;
                out.push_str("R\t");
                out.push_str(source);
                out.push('\t');
                out.push_str(file);
                out.push('\n');
            }
        }
        Ok(out)
    }

    pub fn parse(text: &str) -> io::Result<Record> {
        let mut lines = text.lines();
        let first = lines.next().unwrap_or_default().trim_end_matches('\r');
        if first != RECORD_VERSION {
            return Err(io::Error::other(format!(
                "this is not a rebuild-check record: its first line is {first:?} and not {RECORD_VERSION:?}"
            )));
        }
        let mut record = Record::default();
        for (n, line) in lines.enumerate() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() {
                continue;
            }
            let at = n + 2;
            let f: Vec<&str> = line.split('\t').collect();
            let fields = |want: usize| -> io::Result<()> {
                if f.len() == want {
                    Ok(())
                } else {
                    Err(io::Error::other(format!(
                        "line {at}: a {:?} row has {want} fields and this one has {}",
                        f[0],
                        f.len()
                    )))
                }
            };
            let identity = |s: &str| -> io::Result<Identity> {
                Identity::from_hex(s).ok_or_else(|| {
                    io::Error::other(format!("line {at}: {s:?} is not an identity"))
                })
            };
            // A unit's names and reads come after its own row, so a row that
            // names no unit is a truncated or reordered record and not a unit
            // with nothing to say.
            let orphan = |kind: &str, source: &str| -> io::Error {
                io::Error::other(format!(
                    "line {at}: {kind} for {source:?}, which has no row of its own before it"
                ))
            };
            match f[0] {
                "parser" => {
                    fields(2)?;
                    record.parser = f[1].to_string();
                }
                "resource" => {
                    fields(2)?;
                    record.resource = if f[1] == "-" {
                        None
                    } else {
                        Some(f[1].to_string())
                    };
                }
                "M" => {
                    fields(3)?;
                    let id = identity(f[2])?;
                    record.macros.insert(f[1].to_string(), id);
                }
                "U" => {
                    fields(4)?;
                    let own = identity(f[2])?;
                    let id = identity(f[3])?;
                    record.units.insert(
                        f[1].to_string(),
                        Recorded {
                            own,
                            identity: id,
                            own_names: BTreeSet::new(),
                            reads: Vec::new(),
                        },
                    );
                }
                "N" => {
                    fields(3)?;
                    record
                        .units
                        .get_mut(f[1])
                        .ok_or_else(|| orphan("a declared name", f[1]))?
                        .own_names
                        .insert(f[2].to_string());
                }
                "R" => {
                    fields(3)?;
                    record
                        .units
                        .get_mut(f[1])
                        .ok_or_else(|| orphan("a file read", f[1]))?
                        .reads
                        .push(f[2].to_string());
                }
                other => {
                    return Err(io::Error::other(format!(
                        "line {at}: {other:?} is not a row this record has"
                    )))
                }
            }
        }
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A SURFACE THAT CAN BUILD A KEY, made by hand so these tests need no
    /// libclang. The identities are arbitrary; what is under test is the join,
    /// the closure and the four refusals.
    fn surfaces_of(
        file: &str,
        decls: &[(&str, &str)],
        mentions: &[(&str, &[&str])],
        macros: &[(&str, &str)],
    ) -> Surfaces {
        let declarations: BTreeMap<String, Identity> = decls
            .iter()
            .map(|(n, body)| (n.to_string(), hash_bytes(body.as_bytes())))
            .collect();
        let macros: BTreeMap<String, String> = macros
            .iter()
            .map(|(n, body)| (n.to_string(), body.to_string()))
            .collect();
        let mentions: BTreeMap<String, BTreeSet<String>> = mentions
            .iter()
            .map(|(n, names)| {
                (
                    n.to_string(),
                    names.iter().map(|s| s.to_string()).collect(),
                )
            })
            .collect();
        let mut by_file = BTreeMap::new();
        by_file.insert(
            file.to_string(),
            FileSurface {
                file: file.to_string(),
                identity: hash_bytes(surface_stream(&declarations, &macros).as_bytes()),
                macro_identity: hash_bytes(macro_stream(&macros).as_bytes()),
                declarations,
                macros,
                mentions,
            },
        );
        Surfaces {
            reached: [file.to_string()].into_iter().collect(),
            by_file,
            parser: "clang-for-a-test".to_string(),
            resource: None,
            micros: 0,
        }
    }

    /// The macro halves as they stood when `own` was derived, for a rebuild
    /// that should be allowed to proceed.
    fn unchanged_macros(s: &Surfaces) -> BTreeMap<String, Identity> {
        s.by_file
            .iter()
            .map(|(f, surface)| (f.clone(), surface.macro_identity.clone()))
            .collect()
    }

    fn a_toolchain() -> Toolchain {
        // A compiler that does not exist, so `version()` returns "unknown"
        // deterministically and nothing in these tests runs a process.
        Toolchain::new("no-such-compiler-for-a-test", vec!["-O2".into()])
    }

    /// A REBUILD CLOSES THE USE-SET AGAIN, AND THAT IS THE POINT.
    ///
    /// The cheap thing to do would be to keep last build's citation list and
    /// look up each name's new identity. That misses two cases, both of which
    /// leave the unit's own declarations untouched:
    ///
    /// - a header newly publishes a name this unit was ALREADY writing, and
    /// - a declaration this unit uses newly names another published one.
    ///
    /// Either way the citation list grows while `own` does not move, so a
    /// rebuild that trusted the recorded list would compute the old key for a
    /// unit whose object has to change. RED FIRST: `rebuild_key` did not
    /// exist, and `own_names` was not carried out of a parse at all, so there
    /// was nothing to close over.
    #[test]
    fn a_rebuilt_key_closes_the_use_set_over_the_new_surfaces() {
        let tc = a_toolchain();
        let own = hash_bytes(b"this unit's own declarations");
        let own_names: BTreeSet<String> = ["uv_loop_t", "buf"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let reads = vec!["include/uv.h".to_string()];

        // Before: the header publishes `uv_loop_t`, which names `uv_loop_s`.
        // `buf` is a name this unit writes and nothing publishes.
        let before = surfaces_of(
            "include/uv.h",
            &[("uv_loop_t", "typedef struct uv_loop_s uv_loop_t"), ("uv_loop_s", "struct uv_loop_s { int x; }")],
            &[("uv_loop_t", &["uv_loop_s"][..])],
            &[],
        );
        let macros = unchanged_macros(&before);
        let first = rebuild_key(
            Path::new("src/unit.c"),
            &tc,
            None,
            &own,
            &own_names,
            &reads,
            &macros,
            std::slice::from_ref(&before),
        )
        .expect("a covered header with no macro movement rebuilds");
        let cited: Vec<&str> = first.uses.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            cited,
            vec!["uv_loop_s", "uv_loop_t"],
            "the transitive mention was not closed over"
        );

        // After: the header also publishes `buf`, a name this unit was already
        // writing. The unit's own stream has not moved.
        let after = surfaces_of(
            "include/uv.h",
            &[
                ("uv_loop_t", "typedef struct uv_loop_s uv_loop_t"),
                ("uv_loop_s", "struct uv_loop_s { int x; }"),
                ("buf", "extern char buf[64]"),
            ],
            &[("uv_loop_t", &["uv_loop_s"][..])],
            &[],
        );
        let second = rebuild_key(
            Path::new("src/unit.c"),
            &tc,
            None,
            &own,
            &own_names,
            &reads,
            &unchanged_macros(&after),
            std::slice::from_ref(&after),
        )
        .expect("the header still covers the unit");
        let cited: Vec<&str> = second.uses.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            cited,
            vec!["buf", "uv_loop_s", "uv_loop_t"],
            "a newly published name the unit already writes was not cited"
        );
        assert_ne!(
            first.identity, second.identity,
            "the key did not move although this unit now cites a declaration it did not before"
        );
    }

    /// A HEADER NO SURFACE REACHED IS A REFUSAL AND NOT AN EMPTY HEADER.
    ///
    /// The distinction cannot be made from `by_file`: a header that publishes
    /// nothing and defines nothing is reached and has no row. So a rebuild
    /// that checked rows would read an unparsed header as one that published
    /// nothing, and compute the key of a unit that never read it.
    #[test]
    fn a_rebuild_refuses_a_header_the_unit_read_that_no_surface_reached() {
        let tc = a_toolchain();
        let s = surfaces_of("include/uv.h", &[("uv_run", "int uv_run(void)")], &[], &[]);
        let mut macros = unchanged_macros(&s);
        macros.insert("src/uv-common.h".to_string(), hash_bytes(b"whatever"));
        let err = rebuild_key(
            Path::new("src/unit.c"),
            &tc,
            None,
            &hash_bytes(b"own"),
            &BTreeSet::new(),
            &["include/uv.h".to_string(), "src/uv-common.h".to_string()],
            &macros,
            std::slice::from_ref(&s),
        )
        .expect_err("a header nothing reached was accepted");
        let said = err.to_string();
        assert!(
            said.contains("src/uv-common.h") && said.contains("no surface reached it"),
            "the refusal does not name the header or why: {said}"
        );
    }

    /// A MACRO THAT MOVED MEANS THIS UNIT HAS TO BE PARSED.
    ///
    /// `own` holds the unit's declarations AFTER expansion, so a macro moving
    /// in a header it reads changes `own` - and `own` is the one input a
    /// rebuild cannot recompute. This is the whole reason a surface carries
    /// macros, and `src/interface.rs` had already named the case: a
    /// macro-only header changing is the one that "rules out deriving the
    /// closure from `published`".
    #[test]
    fn a_rebuild_refuses_when_a_macro_the_unit_could_expand_moved() {
        let tc = a_toolchain();
        let then = surfaces_of(
            "src/uv-common.h",
            &[("uv_run", "int uv_run(void)")],
            &[],
            &[("UV_BUF", "1024")],
        );
        let now = surfaces_of(
            "src/uv-common.h",
            &[("uv_run", "int uv_run(void)")],
            &[],
            &[("UV_BUF", "2048")],
        );
        // Every declaration is identical; only the macro moved.
        assert_eq!(
            then.by_file["src/uv-common.h"].declarations,
            now.by_file["src/uv-common.h"].declarations,
            "this fixture is meant to move the macro and nothing else"
        );
        let err = rebuild_key(
            Path::new("src/unit.c"),
            &tc,
            None,
            &hash_bytes(b"own"),
            &BTreeSet::new(),
            &["src/uv-common.h".to_string()],
            &unchanged_macros(&then),
            std::slice::from_ref(&now),
        )
        .expect_err("a moved macro was accepted and the stale own stream reused");
        let said = err.to_string();
        assert!(
            said.contains("src/uv-common.h") && said.contains("has to be parsed"),
            "the refusal does not name the header or what must happen: {said}"
        );
    }

    /// TWO SURFACES THAT DISAGREE ABOUT ONE NAME IS GATE 1 FAILING.
    ///
    /// 010's gate 1 is the claim that what a header publishes is a property of
    /// the header. If two parses disagree, there is nothing to choose between
    /// them and choosing would hide it.
    #[test]
    fn a_rebuild_refuses_two_surfaces_that_disagree_about_one_name() {
        let tc = a_toolchain();
        let a = surfaces_of("include/uv.h", &[("uv_run", "one rendering")], &[], &[]);
        let b = surfaces_of("src/uv-common.h", &[("uv_run", "another rendering")], &[], &[]);
        let mut macros = unchanged_macros(&a);
        macros.extend(unchanged_macros(&b));
        let err = rebuild_key(
            Path::new("src/unit.c"),
            &tc,
            None,
            &hash_bytes(b"own"),
            &BTreeSet::new(),
            &["include/uv.h".to_string(), "src/uv-common.h".to_string()],
            &macros,
            &[a, b],
        )
        .expect_err("two renderings of one name were joined");
        let said = err.to_string();
        assert!(
            said.contains("uv_run") && said.contains("not a property of the header"),
            "the refusal does not name the declaration or the claim it breaks: {said}"
        );
    }

    /// TWO LIBCLANGS NEVER JOIN.
    #[test]
    fn a_rebuild_refuses_surfaces_from_two_different_libclangs() {
        let tc = a_toolchain();
        let a = surfaces_of("include/uv.h", &[("uv_run", "r")], &[], &[]);
        let mut b = surfaces_of("src/uv-common.h", &[("uv_stop", "r")], &[], &[]);
        b.parser = "a different clang".to_string();
        let mut macros = unchanged_macros(&a);
        macros.extend(unchanged_macros(&b));
        let err = rebuild_key(
            Path::new("src/unit.c"),
            &tc,
            None,
            &hash_bytes(b"own"),
            &BTreeSet::new(),
            &["include/uv.h".to_string(), "src/uv-common.h".to_string()],
            &macros,
            &[a, b],
        )
        .expect_err("identities over two different ASTs were joined");
        assert!(
            err.to_string().contains("different libclangs"),
            "the refusal does not say what differed: {err}"
        );
    }

    /// ONE FACT LIST BUILDS BOTH KEYS.
    ///
    /// The parsed key and the rebuilt key have to be the same key, and the
    /// cheapest way for that to stop being true is a second hand-written copy
    /// of the fact list in one of them. Read from the source, because the
    /// invariant is about the code rather than about a run: this file must
    /// contain exactly one `Work::new` for a unit, inside `unit_work`, and
    /// both callers must go through it.
    #[test]
    fn one_fact_list_builds_both_the_parsed_and_the_rebuilt_key() {
        const SOURCE: &str = include_str!("libclang.rs");
        // SPLIT, because this test reads the file it is written in. The needle
        // spelled out here would be one of its own matches - which has now
        // happened three times in this tree, the last one in 066, where a red
        // test passed on its first run before anything existed.
        let needle = format!("{}::{}(", "Work", "new");
        let builders = SOURCE.matches(needle.as_str()).count();
        assert_eq!(
            builders, 1,
            "a unit's facts are listed in {builders} places, so the parsed and \
rebuilt keys agree only until one of them is edited"
        );
        let callers = [
            format!("pub fn {}(", "view"),
            format!("pub fn {}(", "rebuild_key"),
        ];
        for caller in &callers {
            let caller = caller.as_str();
            let at = SOURCE.find(caller).expect("both callers are in this file");
            let body: String = SOURCE[at..]
                .lines()
                .take_while(|l| *l != "}")
                .collect::<Vec<&str>>()
                .join("\n");
            assert!(
                body.contains(&format!("{}(", "unit_work")),
                "{caller} does not build its key through the one fact list"
            );
        }
    }

    #[test]
    fn an_anonymous_type_s_position_is_not_in_its_render() {
        // The spelling libclang hands over for an anonymous struct carries the
        // file and line it was declared on. A key over that would move when
        // the declaration moved down a line.
        let before = "struct (anonymous at /home/x/uv.h:40:9) *";
        assert_eq!(scrub_positions(before), "struct (anonymous) *");
        let two = "a (unnamed at /a/b.h:1:1) b (anonymous at /c/d.h:2:2) c";
        assert_eq!(scrub_positions(two), "a (unnamed) b (anonymous) c");
    }

    #[test]
    fn a_spelling_with_no_position_is_left_exactly_as_it_is() {
        for s in ["unsigned long", "struct rect", "", "(anonymous"] {
            assert_eq!(scrub_positions(s), s);
        }
    }

    #[test]
    fn every_identifier_shaped_word_is_a_mention() {
        let mut out = BTreeSet::new();
        add_words(&mut out, "struct uv_loop_s *restrict, 3 _x9");
        let got: Vec<&str> = out.iter().map(|s| s.as_str()).collect();
        assert_eq!(got, vec!["_x9", "restrict", "struct", "uv_loop_s"]);
    }

    #[test]
    fn a_published_file_is_named_relative_to_the_project() {
        // The bug this is here for: a root from canonicalize() against a
        // path that was not canonicalised. On Windows the root begins
        // with a verbatim prefix and nothing libclang reports starts with
        // it, so every declaration landed outside the project.
        let project = Path::new("/p/root");
        assert_eq!(
            within(project, Some(Path::new("/p/root/include/uv.h"))),
            "include/uv.h"
        );
        // Outside the project: named in full rather than silently blank.
        assert_eq!(
            within(project, Some(Path::new("/usr/include/stdio.h"))),
            "/usr/include/stdio.h"
        );
        assert_eq!(within(project, None), "");
    }

    #[test]
    fn the_rules_string_is_this_route_s_own() {
        // The decision this file records: a route is part of the key, so a
        // catalogue holds all three without any answering for another.
        assert!(LIBCLANG_RULES.starts_with("libclang-"));
        assert_ne!(LIBCLANG_RULES, "");
    }

    #[test]
    fn the_flags_name_clangs_own_headers_so_a_parse_can_find_stddef_h() {
        // THE DEFECT THIS IS HERE FOR, measured and not imagined.
        //
        // 037 was run with DERIVE=libclang against 100 commits of libuv on
        // 2026-11-23. The library loaded - the run printed its 125 MB path -
        // and every single commit came back
        //
        //   skip: error: 1 error(s) parsing .../src/strtok.c:
        //         fatal error: 'stddef.h' file not found
        //
        // because a libclang that was dlopened rather than executed works out
        // where its own headers are from the path of the program that loaded
        // it. That program is `librarian`, so it looks beside `librarian` and
        // finds nothing. The driver on the same machine finds them at
        // lib/clang/21/include because the driver is where clang expects to be.
        //
        // So the route must say where they are. Nothing else can: the harness
        // does not know which library the loader picked.
        let tc = Toolchain::new(
            "clang",
            vec![
                "-c".into(),
                "-o".into(),
                "out/strtok.c.o".into(),
                "-Iinclude".into(),
            ],
        );
        let got = parse_flags(&tc, Some(Path::new("/t/lib/clang/21")));
        assert!(
            got.contains(&"-resource-dir=/t/lib/clang/21".to_string()),
            "the parse is not told where clang's headers are: {got:?}"
        );
        // And still nothing that writes a file.
        assert!(!got.iter().any(|f| f == "-o" || f == "out/strtok.c.o"));
        assert!(got.contains(&"-Iinclude".to_string()));
    }

    #[test]
    fn a_resource_dir_the_build_already_named_is_left_alone() {
        // A build that knows better has said so, and clang takes the last one
        // it is given. Appending ours would override theirs - which is the
        // same defect as this fix, pointing the other way.
        let tc = Toolchain::new(
            "clang",
            vec!["-resource-dir=/theirs".into(), "-Iinclude".into()],
        );
        let got = parse_flags(&tc, Some(Path::new("/t/lib/clang/21")));
        let named: Vec<&String> = got
            .iter()
            .filter(|f| f.starts_with("-resource-dir"))
            .collect();
        assert_eq!(
            named,
            vec![&"-resource-dir=/theirs".to_string()],
            "the build's own resource directory was not left alone: {got:?}"
        );
    }

    #[test]
    fn the_headers_are_found_beside_the_library_the_loader_was_told_to_use() {
        // The one place the answer is knowable without running anything: the
        // library we were handed sits in the toolchain whose headers we want.
        let root = std::env::temp_dir().join(format!(
            "librarian-resource-{}",
            std::process::id()
        ));
        let inc = root.join("lib/clang/21/include");
        std::fs::create_dir_all(&inc).expect("the layout is writable");
        std::fs::write(inc.join("stddef.h"), b"/* x */").expect("writable");
        let lib = root.join("lib/libclang.so");
        std::fs::write(&lib, b"not a library").expect("writable");

        let saved = std::env::var("LIBRARIAN_LIBCLANG").ok();
        std::env::set_var("LIBRARIAN_LIBCLANG", &lib);
        let got = resource_dir("no-such-clang-driver");
        match saved {
            Some(v) => std::env::set_var("LIBRARIAN_LIBCLANG", v),
            None => std::env::remove_var("LIBRARIAN_LIBCLANG"),
        }
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(
            got,
            Some(root.join("lib/clang/21")),
            "the headers beside the named library were not found"
        );
    }

    /// THE RESOURCE DIRECTORY IS A TOOLCHAIN FACT AND BELONGS IN THE KEY.
    ///
    /// `view` now passes `-resource-dir=<dir>` into the parse, which decides
    /// which `stddef.h`, `stdarg.h` and `limits.h` the parse reads - so it can
    /// change the AST this route's key is computed over. It comes from
    /// `LIBRARIAN_CLANG_RESOURCE_DIR`, or from beside `LIBRARIAN_LIBCLANG`, or
    /// from `cc -print-resource-dir`: ambient state.
    ///
    /// `src/cc/sysinclude.sh` states the rule - "a toolchain path that affects
    /// the result is a fact in the key, not ambient state" - and
    /// `interface::Ours::rendered` obeys it for our own parser, as
    /// `key.sysinclude`. This route records `key.parser`, the library's
    /// version, and not the directory it is now told to use.
    ///
    /// Read from the source because the route cannot be run without a
    /// libclang on the machine, and the invariant is about the key this code
    /// builds. Same mechanism `crate::native`'s tests use on `measure.py`.
    #[test]
    fn the_resource_directory_this_route_uses_is_a_fact_in_its_key() {
        const SOURCE: &str = include_str!("libclang.rs");
        // BY LINES, NOT BY A SEARCH FOR A BRACE ON ITS OWN LINE: half the
        // files in this tree are CRLF, that pattern never matches in one, and
        // the slice then ran to the end of the file - where every word anybody
        // looks for is present somewhere. This test passed while asserting
        // nothing, which is the one outcome this suite may not produce.
        let body_of = |signature: &str| -> String {
            let at = SOURCE
                .find(signature)
                .expect("the function is in this file");
            SOURCE[at..]
                .lines()
                .take_while(|l| *l != "}")
                .collect::<Vec<&str>>()
                .join("\n")
        };
        // IN TWO HALVES, BECAUSE THE KEY IS NOT BUILT IN `view` ANY MORE.
        // `rebuild_key` builds the same key without parsing the unit, and both
        // routes go through `unit_work` so that there is ONE fact list rather
        // than two that drift. The fact is therefore checked where the list
        // is, and the second half is what keeps this test honest: if anybody
        // gives `view` a `Work` of its own again, the list checked above stops
        // being the list `view` uses, and this goes red rather than passing
        // about the wrong function.
        assert!(
            body_of("fn unit_work(").contains("key.resource"),
            "the key this route builds records no fact about the resource \
directory it passes into the parse, so two machines whose clang builtins \
differ compute the same key over two different ASTs"
        );
        assert!(
            body_of("pub fn view(").contains("unit_work("),
            "view builds its key somewhere other than unit_work, so the fact \
list checked above is not the one view uses"
        );
    }

    /// A HEADER'S SURFACE HAS TO CARRY THE MACROS A DEPENDENT CAN EXPAND,
    /// AND WITHOUT THEM IT MAY NEVER BE CONSULTED BY A FINGERPRINT.
    ///
    /// `src/interface.rs` settles this where it says why the fingerprint
    /// covers header BYTES rather than what a header publishes:
    ///
    ///   A macro-only header changes - `src/uv-common.h` adjusting a buffer
    ///   size, which is a real libuv commit. [...] Covered, and this is the
    ///   case that rules out deriving the closure from `published`.
    ///
    /// and beside `UnitView::reads`: the expansion lands in the unit's own
    /// stream, so the key moves, "but a fingerprint that did not cover that
    /// header would hit, and the moved key would never be computed".
    ///
    /// 066 measured the same thing from the other side. Of the ten headers
    /// libuv's units read, `include/uv/errno.h` and `include/uv/version.h`
    /// publish NOTHING through this route - they are nothing but macros, and
    /// this route keys declarations. Two of 037's eleven shared-header
    /// commits touch exactly those two headers.
    ///
    /// So this route may have a per-header surface, and 066 measured it as
    /// worth 23.8x fewer derivations for the same published declarations - but
    /// a surface holding declarations alone is a surface no index may ever
    /// consult, because a macro edit would hit and serve the key the OLD macro
    /// produced. The macros belong in the surface, from the one place that
    /// knows them: the preprocessing record of the parse that read the header.
    ///
    /// EVERY NEEDLE IS BUILT FROM PIECES, AND THAT IS THE THIRD TIME IN THIS
    /// TREE. A test that reads the file it lives in matches ITSELF: this one
    /// passed on its first run, before a line of the thing it asks about
    /// existed, because an assertion naming a function is itself a line of
    /// this file that names that function. `crate::native`'s
    /// `the_fingerprint_index_is_not_shared_between_routes` did the same, and
    /// so did the register's note about it. `concat!` would not help; the
    /// literal has to be split so that no line of this file holds it whole.
    ///
    /// RED WHEN WRITTEN, once the needles stopped matching themselves: this
    /// route has no header surface at all, and asks libclang for no
    /// preprocessing record.
    /// THE SURFACE STREAM, WHICH IS WHERE A COMPARISON EITHER WORKS OR LIES.
    ///
    /// Five ways a surface could compare equal to a surface it is not, asked
    /// of the pure function that builds the stream - so these are
    /// measurements and not readings of the source. BORN GREEN, with
    /// `header_surface`: they guard it, they did not find it.
    #[test]
    fn a_surface_carries_what_a_dependent_sees_and_nothing_about_where_it_lives() {
        let id = |s: &str| hash_bytes(s.as_bytes());
        let decls: BTreeMap<String, Identity> = [
            ("uv_loop_t".to_string(), id("a")),
            ("uv_run".to_string(), id("b")),
        ]
        .into();
        let macros: BTreeMap<String, String> =
            [("UV_VERSION_MINOR".to_string(), "52".to_string())].into();
        let base = surface_stream(&decls, &macros);

        // A MACRO VALUE MOVING is the case declarations cannot carry, and the
        // reason this half exists: `uv/version.h` and `uv/errno.h` publish no
        // declaration at all, and two of 037's eleven shared-header commits
        // touch exactly those two.
        let moved: BTreeMap<String, String> =
            [("UV_VERSION_MINOR".to_string(), "53".to_string())].into();
        assert_ne!(
            base,
            surface_stream(&decls, &moved),
            "a definition changed its value and the surface did not move"
        );

        // DEFINED AS NOTHING IS NOT NOT DEFINED. `#ifdef` can tell them apart,
        // so a surface that cannot is a surface that misses a change.
        let present: BTreeMap<String, String> =
            [("UV_VERSION_MINOR".to_string(), String::new())].into();
        assert_ne!(
            surface_stream(&decls, &present),
            surface_stream(&decls, &BTreeMap::new()),
            "defined as empty and absent hash the same"
        );

        // A DECLARATION MOVING MOVES IT TOO.
        let other: BTreeMap<String, Identity> = [
            ("uv_loop_t".to_string(), id("a")),
            ("uv_run".to_string(), id("c")),
        ]
        .into();
        assert_ne!(
            base,
            surface_stream(&other, &macros),
            "a published declaration changed and the surface did not move"
        );

        // ONE NAME, TWO KINDS, NOT EACH OTHER.
        let as_decl: BTreeMap<String, Identity> = [("X".to_string(), id("same"))].into();
        let as_macro: BTreeMap<String, String> = [("X".to_string(), "same".to_string())].into();
        assert_ne!(
            surface_stream(&as_decl, &BTreeMap::new()),
            surface_stream(&BTreeMap::new(), &as_macro),
            "a declaration and a definition of one name are indistinguishable"
        );

        // AND IT SAYS WHOSE RULES IT IS UNDER, so no other scheme's stream can
        // be mistaken for it.
        assert!(
            base.starts_with(HEADER_RULES),
            "the stream does not name the rules it was built under"
        );
    }

    #[test]
    fn a_header_surface_carries_the_macros_a_dependent_can_expand() {
        const SOURCE: &str = include_str!("libclang.rs");
        let split = |a: &str, b: &str| format!("{a}{b}");
        assert!(
            SOURCE.contains(&split("fn header", "_surface(")),
            "this route cannot derive a header's surface on its own, so the \
only way to ask what a header publishes is to parse every unit that reads it"
        );
        assert!(
            SOURCE.contains(&split("CXCURSOR_MACRO", "_DEFINITION")),
            "the surface names no definition of the preprocessor's own kind, \
so a header that is nothing but those would have an EMPTY surface - and an \
index consulting it would serve the key the old value produced"
        );
        assert!(
            SOURCE.contains(&split("DETAILED", "_PREPROCESSING")),
            "libclang reports none of them unless the parse asks for a \
preprocessing record, so a surface built without that option is empty of them \
whatever the walk looks for"
        );
        assert!(
            SOURCE.contains(&split("macro", "-definitions")),
            "the header surface's rules string does not say what it covers, \
and a key space that does not name what it covers is how two schemes come to \
answer each other's questions"
        );
        // AND THE TWO KINDS THAT CAME WITH THE RECORD AND ARE NOT
        // DECLARATIONS. MEASURED: with the record on and only the definition
        // handled, a use of a macro and an `#include` line fell through to the
        // declaration path and were PUBLISHED as declarations - uv/errno.h
        // came back with rows called `EDOM`, `__linux__` and `errno.h`, and
        // because their renders carry extents the same header derived through
        // two different parses disagreed: 7052ed8dcf20 via src/unix/internal.h
        // against 418e8d05dec0 on its own. It is 0 declarations and 87
        // definitions, and 5dac186475aa through both parses, now that these
        // two are named.
        assert!(
            SOURCE.contains(&split("CXCURSOR_MACRO", "_EXPANSION")),
            "a use of a macro is not named, so the walk treats it as a declaration and publishes it"
        );
        assert!(
            SOURCE.contains(&split("CXCURSOR_INCLUSION", "_DIRECTIVE")),
            "an `#include` line is not named, so the walk treats it as a declaration and publishes a file name as something a dependent can cite"
        );
    }

    #[test]
    fn a_missing_libclang_is_a_sentence_and_not_a_crash() {
        // Whatever this machine has, asking for one that cannot exist must
        // come back as a message naming what was tried.
        let saved = std::env::var("LIBRARIAN_LIBCLANG").ok();
        // SAFETY of a different kind: this test sets a variable the loader
        // reads. It is restored, and no other test in this file loads.
        std::env::set_var("LIBRARIAN_LIBCLANG", "no-such-libclang-anywhere.so");
        let got = Lib::load();
        match saved {
            Some(v) => std::env::set_var("LIBRARIAN_LIBCLANG", v),
            None => std::env::remove_var("LIBRARIAN_LIBCLANG"),
        }
        if let Err(why) = got {
            assert!(
                why.contains("no-such-libclang-anywhere.so") || why.contains("exports no"),
                "the error should name what was tried: {why}"
            );
        }
        // A machine that HAS a libclang on its loader path will have loaded
        // one of the fallback names, which is not a failure of this test.
    }

    fn a_record() -> Record {
        let mut units = BTreeMap::new();
        units.insert(
            "src/unix/core.c".to_string(),
            Recorded {
                own: hash_bytes(b"own"),
                identity: hash_bytes(b"key"),
                own_names: ["uv_loop_t", "uv__queue"]
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
                reads: vec!["include/uv.h".to_string(), "src/uv-common.h".to_string()],
            },
        );
        units.insert(
            "src/fs-poll.c".to_string(),
            Recorded {
                own: hash_bytes(b"own2"),
                identity: hash_bytes(b"key2"),
                own_names: BTreeSet::new(),
                reads: vec!["include/uv.h".to_string()],
            },
        );
        let mut macros = BTreeMap::new();
        macros.insert("include/uv.h".to_string(), hash_bytes(b"m1"));
        macros.insert("src/uv-common.h".to_string(), hash_bytes(b"m2"));
        Record {
            parser: "libclang.so.21 (clang 21.1.0)".to_string(),
            resource: Some("/usr/lib/clang/21".to_string()),
            macros,
            units,
        }
    }

    /// GATE 0 FOR THIS COMMAND, AND IT COMES FIRST.
    ///
    /// Every question 067 asks is a comparison between a key rebuilt now and
    /// a key recorded then. A record that drops a field does not show up as a
    /// wrong answer: it shows up as a key that MOVED, which is the shape of
    /// every false finding this project has had. 010 asked whether our own
    /// keys were stable between two runs before it asked anything about
    /// missed changes, and this is the same question about the file those
    /// runs now travel in.
    ///
    /// A unit with no own names and one read is in here deliberately: an
    /// empty set and a one-element list are where a row-per-fact format loses
    /// the difference between nothing and absent.
    #[test]
    fn a_record_reads_back_as_what_was_written() {
        let before = a_record();
        let text = before.render().expect("nothing in it holds a tab");
        let after = Record::parse(&text).expect("what we just wrote is readable");

        assert_eq!(after.parser, before.parser);
        assert_eq!(after.resource, before.resource);
        assert_eq!(after.macros, before.macros);
        assert_eq!(after.units.len(), before.units.len(), "a unit went missing");
        for (source, was) in &before.units {
            let now = after.units.get(source).expect("every unit comes back");
            assert_eq!(&now.own, &was.own, "{source}: own moved through the file");
            assert_eq!(
                &now.identity, &was.identity,
                "{source}: the recorded key moved through the file"
            );
            assert_eq!(
                &now.own_names, &was.own_names,
                "{source}: the names the use-set closes over moved through the file"
            );
            assert_eq!(
                &now.reads, &was.reads,
                "{source}: the read list moved through the file"
            );
        }
        // AND RENDERING IT AGAIN IS THE SAME BYTES, which is the half that
        // catches a field read into the wrong place: a round trip can agree
        // on every accessor and still not be the same record.
        assert_eq!(
            after.render().expect("still renders"),
            text,
            "the record does not render to itself"
        );
    }

    /// A ROW THAT CANNOT BE READ IS A REFUSAL THAT NAMES THE LINE.
    ///
    /// 067 runs this over a hundred commits unattended. A record it cannot
    /// read has to stop the run and say where, because the alternative - a
    /// skipped unit - is a question not asked counted as a question answered,
    /// which `tools/all.sh` exists to prevent.
    #[test]
    fn an_unreadable_record_is_refused_and_names_the_line() {
        let text = a_record().render().expect("renders");

        let no_version = text.lines().skip(1).collect::<Vec<&str>>().join("\n");
        let why = Record::parse(&no_version).expect_err("not a record");
        assert!(
            why.to_string().contains("not a rebuild-check record"),
            "a file that is not a record should say so: {why}"
        );

        let bad_identity = text.replace("M\tinclude/uv.h\t", "M\tinclude/uv.h\tnot-a-hash ");
        let why = Record::parse(&bad_identity).expect_err("that is not an identity");
        assert!(
            why.to_string().contains("is not an identity"),
            "an identity that will not parse should say so: {why}"
        );

        // A name for a unit that has no row of its own. Dropping it would
        // narrow that unit's use-set silently, which is the one failure mode
        // `rebuild_key` cannot detect from the inside.
        let orphan = format!("{text}N\tsrc/no-such-unit.c\tuv_loop_t\n");
        let why = Record::parse(&orphan).expect_err("no unit owns that name");
        assert!(
            why.to_string().contains("no row of its own"),
            "a name belonging to no unit should say so: {why}"
        );

        let unknown = format!("{text}Z\tsomething\telse\n");
        let why = Record::parse(&unknown).expect_err("no such row");
        assert!(
            why.to_string().contains("is not a row this record has"),
            "a row nobody writes should say so: {why}"
        );
    }

    /// A VALUE THAT WOULD NOT READ BACK IS REFUSED ON THE WAY OUT.
    ///
    /// The format is one row per fact and the fields are tab separated, so a
    /// path or a parser string holding a tab would come back as two fields -
    /// and the failure would surface at the NEXT commit, as a key that moved,
    /// in a record nobody would think to doubt. Refused where it is written,
    /// which is the only place the real value is still in hand.
    #[test]
    fn a_value_that_would_not_read_back_is_refused_when_written() {
        let mut record = a_record();
        record.parser = "libclang\twith a tab".to_string();
        let why = record.render().expect_err("that cannot be written");
        assert!(
            why.to_string().contains("one row per fact"),
            "it should say why it will not write it: {why}"
        );

        let mut record = a_record();
        record
            .macros
            .insert("src/a\tfile.h".to_string(), hash_bytes(b"m3"));
        let why = record.render().expect_err("that cannot be written");
        assert!(
            why.to_string().contains("one row per fact"),
            "a file name with a tab in it should be refused too: {why}"
        );
    }
}

/// A unit's key by this route, from the fingerprint index when the bytes have
/// not moved and from libclang when they have.
///
/// The same shape as [`crate::interface::key`], against this route's own index.
pub fn key(
    source: &Path,
    toolchain: &Toolchain,
    project_root: &Path,
    headers: &Headers,
    machine: Option<Identity>,
    catalogue: Option<&Catalogue>,
) -> io::Result<Keyed> {
    let start = Instant::now();
    if let Some(cat) = catalogue {
        let print = fingerprint(source, toolchain, headers, &machine, None)?;
        if let Some(identity) = cat.noted(FINGERPRINTS, &print) {
            return Ok(Keyed {
                identity,
                remembered: true,
                micros: start.elapsed().as_micros(),
                view: None,
                reads: None,
            });
        }
        let v = view(source, toolchain, project_root, machine)?;
        // Written after the derivation, so an interrupted run leaves no note
        // pointing at a key nobody computed.
        cat.note(FINGERPRINTS, &print, &v.identity)?;
        return Ok(Keyed {
            identity: v.identity.clone(),
            remembered: false,
            micros: start.elapsed().as_micros(),
            view: Some(v),
            reads: None,
        });
    }
    let v = view(source, toolchain, project_root, machine)?;
    Ok(Keyed {
        identity: v.identity.clone(),
        remembered: false,
        micros: start.elapsed().as_micros(),
        view: Some(v),
        reads: None,
    })
}
