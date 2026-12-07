//! ELF64 — reading relocatable objects and writing an executable, ourselves.
//!
//! This is [`crate::linker::SystemLinker`]'s replacement for `ld`. Not a
//! wrapper, not an invocation: the objects are parsed here, the symbols are
//! resolved here, the relocations are applied here, and the executable is
//! written here.
//!
//! ## Why own it
//!
//! A chain that ends by calling somebody else's linker does not own its last
//! step, and the project's whole argument is about owning the steps that
//! decide what a build costs. The link is also the only place where the whole
//! program is visible at once, which is where identity at program scale would
//! have to live.
//!
//! ## What is bounded here, and stated rather than discovered
//!
//! - **x86-64 only.** The relocation types are architecture-specific and these
//!   are the ones our own compiler emits.
//! - **Static, and freestanding.** One `PT_LOAD` for code and read-only data,
//!   one for writable. No dynamic loader, no `PT_INTERP`, no relocation
//!   processing at load time.
//! - **Archives, to a fixpoint.** A `.a` is walked, and a member is pulled in
//!   only when something still wants a symbol it defines - repeatedly, because
//!   a member pulled in for one symbol brings its own undefined ones. A static
//!   Swift link comes to 1,008 objects that way. GNU linker scripts are
//!   expanded too, since Ubuntu ships `libm.a` as one.
//! - **Our own `_start`.** The C runtime normally provides it; without libc
//!   there is nobody to provide it, so this emits nine bytes that call `main`
//!   and leave through `exit_group`. That makes a freestanding program
//!   runnable, which is what makes this testable end to end.
//!
//! Every one of those is a real limit and none of them is hidden behind a
//! fallback to `ld`: a job this cannot link is refused with the reason.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------ the format
//
// Offsets rather than mirrored structs, which is the rule
// `crate::assessments::logical_processor_info` set for a buffer somebody else
// wrote: a wrong offset must produce nothing rather than a number, so every
// read is range-checked against the slice it came from.

const EI_NIDENT: usize = 16;
const ELFCLASS64: u8 = 2;
const ELFDATA2LSB: u8 = 1;
const ET_REL: u16 = 1;
const ET_EXEC: u16 = 2;

/// A shared object - what `-shared` writes, and what every `.so` on a link
/// line already is. The loader maps one at whatever address it likes, which
/// is why the image is laid out from zero and why an absolute address inside
/// it would have to be relocated at load time.
const ET_DYN: u16 = 3;
const EM_X86_64: u16 = 62;

const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;
/// A section group: its data lists the sections that belong together.
const SHT_HASH: u32 = 5;
const SHT_DYNAMIC: u32 = 6;
const SHT_DYNSYM: u32 = 11;
const SHT_GROUP: u32 = 17;
/// The group flag that says "keep one of these and discard the rest".
const GRP_COMDAT: u32 = 1;
const SHT_NOBITS: u32 = 8;

const SHF_ALLOC: u64 = 0x2;
const SHF_EXECINSTR: u64 = 0x4;
const SHF_WRITE: u64 = 0x1;

const STB_LOCAL: u8 = 0;
const STB_GLOBAL: u8 = 1;
const STB_WEAK: u8 = 2;

const SHN_UNDEF: u16 = 0;
/// A symbol that is not a function but a function that RETURNS one, which
/// the start-up code calls to find the real implementation.
const STT_GNU_IFUNC: u8 = 10;
const SHN_ABS: u16 = 0xfff1;
const SHN_COMMON: u16 = 0xfff2;

const R_X86_64_64: u32 = 1;
const R_X86_64_PC32: u32 = 2;
const R_X86_64_GOT32: u32 = 3;
const R_X86_64_PLT32: u32 = 4;
const R_X86_64_GOTPCREL: u32 = 9;
const R_X86_64_32: u32 = 10;
const R_X86_64_32S: u32 = 11;
const R_X86_64_PC64: u32 = 24;
/// The two relaxable forms. A linker is explicitly allowed to rewrite the
/// instruction for these; a plain `GOTPCREL` it is not, which is why all three
/// go through a real table here rather than being relaxed.
const R_X86_64_GOTPCRELX: u32 = 41;
const R_X86_64_REX_GOTPCRELX: u32 = 42;

// THREAD-LOCAL STORAGE. The numbers matter and a name table that got one
// wrong was in this file: 22 is GOTTPOFF and 23 is TPOFF32, and the first
// version had them the other way round in the message a reader would act on.
/// The relocation a static program applies to ITSELF before `main`: run
/// the resolver at the addend and store what it returns at the offset.
/// "Add the address this image was mapped at to the eight bytes here."
///
/// The only relocation a position-independent image needs for its own
/// addresses, and the only one in the table this linker writes for `-pie`.
const R_X86_64_RELATIVE: u32 = 8;
const R_X86_64_IRELATIVE: u32 = 37;
const R_X86_64_GOTTPOFF: u32 = 22;
const R_X86_64_TPOFF32: u32 = 23;

/// The section flag that marks a section as a thread-local TEMPLATE rather
/// than something mapped once.
///
/// A `.tdata` is not the variable: it is the bytes each thread's copy starts
/// out holding. The loader - or, in a static program, glibc's own startup -
/// copies it per thread, which is why these sections are laid out together
/// and described by their own program header.
const SHF_TLS: u64 = 0x400;
const PT_TLS: u32 = 7;

/// Does this relocation want the thread-pointer offset rather than an
/// address?
/// The offset of a thread-local within its module's block, 64-bit.
const R_X86_64_DTPOFF64: u32 = 17;
/// General dynamic: ask the dynamic linker for a module and an offset.
const R_X86_64_TLSGD: u32 = 19;
/// Local dynamic: ask for this module's block, then use offsets within it.
const R_X86_64_TLSLD: u32 = 20;
/// The offset of a thread-local within its module's block, 32-bit.
const R_X86_64_DTPOFF32: u32 = 21;

fn wants_tls(kind: u32) -> bool {
    matches!(
        kind,
        R_X86_64_GOTTPOFF
            | R_X86_64_TPOFF32
            | R_X86_64_TLSGD
            | R_X86_64_DTPOFF32
            | R_X86_64_DTPOFF64
    )
}

/// Does this relocation want a global offset table slot?
fn wants_got(kind: u32) -> bool {
    matches!(
        kind,
        R_X86_64_GOT32 | R_X86_64_GOTPCREL | R_X86_64_GOTPCRELX | R_X86_64_REX_GOTPCRELX
    )
}

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;

/// How many entries a position-independent program's `.dynamic` holds.
///
/// Fixed, because the section is reserved before its contents are known: see
/// where it is reserved in `link_as`. Ten tags and the terminator.
///
/// THIS CONSTANT'S DOC COMMENT WAS ATTACHED TO THE WRONG ITEM FOR ONE EDIT -
/// `crate::linker` records the same hazard. A doc comment binds to an item BY
/// POSITION, so inserting a declaration between a comment and what it
/// describes silently rehomes it and nothing warns.
const DYN_ENTRIES: usize = 11;

/// The tags a `.dynamic` carries, which is the whole of what the loader is
/// told about an image. SONAME is the name a program that links against a
/// library records; without HASH there is no way to look a symbol up at all;
/// and RELA is where a position-independent program keeps the list of its own
/// addresses for the startup code to redo.
mod dt {
    pub const NULL: i64 = 0;
    pub const RELA: i64 = 7;
    pub const RELASZ: i64 = 8;
    pub const RELAENT: i64 = 9;
    /// How many of the entries in `DT_RELA` are `R_X86_64_RELATIVE`, which
    /// lets the loader run the common case as a tight loop.
    pub const RELACOUNT: i64 = 0x6fff_fff9;
    pub const HASH: i64 = 4;
    pub const STRTAB: i64 = 5;
    pub const SYMTAB: i64 = 6;
    pub const STRSZ: i64 = 10;
    pub const SYMENT: i64 = 11;
    pub const SONAME: i64 = 14;
    /// The flags word every tool reads to tell a position-independent
    /// PROGRAM from a shared LIBRARY, which are the same ELF type.
    pub const FLAGS_1: i64 = 0x6fff_fffb;
    /// "This is a position-independent executable." Without it `file` calls
    /// the image a shared object and a debugger treats it as a library,
    /// which is a program misdescribing itself to everything that looks.
    pub const DF_1_PIE: u64 = 0x0800_0000;
}

const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;

/// Where the image is mapped. Above the first page so that a null dereference
/// faults rather than reading the ELF header.
const IMAGE_BASE: u64 = 0x40_0000;
const PAGE: u64 = 0x1000;

fn u16le(b: &[u8], at: usize) -> Result<u16, String> {
    let s = b.get(at..at + 2).ok_or_else(|| short(at, 2, b.len()))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn u32le(b: &[u8], at: usize) -> Result<u32, String> {
    let s = b.get(at..at + 4).ok_or_else(|| short(at, 4, b.len()))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64le(b: &[u8], at: usize) -> Result<u64, String> {
    let s = b.get(at..at + 8).ok_or_else(|| short(at, 8, b.len()))?;
    Ok(u64::from_le_bytes([
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]))
}

fn short(at: usize, want: usize, have: usize) -> String {
    format!("the object ends at byte {have} and {want} bytes were wanted at {at}")
}

/// One section of one input object, as read.
#[derive(Debug)]
struct InSection {
    name: String,
    kind: u32,
    flags: u64,
    /// The bytes, empty for `SHT_NOBITS`.
    data: Vec<u8>,
    size: u64,
    align: u64,
    /// The signature of the COMDAT group this section belongs to, if any.
    ///
    /// A C++ inline function, template instantiation or vtable is emitted by
    /// every translation unit that uses it, each copy in its own group named
    /// after a signature symbol. The linker keeps ONE group per signature and
    /// discards the rest - that is what makes the duplicates legal rather
    /// than an error.
    ///
    /// `swift::threading::fatal` is compiled into both `libswiftCore.a` and
    /// `libswift_Concurrency.a`, and without this a static Swift link stops
    /// with "defined in both", which is a true sentence about a situation
    /// every linker is expected to resolve.
    group: Option<String>,
    /// Whether this section lost its group and is therefore not in the image.
    discarded: bool,
    /// Where this section landed in the output, filled in during layout.
    placed_at: u64,
    /// WHICH SEGMENT IT LANDED IN, RECORDED RATHER THAN INFERRED.
    ///
    /// The relocation pass used to decide this from `SHF_WRITE`, which is
    /// right for every section until one is placed somewhere its flags do
    /// not imply - and `.init_array` is exactly that: it is grouped into
    /// the data segment for its bounds to mean anything, whether or not it
    /// is writable. A read-only one was then patched in the code segment
    /// at an offset belonging to the data segment, which writes real bytes
    /// over real instructions and crashes somewhere unrelated.
    in_data: bool,
}

/// One symbol of one input object.
#[derive(Debug)]
struct InSymbol {
    name: String,
    value: u64,
    size: u64,
    bind: u8,
    /// `STT_*`, and the only value that matters here is **10,
    /// `STT_GNU_IFUNC`**: the symbol is not a function but a function
    /// that RETURNS the one to call, chosen at startup for the processor
    /// it finds. glibc picks its `memcpy` that way, so a static link
    /// against it cannot ignore them.
    kind: u8,
    /// The input section index it is defined in, or `SHN_UNDEF`.
    shndx: u16,
}

/// One relocation to apply.
#[derive(Debug)]
struct InReloc {
    /// Index into the object's sections: the one being patched.
    target: usize,
    offset: u64,
    kind: u32,
    /// Index into the object's symbols.
    sym: usize,
    addend: i64,
}

/// One relocatable object, parsed.
///
/// `Debug` so that a test can say `expect_err`: the Ok side has to be
/// printable for that, and a refusal with no test behind it is the thing
/// this module exists not to be.
#[derive(Debug)]
struct Object {
    from: PathBuf,
    sections: Vec<InSection>,
    symbols: Vec<InSymbol>,
    relocs: Vec<InReloc>,
}

/// Read one ELF64 relocatable object.
///
/// REFUSES ANYTHING IT IS NOT, BY NAME. A linker handed a dynamic library, a
/// 32-bit object or another architecture's object must say which rather than
/// produce an executable that cannot run - and the three mistakes a caller
/// actually makes are passing an executable, passing an archive, and passing a
/// file from another target.
fn read(path: &Path) -> Result<Object, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if is_archive(&bytes) {
        return Err(format!(
            "{} is an `ar` archive, which `link` takes as an archive rather \
than an object - this is the per-object reader",
            path.display()
        ));
    }
    parse(&path.display().to_string(), &bytes, path.to_path_buf())
}

/// Whether these bytes are an `ar` archive.
///
/// Checked on the MAGIC and not the extension: a `.a` is conventional and not
/// required, and the four bytes are definitive.
pub fn is_archive(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && &bytes[0..8] == b"!<arch>\n"
}

/// One ELF64 relocatable object from bytes already in hand.
///
/// Split out from [`read`] so that an archive member can be parsed without
/// being written to a file first. An archive holds its members inline and
/// copying each one to disk to read it back would be the only reason this
/// function does not exist.
fn parse(name: &str, bytes: &[u8], from: PathBuf) -> Result<Object, String> {
    // THE MAGIC BEFORE THE LENGTH, and the test caught it the other way
    // round: an `ar` header is eight bytes, so a length check first answers
    // "8 bytes is not an ELF object" about a file whose first four bytes say
    // exactly what it is. A refusal that names the wrong problem sends the
    // reader to the wrong place.
    if bytes.len() < 4 || &bytes[0..4] != b"\x7fELF" {
        return Err(format!("{name}: not an ELF file"));
    }
    if bytes.len() < 64 {
        return Err(format!(
            "{name}: {} bytes is not an ELF object - the header alone is 64",
            bytes.len()
        ));
    }
    if bytes[4] != ELFCLASS64 {
        return Err(format!("{name}: not 64-bit"));
    }
    if bytes[5] != ELFDATA2LSB {
        return Err(format!("{name}: not little-endian"));
    }
    let etype = u16le(&bytes, 16)?;
    // A SHARED OBJECT SAYS SO IN ITS OWN WORDS - G-41. It is a legitimate
    // thing to put on a link line and this linker cannot yet take one: a
    // `.so` contributes no code, it contributes the names it publishes plus a
    // `DT_NEEDED` recording that the PROGRAM must load it at start-up, and
    // that means a dynamic executable - `PT_INTERP`, a procedure linkage
    // table, a `.rela.plt` and a `.dynamic` of its own. Writing one is the
    // half of G-41 that is still open; `-shared`, which writes a `.so`, is
    // the half that is done.
    if etype == ET_DYN {
        return Err(format!(
            "{name}: a shared object, and this links statically. Its code is not \
copied into a program - the program records that it needs this library and the \
loader maps it at start-up, which takes a dynamic executable this linker does \
not write yet. An `ar` archive of the same code links today, and `-shared` \
writes one of these"
        ));
    }
    if etype != ET_REL {
        return Err(format!(
            "{name}: this is ELF type {etype} and a linker's input is type \
{ET_REL}, a relocatable object. Type {ET_EXEC} is an executable, which is what \
comes OUT"
        ));
    }
    if u16le(&bytes, 18)? != EM_X86_64 {
        return Err(format!("{name}: not x86-64"));
    }

    let shoff = u64le(&bytes, 40)? as usize;
    let shentsize = u16le(&bytes, 58)? as usize;
    let shnum = u16le(&bytes, 60)? as usize;
    let shstrndx = u16le(&bytes, 62)? as usize;
    if shentsize < 64 {
        return Err(format!("{name}: section headers are {shentsize} bytes"));
    }

    // The section header string table first, so every section can be named.
    let sh = |i: usize| -> Result<usize, String> {
        let at = shoff + i * shentsize;
        if at + shentsize > bytes.len() {
            return Err(format!("{name}: section header {i} is past the end"));
        }
        Ok(at)
    };
    let shstr = {
        let at = sh(shstrndx)?;
        let off = u64le(&bytes, at + 24)? as usize;
        let size = u64le(&bytes, at + 32)? as usize;
        bytes
            .get(off..off + size)
            .ok_or_else(|| format!("{name}: the section name table is past the end"))?
            .to_vec()
    };
    let strat = |tab: &[u8], at: usize| -> String {
        let end = tab[at.min(tab.len())..]
            .iter()
            .position(|b| *b == 0)
            .map(|p| at + p)
            .unwrap_or(tab.len());
        String::from_utf8_lossy(&tab[at.min(tab.len())..end]).to_string()
    };

    let mut sections = Vec::new();
    for i in 0..shnum {
        let at = sh(i)?;
        let nameoff = u32le(&bytes, at)? as usize;
        let kind = u32le(&bytes, at + 4)?;
        let flags = u64le(&bytes, at + 8)?;
        let off = u64le(&bytes, at + 24)? as usize;
        let size = u64le(&bytes, at + 32)?;
        let align = u64le(&bytes, at + 48)?.max(1);
        let data = if kind == SHT_NOBITS || size == 0 {
            Vec::new()
        } else {
            bytes
                .get(off..off + size as usize)
                .ok_or_else(|| {
                    format!("{name}: section {i} claims {size} bytes at {off}, past the end")
                })?
                .to_vec()
        };
        sections.push(InSection {
            name: strat(&shstr, nameoff),
            kind,
            flags,
            data,
            size,
            align,
            group: None,
            discarded: false,
            placed_at: 0,
            in_data: false,
        });
    }

    // The symbol table, and the string table it names.
    let mut symbols = Vec::new();
    for i in 0..shnum {
        if sections[i].kind != SHT_SYMTAB {
            continue;
        }
        let at = sh(i)?;
        let link = u32le(&bytes, at + 40)? as usize;
        let entsize = u64le(&bytes, at + 56)? as usize;
        if entsize < 24 {
            return Err(format!("{name}: symbols are {entsize} bytes each"));
        }
        let strtab = sections
            .get(link)
            .filter(|s| s.kind == SHT_STRTAB)
            .map(|s| s.data.clone())
            .ok_or_else(|| format!("{name}: the symbol table names no string table"))?;
        let d = &sections[i].data;
        let count = d.len() / entsize;
        for k in 0..count {
            let b = k * entsize;
            let nameoff = u32le(d, b)? as usize;
            let info = d[b + 4];
            symbols.push(InSymbol {
                name: strat(&strtab, nameoff),
                value: u64le(d, b + 8)?,
                size: u64le(d, b + 16)?,
                bind: info >> 4,
                kind: info & 0xf,
                shndx: u16le(d, b + 6)?,
            });
        }
        break;
    }

    // THE COMDAT GROUPS. A group section's `sh_info` is the index of the
    // symbol whose name is the group's signature, and its data is a flag word
    // followed by the indices of the sections in the group. Every copy of a
    // C++ inline function, template instantiation or vtable arrives in such a
    // group, and the linker's job is to keep one per signature.
    //
    // Only `GRP_COMDAT` groups are discardable. A group without that flag is
    // a set of sections that must be kept or dropped together, which is not
    // the same thing, so it is left alone.
    for i in 0..shnum {
        if sections[i].kind != SHT_GROUP {
            continue;
        }
        let at = sh(i)?;
        let info = u32le(&bytes, at + 44)? as usize;
        let d = sections[i].data.clone();
        if d.len() < 4 {
            continue;
        }
        if u32le(&d, 0)? & GRP_COMDAT == 0 {
            continue;
        }
        let signature = match symbols.get(info) {
            Some(sym) if !sym.name.is_empty() => sym.name.clone(),
            // A group whose signature cannot be named cannot be matched
            // against another object's, so it is kept rather than guessed at.
            _ => continue,
        };
        let mut k = 4;
        while k + 4 <= d.len() {
            let member = u32le(&d, k)? as usize;
            if let Some(sec) = sections.get_mut(member) {
                sec.group = Some(signature.clone());
            }
            k += 4;
        }
    }

    // The relocations. RELA only: our compiler emits explicit addends, and a
    // REL section's implicit addend sits in the target bytes, which is a
    // different read and would be a silent wrong answer rather than an error.
    let mut relocs = Vec::new();
    for i in 0..shnum {
        if sections[i].kind != SHT_RELA {
            continue;
        }
        let at = sh(i)?;
        let info = u32le(&bytes, at + 44)? as usize;
        let entsize = u64le(&bytes, at + 56)?.max(24) as usize;
        let d = &sections[i].data;
        for k in 0..(d.len() / entsize) {
            let b = k * entsize;
            let r_info = u64le(d, b + 8)?;
            relocs.push(InReloc {
                target: info,
                offset: u64le(d, b)?,
                kind: (r_info & 0xffff_ffff) as u32,
                sym: (r_info >> 32) as usize,
                addend: u64le(d, b + 16)? as i64,
            });
        }
    }

    Ok(Object {
        from,
        sections,
        symbols,
        relocs,
    })
}

/// Where a resolved symbol ended up.
struct Placed {
    address: u64,
    /// Which object defined it, for the message when two do.
    from: PathBuf,
    weak: bool,
    /// WHETHER THE DEFINITION THAT WON IS AN IFUNC.
    ///
    /// Not whether any object defines one of that name. The ifunc list used
    /// to be built by scanning every object for a symbol of kind 10, which
    /// is a different question once duplicates are allowed: a name could be
    /// in the list while the definition that actually won came from another
    /// archive and was an ordinary function. glibc's start-up then called
    /// that ordinary function as if it were a resolver - `__nearbyint_c`,
    /// before `main`, with a resolver's arguments - and the program died
    /// somewhere with no connection to the cause.
    ifunc: bool,
}

/// The nine bytes the C runtime would otherwise provide.
///
/// Without libc there is no `_start`, so a freestanding program has an entry
/// point nobody wrote. This is it: call `main`, move its return value into the
/// exit status, and leave through `exit_group` rather than returning to a
/// caller that does not exist.
///
/// `call` takes a 32-bit displacement from the END of the instruction, which
/// is why the relocation for it is computed against `here + 5`.
fn start_stub(main_at: u64, stub_at: u64, tls_end: Option<u64>) -> Vec<u8> {
    let mut code = Vec::new();
    // THE THREAD POINTER, WHEN THERE IS A THREAD-LOCAL TO REACH.
    //
    // In a program linked against libc, glibc's startup reads `PT_TLS`,
    // allocates a block per thread and points `%fs` past it. A freestanding
    // program has nobody to do that, so the first read of a thread-local goes
    // through a null `%fs` and faults.
    //
    // For one thread the template IS the block: pointing `%fs` at its end
    // makes every negative offset land in the template itself. That is only
    // true while there is one thread, which is exactly the case a program
    // with no libc is in.
    if let Some(end) = tls_end {
        code.extend([0xb8, 0x9e, 0x00, 0x00, 0x00]); // mov eax, 158 (arch_prctl)
        code.extend([0xbf, 0x02, 0x10, 0x00, 0x00]); // mov edi, 0x1002 (ARCH_SET_FS)
        code.extend([0x48, 0xbe]); // movabs rsi, imm64
        code.extend(end.to_le_bytes());
        code.extend([0x0f, 0x05]); // syscall
    }
    // call rel32 -> main
    //
    // THE INSTRUCTION'S OWN ADDRESS, CAPTURED BEFORE THE OPCODE GOES IN. A
    // displacement is measured from the END of the five-byte instruction, so
    // it needs where the instruction STARTS - and reading `code.len()` after
    // pushing the opcode makes that one too many. The test caught it by one
    // byte, which in a jump is a signal rather than a message.
    let call_at = stub_at + code.len() as u64;
    code.push(0xe8);
    let disp = (main_at as i64) - (call_at as i64 + 5);
    code.extend((disp as i32).to_le_bytes());
    // mov edi, eax   (the status)
    code.extend([0x89, 0xc7]);
    // mov eax, 231   (exit_group)
    code.extend([0xb8, 0xe7, 0x00, 0x00, 0x00]);
    // syscall
    code.extend([0x0f, 0x05]);
    code
}

/// The members of an `ar` archive, in order.
///
/// The format is eight bytes of magic and then, for each member, a 60-byte
/// header of SPACE-PADDED ASCII followed by its bytes padded to an even
/// length. Nothing in it is binary, which makes it readable and makes every
/// field a parse that can fail on whitespace.
///
/// GNU's long names are the part that catches people: a name longer than
/// fifteen characters is stored in a member called `//` and the header holds
/// `/offset` into it. A reader that takes the header at face value gets
/// `/1234` as a filename and reports the wrong member in every message.
pub fn ar_members(name: &str, bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    let mut at = 8usize;
    let mut longnames: Vec<u8> = Vec::new();
    while at + 60 <= bytes.len() {
        let hdr = &bytes[at..at + 60];
        if &hdr[58..60] != b"`\n" {
            return Err(format!(
                "{name}: the member header at byte {at} does not end with the \
two bytes every one of them ends with, so the walk has lost its place"
            ));
        }
        let field = |lo: usize, hi: usize| {
            String::from_utf8_lossy(&hdr[lo..hi]).trim().to_string()
        };
        let raw = field(0, 16);
        let size: usize = field(48, 58)
            .parse()
            .map_err(|_| format!("{name}: the member at {at} has an unreadable size"))?;
        let data_at = at + 60;
        let data = bytes
            .get(data_at..data_at + size)
            .ok_or_else(|| format!("{name}: the member at {at} runs past the end"))?
            .to_vec();

        if raw == "//" {
            // The long-name table, which must be read before any member that
            // refers into it - and GNU always writes it first.
            longnames = data;
        } else if raw == "/" || raw == "/SYM64/" {
            // The symbol index. Deliberately not used: it is a cache of what
            // the members' own symbol tables say, and reading the members is
            // the one source that cannot be stale. A linker that trusted a
            // stale index would leave symbols undefined that are right there.
        } else {
            let member = if let Some(off) = raw.strip_prefix('/') {
                let off: usize = off.parse().map_err(|_| {
                    format!("{name}: the member at {at} names `{raw}`, which is \
neither a name nor an offset into the long-name table")
                })?;
                let end = longnames[off.min(longnames.len())..]
                    .iter()
                    .position(|b| *b == b'/' || *b == b'\n')
                    .map(|p| off + p)
                    .unwrap_or(longnames.len());
                String::from_utf8_lossy(&longnames[off.min(longnames.len())..end]).to_string()
            } else {
                raw.trim_end_matches('/').to_string()
            };
            out.push((member, data));
        }
        // Members are padded to an even boundary and the pad byte is not
        // counted in the size.
        at = data_at + size + (size % 2);
    }
    Ok(out)
}

/// Every global symbol an object defines.
fn defines(o: &Object) -> Vec<String> {
    o.symbols
        .iter()
        .filter(|s| {
            !s.name.is_empty()
                && s.bind != STB_LOCAL
                && s.shndx != SHN_UNDEF
        })
        .map(|s| s.name.clone())
        .collect()
}

/// Every symbol these objects want and none of them defines.
fn still_wanted(objs: &[Object]) -> std::collections::BTreeSet<String> {
    let mut have = std::collections::BTreeSet::new();
    for o in objs {
        for n in defines(o) {
            have.insert(n);
        }
    }
    let mut want = std::collections::BTreeSet::new();
    for o in objs {
        for s in &o.symbols {
            if s.name.is_empty() || s.shndx != SHN_UNDEF || s.bind == STB_WEAK {
                continue;
            }
            if !have.contains(&s.name) {
                want.insert(s.name.clone());
            }
        }
    }
    want
}

/// Link relocatable objects into a static executable.
///
/// The order of the work is the order it has to be: everything is placed
/// before any relocation is applied, because a relocation needs the final
/// address of its target and a target may be in an object not yet read.
/// The paths named by a GNU ld script, in order.
///
/// Not every `.a` on a GNU system is an archive. Ubuntu ships `libm.a` as a
/// text file holding `GROUP ( libm-2.39.a libmvec.a )`, which is a linker
/// script: a way of saying "these two, together" without a combined archive.
/// A linker that only knows ELF and `ar` reports `libm.a: not an ELF file` and
/// cannot link anything that uses `sqrt`.
///
/// This reads the two directives that name inputs and ignores the rest.
/// `OUTPUT_FORMAT` is the only other one these files carry, and it says
/// `elf64-x86-64`, which is the sole format we emit.
fn ld_script_inputs(name: &str, text: &str) -> Result<Vec<String>, String> {
    // Comments first, so a path inside one cannot be taken for an input.
    let mut clean = String::new();
    let mut rest = text;
    while let Some(open) = rest.find("/*") {
        clean.push_str(&rest[..open]);
        clean.push(' ');
        match rest[open + 2..].find("*/") {
            Some(close) => rest = &rest[open + 2 + close + 2..],
            None => {
                return Err(format!(
                    "{name} is a linker script with a comment that is opened and never closed, so the rest of the file cannot be read"
                ))
            }
        }
    }
    clean.push_str(rest);

    let mut out: Vec<String> = Vec::new();
    let bytes: Vec<char> = clean.chars().collect();
    let mut i = 0usize;
    while i < bytes.len() {
        let at_word = |w: &str| {
            clean.len() >= i + w.len()
                && bytes[i..i + w.len()].iter().collect::<String>() == *w
                && (i == 0 || !bytes[i - 1].is_alphanumeric() && bytes[i - 1] != '_')
        };
        let keyword = if at_word("INPUT") {
            Some(5)
        } else if at_word("GROUP") {
            Some(5)
        } else {
            None
        };
        let Some(k) = keyword else {
            i += 1;
            continue;
        };
        // Everything up to the matching close paren is a list of inputs.
        let mut j = i + k;
        while j < bytes.len() && bytes[j].is_whitespace() {
            j += 1;
        }
        if j >= bytes.len() || bytes[j] != '(' {
            i += k;
            continue;
        }
        let mut depth = 0i32;
        let start = j + 1;
        let mut end = None;
        while j < bytes.len() {
            match bytes[j] {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                _ => {}
            }
            j += 1;
        }
        let Some(end) = end else {
            return Err(format!(
                "{name} is a linker script whose input list is opened and never closed, so which files it names cannot be known"
            ));
        };
        let list: String = bytes[start..end].iter().collect();
        for tok in list.split(|c: char| c.is_whitespace() || c == ',') {
            let tok = tok.trim().trim_matches('"');
            if tok.is_empty() {
                continue;
            }
            // `AS_NEEDED(...)` wraps names; the wrapper is about whether a
            // SHARED library is recorded as a dependency, which cannot arise
            // in a static link, so the names inside it are taken plainly.
            let tok = tok
                .trim_start_matches("AS_NEEDED")
                .trim_start_matches('(')
                .trim_end_matches(')');
            if tok.is_empty() {
                continue;
            }
            if tok.starts_with('-') {
                return Err(format!(
                    "{name} is a linker script naming `{tok}`, a library to be found by searching directories. This linker is given its inputs as paths and has no search path to resolve that against. Pass the file itself."
                ));
            }
            out.push(tok.to_string());
        }
        i = end + 1;
    }
    Ok(out)
}

/// A PATH NAMED INSIDE A LINKER SCRIPT IS A PATH ON THE MACHINE THAT WROTE IT.
///
/// Ubuntu's `libm.a` says `GROUP ( /usr/lib/x86_64-linux-gnu/libm-2.39.a ... )`
/// and that is the only spelling it has. On the machine those paths describe,
/// opening them as written is right and this name is never set.
///
/// Linking FOR that machine FROM another one, they are true and absent.
/// MEASURED: tools/layer.sh asks this linker for a static program from inside
/// WSL while the binary runs on Windows, and the link stopped at
/// `/usr/lib/x86_64-linux-gnu/libm-2.39.a: The system cannot find the path
/// specified` - a file that is there, under a name this host does not have.
/// The command line can be translated by the caller and the inside of a
/// script cannot: nothing knows those paths until the script is read, here.
///
/// So a root may be declared, and an input that will not open as written is
/// looked for under it. `ld --sysroot` answers the same question the same way.
/// As written always wins, so a host where the paths are real behaves exactly
/// as it did.
pub const ROOT_ENV: &str = "LIBRARIAN_ROOT";

/// The declared root, if one is. Blank is the same as unset, as it is for
/// every other declared name in this tree.
pub(crate) fn declared_root() -> Option<PathBuf> {
    std::env::var(ROOT_ENV)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// An input as written, or the same input under a declared root when this host
/// does not have it as written.
///
/// AS WRITTEN WINS, and the order is the whole of the safety here. A machine
/// that really has the file reads its own copy and nothing about this changes
/// for it; a root holding an older copy of a file the machine also has cannot
/// quietly take precedence over it. Only an absolute path is rooted: a
/// relative one is relative to where the caller already stands, and prefixing
/// that would be inventing a location.
pub(crate) fn rooted(p: &Path, root: Option<&Path>) -> PathBuf {
    if p.exists() {
        return p.to_path_buf();
    }
    let Some(root) = root else {
        return p.to_path_buf();
    };
    let text = p.to_string_lossy();
    if !(text.starts_with('/') || text.starts_with('\\')) {
        return p.to_path_buf();
    }
    let candidate = root.join(text.trim_start_matches(['/', '\\']));
    if candidate.exists() {
        candidate
    } else {
        // Neither place has it, so the error names the path the script does -
        // the one the reader can look up in the script.
        p.to_path_buf()
    }
}

/// Expand any linker scripts among the inputs into the files they name.
fn expand_inputs(objects: &[PathBuf], root: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    fn walk(
        p: &Path,
        depth: usize,
        out: &mut Vec<PathBuf>,
        root: Option<&Path>,
    ) -> Result<(), String> {
        if depth > 8 {
            return Err(format!(
                "{}: linker scripts are nested more than eight deep, which is a loop rather than a library",
                p.display()
            ));
        }
        let resolved = rooted(p, root);
        let p = resolved.as_path();
        let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let is_elf = bytes.len() >= 4 && &bytes[0..4] == b"ELF";
        if is_elf || is_archive(&bytes) {
            out.push(p.to_path_buf());
            return Ok(());
        }
        let text = String::from_utf8_lossy(&bytes);
        let named = ld_script_inputs(&p.display().to_string(), &text)?;
        if named.is_empty() {
            return Err(format!(
                "{}: not an ELF file, not an `ar` archive, and not a linker script naming any input either",
                p.display()
            ));
        }
        for n in named {
            walk(Path::new(&n), depth + 1, out, root)?;
        }
        Ok(())
    }
    let mut out = Vec::new();
    for p in objects {
        walk(p, 0, &mut out, root)?;
    }
    Ok(out)
}

/// What a link produces.
///
/// An executable is laid out at a fixed address and begins at an entry point.
/// A shared object is laid out from ZERO and begins nowhere: the loader maps
/// it where it likes and finds everything through the dynamic section, so the
/// two differ in the image base, the entry, the ELF type, four sections and
/// one segment - and in nothing else. One layout engine does both, because a
/// second copy of the placement rules would be a second set of bugs.
pub enum Output {
    /// A program, laid out at [`IMAGE_BASE`] and entered at `_start`.
    Executable,
    /// A shared object with this SONAME, which is the name a program linked
    /// against it records and asks the loader for.
    Shared { soname: String },
    /// A POSITION-INDEPENDENT EXECUTABLE, which is a program with a shared
    /// object's layout: laid out from zero, mapped wherever the kernel likes,
    /// and entered at `_start` all the same.
    ///
    /// The whole cost of it is that every absolute address this linker writes
    /// into the image is then wrong, so the image has to carry a relocation
    /// per occurrence for the startup code to redo - 1,140 of them in a
    /// printf program against glibc, measured. glibc's `rcrt1.o` is the
    /// startup object that does that work, which is why `-pie` changes which
    /// file is on the link line as well as what comes out.
    Pie,
}

/// Link to an executable, which is what every caller but `-shared` wants.
pub fn link(objects: &[PathBuf], output: &Path, explain: bool) -> Result<(), String> {
    link_as(objects, output, explain, Output::Executable)
}

pub fn link_as(
    objects: &[PathBuf],
    output: &Path,
    explain: bool,
    kind: Output,
) -> Result<(), String> {
    // THE IMAGE BASE IS THE WHOLE DIFFERENCE AT THE BOTTOM. A shared object
    // laid out at a fixed address would load at that address only when
    // nothing else wanted it, so it is laid out from zero and every reference
    // inside it has to be relative. Our code generator emits `lea sym(%rip)`
    // rather than an absolute address, which is what makes that possible -
    // and the relocation pass below refuses, by name, anything that would
    // need an absolute address written into the image.
    let shared = matches!(kind, Output::Shared { .. });
    let pie = matches!(kind, Output::Pie);
    // BOTH ARE LAID OUT FROM ZERO, and that is the one thing a library and a
    // position-independent program have in common: neither knows where it
    // will be.
    let image_base = if shared || pie { 0 } else { IMAGE_BASE };
    if objects.is_empty() {
        return Err("nothing to link: no objects were given".into());
    }
    // OBJECTS ARE TAKEN, ARCHIVE MEMBERS ARE EARNED.
    //
    // That asymmetry is the archive's whole purpose and it is a rule about
    // the OUTPUT, not an optimisation: an object named on the command line is
    // in the program whether anything references it, and a member is in only
    // if something still wants a symbol it defines. Taking every member of
    // libc would link the entire C library into a program that calls one
    // function.
    let mut objs: Vec<Object> = Vec::new();
    let mut shelved: Vec<Object> = Vec::new();
    let root = declared_root();
    let objects = expand_inputs(objects, root.as_deref())?;
    for p in &objects {
        let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        if is_archive(&bytes) {
            for (member, mb) in ar_members(&p.display().to_string(), &bytes)? {
                // A member that is NOT ELF is skipped: real archives carry
                // stray files and refusing libc over its README would be
                // absurd. A member that IS ELF and will not parse is a
                // different thing entirely and its error is propagated.
                //
                // THE FIRST VERSION SWALLOWED BOTH, with `if let Ok(o) =
                // parse(..)`, and that is a silent wrong answer of the worst
                // kind: the member vanishes, its symbols vanish with it, and
                // the link fails later complaining about a symbol that is
                // sitting right there in the archive. Which is exactly how it
                // presented - as a thread-local nothing defined.
                let named = format!("{}({member})", p.display());
                if mb.len() >= 4 && &mb[0..4] == b"\x7fELF" {
                    shelved.push(parse(&named, &mb, PathBuf::from(&named))?);
                }
            }
        } else {
            objs.push(parse(&p.display().to_string(), &bytes, p.clone())?);
        }
    }

    // TO A FIXPOINT, because a member pulled in for one symbol brings its own
    // undefined ones with it. One pass would link a program that references
    // `printf` and leave whatever `printf` itself calls unresolved.
    loop {
        let want = still_wanted(&objs);
        if want.is_empty() {
            break;
        }
        let mut took = false;
        let mut i = 0;
        while i < shelved.len() {
            if defines(&shelved[i]).iter().any(|n| want.contains(n)) {
                objs.push(shelved.remove(i));
                took = true;
            } else {
                i += 1;
            }
        }
        if !took {
            break;
        }
    }

    // ---- KEEP ONE COMDAT GROUP PER SIGNATURE, DISCARD THE REST
    //
    // This runs before anything is placed, because a discarded section must
    // contribute neither bytes nor symbols. The first object to carry a
    // signature wins, which is what gives a deterministic image: the order is
    // the command line's.
    let mut kept: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut discarded_sections = 0usize;
    for oi in 0..objs.len() {
        let mut mine: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for s in &objs[oi].sections {
            if let Some(g) = &s.group {
                mine.insert(g.clone());
            }
        }
        for g in mine {
            let keep = kept.insert(g.clone());
            if keep {
                continue;
            }
            for s in objs[oi].sections.iter_mut() {
                if s.group.as_deref() == Some(g.as_str()) {
                    s.discarded = true;
                    discarded_sections += 1;
                }
            }
        }
    }
    if explain && discarded_sections > 0 {
        println!(
            "discarded {discarded_sections} section(s) from duplicate COMDAT \
groups, keeping one copy of each"
        );
    }

    // ---------------------------------------------------------------- layout
    //
    // Two segments, because there are two kinds of permission a static
    // freestanding program needs: executable code with its read-only data,
    // and writable data. Sections are grouped by permission rather than by
    // name so that a section this linker has never heard of still lands
    // somewhere sensible.
    // THE IFUNCS, COLLECTED BEFORE ANYTHING IS PLACED, because each one needs
    // room in the code segment and two entries in the data segment.
    //
    // An ifunc is a symbol whose definition is a function that RETURNS the
    // real function, chosen at startup for the processor it finds. glibc's
    // `strlen` and `memcpy` are ifuncs. Nothing can call one directly: the
    // call has to go through a slot, and something has to run the resolver and
    // fill the slot before `main`.
    //
    // In a static image that something is glibc's own startup, which walks
    // `__rela_iplt_start..__rela_iplt_end` calling each resolver and storing
    // what it returns. So this linker owes three things per ifunc: a stub to
    // call, a slot for the stub to jump through, and an entry in that table.
    //
    // KEYED BY NAME, and the limit is stated: a local ifunc would need the
    // (object, symbol) key the thread-local table uses. glibc's are all
    // global, and a local one would be a symbol only its own object can call,
    // which is not what an ifunc is for.
    // AN IFUNC IS A NAME WHOSE WINNING DEFINITION IS ONE, not a name some
    // object somewhere defines as one.
    //
    // This used to scan every object for a symbol of kind 10 and take the
    // name. That is a different question once duplicate definitions resolve
    // to the first: a name could be on the ifunc list while the definition
    // that actually won came from another archive and was an ordinary
    // function. glibc's start-up walks the table calling each entry as a
    // resolver, so it called an ordinary function with a resolver's
    // arguments - __nearbyint_c, before main - and the program died with
    // nothing in the failure pointing back here.
    //
    // The winner is decided by the same rule the definition pass uses, first
    // in command-line order, so the two cannot disagree. Deciding it later
    // would be too late: the slot table and the stubs are sized from this.
    let mut first_kind: BTreeMap<String, u8> = BTreeMap::new();
    let mut ifuncs: Vec<String> = Vec::new();
    for o in &objs {
        for sym in &o.symbols {
            if sym.shndx == SHN_UNDEF || sym.name.is_empty() {
                continue;
            }
            if first_kind.contains_key(&sym.name) {
                continue;
            }
            first_kind.insert(sym.name.clone(), sym.kind);
            if sym.kind == STT_GNU_IFUNC {
                ifuncs.push(sym.name.clone());
            }
        }
    }

    let exec_at = image_base + PAGE;
    let mut cursor = exec_at;
    let mut text_bytes: Vec<u8> = Vec::new();

    // SECTION NAME BEFORE OBJECT ORDER.
    //
    // A linker groups the input sections by name and concatenates each group in
    // command-line order. It does not walk the objects and emit whatever it
    // finds in each. The difference is not cosmetic, because one function can
    // be built from fragments in different objects: glibc assembles `_init`
    // from `crti.o`, which carries the prologue and the body, and `crtn.o`,
    // which carries `add $8,%rsp; ret`. Placing section by object put four
    // hundred objects between the two halves, so `_init` ran its prologue and
    // then fell into the two bytes of padding after it, which decode as
    // `add %al,(%rax)` and fault with `%rax` zero. `.fini` is built the same
    // way and would have failed next.
    //
    // The rank is the name's first appearance, and the sort is stable, so
    // command-line order survives inside each group.
    let mut rank: BTreeMap<String, usize> = BTreeMap::new();
    let mut plan: Vec<(usize, usize, usize)> = Vec::new();
    for oi in 0..objs.len() {
        for si in 0..objs[oi].sections.len() {
            let s = &objs[oi].sections[si];
            if s.discarded
                || s.flags & SHF_ALLOC == 0
                || s.flags & SHF_WRITE != 0
                || s.kind == SHT_NOBITS
            {
                continue;
            }
            let next = rank.len();
            let r = *rank.entry(s.name.clone()).or_insert(next);
            plan.push((r, oi, si));
        }
    }
    plan.sort_by_key(|&(r, _, _)| r);
    for (_, oi, si) in plan {
        let align = objs[oi].sections[si].align.max(1);
        let pad = (align - (cursor % align)) % align;
        text_bytes.extend(std::iter::repeat(0u8).take(pad as usize));
        cursor += pad;
        objs[oi].sections[si].placed_at = cursor;
        objs[oi].sections[si].in_data = false;
        let data = objs[oi].sections[si].data.clone();
        text_bytes.extend(&data);
        cursor += data.len() as u64;
    }

    // The stub goes last in the executable segment, so it can be given main's
    // final address.
    let pad = (16 - (cursor % 16)) % 16;
    text_bytes.extend(std::iter::repeat(0u8).take(pad as usize));
    cursor += pad;
    let stub_at = cursor;
    // Room for the longest stub: fourteen bytes without a thread pointer
    // and thirty-six with one, rounded up so what follows stays aligned.
    // AND THE BYTES RESERVED, NOT JUST THE ADDRESS. The original relied on the
    // stub write resizing the buffer afterwards, which left `text_bytes` 64
    // bytes shorter than `cursor` said - so the first thing appended after it
    // landed 64 bytes early. It surfaced as "the stub for `strcpy` is past the
    // code segment", which is the symptom of a cursor and a buffer that have
    // stopped agreeing.
    text_bytes.extend(std::iter::repeat(0u8).take(64));
    cursor += 64;
    debug_assert_eq!(
        text_bytes.len() as u64,
        cursor - exec_at,
        "the code buffer and the cursor must agree"
    );

    // ONE STUB PER IFUNC, IN THE CODE SEGMENT. Six bytes - `jmp *disp(%rip)`
    // - rounded to eight so each stub is aligned and the arithmetic below is
    // a multiplication rather than a running total.
    let plt_at = cursor;
    let plt_stride = 8u64;
    let plt_bytes = ifuncs.len() as u64 * plt_stride;
    text_bytes.extend(std::iter::repeat(0u8).take(plt_bytes as usize));
    cursor += plt_bytes;

    // Writable data on its own page, so the segment permissions can differ.
    let data_at = (cursor + PAGE - 1) / PAGE * PAGE + PAGE;
    let mut dcursor = data_at;
    let mut data_bytes: Vec<u8> = Vec::new();
    // THE INITIALISER ARRAYS FIRST, EACH KIND CONTIGUOUS, BECAUSE THEIR
    // BOUNDS ARE SYMBOLS.
    //
    // `__init_array_start` and `__init_array_end` are defined by the LINKER,
    // not by any object, and glibc's startup walks between them calling every
    // function it finds. That only works if every `.init_array` from every
    // object sits in one run with nothing else in it - so these are placed in
    // their own passes before the general one, and the addresses either side
    // become the symbols.
    //
    // The name can carry a priority - `.init_array.00100` runs before plain
    // `.init_array` - so within a group they are placed in name order.
    let array_groups = [".preinit_array", ".init_array", ".fini_array"];
    let mut array_bounds: Vec<(u64, u64)> = Vec::new();
    for g in array_groups {
        let mut members: Vec<(usize, usize, String)> = Vec::new();
        for oi in 0..objs.len() {
            for si in 0..objs[oi].sections.len() {
                let s = &objs[oi].sections[si];
                if s.discarded || s.flags & SHF_ALLOC == 0 || s.flags & SHF_TLS != 0 {
                    continue;
                }
                if s.name == g || s.name.starts_with(&format!("{g}.")) {
                    members.push((oi, si, s.name.clone()));
                }
            }
        }
        members.sort_by(|a, b| a.2.cmp(&b.2));
        let p = (8 - (dcursor % 8)) % 8;
        data_bytes.extend(std::iter::repeat(0u8).take(p as usize));
        dcursor += p;
        let start = dcursor;
        for (oi, si, _) in members {
            let (align, kind, size) = {
                let s = &objs[oi].sections[si];
                (s.align.max(1), s.kind, s.size)
            };
            let p = (align - (dcursor % align)) % align;
            data_bytes.extend(std::iter::repeat(0u8).take(p as usize));
            dcursor += p;
            objs[oi].sections[si].placed_at = dcursor;
            objs[oi].sections[si].in_data = true;
            if kind == SHT_NOBITS {
                data_bytes.extend(std::iter::repeat(0u8).take(size as usize));
            } else {
                let data = objs[oi].sections[si].data.clone();
                data_bytes.extend(&data);
            }
            dcursor += size;
        }
        array_bounds.push((start, dcursor));
    }

    for oi in 0..objs.len() {
        for si in 0..objs[oi].sections.len() {
            // The facts are taken out before anything is written back,
            // because the section is borrowed to read them and borrowed again
            // to record where it landed.
            let (flags, align, kind, size, name) = {
                let s = &objs[oi].sections[si];
                (s.flags, s.align.max(1), s.kind, s.size, s.name.clone())
            };
            // A TLS SECTION IS WRITABLE AND IS NOT PLACED HERE. `.tdata`
            // carries ALLOC and WRITE like any data section, so this loop
            // would lay it out as ordinary memory - and then the template
            // below would lay it out again. One variable, two homes, and the
            // one the relocations point at is not the one the thread gets.
            if flags & SHF_ALLOC == 0 || flags & SHF_WRITE == 0 || flags & SHF_TLS != 0 {
                continue;
            }
            // And an array section was already placed in its own pass.
            if array_groups
                .iter()
                .any(|g| name == *g || name.starts_with(&format!("{g}.")))
            {
                continue;
            }
            let p = (align - (dcursor % align)) % align;
            data_bytes.extend(std::iter::repeat(0u8).take(p as usize));
            dcursor += p;
            objs[oi].sections[si].placed_at = dcursor;
            objs[oi].sections[si].in_data = true;
            if kind == SHT_NOBITS {
                // .bss occupies memory and no file bytes. Written as zeroes
                // here rather than given a smaller p_filesz, because one
                // segment holding both would otherwise need the bss last.
                data_bytes.extend(std::iter::repeat(0u8).take(size as usize));
            } else {
                let data = objs[oi].sections[si].data.clone();
                data_bytes.extend(&data);
            }
            dcursor += size;
        }
    }

    // THE THREAD-LOCAL TEMPLATE, LAID OUT TOGETHER AND DESCRIBED BY ITS OWN
    // PROGRAM HEADER.
    //
    // A `.tdata` is not a variable: it is the bytes each thread's copy starts
    // out holding, and `.tbss` is the zeroed part of the same template. They
    // have to be contiguous and they have to be findable, because in a static
    // program glibc's own startup reads `PT_TLS` out of the program headers to
    // work out how much to allocate per thread. Without that header libc
    // allocates nothing and the first use of `errno` writes through a null
    // thread pointer.
    //
    // ON x86-64 THE THREAD POINTER SITS PAST THE END OF THE BLOCK - variant
    // II - so every offset into it is NEGATIVE. A variable at offset `o` in a
    // block of size `n` is at `o - n` from the pointer, and getting that sign
    // wrong reads somebody else's memory rather than faulting.
    let mut tls_align = 1u64;
    let mut tls_size = 0u64;
    let mut tls_bytes: Vec<u8> = Vec::new();
    // TWO PASSES, THE INITIALISED HALF FIRST.
    //
    // `PT_TLS` describes one block with a file length and a memory length, and
    // the loader copies the first `filesz` bytes of it and zeroes the rest.
    // That is only a true description if every `.tdata` in the link precedes
    // every `.tbss`. Walking the objects once and taking whichever TLS section
    // came next interleaved them, so `errno.o`'s four-byte `.tbss` - which is
    // pulled in early - counted towards the offset of every `.tdata` after it
    // while contributing no bytes to copy. The thirteen locale pointers come
    // later, so each was initialised from the wrong eight bytes:
    // `_nl_current_LC_CTYPE` read zero and `__ctype_init` dereferenced it.
    for want_bytes in [true, false] {
        for oi in 0..objs.len() {
            for si in 0..objs[oi].sections.len() {
                let (flags, align, kind, size) = {
                    let s = &objs[oi].sections[si];
                    (s.flags, s.align.max(1), s.kind, s.size)
                };
                if objs[oi].sections[si].discarded || flags & SHF_TLS == 0 {
                    continue;
                }
                if (kind != SHT_NOBITS) != want_bytes {
                    continue;
                }
                tls_align = tls_align.max(align);
                let p = (align - (tls_size % align)) % align;
                tls_size += p;
                // `placed_at` for a TLS section is its offset INSIDE the
                // template, not an address. The relocation arms below are the
                // only readers and they know that; nothing else looks at a TLS
                // section.
                objs[oi].sections[si].placed_at = tls_size;
                if want_bytes {
                    tls_bytes.extend(std::iter::repeat(0u8).take(p as usize));
                    let data = objs[oi].sections[si].data.clone();
                    tls_bytes.extend(&data);
                }
                tls_size += size;
            }
        }
    }
    // Every byte of the template that is in the file is now a prefix of it, so
    // the two lengths are the one cursor measured at two moments.
    let tls_filesz = tls_bytes.len() as u64;
    // And say so out loud, every link, because the failure is silent: an
    // initialised thread-local that lands past `filesz` is zero at run time
    // and nothing complains until something dereferences it.
    for o in objs.iter() {
        for sec in o.sections.iter() {
            if sec.flags & SHF_TLS != 0 && sec.kind != SHT_NOBITS {
                let end = sec.placed_at + sec.size;
                if end > tls_filesz {
                    return Err(format!(
                        "`{}` in {} holds initialised thread-local data at {:#x}..{end:#x} of the template, but only the first {tls_filesz:#x} bytes of the template are in the file. Everything past that is zero in every thread. An initialised TLS section has been laid out after an uninitialised one.",
                        sec.name,
                        o.from.display(),
                        sec.placed_at
                    ));
                }
            }
        }
    }
    let has_tls = tls_size > 0;
    // The template lives in the loaded data segment so that the bytes are in
    // the file; `PT_TLS` is a second description of the same bytes, not a
    // second copy of them.
    let tls_pad = if has_tls {
        (tls_align - (dcursor % tls_align)) % tls_align
    } else {
        0
    };
    data_bytes.extend(std::iter::repeat(0u8).take(tls_pad as usize));
    dcursor += tls_pad;
    let tls_at = dcursor;
    data_bytes.extend(&tls_bytes);
    // THE WHOLE TEMPLATE, NOT JUST ITS INITIALISED HALF.
    //
    // `.tbss` is part of the block every thread gets and carries no bytes in
    // the file, so the template is `tls_size` long in memory and `tls_filesz`
    // long on disk. Advancing the cursor by the file length left the
    // uninitialised half overlapping whatever came next - which was the global
    // offset table.
    //
    // The cost of that was four stages of symptom and most of an evening: GOT
    // slot 4 held `__rela_iplt_end`, a relocation into `.tbss` at offset 0x38
    // landed on it, glibc's ifunc loop compared a start above its end and ran
    // zero times, every ifunc slot stayed null, and the program called address
    // zero inside `__libc_setup_tls`. The buffer-and-cursor check did not
    // catch it either, because both were advanced by the same wrong number.
    data_bytes.extend(std::iter::repeat(0u8).take((tls_size - tls_filesz) as usize));
    dcursor += tls_size;

    /// The offset of a thread-local from the thread pointer.
    ///
    /// Negative, because x86-64 puts the pointer past the end of the block.
    fn tpoff(in_block: u64, block: u64) -> i64 {
        in_block as i64 - block as i64
    }

    // THE GLOBAL OFFSET TABLE, WHICH IS A REAL TABLE AND NOT A RELAXATION.
    //
    // A `GOTPCREL` relocation does not want the symbol's address in the
    // instruction - it wants the address of a SLOT that holds the symbol's
    // address, because in a dynamic link the loader is what fills the slot.
    // Statically nobody fills it later, so this does: one eight-byte slot per
    // symbol, in the writable segment, written after resolution.
    //
    // Two of the four types here are explicitly relaxable - a linker may
    // rewrite `mov sym@GOTPCREL(%rip)` into `lea sym(%rip)` and drop the slot
    // - and plain `GOTPCREL` is not. Doing it one way for all four is less
    // code and one behaviour rather than two, and the cost is eight bytes per
    // symbol in a file that is page-aligned anyway.
    let mut got_syms: Vec<String> = Vec::new();
    for o in &objs {
        for r in &o.relocs {
            if !wants_got(r.kind) {
                continue;
            }
            if let Some(s) = o.symbols.get(r.sym) {
                if !s.name.is_empty() && !got_syms.contains(&s.name) {
                    got_syms.push(s.name.clone());
                }
            }
        }
    }
    let pad = (8 - (dcursor % 8)) % 8;
    data_bytes.extend(std::iter::repeat(0u8).take(pad as usize));
    dcursor += pad;
    // ---- THE THREE RESERVED SLOTS AT THE FRONT OF THE TABLE - G-41.
    //
    // `_GLOBAL_OFFSET_TABLE_[0]` HOLDS THE LINK-TIME ADDRESS OF `_DYNAMIC`,
    // and that is a convention every ELF linker honours and this one did not.
    // It is how a position-independent program finds its own dynamic section
    // before anything has been relocated: glibc's `elf_machine_dynamic()` is
    // `return _GLOBAL_OFFSET_TABLE_[0];` and `_dl_relocate_static_pie` adds
    // the load address to it. With no such symbol the reference resolved to
    // zero, so glibc read the first eight bytes of the ELF HEADER as a
    // pointer to the dynamic section and died inside an assertion two frames
    // deep, which says nothing at all about a missing linker convention.
    //
    // Slots one and two belong to the dynamic linker - the link map and the
    // lazy resolver - and stay zero here, because nothing resolves lazily in
    // an image this linker writes.
    //
    // MEASURED ON THE CONTROL: its `_GLOBAL_OFFSET_TABLE_` is at 0xb2e78 and
    // the eight bytes there read `c8 2c 0b 00 ...`, which is 0xb2cc8, which
    // is where its `_DYNAMIC` is.
    let got_reserved_at = dcursor;
    data_bytes.extend(std::iter::repeat(0u8).take(24));
    dcursor += 24;
    let got_at = dcursor;
    data_bytes.extend(std::iter::repeat(0u8).take(got_syms.len() * 8));
    dcursor += (got_syms.len() * 8) as u64;
    let got_slot = |name: &str| -> Option<u64> {
        got_syms
            .iter()
            .position(|n| n == name)
            .map(|i| got_at + (i * 8) as u64)
    };

    // A SECOND KIND OF SLOT, HOLDING A NUMBER RATHER THAN AN ADDRESS.
    //
    // `GOTTPOFF` asks for a slot too, and what belongs in it is the symbol's
    // offset from the thread pointer - not where the variable is, because
    // there is no single place a thread-local is. Two lists rather than one
    // tagged list, because filling a slot with the wrong KIND of number is
    // the bug that cannot be seen: both are eight bytes and both look
    // plausible.
    // KEYED BY (OBJECT, SYMBOL) AND NOT BY NAME, which is not fussiness: a
    // `static __thread` is a LOCAL symbol, two objects may each have one
    // called `cache`, and they are different variables. A table keyed by name
    // would give them one slot and one of the two would read the other's
    // offset - a wrong answer with no symptom at the link.
    let mut got_tls: Vec<(usize, usize)> = Vec::new();
    for (oi, o) in objs.iter().enumerate() {
        for r in &o.relocs {
            if r.kind != R_X86_64_GOTTPOFF {
                continue;
            }
            if !got_tls.contains(&(oi, r.sym)) {
                got_tls.push((oi, r.sym));
            }
        }
    }
    let tls_got_at = dcursor;
    data_bytes.extend(std::iter::repeat(0u8).take(got_tls.len() * 8));
    dcursor += (got_tls.len() * 8) as u64;

    // THE IFUNC SLOTS AND THE TABLE THAT FILLS THEM.
    //
    // A slot per ifunc, which the stub jumps through and which is NULL in the
    // file - the startup code writes it. And a 24-byte relocation per ifunc
    // for that code to walk: the slot's address, the type, and the resolver's
    // address as the addend.
    //
    // The table is data in this file and a relocation table at the same time,
    // which reads oddly and is exactly what a static ifunc is: a relocation
    // the program applies to itself before `main`.
    let iplt_at = dcursor;
    data_bytes.extend(std::iter::repeat(0u8).take(ifuncs.len() * 8));
    dcursor += (ifuncs.len() * 8) as u64;
    let pad = (8 - (dcursor % 8)) % 8;
    data_bytes.extend(std::iter::repeat(0u8).take(pad as usize));
    dcursor += pad;
    let rela_iplt_at = dcursor;
    data_bytes.extend(std::iter::repeat(0u8).take(ifuncs.len() * 24));
    dcursor += (ifuncs.len() * 24) as u64;
    let rela_iplt_end = dcursor;

    // ---- EVERY ABSOLUTE ADDRESS THIS LINKER WRITES, FOR `-pie` TO UNDO.
    //
    // `R_X86_64_RELATIVE` is the one relocation a position-independent image
    // fixes itself up with, and it says: add the address this image was
    // actually mapped at to the eight bytes here. So every place this linker
    // writes an address needs one, and there are four kinds of place - a
    // relocation of type 64 in an input's data, a global offset table slot,
    // and the two address fields in each ifunc relocation. Recorded as they
    // are written rather than looked for afterwards, because a place that is
    // missed is a pointer that is wrong by however far the image moved.
    let mut relative: Vec<(u64, u64)> = Vec::new();

    // ---- THE DYNAMIC SECTION'S PLACE, RESERVED NOW AND FILLED LAST - G-41.
    //
    // A position-independent program finds its own relocation table through
    // `_DYNAMIC`, and `_DYNAMIC` is a SYMBOL: `rcrt1.o` takes its address and
    // hands it to `_dl_relocate_static_pie`. So the address has to exist
    // before the symbol table below is built, while the CONTENTS cannot be
    // written until the relocation table has been counted. The way out is a
    // fixed-size reservation: ten entries, named one by one where the section
    // is filled, so the number here and the number written there cannot
    // drift without the assertion at the end noticing.
    let (dyn_at_pie, dyn_len_pie) = if pie {
        let pad = (8 - (dcursor % 8)) % 8;
        data_bytes.extend(std::iter::repeat(0u8).take(pad as usize));
        dcursor += pad;
        let at = dcursor;
        let len = DYN_ENTRIES as u64 * 16;
        data_bytes.extend(std::iter::repeat(0u8).take(len as usize));
        dcursor += len;
        (at, len)
    } else {
        (0, 0)
    };

    // THE BUFFER AND THE CURSOR MUST AGREE, CHECKED RATHER THAN ASSUMED.
    //
    // Every write into the data segment is made at `address - data_at` used as
    // an index into `data_bytes`. That is only the same byte if the buffer's
    // length has tracked the cursor at every step - and the code segment had
    // already drifted once, where a reservation advanced the address without
    // extending the bytes.
    //
    // When they drift here the symptom is as bad as it gets: the GOT slot for
    // `__rela_iplt_end` read 0x4b2940 instead of 0x4b6b98 IN THE FILE, so
    // glibc's ifunc loop ran zero times, every ifunc slot stayed null, and the
    // program called address zero inside `__libc_setup_tls`. Nothing about
    // that points at an off-by-N in a buffer length.
    if data_bytes.len() as u64 != dcursor - data_at {
        return Err(format!(
            "the data segment's buffer is {} bytes and its cursor has moved \
{}. Every address written into this segment is an index into that buffer, so \
they have to be the same number",
            data_bytes.len(),
            dcursor - data_at
        ));
    }

    // ------------------------------------------------------------- resolution
    let mut defined: BTreeMap<String, Placed> = BTreeMap::new();
    // A THREAD-LOCAL HAS NO ADDRESS, so it does not belong in the map of
    // addresses. What it has is an offset inside the template, and every
    // thread turns that into a different address. Keeping the two in one map
    // would mean a relocation could resolve a thread-local as though it were
    // a global and write a plausible wrong number.
    let mut tls_offsets: BTreeMap<String, u64> = BTreeMap::new();
    for o in &objs {
        for sym in &o.symbols {
            if sym.name.is_empty() || sym.bind == STB_LOCAL {
                continue;
            }
            if sym.shndx == SHN_UNDEF {
                continue;
            }
            if sym.shndx == SHN_COMMON {
                return Err(format!(
                    "{}: `{}` is a COMMON symbol. These are tentative \
definitions that a linker is supposed to merge and allocate, which this one \
does not do yet - compile with -fno-common to get a real definition",
                    o.from.display(),
                    sym.name
                ));
            }
            let address = if sym.shndx == SHN_ABS {
                sym.value
            } else {
                let s = o
                    .sections
                    .get(sym.shndx as usize)
                    .ok_or_else(|| format!("`{}` names section {}", sym.name, sym.shndx))?;
                if s.discarded || s.flags & SHF_ALLOC == 0 {
                    continue;
                }
                if s.flags & SHF_TLS != 0 {
                    // `placed_at` is the section's offset in the template, so
                    // this is the variable's offset in the template.
                    tls_offsets.insert(sym.name.clone(), s.placed_at + sym.value);
                    continue;
                }
                s.placed_at + sym.value
            };
            let weak = sym.bind == STB_WEAK;
            match defined.get(&sym.name) {
                // A STRONG DEFINITION TWICE IS AN ERROR WHEN BOTH OBJECTS WERE
                // NAMED, AND THE FIRST ONE WINS WHEN A LIBRARY SUPPLIED IT.
                //
                // Two objects on the command line both defining a symbol is a
                // mistake only the caller can resolve, and the two paths are
                // what they need to see. A duplicate that arrives from an
                // ARCHIVE is a different situation and an ordinary one:
                // `__extendhfsf2` is compiled into both `libswiftCore.a` and
                // `libgcc.a`, and `swift::threading::fatal` into both
                // `libswiftCore.a` and `libswift_Concurrency.a`. Refusing
                // those made a static Swift link impossible while `ld` linked
                // it without comment, because a library is an OFFER - the
                // first one to satisfy a symbol settles it and the rest are
                // not consulted again.
                Some(prev) if !prev.weak && !weak => {
                    let from_archive = o.from.to_string_lossy().contains('(');
                    let prev_archive = prev.from.to_string_lossy().contains('(');
                    if !from_archive && !prev_archive {
                        return Err(format!(
                            "`{}` is defined in both {} and {}. Both were named \
on the command line, so which one is meant is not this linker's to choose",
                            sym.name,
                            prev.from.display(),
                            o.from.display()
                        ));
                    }
                    if explain {
                        println!(
                            "`{}` came from {} and again from {}; keeping the first",
                            sym.name,
                            prev.from.display(),
                            o.from.display()
                        );
                    }
                    continue;
                }
                Some(prev) if !prev.weak => continue,
                // A WEAK DEFINITION DOES NOT REPLACE A WEAK DEFINITION.
                //
                // Only a STRONG definition overrides a weak one. Two weak
                // definitions of a name are first-come, the same rule `ld`
                // applies, and this arm was missing - so the last one seen
                // won.
                //
                // glibc defines `nearbyint` twice and both are weak:
                // `s_nearbyint.o` defines it as an IFUNC whose value is the
                // resolver that picks an implementation for the processor,
                // and `s_nearbyint-c.o` defines it as a plain alias of
                // `__nearbyint_c`, the generic implementation. `ld` takes the
                // first, which is the ifunc. This took the second, so
                // `nearbyint` was no longer an ifunc as far as its address
                // was concerned - while it was still ON the ifunc list, which
                // is built from the symbol kinds.
                //
                // The result: an `.rela.iplt` entry whose resolver address
                // was the generic implementation. glibc's start-up calls
                // every entry in that table before `main`, before the thread
                // pointer exists, and `__nearbyint_c` opens by reading the
                // stack guard out of thread-local storage. Segmentation
                // fault inside a maths function, in a program that does no
                // arithmetic, from a line about weak symbols.
                //
                // Three names were affected - `nearbyint`, `nearbyintf64` and
                // `nearbyintf32x` are all aliases of the same pair - and the
                // program faulted on whichever the table reached first.
                Some(prev) if prev.weak && weak => continue,
                _ => {}
            }
            defined.insert(
                sym.name.clone(),
                Placed {
                    address,
                    from: o.from.clone(),
                    weak,
                    ifunc: sym.kind == STT_GNU_IFUNC,
                },
            );
        }
    }

    // SYMBOLS THE LINKER DEFINES, WHICH NO OBJECT CAN.
    //
    // These are part of the contract between a linker and a C runtime, and
    // every one of them is something only the linker knows: where the image
    // starts, where the initialiser arrays begin and end, whether there is a
    // dynamic section. glibc's startup reads all of them, which is why a
    // static link against it fails on seven undefined symbols before it fails
    // on anything interesting.
    //
    // DEFINED WEAK, EVERY ONE. If an object does define one - and some crt
    // files do - the object's definition must win, and a weak definition is
    // how that is said. A strong one here would collide with the real thing
    // and the error would be this linker's own name on both sides.
    {
        let synthetic = PathBuf::from("<linker-defined>");
        let mut define = |name: &str, address: u64| {
            defined.entry(name.to_string()).or_insert(Placed {
                address,
                from: synthetic.clone(),
                weak: true,
                // A symbol the linker defines is never an ifunc.
                ifunc: false,
            });
        };
        define("__ehdr_start", image_base);
        define("__executable_start", image_base);
        // ZERO IN A FIXED-ADDRESS IMAGE, because there is no dynamic section
        // and zero is the answer glibc's startup tests for. In a
        // position-independent one it is the address reserved above, and this
        // is the symbol `rcrt1.o` reads to find the relocation table it has
        // to apply before anything else in the program runs.
        define("_DYNAMIC", if pie { dyn_at_pie } else { 0 });
        for (i, (start, end)) in array_bounds.iter().enumerate() {
            let base = array_groups[i].trim_start_matches('.');
            define(&format!("__{base}_start"), *start);
            define(&format!("__{base}_end"), *end);
        }
        // The ifunc relocation range. EMPTY IS THE RIGHT ANSWER WHEN THERE
        // ARE NO IFUNCS - glibc's loop over it simply does nothing - and the
        // wrong answer when there are, so that case is refused below rather
        // than left to crash on a null slot.
        // The real bounds now. An empty range is still the right answer when
        // there are no ifuncs: glibc's loop over it does nothing.
        // THE BOUNDARIES OF EVERY SECTION WHOSE NAME IS AN IDENTIFIER.
        //
        // An ELF linker synthesises `__start_NAME` and `__stop_NAME` for any
        // section named like a C identifier, so a program can walk a section
        // it filled from several translation units without anybody keeping a
        // list. Swift's runtime is built on it: `swiftrt.o` reads
        // `__start_swift5_type_metadata` and seven more pairs to find the
        // type metadata, and a static Swift link fails on exactly those
        // symbols without this.
        //
        // The sections are grouped by name in the layout above, so each name
        // is one contiguous run and its bounds are the first placed start and
        // the last placed end.
        {
            let mut bounds: BTreeMap<String, (u64, u64)> = BTreeMap::new();
            for o in objs.iter() {
                for sec in o.sections.iter() {
                    if sec.discarded || sec.flags & SHF_ALLOC == 0 || sec.flags & SHF_TLS != 0 {
                        continue;
                    }
                    let ok = !sec.name.is_empty()
                        && sec
                            .name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_')
                        && !sec.name.starts_with(|c: char| c.is_ascii_digit());
                    if !ok {
                        continue;
                    }
                    let start = sec.placed_at;
                    let end = sec.placed_at + sec.size;
                    bounds
                        .entry(sec.name.clone())
                        .and_modify(|b| {
                            b.0 = b.0.min(start);
                            b.1 = b.1.max(end);
                        })
                        .or_insert((start, end));
                }
            }
            for (name, (start, end)) in bounds {
                define(&format!("__start_{name}"), start);
                define(&format!("__stop_{name}"), end);
            }
        }
        // `__dso_handle` is what `__cxa_atexit` is handed to say which image
        // a static destructor belongs to. A single static executable has one,
        // and its address only has to be unique - the image base is the
        // conventional answer.
        define("__dso_handle", image_base);

        // AN ABSENT SECTION STILL HAS BOUNDS, AND THEY ARE EQUAL.
        //
        // `swiftrt.o` reads `__start_swift5_replace` and `__stop_swift5_replace`
        // whether or not anything in the program put a byte in that section -
        // a real binary has it at size zero. The bounds above are defined
        // from the sections that exist; this defines an EMPTY range for every
        // `__start_`/`__stop_` pair something references and no section
        // provides, which is what makes the runtime read "nothing here"
        // rather than fail to link.
        {
            let mut wanted: std::collections::BTreeSet<String> =
                std::collections::BTreeSet::new();
            for o in objs.iter() {
                for sym in o.symbols.iter() {
                    if sym.shndx != SHN_UNDEF || sym.name.is_empty() {
                        continue;
                    }
                    if sym.name.starts_with("__start_") || sym.name.starts_with("__stop_") {
                        wanted.insert(sym.name.clone());
                    }
                }
            }
            for name in wanted.iter() {
                define(name, dcursor);
            }
        }
        // The table's own name, which is the base of the three reserved
        // slots rather than of the per-symbol ones: a reader of
        // `_GLOBAL_OFFSET_TABLE_[0]` means the first reserved slot.
        define("_GLOBAL_OFFSET_TABLE_", got_reserved_at);
        define("__rela_iplt_start", rela_iplt_at);
        define("__rela_iplt_end", rela_iplt_end);
        // `etext` is defined where the other boundaries are, and the unwind
        // header is appended to this segment AFTER this point - so it is
        // recorded from the cursor, which already accounts for everything
        // that will be in the segment, rather than from the buffer's length
        // at this moment.
        define("etext", cursor);
        define("edata", dcursor);
        define("_edata", dcursor);
        define("__bss_start", dcursor);
        define("_end", dcursor);
        define("end", dcursor);
    }

    // THE IFUNCS, WIRED UP NOW THAT EVERY ADDRESS IS KNOWN.
    //
    // THE ORDER MATTERS AND IS THE WHOLE TRICK. The ifunc symbol's own address
    // is the RESOLVER - that is what the definition is - so it has to be read
    // before this loop overwrites the symbol to point at the stub. Read them
    // in the wrong order and every resolver address becomes the address of the
    // stub that calls it, which is a jump to itself.
    let resolvers: Vec<u64> = ifuncs
        .iter()
        .map(|n| defined.get(n).map(|p| p.address).unwrap_or(0))
        .collect();
    for (i, name) in ifuncs.iter().enumerate() {
        let resolver = resolvers[i];
        if resolver == 0 {
            return Err(format!(
                "`{name}` is an ifunc and its resolver has no address, so there \
is nothing for the startup code to call"
            ));
        }
        let slot = iplt_at + (i * 8) as u64;
        let stub = plt_at + i as u64 * plt_stride;

        // `jmp *disp(%rip)` - two opcode bytes then a displacement measured
        // from the end of the six-byte instruction.
        let at = (stub - exec_at) as usize;
        let disp = slot as i64 - (stub as i64 + 6);
        let disp32 = i32::try_from(disp)
            .map_err(|_| format!("the ifunc slot for `{name}` is {disp} bytes from its stub"))?;
        let s = text_bytes
            .get_mut(at..at + 6)
            .ok_or_else(|| format!("the stub for `{name}` is past the code segment"))?;
        s[0] = 0xff;
        s[1] = 0x25;
        s[2..6].copy_from_slice(&disp32.to_le_bytes());

        // The relocation the program applies to itself: where to store the
        // answer, what kind, and whom to ask.
        let r_at = (rela_iplt_at - data_at) as usize + i * 24;
        let e = data_bytes
            .get_mut(r_at..r_at + 24)
            .ok_or_else(|| format!("the ifunc relocation for `{name}` is past the segment"))?;
        e[0..8].copy_from_slice(&slot.to_le_bytes());
        e[8..16].copy_from_slice(&(R_X86_64_IRELATIVE as u64).to_le_bytes());
        e[16..24].copy_from_slice(&resolver.to_le_bytes());
        // BOTH ADDRESSES IN A RELOCATION ARE ADDRESSES. glibc's ifunc loop
        // reads `r_offset` and `r_addend` as they stand and adds no load
        // bias, so in a position-independent image this table has to have
        // been fixed up before that loop runs - which is a relocation
        // pointing at a relocation, and correct.
        if pie {
            relative.push((rela_iplt_at + (i * 24) as u64, slot));
            relative.push((rela_iplt_at + (i * 24) as u64 + 16, resolver));
        }

        // And every reference to the symbol now means the stub.
        if let Some(p) = defined.get_mut(name) {
            p.address = stub;
        }
    }

    // A SHARED OBJECT HAS NO `main` AND MUST NOT BE ASKED FOR ONE. It is
    // entered through whatever a program calls in it, so there is no entry
    // stub to give an address to - and the sixty-four bytes reserved for one
    // above stay reserved and zero rather than being conditionally skipped,
    // because a cursor and a buffer that stop agreeing is the one bug this
    // layout has already paid for once.
    let main_at = if shared {
        0
    } else {
        defined
            .get("main")
            .map(|p| p.address)
            .ok_or("no `main` is defined in any of these objects, so there is \
nothing for the entry stub to call")?
    };

    // THE SLOTS, FILLED NOW THAT EVERY ADDRESS IS KNOWN. A slot left at zero
    // is a null pointer the program dereferences, which is a segfault rather
    // than a link error - so an unresolvable one is reported here instead.
    for (i, name) in got_syms.iter().enumerate() {
        let address = match defined.get(name) {
            Some(p) => p.address,
            // A weak undefined symbol is legitimately zero: that is what
            // `if (sym) sym();` compiles to and the point of a weak symbol.
            None => 0,
        };
        let at = (got_at - data_at) as usize + i * 8;
        let s = data_bytes
            .get_mut(at..at + 8)
            .ok_or_else(|| format!("the table slot for `{name}` is past the segment"))?;
        s.copy_from_slice(&address.to_le_bytes());
        // A ZERO SLOT IS LEFT ALONE, and that is not an optimisation: a weak
        // undefined symbol is legitimately null, and a relocation on it would
        // turn the null into the image's load address - so `if (sym)` would
        // be true and the program would call the start of its own header.
        if pie && address != 0 {
            relative.push((got_at + (i * 8) as u64, address));
        }
    }

    // The thread-local slots, which hold offsets and not addresses.
    for (i, (oi, si)) in got_tls.iter().enumerate() {
        let sym = objs[*oi]
            .symbols
            .get(*si)
            .ok_or_else(|| format!("a thread-local slot names symbol {si}, which is not there"))?;
        // A local one is resolved from its own object's section, a global one
        // from the map - the same split the relocations use.
        let own = objs[*oi]
            .sections
            .get(sym.shndx as usize)
            .filter(|s| s.flags & SHF_TLS != 0);
        let in_block = match own {
            Some(s) if sym.shndx != SHN_UNDEF => Some(s.placed_at + sym.value),
            _ => tls_offsets.get(&sym.name).copied(),
        };
        let off = match in_block {
            Some(o) => tpoff(o, tls_size),
            // A WEAK undefined thread-local is zero, and that is the ABI's
            // answer rather than a guess: the code that references one is
            // required to test it first. glibc leans on this heavily - the
            // locale thread-locals are weak in `setlocale.o` and `uselocale.o`
            // and strong only in the member that defines them, so a weak
            // reference does not pull that member in and must not fail the
            // link.
            None if sym.bind == STB_WEAK => 0,
            // A STRONG one is different. Zero is a real place in the block, so
            // writing it would be a plausible wrong answer rather than an
            // error.
            None => {
                return Err(format!(
                    "`{}` is used as a thread-local and no object defines one. \
Zero would be a valid offset into the block, so there is no safe value to write \
here",
                    sym.name
                ))
            }
        };
        let at = (tls_got_at - data_at) as usize + i * 8;
        let s = data_bytes
            .get_mut(at..at + 8)
            .ok_or_else(|| format!("the thread-local slot for `{}` is past the segment", sym.name))?;
        s.copy_from_slice(&off.to_le_bytes());
    }

    // WHOSE `_start` RUNS, AND IT IS NOT OURS WHEN THERE IS A REAL ONE.
    //
    // Our stub calls `main` and leaves. That is right for a freestanding
    // program and WRONG for one linked against libc: glibc's own `_start`
    // calls `__libc_start_main`, which sets up the thread pointer, applies the
    // ifunc relocations, runs the initialiser arrays and starts stdio - and
    // only then calls `main`. Entering at our stub skips all of it, so the
    // first thing `puts` touches is uninitialised.
    //
    // The symptom was a 748 KB binary that linked cleanly and segfaulted, and
    // nothing in the link could have told us: both stubs are valid code and
    // only one of them is the program's actual beginning.
    // AND A SHARED OBJECT BEGINS NOWHERE. `e_entry` of zero is what the
    // control writes and what the loader expects: there is no `_start` in a
    // library, and naming one would make `ld.so` jump into it.
    let entry = if shared {
        0
    } else {
        match defined.get("_start") {
            Some(p) => p.address,
            None => stub_at,
        }
    };
    let ours_runs = !shared && entry == stub_at;

    if explain {
        // THE TABLE WITH ITS NAMES, which is the one view that could have
        // answered "why is that slot wrong" without a debugger and an hour.
        // A slot is eight bytes with nothing in it to say whose it is.
        println!("global offset table, {} slot(s):", got_syms.len());
        for (i, name) in got_syms.iter().enumerate() {
            let at = got_at + (i * 8) as u64;
            let v = defined.get(name).map(|p| p.address).unwrap_or(0);
            println!("  {at:#x}  {v:#018x}  {name}");
        }
    }

    if !shared {
        let stub = start_stub(
            main_at,
            stub_at,
            if has_tls && ours_runs {
                Some(tls_at + tls_size)
            } else {
                None
            },
        );
        let at = (stub_at - exec_at) as usize;
        if at + stub.len() > text_bytes.len() {
            text_bytes.resize(at + stub.len(), 0);
        }
        text_bytes[at..at + stub.len()].copy_from_slice(&stub);
    }

    // ---- THE UNWIND HEADER, which is how an unwinder finds anything.
    //
    // `_Unwind_Find_FDE` does not search `.eh_frame`. It calls
    // `dl_iterate_phdr`, finds the `PT_GNU_EH_FRAME` segment and reads the
    // header `crate::ehframe` writes. A C program against glibc never needs
    // it; `libswiftCore` is C++, so a static Swift link does - which is why
    // this was absent until Swift was tried.
    let eh_frame_at = objs
        .iter()
        .flat_map(|o| o.sections.iter())
        .filter(|s| !s.discarded && s.name == ".eh_frame" && s.size > 0)
        .map(|s| s.placed_at)
        .min();
    //
    // AND THE CURSOR MOVES WITH THE BUFFER. This appended bytes without
    // advancing `cursor`, which breaks the invariant asserted where the stub
    // is reserved: every address in this segment is `cursor` arithmetic and
    // every write is an index into `text_bytes`, so the two have to be the
    // same number. The comment on the thread-local template above describes
    // what a drift here costs - four stages of symptom and most of an evening
    // - and it drifted again here within a day of that being written.
    let eh_hdr = match eh_frame_at {
        Some(frame_at) => {
            while (exec_at + text_bytes.len() as u64) % 4 != 0 {
                text_bytes.push(0);
                cursor += 1;
            }
            let hdr_at = exec_at + text_bytes.len() as u64;
            let bytes = crate::ehframe::header(hdr_at, frame_at)?;
            text_bytes.extend(&bytes);
            cursor += bytes.len() as u64;
            Some((hdr_at, bytes.len() as u64))
        }
        None => None,
    };
    if text_bytes.len() as u64 != cursor - exec_at {
        return Err(format!(
            "the code segment's buffer is {} bytes and its cursor has moved \
{}. Every address in this segment is computed from the cursor and every write \
is an index into the buffer, so they have to be the same number",
            text_bytes.len(),
            cursor - exec_at
        ));
    }

    // ------------------------------------------------------------ relocations
    let mut unresolved: Vec<String> = Vec::new();
    // EVERY ABSOLUTE ADDRESS WRITTEN INTO THE IMAGE, BY THE SYMBOL IT NAMES.
    //
    // In a program these are correct: the image is laid out at one address
    // and loaded there. In a shared object every one of them is wrong,
    // because the loader maps the library wherever it likes - and the only
    // right answer is a relocation in the library for the loader to apply.
    // This writer produces none, so a library that would need one is refused
    // by name at the end of this pass rather than written and loaded crooked.
    let mut abs_in_image: Vec<String> = Vec::new();
    let mut abs64 = 0usize;
    let mut abs32 = 0usize;
    for oi in 0..objs.len() {
        let relocs: Vec<(usize, u64, u32, usize, i64)> = objs[oi]
            .relocs
            .iter()
            .map(|r| (r.target, r.offset, r.kind, r.sym, r.addend))
            .collect();
        // THE CALL INSIDE A RELAXED SEQUENCE STOPS EXISTING, so the
        // relocation against `__tls_get_addr` must not be applied: the bytes it
        // would patch are no longer a call instruction, and patching them
        // would write a displacement into the middle of a `mov`.
        //
        // The two sequences were measured out of Rust's own standard library
        // rather than taken from the specification. Local dynamic is
        // `48 8d 3d <disp32>` then `e8 <disp32>`, so the displacement sits
        // three bytes into a twelve-byte run and the call's own displacement
        // is five bytes after it. General dynamic is `66 48 8d 3d <disp32>`
        // then `66 66 48 e8 <disp32>` - sixteen bytes, four in, companion
        // eight further on.
        let mut relaxed_away: std::collections::BTreeSet<(usize, u64)> =
            std::collections::BTreeSet::new();
        for (target, offset, kind, _, _) in &relocs {
            match *kind {
                R_X86_64_TLSLD => {
                    relaxed_away.insert((*target, offset + 5));
                }
                R_X86_64_TLSGD => {
                    relaxed_away.insert((*target, offset + 8));
                }
                _ => {}
            }
        }
        for (target, offset, kind, symi, addend) in relocs {
            if relaxed_away.contains(&(target, offset)) {
                continue;
            }
            let Some(sec) = objs[oi].sections.get(target) else {
                continue;
            };
            if sec.discarded || sec.flags & SHF_ALLOC == 0 {
                continue;
            }
            let writable = sec.in_data;
            // A RELOCATION CAN TARGET A TLS SECTION, and that section's
            // `placed_at` is an offset INSIDE the template rather than an
            // address - which is what every other line here assumes. Taking
            // the data segment's base off a template offset underflows, and
            // the symptom is this function's own "past its section" about a
            // relocation that is perfectly in range.
            let in_tls = sec.flags & SHF_TLS != 0;
            let place = if in_tls {
                tls_at + sec.placed_at + offset
            } else {
                sec.placed_at + offset
            };

            let sym = objs[oi]
                .symbols
                .get(symi)
                .ok_or_else(|| format!("a relocation names symbol {symi}, which is not there"))?;
            let symname = sym.name.clone();
            // A STATIC `__thread` IS A LOCAL SYMBOL AND IS NOT IN THE MAP
            // EITHER, which glibc found within a minute: `thread_arena` in
            // its malloc is `static __thread`, so the resolution pass skipped
            // it the way it skips every local, and the arms below reported a
            // thread-local nothing defines. An ordinary local is already
            // resolved from its own section a few lines down; this is the
            // same rule for a local in a TLS section.
            let tls_in_block: Option<u64> = if wants_tls(kind) {
                let own = objs[oi]
                    .sections
                    .get(sym.shndx as usize)
                    .filter(|s| s.flags & SHF_TLS != 0);
                match own {
                    Some(s) if sym.shndx != SHN_UNDEF => Some(s.placed_at + sym.value),
                    _ => tls_offsets.get(&symname).copied(),
                }
            } else {
                None
            };

            // A THREAD-LOCAL IS NOT IN THE ADDRESS MAP, so looking it up
            // there reports it undefined. The two arms below resolve it from
            // `tls_in_block` instead, and this is the line that lets them: the
            // first version computed the address first and every thread-local
            // came out as a symbol nothing defines.
            let value = if wants_tls(kind) {
                0
            } else if sym.shndx != SHN_UNDEF && sym.bind == STB_LOCAL {
                let s = objs[oi]
                    .sections
                    .get(sym.shndx as usize)
                    .ok_or_else(|| format!("a local symbol names section {}", sym.shndx))?;
                s.placed_at + sym.value
            } else {
                match defined.get(&symname) {
                    Some(p) => p.address,
                    None => {
                        if sym.bind == STB_WEAK {
                            0
                        } else {
                            unresolved.push(format!(
                                "  `{symname}`, wanted by {}",
                                objs[oi].from.display()
                            ));
                            continue;
                        }
                    }
                }
            };

            // A RELOCATION MUST NEVER WRITE OVER THE LINKER'S OWN TABLES.
            //
            // The global offset table, the thread-local slots, the ifunc slots
            // and the ifunc relocation table are all laid out past every input
            // section, so nothing should reach them - and something did. The
            // GOT slot for `__rela_iplt_end` held 0x4b2940 in the finished file
            // where this linker had written 0x4b6b98, so glibc's ifunc loop ran
            // zero times and the program called address zero.
            //
            // Nothing in that chain of symptoms points back here, which is why
            // the check is worth more than the fix: a write into our own
            // bookkeeping is always a defect in the layout, and it should say
            // so at the moment it happens rather than four stages later.
            let tables = got_reserved_at..dcursor;
            if tables.contains(&place) {
                return Err(format!(
                    "a relocation for `{symname}` in {} would write at {place:#x}, \
inside this linker's own tables ({:#x}..{:#x}). The section it patches was \
placed at {:#x} and the relocation sits {offset:#x} into it, so either that \
section overlaps the tables or its recorded position is wrong",
                    objs[oi].from.display(),
                    tables.start,
                    tables.end,
                    sec.placed_at
                ));
            }

            let (buf, base) = if writable || in_tls {
                (&mut data_bytes, data_at)
            } else {
                (&mut text_bytes, exec_at)
            };
            let at = (place - base) as usize;
            let target_value = value as i64 + addend;
            match kind {
                // Both are a 32-bit displacement from the end of the field.
                // PLT32 is a call that would go through a procedure linkage
                // table in a dynamic link; statically there is no table and
                // the two are computed identically, which is why they share
                // an arm rather than one being unimplemented.
                R_X86_64_PC32 | R_X86_64_PLT32 => {
                    let d = target_value - place as i64;
                    let d32 = i32::try_from(d).map_err(|_| {
                        format!(
                            "`{symname}` is {d} bytes away and a 32-bit \
displacement reaches about 2 GB. The image would have to be laid out closer \
together"
                        )
                    })?;
                    write32(buf, at, d32 as u32)?;
                }
                // LOCAL DYNAMIC, RELAXED TO LOCAL EXEC.
                //
                // A static link has exactly one module, so the question the
                // local-dynamic model asks the dynamic linker - "where is this
                // module's thread-local block" - has a constant answer: the
                // thread pointer. The twelve bytes that ask it
                //
                //   48 8d 3d <disp32>   lea x@tlsld(%rip),%rdi
                //   e8  <disp32>        call __tls_get_addr
                //
                // become three 0x66 prefixes and `mov %fs:0,%rax`, which loads
                // the thread pointer and is exactly twelve bytes. The call's
                // own relocation is skipped above, because after this there is
                // no call to patch.
                //
                // The `DTPOFF32` relocations that follow then have to be
                // thread-pointer relative rather than block relative, which is
                // what the arm below does - and getting that wrong would read
                // somebody else's memory rather than fault, because both are
                // valid addresses.
                R_X86_64_TLSLD => {
                    const LD_TO_LE: [u8; 12] = [
                        0x66, 0x66, 0x66, 0x64, 0x48, 0x8b, 0x04, 0x25, 0, 0, 0, 0,
                    ];
                    let start = at.checked_sub(3).ok_or_else(|| {
                        format!(
                            "a local-dynamic sequence for `{symname}` has its \
displacement {at} bytes into the section, and the instruction starts three \
bytes before that"
                        )
                    })?;
                    write_bytes(buf, start, &LD_TO_LE)?;
                }
                // GENERAL DYNAMIC, RELAXED THE SAME WAY, with the variable's
                // own offset folded in.
                //
                //   66 48 8d 3d <disp32>    lea x@tlsgd(%rip),%rdi
                //   66 66 48 e8 <disp32>    call __tls_get_addr
                //
                // is sixteen bytes and becomes `mov %fs:0,%rax` followed by
                // `lea tpoff(%rax),%rax` - nine bytes and seven.
                R_X86_64_TLSGD => {
                    let off = match tls_in_block {
                        Some(o) => o,
                        None if sym.bind == STB_WEAK => tls_size,
                        None => {
                            return Err(format!(
                                "`{symname}` is used as a thread-local and nothing defines one"
                            ))
                        }
                    };
                    let v = tpoff(off, tls_size);
                    let v32 = i32::try_from(v).map_err(|_| {
                        format!("`{symname}` is {v} from the thread pointer, outside 32 bits")
                    })?;
                    let start = at.checked_sub(4).ok_or_else(|| {
                        format!(
                            "a general-dynamic sequence for `{symname}` has its \
displacement {at} bytes into the section, and the instruction starts four \
bytes before that"
                        )
                    })?;
                    let mut seq: Vec<u8> =
                        vec![0x64, 0x48, 0x8b, 0x04, 0x25, 0, 0, 0, 0, 0x48, 0x8d, 0x80];
                    seq.extend(v32.to_le_bytes());
                    debug_assert_eq!(seq.len(), 16);
                    write_bytes(buf, start, &seq)?;
                }
                // THE OFFSET WITHIN THE MODULE'S BLOCK - WHICH, AFTER THE
                // RELAXATION ABOVE, HAS TO BE THE OFFSET FROM THE THREAD
                // POINTER INSTEAD.
                //
                // In the local-dynamic model `%rax` holds the block's base and
                // these are positive offsets into it. The relaxed sequence puts
                // the thread pointer in `%rax`, which on this architecture sits
                // past the end of the block, so every one of these becomes
                // negative. Leaving them block-relative would read a valid
                // address belonging to something else and never fault.
                R_X86_64_DTPOFF32 | R_X86_64_DTPOFF64 => {
                    let off = match tls_in_block {
                        Some(o) => o,
                        None if sym.bind == STB_WEAK => tls_size,
                        None => {
                            return Err(format!(
                                "`{symname}` is used as a thread-local and nothing defines one"
                            ))
                        }
                    };
                    let v = tpoff(off, tls_size) + addend;
                    if kind == R_X86_64_DTPOFF64 {
                        write_bytes(buf, at, &v.to_le_bytes())?;
                    } else {
                        let v32 = i32::try_from(v).map_err(|_| {
                            format!("`{symname}` is {v} from the thread pointer, outside 32 bits")
                        })?;
                        write32(buf, at, v32 as u32)?;
                    }
                }
                // THE OFFSET FROM THE THREAD POINTER, WRITTEN STRAIGHT INTO
                // THE INSTRUCTION. Negative, always, because the pointer sits
                // past the end of the block on this architecture.
                R_X86_64_TPOFF32 => {
                    // Weak and undefined is zero, as above and for the same
                    // reason: the ABI says so and the code tests it.
                    let off = match tls_in_block {
                        Some(o) => o,
                        None if sym.bind == STB_WEAK => tls_size,
                        None => {
                            return Err(format!(
                                "`{symname}` is used as a thread-local and nothing defines one"
                            ))
                        }
                    };
                    let v = tpoff(off, tls_size) + addend;
                    let v32 = i32::try_from(v).map_err(|_| {
                        format!("`{symname}` is {v} from the thread pointer, outside 32 bits")
                    })?;
                    write32(buf, at, v32 as u32)?;
                }
                // And the indirect form: the slot holds that offset, and the
                // instruction reaches the slot the way it reaches any other.
                R_X86_64_GOTTPOFF => {
                    let slot = got_tls
                        .iter()
                        .position(|k| *k == (oi, symi))
                        .map(|i| tls_got_at + (i * 8) as u64)
                        .ok_or_else(|| {
                            format!("`{symname}` wants a thread-local slot and none was reserved")
                        })?;
                    let d = slot as i64 + addend - place as i64;
                    let d32 = i32::try_from(d).map_err(|_| {
                        format!("the thread-local slot for `{symname}` is {d} bytes away")
                    })?;
                    write32(buf, at, d32 as u32)?;
                }
                // The slot's address, not the symbol's, relative to the end of
                // the field. The addend is normally -4 for these, which is how
                // the instruction accounts for its own length.
                k if wants_got(k) => {
                    // ---- RELAXED WHERE IT CAN BE, WHICH IN A
                    // POSITION-INDEPENDENT IMAGE IS NOT AN OPTIMISATION.
                    //
                    // `R_X86_64_GOTPCRELX` exists to say "this went through
                    // the table because the compiler did not know whether it
                    // had to; if the linker knows the symbol is right here,
                    // rewrite the instruction and skip the table". Every
                    // symbol is right here in a static link, so the table was
                    // never needed - and in a `-pie` image it is WRONG,
                    // because the first thing `_start` does is
                    // `call *__libc_start_main@GOTPCREL(%rip)` and nothing
                    // has added the load address to that slot yet. The
                    // program jumps to the un-based address and faults at the
                    // first instruction, which is what it did.
                    //
                    // MEASURED ON THE CONTROL, which is how the encodings
                    // below are known rather than guessed: `ld` turns
                    // `48 8b 3d` (`mov main@GOTPCREL(%rip),%rdi`) into
                    // `48 8d 3d` (`lea main(%rip),%rdi`) and `ff 15`
                    // (`call *...`) into `67 e8` - an `addr32` prefix padding
                    // a five-byte direct call into the six bytes the
                    // indirect one occupied. The displacement is the same
                    // arithmetic either way, because the instruction's end
                    // has not moved.
                    //
                    // AN IFUNC IS NEVER RELAXED. Its slot is the whole
                    // mechanism: the resolver writes the answer there at
                    // startup, so a direct call would reach the resolver
                    // instead of what it chose.
                    let relaxable = matches!(k, R_X86_64_GOTPCRELX | R_X86_64_REX_GOTPCRELX)
                        && defined.get(&symname).is_some_and(|p| !p.ifunc);
                    if relaxable && at >= 2 {
                        let d = target_value + 0 - place as i64;
                        if let Ok(d32) = i32::try_from(d) {
                            let (op0, op1) = (buf[at - 2], buf[at - 1]);
                            let rewrite: Option<(usize, u8, usize, u8)> = match (op0, op1) {
                                // call *mem -> addr32 call
                                (0xff, 0x15) => Some((at - 2, 0x67, at - 1, 0xe8)),
                                // jmp *mem -> addr32 jmp
                                (0xff, 0x25) => Some((at - 2, 0x67, at - 1, 0xe9)),
                                // mov mem,reg -> lea, with and without a REX
                                // byte in front of it. THE MODRM IS CHECKED
                                // AS WELL AS THE OPCODE: only `mod=00,
                                // r/m=101` is the RIP-relative form this
                                // rewrite is correct for, and a byte that
                                // happens to read 0x8b in some other
                                // instruction's encoding would otherwise be
                                // turned into an `lea` that addresses
                                // something else entirely.
                                (0x8b, m) if m & 0xc7 == 0x05 => {
                                    Some((at - 2, 0x8d, at - 2, 0x8d))
                                }
                                _ => None,
                            };
                            if let Some((i0, v0, i1, v1)) = rewrite {
                                buf[i0] = v0;
                                buf[i1] = v1;
                                write32(buf, at, d32 as u32)?;
                                continue;
                            }
                        }
                    }
                    let slot = got_slot(&symname).ok_or_else(|| {
                        format!("`{symname}` wants a table slot and none was reserved")
                    })?;
                    if k == R_X86_64_GOT32 {
                        let v = u32::try_from(slot).map_err(|_| {
                            format!("the table slot for `{symname}` is above 4 GB")
                        })?;
                        write32(buf, at, v)?;
                    } else {
                        let d = slot as i64 + addend - place as i64;
                        let d32 = i32::try_from(d).map_err(|_| {
                            format!("the table slot for `{symname}` is {d} bytes away")
                        })?;
                        write32(buf, at, d32 as u32)?;
                    }
                }
                R_X86_64_32 | R_X86_64_32S | R_X86_64_64 if shared => {
                    abs_in_image.push(format!("`{symname}`"));
                }
                R_X86_64_32 | R_X86_64_32S => {
                    // FOUR BYTES CANNOT BE RELOCATED AT LOAD TIME, so a
                    // position-independent image carrying one of these is
                    // refused by name here. `R_X86_64_RELATIVE` writes eight,
                    // and there is no four-byte form of it - which is why
                    // `ld` refuses the same thing with "can not be used when
                    // making a PIE object". An absolute symbol is fine: its
                    // value is a constant rather than a place.
                    if pie && (exec_at..dcursor).contains(&(target_value as u64)) {
                        return Err(format!(
                            "`{symname}` is written into {} as a 32-bit absolute address at {place:#x}, and a position-independent image cannot carry one: the loader fixes addresses up eight bytes at a time and there is no four-byte relocation to do it with. The object would have to be compiled with `-fPIE`",
                            objs[oi].from.display()
                        ));
                    }
                    // COUNTED, because the count is the size of what `-pie`
                    // would be: an absolute address is right for exactly one
                    // load address. These two are counted APART from the
                    // 64-bit form, because `R_X86_64_RELATIVE` - the one
                    // relocation a position-independent image fixes itself up
                    // with - writes eight bytes and cannot stand in for a
                    // four-byte field at all.
                    abs32 += 1;
                    let v = i32::try_from(target_value).map_err(|_| {
                        format!("`{symname}` is at {target_value:#x}, outside a signed 32-bit field")
                    })?;
                    write32(buf, at, v as u32)?;
                }
                R_X86_64_PC64 => {
                    let d = target_value - place as i64;
                    let sl = buf
                        .get_mut(at..at + 8)
                        .ok_or_else(|| format!("a relocation for `{symname}` is past its section"))?;
                    sl.copy_from_slice(&(d as u64).to_le_bytes());
                }
                R_X86_64_64 => {
                    abs64 += 1;
                    // AND IN A POSITION-INDEPENDENT IMAGE, A RELOCATION FOR
                    // THE LOADER TO REDO - unless the value is not an address
                    // in this image at all. An absolute symbol's value is a
                    // constant and moving the image does not move it, so
                    // relocating it would corrupt it.
                    if pie && (exec_at..dcursor).contains(&(target_value as u64)) {
                        relative.push((place, target_value as u64));
                    }
                    let s = buf
                        .get_mut(at..at + 8)
                        .ok_or_else(|| format!("a relocation for `{symname}` is past its section"))?;
                    s.copy_from_slice(&(target_value as u64).to_le_bytes());
                }
                other => {
                    // THE LIST IS IN THE MESSAGE AND HAS TO STAY TRUE. An
                    // earlier version said "the four this linker applies"
                    // after it had grown to nine, which is a message that
                    // teaches the reader something false about the tool.
                    // THE NUMBERS, RIGHT. The first version of this table had
                    // 22 and 23 swapped and shifted everything around them,
                    // so it told a reader the wrong name for the relocation
                    // they were looking at - which is worse than printing the
                    // number alone.
                    let name = match other {
                        16 => " (DTPMOD64, thread-local, general dynamic)",
                        17 => " (DTPOFF64, thread-local, general dynamic)",
                        18 => " (TPOFF64, thread-local)",
                        19 => " (TLSGD, thread-local, general dynamic)",
                        20 => " (TLSLD, thread-local, local dynamic)",
                        21 => " (DTPOFF32, thread-local, general dynamic)",
                        37 => " (IRELATIVE, an ifunc resolved at startup)",
                        _ => "",
                    };
                    // THIS MESSAGE WENT STALE AND SAID SO FOR SEVERAL
                    // ROUNDS. It used to end "what is missing is thread-local
                    // storage and ifunc resolution", which stopped being true
                    // the day the TLS template and the ifunc table landed -
                    // and it was a Rust link that surfaced it, because the
                    // refusal it printed named two things this linker does.
                    // An error message is a claim about the program and goes
                    // out of date exactly like a comment.
                    return Err(format!(
                        "relocation type {other}{name} for `{symname}` is not \
implemented. This linker applies 64, PC32, PC64, 32, 32S, PLT32, GOT32, \
GOTPCREL, both relaxable GOTPCRELX forms, TPOFF32 and GOTTPOFF for \
initial-exec thread-locals, and it writes the ifunc table glibc's startup \
applies. What it does NOT do is the local-dynamic and general-dynamic \
thread-local models - TLSLD, TLSGD and DTPOFF32 - which in a static link can \
be relaxed to initial-exec because there is only one module, and which Rust's \
standard library uses"
                    ))
                }
            }
        }
    }
    if !unresolved.is_empty() {
        unresolved.sort();
        unresolved.dedup();
        return Err(format!(
            "{} symbol(s) nothing defines:\n{}",
            unresolved.len(),
            unresolved.join("\n")
        ));
    }

    // ------------------------------------------- a shared object's own tables
    //
    // Everything above this line is the same for a program and for a library:
    // the same objects, the same placement, the same relocations. What a
    // library needs on top is the information the LOADER reads, since nothing
    // else will ever tell it what is inside: the symbols it publishes, their
    // names, a hash table to find them by, and the `.dynamic` array that
    // points at those three.
    //
    // The read-only tables go at the end of the executable segment and
    // `.dynamic` at the end of the writable one, which is where the control
    // puts them as well. They are appended AFTER every address above is
    // settled, so no symbol can land inside them.
    let mut dyn_at = 0u64;
    let mut dyn_len = 0u64;
    let mut rela_dyn_at = 0u64;
    let mut rela_dyn_len = 0u64;
    let mut hash_at = 0u64;
    let mut dynsym_at = 0u64;
    let mut dynstr_at = 0u64;
    let mut dyn_ro_sizes = (0u64, 0u64, 0u64);
    let mut exported = 0usize;
    if let Output::Shared { soname } = &kind {
        // WHAT A LIBRARY OF OURS CANNOT HOLD YET, EACH REFUSED BY NAME.
        //
        // A shared object is mapped at an address nobody knows at link time,
        // so every absolute address inside it has to be fixed up by the
        // loader through a relocation this writer does not produce. Our code
        // generator reaches its own data with `lea sym(%rip)`, which needs no
        // fixing - so the ordinary case works and the cases that do not are
        // named rather than written wrong.
        if !ifuncs.is_empty() {
            return Err(format!(
                "a shared object with {} ifunc(s) in it is not written here - \
{} - because an ifunc in a library is resolved by the loader through \
`R_X86_64_IRELATIVE` in the library's own relocation table, and this writes \
no relocation table. In a program it is the table glibc's startup applies, \
which is a different mechanism with the same name",
                ifuncs.len(),
                ifuncs.join(", ")
            ));
        }
        if has_tls {
            return Err(
                "a shared object with thread-local storage in it is not written here: a \
program's `PT_TLS` block is the only one and its offsets are known at link time, while a \
library's is assigned a module id by the loader and reached through `__tls_get_addr`"
                    .to_string(),
            );
        }
        if !abs_in_image.is_empty() {
            abs_in_image.sort();
            abs_in_image.dedup();
            return Err(format!(
                "a shared object needs the loader to fix up {} absolute address(es) and \
this writes no relocation table for it to read: {}. An absolute address is only ever \
right for the one place the image was laid out at, and a library is not laid out at any \
place",
                abs_in_image.len(),
                abs_in_image.join(", ")
            ));
        }
        // WHICH SYMBOLS A LIBRARY PUBLISHES: the ones its objects define, and
        // not the ones this linker invented. `__ehdr_start`, `_end` and the
        // rest of the runtime contract are a program's, and publishing them
        // from a library would offer the loader a definition of somebody
        // else's symbol.
        let synthetic = PathBuf::from("<linker-defined>");
        let text_lo = exec_at;
        let text_hi = exec_at + text_bytes.len() as u64;
        let data_lo = data_at;
        let data_hi = data_at + data_bytes.len() as u64;
        let mut exports: Vec<Export> = Vec::new();
        for (name, placed) in &defined {
            if placed.from == synthetic || name.is_empty() {
                continue;
            }
            let shndx: u16 = if (text_lo..text_hi).contains(&placed.address) {
                1
            } else if (data_lo..data_hi).contains(&placed.address) {
                2
            } else {
                continue;
            };
            exports.push(Export {
                name: name.clone(),
                address: placed.address,
                bind: if placed.weak { STB_WEAK } else { STB_GLOBAL },
                // The type comes from the object that defined it, because a
                // caller linking against this library reads it: `ld` writes a
                // `R_X86_64_JUMP_SLOT` for a function and a `GLOB_DAT` for an
                // object, and a function published as NOTYPE gets the wrong
                // one.
                kind: match first_kind.get(name) {
                    Some(&k) if k == STT_FUNC || k == STT_OBJECT => k,
                    _ => 0,
                },
                shndx,
            });
        }
        if exports.is_empty() {
            return Err(
                "a shared object that publishes nothing: no object on this link line \
defines a global symbol, so nothing could ever be linked against it"
                    .to_string(),
            );
        }
        exported = exports.len();
        // THE TABLES GO IN THE WRITABLE SEGMENT, AND THAT IS NOT A CHOICE
        // ABOUT PERMISSIONS - IT IS THE ONLY SEGMENT THAT CAN STILL GROW.
        //
        // The executable segment's length was fixed when the data segment's
        // address was chosen, one page above it. Appending to the executable
        // segment here grows it PAST that address, so the two segments
        // overlap and the loader maps the data over the end of the code. It
        // cost a `-pie` image whose relocation table was half overwritten by
        // `.data` and an assertion three frames inside glibc that says
        // nothing about segments at all. The invariant is checked below now.
        let ro = dyn_ro(&exports, soname);
        while data_bytes.len() % 8 != 0 {
            data_bytes.push(0);
        }
        hash_at = data_at + data_bytes.len() as u64;
        data_bytes.extend(&ro.hash);
        dynsym_at = data_at + data_bytes.len() as u64;
        data_bytes.extend(&ro.dynsym);
        dynstr_at = data_at + data_bytes.len() as u64;
        data_bytes.extend(&ro.dynstr);
        dyn_ro_sizes = (
            ro.hash.len() as u64,
            ro.dynsym.len() as u64,
            ro.dynstr.len() as u64,
        );
        while data_bytes.len() % 8 != 0 {
            data_bytes.push(0);
        }
        dyn_at = data_at + data_bytes.len() as u64;
        let d = dyn_section(
            hash_at,
            dynsym_at,
            dynstr_at,
            ro.dynstr.len() as u64,
            u64::from(ro.soname_off),
        );
        dyn_len = d.len() as u64;
        data_bytes.extend(&d);
    }

    // ---------------------------- a position-independent program's own tables
    //
    // Same three read-only tables as a library's, plus the one thing a
    // library of ours does not have: a relocation table. Every address this
    // linker wrote into the image is in it, as `R_X86_64_RELATIVE` - "add the
    // address this image was actually mapped at to the eight bytes here" -
    // and glibc's `rcrt1.o` applies the lot before the program's first
    // instruction runs.
    if pie {
        relative.sort_unstable();
        relative.dedup();
        let mut rela: Vec<u8> = Vec::with_capacity(relative.len() * 24);
        for (at, value) in &relative {
            rela.extend(at.to_le_bytes());
            rela.extend(u64::from(R_X86_64_RELATIVE).to_le_bytes());
            rela.extend(value.to_le_bytes());
        }
        // The symbol tables are empty of symbols on purpose: nothing looks a
        // name up in a program, and `elf_get_dynamic_info` wants the tags to
        // be there. A hash over the one reserved null entry is what an empty
        // table is.
        let ro = dyn_ro(&[], "");
        // In the writable segment for the reason the shared branch above
        // records: it is the only one left that can grow.
        while data_bytes.len() % 8 != 0 {
            data_bytes.push(0);
        }
        rela_dyn_at = data_at + data_bytes.len() as u64;
        rela_dyn_len = rela.len() as u64;
        data_bytes.extend(&rela);
        hash_at = data_at + data_bytes.len() as u64;
        data_bytes.extend(&ro.hash);
        dynsym_at = data_at + data_bytes.len() as u64;
        data_bytes.extend(&ro.dynsym);
        dynstr_at = data_at + data_bytes.len() as u64;
        data_bytes.extend(&ro.dynstr);
        dyn_ro_sizes = (
            ro.hash.len() as u64,
            ro.dynsym.len() as u64,
            ro.dynstr.len() as u64,
        );
        // AND THE RESERVED SECTION, FILLED. Ten entries, which is what
        // `DYN_ENTRIES` promised when the space was taken; the assertion
        // below is what keeps the two numbers honest.
        let mut d: Vec<u8> = Vec::with_capacity(DYN_ENTRIES * 16);
        {
            let mut put = |tag: i64, val: u64| {
                d.extend(tag.to_le_bytes());
                d.extend(val.to_le_bytes());
            };
            put(dt::HASH, hash_at);
            put(dt::SYMTAB, dynsym_at);
            put(dt::STRTAB, dynstr_at);
            put(dt::STRSZ, ro.dynstr.len() as u64);
            put(dt::SYMENT, 24);
            put(dt::RELA, rela_dyn_at);
            put(dt::RELASZ, rela_dyn_len);
            put(dt::RELAENT, 24);
            put(dt::RELACOUNT, relative.len() as u64);
            put(dt::FLAGS_1, dt::DF_1_PIE);
            put(dt::NULL, 0);
        }
        if d.len() as u64 != dyn_len_pie {
            return Err(format!(
                "the dynamic section was reserved at {dyn_len_pie} bytes and came to {} - \
DYN_ENTRIES says {DYN_ENTRIES} and the code above writes a different number, which \
would overwrite whatever follows it in the segment",
                d.len()
            ));
        }
        let into = (dyn_at_pie - data_at) as usize;
        data_bytes
            .get_mut(into..into + d.len())
            .ok_or("the reserved dynamic section is past the data segment")?
            .copy_from_slice(&d);
        // AND THE SLOT THAT POINTS AT IT, WRITTEN WITHOUT A RELOCATION.
        // glibc adds the load address to this value itself - `l_ld =
        // l_addr + elf_machine_dynamic()` - so a relocation here would add it
        // twice and the dynamic section would be looked for at double the
        // offset into nothing.
        let into = (got_reserved_at - data_at) as usize;
        data_bytes
            .get_mut(into..into + 8)
            .ok_or("the reserved table slots are past the data segment")?
            .copy_from_slice(&dyn_at_pie.to_le_bytes());
        dyn_at = dyn_at_pie;
        dyn_len = dyn_len_pie;
    }

    // ---- THE TWO SEGMENTS MUST NOT OVERLAP, CHECKED RATHER THAN ASSUMED.
    //
    // The data segment's address was chosen one page above where the
    // executable segment ended AT THAT TIME. Anything appended to the
    // executable segment afterwards eats into it, and the loader then maps
    // the writable pages over the end of the code - which is not a link error
    // and not a crash at the overlap, but whatever reads the overwritten
    // bytes next. Here it was a relocation table, so glibc walked half a
    // table and half a `.data` and failed an assertion about relocation
    // types three frames deep.
    if exec_at + text_bytes.len() as u64 > data_at {
        return Err(format!(
            "the executable segment runs to {:#x} and the writable one starts at {data_at:#x}, so the loader would map the second over the end of the first. Something was appended to the executable segment after the data segment's address was chosen",
            exec_at + text_bytes.len() as u64
        ));
    }

    // ----------------------------------------------------------------- output
    let ehsize = 64u64;
    let phentsize = 56u64;
    // TWO SEGMENTS, OR THREE WHEN THERE IS A THREAD-LOCAL TEMPLATE. `PT_TLS`
    // describes bytes that are already inside the writable segment - it is a
    // second description of them and not a third copy, which is why the
    // count moves and the data does not.
    // Two segments always, a third for thread-local storage, a fourth for the
    // unwind header when there is one, and `PT_GNU_STACK` - which carries no
    // bytes and exists only to say the stack is not executable. Without it the
    // kernel falls back to whatever the architecture's default is, and on some
    // kernels that default is executable.
    // And `PT_DYNAMIC` for a shared object, which is how the loader finds
    // the `.dynamic` array: it walks the program headers and nothing else.
    let phnum = 2u64
        + u64::from(has_tls)
        + u64::from(eh_hdr.is_some())
        + u64::from(shared || pie)
        + 1;
    let headers = ehsize + phentsize * phnum;
    // The executable segment's file offset has to be congruent to its virtual
    // address modulo the page size, which is the loader's rule and not ours.
    let text_off = PAGE;
    let data_off = text_off + text_bytes.len() as u64;
    let data_off = (data_off + PAGE - 1) / PAGE * PAGE;

    let mut out = Vec::new();
    // ELF header
    let mut ident = [0u8; EI_NIDENT];
    ident[0..4].copy_from_slice(b"\x7fELF");
    ident[4] = ELFCLASS64;
    ident[5] = ELFDATA2LSB;
    ident[6] = 1; // EV_CURRENT
    out.extend(ident);
    // THE TYPE IS THE LOADER'S FIRST QUESTION. `ET_EXEC` says "map me where
    // my headers say"; `ET_DYN` says "map me anywhere", which is the whole
    // contract a shared object is written under.
    out.extend(if shared || pie { ET_DYN } else { ET_EXEC }.to_le_bytes());
    out.extend(EM_X86_64.to_le_bytes());
    out.extend(1u32.to_le_bytes()); // version
    out.extend(entry.to_le_bytes()); // entry: theirs when they have one
    out.extend(ehsize.to_le_bytes()); // phoff
    out.extend(0u64.to_le_bytes()); // shoff: no section table in the output
    out.extend(0u32.to_le_bytes()); // flags
    out.extend((ehsize as u16).to_le_bytes());
    out.extend((phentsize as u16).to_le_bytes());
    out.extend((phnum as u16).to_le_bytes());
    out.extend(0u16.to_le_bytes()); // shentsize
    out.extend(0u16.to_le_bytes()); // shnum
    out.extend(0u16.to_le_bytes()); // shstrndx
    debug_assert_eq!(out.len() as u64, ehsize);

    let mut ph = |kind: u32, flags: u32, off: u64, vaddr: u64, filesz: u64, memsz: u64| {
        out.extend(kind.to_le_bytes());
        out.extend(flags.to_le_bytes());
        out.extend(off.to_le_bytes());
        out.extend(vaddr.to_le_bytes());
        out.extend(vaddr.to_le_bytes()); // paddr
        out.extend(filesz.to_le_bytes());
        out.extend(memsz.to_le_bytes());
        out.extend(PAGE.to_le_bytes());
    };
    // THE FIRST SEGMENT COVERS THE HEADERS, AND IT HAS TO.
    //
    // `__ehdr_start` is a linker-defined symbol pointing at the ELF header,
    // and glibc's startup READS THROUGH IT: `_dl_aux_init` walks the program
    // headers to find `PT_TLS` before it can set up thread-local storage.
    //
    // This segment used to begin at the text, one page above the image base,
    // so the header was in the file and mapped nowhere. The symbol pointed at
    // an unmapped page and the first instruction to dereference it faulted -
    // `cmpw $0x38, 0x400036`, which is `e_phentsize`. gdb put the finger on it
    // in one run after an hour of guessing.
    //
    // So the segment starts at file offset zero and virtual address
    // IMAGE_BASE: the header, the program headers, then the code.
    ph(
        PT_LOAD,
        PF_R | PF_X,
        0,
        image_base,
        text_off + text_bytes.len() as u64,
        text_off + text_bytes.len() as u64,
    );
    ph(
        PT_LOAD,
        PF_R | PF_W,
        data_off,
        data_at,
        data_bytes.len() as u64,
        data_bytes.len() as u64,
    );
    if has_tls {
        // `p_filesz` is the initialised part and `p_memsz` the whole block, so
        // `.tbss` is the difference between them. A header that made them
        // equal would have every thread start with somebody else's bytes
        // where the zeroed variables should be.
        let off = data_off + (tls_at - data_at);
        out.extend(PT_TLS.to_le_bytes());
        out.extend((PF_R).to_le_bytes());
        out.extend(off.to_le_bytes());
        out.extend(tls_at.to_le_bytes());
        out.extend(tls_at.to_le_bytes());
        out.extend(tls_filesz.to_le_bytes());
        out.extend(tls_size.to_le_bytes());
        out.extend(tls_align.to_le_bytes());
    }
    // ---- THE UNWIND HEADER'S SEGMENT. The unwinder finds it by walking the
    // program headers, so the header's bytes being in the image is not
    // enough: there has to be a segment pointing at them.
    if let Some((hdr_at, hdr_len)) = eh_hdr {
        out.extend(crate::ehframe::PT_GNU_EH_FRAME.to_le_bytes());
        out.extend((PF_R).to_le_bytes());
        out.extend((text_off + (hdr_at - exec_at)).to_le_bytes());
        out.extend(hdr_at.to_le_bytes());
        out.extend(hdr_at.to_le_bytes());
        out.extend(hdr_len.to_le_bytes());
        out.extend(hdr_len.to_le_bytes());
        out.extend(4u64.to_le_bytes());
    }
    // ---- THE DYNAMIC SEGMENT, which is the only way in.
    //
    // A library's section headers are for `ld` when something links against
    // it; the LOADER reads program headers alone, so `.dynamic` being in the
    // writable segment is not enough - there has to be a `PT_DYNAMIC`
    // pointing at it, or `ld.so` reports the file as not a dynamic object.
    if shared || pie {
        out.extend(PT_DYNAMIC.to_le_bytes());
        out.extend((PF_R | PF_W).to_le_bytes());
        out.extend((data_off + (dyn_at - data_at)).to_le_bytes());
        out.extend(dyn_at.to_le_bytes());
        out.extend(dyn_at.to_le_bytes());
        out.extend(dyn_len.to_le_bytes());
        out.extend(dyn_len.to_le_bytes());
        out.extend(8u64.to_le_bytes());
    }
    // ---- AND THE STACK MARKER, which carries nothing.
    //
    // `PT_GNU_STACK`'s flags are the whole message: read and write but not
    // execute. An image without it leaves the decision to the kernel's
    // default, and the point of the segment is that the default is not to be
    // relied on.
    {
        out.extend(crate::ehframe::PT_GNU_STACK.to_le_bytes());
        out.extend((PF_R | PF_W).to_le_bytes());
        for _ in 0..5 {
            out.extend(0u64.to_le_bytes());
        }
        out.extend(0x10u64.to_le_bytes());
    }
    debug_assert_eq!(out.len() as u64, headers);

    out.resize(text_off as usize, 0);
    out.extend(&text_bytes);
    out.resize(data_off as usize, 0);
    out.extend(&data_bytes);

    // A SECTION AND SYMBOL TABLE, BECAUSE AN UNDEBUGGABLE BINARY IS A DEAD
    // END.
    //
    // Neither is needed to RUN the image - the loader reads program headers
    // and nothing else - and leaving them out cost more than they cost to
    // write. A debugger on the result printed `?? ()` for every frame and
    // could not read the file at all unless the process happened to be live,
    // so the one question worth asking of a crash - which symbol is this
    // address - had no answer. An hour went into guessing at it.
    //
    // Four sections and a name table is enough for that: where the code is,
    // where the data is, and what every symbol's address turned out to be.
    let shstr_entries = [
        "",
        ".text",
        ".data",
        ".symtab",
        ".strtab",
        ".shstrtab",
        // A SHARED OBJECT'S FOUR, which `ld` reads when something links
        // against this library: it finds the published symbols through the
        // section table, while the loader finds them through `PT_DYNAMIC`.
        // Both views have to be there and both have to say the same thing.
        ".hash",
        ".dynsym",
        ".dynstr",
        ".dynamic",
        ".rela.dyn",
    ];
    let mut shstrtab: Vec<u8> = Vec::new();
    let mut shname: Vec<u32> = Vec::new();
    for e in shstr_entries {
        shname.push(shstrtab.len() as u32);
        shstrtab.extend(e.as_bytes());
        shstrtab.push(0);
    }

    // The symbols, with each one's section worked out from the address it
    // ended up at. A debugger needs the section to show an address as a
    // name rather than a number.
    let text_lo = exec_at;
    let text_hi = exec_at + text_bytes.len() as u64;
    let data_lo = data_at;
    let data_hi = data_at + data_bytes.len() as u64;
    let mut strtab: Vec<u8> = vec![0];
    let mut symtab: Vec<u8> = vec![0u8; 24]; // the reserved null entry
    for (name, placed) in &defined {
        let nameoff = strtab.len() as u32;
        strtab.extend(name.as_bytes());
        strtab.push(0);
        let shndx: u16 = if (text_lo..text_hi).contains(&placed.address) {
            1
        } else if (data_lo..data_hi).contains(&placed.address) {
            2
        } else {
            SHN_ABS
        };
        // GLOBAL, and NOTYPE: the type would take a guess at whether each
        // address is code or data, and a debugger only needs the name.
        let info = (STB_GLOBAL << 4) | 0;
        symtab.extend(nameoff.to_le_bytes());
        symtab.push(info);
        symtab.push(0); // st_other
        symtab.extend(shndx.to_le_bytes());
        symtab.extend(placed.address.to_le_bytes());
        symtab.extend(0u64.to_le_bytes()); // st_size, not tracked
    }

    let symtab_off = out.len() as u64;
    out.extend(&symtab);
    let strtab_off = out.len() as u64;
    out.extend(&strtab);
    let shstrtab_off = out.len() as u64;
    out.extend(&shstrtab);
    // The section headers go last, and their offset goes back into the ELF
    // header, which was written before any of this existed.
    while out.len() % 8 != 0 {
        out.push(0);
    }
    let shoff = out.len() as u64;

    let mut sh = |name: u32,
                  kind: u32,
                  flags: u64,
                  addr: u64,
                  offset: u64,
                  size: u64,
                  link: u32,
                  info: u32,
                  align: u64,
                  entsize: u64| {
        out.extend(name.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(flags.to_le_bytes());
        out.extend(addr.to_le_bytes());
        out.extend(offset.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(link.to_le_bytes());
        out.extend(info.to_le_bytes());
        out.extend(align.to_le_bytes());
        out.extend(entsize.to_le_bytes());
    };
    sh(0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    // `.text` STOPS WHERE THE DYNAMIC TABLES START. They share the segment
    // because they share its permissions, and a `.text` header that covered
    // them would describe a hash table as code.
    let text_section_len = text_bytes.len() as u64;
    sh(
        shname[1],
        SHT_PROGBITS,
        SHF_ALLOC | SHF_EXECINSTR,
        exec_at,
        text_off,
        text_section_len,
        0,
        0,
        16,
        0,
    );
    sh(
        shname[2],
        SHT_PROGBITS,
        SHF_ALLOC | SHF_WRITE,
        data_at,
        data_off,
        data_bytes.len() as u64,
        0,
        0,
        8,
        0,
    );
    // `link` is the string table this one's names live in and `info` is the
    // index of the first global symbol - both are read by every tool and
    // neither is optional.
    sh(
        shname[3],
        SHT_SYMTAB,
        0,
        0,
        symtab_off,
        symtab.len() as u64,
        4,
        1,
        8,
        24,
    );
    sh(shname[4], SHT_STRTAB, 0, 0, strtab_off, strtab.len() as u64, 0, 0, 1, 0);
    sh(
        shname[5],
        SHT_STRTAB,
        0,
        0,
        shstrtab_off,
        shstrtab.len() as u64,
        0,
        0,
        1,
        0,
    );

    // ---- AND A SHARED OBJECT'S FOUR. Section six onwards, so `.shstrtab`
    // keeps index five and `e_shstrndx` does not move.
    if shared || pie {
        let (hash_sz, dynsym_sz, dynstr_sz) = dyn_ro_sizes;
        let ro_off = |addr: u64| data_off + (addr - data_at);
        // `link` on a hash or a symbol table is the table its names are in,
        // and `info` on a symbol table is the index of the first global.
        // Every symbol a library publishes is global, so that index is one.
        sh(shname[6], SHT_HASH, SHF_ALLOC, hash_at, ro_off(hash_at), hash_sz, 7, 0, 8, 4);
        sh(
            shname[7],
            SHT_DYNSYM,
            SHF_ALLOC,
            dynsym_at,
            ro_off(dynsym_at),
            dynsym_sz,
            8,
            1,
            8,
            24,
        );
        sh(shname[8], SHT_STRTAB, SHF_ALLOC, dynstr_at, ro_off(dynstr_at), dynstr_sz, 0, 0, 1, 0);
        sh(
            shname[9],
            SHT_DYNAMIC,
            SHF_ALLOC | SHF_WRITE,
            dyn_at,
            data_off + (dyn_at - data_at),
            dyn_len,
            8,
            0,
            8,
            16,
        );
        // AND THE RELOCATION TABLE, WHICH ONLY A PROGRAM HAS HERE. A library
        // of ours carries none - a library that would need one is refused by
        // name instead - so this header exists for `-pie` alone.
        if pie {
            sh(
                shname[10],
                SHT_RELA,
                SHF_ALLOC,
                rela_dyn_at,
                ro_off(rela_dyn_at),
                rela_dyn_len,
                7,
                0,
                8,
                24,
            );
        }
    }

    // And the four fields in the ELF header that describe all of it, patched
    // now that the sizes are known.
    let shnum: u16 = if pie {
        11
    } else if shared {
        10
    } else {
        6
    };
    out[40..48].copy_from_slice(&shoff.to_le_bytes());
    out[58..60].copy_from_slice(&64u16.to_le_bytes()); // e_shentsize
    out[60..62].copy_from_slice(&shnum.to_le_bytes()); // e_shnum
    out[62..64].copy_from_slice(&5u16.to_le_bytes()); // e_shstrndx

    // WHAT WAS BUILT, IN ONE LINE.
    //
    // The output carries no section table and no symbol table, so nothing
    // afterwards can be asked what this linker decided - a debugger on the
    // result prints `?? ()` for every frame. These are the numbers that
    // explain a crash in the produced image, and not having them cost an hour
    // of guessing at a null call.
    if let Output::Shared { soname } = &kind {
        println!(
            "wrote a shared object from {} object(s), soname `{}`, publishing {} symbol(s) through a {}-byte hash and a {}-entry dynamic section",
            objs.len(),
            soname,
            exported,
            dyn_ro_sizes.0,
            dyn_len / 16,
        );
        std::fs::write(output, &out).map_err(|e| format!("{}: {e}", output.display()))?;
        // NOT EXECUTABLE, DELIBERATELY. A `.so` is mapped, not run, and the
        // control's is 0644: a library with the execute bit set is a file the
        // shell will try to start.
        return Ok(());
    }
    println!(
        "linked {} object(s), {} symbol(s), {} ifunc(s), tls {} of {} bytes, \
got {}, entry {:#x}{}, {} absolute address(es) written ({} of them 32-bit)",
        objs.len(),
        defined.len(),
        ifuncs.len(),
        tls_filesz,
        tls_size,
        got_syms.len(),
        entry,
        if ours_runs { " (ours)" } else { " (theirs)" },
        abs64 + abs32,
        abs32
    );
    if !ifuncs.is_empty() {
        println!(
            "  rela.iplt {:#x}..{:#x}, slots at {:#x}, stubs at {:#x}",
            rela_iplt_at, rela_iplt_end, iplt_at, plt_at
        );
    }

    std::fs::write(output, &out).map_err(|e| format!("{}: {e}", output.display()))?;
    // The loader will not run a file without the execute bit, and a linker
    // that produced one would be a linker whose output nobody can use.
    make_executable(output)?;
    Ok(())
}


/// ELF's own symbol hash, which `DT_HASH` indexes a shared object by.
///
/// The loader computes this over a name it is looking for and walks one
/// bucket, so a table built with a different function is a library whose
/// symbols cannot be found - and nothing says so at link time. The shifts and
/// the mask are the System V ABI's, written out rather than borrowed.
fn elf_hash(name: &[u8]) -> u32 {
    let mut h: u32 = 0;
    for &c in name {
        h = (h << 4).wrapping_add(u32::from(c));
        let g = h & 0xf000_0000;
        if g != 0 {
            h ^= g >> 24;
        }
        h &= !g;
    }
    h
}

/// One symbol a shared object publishes.
struct Export {
    name: String,
    address: u64,
    bind: u8,
    kind: u8,
    shndx: u16,
}

/// The read-only half of a shared object's dynamic information.
///
/// Three tables that the loader reads and never writes: the hash, the symbols
/// and their names. They go in the executable segment because that segment is
/// the one that is mapped read-only, and `.dynamic` - which the loader DOES
/// write, through `DT_DEBUG` - goes in the writable one.
struct DynRo {
    hash: Vec<u8>,
    dynsym: Vec<u8>,
    dynstr: Vec<u8>,
    /// Where the SONAME sits in `dynstr`, because `DT_SONAME` is an offset
    /// into it rather than a string - and a caller working that out for
    /// itself would be a second copy of this layout.
    soname_off: u32,
}

/// Build those three tables for a set of exports and a SONAME.
///
/// The null symbol at index zero is the format's and not a placeholder: a
/// hash bucket or chain entry of zero means "nothing", so index zero can
/// never be a real symbol.
fn dyn_ro(exports: &[Export], soname: &str) -> DynRo {
    let mut dynstr: Vec<u8> = vec![0];
    let soname_off = dynstr.len() as u32;
    dynstr.extend(soname.as_bytes());
    dynstr.push(0);

    let mut dynsym: Vec<u8> = vec![0u8; 24];
    let mut hashes: Vec<u32> = vec![0];
    for e in exports {
        let nameoff = dynstr.len() as u32;
        dynstr.extend(e.name.as_bytes());
        dynstr.push(0);
        hashes.push(elf_hash(e.name.as_bytes()));
        dynsym.extend(nameoff.to_le_bytes());
        dynsym.push((e.bind << 4) | e.kind);
        dynsym.push(0); // st_other
        dynsym.extend(e.shndx.to_le_bytes());
        dynsym.extend(e.address.to_le_bytes());
        dynsym.extend(0u64.to_le_bytes()); // st_size, which is not tracked here
    }

    // THE BUCKETS, AND A CHAIN PER SYMBOL. `nchain` is the number of symbols
    // rather than a length of its own: the chain is indexed BY symbol index,
    // which is what lets the loader follow a bucket through the table.
    let nsym = hashes.len();
    let nbucket = std::cmp::max(1, nsym / 3);
    let mut bucket = vec![0u32; nbucket];
    let mut chain = vec![0u32; nsym];
    for i in (1..nsym).rev() {
        let b = (hashes[i] as usize) % nbucket;
        chain[i] = bucket[b];
        bucket[b] = i as u32;
    }
    let mut hash: Vec<u8> = Vec::new();
    hash.extend((nbucket as u32).to_le_bytes());
    hash.extend((nsym as u32).to_le_bytes());
    for b in bucket {
        hash.extend(b.to_le_bytes());
    }
    for c in chain {
        hash.extend(c.to_le_bytes());
    }
    DynRo {
        hash,
        dynsym,
        dynstr,
        soname_off,
    }
}

/// The `.dynamic` array, which is everything the loader is told about a
/// shared object.
///
/// Seven entries and the terminator. `SYMENT` is 24 because that is the size
/// of an ELF64 symbol and the loader strides the table by it; `STRSZ` is read
/// to bound the names. A missing `HASH` is a library whose symbols cannot be
/// looked up at all, which is why it is first.
fn dyn_section(hash_at: u64, symtab_at: u64, strtab_at: u64, strsz: u64, soname_off: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut put = |tag: i64, val: u64| {
        out.extend(tag.to_le_bytes());
        out.extend(val.to_le_bytes());
    };
    put(dt::HASH, hash_at);
    put(dt::SYMTAB, symtab_at);
    put(dt::STRTAB, strtab_at);
    put(dt::STRSZ, strsz);
    put(dt::SYMENT, 24);
    put(dt::SONAME, soname_off);
    put(dt::NULL, 0);
    out
}

/// Overwrite a run of bytes, which is what relaxing a TLS sequence does.
fn write_bytes(buf: &mut [u8], at: usize, bytes: &[u8]) -> Result<(), String> {
    let s = buf.get_mut(at..at + bytes.len()).ok_or_else(|| {
        format!(
            "a {}-byte instruction sequence at {at} is past its section",
            bytes.len()
        )
    })?;
    s.copy_from_slice(bytes);
    Ok(())
}

fn write32(buf: &mut [u8], at: usize, v: u32) -> Result<(), String> {
    let s = buf
        .get_mut(at..at + 4)
        .ok_or_else(|| format!("a 4-byte relocation at {at} is past its section"))?;
    s.copy_from_slice(&v.to_le_bytes());
    Ok(())
}

#[cfg(unix)]
fn make_executable(p: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perm = std::fs::metadata(p)
        .map_err(|e| format!("{}: {e}", p.display()))?
        .permissions();
    perm.set_mode(0o755);
    std::fs::set_permissions(p, perm).map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(not(unix))]
fn make_executable(_p: &Path) -> Result<(), String> {
    // Windows carries no execute bit; an ELF executable written here is for
    // the other side of the mount anyway.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_stub_calls_main_and_leaves_through_exit_group() {
        // THE ONE PIECE OF MACHINE CODE THIS MODULE WRITES ITSELF, so it is
        // asserted byte by byte. A wrong displacement here is a program that
        // jumps into the middle of something and the symptom is a signal, not
        // a message.
        let stub = start_stub(0x401_000, 0x401_100, None);
        assert_eq!(stub[0], 0xe8, "a near call");
        let disp = i32::from_le_bytes([stub[1], stub[2], stub[3], stub[4]]);
        // From the END of the five-byte instruction, which is the whole point.
        assert_eq!(
            0x401_100i64 + 5 + disp as i64,
            0x401_000,
            "the displacement must land on main"
        );
        assert_eq!(&stub[5..7], &[0x89, 0xc7], "mov edi, eax");
        assert_eq!(stub[7], 0xb8, "mov eax, imm32");
        assert_eq!(
            u32::from_le_bytes([stub[8], stub[9], stub[10], stub[11]]),
            231,
            "exit_group"
        );
        assert_eq!(&stub[12..14], &[0x0f, 0x05], "syscall");
        assert_eq!(stub.len(), 14);
    }

    #[test]
    fn an_archive_and_an_executable_are_refused_by_name() {
        // The three mistakes a caller actually makes are passing an archive,
        // passing an executable, and passing another target's object. Each
        // says which rather than failing somewhere later.
        let dir = std::env::temp_dir();
        let ar = dir.join("librarian-elf-test.a");
        std::fs::write(&ar, b"!<arch>\n").expect("write");
        let e = read(&ar).expect_err("an archive is not an object");
        assert!(e.contains("archive"), "{e}");

        let not_elf = dir.join("librarian-elf-test.bin");
        std::fs::write(&not_elf, vec![0u8; 128]).expect("write");
        let e = read(&not_elf).expect_err("zeroes are not an object");
        assert!(e.contains("not an ELF"), "{e}");

        let tiny = dir.join("librarian-elf-tiny.o");
        std::fs::write(&tiny, b"\x7fELF").expect("write");
        let e = read(&tiny).expect_err("four bytes is not an object");
        assert!(e.contains("not an ELF object"), "{e}");
    }

    #[test]
    fn linking_nothing_is_refused() {
        let e = link(&[], Path::new("a.out"), false).expect_err("nothing to link");
        assert!(e.contains("nothing to link"), "{e}");
    }
    /// Ubuntu's `libm.a` is this, not an archive. Linking anything that calls
    /// `sqrt` depends on reading it, so the parser is checked against the
    /// shape of the real file rather than against a tidied version.
    #[test]
    fn a_linker_script_names_the_files_it_groups() {
        let text = "/* GNU ld script\n*/\nOUTPUT_FORMAT(elf64-x86-64)\n\
GROUP ( /usr/lib/x86_64-linux-gnu/libm-2.39.a /usr/lib/x86_64-linux-gnu/libmvec.a )\n";
        let got = ld_script_inputs("libm.a", text).expect("a GROUP of two files");
        assert_eq!(
            got,
            vec![
                "/usr/lib/x86_64-linux-gnu/libm-2.39.a".to_string(),
                "/usr/lib/x86_64-linux-gnu/libmvec.a".to_string()
            ]
        );
    }

    /// `OUTPUT_FORMAT` names a format, not an input, and taking it for one
    /// would send the linker looking for a file called `elf64-x86-64`.
    #[test]
    fn a_format_is_not_an_input() {
        let got = ld_script_inputs("x.a", "OUTPUT_FORMAT(elf64-x86-64)\nINPUT(/a/b.o)\n")
            .expect("one input");
        assert_eq!(got, vec!["/a/b.o".to_string()]);
    }

    /// A path inside a comment is not an input either. The real files open
    /// with a comment, so this is the first thing a careless reader gets wrong.
    #[test]
    fn a_path_in_a_comment_is_not_an_input() {
        let got = ld_script_inputs("x.a", "/* INPUT(/wrong/one.a) */\nINPUT(/right/one.a)\n")
            .expect("one input");
        assert_eq!(got, vec!["/right/one.a".to_string()]);
    }

    /// `-lm` means "search the directories for libm", and this linker is given
    /// its inputs as paths. Saying so names the gap rather than failing to
    /// open a file called `-lm`.
    #[test]
    fn a_library_to_be_searched_for_is_refused_by_name() {
        let e = ld_script_inputs("x.a", "GROUP ( -lm /a/b.a )").expect_err("no search path");
        assert!(e.contains("-lm"), "{e}");
        assert!(e.contains("search"), "{e}");
    }

    /// THE SCRIPT'S PATHS ARE TRUE ON THE MACHINE THAT WROTE IT.
    ///
    /// Which is not the machine linking, whenever this tree links for one host
    /// from another - and that is how tools/layer.sh runs on this one. The
    /// shape is built rather than described: a script naming a path this host
    /// does not have, and that same file present under a root.
    #[test]
    fn an_input_a_script_names_is_resolved_under_the_declared_root() {
        let dir = std::env::temp_dir().join("librarian-root-test");
        let under = dir.join("librarian-not-a-real-prefix");
        std::fs::create_dir_all(&under).expect("the root");
        std::fs::write(under.join("libm-2.39.a"), b"!<arch>\n").expect("the archive");
        let script = dir.join("libm-script.a");
        std::fs::write(
            &script,
            b"GROUP ( /librarian-not-a-real-prefix/libm-2.39.a )",
        )
        .expect("the script");

        let e = expand_inputs(std::slice::from_ref(&script), None)
            .expect_err("that path is not on this host");
        assert!(e.contains("libm-2.39.a"), "{e}");

        let got = expand_inputs(std::slice::from_ref(&script), Some(&dir))
            .expect("the same file, under the root");
        assert_eq!(got, vec![under.join("libm-2.39.a")]);
    }

    /// An unterminated list cannot be read, and guessing where it ended would
    /// link a different program than the file describes.
    #[test]
    fn an_unclosed_list_is_refused() {
        let e = ld_script_inputs("x.a", "GROUP ( /a/b.a").expect_err("unclosed");
        assert!(e.contains("never \nclosed") || e.contains("never closed"), "{e}");
    }
}
