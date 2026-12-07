//! An assembler for the assembly this compiler emits.
//!
//! [`crate::elf`] reads relocatable objects and writes executables, and
//! [`crate::coff`] does the same for PE. The step between the two - our own
//! assembly text to an object's bytes - was the one nobody had written, and
//! G-40 is that row: `-c` spawned `as`, and on Windows, the host this tree is
//! developed on, there is none, so this compiler could not produce an object
//! at all there and every suite that needs one ran in a distro.
//!
//! ## It assembles OUR output, and says so when it is given anything else
//!
//! This is not a general x86-64 assembler and does not pretend to be. The set
//! it has to cover was **counted** rather than guessed: 317 of
//! `src/cc/check.sh`'s cases were compiled to assembly, 26,026 lines of it,
//! and what came out is **73 mnemonics in 125 distinct operand shapes**. Six
//! of those shapes are 80% of every instruction emitted:
//!
//! ```text
//!   2871  push   r64        1412  mov  imm,r64
//!   2818  pop    r64        1238  mov  r64,r64
//!   2218  lea    mem,r64     600  movl mem,r32
//! ```
//!
//! Anything outside that set is **refused by name**, which is the whole
//! reason to write the census down: an assembler that guesses at an encoding
//! it has not been taught produces an object that links, runs and computes
//! something else. A refusal costs a message; a wrong encoding ships.
//!
//! ## AT&T, source first, and the suffix is the size
//!
//! `mov %rsp, %rbp` moves rsp INTO rbp. A suffix on the mnemonic fixes the
//! operand width - `movl`, `movq`, `movb`, `movw` - and without one the width
//! comes from the registers named. `lock` and `rep` are prefixes on the line
//! rather than instructions, and a line may carry two instructions separated
//! by a semicolon, which our own emitter writes in one place.
//!
//! BOTH CODE GENERATORS, not one. `crate::cc::x86` writes the C path and
//! `crate::x64` writes every other language that reaches machine code through
//! `crate::emitter`, and the two do not spell the same instruction the same
//! way: `leaq`, `pushq`, `salq` and `idivq` against `lea`, `push`, `sal` and
//! `idiv`. A suffix this does not strip is simply not the name it matches on,
//! so the second generator was refused outright until it was measured too.
//!
//! ## What it writes, and what it does not
//!
//! [`object`] writes a relocatable ELF object: `.text`, `.rodata`, `.data`,
//! `.bss` and the four DWARF sections our own `-g` emits. `.debug_info`,
//! `.debug_abbrev` and `.debug_str` arrive as bytes from the code generator;
//! `.debug_line` does NOT - our `-g` writes that section empty with a label
//! at offset zero and leaves the line program to the assembler, exactly as
//! gcc and clang do, so [`line_program`] builds it from the `.file` and
//! `.loc` directives.
//!
//! `.eh_frame` IS BUILT THE SAME WAY, from the `.cfi_*` directives - see
//! [`eh_frame`]. It was not, for a while: the directives were read and
//! dropped, which made every one of them in this compiler's careful output a
//! comment and left an unwinder nothing to walk. gdb coped by assuming the
//! CFA is `%rbp + 16`, which held for every prologue this compiler wrote
//! until G-17's register allocator began saving registers before
//! `push %rbp`; then it read a `double` as a return address. A dropped
//! directive is not a smaller output, it is a wrong one.
//!
//! No COMDAT and no section groups, so a C++ inline function or template
//! instantiation - which every unit that uses one must emit for the linker
//! to keep a single copy - is refused by name at its `.section` line.
//! x86-64 only, and ELF only: a PE object needs a code generator that emits
//! the Windows ABI and a COFF object writer beside `crate::coff`'s reader.


use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// Which file of registers an operand names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    /// The general-purpose registers.
    Gpr,
    /// The SSE registers.
    Xmm,
}

/// One register, by number and width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reg {
    /// 0..15, as the encoding numbers them.
    pub num: u8,
    /// In bytes: 1, 2, 4, 8 - or 16 for an xmm.
    pub width: u8,
    pub file: File,
}

/// A memory operand: `disp(base,index,scale)`, or `sym(%rip)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mem {
    pub base: Option<Reg>,
    pub index: Option<Reg>,
    pub scale: u8,
    pub disp: i64,
    /// A symbol in place of a displacement, which needs a relocation.
    pub sym: Option<String>,
    /// Whether the base is `%rip`.
    pub rip: bool,
    /// The segment override prefix byte, when one was written: `0x64` for
    /// `%fs:` and `0x65` for `%gs:`. ONE BYTE AND NOT AN ENUM OF SIX,
    /// because `%cs:`, `%ds:`, `%es:` and `%ss:` have no effect in 64-bit
    /// mode and nothing this tree emits writes them; a name for a prefix
    /// that does nothing would be a name nothing can use.
    pub seg: Option<u8>,
}

/// One operand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    Imm(i64),
    Reg(Reg),
    Mem(Mem),
    /// A bare name, which is a branch or call target.
    Sym(String),
    /// `*%rax`: the target is in the register.
    Indirect(Reg),
}

/// Where a patch goes and what it names.
#[derive(Clone, Debug)]
pub struct Fixup {
    /// Which section's bytes.
    pub section: Sec,
    /// Where in them.
    pub at: usize,
    /// The name.
    pub sym: String,
    /// The relocation type, in ELF's numbering.
    pub kind: u32,
    pub addend: i64,
}

/// The four sections this assembles into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sec {
    Text,
    Rodata,
    Data,
    Bss,
    /// The four DWARF sections our own `-g` writes. THEY ARE NAMED AND NOT
    /// ARBITRARY, because the set both code generators emit is a measured
    /// closed list and a section outside it is refused by name - the same
    /// rule the instruction set follows. `.debug_line` is the odd one: our
    /// generator writes it EMPTY with a label at offset zero and leaves the
    /// line program to the assembler, which is why this one has to build it.
    DebugInfo,
    DebugAbbrev,
    DebugLine,
    DebugStr,
    /// THE CALL FRAME INFORMATION, BUILT HERE FROM THE `.cfi_` DIRECTIVES.
    ///
    /// Like `.debug_line`, this one is the assembler's to write: a frame
    /// description says what the stack looks like AT A GIVEN INSTRUCTION,
    /// and the byte offset of that instruction is not known until the code
    /// is laid out. The compiler says `.cfi_def_cfa_offset 16` after its
    /// `push`; only this knows the push was one byte.
    EhFrame,
    /// The exception table a `catch` is dispatched from, which the compiler
    /// writes byte by byte and this only has to place.
    GccExceptTable,
}

impl Sec {
    /// Its name, as the object spells it.
    pub fn name(self) -> &'static str {
        match self {
            Sec::Text => ".text",
            Sec::Rodata => ".rodata",
            Sec::Data => ".data",
            Sec::Bss => ".bss",
            Sec::DebugInfo => ".debug_info",
            Sec::DebugAbbrev => ".debug_abbrev",
            Sec::DebugLine => ".debug_line",
            Sec::DebugStr => ".debug_str",
            Sec::EhFrame => ".eh_frame",
            Sec::GccExceptTable => ".gcc_except_table",
        }
    }

    /// Every section this writes, in the order an object lists them.
    pub fn all() -> [Sec; 10] {
        [
            Sec::Text,
            Sec::Rodata,
            Sec::Data,
            Sec::Bss,
            Sec::DebugInfo,
            Sec::DebugAbbrev,
            Sec::DebugLine,
            Sec::DebugStr,
            Sec::EhFrame,
            Sec::GccExceptTable,
        ]
    }
}

/// One symbol the assembled object carries.
#[derive(Clone, Debug)]
pub struct Sym {
    pub name: String,
    /// None for an undefined symbol - one the object refers to and does not
    /// define.
    pub section: Option<Sec>,
    pub offset: u64,
    pub global: bool,
    /// Whether `.type NAME, @function` was said of it.
    pub function: bool,
    /// Whether `.type NAME, @object` was said of it - a variable rather than
    /// a function. Both were dropped until libuv's own suite was run: every
    /// symbol this wrote came out `NOTYPE size=0` where gcc writes `OBJECT`
    /// or `FUNC` with the real size, and `nm -S`, a debugger asked what a
    /// name is, and a linker folding identical data all read those fields.
    pub object: bool,
    /// What `.size NAME, <n>` or `.size NAME, .-NAME` said, in bytes. Zero
    /// where nothing said, which is also what an undefined symbol carries.
    pub size: u64,
}

/// What an assemble produced.
#[derive(Debug, Default)]
pub struct Assembled {
    pub text: Vec<u8>,
    pub rodata: Vec<u8>,
    pub data: Vec<u8>,
    /// `.bss` carries no bytes, only a length.
    pub bss: u64,
    pub debug_info: Vec<u8>,
    pub debug_abbrev: Vec<u8>,
    pub debug_line: Vec<u8>,
    pub debug_str: Vec<u8>,
    pub eh_frame: Vec<u8>,
    pub gcc_except_table: Vec<u8>,
    /// ONE RECORD PER `.cfi_startproc`, which `eh_frame` turns into the
    /// section after the code is laid out.
    pub frames: Vec<Frame>,
    pub symbols: Vec<Sym>,
    pub fixups: Vec<Fixup>,
    /// The source files `.file` named, and every `.loc` with the `.text`
    /// offset it sat at. The line program is built from these at the end of
    /// the pass, because an address is only known once the code is laid out.
    pub files: Vec<(u32, String)>,
    pub locs: Vec<(u32, u32, u64)>,
    /// WHETHER THE FILE ASKED FOR A `.note.GNU-stack` SECTION.
    ///
    /// It carries no bytes, and for a while this assembler read the
    /// directive and threw it away on the grounds that there was nothing to
    /// write. THE SECTION'S PRESENCE IS THE MESSAGE: an object without one
    /// is an object that has not said whether it wants an executable stack,
    /// and GNU ld answers that by warning
    ///
    ///   missing .note.GNU-stack section implies executable stack
    ///
    /// and giving the program one. Four cases of `check.sh` link with
    /// `-Werror`-ish strictness and failed on exactly that warning, which is
    /// how a dropped empty section turned out to be a security property.
    pub note_stack: bool,
}

impl Assembled {
    /// The bytes of a section, `.bss` reading empty because it has none.
    fn bytes(&self, s: Sec) -> &[u8] {
        match s {
            Sec::Text => &self.text,
            Sec::Rodata => &self.rodata,
            Sec::Data => &self.data,
            Sec::Bss => &[],
            Sec::DebugInfo => &self.debug_info,
            Sec::DebugAbbrev => &self.debug_abbrev,
            Sec::DebugLine => &self.debug_line,
            Sec::DebugStr => &self.debug_str,
            Sec::EhFrame => &self.eh_frame,
            Sec::GccExceptTable => &self.gcc_except_table,
        }
    }
    /// How far into a section the next byte lands.
    fn len(&self, s: Sec) -> u64 {
        match s {
            Sec::Bss => self.bss,
            other => self.bytes(other).len() as u64,
        }
    }
    /// Put one byte into a section. `.bss` takes the length and drops the
    /// byte, which is what a section with no contents means.
    fn push(&mut self, s: Sec, b: u8) {
        match s {
            Sec::Text => self.text.push(b),
            Sec::Rodata => self.rodata.push(b),
            Sec::Data => self.data.push(b),
            Sec::Bss => self.bss += 1,
            Sec::DebugInfo => self.debug_info.push(b),
            Sec::DebugAbbrev => self.debug_abbrev.push(b),
            Sec::DebugLine => self.debug_line.push(b),
            Sec::DebugStr => self.debug_str.push(b),
            Sec::EhFrame => self.eh_frame.push(b),
            Sec::GccExceptTable => self.gcc_except_table.push(b),
        }
    }
}

/// ONE FUNCTION'S FRAME DESCRIPTION, as the `.cfi_` directives gave it.
///
/// Collected during the pass and turned into `.eh_frame` by [`eh_frame`] once
/// the code is laid out, for the reason `Sec::EhFrame` gives: a frame
/// description is a statement about a POINT IN THE INSTRUCTION STREAM, and the
/// compiler can only say which directive follows which instruction.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    /// Where `.cfi_startproc` and `.cfi_endproc` stood, as `.text` offsets.
    pub start: u64,
    pub end: u64,
    /// The symbol defined at `start`, which the frame's address is relocated
    /// against.
    pub sym: String,
    /// Each operation and the `.text` offset it applies from.
    pub ops: Vec<(u64, Cfa)>,
    /// `.cfi_personality` and `.cfi_lsda`, in a function that catches.
    pub personality: Option<String>,
    pub lsda: Option<String>,
}

/// The call-frame operations our two code generators emit - the whole set,
/// measured: `.cfi_def_cfa_offset` twelve times, `.cfi_offset` seven,
/// `.cfi_def_cfa_register` six. Nothing else appears in the tree, so nothing
/// else is encoded, and an unknown `.cfi_` directive is dropped rather than
/// guessed at.
#[derive(Clone, Copy, Debug)]
pub enum Cfa {
    /// `DW_CFA_def_cfa_offset`: the CFA is this many bytes above the current
    /// register.
    DefCfaOffset(u64),
    /// `DW_CFA_offset`: this register's old value is saved this many bytes
    /// BELOW the CFA. The directive writes the byte count and the encoding
    /// wants it divided by the data alignment, which is -8.
    Offset(u8, u64),
    /// `DW_CFA_def_cfa_register`: the CFA is measured from this register now,
    /// at the offset already in force.
    DefCfaRegister(u8),
}

/// A register's DWARF number from its ENCODING number, which is a different
/// order for the first eight and the same for the rest.
///
/// TAKEN FROM THE ABI AND NOT DERIVED. The encoding puts %rcx at 1 and %rdx at
/// 2; DWARF puts %rdx at 1 and %rcx at 2, and swaps %rsi/%rdi with %rbp/%rsp
/// as well. Getting it wrong writes a frame description that restores the
/// wrong register, which an unwinder follows into nowhere.
fn dwarf_reg(enc: u8) -> u8 {
    const MAP: [u8; 16] = [0, 2, 1, 3, 7, 6, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15];
    MAP[(enc & 15) as usize]
}

/// ELF's x86-64 relocation types, the three this emits.
pub mod rel {
    /// A 32-bit pc-relative patch: a call or a jump to a name.
    pub const PLT32: u32 = 4;
    /// A 32-bit pc-relative patch to a data address.
    pub const PC32: u32 = 2;
    /// A 64-bit absolute address, which is what `.quad name` wants.
    pub const SIXTY_FOUR: u32 = 1;
    /// A 32-bit absolute address, which is what DWARF uses to point from one
    /// of its sections into another: `.long .Ldebug_line0`.
    pub const THIRTY_TWO: u32 = 10;
    /// THE OFFSET OF A NAME'S SLOT IN THE GLOBAL OFFSET TABLE, pc-relative.
    ///
    /// `mov environ@GOTPCREL(%rip), %rax` does not want `environ`'s address
    /// patched into `.text` - the address is not known until the program is
    /// loaded - it wants the address of the word the LOADER will write it
    /// into. Those are different relocations and the suffix is the only
    /// thing that says which, so an assembler that keeps `@GOTPCREL` as part
    /// of the name asks for the wrong one against a symbol nothing defines.
    /// GNU ld says so and refuses:
    ///
    ///   relocation against `environ@GOTPCREL' in read-only section `.text'
    ///
    /// The control writes `R_X86_64_REX_GOTPCRELX`, 42, which is this one
    /// plus permission for the linker to turn the load into a `lea` when it
    /// turns out to know the address after all. This writes 9, which is the
    /// same request without the permission: correct, and one instruction
    /// slower in the cases where the relaxation would have applied.
    pub const GOTPCREL: u32 = 9;
}

/// SPLIT A NAME FROM THE RELOCATION ITS SUFFIX ASKS FOR.
///
/// `puts@PLT` is the symbol `puts` and a request for a call through the
/// procedure linkage table; `environ@GOTPCREL` is the symbol `environ` and a
/// request for its global-offset-table slot. NEITHER SUFFIX IS PART OF THE
/// SYMBOL'S NAME, and leaving it there puts a name no object defines into the
/// table - which GNU ld tolerates for `@PLT`, by stripping it back off, and
/// refuses for `@GOTPCREL`. Four cases of `check.sh` failed on that, and
/// `@PLT` only ever worked by the linker's good manners.
///
/// A suffix this does not know is REFUSED BY NAME rather than kept or
/// ignored, because every one of them names a different relocation and
/// guessing picks the wrong one in silence.
fn sym_suffix(name: &str, plain: u32) -> Result<(String, u32), String> {
    match name.split_once('@') {
        None => Ok((name.to_string(), plain)),
        Some((bare, "PLT")) => Ok((bare.to_string(), rel::PLT32)),
        Some((bare, "GOTPCREL")) => Ok((bare.to_string(), rel::GOTPCREL)),
        Some((_, other)) => Err(format!(
            "`@{other}` is not a relocation suffix this assembles - each one names a \ndifferent relocation and the wrong one cannot be noticed downstream"
        )),
    }
}

/// Every register name our emitter writes, and what it means.
///
/// SPELLED OUT RATHER THAN COMPUTED. `%r8b` and `%bpl` are both 8-bit and
/// neither is derivable from the other's name, and the four legacy 8-bit
/// names (`%ah` and friends) are deliberately absent because our emitter
/// never writes one - so a line that names `%ah` is refused rather than
/// silently read as `%spl`, which is the register that number means once a
/// REX prefix is present.
fn register(name: &str) -> Option<Reg> {
    const G64: [&str; 16] = [
        "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11",
        "r12", "r13", "r14", "r15",
    ];
    const G32: [&str; 16] = [
        "eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d",
        "r11d", "r12d", "r13d", "r14d", "r15d",
    ];
    const G16: [&str; 16] = [
        "ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8w", "r9w", "r10w", "r11w",
        "r12w", "r13w", "r14w", "r15w",
    ];
    const G8: [&str; 16] = [
        "al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b",
        "r12b", "r13b", "r14b", "r15b",
    ];
    for (table, width) in [(G64, 8u8), (G32, 4), (G16, 2), (G8, 1)] {
        if let Some(i) = table.iter().position(|r| *r == name) {
            return Some(Reg { num: i as u8, width, file: File::Gpr });
        }
    }
    if let Some(n) = name.strip_prefix("xmm") {
        if let Ok(n) = n.parse::<u8>() {
            if n < 16 {
                return Some(Reg { num: n, width: 16, file: File::Xmm });
            }
        }
    }
    None
}

/// Read one operand.
fn operand(text: &str) -> Result<Operand, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("an empty operand".into());
    }
    // A SEGMENT OVERRIDE IS A PREFIX ON THE OPERAND AND NOT AN OPERAND. It is
    // stripped here and the rest is read as the memory operand it is, so
    // `%fs:0x28`, `%fs:40(%rbx)` and `%fs:x@TPOFF(%rip)` all go through the
    // same code as their unprefixed spellings. Only `%fs:` and `%gs:` are
    // read, because in 64-bit mode the other four segment registers have a
    // zero base and the prefix does nothing.
    for (name, byte) in [("%fs:", 0x64u8), ("%gs:", 0x65u8)] {
        if let Some(rest) = t.strip_prefix(name) {
            let inner = operand(rest)?;
            return match inner {
                Operand::Mem(m) => Ok(Operand::Mem(Mem { seg: Some(byte), ..m })),
                // `%fs:0x28` has no brackets, so the recursive read above
                // cannot see a memory operand in it at all - it is a bare
                // number and would come back as a symbol. An absolute
                // displacement with a segment is the WHOLE POINT of this
                // form, which is how the stack guard is read, so it is built
                // here rather than left to look like a name.
                Operand::Sym(name) => {
                    let disp = number(&name)
                        .map_err(|_| format!("`{t}` is a segment operand and `{name}` is not a displacement"))?;
                    Ok(Operand::Mem(Mem {
                        base: None,
                        index: None,
                        scale: 1,
                        disp,
                        sym: None,
                        rip: false,
                        seg: Some(byte),
                    }))
                }
                other => Err(format!("`{t}` puts a segment on {other:?}, which is not memory")),
            };
        }
    }
    if let Some(n) = t.strip_prefix('$') {
        return number(n).map(Operand::Imm);
    }
    if let Some(r) = t.strip_prefix('%') {
        return register(r)
            .map(Operand::Reg)
            .ok_or_else(|| format!("`%{r}` is not a register this assembler knows"));
    }
    if let Some(open) = t.find('(') {
        let head = t[..open].trim();
        let close = t
            .rfind(')')
            .ok_or_else(|| format!("`{t}` opens a memory operand and does not close it"))?;
        let inside = &t[open + 1..close];
        let parts: Vec<&str> = inside.split(',').map(str::trim).collect();
        let name = |p: &str| -> Result<Reg, String> {
            p.strip_prefix('%')
                .and_then(register)
                .ok_or_else(|| format!("`{p}` is not a register a memory operand can use"))
        };
        if parts.first().map(|p| *p == "%rip").unwrap_or(false) {
            if head.is_empty() {
                return Err(format!("`{t}` is rip-relative and names nothing"));
            }
            return Ok(Operand::Mem(Mem {
                base: None,
                index: None,
                scale: 1,
                disp: 0,
                sym: Some(head.to_string()),
                rip: true,
                seg: None,
            }));
        }
        let disp = if head.is_empty() { 0 } else { number(head)? };
        let base = if parts[0].is_empty() { None } else { Some(name(parts[0])?) };
        let (index, scale) = match parts.len() {
            1 => (None, 1),
            2 => (Some(name(parts[1])?), 1),
            3 => (
                Some(name(parts[1])?),
                parts[2]
                    .parse::<u8>()
                    .map_err(|_| format!("`{}` is not a scale", parts[2]))?,
            ),
            n => return Err(format!("`{t}` has {n} parts inside its brackets")),
        };
        if !matches!(scale, 1 | 2 | 4 | 8) {
            return Err(format!("a scale of {scale} is not one the encoding has"));
        }
        let seg = None;
        return Ok(Operand::Mem(Mem { base, index, scale, disp, sym: None, rip: false, seg }));
    }
    if let Some(rest) = t.strip_prefix('*') {
        // `call *%r11`: the address is in the register, not after the
        // opcode. Only the register form is encoded; `*(%rax)` would be a
        // second memory read and our emitter does not write one.
        if let Some(r) = rest.strip_prefix('%').and_then(register) {
            return Ok(Operand::Indirect(r));
        }
        return Err(format!("`{t}` is an indirect jump through memory, which this does not encode"));
    }
    Ok(Operand::Sym(t.to_string()))
}

/// A number, in any of the three bases our emitter writes.
fn number(t: &str) -> Result<i64, String> {
    let t = t.trim();
    let (neg, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let v = if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        i64::from_str_radix(h, 16).map_err(|_| format!("`{t}` is not a hexadecimal number"))?
    } else if t.len() > 1 && t.starts_with('0') {
        i64::from_str_radix(&t[1..], 8).map_err(|_| format!("`{t}` is not an octal number"))?
    } else {
        t.parse::<i64>().map_err(|_| format!("`{t}` is not a number"))?
    };
    Ok(if neg { -v } else { v })
}

/// The REX prefix, or none when none is needed.
///
/// `w` is the 64-bit operand flag, and `r`/`x`/`b` are the fourth bit of the
/// three register fields. An 8-bit operand naming `%spl`, `%bpl`, `%sil` or
/// `%dil` REQUIRES a REX prefix even when every bit of it is zero, because
/// those four numbers mean `%ah`, `%ch`, `%dh` and `%bh` without one - which
/// is the one place where emitting no prefix changes the register.
fn rex(w: bool, r: u8, x: u8, b: u8, need: bool) -> Option<u8> {
    let byte = 0x40 | (w as u8) << 3 | ((r >> 3) & 1) << 2 | ((x >> 3) & 1) << 1 | ((b >> 3) & 1);
    if byte != 0x40 || need {
        Some(byte)
    } else {
        None
    }
}

/// Whether an 8-bit register forces a REX prefix to be spelled.
fn needs_rex8(r: Option<Reg>) -> bool {
    matches!(r, Some(Reg { num: 4..=7, width: 1, file: File::Gpr }))
}

/// Push a ModRM byte for a register-to-register form.
fn modrm_rr(out: &mut Vec<u8>, reg: u8, rm: u8) {
    out.push(0xc0 | (reg & 7) << 3 | (rm & 7));
}

/// Push ModRM, SIB and displacement for a memory operand.
///
/// THE FOUR SHAPES THE ENCODING TREATS SPECIALLY, each of which is a bug if
/// missed: `%rsp` as a base always needs a SIB byte, because the number that
/// means rsp in the rm field means "there is a SIB" instead; `%rbp` and
/// `%r13` with no displacement need an explicit zero one, because mod=00 with
/// their number means rip-relative or SIB-with-no-base; a displacement that
/// fits in a byte takes the short form; and rip-relative is mod=00 with
/// rm=101 and a four-byte patch.
fn modrm_mem(out: &mut Vec<u8>, reg: u8, m: &Mem, sec: Sec, fixups: &mut Vec<Fixup>) -> Result<(), String> {
    if m.rip {
        out.push((reg & 7) << 3 | 0b101);
        let sym = m.sym.clone().expect("rip-relative has a name");
        let (sym, kind) = sym_suffix(&sym, rel::PC32)?;
        fixups.push(Fixup { section: sec, at: out.len(), sym, kind, addend: -4 });
        out.extend([0, 0, 0, 0]);
        return Ok(());
    }
    // AN ABSOLUTE ADDRESS, WHICH ONLY A SEGMENT OPERAND REACHES HERE. mod=00
    // with rm=100 says "there is a SIB"; a SIB whose base field is 101 and
    // whose index field is 100 says "no base, no index, a four-byte
    // displacement". Without a segment prefix this would be an address near
    // zero and no part of this tree emits one, so it is refused above unless
    // a segment put it there - which is how `%fs:0x28`, the stack guard, is
    // read, and the control assembler writes the same five bytes for it.
    if m.base.is_none() && m.index.is_none() {
        if m.seg.is_none() {
            return Err("a memory operand with no base register".to_string());
        }
        if m.sym.is_some() {
            return Err("a segment operand with a symbol and no base is not a form this assembles: the displacement has to be a number".to_string());
        }
        out.push((reg & 7) << 3 | 0b100);
        out.push(0b00 << 6 | 0b100 << 3 | 0b101);
        out.extend((m.disp as i32).to_le_bytes());
        return Ok(());
    }
    let base = m.base.ok_or_else(|| "a memory operand with no base register".to_string())?;
    let needs_sib = m.index.is_some() || (base.num & 7) == 4;
    let short = m.disp >= -128 && m.disp <= 127;
    let zero = m.disp == 0 && (base.num & 7) != 5;
    let mode = if zero {
        0b00
    } else if short {
        0b01
    } else {
        0b10
    };
    if needs_sib {
        out.push(mode << 6 | (reg & 7) << 3 | 0b100);
        let idx = match m.index {
            Some(i) => i.num,
            // No index: the number that means rsp in the index field means
            // "no index at all", which is why rsp cannot be one.
            None => 4,
        };
        let s = match m.scale {
            1 => 0,
            2 => 1,
            4 => 2,
            8 => 3,
            n => return Err(format!("a scale of {n} has no encoding")),
        };
        out.push(s << 6 | (idx & 7) << 3 | (base.num & 7));
    } else {
        out.push(mode << 6 | (reg & 7) << 3 | (base.num & 7));
    }
    match mode {
        0b00 => {}
        0b01 => out.push(m.disp as i8 as u8),
        _ => out.extend((m.disp as i32).to_le_bytes()),
    }
    Ok(())
}

/// The ALU group: which opcodes and which `/n` each name uses.
fn alu(mn: &str) -> Option<(u8, u8, u8)> {
    // (opcode for `op r, r/m`, opcode for `op r/m, r`, the /n for the
    // immediate forms)
    Some(match mn {
        "add" => (0x01, 0x03, 0),
        "or" => (0x09, 0x0b, 1),
        "and" => (0x21, 0x23, 4),
        "sub" => (0x29, 0x2b, 5),
        "xor" => (0x31, 0x33, 6),
        "cmp" => (0x39, 0x3b, 7),
        _ => return None,
    })
}

/// The condition codes, as `setcc` and `jcc` number them.
fn condition(tail: &str) -> Option<u8> {
    Some(match tail {
        "o" => 0x0,
        "no" => 0x1,
        "b" | "nae" | "c" => 0x2,
        "ae" | "nb" | "nc" => 0x3,
        "e" | "z" => 0x4,
        "ne" | "nz" => 0x5,
        "be" | "na" => 0x6,
        "a" | "nbe" => 0x7,
        "s" => 0x8,
        "ns" => 0x9,
        "p" | "pe" => 0xa,
        "np" | "po" => 0xb,
        "l" | "nge" => 0xc,
        "ge" | "nl" => 0xd,
        "le" | "ng" => 0xe,
        "g" | "nle" => 0xf,
        _ => return None,
    })
}

/// An SSE instruction's prefix byte and opcode, by name.
///
/// The prefix is what tells four otherwise identical opcodes apart: `0xf2` is
/// scalar double, `0xf3` scalar single, `0x66` packed double, and none is
/// packed single. Writing `addsd` as `addss`'s bytes gives a program that
/// runs and computes in the wrong precision, which no test of the object's
/// shape would catch.
fn sse(mn: &str) -> Option<(Option<u8>, u8, bool)> {
    // (prefix, opcode after 0x0f, whether the register operand is the
    // destination when written source-first)
    Some(match mn {
        "addsd" => (Some(0xf2), 0x58, true),
        "subsd" => (Some(0xf2), 0x5c, true),
        "mulsd" => (Some(0xf2), 0x59, true),
        "divsd" => (Some(0xf2), 0x5e, true),
        "addss" => (Some(0xf3), 0x58, true),
        "subss" => (Some(0xf3), 0x5c, true),
        "mulss" => (Some(0xf3), 0x59, true),
        "divss" => (Some(0xf3), 0x5e, true),
        "sqrtsd" => (Some(0xf2), 0x51, true),
        "ucomisd" => (Some(0x66), 0x2e, true),
        "comisd" => (Some(0x66), 0x2f, true),
        "ucomiss" => (None, 0x2e, true),
        "comiss" => (None, 0x2f, true),
        "cvtss2sd" => (Some(0xf3), 0x5a, true),
        "cvtsd2ss" => (Some(0xf2), 0x5a, true),
        "pxor" => (Some(0x66), 0xef, true),
        "xorps" => (None, 0x57, true),
        "andps" => (None, 0x54, true),
        "andpd" => (Some(0x66), 0x54, true),
        // ---- the PACKED operations, G-29
        //
        // THE WIDTH IS IN THE MNEMONIC AND NOT IN THE OPERANDS. Every one
        // of these reads sixteen bytes and writes sixteen, so `width(ops)`
        // says 16 for all of them and cannot tell `paddb` from `paddq`:
        // the opcode is the only thing that knows how many lanes those
        // sixteen bytes are. Writing `paddd` where `paddq` was meant gives
        // a program that runs and adds the wrong pairs of numbers.
        "paddb" => (Some(0x66), 0xfc, true),
        "paddw" => (Some(0x66), 0xfd, true),
        "paddd" => (Some(0x66), 0xfe, true),
        "paddq" => (Some(0x66), 0xd4, true),
        "psubb" => (Some(0x66), 0xf8, true),
        "psubw" => (Some(0x66), 0xf9, true),
        "psubd" => (Some(0x66), 0xfa, true),
        "psubq" => (Some(0x66), 0xfb, true),
        // `pand`, `por` and `pxor` HAVE NO WIDTH, because a bitwise
        // operation on sixteen bytes is the same whatever the lanes are.
        // `pxor` was already here for zeroing an xmm; the other two are new.
        "pand" => (Some(0x66), 0xdb, true),
        "por" => (Some(0x66), 0xeb, true),
        // The packed floating point, where multiply and divide DO exist -
        // unlike the integer side, which has no packed divide at all and no
        // 32-bit packed multiply before SSE4.1.
        "addps" => (None, 0x58, true),
        "subps" => (None, 0x5c, true),
        "mulps" => (None, 0x59, true),
        "divps" => (None, 0x5e, true),
        "addpd" => (Some(0x66), 0x58, true),
        "subpd" => (Some(0x66), 0x5c, true),
        "mulpd" => (Some(0x66), 0x59, true),
        "divpd" => (Some(0x66), 0x5e, true),

        _ => return None,
    })
}

/// One instruction, encoded into the section it belongs to.
///
/// `locked` and `repeated` are the two prefixes our emitter writes on a line
/// of its own in front of the mnemonic.
#[allow(clippy::too_many_arguments)]
fn encode(
    mn: &str,
    ops: &[Operand],
    locked: bool,
    repeated: bool,
    sec: Sec,
    out: &mut Vec<u8>,
    fixups: &mut Vec<Fixup>,
) -> Result<(), String> {
    // WHERE THE LOCK PREFIX GOES, measured and not assumed. The processor
    // accepts the prefixes in any order; the control assembler does not
    // write them in any order. `lock cmpxchgw` comes out `66 f0`, the
    // operand-size byte FIRST, and this wrote `f0 66` - a program that runs
    // and locks correctly, and two bytes that are not the control's. So the
    // instruction is encoded on its own and the prefix is put in after the
    // `66`, which also means every relocation offset inside it moves.
    let mut body = Vec::new();
    let before = fixups.len();
    encode_body(mn, ops, sec, &mut body, fixups)?;
    let mut at = usize::from(body.first() == Some(&0x66));
    let mut shift = 0usize;
    if locked {
        body.insert(at, 0xf0);
        at += 1;
        shift += 1;
    }
    if repeated {
        body.insert(at, 0xf3);
        shift += 1;
    }
    // AND THE SEGMENT PREFIX GOES IN FRONT OF EVERYTHING, including the `66`
    // the lock prefix goes behind. The control assembler writes `mov
    // %fs:0x28, %rax` as `64 48 8b 04 25 28 00 00 00`: the override first,
    // then REX. It comes from an OPERAND rather than from the mnemonic, so
    // the operands are what is asked.
    if let Some(p) = ops.iter().find_map(|o| match o {
        Operand::Mem(m) => m.seg,
        _ => None,
    }) {
        body.insert(0, p);
        shift += 1;
    }
    for f in fixups.iter_mut().skip(before) {
        f.at += shift;
    }
    out.extend(body);
    Ok(())
}

/// One instruction without its `lock` or `rep` prefix.
fn encode_body(
    mn: &str,
    ops: &[Operand],
    sec: Sec,
    out: &mut Vec<u8>,
    fixups: &mut Vec<Fixup>,
) -> Result<(), String> {
    use Operand as O;

    // The suffix, where there is one, fixes the width the registers would
    // otherwise decide. `movl`, `addq`, `xaddw`, `cmpxchgb`.
    let (bare, suffix) = split_suffix(mn);

    // The width of this instruction's operands.
    let width = |ops: &[Operand]| -> u8 {
        if let Some(s) = suffix {
            return s;
        }
        for o in ops {
            if let O::Reg(r) = o {
                if r.file == File::Gpr {
                    return r.width;
                }
            }
        }
        8
    };

    let reg_of = |o: &Operand| match o {
        O::Reg(r) => Some(*r),
        _ => None,
    };

    // ---- the forms with no operands
    if ops.is_empty() {
        match bare {
            "ret" => {
                out.push(0xc3);
                return Ok(());
            }
            "leave" => {
                out.push(0xc9);
                return Ok(());
            }
            "nop" => {
                out.push(0x90);
                return Ok(());
            }
            "cdq" => {
                out.push(0x99);
                return Ok(());
            }
            "cqo" | "cqto" => {
                out.extend([0x48, 0x99]);
                return Ok(());
            }
            // `cltq` is `movslq %eax, %rax` in one byte and a prefix, and
            // `cltd` is `cdq` under its other name. Both come out of
            // `crate::x64`.
            "cltq" => {
                out.extend([0x48, 0x98]);
                return Ok(());
            }
            "cltd" => {
                out.push(0x99);
                return Ok(());
            }
            "cwtl" => {
                out.extend([0x0f, 0xbf, 0xc0]);
                return Ok(());
            }
            "movsb" => {
                out.push(0xa4);
                return Ok(());
            }
            "movsq" => {
                out.extend([0x48, 0xa5]);
                return Ok(());
            }
            "stosb" => {
                out.push(0xaa);
                return Ok(());
            }
            "stosq" => {
                out.extend([0x48, 0xab]);
                return Ok(());
            }
            _ => return Err(format!("`{mn}` with no operands is not one this assembles")),
        }
    }

    // ---- push and pop, which take one 64-bit register
    if matches!(bare, "push" | "pop") {
        let r = reg_of(&ops[0])
            .ok_or_else(|| format!("`{mn}` here takes a register and was given something else"))?;
        if r.width != 8 || r.file != File::Gpr {
            return Err(format!("`{mn}` of a {}-byte register is not encoded here", r.width));
        }
        if let Some(p) = rex(false, 0, 0, r.num, false) {
            out.push(p);
        }
        out.push(if bare == "push" { 0x50 } else { 0x58 } + (r.num & 7));
        return Ok(());
    }

    // ---- a branch or a call to a name
    if let (1, O::Sym(name)) = (ops.len(), &ops[0]) {
        if bare == "jmp" {
            out.push(0xe9);
        } else if bare == "call" {
            out.push(0xe8);
        } else if let Some(cc) = bare.strip_prefix('j').and_then(condition) {
            out.extend([0x0f, 0x80 + cc]);
        } else {
            return Err(format!("`{mn} {name}` is not a branch this assembles"));
        }
        let (sym, kind) = sym_suffix(name, rel::PLT32)?;
        fixups.push(Fixup { section: sec, at: out.len(), sym, kind, addend: -4 });
        out.extend([0, 0, 0, 0]);
        return Ok(());
    }

    // ---- a call or a jump through a register
    if let (1, O::Indirect(r)) = (ops.len(), &ops[0]) {
        let slot = match bare {
            "call" => 2u8,
            "jmp" => 4,
            _ => return Err(format!("`{mn}` through a register is not a form here")),
        };
        if let Some(p) = rex(false, 0, 0, r.num, false) {
            out.push(p);
        }
        out.push(0xff);
        modrm_rr(out, slot, r.num);
        return Ok(());
    }

    // ---- setcc, which takes one 8-bit register
    if let Some(cc) = bare.strip_prefix("set").and_then(condition) {
        let r = reg_of(&ops[0]).ok_or_else(|| format!("`{mn}` takes a register"))?;
        if r.width != 1 {
            return Err(format!("`{mn}` of a {}-byte register: it sets a byte", r.width));
        }
        if let Some(p) = rex(false, 0, 0, r.num, needs_rex8(Some(r))) {
            out.push(p);
        }
        out.extend([0x0f, 0x90 + cc]);
        modrm_rr(out, 0, r.num);
        return Ok(());
    }

    // ---- the one-operand group behind opcode 0xf7
    if let Some(slot) = match bare {
        "not" => Some(2u8),
        "neg" => Some(3),
        "mul" => Some(4),
        "imul" if ops.len() == 1 => Some(5),
        "div" => Some(6),
        "idiv" => Some(7),
        _ => None,
    } {
        let w = width(ops);
        match &ops[0] {
            O::Reg(r) => {
                if w == 2 {
                    out.push(0x66);
                }
                if let Some(p) = rex(w == 8, 0, 0, r.num, w == 1 && needs_rex8(Some(*r))) {
                    out.push(p);
                }
                out.push(if w == 1 { 0xf6 } else { 0xf7 });
                modrm_rr(out, slot, r.num);
            }
            O::Mem(m) => {
                if w == 2 {
                    out.push(0x66);
                }
                let b = m.base.map(|r| r.num).unwrap_or(0);
                let x = m.index.map(|r| r.num).unwrap_or(0);
                if let Some(p) = rex(w == 8, 0, x, b, false) {
                    out.push(p);
                }
                out.push(if w == 1 { 0xf6 } else { 0xf7 });
                modrm_mem(out, slot, m, sec, fixups)?;
            }
            other => return Err(format!("`{mn}` of {other:?} is not a form this assembles")),
        }
        return Ok(());
    }

    // ---- the shifts, by %cl or by an immediate
    if let Some(slot) = match bare {
        "shl" | "sal" => Some(4u8),
        "shr" => Some(5),
        "sar" => Some(7),
        _ => None,
    } {
        // SHIFT BY ONE HAS ITS OWN OPCODE AND NO IMMEDIATE. `shr %rdx` is
        // written with one operand and encodes as `d1 /5`, not as `c1 /5`
        // with a one after it - which is a byte shorter and what the control
        // writes.
        if ops.len() == 1 {
            let d = reg_of(&ops[0])
                .ok_or_else(|| format!("`{mn}` of memory by one is not assembled here"))?;
            let w = suffix.unwrap_or(d.width);
            if let Some(p) = rex(w == 8, 0, 0, d.num, false) {
                out.push(p);
            }
            out.push(if w == 1 { 0xd0 } else { 0xd1 });
            modrm_rr(out, slot, d.num);
            return Ok(());
        }
        if ops.len() != 2 {
            return Err(format!("`{mn}` takes a count and a destination"));
        }
        let dst = reg_of(&ops[1]).ok_or_else(|| format!("`{mn}` into memory is not assembled here"))?;
        let w = if let Some(s) = suffix { s } else { dst.width };
        match &ops[0] {
            O::Reg(c) if c.num == 1 && c.width == 1 => {
                if let Some(p) = rex(w == 8, 0, 0, dst.num, false) {
                    out.push(p);
                }
                out.push(if w == 1 { 0xd2 } else { 0xd3 });
                modrm_rr(out, slot, dst.num);
            }
            O::Imm(v) => {
                if let Some(p) = rex(w == 8, 0, 0, dst.num, false) {
                    out.push(p);
                }
                out.push(if w == 1 { 0xc0 } else { 0xc1 });
                modrm_rr(out, slot, dst.num);
                out.push(*v as u8);
            }
            other => {
                return Err(format!(
                    "`{mn}` by {other:?}: a shift counts by `%cl` or by an immediate"
                ))
            }
        }
        return Ok(());
    }


    // ---- everything below takes two operands
    if ops.len() != 2 {
        return Err(format!("`{mn}` with {} operand(s) is not a form this assembles", ops.len()));
    }
    let (src, dst) = (&ops[0], &ops[1]);
    let w = width(ops);

    // The REX byte a (register, memory) pair needs, where the memory operand
    // supplies X and B and the register operand supplies R.
    let rex_rm = |out: &mut Vec<u8>, wide: bool, r: u8, m: &Mem, byte_reg: bool| {
        let b = m.base.map(|x| x.num).unwrap_or(0);
        let x = m.index.map(|x| x.num).unwrap_or(0);
        if let Some(p) = rex(wide, r, x, b, byte_reg) {
            out.push(p);
        }
    };

    // ---- lea, which is the only instruction here that must have memory
    if bare == "lea" {
        let (O::Mem(m), O::Reg(d)) = (src, dst) else {
            return Err(format!("`{mn}` takes an address and a register, in that order"));
        };
        rex_rm(out, d.width == 8, d.num, m, false);
        out.push(0x8d);
        modrm_mem(out, d.num, m, sec, fixups)?;
        return Ok(());
    }

    // ---- movabsq, the only form that carries eight bytes of immediate
    if bare == "movabs" || mn == "movabsq" {
        let (O::Imm(v), O::Reg(d)) = (src, dst) else {
            return Err("`movabsq` takes an immediate and a 64-bit register".into());
        };
        if let Some(p) = rex(true, 0, 0, d.num, false) {
            out.push(p);
        }
        out.push(0xb8 + (d.num & 7));
        out.extend((*v as u64).to_le_bytes());
        return Ok(());
    }

    // ---- `movsx` with no size letters, which only ever widens 32 to 64
    if bare == "movsx" || bare == "movsxd" {
        let d = reg_of(dst).ok_or_else(|| format!("`{mn}` widens into a register"))?;
        match src {
            O::Reg(s) => {
                if let Some(p) = rex(d.width == 8, d.num, 0, s.num, false) {
                    out.push(p);
                }
                out.push(0x63);
                modrm_rr(out, d.num, s.num);
            }
            O::Mem(m) => {
                rex_rm(out, d.width == 8, d.num, m, false);
                out.push(0x63);
                modrm_mem(out, d.num, m, sec, fixups)?;
            }
            other => return Err(format!("`{mn}` of {other:?} is not a form this assembles")),
        }
        return Ok(());
    }

    // ---- the four bit instructions
    if let Some((reg_op, slot)) = match bare {
        "bt" => Some((0xa3u8, 4u8)),
        "bts" => Some((0xab, 5)),
        "btr" => Some((0xb3, 6)),
        "btc" => Some((0xbb, 7)),
        _ => None,
    } {
        let d = reg_of(dst).ok_or_else(|| format!("`{mn}` tests a bit of a register here"))?;
        match src {
            O::Reg(s) => {
                if let Some(p) = rex(w == 8, s.num, 0, d.num, false) {
                    out.push(p);
                }
                out.extend([0x0f, reg_op]);
                modrm_rr(out, s.num, d.num);
            }
            O::Imm(v) => {
                if let Some(p) = rex(w == 8, 0, 0, d.num, false) {
                    out.push(p);
                }
                out.extend([0x0f, 0xba]);
                modrm_rr(out, slot, d.num);
                out.push(*v as u8);
            }
            other => return Err(format!("`{mn}` of {other:?} is not a form this assembles")),
        }
        return Ok(());
    }

    // ---- the widening moves, whose two widths are both in the name
    if let Some((op, from, signed)) = widening(bare) {
        let d = reg_of(dst).ok_or_else(|| format!("`{mn}` widens into a register"))?;
        let wide = d.width == 8;
        match src {
            O::Reg(s) => {
                if s.width != from {
                    return Err(format!(
                        "`{mn}` reads {from} byte(s) and was given a {}-byte register",
                        s.width
                    ));
                }
                if let Some(p) = rex(wide, d.num, 0, s.num, from == 1 && needs_rex8(Some(*s))) {
                    out.push(p);
                }
                if signed && from == 4 {
                    out.push(0x63);
                } else {
                    out.extend([0x0f, op]);
                }
                modrm_rr(out, d.num, s.num);
            }
            O::Mem(m) => {
                rex_rm(out, wide, d.num, m, false);
                if signed && from == 4 {
                    out.push(0x63);
                } else {
                    out.extend([0x0f, op]);
                }
                modrm_mem(out, d.num, m, sec, fixups)?;
            }
            other => return Err(format!("`{mn}` of {other:?} is not a form this assembles")),
        }
        return Ok(());
    }

    // ---- the SSE moves, where the direction decides which of two opcodes
    //
    // `mn` AND NOT `bare`, AND AN XMM OPERAND REQUIRED. `movq` is two
    // different instructions: `movq %xmm0, %rax` moves eight bytes out of a
    // vector register, and `movq $5, %rax` loads an immediate. Stripping the
    // `q` as a width suffix sent the first of those to the integer `mov`,
    // which encoded `48 89 c0` - `mov %rax, %rax`, three bytes where the
    // control writes five - and the value never left the vector register.
    // The program ran and returned whatever was already in %rax.
    let has_xmm = ops
        .iter()
        .any(|o| matches!(o, O::Reg(r) if r.file == File::Xmm));
    if let (Some((prefix, load, store)), true) = (sse_move(mn), has_xmm) {
        if let Some(p) = prefix {
            out.push(p);
        }
        match (src, dst) {
            (O::Reg(s), O::Reg(d)) if d.file == File::Xmm => {
                let wide = s.file == File::Gpr && s.width == 8;
                if let Some(p) = rex(wide, d.num, 0, s.num, false) {
                    out.push(p);
                }
                out.extend([0x0f, load]);
                modrm_rr(out, d.num, s.num);
            }
            (O::Reg(s), O::Reg(d)) if s.file == File::Xmm => {
                let wide = d.file == File::Gpr && d.width == 8;
                if let Some(p) = rex(wide, s.num, 0, d.num, false) {
                    out.push(p);
                }
                out.extend([0x0f, store]);
                modrm_rr(out, s.num, d.num);
            }
            (O::Mem(m), O::Reg(d)) => {
                rex_rm(out, false, d.num, m, false);
                out.extend([0x0f, load]);
                modrm_mem(out, d.num, m, sec, fixups)?;
            }
            (O::Reg(s), O::Mem(m)) => {
                rex_rm(out, false, s.num, m, false);
                out.extend([0x0f, store]);
                modrm_mem(out, s.num, m, sec, fixups)?;
            }
            _ => return Err(format!("`{mn}` between those two operands is not a form here")),
        }
        return Ok(());
    }

    // ---- the SSE arithmetic and comparisons, which always read into a register
    if let Some((prefix, op, _)) = sse(bare) {
        let d = reg_of(dst).ok_or_else(|| format!("`{mn}` computes into a register"))?;
        if let Some(p) = prefix {
            out.push(p);
        }
        match src {
            O::Reg(s) => {
                if let Some(p) = rex(false, d.num, 0, s.num, false) {
                    out.push(p);
                }
                out.extend([0x0f, op]);
                modrm_rr(out, d.num, s.num);
            }
            O::Mem(m) => {
                rex_rm(out, false, d.num, m, false);
                out.extend([0x0f, op]);
                modrm_mem(out, d.num, m, sec, fixups)?;
            }
            other => return Err(format!("`{mn}` of {other:?} is not a form this assembles")),
        }
        return Ok(());
    }

    // ---- the conversions between an integer register and an xmm one
    if let Some((prefix, op, to_xmm)) = convert(bare) {
        let wide = bare.ends_with('q')
            || matches!(src, O::Reg(r) if r.file == File::Gpr && r.width == 8)
            || matches!(dst, O::Reg(r) if r.file == File::Gpr && r.width == 8);
        out.push(prefix);
        let d = reg_of(dst).ok_or_else(|| format!("`{mn}` converts into a register"))?;
        let _ = to_xmm;
        match src {
            O::Reg(s) => {
                if let Some(p) = rex(wide, d.num, 0, s.num, false) {
                    out.push(p);
                }
                out.extend([0x0f, op]);
                modrm_rr(out, d.num, s.num);
            }
            O::Mem(m) => {
                rex_rm(out, wide, d.num, m, false);
                out.extend([0x0f, op]);
                modrm_mem(out, d.num, m, sec, fixups)?;
            }
            other => return Err(format!("`{mn}` of {other:?} is not a form this assembles")),
        }
        return Ok(());
    }

    // ---- mov, in every shape but the absolute one
    if bare == "mov" {
        match (src, dst) {
            (O::Reg(s), O::Reg(d)) => {
                if w == 2 {
                    out.push(0x66);
                }
                let byte = w == 1 && (needs_rex8(Some(*s)) || needs_rex8(Some(*d)));
                if let Some(p) = rex(w == 8, s.num, 0, d.num, byte) {
                    out.push(p);
                }
                out.push(if w == 1 { 0x88 } else { 0x89 });
                modrm_rr(out, s.num, d.num);
            }
            (O::Reg(s), O::Mem(m)) => {
                if w == 2 {
                    out.push(0x66);
                }
                rex_rm(out, w == 8, s.num, m, w == 1 && needs_rex8(Some(*s)));
                out.push(if w == 1 { 0x88 } else { 0x89 });
                modrm_mem(out, s.num, m, sec, fixups)?;
            }
            (O::Mem(m), O::Reg(d)) => {
                if w == 2 {
                    out.push(0x66);
                }
                rex_rm(out, w == 8, d.num, m, w == 1 && needs_rex8(Some(*d)));
                out.push(if w == 1 { 0x8a } else { 0x8b });
                modrm_mem(out, d.num, m, sec, fixups)?;
            }
            (O::Imm(v), O::Reg(d)) => {
                if w == 2 {
                    out.push(0x66);
                }
                if w == 8 {
                    // A 64-bit register loaded with a value that fits in 32
                    // bits goes through `c7`, which sign-extends, and not
                    // through `b8`, which would need eight bytes. `movabsq`
                    // is the instruction for the ones that do not fit.
                    if *v < i32::MIN as i64 || *v > i32::MAX as i64 {
                        // Too wide for `c7`, which sign-extends four bytes.
                        // A real assembler reaches for the ten-byte form
                        // without being told to, and so does this.
                        out.push(rex(true, 0, 0, d.num, false).unwrap());
                        out.push(0xb8 + (d.num & 7));
                        out.extend((*v as u64).to_le_bytes());
                    } else {
                        out.push(rex(true, 0, 0, d.num, false).unwrap());
                        out.push(0xc7);
                        modrm_rr(out, 0, d.num);
                        out.extend((*v as i32).to_le_bytes());
                    }
                } else {
                    if let Some(p) = rex(false, 0, 0, d.num, w == 1 && needs_rex8(Some(*d))) {
                        out.push(p);
                    }
                    out.push(if w == 1 { 0xb0 } else { 0xb8 } + (d.num & 7));
                    imm(out, *v, w);
                }
            }
            (O::Imm(v), O::Mem(m)) => {
                if w == 2 {
                    out.push(0x66);
                }
                rex_rm(out, w == 8, 0, m, false);
                out.push(if w == 1 { 0xc6 } else { 0xc7 });
                modrm_mem(out, 0, m, sec, fixups)?;
                imm(out, *v, if w == 8 { 4 } else { w });
            }
            _ => return Err(format!("`{mn}` between those two operands is not a form here")),
        }
        return Ok(());
    }

    // ---- the arithmetic and logical group, and `test` beside it
    if let Some((rm_r, r_rm, slot)) = alu(bare) {
        match (src, dst) {
            (O::Reg(s), O::Reg(d)) => {
                if w == 2 {
                    out.push(0x66);
                }
                let byte = w == 1 && (needs_rex8(Some(*s)) || needs_rex8(Some(*d)));
                if let Some(p) = rex(w == 8, s.num, 0, d.num, byte) {
                    out.push(p);
                }
                out.push(if w == 1 { rm_r - 1 } else { rm_r });
                modrm_rr(out, s.num, d.num);
            }
            (O::Reg(s), O::Mem(m)) => {
                if w == 2 {
                    out.push(0x66);
                }
                rex_rm(out, w == 8, s.num, m, w == 1 && needs_rex8(Some(*s)));
                out.push(if w == 1 { rm_r - 1 } else { rm_r });
                modrm_mem(out, s.num, m, sec, fixups)?;
            }
            (O::Mem(m), O::Reg(d)) => {
                if w == 2 {
                    out.push(0x66);
                }
                rex_rm(out, w == 8, d.num, m, w == 1 && needs_rex8(Some(*d)));
                out.push(if w == 1 { r_rm - 1 } else { r_rm });
                modrm_mem(out, d.num, m, sec, fixups)?;
            }
            (O::Imm(v), rest) => {
                let short = w != 1 && *v >= i8::MIN as i64 && *v <= i8::MAX as i64;
                let op = if w == 1 {
                    0x80
                } else if short {
                    0x83
                } else {
                    0x81
                };
                if w == 2 {
                    out.push(0x66);
                }
                match rest {
                    O::Reg(d) => {
                        if let Some(p) = rex(w == 8, 0, 0, d.num, w == 1 && needs_rex8(Some(*d))) {
                            out.push(p);
                        }
                        out.push(op);
                        modrm_rr(out, slot, d.num);
                    }
                    O::Mem(m) => {
                        rex_rm(out, w == 8, 0, m, false);
                        out.push(op);
                        modrm_mem(out, slot, m, sec, fixups)?;
                    }
                    other => return Err(format!("`{mn}` into {other:?} is not a form here")),
                }
                imm(out, *v, if short { 1 } else if w == 8 { 4 } else { w });
            }
            _ => return Err(format!("`{mn}` between those two operands is not a form here")),
        }
        return Ok(());
    }

    // ---- test, which is the ALU group's shape with its own opcodes
    if bare == "test" {
        match (src, dst) {
            (O::Reg(s), O::Reg(d)) => {
                if w == 2 {
                    out.push(0x66);
                }
                let byte = w == 1 && (needs_rex8(Some(*s)) || needs_rex8(Some(*d)));
                if let Some(p) = rex(w == 8, s.num, 0, d.num, byte) {
                    out.push(p);
                }
                out.push(if w == 1 { 0x84 } else { 0x85 });
                modrm_rr(out, s.num, d.num);
            }
            (O::Reg(s), O::Mem(m)) => {
                rex_rm(out, w == 8, s.num, m, w == 1 && needs_rex8(Some(*s)));
                out.push(if w == 1 { 0x84 } else { 0x85 });
                modrm_mem(out, s.num, m, sec, fixups)?;
            }
            (O::Imm(v), O::Reg(d)) => {
                if w == 2 {
                    out.push(0x66);
                }
                if let Some(p) = rex(w == 8, 0, 0, d.num, w == 1 && needs_rex8(Some(*d))) {
                    out.push(p);
                }
                out.push(if w == 1 { 0xf6 } else { 0xf7 });
                modrm_rr(out, 0, d.num);
                imm(out, *v, if w == 8 { 4 } else { w });
            }
            (O::Imm(v), O::Mem(m)) => {
                rex_rm(out, w == 8, 0, m, false);
                out.push(if w == 1 { 0xf6 } else { 0xf7 });
                modrm_mem(out, 0, m, sec, fixups)?;
                imm(out, *v, if w == 8 { 4 } else { w });
            }
            _ => return Err(format!("`{mn}` between those two operands is not a form here")),
        }
        return Ok(());
    }

    // ---- the two-operand multiply, whose operands run the other way round
    if bare == "imul" {
        let d = reg_of(dst).ok_or_else(|| format!("`{mn}` multiplies into a register"))?;
        match src {
            O::Reg(s) => {
                if let Some(p) = rex(w == 8, d.num, 0, s.num, false) {
                    out.push(p);
                }
                out.extend([0x0f, 0xaf]);
                modrm_rr(out, d.num, s.num);
            }
            O::Mem(m) => {
                rex_rm(out, w == 8, d.num, m, false);
                out.extend([0x0f, 0xaf]);
                modrm_mem(out, d.num, m, sec, fixups)?;
            }
            // BY AN IMMEDIATE, WHICH IS THE THREE-OPERAND FORM WITH TWO OF
            // THEM THE SAME. x86 has no `reg *= imm` instruction; what it has
            // is `imul dst, src, imm`, and `imul $4, %eax` is that one with
            // `dst` and `src` both `%eax` - which is why this writes the
            // register's number TWICE, once in the ModRM's reg field and
            // once in its rm field.
            //
            // IT ARRIVED WITH G-16. `crate::cc::peephole` folds a constant
            // into the operation that reads it, so a multiplication by a
            // literal now reaches this assembler, and before this arm existed
            // 97 of the 423 cases in `src/cc/check.sh` failed to assemble at
            // `-O2` - every one of them this form and nothing else. Two
            // opcodes, as everywhere else in this file: `0x6b` takes a signed
            // byte and `0x69` a signed double word, and the short one is used
            // wherever the constant fits because that is what the control
            // assembler emits and G-40 compares our bytes with its.
            O::Imm(v) => {
                let short = *v >= i8::MIN as i64 && *v <= i8::MAX as i64;
                if w == 2 {
                    out.push(0x66);
                }
                if let Some(p) = rex(w == 8, d.num, 0, d.num, false) {
                    out.push(p);
                }
                out.push(if short { 0x6b } else { 0x69 });
                modrm_rr(out, d.num, d.num);
                imm(out, *v, if short { 1 } else if w == 8 { 4 } else { w });
            }
            other => return Err(format!("`{mn}` by {other:?} is not a form this assembles")),
        }
        return Ok(());
    }

    // ---- the three read-modify-write forms our emitter writes under `lock`
    if let Some((op, two)) = match bare {
        "xchg" => Some((0x87u8, false)),
        "cmpxchg" => Some((0xb1, true)),
        "xadd" => Some((0xc1, true)),
        _ => None,
    } {
        let s = reg_of(src).ok_or_else(|| format!("`{mn}` exchanges a register"))?;
        if w == 2 {
            out.push(0x66);
        }
        let op = if w == 1 { op - 1 } else { op };
        match dst {
            O::Mem(m) => {
                rex_rm(out, w == 8, s.num, m, w == 1 && needs_rex8(Some(s)));
                if two {
                    out.push(0x0f);
                }
                out.push(op);
                modrm_mem(out, s.num, m, sec, fixups)?;
            }
            O::Reg(d) => {
                if let Some(p) = rex(w == 8, s.num, 0, d.num, w == 1 && needs_rex8(Some(s))) {
                    out.push(p);
                }
                if two {
                    out.push(0x0f);
                }
                out.push(op);
                modrm_rr(out, s.num, d.num);
            }
            other => return Err(format!("`{mn}` with {other:?} is not a form this assembles")),
        }
        return Ok(());
    }

    Err(format!("`{mn}` with {} operand(s) is not a form this assembles", ops.len()))
}

/// Split a mnemonic into its name and the width its suffix declares.
///
/// ONLY WHERE THE SUFFIX IS REALLY ONE. `mulsd` ends in `d` and is not a
/// `mulс` of eight bytes; `movsbl` ends in `l` and its widths are both in the
/// middle of the name. So the names that carry a size suffix are listed, and
/// every other mnemonic keeps all of its letters.
fn split_suffix(mn: &str) -> (&str, Option<u8>) {
    //
    // THE LIST GREW ONCE ALREADY, and what grew it was the OTHER code
    // generator in this tree: `crate::x64`, which `crate::emitter` uses for
    // every language that is not C, writes `leaq`, `pushq`, `salq` and
    // `idivq` where `crate::cc::x86` writes them bare. A name whose suffix
    // is not stripped is simply not the name this matches on, so those four
    // were refused outright - which is the right failure, and it is why both
    // generators are measured rather than one.
    const TAKES: [&str; 24] = [
        "mov", "add", "sub", "and", "or", "xor", "cmp", "test", "xchg", "xadd", "cmpxchg",
        "imul", "shl", "shr", "sal", "sar", "lea", "push", "pop", "idiv", "div", "neg",
        "not", "mul",
    ];
    for name in TAKES {
        if let Some(rest) = mn.strip_prefix(name) {
            let w = match rest {
                "b" => 1u8,
                "w" => 2,
                "l" => 4,
                "q" => 8,
                _ => continue,
            };
            return (name, Some(w));
        }
    }
    (mn, None)
}

/// Write an immediate of `width` bytes, little end first.
fn imm(out: &mut Vec<u8>, v: i64, width: u8) {
    match width {
        1 => out.push(v as u8),
        2 => out.extend((v as i16).to_le_bytes()),
        4 => out.extend((v as i32).to_le_bytes()),
        _ => out.extend(v.to_le_bytes()),
    }
}

/// The widening moves: `movzbl`, `movsbq`, `movslq` and the rest.
///
/// Returns the opcode after `0x0f`, how many bytes the source is, and whether
/// the widening carries the sign. `movslq` is the one that does not go
/// through `0x0f` at all.
fn widening(mn: &str) -> Option<(u8, u8, bool)> {
    let rest = mn.strip_prefix("mov")?;
    let (signed, rest) = match rest.strip_prefix('z') {
        Some(r) => (false, r),
        None => (true, rest.strip_prefix('s')?),
    };
    let from = match rest.chars().next()? {
        'b' => 1u8,
        'w' => 2,
        'l' => 4,
        _ => return None,
    };
    // The second letter is the destination's width, which the caller reads
    // off the register it was handed. It only has to be one of the two.
    if !matches!(rest.chars().nth(1), Some('l') | Some('q')) || rest.len() != 2 {
        return None;
    }
    let op = match (signed, from) {
        (false, 1) => 0xb6,
        (false, 2) => 0xb7,
        (true, 1) => 0xbe,
        (true, 2) => 0xbf,
        (true, 4) => 0x63,
        _ => return None,
    };
    Some((op, from, signed))
}

/// The SSE moves, each of which has a load opcode and a store opcode.
///
/// THE DIRECTION IS NOT A DETAIL. `movsd %xmm0, (%rax)` and
/// `movsd (%rax), %xmm0` differ by one in the opcode, and getting it wrong
/// gives a program that runs and moves the data the other way.
fn sse_move(mn: &str) -> Option<(Option<u8>, u8, u8)> {
    Some(match mn {
        "movsd" => (Some(0xf2), 0x10, 0x11),
        "movss" => (Some(0xf3), 0x10, 0x11),
        "movaps" => (None, 0x28, 0x29),
        "movapd" => (Some(0x66), 0x28, 0x29),
        "movups" => (None, 0x10, 0x11),
        "movupd" => (Some(0x66), 0x10, 0x11),
        // THE PACKED MOVE, WHICH IS WHY A VECTORISER CAN EXIST - G-29.
        // `movdqu` and not `movdqa`: an aligned move faults on an address
        // that is not a multiple of sixteen, and nothing in C tells this
        // compiler that `int *a` is aligned. The unaligned form costs
        // nothing on any processor made since Nehalem and is correct on
        // every address, so the aligned one is not written here at all.
        "movdqu" => (Some(0xf3), 0x6f, 0x7f),
        "movdqa" => (Some(0x66), 0x6f, 0x7f),
        "movd" => (Some(0x66), 0x6e, 0x7e),
        "movq" => (Some(0x66), 0x6e, 0x7e),
        _ => return None,
    })
}

/// The conversions between the integer registers and the xmm ones.
fn convert(mn: &str) -> Option<(u8, u8, bool)> {
    // (the prefix, the opcode after 0x0f, whether it lands in an xmm)
    Some(match mn {
        "cvtsi2sd" | "cvtsi2sdl" | "cvtsi2sdq" => (0xf2, 0x2a, true),
        "cvtsi2ss" | "cvtsi2ssl" | "cvtsi2ssq" => (0xf3, 0x2a, true),
        "cvttsd2si" | "cvttsd2sil" | "cvttsd2siq" => (0xf2, 0x2c, false),
        "cvttss2si" | "cvttss2sil" | "cvttss2siq" => (0xf3, 0x2c, false),
        "cvtsd2si" | "cvtsd2sil" | "cvtsd2siq" => (0xf2, 0x2d, false),
        "cvtss2si" | "cvtss2sil" | "cvtss2siq" => (0xf3, 0x2d, false),
        _ => return None,
    })
}

/// Assemble a whole file.
///
/// Two passes, and both of them are needed. The first finds out where every
/// label lands; the second writes the branch displacements that the first
/// could not know. Nothing changes size between them, because every jump
/// here is the four-byte form — which is why one re-pass is enough and a
/// third would change nothing.
pub fn assemble(text: &str) -> Result<Assembled, String> {
    // WHICH END TO START FROM IS THE WHOLE OF IT, and the first version of
    // this started at the wrong one. Beginning with every branch long and
    // shortening what fits reaches a fixed point that is NOT the shortest
    // one: a jump 126 bytes away measured against a layout three bytes too
    // big looks like 129, stays long, and so the layout stays three bytes
    // too big - a stable answer that no control assembler agrees with.
    //
    // So this begins with every local branch SHORT and grows only the ones
    // that provably do not reach. Growth is one-way, which is why the loop
    // ends, and every intermediate layout is smaller than the truth, which
    // is why nothing that fits is ever missed.
    let mut known: HashMap<String, (Sec, u64)> = HashMap::new();
    let mut long: HashSet<usize> = HashSet::new();
    for round in 0..64 {
        let (out, need) = pass(text, &known, &long, round == 0)?;
        let mut next: HashMap<String, (Sec, u64)> = HashMap::new();
        for s in &out.symbols {
            // ONLY A LABEL NOBODY OUTSIDE CAN SEE. A branch or a call to a
            // GLOBAL name keeps its relocation even when the definition is
            // right there in the same section, because the linker may put
            // another definition in its place - and the control assembler
            // leaves those four bytes zero for exactly that reason. Writing
            // the displacement in would be an object that cannot be
            // interposed, which is a different object.
            if s.global {
                continue;
            }
            if let Some(sec) = s.section {
                next.insert(s.name.clone(), (sec, s.offset));
            }
        }
        if next == known && need.is_subset(&long) {
            return Ok(out);
        }
        long.extend(need);
        known = next;
    }
    Err("the branch lengths did not settle in 64 rounds, which should not happen because a branch only ever grows".into())
}

/// One pass over the file.
fn pass(
    text: &str,
    known: &HashMap<String, (Sec, u64)>,
    long: &HashSet<usize>,
    first: bool,
) -> Result<(Assembled, HashSet<usize>), String> {
    let mut a = Assembled::default();
    // Which relaxable branch we are at, counted in file order so the number
    // means the same thing on every pass, and which of them were measured
    // this time round as out of reach.
    let mut branch = 0usize;
    let mut need: HashSet<usize> = HashSet::new();
    let mut sec = Sec::Text;
    // A prefix our emitter put on a line of its own, waiting for the
    // instruction it binds to. `rep` and `movsb` are one instruction split
    // across two lines, not two instructions.
    let mut pending = String::new();
    let mut globals: Vec<String> = Vec::new();
    let mut functions: Vec<String> = Vec::new();
    let mut objects: Vec<String> = Vec::new();
    // `.size` can read the location counter - gcc writes `.size f, .-f` - so
    // the value is resolved AS THE DIRECTIVE IS SEEN and carried as a number.
    let mut sizes: Vec<(String, u64)> = Vec::new();

    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = |e: String| format!("line {}: {e}", n + 1);

        // A label. `.L0:` and `main:` differ only in who may see them.
        if let Some(name) = line.strip_suffix(':') {
            if name.contains(char::is_whitespace) {
                return Err(at(format!("`{name}:` is not a label")));
            }
            a.symbols.push(Sym {
                name: name.to_string(),
                section: Some(sec),
                offset: a.len(sec),
                global: false,
                function: false,
                object: false,
                size: 0,
            });
            continue;
        }

        if line.starts_with('.') && !line.starts_with(".L") {
            match directive(
                line,
                &mut a,
                &mut sec,
                &mut globals,
                &mut functions,
                &mut objects,
                &mut sizes,
                known,
            ) {
                Ok(()) => continue,
                Err(e) => return Err(at(e)),
            }
        }

        // An instruction, or two of them on one line.
        if matches!(line, "lock" | "rep" | "repe" | "repz" | "repne" | "repnz") {
            pending = format!("{line} ");
            continue;
        }
        for piece in line.split(';') {
            let piece = piece.trim();
            if piece.is_empty() {
                continue;
            }
            // `rep; nop` puts the prefix and its instruction on one line with
            // a semicolon between them, which is the same instruction again.
            if matches!(piece, "lock" | "rep" | "repe" | "repz" | "repne" | "repnz") {
                pending = format!("{piece} ");
                continue;
            }
            let whole = format!("{pending}{piece}");
            pending.clear();
            instruction(&whole, &mut a, sec, known, long, first, &mut branch, &mut need)
                .map_err(|e| at(e))?;
        }
    }

    for s in a.symbols.iter_mut() {
        if globals.iter().any(|g| *g == s.name) {
            s.global = true;
        }
        if functions.iter().any(|f| *f == s.name) {
            s.function = true;
        }
        if objects.iter().any(|o| *o == s.name) {
            s.object = true;
        }
        if let Some((_, n)) = sizes.iter().find(|(name, _)| *name == s.name) {
            s.size = *n;
        }
    }
    // A name a relocation uses and no label defines is somebody else's, and
    // it goes into the table undefined rather than being guessed at.
    let defined: Vec<String> = a.symbols.iter().map(|s| s.name.clone()).collect();
    let mut wanted: Vec<String> = Vec::new();
    for f in &a.fixups {
        if !defined.contains(&f.sym) && !wanted.contains(&f.sym) {
            wanted.push(f.sym.clone());
        }
    }
    for name in wanted {
        a.symbols.push(Sym {
            name,
            section: None,
            offset: 0,
            global: true,
            function: false,
            object: false,
            size: 0,
        });
    }
    // A name for `.text` itself, so the line program's relocation has
    // something to point at that is not a label the source wrote.
    if !a.locs.is_empty() {
        a.symbols.push(Sym {
            name: ".Lasm.text.start".to_string(),
            section: Some(Sec::Text),
            offset: 0,
            global: false,
            function: false,
            object: false,
            size: 0,
        });
    }
    line_program(&mut a);
    eh_frame(&mut a);
    Ok((a, need))
}


/// BUILD `.eh_frame` FROM THE FRAME RECORDS - one CIE per shape, then one FDE
/// per function.
///
/// THE CONTROL'S BYTES ARE WHERE EVERY CONSTANT HERE COMES FROM. `clang`
/// assembling this compiler's own assembly writes a 24-byte CIE and a 44-byte
/// FDE for a function with three saved registers, and each field below was read
/// out of that rather than reasoned out alone - because a frame description
/// that parses and says the wrong thing is not a diagnostic, it is an unwinder
/// walking into a `double` and calling it a return address. Which is exactly
/// what gdb did when this section was not written at all.
///
/// THE TWO SHAPES. A function that cannot catch gets an augmentation of `zR`:
/// `z` says the augmentation carries its own length, `R` says what encoding
/// the FDE's address uses. A function that CAN gets `zPLR`, where `P` names
/// the personality routine the unwinder asks and `L` says how each FDE points
/// at its own exception table. Both CIEs are emitted only if something needs
/// them.
///
/// WHAT IS NOT HERE: `DW_CFA_remember_state` and its friends, because no
/// generator in this tree emits one, and `.debug_frame`, which is the same
/// information for a debugger that cannot read `.eh_frame` - every one on this
/// host can.
fn eh_frame(a: &mut Assembled) {
    if a.frames.is_empty() {
        return;
    }
    let plain = a.frames.iter().any(|f| f.personality.is_none());
    let lsda = a.frames.iter().any(|f| f.personality.is_some());
    let mut out: Vec<u8> = Vec::new();
    let mut fixups: Vec<Fixup> = Vec::new();
    let mut plain_at = 0usize;
    let mut lsda_at = 0usize;
    if plain {
        plain_at = out.len();
        cie(&mut out, None, &mut fixups);
    }
    if lsda {
        lsda_at = out.len();
        let who = a
            .frames
            .iter()
            .find_map(|f| f.personality.clone())
            .unwrap_or_default();
        cie(&mut out, Some(&who), &mut fixups);
    }
    let frames = a.frames.clone();
    let mut last_record = None;
    for f in &frames {
        let cie_at = if f.personality.is_some() { lsda_at } else { plain_at };
        let record = out.len();
        out.extend([0u8; 4]);
        // THE POINTER BACK TO THE CIE IS MEASURED FROM ITS OWN FIELD, not from
        // the start of the record and not from the start of the section. In
        // `.debug_frame` the same field is an offset from the section's start;
        // `.eh_frame` made it a distance backwards, and the two formats differ
        // in nothing else at this point.
        let delta = (out.len() - cie_at) as u32;
        out.extend(delta.to_le_bytes());
        // The function's address, pc-relative and four bytes signed - which is
        // what the `R` augmentation's 0x1b says. The bytes are zero and the
        // relocation says where.
        fixups.push(Fixup {
            section: Sec::EhFrame,
            at: out.len(),
            sym: f.sym.clone(),
            kind: rel::PC32,
            addend: 0,
        });
        out.extend([0u8; 4]);
        out.extend(((f.end - f.start) as u32).to_le_bytes());
        match &f.lsda {
            None => out.push(0),
            Some(name) => {
                out.push(4);
                fixups.push(Fixup {
                    section: Sec::EhFrame,
                    at: out.len(),
                    sym: name.clone(),
                    kind: rel::PC32,
                    addend: 0,
                });
                out.extend([0u8; 4]);
            }
        }
        let mut here = f.start;
        for (at, op) in &f.ops {
            advance(&mut out, *at - here);
            here = *at;
            match op {
                Cfa::DefCfaOffset(n) => {
                    out.push(0x0e);
                    uleb_to(&mut out, *n);
                }
                Cfa::DefCfaRegister(r) => {
                    out.push(0x0d);
                    uleb_to(&mut out, *r as u64);
                }
                Cfa::Offset(r, n) => {
                    // `DW_CFA_offset` is the high two bits 01 and the register
                    // in the low six, which is why this is one byte for every
                    // register x86-64 has.
                    out.push(0x80 | (*r & 0x3f));
                    uleb_to(&mut out, *n);
                }
            }
        }
        pad(&mut out, record);
        let len = (out.len() - record - 4) as u32;
        out[record..record + 4].copy_from_slice(&len.to_le_bytes());
        last_record = Some(record);
    }
    // AND THE LAST RECORD ABSORBS THE SECTION'S ALIGNMENT INTO ITS OWN
    // LENGTH, which is the one rule here that no amount of reading the
    // format would have given.
    //
    // Every record is padded to four, and the section is aligned to eight -
    // and the eight-byte padding at the end is COUNTED IN the final
    // record's length rather than left outside it. Two samples of the
    // control looked like they contradicted each other until that was
    // clear: a function with three saved registers gives a 44-byte FDE,
    // which is four-aligned and not eight; a bare `push %rbp` prologue
    // gives a 28-byte one that the control writes as 32, because its
    // record is the last and the section had to reach 56. One rule looked
    // like two, and only comparing two different programs separated them.
    if out.len() % 8 != 0 {
        while out.len() % 8 != 0 {
            out.push(0);
        }
        if let Some(record) = last_record {
            let len = (out.len() - record - 4) as u32;
            out[record..record + 4].copy_from_slice(&len.to_le_bytes());
        }
    }
    for f in fixups {
        a.fixups.push(f);
    }
    a.eh_frame = out;
}

/// One CIE: the part of a frame description that every function in the object
/// shares. `who` is the personality routine, when there is one.
fn cie(out: &mut Vec<u8>, who: Option<&str>, fixups: &mut Vec<Fixup>) {
    let record = out.len();
    out.extend([0u8; 4]);
    out.extend(0u32.to_le_bytes()); // a CIE says zero where an FDE points back
    out.push(1); // version 1, which is what `.eh_frame` uses
    out.extend(if who.is_some() { b"zPLR\0".as_slice() } else { b"zR\0".as_slice() });
    uleb_to(out, 1); // code alignment: instructions are byte-addressed here
    sleb_to(out, -8); // data alignment: saves are counted in words downwards
    out.push(16); // the return address is column 16, which is %rip
    match who {
        None => {
            uleb_to(out, 1);
            out.push(0x1b); // DW_EH_PE_pcrel | DW_EH_PE_sdata4
        }
        Some(name) => {
            uleb_to(out, 7);
            // 0x9b is that same encoding plus DW_EH_PE_indirect: the four
            // bytes point at a CELL holding the personality's address rather
            // than at the routine, because the routine is in another object
            // and its address is not known until the program is loaded. That
            // cell is the `DW.ref.` symbol `cc::x86` emits for exactly this.
            out.push(0x9b);
            fixups.push(Fixup {
                section: Sec::EhFrame,
                at: out.len(),
                sym: name.to_string(),
                kind: rel::PC32,
                addend: 0,
            });
            out.extend([0u8; 4]);
            out.push(0x1b); // how each FDE points at its exception table
            out.push(0x1b); // and how it points at its code
        }
    }
    out.extend([0x0c, 7, 8]); // DW_CFA_def_cfa %rsp, 8
    out.extend([0x90, 1]); // DW_CFA_offset %rip, one word below the CFA
    pad(out, record);
    let len = (out.len() - record - 4) as u32;
    out[record..record + 4].copy_from_slice(&len.to_le_bytes());
}

/// `DW_CFA_advance_loc`, in the shortest of its four forms. The small one
/// carries the count in the low six bits of its own byte, which is why most
/// of a frame program is one byte per instruction described.
fn advance(out: &mut Vec<u8>, by: u64) {
    if by == 0 {
        return;
    }
    if by < 64 {
        out.push(0x40 | by as u8);
    } else if by <= 0xff {
        out.push(0x02);
        out.push(by as u8);
    } else if by <= 0xffff {
        out.push(0x03);
        out.extend((by as u16).to_le_bytes());
    } else {
        out.push(0x04);
        out.extend((by as u32).to_le_bytes());
    }
}

/// Every record is a multiple of FOUR bytes long, counted from its own
/// length field, and `DW_CFA_nop` is zero - so the padding is zeros that the
/// frame program reads and does nothing with.
///
/// FOUR AND NOT EIGHT, which is the one constant here the control had to
/// settle. `.debug_frame` aligns its records to the address size, and eight
/// is a natural guess for a 64-bit object; `.eh_frame` aligns to four, and
/// the control's FDE for this compiler's own prologue is 44 bytes long -
/// which is a multiple of four and not of eight. Padding to eight gave a
/// section that still parsed and still unwound, differing from the control's
/// by four bytes per function, so only the byte comparison found it.
fn pad(out: &mut Vec<u8>, record: usize) {
    while (out.len() - record) % 4 != 0 {
        out.push(0);
    }
}

/// One directive.
fn directive(
    line: &str,
    a: &mut Assembled,
    sec: &mut Sec,
    globals: &mut Vec<String>,
    functions: &mut Vec<String>,
    objects: &mut Vec<String>,
    sizes: &mut Vec<(String, u64)>,
    known: &HashMap<String, (Sec, u64)>,
) -> Result<(), String> {
    let mut it = line.splitn(2, char::is_whitespace);
    let name = it.next().unwrap_or("");
    let rest = it.next().unwrap_or("").trim();

    match name {
        ".text" => *sec = Sec::Text,
        ".data" => *sec = Sec::Data,
        ".bss" => *sec = Sec::Bss,
        ".section" => {
            let which = rest.split(',').next().unwrap_or("").trim();
            *sec = match which {
                ".text" => Sec::Text,
                ".data" => Sec::Data,
                ".bss" => Sec::Bss,
                ".rodata" | ".rodata.cst8" | ".rodata.cst16" => Sec::Rodata,
                ".gcc_except_table" => Sec::GccExceptTable,
                ".debug_info" => Sec::DebugInfo,
                ".debug_abbrev" => Sec::DebugAbbrev,
                ".debug_line" => Sec::DebugLine,
                ".debug_str" => Sec::DebugStr,
                // THE STACK NOTE CARRIES NO BYTES AND IS NOT NOTHING. It is
                // remembered rather than dropped: see `Assembled::note_stack`
                // for what GNU ld does to a program whose objects left it
                // out. Nothing follows it in the file, so the current
                // section is left where it was.
                ".note.GNU-stack" => {
                    a.note_stack = true;
                    return Ok(());
                }
                // Any other note is read and dropped, because refusing it
                // would stop a file that is otherwise entirely ours.
                s if s.starts_with(".note") => return Ok(()),
                other => return Err(format!("`{other}` is not a section this writes")),
            };
        }
        ".globl" | ".global" => globals.push(rest.to_string()),
        ".type" => {
            let (who, what) = rest.split_once(',').unwrap_or((rest, ""));
            match what.trim() {
                "@function" => functions.push(who.trim().to_string()),
                "@object" => objects.push(who.trim().to_string()),
                // `@gnu_indirect_function` and the rest are not written by
                // either generator in this tree, and a type this does not
                // understand is better left NOTYPE than guessed at.
                _ => {}
            }
        }
        // HOW BIG THE SYMBOL IS, in the two spellings that reach here:
        // a count of bytes, which is what `cc::x86::global` writes, and
        // `.-NAME`, the location counter minus the symbol, which is what
        // every assembler writes at the end of a function and the only way
        // to say "as long as the code turned out to be".
        ".size" => {
            let (who, what) = rest.split_once(',').unwrap_or((rest, ""));
            let who = who.trim().to_string();
            let what = what.trim();
            let n = if let Some(from) = what.strip_prefix('.') {
                let from = from.trim_start();
                let Some(other) = from.strip_prefix('-') else {
                    return Err(format!("`.size {who}, {what}` is not a count or `.-{who}`"));
                };
                let other = other.trim();
                // THE LABEL HAS TO BE IN THE SECTION THE COUNTER IS IN, or
                // the subtraction is two unrelated numbers. Both are in
                // `.text` for a function, which is the only place either
                // generator writes this form - and a refusal is cheaper than
                // a size that is wrong by the length of another section.
                let found = a
                    .symbols
                    .iter()
                    .find(|s| s.name == other)
                    .ok_or_else(|| format!("`.size {who}, {what}` names no label defined yet"))?;
                if found.section != Some(*sec) {
                    return Err(format!(
                        "`.size {who}, {what}` subtracts `{other}` from the location counter and the two are in different sections"
                    ));
                }
                a.len(*sec).saturating_sub(found.offset)
            } else {
                what.parse::<u64>()
                    .map_err(|_| format!("`.size {who}, {what}` is not a count of bytes"))?
            };
            sizes.push((who, n));
        }
        // Read and dropped: these describe the file to a debugger or a
        // linker and change none of its bytes.
        ".ident" | ".local" | ".weak" | ".hidden" | ".addrsig"
        | ".addrsig_sym" | ".def" | ".scl" | ".endef" => {}
        // ---- the call frame information, which becomes `.eh_frame`
        //
        // THESE WERE ALL DROPPED, and the whole point of `.cfi_` is lost
        // when they are: `cc::x86::function` writes them in EVERY function
        // on purpose, with a comment saying a function in the middle of the
        // stack that knows nothing about exceptions still has to describe
        // its own prologue - and then this threw the description away. gdb
        // fell back to assuming the CFA is `%rbp + 16`, which was true of
        // every prologue this compiler wrote until G-17 started saving
        // registers before `push %rbp`. Then it printed a `double` as the
        // return address and a struct as two numbers out of the wrong
        // slots, which is how a dropped directive turned up.
        ".cfi_startproc" => {
            // The symbol defined here is the function, and its address is
            // what the frame record points at.
            let at = a.len(Sec::Text);
            let sym = a
                .symbols
                .iter()
                .rev()
                .find(|y| y.section == Some(Sec::Text) && y.offset == at)
                .map(|y| y.name.clone())
                .unwrap_or_default();
            a.frames.push(Frame { start: at, end: at, sym, ..Frame::default() });
        }
        ".cfi_endproc" => {
            let at = a.len(Sec::Text);
            if let Some(f) = a.frames.last_mut() {
                f.end = at;
            }
        }
        ".cfi_def_cfa_offset" => {
            let n: u64 = rest.trim().parse().map_err(|_| {
                format!("`.cfi_def_cfa_offset {rest}` does not name a byte count")
            })?;
            let at = a.len(Sec::Text);
            if let Some(f) = a.frames.last_mut() {
                f.ops.push((at, Cfa::DefCfaOffset(n)));
            }
        }
        ".cfi_def_cfa_register" => {
            let r = register(rest.trim().trim_start_matches('%'))
                .ok_or_else(|| format!("`{rest}` is not a register this knows"))?;
            let at = a.len(Sec::Text);
            if let Some(f) = a.frames.last_mut() {
                f.ops.push((at, Cfa::DefCfaRegister(dwarf_reg(r.num))));
            }
        }
        ".cfi_offset" => {
            let (who, how) = rest
                .split_once(',')
                .ok_or_else(|| format!("`.cfi_offset {rest}` wants a register and an offset"))?;
            let r = register(who.trim().trim_start_matches('%'))
                .ok_or_else(|| format!("`{who}` is not a register this knows"))?;
            let n: i64 = how.trim().parse().map_err(|_| {
                format!("`.cfi_offset {rest}` does not name a byte offset")
            })?;
            // THE DIRECTIVE WRITES BYTES AND THE ENCODING WANTS FACTORS of
            // the data alignment, which is -8. A positive offset here would
            // be a save ABOVE the CFA, which nothing in this tree emits.
            if n > 0 || n % 8 != 0 {
                return Err(format!(
                    "`.cfi_offset {rest}` is not a negative multiple of eight, and the \nframe encoding counts in words below the CFA"
                ));
            }
            let at = a.len(Sec::Text);
            if let Some(f) = a.frames.last_mut() {
                f.ops.push((at, Cfa::Offset(dwarf_reg(r.num), (-n / 8) as u64)));
            }
        }
        ".cfi_personality" => {
            let name = rest.rsplit(',').next().unwrap_or("").trim().to_string();
            if let Some(f) = a.frames.last_mut() {
                f.personality = Some(name);
            }
        }
        ".cfi_lsda" => {
            let name = rest.rsplit(',').next().unwrap_or("").trim().to_string();
            if let Some(f) = a.frames.last_mut() {
                f.lsda = Some(name);
            }
        }
        // Any other `.cfi_` is dropped. The set above is the whole set the
        // tree emits, measured, so this arm is for an assembly file from
        // somewhere else rather than for our own output.
        d if d.starts_with(".cfi_") => {}
        ".align" | ".p2align" | ".balign" => {
            let n: u64 = rest
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .parse()
                .map_err(|_| format!("`{rest}` is not an alignment"))?;
            let to = if name == ".p2align" { 1u64 << n } else { n };
            if to == 0 {
                return Ok(());
            }
            let pad = (to - (a.len(*sec) % to)) % to;
            // Padding in code is a no-operation; padding in data is zero.
            let fill = if *sec == Sec::Text { 0x90 } else { 0x00 };
            for _ in 0..pad {
                a.push(*sec, fill);
            }
        }
        ".zero" | ".space" | ".skip" => {
            let n: u64 = rest
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .parse()
                .map_err(|_| format!("`{rest}` is not a count of bytes"))?;
            for _ in 0..n {
                a.push(*sec, 0);
            }
        }
        ".byte" | ".word" | ".short" | ".value" | ".long" | ".int" | ".quad" => {
            let width = match name {
                ".byte" => 1usize,
                ".word" | ".short" | ".value" => 2,
                ".long" | ".int" => 4,
                _ => 8,
            };
            for part in rest.split(',') {
                let t = part.trim();
                if t.is_empty() {
                    continue;
                }
                match number(t) {
                    Ok(v) => {
                        let bytes = v.to_le_bytes();
                        for b in &bytes[..width] {
                            a.push(*sec, *b);
                        }
                    }
                    Err(_) => {
                        // A DIFFERENCE OF TWO LABELS IS A CONSTANT, not an
                        // address: `.quad .LFE0-.LFB0` is the length of a
                        // function and `.long .Ldebug_info_end0-...` the
                        // length of a unit. Both labels sit in one section,
                        // so the answer is known here and no relocation is
                        // needed. Holding it over to the linker would mean
                        // emitting two relocations whose difference it has
                        // to take, which the format cannot express.
                        if let Some((l, r)) = pair(t) {
                            let (lp, rp) = (known.get(l), known.get(r));
                            match (lp, rp) {
                                (Some((ls, lo)), Some((rs, ro))) if ls == rs => {
                                    let bytes = (*lo as i64 - *ro as i64).to_le_bytes();
                                    for b in &bytes[..width] {
                                        a.push(*sec, *b);
                                    }
                                    continue;
                                }
                                _ => {
                                    // The first pass has no layout yet, so
                                    // the space is reserved and the value
                                    // arrives on the next round.
                                    if known.is_empty() {
                                        for _ in 0..width {
                                            a.push(*sec, 0);
                                        }
                                        continue;
                                    }
                                    return Err(format!(
                                        "`{t}` subtracts two labels that are not in one \
section, and the format has no way to say that"
                                    ));
                                }
                            }
                        }
                        // A bare name is an address the linker fills in.
                        let kind = match width {
                            4 => rel::THIRTY_TWO,
                            8 => rel::SIXTY_FOUR,
                            _ => {
                                return Err(format!(
                                    "`{t}` is a name in a {width}-byte word; an address \
needs four or eight"
                                ))
                            }
                        };
                        let off = a.len(*sec) as usize;
                        a.fixups.push(Fixup {
                            section: *sec,
                            at: off,
                            sym: t.to_string(),
                            kind,
                            addend: 0,
                        });
                        for _ in 0..width {
                            a.push(*sec, 0);
                        }
                    }
                }
            }
        }
        // DWARF counts in variable-length integers, which is most of what a
        // debug section is made of.
        ".uleb128" | ".sleb128" => {
            for part in rest.split(',') {
                let t = part.trim();
                if t.is_empty() {
                    continue;
                }
                let v = match number(t) {
                    Ok(v) => v,
                    Err(e) => match pair(t).and_then(|(l, r)| {
                        let (lp, rp) = (known.get(l)?, known.get(r)?);
                        (lp.0 == rp.0).then(|| lp.1 as i64 - rp.1 as i64)
                    }) {
                        Some(v) => v,
                        None if known.is_empty() => 0,
                        None => return Err(e),
                    },
                };
                if name == ".uleb128" {
                    uleb(a, *sec, v as u64);
                } else {
                    sleb(a, *sec, v);
                }
            }
        }
        // `.file 1 "name"` and `.loc file line column`. The line program
        // they describe is built at the end of the pass, because an address
        // is not known until the code around it is laid out.
        ".file" => {
            let (n, quoted) = rest.split_once(char::is_whitespace).unwrap_or(("", rest));
            if let (Ok(n), Some(name)) = (
                n.trim().parse::<u32>(),
                quoted.trim().strip_prefix('"').and_then(|q| q.strip_suffix('"')),
            ) {
                if !a.files.iter().any(|(i, _)| *i == n) {
                    a.files.push((n, name.to_string()));
                }
            }
        }
        ".loc" => {
            let f: Vec<&str> = rest.split_whitespace().collect();
            if f.len() >= 2 {
                let file = f[0].parse::<u32>().unwrap_or(1);
                let line = f[1].parse::<u32>().unwrap_or(0);
                let at = a.len(Sec::Text);
                a.locs.push((file, line, at));
            }
        }
        ".ascii" | ".asciz" | ".string" => {
            let bytes = string_literal(rest)?;
            for b in bytes {
                a.push(*sec, b);
            }
            if name != ".ascii" {
                a.push(*sec, 0);
            }
        }
        other => return Err(format!("`{other}` is not a directive this assembles")),
    }
    Ok(())
}

/// Split `A-B` into its two names, where that is what the text is.
///
/// ONLY A DIFFERENCE OF TWO NAMES. A leading minus is a negative number and
/// not a subtraction, and a name may hold `.` and `_` but never a `-`, so the
/// first `-` after the first character is the operator.
fn pair(t: &str) -> Option<(&str, &str)> {
    let at = t.char_indices().skip(1).find(|(_, c)| *c == '-')?.0;
    let (l, r) = (t[..at].trim(), t[at + 1..].trim());
    (!l.is_empty() && !r.is_empty() && number(l).is_err() && number(r).is_err())
        .then_some((l, r))
}

/// An unsigned variable-length integer, as DWARF counts.
fn uleb(a: &mut Assembled, sec: Sec, mut v: u64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        a.push(sec, b);
        if v == 0 {
            return;
        }
    }
}

/// A signed one. The sign bit of the LAST byte is what says it is negative,
/// which is why this cannot stop one byte early.
fn sleb(a: &mut Assembled, sec: Sec, mut v: i64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && b & 0x40 == 0) || (v == -1 && b & 0x40 != 0);
        a.push(sec, if done { b } else { b | 0x80 });
        if done {
            return;
        }
    }
}

/// The same two, into a plain buffer.
fn uleb_to(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            return;
        }
    }
}

fn sleb_to(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && b & 0x40 == 0) || (v == -1 && b & 0x40 != 0);
        out.push(if done { b } else { b | 0x80 });
        if done {
            return;
        }
    }
}

/// Build the DWARF line program from the `.file` and `.loc` directives.
///
/// ## Why the assembler has to do this at all
///
/// Our own `-g` writes `.debug_info`, `.debug_abbrev` and `.debug_str` byte
/// by byte, and writes `.debug_line` EMPTY with a label at offset zero -
/// leaving the line program to the assembler, which is how gcc and clang
/// write it too. So `.loc` is not a comment to drop: dropping it cost a
/// closed row (G-36), whose answer went from `gdb` stopping at `dbg.c:15` to
/// `cc -c -g refused the program`.
///
/// This emits version 3, which `readelf` and `gdb` both read, and one row per
/// `.loc` rather than the shortest encoding: the control's bytes are not the
/// measure here, a debugger's behaviour is.
fn line_program(a: &mut Assembled) {
    if a.locs.is_empty() {
        return;
    }
    let mut files = a.files.clone();
    files.sort_by_key(|(i, _)| *i);
    if files.is_empty() {
        files.push((1, "unknown".to_string()));
    }

    // The header after `header_length`, whose own length that field holds.
    let mut head: Vec<u8> = Vec::new();
    head.push(1); // one byte of address per instruction unit
    head.push(1); // statements are statements unless said otherwise
    head.push((-5i8) as u8); // line_base
    head.push(14); // line_range
    head.push(13); // opcode_base
    head.extend([0u8, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1]); // the twelve standard opcodes
    head.push(0); // no include directories
    for (_, name) in &files {
        head.extend(name.as_bytes());
        head.push(0);
        head.push(0); // directory 0
        head.push(0); // no modification time
        head.push(0); // no length
    }
    head.push(0); // end of the file table

    // The program. One `set_address` carrying a relocation into .text, then
    // a row for every `.loc`, then the end of the sequence at the end of the
    // code.
    let mut prog: Vec<u8> = Vec::new();
    let first = a.locs[0].2;
    prog.extend([0x00, 0x09, 0x02]); // DW_LNE_set_address
    let addr_at = prog.len();
    prog.extend([0u8; 8]);

    let mut at = first;
    let mut line: i64 = 1;
    let mut file: u32 = files[0].0;
    for (f, l, addr) in a.locs.clone() {
        if f != file {
            prog.push(0x04); // DW_LNS_set_file
            uleb_to(&mut prog, f as u64);
            file = f;
        }
        if addr > at {
            prog.push(0x02); // DW_LNS_advance_pc
            uleb_to(&mut prog, addr - at);
            at = addr;
        }
        if l as i64 != line {
            prog.push(0x03); // DW_LNS_advance_line
            sleb_to(&mut prog, l as i64 - line);
            line = l as i64;
        }
        prog.push(0x01); // DW_LNS_copy: this is a row
    }
    let end = a.text.len() as u64;
    if end > at {
        prog.push(0x02);
        uleb_to(&mut prog, end - at);
    }
    prog.extend([0x00, 0x01, 0x01]); // DW_LNE_end_sequence

    let base = a.len(Sec::DebugLine) as usize;
    let unit_length = (2 + 4 + head.len() + prog.len()) as u32;
    let mut out: Vec<u8> = Vec::new();
    out.extend(unit_length.to_le_bytes());
    out.extend(3u16.to_le_bytes());
    out.extend((head.len() as u32).to_le_bytes());
    out.extend(&head);
    let addr_in_section = base + out.len() + addr_at;
    out.extend(&prog);
    for b in out {
        a.push(Sec::DebugLine, b);
    }
    // The address of the first row is a real address, which only the linker
    // knows: the relocation names `.text` and the offset is the addend.
    a.fixups.push(Fixup {
        section: Sec::DebugLine,
        at: addr_in_section,
        sym: ".Lasm.text.start".to_string(),
        kind: rel::SIXTY_FOUR,
        addend: first as i64,
    });
}

/// The bytes a quoted string stands for, escapes resolved.
fn string_literal(text: &str) -> Result<Vec<u8>, String> {
    let t = text.trim();
    let inner = t
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(|| format!("`{t}` is not a quoted string"))?;
    let mut out = Vec::new();
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            let mut buf = [0u8; 4];
            out.extend(c.encode_utf8(&mut buf).as_bytes());
            continue;
        }
        let e = it.next().ok_or("a string ends in a backslash")?;
        match e {
            'n' => out.push(b'\n'),
            't' => out.push(b'\t'),
            'r' => out.push(b'\r'),
            '0' => out.push(0),
            '\\' => out.push(b'\\'),
            '"' => out.push(b'"'),
            other => return Err(format!("`\\{other}` is not an escape this reads")),
        }
    }
    Ok(out)
}

/// One instruction: its mnemonic, its prefixes, and its operands.
#[allow(clippy::too_many_arguments)]
fn instruction(
    piece: &str,
    a: &mut Assembled,
    sec: Sec,
    known: &HashMap<String, (Sec, u64)>,
    long: &HashSet<usize>,
    first: bool,
    branch: &mut usize,
    need: &mut HashSet<usize>,
) -> Result<(), String> {
    let mut words = piece.split_whitespace();
    let mut mn = words.next().ok_or("an empty instruction")?;
    let mut locked = false;
    let mut repeated = false;
    // `lock` and `rep` are written in front of the instruction they bind to,
    // on the same line, and are prefixes rather than instructions.
    loop {
        match mn {
            "lock" => locked = true,
            "rep" | "repe" | "repz" => repeated = true,
            _ => break,
        }
        mn = match words.next() {
            Some(w) => w,
            None => return Err(format!("`{piece}` is a prefix with nothing to prefix")),
        };
    }
    let tail: String = words.collect::<Vec<&str>>().join(" ");

    let mut ops: Vec<Operand> = Vec::new();
    for part in split_operands(&tail) {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        // A bare name is a branch target or an address.
        match operand(t) {
            Ok(o) => ops.push(o),
            Err(e) => {
                if t.chars().all(|c| c.is_alphanumeric() || "._$@".contains(c)) {
                    ops.push(Operand::Sym(t.to_string()));
                } else {
                    return Err(e);
                }
            }
        }
    }

    let start = a.bytes(sec).len();

    // RELAXATION. A jump to a label in this same section takes the two-byte
    // form unless it provably cannot reach. Every assembler does this, so an
    // object that always used the five-byte form would differ from the
    // control's bytes at every single branch - and three bytes a jump is not
    // a rounding error. `call` has no short form and is not counted here.
    if ops.len() == 1 {
        if let Operand::Sym(name) = &ops[0] {
            let short = if mn == "jmp" {
                Some(0xebu8)
            } else {
                mn.strip_prefix('j').and_then(condition).map(|cc| 0x70 + cc)
            };
            // A name absent from the map is global or external and needs a
            // relocation - EXCEPT on the first round, where nothing has been
            // laid out yet and every local label is absent too. The ordinal
            // is taken before that question is asked, so a branch is the same
            // branch on every round.
            if let Some(op) = short {
                let me = *branch;
                *branch += 1;
                let local = known.get(name).map(|(s, _)| *s == sec).unwrap_or(first);
                if local && !long.contains(&me) {
                    // The first pass has no layout to measure against, so it
                    // assumes the short form and lets a later pass grow what
                    // turns out not to reach.
                    let disp = match known.get(name) {
                        Some((_, off)) => *off as i64 - (start as i64 + 2),
                        None => 0,
                    };
                    if (i8::MIN as i64..=i8::MAX as i64).contains(&disp) {
                        a.push(sec, op);
                        a.push(sec, disp as u8);
                        return Ok(());
                    }
                    need.insert(me);
                }
            }
        }
    }

    let mut out: Vec<u8> = Vec::new();
    let mut fixups: Vec<Fixup> = Vec::new();
    encode(mn, &ops, locked, repeated, sec, &mut out, &mut fixups)?;
    for mut f in fixups {
        f.at += start;
        // ANY PC-RELATIVE REFERENCE to a label nobody outside can see, in
        // this same section, is resolved here and carries no relocation -
        // a branch and `lea twice(%rip), %rax` alike. The control does this
        // and so must we: a `static` function whose address is taken came
        // out with four zeros and a relocation where the control had
        // written the displacement in. An absolute `.quad name` is NOT in
        // this set, because only the linker knows where the image lands.
        if f.kind == rel::PLT32 || f.kind == rel::PC32 {
            if let Some((s, off)) = known.get(&f.sym) {
                if *s == sec {
                    let disp = *off as i64 + f.addend - f.at as i64;
                    out[f.at - start..f.at - start + 4]
                        .copy_from_slice(&(disp as i32).to_le_bytes());
                    continue;
                }
            }
        }
        a.fixups.push(f);
    }
    for b in out {
        a.push(sec, b);
    }
    Ok(())
}

/// Split an operand list on commas that are not inside brackets.
fn split_operands(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in text.chars() {
        match c {
            '(' => {
                depth += 1;
                cur.push(c);
            }
            ')' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 => {
                out.push(cur.clone());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// Write the assembled file out as a relocatable ELF object.
///
/// ## Why this writer exists next to `crate::elf`
///
/// `crate::elf` reads relocatable objects and writes EXECUTABLES. Nothing in
/// the tree wrote an object until now, because until now somebody else's
/// assembler wrote them. An assembler whose output cannot be put in a file
/// is not an assembler, so the writer comes with it.
///
/// What it writes: `.text`, `.rodata`, `.data`, `.bss`, the four DWARF
/// sections, `.eh_frame` built from the `.cfi_*` directives, the exception
/// table the compiler hands it, and `.note.GNU-stack` - whose PRESENCE is
/// what keeps the program's stack non-executable.
///
/// What this is NOT: no section groups and no COMDAT, so a C++ inline
/// function is refused rather than emitted into a group the linker would
/// deduplicate. That is the honest state and not a feature.
pub fn object(a: &Assembled) -> Vec<u8> {
    const PROGBITS: u32 = 1;
    const SYMTAB: u32 = 2;
    const STRTAB: u32 = 3;
    const RELA: u32 = 4;
    const NOBITS: u32 = 8;
    const WRITE: u64 = 1;
    const ALLOC: u64 = 2;
    const EXEC: u64 = 4;
    const INFO_LINK: u64 = 0x40;

    // Which of the four output sections carry anything.
    //
    // `len` AND NOT `bytes`. `.bss` has a LENGTH and no bytes, so asking
    // whether its bytes are empty leaves it out of every object - and a
    // `static int m[4096]` then has no storage, while `index_of` falls back
    // to the first section and puts the symbol in `.text`. bench2 wrote
    // through that symbol and SEGFAULTED, with a `.text` byte-identical to
    // the control's: the defect was not in a single instruction, which is
    // why comparing `.text` alone did not find it and running the program
    // did.
    let mut present: Vec<Sec> = Vec::new();
    for s in Sec::all() {
        if a.len(s) > 0 {
            present.push(s);
        }
    }
    if present.is_empty() {
        present.push(Sec::Text);
    }

    // Section indices: 0 is the null header, then the content sections.
    // A SECTION THAT IS NOT THERE HAS NO INDEX, and giving it the first
    // one is what put a `.bss` symbol in `.text`. Zero is SHN_UNDEF, which
    // a reader can see is wrong; index 1 is a lie it cannot.
    let index_of =
        |want: Sec| -> u32 { present.iter().position(|s| *s == want).map_or(0, |i| 1 + i as u32) };

    // ---- the symbol table, locals before globals, as the format demands
    let mut strtab: Vec<u8> = vec![0];
    let mut name_in = |s: &str, tab: &mut Vec<u8>| -> u32 {
        let at = tab.len() as u32;
        tab.extend(s.as_bytes());
        tab.push(0);
        at
    };
    // (name, info, shndx, value, size)
    let mut locals: Vec<(u32, u8, u16, u64, u64)> = Vec::new();
    let mut section_sym: Vec<(Sec, u32)> = Vec::new();
    for s in &present {
        section_sym.push((*s, 1 + locals.len() as u32));
        locals.push((0, 3, index_of(*s) as u16, 0, 0));
    }
    let mut own_sym: Vec<(String, u32)> = Vec::new();
    for sym in &a.symbols {
        if sym.global || sym.section.is_none() || sym.name.starts_with(".L") {
            continue;
        }
        let at = name_in(&sym.name, &mut strtab);
        own_sym.push((sym.name.clone(), 1 + locals.len() as u32));
        let info = if sym.function {
            2
        } else if sym.object {
            1
        } else {
            0
        };
        locals.push((
            at,
            info,
            index_of(sym.section.unwrap()) as u16,
            sym.offset,
            sym.size,
        ));
    }
    let first_global = 1 + locals.len() as u32;
    let mut globals: Vec<(u32, u8, u16, u64, u64)> = Vec::new();
    for sym in &a.symbols {
        if !sym.global {
            continue;
        }
        let at = name_in(&sym.name, &mut strtab);
        own_sym.push((sym.name.clone(), first_global + globals.len() as u32));
        match sym.section {
            Some(s) => {
                let info = 0x10
                    | if sym.function {
                        2
                    } else if sym.object {
                        1
                    } else {
                        0
                    };
                globals.push((at, info, index_of(s) as u16, sym.offset, sym.size));
            }
            None => globals.push((at, 0x10, 0, 0, 0)),
        }
    }

    // ---- the relocations, grouped by the section they patch
    let where_of = |name: &str| -> Option<(Sec, u64)> {
        a.symbols
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| s.section.map(|sec| (sec, s.offset)))
    };
    let mut relas: Vec<(Sec, Vec<u8>)> = Vec::new();
    for target in present.clone() {
        let mut rows: Vec<u8> = Vec::new();
        for f in a.fixups.iter().filter(|f| f.section == target) {
            // A FRAME DESCRIPTION POINTS AT CODE IN THIS OBJECT, NEVER AT AN
            // INTERPOSABLE NAME. The function it describes may be global,
            // and a pc-relative reference to a global name says "wherever
            // this name turns out to live" - which for an unwind record is
            // wrong even when it resolves, because another object's
            // definition of the same name has its own frame. So the
            // relocation goes against the SECTION and the offset within it,
            // which is what the control writes: `.text 0x31`, not `main`.
            let own = if target == Sec::EhFrame {
                None
            } else {
                own_sym.iter().find(|(n, _)| *n == f.sym).map(|(_, i)| *i)
            };
            let (sym_index, addend) = match own {
                Some(i) => (i, f.addend),
                None => match where_of(&f.sym) {
                    // A label nobody outside may see is relocated against the
                    // section it sits in, which is what its offset means.
                    Some((sec, off)) => {
                        let i = section_sym
                            .iter()
                            .find(|(s, _)| *s == sec)
                            .map(|(_, i)| *i)
                            .unwrap_or(0);
                        (i, f.addend + off as i64)
                    }
                    None => (0, f.addend),
                },
            };
            rows.extend((f.at as u64).to_le_bytes());
            rows.extend((((sym_index as u64) << 32) | f.kind as u64).to_le_bytes());
            rows.extend(addend.to_le_bytes());
        }
        if !rows.is_empty() {
            relas.push((target, rows));
        }
    }

    // ---- the section headers, in the order their contents are written
    let mut symtab: Vec<u8> = vec![0; 24];
    for (name, info, shndx, value, size) in locals.iter().chain(globals.iter()) {
        symtab.extend(name.to_le_bytes());
        symtab.push(*info);
        symtab.push(0);
        symtab.extend(shndx.to_le_bytes());
        symtab.extend(value.to_le_bytes());
        symtab.extend(size.to_le_bytes());
    }

    let mut shstr: Vec<u8> = vec![0];
    // (name offset, type, flags, link, info, align, entsize, contents)
    let mut headers: Vec<(u32, u32, u64, u32, u32, u64, u64, Vec<u8>)> =
        vec![(0, 0, 0, 0, 0, 0, 0, Vec::new())];
    for s in &present {
        // A DEBUG SECTION IS NOT ALLOCATED. No ALLOC flag, so the loader
        // never maps it; `.debug_str` is a mergeable string table, which is
        // what lets one string serve twenty references.
        const MERGE: u64 = 0x10;
        const STRINGS: u64 = 0x20;
        // `.eh_frame` HAS A TYPE OF ITS OWN ON THIS ABI, 0x70000001 -
        // SHT_X86_64_UNWIND, which is what the control writes. PROGBITS is
        // also accepted by every linker; the processor-specific type is what
        // the psABI says, and it is taken from the control rather than
        // chosen.
        const UNWIND: u32 = 0x7000_0001;
        let (ty, flags, align, entsize) = match s {
            Sec::Text => (PROGBITS, ALLOC | EXEC, 16, 0),
            Sec::EhFrame => (UNWIND, ALLOC, 8, 0),
            Sec::GccExceptTable => (PROGBITS, ALLOC, 4, 0),
            Sec::Rodata => (PROGBITS, ALLOC, 8, 0),
            Sec::Data => (PROGBITS, ALLOC | WRITE, 8, 0),
            Sec::Bss => (NOBITS, ALLOC | WRITE, 8, 0),
            Sec::DebugStr => (PROGBITS, MERGE | STRINGS, 1, 1),
            _ => (PROGBITS, 0, 1, 0),
        };
        let at = name_in(s.name(), &mut shstr);
        let body = if *s == Sec::Bss { Vec::new() } else { a.bytes(*s).to_vec() };
        headers.push((at, ty, flags, 0, 0, align, entsize, body));
    }
    // THE STACK NOTE, EMPTY AND PRESENT - after every content section, so
    // that `index_of` still numbers those 1..n and no symbol's section index
    // moves. No ALLOC and no EXEC: the absence of the executable flag on
    // this section is the whole statement, which is why an object that
    // leaves it out gets an executable stack and a warning rather than a
    // default.
    if a.note_stack {
        let at = name_in(".note.GNU-stack", &mut shstr);
        headers.push((at, PROGBITS, 0, 0, 0, 1, 0, Vec::new()));
    }
    // .bss carries no bytes and a size all the same, which is the one place
    // a header's size is not the length of what was written.
    // `a.bss` AND NOT `bytes(Bss).len()`, which is always zero because the
    // section has no bytes to count. A header that said size 0 gave the
    // symbol in it a real index, a real address of zero and NO STORAGE, and
    // bench2 segfaulted writing through it.
    let bss_size = a.bss;
    let symtab_index = (headers.len() + relas.len()) as u32;
    for (target, rows) in &relas {
        let at = name_in(&format!(".rela{}", target.name()), &mut shstr);
        headers.push((
            at,
            RELA,
            INFO_LINK,
            symtab_index,
            index_of(*target),
            8,
            24,
            rows.clone(),
        ));
    }
    let strtab_index = symtab_index + 1;
    let at = name_in(".symtab", &mut shstr);
    headers.push((at, SYMTAB, 0, strtab_index, first_global, 8, 24, symtab));
    let at = name_in(".strtab", &mut shstr);
    headers.push((at, STRTAB, 0, 0, 0, 1, 0, strtab));
    let at = name_in(".shstrtab", &mut shstr);
    let shstrtab_index = headers.len() as u32;
    headers.push((at, STRTAB, 0, 0, 0, 1, 0, Vec::new()));
    let last = headers.len() - 1;
    headers[last].7 = shstr.clone();

    // ---- lay the file out: header, contents, then the headers themselves
    let mut out: Vec<u8> = Vec::new();
    out.extend([0x7f, b'E', b'L', b'F', 2, 1, 1, 0]);
    out.extend([0u8; 8]);
    out.extend(1u16.to_le_bytes()); // ET_REL
    out.extend(0x3eu16.to_le_bytes()); // x86-64
    out.extend(1u32.to_le_bytes());
    out.extend([0u8; 8]); // no entry point in an object
    out.extend([0u8; 8]); // no program headers
    let shoff_at = out.len();
    out.extend([0u8; 8]);
    out.extend(0u32.to_le_bytes()); // flags
    out.extend(64u16.to_le_bytes()); // this header's size
    out.extend(0u16.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(64u16.to_le_bytes()); // a section header's size
    out.extend((headers.len() as u16).to_le_bytes());
    out.extend((shstrtab_index as u16).to_le_bytes());

    let mut offsets: Vec<u64> = Vec::new();
    for (i, h) in headers.iter().enumerate() {
        if h.5 > 1 {
            while out.len() as u64 % h.5 != 0 {
                out.push(0);
            }
        }
        offsets.push(out.len() as u64);
        if i != 0 {
            out.extend(&h.7);
        }
    }
    while out.len() % 8 != 0 {
        out.push(0);
    }
    let shoff = out.len() as u64;
    out[shoff_at..shoff_at + 8].copy_from_slice(&shoff.to_le_bytes());
    for (i, h) in headers.iter().enumerate() {
        let (name, ty, flags, link, info, align, entsize, body) = h;
        let size = if *ty == NOBITS { bss_size } else { body.len() as u64 };
        out.extend(name.to_le_bytes());
        out.extend(ty.to_le_bytes());
        out.extend(flags.to_le_bytes());
        out.extend([0u8; 8]); // no address: an object is not laid out yet
        out.extend(if i == 0 { 0 } else { offsets[i] }.to_le_bytes());
        out.extend(if i == 0 { 0 } else { size }.to_le_bytes());
        out.extend(link.to_le_bytes());
        out.extend(info.to_le_bytes());
        out.extend(align.to_le_bytes());
        out.extend(entsize.to_le_bytes());
    }
    out
}

/// Assemble a file and write the object beside it.
pub fn assemble_file(source: &Path, out: &Path) -> Result<(), String> {
    assemble_file_as(source, out, Format::Elf)
}

/// WHICH CONTAINER THE OBJECT TRAVELS IN.
///
/// NOT A TARGET AND NOT AN ABI. Both of these hold the SAME x86-64
/// instruction bytes from the same [`assemble`] - what differs is the box:
/// section names, symbol spelling, where the relocation addend lives. A
/// second instruction set would be a second encoder and would not appear
/// here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// A relocatable ELF object, which is Linux's and what this wrote before
    /// there was a choice.
    Elf,
    /// An `MH_OBJECT` Mach-O, which is Darwin's - see [`crate::macho`].
    MachO,
}

/// As [`assemble_file`], in the container named.
pub fn assemble_file_as(source: &Path, out: &Path, fmt: Format) -> Result<(), String> {
    let text = fs::read_to_string(source)
        .map_err(|e| format!("cannot read {}: {e}", source.display()))?;
    let a = assemble(&text).map_err(|e| format!("{}: {e}", source.display()))?;
    let bytes = match fmt {
        Format::Elf => object(&a),
        Format::MachO => crate::macho::object(&a).map_err(|e| format!("{}: {e}", source.display()))?,
    };
    fs::write(out, bytes).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(src: &str) -> Vec<u8> {
        assemble(src).expect("this should assemble").text
    }

    /// Every byte here came out of GNU as on this host, not out of a manual
    /// and not out of my arithmetic. The three `movdqu` forms and the
    /// nineteen packed operations were written into one `.s`, assembled by
    /// the control and disassembled, and these are the bytes it produced.
    #[test]
    fn the_packed_operations_encode_as_the_control_assembler_encodes_them() {
        // THE INDEXED FORM, which is the one a vectorised loop writes: a
        // base register, the induction variable as an index, and the element
        // size as the scale. `f3` in front of the REX byte and not after it -
        // a legacy prefix that follows REX is a prefix the processor applies
        // to nothing.
        assert_eq!(
            text("  .text
  movdqu (%r9,%rax,4), %xmm0
"),
            vec![0xf3, 0x41, 0x0f, 0x6f, 0x04, 0x81],
            "load, scale four"
        );
        assert_eq!(
            text("  .text
  movdqu (%r10,%rax,8), %xmm1
"),
            vec![0xf3, 0x41, 0x0f, 0x6f, 0x0c, 0xc2],
            "load, scale eight"
        );
        // AND THE STORE IS A DIFFERENT OPCODE, 0x7f against 0x6f. Getting
        // this one wrong gives a loop that reads where it meant to write.
        assert_eq!(
            text("  .text
  movdqu %xmm0, (%r8,%rax,4)
"),
            vec![0xf3, 0x41, 0x0f, 0x7f, 0x04, 0x80],
            "store"
        );
        for (line, want) in [
            ("paddd", 0xfeu8),
            ("paddq", 0xd4),
            ("psubd", 0xfa),
            ("psubq", 0xfb),
            ("pand", 0xdb),
            ("por", 0xeb),
            ("pxor", 0xef),
            ("paddb", 0xfc),
            ("paddw", 0xfd),
            ("psubb", 0xf8),
            ("psubw", 0xf9),
            ("addpd", 0x58),
            ("subpd", 0x5c),
            ("mulpd", 0x59),
            ("divpd", 0x5e),
        ] {
            let src = format!("  .text
  {line} %xmm1, %xmm0
");
            assert_eq!(
                text(&src),
                vec![0x66, 0x0f, want, 0xc1],
                "{line} is 66 0f {want:02x} c1"
            );
        }
        // THE PACKED SINGLES HAVE NO PREFIX AT ALL, which is what tells
        // `addps` from `addpd`: same opcode, and the `66` is the only
        // difference between four lanes of float and two of double.
        for (line, want) in
            [("addps", 0x58u8), ("subps", 0x5c), ("mulps", 0x59), ("divps", 0x5e)]
        {
            let src = format!("  .text
  {line} %xmm1, %xmm0
");
            assert_eq!(text(&src), vec![0x0f, want, 0xc1], "{line} has no prefix");
        }
    }

    #[test]
    fn a_jump_to_a_label_close_by_is_two_bytes_and_a_distant_one_is_five() {
        let near = text("  .text\nf:\n  jmp .L1\n.L1:\n  ret\n");
        assert_eq!(
            near,
            vec![0xeb, 0x00, 0xc3],
            "a jump to the very next instruction is `eb 00`. Always writing the five-byte \
form would put three extra bytes in the image at EVERY branch, and no control assembler \
writes it that way"
        );
        let far = text("  .text\nf:\n  jmp .L1\n  .zero 200\n.L1:\n  ret\n");
        assert_eq!(
            &far[..5],
            &[0xe9, 0xc8, 0x00, 0x00, 0x00],
            "200 bytes is past what one signed byte can say, so the same jump takes the \
four-byte displacement. Relaxing a branch that cannot be relaxed would jump into the \
middle of the padding"
        );
        assert_eq!(far.len(), 206, "five bytes of jump, 200 of padding, one of ret");
    }

    #[test]
    fn relaxing_one_branch_lets_the_next_one_relax_too() {
        // 130 bytes between the second jump and its target is too far until
        // the first jump shrinks by three, and 127 away is near enough. One
        // pass cannot see this; the fixed point can.
        let src = format!(
            "  .text\nf:\n  jmp .L1\n.L1:\n  jmp .L2\n  .zero {}\n.L2:\n  ret\n",
            126
        );
        let b = text(&src);
        assert_eq!(
            &b[..2],
            &[0xeb, 0x00],
            "the first jump is near and must be short, which is what moves the second one \
into range"
        );
        assert_eq!(
            &b[2..4],
            &[0xeb, 0x7e],
            "and with the first one short, the second reaches 126 bytes ahead in a single \
signed byte: {:02x?}",
            &b[2..8]
        );
    }

    #[test]
    fn which_way_an_sse_move_goes_is_in_the_opcode_and_not_in_the_operands_alone() {
        assert_eq!(
            text("  .text\n  movsd (%rax), %xmm0\n"),
            vec![0xf2, 0x0f, 0x10, 0x00],
            "a load is 0x10"
        );
        assert_eq!(
            text("  .text\n  movsd %xmm0, (%rax)\n"),
            vec![0xf2, 0x0f, 0x11, 0x00],
            "and a store is 0x11. The two differ by one byte, and writing the load's \
opcode for a store gives a program that RUNS and moves the data the wrong way, which no \
check of the object's shape would catch"
        );
    }

    #[test]
    fn the_prefix_that_tells_four_identical_opcodes_apart_is_the_precision() {
        assert_eq!(text("  .text\n  addsd %xmm1, %xmm0\n")[0], 0xf2, "double");
        assert_eq!(text("  .text\n  addss %xmm1, %xmm0\n")[0], 0xf3, "single");
        assert_eq!(
            text("  .text\n  addsd %xmm1, %xmm0\n")[1..],
            text("  .text\n  addss %xmm1, %xmm0\n")[1..],
            "every byte after the prefix is the same, so the prefix is the whole \
difference between arithmetic in double and arithmetic in single"
        );
    }

    #[test]
    fn a_prefix_on_a_line_of_its_own_binds_to_the_instruction_under_it() {
        assert_eq!(
            text("  .text\n  rep\n  movsb\n"),
            vec![0xf3, 0xa4],
            "our emitter writes `rep` and `movsb` on two lines. Reading them as two \
instructions makes the copy run once"
        );
        assert_eq!(
            text("  .text\n  lock\n  cmpxchgl %ecx, (%rax)\n"),
            vec![0xf0, 0x0f, 0xb1, 0x08],
            "and `lock` on its own line is the whole point of a compare-and-swap"
        );
    }

    #[test]
    fn two_instructions_separated_by_a_semicolon_are_both_encoded() {
        assert_eq!(
            text("  .text\n  mov %rsp, %rbp ; ret\n"),
            vec![0x48, 0x89, 0xe5, 0xc3],
            "our emitter writes a pair on one line in places, and dropping the second \
would leave a function that falls off its end"
        );
    }

    #[test]
    fn an_object_this_writes_says_relocatable_and_x86_64_and_nothing_else() {
        let a = assemble("  .text\n  .globl main\n  .type main, @function\nmain:\n  ret\n")
            .expect("this should assemble");
        let o = object(&a);
        assert_eq!(&o[..4], b"\x7fELF", "the magic");
        assert_eq!(
            u16::from_le_bytes([o[16], o[17]]),
            1,
            "ET_REL. An executable here would be a different file to the linker, which is \
what crate::elf already writes and what an object is not"
        );
        assert_eq!(u16::from_le_bytes([o[18], o[19]]), 0x3e, "x86-64");
        assert_eq!(
            u64::from_le_bytes(o[24..32].try_into().unwrap()),
            0,
            "an object has no entry point, and guessing one would make it look like a \
program"
        );
    }

    #[test]
    fn a_name_nothing_in_the_file_defines_goes_into_the_table_undefined() {
        let a = assemble("  .text\nf:\n  call printf\n  ret\n").expect("this should assemble");
        let s = a
            .symbols
            .iter()
            .find(|s| s.name == "printf")
            .expect("`printf` is called and must be in the table");
        assert!(
            s.section.is_none() && s.global,
            "a name this file calls and does not define belongs to somebody else. Putting \
it in a section would make the linker resolve the call against our own zero"
        );
        assert_eq!(
            a.fixups.len(),
            1,
            "and the call carries a relocation, because the displacement is not ours to \
compute"
        );
        assert_eq!(a.text[1..5], [0, 0, 0, 0], "with zeros where the linker will write");
    }

    // THE SEGMENT OVERRIDE - G-38, and the bytes are the control's.
    //
    // `mov %fs:40, %r11` is how the stack guard is read, and the whole point
    // of the form is that there is no base register: mod=00 with rm=100 says
    // "there is a SIB", and a SIB with base=101 and index=100 says "no base,
    // no index, four bytes of displacement". Every one of those three fields
    // means something else in any other combination, so the bytes are
    // asserted rather than described.
    #[test]
    fn a_segment_override_is_a_prefix_and_an_absolute_displacement() {
        let a = assemble("  .text
  mov %fs:40, %r11
").expect("this should assemble");
        assert_eq!(
            a.text,
            vec![0x64, 0x4c, 0x8b, 0x1c, 0x25, 40, 0, 0, 0],
            "the override FIRST, then REX.WR, then the opcode, the SIB form and four bytes of displacement - `as` writes these nine and so does this"
        );
    }

    #[test]
    fn a_segment_override_goes_in_front_of_the_rex_byte() {
        let a = assemble("  .text
  sub %fs:40, %r11
").expect("this should assemble");
        assert_eq!(a.text[0], 0x64, "the prefix is first and not after the REX byte");
        assert_eq!(a.text[1] & 0xf0, 0x40, "and the REX byte is second");
        assert_eq!(a.text.len(), 9);
    }

    #[test]
    fn an_absolute_address_with_no_segment_is_refused() {
        // Without a prefix this spelling is an address near zero, which
        // nothing in this tree emits, so it is a typo rather than a form.
        let e = assemble("  .text
  mov 40, %rax
");
        assert!(e.is_err(), "a bare number as a memory operand is not a form here");
    }

    #[test]
    fn a_rip_relative_reference_leaves_zeros_and_says_where_to_patch() {
        let a = assemble("  .text\n  lea v(%rip), %rax\n").expect("this should assemble");
        assert_eq!(a.text, vec![0x48, 0x8d, 0x05, 0, 0, 0, 0]);
        assert_eq!(a.fixups.len(), 1);
        assert_eq!(a.fixups[0].at, 3, "the four bytes of displacement, not the opcode");
        assert_eq!(
            a.fixups[0].addend, -4,
            "the displacement counts from the END of the instruction, so the addend has to \
carry the four bytes the relocation itself occupies. Getting this wrong reads four bytes \
past what was meant, which is data that happens to be there"
        );
        assert_eq!(a.fixups[0].kind, rel::PC32);
    }

    #[test]
    fn a_mnemonic_a_register_and_a_directive_outside_the_set_are_each_refused_by_name() {
        for (src, expect) in [
            ("  .text\n  frobnicate %rax, %rbx\n", "frobnicate"),
            ("  .text\n  mov %rzx, %rax\n", "%rzx"),
            ("  .frobnicate 4\n", ".frobnicate"),
            ("  .section .frob\n", ".frob"),
        ] {
            let e = assemble(src).expect_err("this should be refused");
            assert!(
                e.contains(expect),
                "`{expect}` has to be in the refusal and the message was `{e}`. An \
assembler that quietly dropped a line it did not understand would write an object that \
is missing an instruction, and the program would run"
            );
        }
    }

    #[test]
    fn movq_is_two_instructions_and_which_one_is_decided_by_the_registers() {
        assert_eq!(
            text("  .text
  movq %xmm0, %rax
"),
            vec![0x66, 0x48, 0x0f, 0x7e, 0xc0],
            "eight bytes out of a vector register. Reading the `q` as a width suffix sends this to the integer `mov`, which encodes `48 89 c0` - `mov %rax, %rax` - and the value never leaves the vector register. The program RUNS and returns whatever was in %rax, which is why only the control's bytes found it"
        );
        assert_eq!(
            text("  .text
  movq %rax, %xmm0
"),
            vec![0x66, 0x48, 0x0f, 0x6e, 0xc0],
            "and the other direction is its own opcode"
        );
        assert_eq!(
            text("  .text
  movq %rax, %rbx
"),
            vec![0x48, 0x89, 0xc3],
            "while the same mnemonic between two general registers IS the integer move, so the mnemonic alone cannot decide it"
        );
    }

    #[test]
    fn the_operand_size_prefix_comes_before_the_lock_prefix_and_not_after_it() {
        assert_eq!(
            text("  .text
  lock
  cmpxchgw %cx, (%rax)
"),
            vec![0x66, 0xf0, 0x0f, 0xb1, 0x08],
            "the processor takes the prefixes in any order and the control assembler does not write them in any order. `f0 66` locks correctly and is not what a control-built object contains, which is the only way this was ever going to be found"
        );
    }

    #[test]
    fn a_pc_relative_reference_to_a_label_nobody_outside_sees_is_resolved_here() {
        let a = assemble("  .text
twice:
  ret
main2:
  lea twice(%rip), %rax
  ret
")
            .expect("this should assemble");
        assert!(
            a.fixups.is_empty(),
            "a `static` function whose address is taken is a LOCAL label, and the control writes the displacement in rather than leaving a relocation. {} were left here",
            a.fixups.len()
        );
        assert_eq!(
            &a.text[1..8],
            &[0x48, 0x8d, 0x05, 0xf8, 0xff, 0xff, 0xff],
            "minus eight: the label is at zero and the four bytes end at eight"
        );
    }

    #[test]
    fn a_call_to_a_global_in_this_same_section_keeps_its_relocation() {
        let a = assemble(
            "  .text
  .globl g
  .type g, @function
g:
  ret
  .globl main
main:
  call g
  jmp .Lret
.Lret:
  ret
",
        )
        .expect("this should assemble");
        assert_eq!(
            a.fixups.len(),
            1,
            "the call to `g` has to carry one, even though `g` is defined four bytes away. A GLOBAL name may be replaced at link time, and an object with the displacement written in cannot be interposed - which is a different object to the one the control writes, and the control leaves those four bytes zero"
        );
        assert_eq!(a.fixups[0].sym, "g");
        assert_eq!(
            a.text[2..6],
            [0, 0, 0, 0],
            "with zeros in the displacement, as the control has them"
        );
        assert_eq!(
            &a.text[6..8],
            &[0xeb, 0x00],
            "while the jump to a label nobody outside can see is resolved here and short: {:02x?}",
            &a.text[6..]
        );
    }

    /// A RELOCATION SUFFIX IS A REQUEST, NOT PART OF THE NAME.
    ///
    /// This assembler kept `@PLT` and `@GOTPCREL` as characters of the symbol,
    /// which put names no object defines into the table. `@PLT` survived that
    /// only because GNU ld strips the suffix back off as a courtesy; nothing
    /// does the same for `@GOTPCREL`, and four cases of `check.sh` failed with
    ///
    ///   relocation against `environ@GOTPCREL' in read-only section `.text'
    ///
    /// which is the linker saying it was asked to write a load-time address
    /// into read-only code. The suffix picks the relocation and the name is
    /// what is left.
    #[test]
    fn a_relocation_suffix_names_the_relocation_and_leaves_the_name_alone() {
        let a = assemble(
            "  .text
  call puts@PLT
  mov environ@GOTPCREL(%rip), %rax
",
        )
        .expect("this should assemble");
        let got: Vec<(String, u32)> =
            a.fixups.iter().map(|f| (f.sym.clone(), f.kind)).collect();
        assert_eq!(
            got,
            vec![
                ("puts".to_string(), rel::PLT32),
                ("environ".to_string(), rel::GOTPCREL),
            ],
            "the suffix is the only thing that says which relocation a reference wants, and \
keeping it in the name asks for the wrong one against a symbol nothing defines"
        );
        // AND THE TABLE HAS THE BARE NAMES. A symbol called `puts@PLT` is a
        // symbol no library exports.
        let o = object(&a);
        assert!(
            o.windows(5).any(|w| w == b"puts\0"),
            "`puts` is not in the string table under its own name"
        );
        assert!(
            !o.windows(4).any(|w| w == b"@PLT"),
            "`@PLT` reached the string table, so the name in the table is not the symbol's"
        );
    }

    /// AN UNKNOWN SUFFIX IS REFUSED BY NAME, because each one means a
    /// different relocation and the wrong one cannot be noticed downstream.
    #[test]
    fn a_relocation_suffix_outside_the_set_is_refused_by_name() {
        let e = assemble("  .text\n  mov x@TPOFF(%rip), %rax\n")
            .expect_err("a suffix this does not know must be refused");
        assert!(
            e.contains("@TPOFF"),
            "the refusal has to name the suffix it does not know: {e}"
        );
    }

    /// THE STACK NOTE IS A SECTION WITH NO BYTES THAT STILL HAS TO BE WRITTEN.
    ///
    /// It was read and dropped, on the grounds that there was nothing to
    /// write. Its PRESENCE is the message: GNU ld answers an object that has
    /// not got one with
    ///
    ///   missing .note.GNU-stack section implies executable stack
    ///
    /// and gives the program an executable stack. So a dropped empty section
    /// turned out to be a security property, and four `check.sh` cases failed
    /// on the warning.
    #[test]
    fn the_stack_note_is_written_even_though_it_has_no_bytes() {
        let a = assemble("  .text\n  ret\n  .section .note.GNU-stack,\"\",@progbits\n")
            .expect("this should assemble");
        assert!(a.note_stack, "the directive was read and thrown away");
        let o = object(&a);
        let shoff = u64::from_le_bytes(o[40..48].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes([o[60], o[61]]) as usize;
        let strx = u16::from_le_bytes([o[62], o[63]]) as usize;
        let sh = shoff + strx * 64;
        let names_at = u64::from_le_bytes(o[sh + 24..sh + 32].try_into().unwrap()) as usize;
        let mut found = None;
        for i in 0..n {
            let h = shoff + i * 64;
            let at = names_at + u32::from_le_bytes(o[h..h + 4].try_into().unwrap()) as usize;
            let end = at + o[at..].iter().position(|b| *b == 0).unwrap_or(0);
            if &o[at..end] == b".note.GNU-stack" {
                found = Some((
                    u64::from_le_bytes(o[h + 8..h + 16].try_into().unwrap()),
                    u64::from_le_bytes(o[h + 32..h + 40].try_into().unwrap()),
                ));
            }
        }
        assert_eq!(
            found,
            Some((0, 0)),
            "the note has to be there, with no flags and no bytes - the ABSENCE of the \
executable flag on it is the whole statement"
        );
    }

    /// A LOCAL IN A REGISTER IS READ AT ITS OWN WIDTH - the forms G-17's
    /// promoter emits that nothing else in this compiler ever wrote.
    ///
    /// `movsbl %bl, %eax` and `movswl %r12w, %eax` are the sign extensions
    /// that make a `signed char` in a register the same number it would have
    /// been read out of a frame slot. Before G-17 every widening had a MEMORY
    /// source, so these three forms had never been assembled.
    #[test]
    fn a_register_source_widens_the_same_way_a_memory_one_does() {
        let a = assemble(
            "  .text
  movsbl %bl, %eax
  movzbl %r12b, %eax
  movswl %r13w, %eax
  movzwl %bx, %eax
",
        )
        .expect("this should assemble");
        assert_eq!(
            a.text,
            vec![
                0x0f, 0xbe, 0xc3, // movsbl %bl, %eax
                0x41, 0x0f, 0xb6, 0xc4, // movzbl %r12b, %eax
                0x41, 0x0f, 0xbf, 0xc5, // movswl %r13w, %eax
                // AND NO 0x66 ON THE LAST ONE, which is the thing worth
                // having a test for. The operand-size prefix would make it
                // a sixteen-bit operation; `0f b7` already says word to
                // dword, and the destination is %eax. The control writes
                // `0f b7 c3` and so does this - the expectation here said
                // otherwise first, and the control is what settled it.
                0x0f, 0xb7, 0xc3, // movzwl %bx, %eax
            ],
            "a widening with a register source is not the same encoding as one with a \
memory source, and this compiler had never needed it until locals lived in registers"
        );
    }

    #[test]
    fn a_section_with_a_length_and_no_bytes_is_still_a_section() {
        let a = assemble("  .bss
  .align 4
m:
  .zero 16384
")
            .expect("this should assemble");
        assert_eq!(a.bss, 16384, "the length is all `.bss` carries");
        let o = object(&a);
        // Walk the section headers and find the one that is NOBITS.
        let shoff = u64::from_le_bytes(o[40..48].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes([o[60], o[61]]) as usize;
        let mut found = None;
        for i in 0..n {
            let h = shoff + i * 64;
            if u32::from_le_bytes(o[h + 4..h + 8].try_into().unwrap()) == 8 {
                found = Some(u64::from_le_bytes(o[h + 32..h + 40].try_into().unwrap()));
            }
        }
        assert_eq!(
            found,
            Some(16384),
            "asking whether a section's BYTES are empty leaves `.bss` out of every object, because it has none by definition - and a `static int m[4096]` then has no storage while its symbol falls into `.text`. The program SEGFAULTED with a `.text` byte-identical to the control's, so only running it found this"
        );
    }

    #[test]
    fn a_difference_of_two_labels_is_a_constant_and_not_a_relocation() {
        let a = assemble(
            "  .text
.LFB0:
  ret
.LFE0:
  .section .debug_info
  .quad .LFE0-.LFB0
",
        )
        .expect("this should assemble");
        assert!(
            a.fixups.is_empty(),
            "the length of a function is known here. The format cannot ask the linker to subtract two addresses, so holding it over would be a relocation nothing can satisfy"
        );
        assert_eq!(a.debug_info, vec![1, 0, 0, 0, 0, 0, 0, 0], "one byte of `ret`");
    }

    /// THE `.cfi_` DIRECTIVES BECOME A FRAME DESCRIPTION, and the bytes are
    /// the control's.
    ///
    /// They were read and DROPPED, which made every one of them in this
    /// compiler's output a comment. `cc::x86::function` writes them in EVERY
    /// function on purpose - a function in the middle of the stack that knows
    /// nothing about exceptions still has to describe its own prologue, or a
    /// throw below it can never reach a handler above it - and then nothing
    /// came of it. gdb fell back to assuming the CFA is `%rbp + 16`, which was
    /// true of every prologue this compiler wrote until G-17 began saving
    /// registers before `push %rbp`; then it read a `double` as the return
    /// address and printed a struct out of the wrong slots.
    ///
    /// EVERY BYTE BELOW IS CLANG'S, assembling this same text. The two numbers
    /// worth naming are the data alignment of -8, which is why a save eight
    /// bytes below the CFA is written as the factor 1, and the register
    /// numbering: %rbp is 6 in DWARF and 5 in the encoding.
    #[test]
    fn the_cfi_directives_become_the_frame_description_the_control_writes() {
        let a = assemble(
            "  .text
  .globl f
  .type f, @function
f:
  .cfi_startproc
  push %rbp
  .cfi_def_cfa_offset 16
  .cfi_offset %rbp, -16
  mov %rsp, %rbp
  .cfi_def_cfa_register %rbp
  pop %rbp
  ret
  .cfi_endproc
",
        )
        .expect("this should assemble");
        assert_eq!(
            a.eh_frame,
            vec![
                // ---- the CIE, which every function in the object shares
                0x14, 0x00, 0x00, 0x00, // length, 20
                0x00, 0x00, 0x00, 0x00, // a CIE says zero here
                0x01, // version 1, which is what .eh_frame uses
                0x7a, 0x52, 0x00, // "zR": self-sized augmentation, FDE encoding
                0x01, // code alignment: bytes
                0x78, // data alignment: sleb -8
                0x10, // the return address is column 16, %rip
                0x01, 0x1b, // one byte of augmentation: pcrel | sdata4
                0x0c, 0x07, 0x08, // DW_CFA_def_cfa %rsp, 8
                0x90, 0x01, // DW_CFA_offset %rip, one word below the CFA
                0x00, 0x00, // nops to four
                // ---- the FDE for `f`
                0x1c, 0x00, 0x00, 0x00, // length, 28 - the last record, so it
                // carries the section's eight-byte alignment inside it
                0x1c, 0x00, 0x00, 0x00, // back to the CIE, from this field
                0x00, 0x00, 0x00, 0x00, // the function's address, relocated
                0x06, 0x00, 0x00, 0x00, // six bytes of code
                0x00, // no augmentation data without a personality
                0x41, // advance one byte, past the `push`
                0x0e, 0x10, // the CFA is now 16 above %rsp
                0x86, 0x02, // %rbp is saved two words below the CFA
                0x43, // advance three, past the `mov`
                0x0d, 0x06, // and the CFA is measured from %rbp now
                0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
            "the frame description is what an unwinder and a debugger read to \
find the caller, and this compiler emitted the directives for it and threw them away"
        );
    }

    /// A FRAME POINTS AT THE SECTION AND THE OFFSET, NOT AT THE NAME.
    ///
    /// The function it describes is usually global, and a pc-relative
    /// reference to a global name means "wherever this name turns out to
    /// live" - which for an unwind record is wrong even when it resolves,
    /// because another object's definition of the same name has a frame of its
    /// own. The control writes `.text 0x31`; so does this.
    #[test]
    fn a_frame_is_relocated_against_the_section_and_not_the_global_name() {
        let a = assemble(
            "  .text
  .globl f
  .type f, @function
f:
  .cfi_startproc
  ret
  .cfi_endproc
",
        )
        .expect("this should assemble");
        let o = object(&a);
        // Find `.rela.eh_frame` and read its one row's symbol index, then
        // check that index names a SECTION rather than `f`.
        let shoff = u64::from_le_bytes(o[40..48].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes([o[60], o[61]]) as usize;
        let strx = u16::from_le_bytes([o[62], o[63]]) as usize;
        let sh = shoff + strx * 64;
        let names = u64::from_le_bytes(o[sh + 24..sh + 32].try_into().unwrap()) as usize;
        let mut rows = None;
        let mut symtab = None;
        for i in 0..n {
            let h = shoff + i * 64;
            let at = names + u32::from_le_bytes(o[h..h + 4].try_into().unwrap()) as usize;
            let end = at + o[at..].iter().position(|b| *b == 0).unwrap_or(0);
            let off = u64::from_le_bytes(o[h + 24..h + 32].try_into().unwrap()) as usize;
            let size = u64::from_le_bytes(o[h + 32..h + 40].try_into().unwrap()) as usize;
            match &o[at..end] {
                b".rela.eh_frame" => rows = Some((off, size)),
                b".symtab" => symtab = Some(off),
                _ => {}
            }
        }
        let (rows, size) = rows.expect("the frame's address needs a relocation");
        assert_eq!(size, 24, "one row, and the row is 24 bytes");
        let info = u64::from_le_bytes(o[rows + 8..rows + 16].try_into().unwrap());
        let sym = (info >> 32) as usize;
        let symtab = symtab.expect("a symbol table");
        let kind = o[symtab + sym * 24 + 4] & 0xf;
        assert_eq!(
            kind, 3,
            "the frame has to be relocated against the SECTION - type 3, STT_SECTION - \
and not against the interposable global name of the function it describes"
        );
    }

    /// A FUNCTION THAT CAN CATCH GETS A CIE WITH A PERSONALITY AND AN LSDA
    /// POINTER, which is the `zPLR` shape.
    ///
    /// `P` names the routine the unwinder asks whether this frame handles the
    /// thrown type, and the encoding 0x9b says the four bytes point at a CELL
    /// holding its address rather than at the routine - because the routine is
    /// in another object and its address is not known until load time. `L`
    /// says how each FDE points at its own exception table, which is where the
    /// handlers are listed.
    #[test]
    fn a_function_that_can_catch_names_its_personality_in_the_frame() {
        let a = assemble(
            "  .text
  .globl f
  .type f, @function
f:
  .cfi_startproc
  .cfi_personality 0x9b, DW.ref.__gxx_personality_v0
  .cfi_lsda 0x1b, .LLSDA0
  ret
  .cfi_endproc
  .section .gcc_except_table,\"a\",@progbits
.LLSDA0:
  .byte 255
",
        )
        .expect("this should assemble");
        assert_eq!(
            &a.eh_frame[8..17],
            &[0x01, 0x7a, 0x50, 0x4c, 0x52, 0x00, 0x01, 0x78, 0x10],
            "the augmentation has to be `zPLR` rather than `zR`: {:?}",
            &a.eh_frame[..24]
        );
        assert_eq!(
            a.eh_frame[17..19],
            [0x07, 0x9b],
            "seven bytes of augmentation data, starting with the indirect pcrel encoding"
        );
        let names: Vec<&str> = a
            .fixups
            .iter()
            .filter(|f| f.section == Sec::EhFrame)
            .map(|f| f.sym.as_str())
            .collect();
        assert_eq!(
            names,
            vec!["DW.ref.__gxx_personality_v0", "f", ".LLSDA0"],
            "the frame points at the personality's cell, at the code, and at the \
exception table - and all three were silently absent while `.cfi_` was dropped"
        );
        assert_eq!(a.gcc_except_table, vec![255], "the table itself is the compiler's");
    }

    #[test]
    fn the_line_program_is_built_from_the_loc_directives() {
        let a = assemble(
            "  .text
  .file 1 \"one.c\"
  .loc 1 4 1
  ret
  .loc 1 5 1
  ret
  .section .debug_line
.Ldebug_line0:
",
        )
        .expect("this should assemble");
        assert_eq!(a.locs.len(), 2, "two rows were asked for");
        assert!(
            !a.debug_line.is_empty(),
            "our own `-g` writes `.debug_line` EMPTY with a label at offset zero and leaves the line program to the assembler, exactly as gcc and clang do. Dropping `.loc` as a comment cost a closed row: G-36 went from `gdb` stopping at dbg.c:15 to `cc -c -g refused the program`"
        );
        assert_eq!(
            u16::from_le_bytes([a.debug_line[4], a.debug_line[5]]),
            3,
            "version 3, which readelf and gdb both read"
        );
        assert_eq!(
            a.fixups.len(),
            1,
            "and one relocation, because the address of the first row is a real address and only the linker knows it"
        );
        assert_eq!(a.fixups[0].kind, rel::SIXTY_FOUR);
    }

    #[test]
    fn a_value_too_wide_for_four_bytes_takes_the_ten_byte_load_on_its_own() {
        let b = text("  .text\n  movq $1234567890123, %rax\n");
        assert_eq!(b[0], 0x48, "REX.W");
        assert_eq!(b[1], 0xb8, "the ten-byte form, which is the only one that holds it");
        assert_eq!(
            u64::from_le_bytes(b[2..10].try_into().unwrap()),
            1234567890123,
            "and all eight bytes of the value. `c7` sign-extends four, which would load a \
different number"
        );
        assert_eq!(
            text("  .text\n  movq $5, %rax\n"),
            vec![0x48, 0xc7, 0xc0, 0x05, 0x00, 0x00, 0x00],
            "while a value that fits goes the short way, as the control does"
        );
    }
}
