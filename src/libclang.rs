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
    pub const CXTYPE_INVALID: c_int = 0;
    pub const CXEVAL_INT: c_int = 1;
    pub const CXEVAL_FLOAT: c_int = 2;
    pub const CXEVAL_STR_LITERAL: c_int = 4;
    pub const CXDIAGNOSTIC_ERROR: c_int = 3;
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
        let is_unit = full == self.unit;
        Some((full, is_unit))
    }
}

extern "C" fn top(cur: CXCursor, _parent: CXCursor, data: *mut c_void) -> c_int {
    let w = unsafe { &mut *(data as *mut Walk) };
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
    // `source` for the same reason. The canonical form above exists only to
    // compare against what libclang reports back.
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
        0,
    );
    if tu.is_null() {
        (lib.clang_disposeIndex)(index);
        return Err(io::Error::other(format!(
            "libclang would not parse {}",
            source.display()
        )));
    }
    let parsed = start.elapsed().as_micros();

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
                first = text(&lib, (lib.clang_formatDiagnostic)(d, 0));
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

    // Close the use-set: a declaration this unit uses may itself name another,
    // and a change to that one reaches this unit through the first. Missing
    // this would be a false negative, which is the failure that matters.
    let mut used: BTreeSet<String> = walk
        .own_names
        .iter()
        .filter(|n| published.contains_key(*n))
        .cloned()
        .collect();
    loop {
        let mut added = false;
        for name in used.clone() {
            if let Some(p) = published.get(&name) {
                for m in &p.mentions {
                    if published.contains_key(m) && used.insert(m.clone()) {
                        added = true;
                    }
                }
            }
        }
        if !added {
            break;
        }
    }

    let own = hash_bytes(walk.own_stream.as_bytes());
    let uses: Vec<(String, Identity)> = used
        .iter()
        .map(|n| (n.clone(), published[n].identity.clone()))
        .collect();

    let mut work = Work::new(format!("{} -c {}", toolchain.cc, rel(source)));
    work.input(format!("{} (declarations)", rel(source)), own.clone());
    for (name, identity) in &uses {
        work.cites(name.clone(), identity.clone());
    }
    work.environment("unit.scheme", "libclang");
    work.environment("unit.rules", LIBCLANG_RULES);
    work.environment("cc", toolchain.cc.clone());
    work.environment("cc.version", toolchain.version());
    work.environment("cc.flags", toolchain.flags.join(" "));
    // Which libclang answered. A different libclang is a different AST, and
    // this route's key is over an AST rather than over bytes.
    work.environment("key.parser", version);
    // AND UNDER WHICH BUILTIN HEADERS. `-resource-dir=` decides which
    // `stddef.h`, `stdarg.h` and `limits.h` this parse reads, so it can change
    // the AST the key is computed over. It comes from
    // `LIBRARIAN_CLANG_RESOURCE_DIR`, from beside `LIBRARIAN_LIBCLANG`, or
    // from `cc -print-resource-dir` - ambient state, every one of them, and
    // `src/cc/sysinclude.sh` states the rule: a toolchain path that affects
    // the result is a fact in the key. `interface::Ours::rendered` obeys it
    // for our own parser as `key.sysinclude`; this is the same obligation for
    // a directory this route only started passing when the replay could not
    // find `stddef.h`.
    work.environment(
        "key.resource-dir",
        match &resource {
            Some(d) => d.display().to_string().replace('\\', "/"),
            None => "none, so libclang works it out from this executable".to_string(),
        },
    );
    if let Some(m) = machine {
        work.machine(m);
    }

    let walk_us = walk_start.elapsed().as_micros();
    Ok(UnitView {
        source: source.to_path_buf(),
        own,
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

#[cfg(test)]
mod tests {
    use super::*;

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
        let at = SOURCE.find("pub fn view(").expect("view is in this file");
        let body = &SOURCE[at..];
        // BY LINES, NOT BY A SEARCH FOR A BRACE ON ITS OWN LINE: half the
        // files in this tree are CRLF, that pattern never matches in one, and
        // the slice then ran to the end of the file - where every word anybody
        // looks for is present somewhere. This test passed while asserting
        // nothing, which is the one outcome this suite may not produce.
        let body: String = body
            .lines()
            .take_while(|l| *l != "}")
            .collect::<Vec<&str>>()
            .join("\n");
        let body = body.as_str();
        assert!(
            body.contains("key.resource"),
            "view passes a resource directory into the parse and records no \
fact about it, so two machines whose clang builtins differ compute the same \
key over two different ASTs"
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
