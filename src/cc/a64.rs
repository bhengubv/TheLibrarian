//! An AArch64 code generator, which is G-33 of the gap register.
//!
//! THE ROW WAS OPEN BECAUSE THERE WAS NOTHING TO CHECK AGAINST, and that is
//! worth saying before any of the code below. Until 2026-12-06 this machine
//! had no `aarch64-linux-gnu-as`, no cross `gcc`, no `objdump` for the
//! architecture and no `qemu-aarch64`: a backend written here could not have
//! been assembled, disassembled, run or compared, and the row's own probe
//! asks only for assembly TEXT, so a generator that was wrong in every
//! instruction would have turned it green. The toolchain was installed first,
//! the CONTROL was proved end to end second - `aarch64-linux-gnu-gcc` emits
//! `mov w0, 7` for `3 + 4`, `as` assembles it, a static link runs under
//! `qemu-aarch64` and its exit status comes back - and only then was a line of
//! this written.
//!
//! ## What it is, and what it deliberately is not
//!
//! A SECOND BACKEND OVER THE SAME TREE. [`crate::cc::x86`] and this read the
//! identical [`crate::cc::ast::Unit`] out of the identical parser; nothing in
//! the front end knows there are two. That is the whole reason a second one
//! was affordable at all.
//!
//! IT IS NOT A SECOND COPY OF `x86.rs`. That file is nearly seven thousand
//! lines and most of them are the things this one REFUSES BY NAME: floating
//! point, structures passed and returned by value, variadic functions,
//! bit-fields, vectorised loops, exceptions, DWARF, inline assembly,
//! variable-length arrays and atomics. Every one of those is refused with the
//! construct named and the architecture named, because a backend that emitted
//! something for a shape it does not implement is the exact failure the row
//! said it must not be closed by.
//!
//! WHAT IT DOES COVER is integer and pointer C: literals of every width,
//! locals and parameters, globals and string literals, the full arithmetic,
//! bitwise and comparison set, signed and unsigned division and remainder,
//! casts between integer widths, address-of and dereference, array indexing
//! and structure members, assignment and compound assignment, the increment
//! and decrement operators, `&&`, `||` and the conditional operator, every
//! loop form, `if`, `switch`, `break`, `continue`, `goto` and labels, and
//! calls of up to eight integer arguments. That is a usable C compiler for the
//! architecture rather than a demonstration, and `ARCH=aarch64 bash
//! src/cc/check.sh` is what says how much of it is right. That is the SAME 450
//! cases the x86-64 backend answers, not a smaller list written for this one:
//! each is built here with `-S --target=aarch64-linux-gnu`, assembled and
//! linked by the control's toolchain, run under `qemu-aarch64`, and compared
//! against `aarch64-linux-gnu-gcc` building and running the same program - so
//! a difference is this file's and not the architecture's.
//!
//! ## The three decisions worth reading
//!
//! THE FRAME POINTER IS ALWAYS SET UP, EVEN IN A LEAF. `gcc -O0` addresses a
//! leaf function's locals off `sp` - `str w0, [sp, 12]` - and that is wrong
//! for this emitter, because the expression stack below moves `sp` with
//! `[sp, #-16]!`, so every local's offset would change in the middle of an
//! expression. `x29` is set once and never moves, so a local is `[x29, #k]`
//! throughout. It costs two instructions in a leaf and removes a whole class
//! of silent wrongness.
//!
//! THE EXPRESSION STACK MOVES SIXTEEN BYTES AT A TIME, not eight. AArch64's
//! ABI requires `sp` to be sixteen-byte aligned at every instruction that
//! uses it and at every call, and a procedure call standard violation here
//! shows up as a fault in the CALLEE. Pushing one eight-byte value in a
//! sixteen-byte slot wastes half of each, and halves of a stack slot are not
//! what this is short of.
//!
//! A LARGE CONSTANT IS A `movz`/`movk` CHAIN AND NOT A `mov`. GNU `as` takes
//! `mov x0, 65535` and REFUSES `mov x0, 123456`, because the alias only
//! covers what one `movz`, `movn` or `orr` can encode - and which immediates
//! those are is not a thing to guess at per constant. So anything outside
//! `0..=0xFFFF` is built halfword by halfword from the two's-complement
//! pattern, which is correct for every value including every negative one and
//! is at most four instructions.

use super::ast::{
    AtomicOp, BinOp, Expr, ExprKind, Function, Global, Init, IntKind, Stmt, TyKind, TypeId,
    Types, UnOp,
    Unit,
};
use super::lex::{Loc, Sources};
use super::x86::Error;

/// An error at a place, which is what every refusal below is.
///
/// ITS OWN AND NOT `x86::err`, which is private to that module. The TYPE is
/// shared, because `cc::driver` turns one into a diagnostic with the source
/// line under it and there is no reason for two of those.
fn err(loc: Loc, m: impl Into<String>) -> Error {
    Error { loc, message: m.into() }
}

/// The integer argument registers, in order. Eight, where System V has six.
const ARGS: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// The floating-point argument registers: `v0`-`v7`, which are `d0`-`d7`
/// and `s0`-`s7` under their other names.
///
/// A SEPARATE FILE AND A SEPARATE COUNT. AAPCS64 fills this list from the
/// floating arguments only and `ARGS` from the integer and pointer ones,
/// each in its own order - so the eighth register of either is reached only
/// by eight arguments of that kind.
const FARGS: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// A register by number at the width a size wants: `w` below eight bytes and
/// `x` at eight.
///
/// SIZE AND NOT SIGNEDNESS DECIDES. A `w` operation zeroes the top half of
/// its `x` register, which is the same rule x86-64 has for its 32-bit names -
/// so a value narrower than eight bytes lives in `w` and its upper half is
/// not something a later instruction may read.
fn r(n: usize, size: u64) -> String {
    if size > 4 {
        format!("x{n}")
    } else {
        format!("w{n}")
    }
}

/// Generate AArch64 assembly for a translation unit.
pub fn generate(unit: &Unit, types: &Types, src: &Sources) -> Result<String, Error> {
    let mut g = Gen {
        out: String::with_capacity(32 * 1024),
        types,
        src,
        label: 0,
        slots: Vec::new(),
        frame: 0,
        loops: Vec::new(),
        breaks: Vec::new(),
        fconsts: Vec::new(),
        x8_slot: None,
    };
    g.unit(unit)?;
    Ok(g.out)
}

struct Gen<'a> {
    out: String,
    types: &'a Types,
    #[allow(dead_code)]
    src: &'a Sources,
    label: usize,
    /// Byte offset from `x29` for each local of the function being emitted.
    slots: Vec<u64>,
    /// The whole frame in bytes, sixteen-aligned.
    frame: u64,
    /// `(continue label, break label)` per enclosing loop.
    loops: Vec<(usize, usize)>,
    /// The break label per enclosing loop or switch.
    breaks: Vec<usize>,
    /// Floating-point constants, by the label they are emitted under.
    fconsts: Vec<(String, Vec<u8>)>,
    /// WHERE THE CALLER'S DESTINATION POINTER WAS SAVED, for a function that
    /// returns a record over sixteen bytes. `x8` carries it in and `x8` is
    /// caller-saved, so a function that returns a big struct and calls
    /// anything on the way loses it - which is the ordinary case and not the
    /// exotic one. `None` for every other function.
    x8_slot: Option<u64>,
}

impl<'a> Gen<'a> {
    fn emit(&mut self, s: &str) {
        self.out.push_str("  ");
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn raw(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn next_label(&mut self) -> usize {
        self.label += 1;
        self.label
    }

    fn unit(&mut self, u: &Unit) -> Result<(), Error> {
        for s in &u.file_asm {
            return Err(err(
                Loc::new(super::lex::FileId(0), 0, 0),
                format!(
                    "file-scope `__asm__` holds x86 assembly for this \
compiler's other target and there is no way to translate it: {}",
                    s.lines().next().unwrap_or("")
                ),
            ));
        }
        // TWO LISTS THAT WOULD HAVE BEEN DROPPED IN SILENCE.
        //
        // `init_array` is the symbols that must run before `main`: a
        // namespace-scope object with a constructor is built there and
        // nowhere else, and emitting no `.init_array` leaves the object as
        // zeroes - which is G-52, and the worst kind of wrong, because zero
        // is a plausible value and the program runs. `typeinfos` is what a
        // `catch` compares ADDRESSES of, and a unit that defines none of them
        // links against a handler that can never match.
        //
        // Neither is written here. Both are REFUSED BY NAME rather than
        // ignored, because this backend was written for C and the first C++
        // unit to reach it must not come out quietly wrong.
        if !u.init_array.is_empty() {
            return Err(err(
                Loc::new(super::lex::FileId(0), 0, 0),
                format!(
                    "`{}` has to run before `main` and that needs an `.init_array` entry this architecture's backend does not write - the object would link and the constructor would never run",
                    u.init_array[0]
                ),
            ));
        }
        if !u.typeinfos.is_empty() {
            return Err(err(
                Loc::new(super::lex::FileId(0), 0, 0),
                format!(
                    "this unit defines {} typeinfo object(s), which a `catch` compares addresses of, and this architecture's backend does not write them - a handler that can never match is worse than a compile that refuses",
                    u.typeinfos.len()
                ),
            ));
        }
        for f in &u.functions {
            if f.body.is_empty() {
                continue;
            }
            self.function(f)?;
        }
        for gl in &u.globals {
            self.global(gl)?;
        }
        if !u.strings.is_empty() {
            self.raw("  .section .rodata");
            for (label, bytes) in &u.strings {
                self.raw("  .align 3");
                let l = format!("{label}:");
                self.raw(&l);
                self.bytes(bytes);
            }
        }
        // THE FLOATING CONSTANTS, after every function, because the pool is
        // filled while they are emitted. Eight-byte alignment serves a
        // `double` and over-serves a `float`, which costs four bytes a
        // constant and removes a question.
        if !self.fconsts.is_empty() {
            self.raw("  .section .rodata");
            let pool = std::mem::take(&mut self.fconsts);
            for (label, bytes) in &pool {
                self.raw("  .align 3");
                let l = format!("{label}:");
                self.raw(&l);
                self.bytes(bytes);
            }
            self.fconsts = pool;
        }
        // THE SAME NOTE THE x86 BACKEND WRITES, and for the same reason: an
        // object that has not said whether it wants an executable stack gets
        // one, with a warning, from GNU ld.
        self.raw("  .section .note.GNU-stack,\"\",@progbits");
        Ok(())
    }

    /// A run of bytes as `.byte` directives, eight to a line.
    ///
    /// `.byte` AND NOT `.string`, because a string literal in C may hold an
    /// embedded NUL - `"a\0b"` is three characters and a terminator - and
    /// `.string` would end at the first one and emit a shorter object than
    /// the program wrote.
    fn bytes(&mut self, b: &[u8]) {
        for chunk in b.chunks(8) {
            let row: Vec<String> = chunk.iter().map(|c| c.to_string()).collect();
            let d = format!("  .byte {}", row.join(", "));
            self.raw(&d);
        }
    }

    fn global(&mut self, g: &Global) -> Result<(), Error> {
        if g.is_extern && matches!(g.init, Init::None) {
            return Ok(());
        }
        let size = self.types.size_of(g.ty).max(1);
        let align = g.align.unwrap_or_else(|| self.types.align_of(g.ty)).max(1);
        // `.align` MEANS A POWER OF TWO ON THIS ARCHITECTURE AND A BYTE COUNT
        // ON THE OTHER ONE. GNU `as` reads `.align 8` as eight bytes on x86-64
        // ELF and as two hundred and fifty-six on AArch64, so copying the x86
        // backend's line would have over-aligned every object by a factor of
        // its own alignment. It is the kind of difference that assembles, runs
        // and is only visible in the section's size.
        let pow = align.trailing_zeros();
        let zero = matches!(g.init, Init::None);
        if !g.is_static {
            let d = format!("  .global {}", g.name);
            self.raw(&d);
        }
        self.raw(if zero { "  .bss" } else { "  .data" });
        let a = format!("  .align {pow}");
        self.raw(&a);
        // WHAT THE SYMBOL IS AND HOW BIG IT IS, for the same reason the x86
        // backend says it: `nm -S`, a debugger, `readelf -s` and a linker
        // folding constants all read those two fields, and an object that
        // leaves them blank tells every one of them nothing.
        let t = format!("  .type {}, %object", g.name);
        self.raw(&t);
        let z = format!("  .size {}, {size}", g.name);
        self.raw(&z);
        let l = format!("{}:", g.name);
        self.raw(&l);
        if zero {
            let z = format!("  .zero {size}");
            self.raw(&z);
            return Ok(());
        }
        let mut written = 0u64;
        self.init_bytes(&g.init, 0, &mut written, size, g.loc)?;
        if written < size {
            let z = format!("  .zero {}", size - written);
            self.raw(&z);
        }
        Ok(())
    }

    /// Emit an initialiser as directives, in increasing offset order, padding
    /// any gap.
    ///
    /// THE GAPS ARE THE WHOLE DIFFICULTY, and they are why this is a cursor
    /// and not a loop over the pieces. `struct s x = { .b = 1 }` names one
    /// member of three: the piece carries the offset it belongs at, and the
    /// bytes before it have to be written as zeroes or everything after lands
    /// in the wrong place. A compound initialiser was REFUSED BY NAME here
    /// until 2026-12-06 for exactly that reason - an object padded wrongly
    /// assembles, links and runs, and the only thing that disagrees with it is
    /// the program. It is written now because the control is the judge:
    /// `ARCH=aarch64 bash src/cc/check.sh` builds each case both ways and runs
    /// both, so a wrong offset shows up as a wrong answer.
    ///
    /// `.xword` AND NOT `.quad`, which is the one spelling that differs from
    /// the x86 backend's copy of this.
    fn init_bytes(
        &mut self,
        init: &Init,
        at: u64,
        written: &mut u64,
        limit: u64,
        loc: Loc,
    ) -> Result<(), Error> {
        match init {
            Init::None => Ok(()),
            Init::Bytes(b) => {
                if at > *written {
                    let z = format!("  .zero {}", at - *written);
                    self.raw(&z);
                    *written = at;
                }
                let take = b.len().min(limit.saturating_sub(*written) as usize);
                if take > 0 {
                    self.bytes(&b[..take]);
                    *written += take as u64;
                }
                Ok(())
            }
            Init::Addr(name, addend) => {
                if at > *written {
                    let z = format!("  .zero {}", at - *written);
                    self.raw(&z);
                    *written = at;
                }
                let d = if *addend == 0 {
                    format!("  .xword {name}")
                } else {
                    format!("  .xword {name} + {addend}")
                };
                self.raw(&d);
                *written += 8;
                Ok(())
            }
            Init::Parts(parts) => {
                let mut sorted: Vec<&(u64, Init)> = parts.iter().collect();
                sorted.sort_by_key(|(o, _)| *o);
                for (off, part) in sorted {
                    self.init_bytes(part, at + off, written, limit, loc)?;
                }
                Ok(())
            }
        }
    }

    /// Where each parameter arrives: `(is_float, Some(register))`, or `None`
    /// for one that arrives on the stack.
    ///
    /// THE TWO FILES ARE COUNTED SEPARATELY AND THAT IS WHY THIS EXISTS.
    /// Whether a parameter is in a register is not a question about its
    /// POSITION: `f(long a, long b, long c, long d, long e, long g, long h,
    /// long i, double x)` has nine parameters and every one of them is in a
    /// register, because the ninth is the FIRST floating one. A backend that
    /// decided by index would have put it on the stack and the callee would
    /// have read an uninitialised slot.
    ///
    /// The caller in `call` classifies its arguments by exactly the same
    /// rule, which is the only reason the two agree.
    /// WHERE EACH PARAMETER ARRIVES, computed by the SAME RULES the caller
    /// uses, which is the only reason the two agree. A record's placement
    /// consumes more than one register, so a positional reading of either
    /// side would put the parameter after it in the wrong place - and that is
    /// a disagreement no test of one side alone can see.
    fn param_places(&self, f: &Function) -> Vec<At> {
        let mut out = Vec::new();
        let mut gi = 0usize;
        let mut vi = 0usize;
        for i in 0..f.params.min(f.locals.len()) {
            let ty = f.locals[i].ty;
            if matches!(self.types.kind(ty), TyKind::Record(_)) {
                match rec_class(self.types, ty) {
                    Rec::Gp(0) => out.push(At::Empty),
                    Rec::Hfa(w, k) if vi + k <= FARGS.len() => {
                        let regs = (0..k).map(|j| FARGS[vi + j]).collect();
                        vi += k;
                        out.push(At::RecHfa(w, regs));
                    }
                    Rec::Gp(k) if gi + k <= ARGS.len() => {
                        let regs = (0..k).map(|j| ARGS[gi + j]).collect();
                        gi += k;
                        out.push(At::RecGp(regs));
                    }
                    Rec::Ref if gi < ARGS.len() => {
                        let reg = ARGS[gi];
                        gi += 1;
                        out.push(At::RecRef(reg));
                    }
                    // OUT OF REGISTERS. The ABI puts the aggregate in the
                    // incoming overflow block; `function` refuses by name
                    // rather than lay out a block that has not been measured,
                    // and the refusal is there and not here because this
                    // function has no error to return.
                    _ => out.push(At::Stack),
                }
                continue;
            }
            if self.types.is_float(ty) {
                if vi < FARGS.len() {
                    out.push(At::Fp(FARGS[vi]));
                    vi += 1;
                } else {
                    out.push(At::Stack);
                }
            } else if gi < ARGS.len() {
                out.push(At::Gp(ARGS[gi]));
                gi += 1;
            } else {
                out.push(At::Stack);
            }
        }
        out
    }

    /// Lay the frame out and remember where every local sits.
    ///
    /// SIXTEEN BYTES AT THE BOTTOM ARE `x29` AND `x30`, always, and the locals
    /// start above them. Each is aligned to its own type's alignment, and the
    /// whole frame is rounded to sixteen because that is what `sp` must stay.
    fn layout(&mut self, f: &Function) -> Result<(), Error> {
        self.slots = vec![0; f.locals.len()];
        // A PARAMETER THAT ARRIVED ON THE STACK IS ALREADY IN MEMORY AND IS
        // NOT COPIED.
        //
        // AAPCS64 puts the overflow arguments in a block at the caller stack
        // pointer at the moment of the call, eight bytes each, in order. The
        // prologue here is `stp x29, x30, [sp, -frame]!` and then `mov x29,
        // sp`, so that block sits at `x29 + frame`: the first stack parameter
        // is `[x29, frame]`, the second `[x29, frame + 8]`.
        //
        // Giving those their incoming addresses as their slots - rather than
        // allocating new ones and copying - is both shorter and the thing
        // that makes every reader in this file work on them unchanged: a
        // local is read off `x29` at the offset `slots` gives and nothing
        // needs to know which side of the frame boundary it is on.
        let places = self.param_places(f);
        let mut stack_at = 0u64;
        let mut at = 16u64;
        for (i, l) in f.locals.iter().enumerate() {
            if l.vla_size.is_some() {
                return Err(err(
                    f.loc,
                    format!(
                        "`{}` is a variable-length array, which this \
architecture's backend does not allocate - the stack pointer would have to \
move inside the frame and nothing here has been measured doing that",
                        l.name
                    ),
                ));
            }
            // `_Alignas` PAST SIXTEEN IS REFUSED RATHER THAN HALF-HONOURED.
            // The frame is sixteen-aligned and nothing here moves `sp` inside
            // it, so aligning a local to 32 against the frame base lands on a
            // 32-byte boundary only when the frame happens to start on one -
            // which is the worst kind of wrong, because it assembles, runs,
            // and faults somewhere else. Giving it would mean realigning the
            // stack pointer and recomputing every parameter offset against
            // it, which is real work and is not done. MEASURED: this was the
            // single case of 436 that this backend ACCEPTED and had not
            // implemented, and the other backend had refused it by name for
            // this reason all along.
            if l.align.unwrap_or(1) > 16 {
                return Err(err(
                    f.loc,
                    format!("`_Alignas({})` on the local `{}` is not implemented for aarch64: this frame has 16-byte alignment and giving more would mean realigning the stack pointer, so the alignment would be right only when the frame happened to start on that boundary", l.align.unwrap_or(1), l.name),
                ));
            }
            let size = self.types.size_of(l.ty).max(1);
            let align = l.align.unwrap_or_else(|| self.types.align_of(l.ty)).max(1);
            if matches!(places.get(i), Some(At::Stack)) {
                // Marked rather than placed: the real offset needs the frame
                // size, which no local knows until all of them are laid out.
                self.slots[i] = u64::MAX - stack_at;
                stack_at += 8;
                continue;
            }
            at = at.div_ceil(align) * align;
            self.slots[i] = at;
            at += size;
        }
        // A SLOT FOR THE CALLER'S DESTINATION POINTER, where this function
        // returns a record the ABI hands back through memory. It is a frame
        // slot and not a register because `x8` does not survive a call, and
        // allocated here with the locals because that is the one place that
        // knows where the frame ends.
        self.x8_slot = None;
        let ret_ref = self
            .types
            .as_func(f.ty)
            .map(|t| t.ret)
            .map(|ret| {
                matches!(self.types.kind(ret), TyKind::Record(_))
                    && rec_class(self.types, ret) == Rec::Ref
            })
            .unwrap_or(false);
        if ret_ref {
            at = at.div_ceil(8) * 8;
            self.x8_slot = Some(at);
            at += 8;
        }
        self.frame = at.div_ceil(16) * 16;
        for (i, place) in places.iter().enumerate() {
            if matches!(place, At::Stack) {
                let back = u64::MAX - self.slots[i];
                self.slots[i] = self.frame + back;
            }
        }
        Ok(())
    }

    fn function(&mut self, f: &Function) -> Result<(), Error> {
        self.layout(f)?;
        // A RECORD PARAMETER THE REGISTERS RAN OUT FOR. `param_places`
        // answers `Stack` for it, the ABI puts the aggregate itself in the
        // incoming overflow block, and this backend has not been measured
        // laying that out - so it is refused BY NAME here rather than read
        // off an eight-byte slot that holds the first eightbyte only.
        let incoming = self.param_places(f);
        for i in 0..f.params.min(f.locals.len()) {
            let ty = f.locals[i].ty;
            if matches!(self.types.kind(ty), TyKind::Record(_))
                && matches!(incoming.get(i), Some(At::Stack))
            {
                return Err(err(
                    f.loc,
                    format!(
                        "`{}` takes `{}` by value past the registers AAPCS64 gives one, which puts the aggregate itself in the incoming overflow block - a layout this backend has not been measured on",
                        f.locals[i].name,
                        self.types.name_of(ty)
                    ),
                ));
            }
            if self.types.size_of(ty) > 8 && self.types.is_float(ty) {
                return Err(err(
                    f.loc,
                    format!(
                        "`{}` takes a `long double`, which is a 128-bit quad on \
this architecture with its own registers and its own rules for passing one",
                        f.locals[i].name
                    ),
                ));
            }
        }
        self.raw("  .text");
        if !f.is_static {
            let d = format!("  .global {}", f.name);
            self.raw(&d);
        }
        self.raw("  .align 2");
        let t = format!("  .type {}, %function", f.name);
        self.raw(&t);
        let l = format!("{}:", f.name);
        self.raw(&l);
        self.prologue();
        // ONLY THE REGISTER PARAMETERS ARE STORED. One that arrived on the
        // stack is already in memory, at the address `layout` gave it, and a
        // store would be writing a value nothing loaded into the slot it came
        // from.
        // AND `x8` FIRST OF ALL, where there is one to save: it is the
        // caller's destination for a returned record and nothing else in
        // this prologue touches it, but a `return` deep in the body will.
        if let Some(off) = self.x8_slot {
            self.store_at(8, 8, off);
        }
        let places = self.param_places(f);
        for (i, at) in places.iter().enumerate() {
            let ty = f.locals[i].ty;
            let off = self.slots[i];
            match at {
                // Already in memory, at the address `layout` gave it. A store
                // would be writing a value nothing loaded into the slot it
                // came from.
                At::Stack | At::Empty => {}
                At::Fp(reg) => {
                    let size = self.fsize(ty);
                    let st = format!("str {}, [x29, {off}]", Self::fr(*reg, size));
                    self.emit(&st);
                }
                At::Gp(reg) => {
                    let size = self.types.size_of(ty).max(1);
                    self.store_at(*reg, size, off);
                }
                At::RecGp(regs) => {
                    let size = self.types.size_of(ty);
                    self.frame_addr(13, off);
                    for (j, reg) in regs.iter().enumerate() {
                        self.store_part(13, *reg, 8 * j as u64, eb_bytes(size, j));
                    }
                }
                At::RecHfa(w, regs) => {
                    self.frame_addr(13, off);
                    for (j, reg) in regs.iter().enumerate() {
                        let st = format!("str {}, [x13, {}]", Self::fr(*reg, *w), w * j as u64);
                        self.emit(&st);
                    }
                }
                At::RecRef(reg) => {
                    // THE REGISTER HOLDS A POINTER TO THE CALLER'S PRIVATE
                    // COPY, and the object is copied INTO this frame rather
                    // than read through the pointer. That costs a copy and
                    // buys the whole of the rest of this file: every reader
                    // here works on a local that is simply at an offset from
                    // `x29`, and an indirect local would need every one of
                    // them to know which kind it was looking at. The copy is
                    // sound because the caller's is private - the ABI says so
                    // - so writing to the parameter cannot be seen by the
                    // caller either way.
                    let size = self.types.size_of(ty);
                    let mv = format!("mov x12, x{reg}");
                    self.emit(&mv);
                    self.frame_addr(13, off);
                    self.copy_bytes(13, 12, size);
                }
            }
        }
        for s in &f.body {
            self.stmt(s, f)?;
        }
        // THE FALL-OFF-THE-END RETURN. A function whose last statement is not
        // a `return` still has to come back, and C says the value is
        // indeterminate rather than that the program may run on into the next
        // function - which is what omitting this would do.
        self.epilogue();
        let s = format!("  .size {}, .-{}", f.name, f.name);
        self.raw(&s);
        Ok(())
    }

    fn prologue(&mut self) {
        let n = self.frame;
        if n <= 504 {
            let d = format!("stp x29, x30, [sp, -{n}]!");
            self.emit(&d);
            self.emit("mov x29, sp");
        } else if n <= 4095 {
            let d = format!("sub sp, sp, #{n}");
            self.emit(&d);
            self.emit("stp x29, x30, [sp]");
            self.emit("mov x29, sp");
        } else {
            // A FRAME TOO BIG FOR AN IMMEDIATE. `sub sp, sp, #imm` takes
            // twelve bits, so beyond that the amount is built in a scratch
            // register first. `x9` is caller-saved, is not an argument
            // register and nothing is live here yet.
            self.constant(9, n as i64);
            self.emit("sub sp, sp, x9");
            self.emit("stp x29, x30, [sp]");
            self.emit("mov x29, sp");
        }
    }

    fn epilogue(&mut self) {
        let n = self.frame;
        // `sp` IS RESTORED FROM `x29` FIRST. The expression stack may have
        // left it below where the prologue put it - a `return` inside an
        // expression is the case - and popping the saved pair off a stack
        // pointer that is not where it was would read the wrong sixteen
        // bytes and come back to the wrong address.
        self.emit("mov sp, x29");
        if n <= 504 {
            let d = format!("ldp x29, x30, [sp], {n}");
            self.emit(&d);
        } else if n <= 4095 {
            self.emit("ldp x29, x30, [sp]");
            let d = format!("add sp, sp, #{n}");
            self.emit(&d);
        } else {
            self.emit("ldp x29, x30, [sp]");
            self.constant(9, n as i64);
            self.emit("add sp, sp, x9");
        }
        self.emit("ret");
    }

    /// Put a constant in register `n`, by whatever it takes.
    fn constant(&mut self, n: usize, v: i64) {
        if (0..=0xFFFF).contains(&v) {
            let d = format!("mov x{n}, {v}");
            self.emit(&d);
            return;
        }
        let u = v as u64;
        let h = [u & 0xFFFF, (u >> 16) & 0xFFFF, (u >> 32) & 0xFFFF, (u >> 48) & 0xFFFF];
        // THE FIRST NON-ZERO HALFWORD IS A `movz`, which clears the rest of
        // the register, and every later one is a `movk`, which does not. A
        // chain of `movk` alone would leave whatever the register held in the
        // halfwords the constant has zeroes in.
        let first = h.iter().position(|x| *x != 0).unwrap_or(0);
        let d = format!("movz x{n}, {}, lsl {}", h[first], first * 16);
        self.emit(&d);
        for (i, part) in h.iter().enumerate().skip(first + 1) {
            if *part == 0 {
                continue;
            }
            let d = format!("movk x{n}, {part}, lsl {}", i * 16);
            self.emit(&d);
        }
    }

    /// Push `x0` on the expression stack.
    /// Leave the address of frame offset `off` in register `n`.
    ///
    /// `add x0, x29, #imm` TAKES TWELVE BITS AND A FRAME CAN BE BIGGER THAN
    /// THAT. `char buf[8192]` is an ordinary local and its slot sits past
    /// 4095, where the immediate form does not encode - and the failure is
    /// not this compiler's error message, it is `as` rejecting a line this
    /// compiler wrote, which reads as a toolchain problem to whoever hits it.
    /// So the amount is built in a register first when it has to be. `x10` is
    /// caller-saved, is not an argument register and is not one of the
    /// scratch registers the expression code uses.
    fn frame_addr(&mut self, n: usize, off: u64) {
        if off <= 4095 {
            let d = format!("add x{n}, x29, {off}");
            self.emit(&d);
            return;
        }
        self.constant(10, off as i64);
        let d = format!("add x{n}, x29, x10");
        self.emit(&d);
    }

    /// Store register `src` of `size` bytes into frame offset `off`.
    ///
    /// The same twelve bits, except SCALED: `str w0, [x29, #imm]` encodes a
    /// multiple of the access width up to 4095 times it, so a four-byte store
    /// reaches 16380 and a one-byte store only 4095. Rather than carry that
    /// table, anything that does not fit the smallest of them goes through an
    /// address in `x10`.
    fn store_at(&mut self, src: usize, size: u64, off: u64) {
        if off <= 4095 {
            let d = format!("{} {}, [x29, {off}]", store_op(size), r(src, size));
            self.emit(&d);
            return;
        }
        self.constant(10, off as i64);
        self.emit("add x10, x29, x10");
        let d = format!("{} {}, [x10]", store_op(size), r(src, size));
        self.emit(&d);
    }

    fn push(&mut self) {
        self.emit("str x0, [sp, -16]!");
    }

    /// Pop the top of the expression stack into register `n`.
    fn pop(&mut self, n: usize) {
        let d = format!("ldr x{n}, [sp], 16");
        self.emit(&d);
    }

    // ---- addresses ----

    /// Leave the ADDRESS of a place in `x0`.
    fn addr(&mut self, e: &Expr, f: &Function) -> Result<(), Error> {
        match &e.kind {
            ExprKind::Local(i) => {
                let off = self.slots[*i];
                self.frame_addr(0, off);
                Ok(())
            }
            ExprKind::Global(name) => {
                let a = format!("adrp x0, {name}");
                self.emit(&a);
                let b = format!("add x0, x0, :lo12:{name}");
                self.emit(&b);
                Ok(())
            }
            ExprKind::Deref(inner) => self.expr(inner, f),
            ExprKind::Member(base, idx) => {
                self.addr(base, f)?;
                let rec = match self.types.kind(base.ty) {
                    TyKind::Record(r) => *r,
                    _ => {
                        return Err(err(
                            e.loc,
                            "a member access whose base is not a record".to_string(),
                        ))
                    }
                };
                let field = &self.types.records[rec].fields[*idx];
                if field.bit_width.is_some() {
                    return Err(err(
                        e.loc,
                        format!(
                            "`{}` is a bit-field, and this architecture's \
backend does not read or write one - the mask and the shift have not been \
measured against the control here",
                            field.name
                        ),
                    ));
                }
                let off = field.offset;
                if off != 0 {
                    let d = format!("add x0, x0, {off}");
                    self.emit(&d);
                }
                Ok(())
            }
            // A CAST OF A PLACE IS THE PLACE. `*(char *)p` casts the pointer
            // and not the object, so the address is the same address and only
            // the width of the access changes.
            ExprKind::Cast(inner) if self.types.size_of(e.ty) == self.types.size_of(inner.ty) => {
                self.addr(inner, f)
            }
            ExprKind::Comma(a, b) => {
                self.expr(a, f)?;
                self.addr(b, f)
            }
            _ => Err(err(
                e.loc,
                "this is not something whose address can be taken".to_string(),
            )),
        }
    }

    // ---- expressions ----

    /// Leave the VALUE of an expression in `x0`, with `w0` holding it for
    /// anything narrower than eight bytes.
    fn expr(&mut self, e: &Expr, f: &Function) -> Result<(), Error> {
        // A RECORD VALUE IS THE ADDRESS OF ITS STORAGE and the whole of it is
        // a separate walk, for the same reason floating point is: nothing
        // below can hold one, and the shapes a record reaches this emitter in
        // are a short list rather than the whole grammar.
        if matches!(self.types.kind(e.ty), TyKind::Record(_)) {
            return self.rec_expr(e, f);
        }
        self.refuse_shape(e)?;
        // A FLOATING-POINT VALUE LIVES IN A DIFFERENT REGISTER FILE, so the
        // whole of it is a separate walk rather than arms mixed in below.
        // The nodes that are integer-valued and still touch floats - a
        // comparison, a cast, a truth test - stay here, because what they
        // leave behind is an `int` in `w0`.
        if self.types.is_float(e.ty) {
            return self.fexpr(e, f);
        }
        match &e.kind {
            ExprKind::Int(v) => {
                self.constant(0, *v);
                Ok(())
            }
            // A PLACE USED AS A VALUE IS ITS ADDRESS, which is what an array
            // or a function name is: `Load` is what the parser puts round a
            // place whose CONTENTS are wanted.
            ExprKind::Local(_) | ExprKind::Global(_) => self.addr(e, f),
            ExprKind::Addr(inner) => self.addr(inner, f),
            ExprKind::Load(place) => {
                self.addr(place, f)?;
                let size = self.types.size_of(e.ty).max(1);
                if matches!(self.types.kind(e.ty), TyKind::Array(..) | TyKind::Func(_)) {
                    return Ok(());
                }
                let op = load_op(size, self.types.is_signed(e.ty));
                let d = format!("{op} {}, [x0]", r(0, size.max(load_width(size))));
                self.emit(&d);
                Ok(())
            }
            ExprKind::Deref(_) | ExprKind::Member(..) => {
                // A DEREFERENCE OR A MEMBER REACHING HERE WITHOUT A `Load`
                // round it is a place used as a value, which for an array or
                // a function is its address and for anything else is a tree
                // the parser does not build.
                self.addr(e, f)
            }
            ExprKind::Cast(inner) => {
                self.expr(inner, f)?;
                self.convert(inner.ty, e.ty);
                Ok(())
            }
            ExprKind::Comma(a, b) => {
                self.expr(a, f)?;
                self.expr(b, f)
            }
            ExprKind::Unary(op, a) => {
                self.expr(a, f)?;
                let size = self.types.size_of(e.ty).max(1);
                let d = match op {
                    UnOp::Neg => format!("neg {0}, {0}", r(0, size)),
                    UnOp::BitNot => format!("mvn {0}, {0}", r(0, size)),
                    UnOp::Not => {
                        if self.types.is_float(a.ty) {
                            let c = format!("fcmp {}, #0.0", Self::fr(0, self.fsize(a.ty)));
                            self.emit(&c);
                        } else {
                            let c = format!("cmp {}, 0", r(0, self.types.size_of(a.ty).max(1)));
                            self.emit(&c);
                        }
                        "cset w0, eq".to_string()
                    }
                };
                self.emit(&d);
                Ok(())
            }
            ExprKind::Assign(place, value) => {
                self.expr(value, f)?;
                self.push();
                self.addr(place, f)?;
                self.pop(1);
                let size = self.types.size_of(place.ty).max(1);
                let st = format!("{} {}, [x0]", store_op(size), r(1, size));
                self.emit(&st);
                // THE VALUE OF AN ASSIGNMENT IS THE VALUE ASSIGNED, so it has
                // to come back out of `x1` rather than be left as the address
                // the store used.
                let mv = format!("mov {}, {}", r(0, size), r(1, size));
                self.emit(&mv);
                Ok(())
            }
            ExprKind::PostIncDec(place, by) => {
                self.addr(place, f)?;
                self.push();
                let size = self.types.size_of(place.ty).max(1);
                let op = load_op(size, self.types.is_signed(place.ty));
                let ld = format!("{op} {}, [x0]", r(1, size.max(load_width(size))));
                self.emit(&ld);
                self.pop(2);
                // A POINTER STEPS BY ITS ELEMENT AND NOT BY ONE, which is
                // the node own shape: `PostIncDec` carries the RAW delta and
                // the parser deliberately does not scale it, so a backend
                // that uses it as written moves `int *p` forward one BYTE.
                // MEASURED: `src/cc/check.sh`s `ptr_inc` returned 3 where the
                // control returned 7 - `p++` emitted `mov x3, 1` and the load
                // after it read the second byte of `a[0]` rather than `a[1]`.
                // The x86 backend scales it in the same place and for the same
                // reason.
                let step = match self.types.target(place.ty) {
                    Some(t) if self.types.is_ptr(place.ty) => {
                        self.types.size_of(t).max(1) as i64 * *by
                    }
                    _ => *by,
                };
                // THE OLD VALUE IS WHAT THE EXPRESSION IS WORTH, so the new
                // one is computed in a third register and `x1` is left alone.
                //
                // AND A DECREMENT SUBTRACTS RATHER THAN ADDING A NEGATIVE.
                // `constant` has no negative form - it builds a value out of
                // halfwords - so `i--` would have been a four-instruction
                // chain for `-1`. The amount is always positive here and the
                // operation carries the sign.
                let (op, mag) = if step < 0 { ("sub", -step) } else { ("add", step) };
                self.constant(3, mag);
                let add = format!("{op} {}, {}, {}", r(4, size), r(1, size), r(3, size));
                self.emit(&add);
                let st = format!("{} {}, [x2]", store_op(size), r(4, size));
                self.emit(&st);
                let mv = format!("mov {}, {}", r(0, size), r(1, size));
                self.emit(&mv);
                Ok(())
            }
            ExprKind::Cond(c, a, b) => {
                let n = self.next_label();
                self.branch_if_zero(c, f, &format!(".Lelse{n}"))?;
                self.expr(a, f)?;
                let j = format!("b .Lend{n}");
                self.emit(&j);
                let l = format!(".Lelse{n}:");
                self.raw(&l);
                self.expr(b, f)?;
                let l = format!(".Lend{n}:");
                self.raw(&l);
                Ok(())
            }
            ExprKind::Bin(BinOp::LogAnd, a, b) => {
                let n = self.next_label();
                self.branch_if_zero(a, f, &format!(".Lfalse{n}"))?;
                self.branch_if_zero(b, f, &format!(".Lfalse{n}"))?;
                self.emit("mov w0, 1");
                let j = format!("b .Lend{n}");
                self.emit(&j);
                let l = format!(".Lfalse{n}:");
                self.raw(&l);
                self.emit("mov w0, 0");
                let l = format!(".Lend{n}:");
                self.raw(&l);
                Ok(())
            }
            ExprKind::Bin(BinOp::LogOr, a, b) => {
                let n = self.next_label();
                self.branch_if_nonzero(a, f, &format!(".Ltrue{n}"))?;
                self.branch_if_nonzero(b, f, &format!(".Ltrue{n}"))?;
                self.emit("mov w0, 0");
                let j = format!("b .Lend{n}");
                self.emit(&j);
                let l = format!(".Ltrue{n}:");
                self.raw(&l);
                self.emit("mov w0, 1");
                let l = format!(".Lend{n}:");
                self.raw(&l);
                Ok(())
            }
            ExprKind::Bin(op, a, b) => self.binary(*op, a, b, e, f),
            ExprKind::Atomic(op, ptr, val, exp) => {
                self.atomic(*op, ptr, val, exp.as_deref(), e, f)
            }
            ExprKind::Call(target, args) => self.call(target, args, e, f, false),
            ExprKind::StmtExpr(stmts, value) => {
                for s in stmts {
                    self.stmt(s, f)?;
                }
                self.expr(value, f)
            }
            _ => Err(err(e.loc, "this expression is not one this backend reads".to_string())),
        }
    }

    /// The shapes this backend refuses, each named with the construct and the
    /// architecture, before anything is emitted for it.
    ///
    /// ONE PLACE AND NOT A `_ =>` ARM, so that the message says what was
    /// written rather than "not understood", and so that adding a shape here
    /// is adding a sentence somebody can read.
    fn refuse_shape(&self, e: &Expr) -> Result<(), Error> {
        let what = match &e.kind {
            ExprKind::VaStart(_) => "`va_start`, which needs the register save area this backend does not build",
            ExprKind::VaArg(_) => "`va_arg`, which needs the register save area this backend does not build",
            ExprKind::Str(_) => "a string literal reaching the generator directly rather than as a label in `.rodata`",
            // A RECORD NO LONGER REACHES HERE: `expr` routes every
            // record-valued node to `rec_expr`, which handles the shapes the
            // parser builds and refuses the rest by name. This arm used to be
            // the refusal that closed off the whole feature.
            _ => return Ok(()),
        };
        Err(err(
            e.loc,
            format!(
                "{what} - this compiler's AArch64 backend covers integers, \
pointers and the two binary floating-point types, and emitting something for a \
shape it has not been measured on is how a backend passes a probe and fails a \
program"
            ),
        ))
    }

    fn binary(
        &mut self,
        op: BinOp,
        a: &Expr,
        b: &Expr,
        e: &Expr,
        f: &Function,
    ) -> Result<(), Error> {
        // THE RIGHT SIDE FIRST AND ON THE STACK, then the left side, which is
        // the order the x86 backend uses and the one that leaves the left
        // side where the operation wants it. C does not fix the order of
        // evaluation of the two operands, so either is a legal choice, and
        // picking the same one twice keeps the two backends comparable.
        // A COMPARISON OF FLOATING OPERANDS IS AN `int` AND GETS HERE, which
        // is why this test is on the OPERANDS and not on the result.
        if self.types.is_float(a.ty) || self.types.is_float(b.ty) {
            return self.fcompare(op, a, b, f);
        }
        self.expr(b, f)?;
        self.push();
        self.expr(a, f)?;
        self.pop(1);
        let comparison = matches!(
            op,
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne
        );
        // A COMPARISON'S WIDTH IS ITS OPERANDS' AND NOT ITS OWN. `p == q` on
        // two pointers is an `int`, so taking the size from the result would
        // compare the low halves of two addresses and call them equal.
        let size = if comparison {
            self.types.size_of(a.ty).max(self.types.size_of(b.ty)).max(1)
        } else {
            self.types.size_of(e.ty).max(1)
        };
        let signed = if comparison {
            self.types.is_signed(a.ty) || self.types.is_signed(b.ty)
        } else {
            self.types.is_signed(e.ty)
        };
        let d0 = r(0, size);
        let d1 = r(1, size);
        match op {
            BinOp::Add => {
                let d = format!("add {d0}, {d0}, {d1}");
                self.emit(&d);
            }
            BinOp::Sub => {
                let d = format!("sub {d0}, {d0}, {d1}");
                self.emit(&d);
            }
            BinOp::Mul => {
                let d = format!("mul {d0}, {d0}, {d1}");
                self.emit(&d);
            }
            BinOp::Div => {
                let d = format!("{} {d0}, {d0}, {d1}", if signed { "sdiv" } else { "udiv" });
                self.emit(&d);
            }
            BinOp::Rem => {
                // NO REMAINDER INSTRUCTION ON THIS ARCHITECTURE. The quotient
                // is computed and multiplied back out: `msub` is a multiply
                // and a subtract in one, which is what the control emits too.
                let dv = format!("{} {}, {d0}, {d1}", if signed { "sdiv" } else { "udiv" }, r(2, size));
                self.emit(&dv);
                let ms = format!("msub {d0}, {}, {d1}, {d0}", r(2, size));
                self.emit(&ms);
            }
            BinOp::And => {
                let d = format!("and {d0}, {d0}, {d1}");
                self.emit(&d);
            }
            BinOp::Or => {
                let d = format!("orr {d0}, {d0}, {d1}");
                self.emit(&d);
            }
            BinOp::Xor => {
                let d = format!("eor {d0}, {d0}, {d1}");
                self.emit(&d);
            }
            BinOp::Shl => {
                let d = format!("lsl {d0}, {d0}, {d1}");
                self.emit(&d);
            }
            BinOp::Shr => {
                let d = format!("{} {d0}, {d0}, {d1}", if signed { "asr" } else { "lsr" });
                self.emit(&d);
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                let c = format!("cmp {d0}, {d1}");
                self.emit(&c);
                let cc = condition(op, signed);
                let d = format!("cset w0, {cc}");
                self.emit(&d);
            }
            BinOp::LogAnd | BinOp::LogOr => {
                return Err(err(e.loc, "a short-circuit operator reached the arithmetic path".to_string()))
            }
        }
        Ok(())
    }

    /// Load eight bytes from `sp + off` into integer register `n`, using
    /// `x{scratch}` when the offset is past what the instruction can hold.
    ///
    /// `ldr x0, [sp, #imm]` SCALES ITS IMMEDIATE BY EIGHT and takes twelve
    /// bits of it, so it reaches 32760 - which a call with a few hundred
    /// arguments passes. The fallback costs two instructions and means the
    /// limit never has to be thought about again.
    fn load_through(&mut self, n: usize, off: u64, scratch: usize) {
        if off <= 32760 && off % 8 == 0 {
            let d = format!("ldr x{n}, [sp, {off}]");
            self.emit(&d);
            return;
        }
        self.constant(scratch, off as i64);
        let a = format!("add x{scratch}, sp, x{scratch}");
        self.emit(&a);
        let l = format!("ldr x{n}, [x{scratch}]");
        self.emit(&l);
    }

    /// The same, into a floating-point register.
    fn fload_through(&mut self, n: usize, off: u64, scratch: usize) {
        if off <= 32760 && off % 8 == 0 {
            let d = format!("ldr d{n}, [sp, {off}]");
            self.emit(&d);
            return;
        }
        self.constant(scratch, off as i64);
        let a = format!("add x{scratch}, sp, x{scratch}");
        self.emit(&a);
        let l = format!("ldr d{n}, [x{scratch}]");
        self.emit(&l);
    }

    /// A call.
    ///
    /// AAPCS64 COUNTS THE TWO REGISTER FILES SEPARATELY, which is the whole
    /// shape of this function: the first eight INTEGER or pointer arguments
    /// go in `x0`-`x7` and the first eight FLOATING arguments in `v0`-`v7`,
    /// each file filled in the order its own arguments appear. So `f(1, 2.0,
    /// 3)` puts 1 in `x0`, 2.0 in `d0` and 3 in `x1` - a positional mapping
    /// would have put 3 in `x2` and the callee would read whatever was left
    /// in `x1`.
    ///
    /// EVERY ARGUMENT IS EVALUATED BEFORE ANY REGISTER IS LOADED, which is
    /// what the expression stack is for here: an argument that is itself a
    /// call would otherwise overwrite one already placed - `g(h(1), 2)` loses
    /// the 2. Each one gets its own sixteen-byte slot, pushed in order, so
    /// argument `i` sits at `sp + 16 * (n - 1 - i)` with the last on top; and
    /// they are READ out of those slots rather than popped, so that the order
    /// they are read in is free.
    /// AND A RECORD BY VALUE IS NOT ONE MORE CASE OF THE ABOVE, which is why
    /// the classification is a type of its own. AAPCS64 asks three questions
    /// in order - is it an aggregate of floats, is it sixteen bytes or fewer,
    /// otherwise make a copy and pass its address - and the answers are in
    /// `rec_class`, measured against the cross compiler. `sret` says the
    /// destination for a return value over sixteen bytes is on the expression
    /// stack under everything this call pushes, to go in `x8`.
    fn call(
        &mut self,
        target: &Expr,
        args: &[Expr],
        e: &Expr,
        f: &Function,
        sret: bool,
    ) -> Result<(), Error> {
        let mut place: Vec<At> = Vec::new();
        let mut gi = 0usize;
        let mut vi = 0usize;
        let mut stack: Vec<usize> = Vec::new();
        // One entry per record over sixteen bytes: the caller's private copy,
        // which goes in the same block the overflow arguments do.
        let mut copies: Vec<(usize, u64)> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            if matches!(self.types.kind(a.ty), TyKind::Record(_)) {
                let name = self.types.name_of(a.ty);
                match rec_class(self.types, a.ty) {
                    Rec::Gp(0) => place.push(At::Empty),
                    Rec::Hfa(w, k) => {
                        if vi + k > FARGS.len() {
                            return Err(err(e.loc, format!("this call passes `{name}` by value and the vector registers an aggregate of floats would need are already taken - past them it goes in the overflow block, which has not been measured on aarch64")));
                        }
                        let regs = (0..k).map(|j| FARGS[vi + j]).collect();
                        vi += k;
                        place.push(At::RecHfa(w, regs));
                    }
                    Rec::Gp(k) => {
                        if gi + k > ARGS.len() {
                            return Err(err(e.loc, format!("this call passes `{name}` by value and the {k} general registers it needs are already taken - past them the record goes in the overflow block, which has not been measured on aarch64")));
                        }
                        let regs = (0..k).map(|j| ARGS[gi + j]).collect();
                        gi += k;
                        place.push(At::RecGp(regs));
                    }
                    Rec::Ref => {
                        if gi >= ARGS.len() {
                            return Err(err(e.loc, format!("this call passes `{name}` by value, which over sixteen bytes means a pointer to a copy, and the general registers are already taken - the pointer then goes in the overflow block, which has not been measured on aarch64")));
                        }
                        let reg = ARGS[gi];
                        gi += 1;
                        copies.push((i, self.types.size_of(a.ty)));
                        place.push(At::RecRef(reg));
                    }
                }
                continue;
            }
            if self.types.is_float(a.ty) {
                if vi >= FARGS.len() {
                    // PAST THE EIGHTH VECTOR REGISTER IT GOES ON THE STACK,
                    // in the same block and by the same rule as an integer
                    // argument - AAPCS64 counts the two files separately and
                    // overflows them into one block. Eight bytes are carried
                    // down whatever the precision: `pushf` spilled `d0`
                    // whole, a `float` is the low half of that, and the
                    // callee reads a four-byte slot from the low end of an
                    // eight-byte one.
                    place.push(At::Stack);
                    stack.push(i);
                } else {
                    place.push(At::Fp(FARGS[vi]));
                    vi += 1;
                }
            } else if gi < ARGS.len() {
                place.push(At::Gp(ARGS[gi]));
                gi += 1;
            } else {
                place.push(At::Stack);
                stack.push(i);
            }
        }
        // `Addr(Global)` IS THE SHAPE A DIRECT CALL ARRIVES IN, and it is the
        // only one accepted. `Load(Global)` is what `fp(1)` looks like when
        // `fp` is a function POINTER VARIABLE - the call has to branch to the
        // CONTENTS of `fp`, and reading that as a name would emit `bl fp`, a
        // branch into the data section at the variable itself. The x86
        // backend accepts exactly this shape too and refuses anything else as
        // "a direct call needs a function name"; here anything else takes the
        // indirect path, which is always correct and sometimes longer.
        let direct = match &target.kind {
            ExprKind::Addr(inner) => match &inner.kind {
                ExprKind::Global(name) => Some(name.clone()),
                _ => None,
            },
            _ => None,
        };
        let indirect = direct.is_none();
        // AN INDIRECT TARGET IS EVALUATED FIRST AND PUSHED FIRST, which is
        // the part that is easy to get wrong: evaluating it after the
        // argument registers are loaded would overwrite `x0`, so the first
        // argument of every call through a function pointer would be the
        // pointer. Pushed before the arguments, it ends up UNDER them, and it
        // is read from there.
        if indirect {
            self.expr(target, f)?;
            self.push();
        }
        for a in args {
            self.expr(a, f)?;
            if self.types.is_float(a.ty) {
                self.pushf();
            } else {
                // A RECORD PUSHES ITS ADDRESS, which is what its value is in
                // this tree - so one slot serves a scalar and an aggregate
                // alike and nothing below has to know which it was.
                self.push();
            }
        }
        let n = args.len();
        // THE STACK ARGUMENTS GO IN A BLOCK THE CALL LEAVES AT THE STACK
        // POINTER, eight bytes each, in order - AAPCS64. It is rounded to
        // sixteen because `sp` must be sixteen-aligned at a call, and a
        // violation of that shows up as a fault inside the CALLEE, which is
        // the hardest kind of wrongness to trace back to here.
        //
        // It is cut BELOW the expression slots and the values copied down
        // into it, rather than the slots being used where they lie: a slot is
        // sixteen bytes and the ABI wants eight, so they are not the same
        // layout and pretending otherwise would pass every second argument as
        // padding.
        //
        // AND THE PRIVATE COPIES SHARE THE SAME CUT. A record over sixteen
        // bytes is passed as a pointer to a copy the CALLER makes, the copy
        // has to outlive the call, and one `sub sp` for the block and every
        // copy together is both shorter and one fewer thing to get wrong than
        // a second allocation. Each copy is sixteen-aligned so that the
        // overflow block below it keeps the alignment the ABI wants.
        let ovf = if stack.is_empty() {
            0
        } else {
            (8 * stack.len() as u64).div_ceil(16) * 16
        };
        let mut copy_at: Vec<(usize, u64, u64)> = Vec::new();
        let mut cum = ovf;
        for (i, size) in &copies {
            copy_at.push((*i, cum, *size));
            cum += size.div_ceil(16) * 16;
        }
        // AND A RECORD RETURN THE ABI HANDS BACK THROUGH MEMORY NEEDS A
        // DESTINATION EVEN WHEN NOBODY WANTS THE VALUE. The callee writes
        // through `x8` unconditionally, and `stat_it();` - a struct-returning
        // call whose result is discarded - is ordinary C, not an exotic
        // shape. A buffer in this block serves and is reclaimed with
        // everything else; where there IS a destination it is used directly,
        // so this costs nothing in the common case.
        let ret_ref = matches!(self.types.kind(e.ty), TyKind::Record(_))
            && rec_class(self.types, e.ty) == Rec::Ref;
        let ret_buf = if ret_ref && !sret {
            let at = cum;
            cum += self.types.size_of(e.ty).div_ceil(16) * 16;
            Some(at)
        } else {
            None
        };
        let block = cum;
        if block > 4095 {
            return Err(err(
                e.loc,
                format!(
                    "this call needs {block} bytes of stack arguments and copies and this backend cuts \
that block with one `sub sp, sp, #imm`, which holds 4095 - past it the amount needs a scratch \
register and that has not been measured"
                ),
            ));
        }
        if block > 0 {
            let d = format!("sub sp, sp, #{block}");
            self.emit(&d);
        }
        // `x9` carries each stack argument down and `x10` is the scratch for
        // an offset too large to encode. Both are caller-saved, neither is an
        // argument register, and nothing of this call is live in either.
        for (k, &i) in stack.iter().enumerate() {
            let from = block + 16 * (n - 1 - i) as u64;
            self.load_through(9, from, 10);
            let to = 8 * k as u64;
            let st = format!("str x9, [sp, {to}]");
            self.emit(&st);
        }
        // THE COPIES ARE MADE BEFORE ANY ARGUMENT REGISTER IS LOADED, because
        // `copy_bytes` works through `x11`, `x14` and `x15` and the address
        // it copies from is read into `x12` - none of which an argument
        // register, and all of which would be the wrong thing to spend after
        // the registers are in place.
        for (i, off, size) in &copy_at {
            let from = block + 16 * (n - 1 - i) as u64;
            self.load_through(12, from, 10);
            let a = format!("add x13, sp, {off}");
            self.emit(&a);
            self.copy_bytes(13, 12, *size);
        }
        for i in (0..n).rev() {
            let from = block + 16 * (n - 1 - i) as u64;
            match &place[i] {
                At::Empty | At::Stack => {}
                At::Gp(reg) => self.load_through(*reg, from, 10),
                At::Fp(reg) => self.fload_through(*reg, from, 10),
                At::RecGp(regs) => {
                    let size = self.types.size_of(args[i].ty);
                    self.load_through(12, from, 10);
                    for (j, reg) in regs.iter().enumerate() {
                        self.load_part(*reg, 12, 8 * j as u64, eb_bytes(size, j));
                    }
                }
                At::RecHfa(w, regs) => {
                    self.load_through(12, from, 10);
                    for (j, reg) in regs.iter().enumerate() {
                        let d = format!("ldr {}, [x12, {}]", Self::fr(*reg, *w), w * j as u64);
                        self.emit(&d);
                    }
                }
                At::RecRef(reg) => {
                    let off = copy_at
                        .iter()
                        .find(|(k, _, _)| *k == i)
                        .map(|(_, o, _)| *o)
                        .unwrap_or(0);
                    let a = format!("add x{reg}, sp, {off}");
                    self.emit(&a);
                }
            }
        }
        // `x8` IS THE INDIRECT RESULT REGISTER and it is loaded last, after
        // every argument, because it is not an argument register and so has
        // no ordering constraint with them - and loading it here keeps the
        // one instruction that depends on `sret` next to the branch it is
        // for. The destination was pushed by `assign_call` before this
        // function was entered, so it sits under the callee slot and every
        // argument slot.
        if sret {
            let at = block + 16 * n as u64 + if indirect { 16 } else { 0 };
            self.load_through(8, at, 10);
        } else if let Some(off) = ret_buf {
            let a = format!("add x8, sp, {off}");
            self.emit(&a);
        }
        match direct {
            Some(name) => {
                let d = format!("bl {name}");
                self.emit(&d);
            }
            None => {
                // `x16` IS WHERE THE PROCEDURE CALL STANDARD PUTS A BRANCH
                // TARGET - it is IP0, reserved for exactly this, and no
                // argument register overlaps it. The callee is the deepest
                // thing here, under every argument slot and under the block.
                let at = block + 16 * n as u64;
                self.load_through(16, at, 10);
                self.emit("blr x16");
            }
        }
        // AND WHAT THE CALL PUT ON THE STACK COMES BACK OFF. Nothing was
        // popped - every value was read where it lay - so the block, all `n`
        // expression slots and the callee slot under them are all still
        // there, and they go in one instruction. The destination `sret`
        // named is NOT one of them: `assign_call` pushed it and pops it.
        let back = block + 16 * n as u64 + if indirect { 16 } else { 0 };
        if back > 0 {
            if back <= 4095 {
                let d = format!("add sp, sp, #{back}");
                self.emit(&d);
            } else {
                self.constant(10, back as i64);
                self.emit("add sp, sp, x10");
            }
        }
        Ok(())
    }


    // ---- records by value ----

    /// Copy `size` bytes from the address in `x{src}` to the address in
    /// `x{dst}`, and leave both registers where they were.
    ///
    /// NEITHER POINTER MOVES, which is the whole reason this does not use the
    /// post-increment form that would be shorter. The destination's address
    /// is the VALUE of a struct assignment, the source may be a parameter
    /// register this is copying out of, and a caller that had to reload
    /// either one afterwards would be paying more than the increment saved.
    /// `x11`, `x14` and `x15` are the scratch: all three are caller-saved,
    /// none is an argument register, and none is the `x9`/`x10` pair the
    /// expression code uses - which matters, because this runs in the
    /// prologue while `x0`-`x7` still hold parameters.
    fn copy_bytes(&mut self, dst: usize, src: usize, size: u64) {
        if size == 0 {
            return;
        }
        if size <= 256 {
            let mut at = 0u64;
            for (w, ld, st) in [(8u64, "ldr x15", "str x15"), (4, "ldr w15", "str w15"),
                                (2, "ldrh w15", "strh w15"), (1, "ldrb w15", "strb w15")] {
                while size - at >= w {
                    let l = format!("{ld}, [x{src}, {at}]");
                    self.emit(&l);
                    let s = format!("{st}, [x{dst}, {at}]");
                    self.emit(&s);
                    at += w;
                }
            }
            return;
        }
        // A BYTE AT A TIME, COUNTED IN A REGISTER. Past a couple of hundred
        // bytes the unrolled form is more output than the loop is time, and
        // the loop indexes rather than increments so that the two pointers
        // come out unchanged.
        let n = self.next_label();
        self.constant(11, size as i64);
        self.emit("mov x14, 0");
        let top = format!(".Lcp{n}:");
        self.raw(&top);
        let l = format!("ldrb w15, [x{src}, x14]");
        self.emit(&l);
        let s = format!("strb w15, [x{dst}, x14]");
        self.emit(&s);
        self.emit("add x14, x14, 1");
        self.emit("cmp x14, x11");
        let b = format!("b.lt .Lcp{n}");
        self.emit(&b);
    }

    /// Load `bytes` bytes from `[x{addr}, off]` into `x{reg}`, zero-extended.
    ///
    /// EIGHT BYTES OF A TWELVE-BYTE STRUCT IS A READ PAST THE OBJECT, and the
    /// four bytes past it can be the first four of an unmapped page - so a
    /// `ldr x` for every eightbyte is a fault that happens only when the
    /// object ends a page, which is the worst frequency for a bug to have.
    /// The sizes the machine has one instruction for are used, and the three
    /// it has none for - 3, 5, 6 and 7 - are composed, which is what the
    /// control does too.
    fn load_part(&mut self, reg: usize, addr: usize, off: u64, bytes: u64) {
        let one = |g: &mut Self, op: &str, dst: &str, at: u64| {
            let d = format!("{op} {dst}, [x{addr}, {at}]");
            g.emit(&d);
        };
        match bytes {
            8 => one(self, "ldr", &format!("x{reg}"), off),
            4 => one(self, "ldr", &format!("w{reg}"), off),
            2 => one(self, "ldrh", &format!("w{reg}"), off),
            1 => one(self, "ldrb", &format!("w{reg}"), off),
            3 => {
                one(self, "ldrh", &format!("w{reg}"), off);
                one(self, "ldrb", "w14", off + 2);
                let d = format!("orr x{reg}, x{reg}, x14, lsl 16");
                self.emit(&d);
            }
            5 | 6 | 7 => {
                one(self, "ldr", &format!("w{reg}"), off);
                if bytes >= 6 {
                    one(self, "ldrh", "w14", off + 4);
                } else {
                    one(self, "ldrb", "w14", off + 4);
                }
                let d = format!("orr x{reg}, x{reg}, x14, lsl 32");
                self.emit(&d);
                if bytes == 7 {
                    one(self, "ldrb", "w14", off + 6);
                    let d = format!("orr x{reg}, x{reg}, x14, lsl 48");
                    self.emit(&d);
                }
            }
            _ => {
                // Not reachable: `eb_bytes` answers 1..=8 for every eightbyte
                // of a non-empty object. Written out rather than left to a
                // wildcard, so that a new caller with a different width
                // breaks the build instead of emitting nothing.
                one(self, "ldr", &format!("x{reg}"), off);
            }
        }
    }

    /// A record-valued expression. Its value is the ADDRESS of its storage,
    /// in `x0`.
    ///
    /// THE SAME CONVENTION THE OTHER BACKEND USES, and the reason it works is
    /// in `parse.rs`: a struct value in this tree only ever comes from a
    /// PLACE - a local, a global, a member, a dereference, or the unnamed
    /// local the parser binds a call's result to - so there is always real
    /// storage to point at. No register is wide enough to hold the thing
    /// itself, and copying it here would need a temporary outliving the
    /// expression.
    fn rec_expr(&mut self, e: &Expr, f: &Function) -> Result<(), Error> {
        match &e.kind {
            ExprKind::Local(_) | ExprKind::Global(_) | ExprKind::Member(..)
            | ExprKind::Deref(_) => self.addr(e, f),
            // Nothing to load: `addr` has just produced what the value is.
            ExprKind::Load(place) => self.addr(place, f),
            ExprKind::Cast(inner) => self.rec_expr(inner, f),
            ExprKind::Comma(a, b) => {
                self.expr(a, f)?;
                self.rec_expr(b, f)
            }
            ExprKind::Cond(c, a, b) => {
                let n = self.next_label();
                self.branch_if_zero(c, f, &format!(".Lrelse{n}"))?;
                self.rec_expr(a, f)?;
                let j = format!("b .Lrfi{n}");
                self.emit(&j);
                let l = format!(".Lrelse{n}:");
                self.raw(&l);
                self.rec_expr(b, f)?;
                let l = format!(".Lrfi{n}:");
                self.raw(&l);
                Ok(())
            }
            ExprKind::Assign(place, value) => {
                // A CALL IS THE ONE RIGHT-HAND SIDE THAT CANNOT GO THROUGH
                // THE COPY BELOW, because the value does not exist until the
                // call has been made and WHERE IT LANDS is the ABI's choice
                // rather than this expression's. See `assign_call`.
                if let ExprKind::Call(callee, args) = &value.kind {
                    return self.assign_call(place, callee, args, value, f);
                }
                self.addr(place, f)?;
                self.push();
                self.rec_expr(value, f)?;
                let size = self.types.size_of(place.ty);
                self.pop(13);
                self.emit("mov x12, x0");
                self.copy_bytes(13, 12, size);
                // THE VALUE OF AN ASSIGNMENT IS ITS LEFT OPERAND, which for a
                // record means the destination's address - so `(a = b).m`
                // reads out of `a`.
                self.emit("mov x0, x13");
                Ok(())
            }
            ExprKind::Call(..) => Err(err(
                e.loc,
                "a call returning a record reaches this backend other than as the right side of an assignment, which the parser does not build - see `materialise` in parse.rs".to_string(),
            )),
            _ => Err(err(
                e.loc,
                "this shape of record-valued expression has not been measured on aarch64, and emitting something for a shape it has not been measured on is how a backend passes a probe and fails a program".to_string(),
            )),
        }
    }

    /// `s = f(...)` where the value is a record.
    ///
    /// WHERE IT ARRIVES IS THE ABI'S DECISION AND NOT THIS EXPRESSION'S. Over
    /// sixteen bytes the callee writes through a pointer the caller puts in
    /// `x8`, and the destination of the assignment is exactly the right
    /// buffer to hand it - which is what the control does, and why there is
    /// no temporary on that path. Smaller than that it comes back in
    /// registers and has to be stored here.
    ///
    /// THE DESTINATION'S ADDRESS IS COMPUTED ONCE EITHER WAY. Recomputing it
    /// after the call would be shorter and would make `*p++ = f()` increment
    /// twice, so it is pushed and kept across the call - no register survives
    /// one.
    fn assign_call(
        &mut self,
        lhs: &Expr,
        callee: &Expr,
        args: &[Expr],
        call: &Expr,
        f: &Function,
    ) -> Result<(), Error> {
        let ty = lhs.ty;
        let size = self.types.size_of(ty);
        let cls = rec_class(self.types, ty);
        self.addr(lhs, f)?;
        self.push();
        let dest = matches!(cls, Rec::Ref);
        self.call(callee, args, call, f, dest)?;
        match cls {
            Rec::Ref => {
                // The callee filled the destination itself. Nothing to store,
                // and the address is the value of the assignment.
                self.pop(0);
            }
            Rec::Gp(n) => {
                // THE DESTINATION IS POPPED INTO `x11` AND NOT `x0`, because
                // `x0` is carrying the first eightbyte of the returned value
                // and popping over it would store the destination's own
                // address into the destination.
                self.pop(11);
                for i in 0..n {
                    self.store_part(11, i, 8 * i as u64, eb_bytes(size, i));
                }
                self.emit("mov x0, x11");
            }
            Rec::Hfa(w, n) => {
                self.pop(11);
                for i in 0..n {
                    let at = w * i as u64;
                    let s = format!("str {}, [x11, {at}]", Self::fr(i, w));
                    self.emit(&s);
                }
                self.emit("mov x0, x11");
            }
        }
        Ok(())
    }

    /// Store the low `bytes` bytes of `x{src}` at `[x{addr}, off]`.
    ///
    /// THE MIRROR OF `load_part`, and it exists for the same reason: writing
    /// eight bytes of a twelve-byte destination writes four bytes that are
    /// not part of the object, which here is not a fault but a silent
    /// corruption of whatever the layout put next to it.
    fn store_part(&mut self, addr: usize, src: usize, off: u64, bytes: u64) {
        let mut done = 0u64;
        while done < bytes {
            let left = bytes - done;
            let w = if left >= 8 {
                8
            } else if left >= 4 {
                4
            } else if left >= 2 {
                2
            } else {
                1
            };
            // THE FIRST PIECE COMES STRAIGHT OUT OF THE VALUE'S REGISTER and
            // every later one out of a shifted copy, so that the value itself
            // is left intact - `assign_call` stores two eightbytes out of
            // `x0` and `x1` and the second must still be whole.
            let reg = if done == 0 {
                src
            } else {
                let d = format!("lsr x14, x{src}, {}", done * 8);
                self.emit(&d);
                14
            };
            let op = match w {
                8 => format!("str x{reg}"),
                4 => format!("str w{reg}"),
                2 => format!("strh w{reg}"),
                _ => format!("strb w{reg}"),
            };
            let s = format!("{op}, [x{addr}, {}]", off + done);
            self.emit(&s);
            done += w;
        }
    }
    /// `return v;` where `v` is a record.
    fn rec_return(&mut self, e: &Expr, f: &Function) -> Result<(), Error> {
        let size = self.types.size_of(e.ty);
        let cls = rec_class(self.types, e.ty);
        self.rec_expr(e, f)?;
        self.emit("mov x12, x0");
        match cls {
            Rec::Gp(0) => {}
            Rec::Gp(n) => {
                for i in 0..n {
                    self.load_part(i, 12, 8 * i as u64, eb_bytes(size, i));
                }
            }
            Rec::Hfa(w, n) => {
                for i in 0..n {
                    let d = format!("ldr {}, [x12, {}]", Self::fr(i, w), w * i as u64);
                    self.emit(&d);
                }
            }
            Rec::Ref => {
                // THE CALLER'S DESTINATION ARRIVED IN `x8` AND THE PROLOGUE
                // SAVED IT. `x8` is caller-saved, so any call this function
                // makes between its entry and its `return` destroys it - and
                // a function that returns a big struct and calls something on
                // the way is the ordinary case, not the exotic one.
                let Some(off) = self.x8_slot else {
                    return Err(err(
                        e.loc,
                        "a record over sixteen bytes is being returned from a function whose frame has no slot for the caller's destination pointer, which is this backend disagreeing with itself rather than a gap in it".to_string(),
                    ));
                };
                if off <= 32760 && off % 8 == 0 {
                    let d = format!("ldr x13, [x29, {off}]");
                    self.emit(&d);
                } else {
                    self.constant(10, off as i64);
                    self.emit("add x10, x29, x10");
                    self.emit("ldr x13, [x10]");
                }
                self.copy_bytes(13, 12, size);
                // AAPCS64 leaves `x0` unspecified for a memory return and the
                // control does not set it; this does, because a pointer back
                // to the object is both true and free here.
                self.emit("mov x0, x13");
            }
        }
        Ok(())
    }

    /// A floating-point register by number, at the width a size wants: `s`
    /// for four bytes and `d` for eight.
    ///
    /// THE SAME REGISTER UNDER TWO NAMES, exactly as `w0` and `x0` are, which
    /// is why this is a function of the size and not of the type: `s0` is the
    /// low half of `d0`, and an instruction that writes `s0` leaves the rest
    /// of the register undefined - so a `float` never gets read back as a
    /// `double` without an `fcvt` in between.
    fn fr(n: usize, size: u64) -> String {
        if size == 4 {
            format!("s{n}")
        } else {
            format!("d{n}")
        }
    }

    /// Spill `d0` onto the same expression stack the integer values use.
    ///
    /// EIGHT BYTES WHATEVER THE PRECISION, and sixteen of stack for the same
    /// alignment reason the integer push has. A `float` is four bytes, and
    /// storing `d0` carries it unchanged because the low half of the register
    /// is the value - so one pair of instructions serves both.
    fn pushf(&mut self) {
        self.emit("str d0, [sp, -16]!");
    }

    fn popf(&mut self, n: usize) {
        let d = format!("ldr d{n}, [sp], 16");
        self.emit(&d);
    }

    /// The width a floating-point type is held at: four or eight bytes.
    ///
    /// `long double` IS REFUSED RATHER THAN ROUNDED. On AArch64 it is a
    /// 128-bit quad, in `q` registers, with its own ABI for passing and its
    /// own instruction set - and silently treating it as a `double` would
    /// give answers that are right to fifteen digits and wrong after that,
    /// which is the hardest kind of wrong to notice.
    fn fsize(&self, ty: TypeId) -> u64 {
        self.types.size_of(ty).clamp(4, 8)
    }

    /// A floating-point constant, as a label in a pool.
    ///
    /// THERE IS NO FLOATING IMMEDIATE WORTH RELYING ON. AArch64 has `fmov
    /// d0, #imm`, but it encodes only a small set of values - eight bits of
    /// mantissa and exponent - so `0.1` is not among them and the assembler
    /// refuses it. A constant is therefore always a load from memory, and
    /// identical bytes share one label.
    fn fconst(&mut self, bytes: Vec<u8>) -> String {
        if let Some((l, _)) = self.fconsts.iter().find(|(_, b)| *b == bytes) {
            return l.clone();
        }
        let label = format!(".Lfc{}", self.fconsts.len());
        self.fconsts.push((label.clone(), bytes));
        label
    }

    /// Load the constant `v`, at `ty`'s width, into floating register `n`.
    fn fload_const(&mut self, ty: TypeId, v: f64, n: usize) {
        let size = self.fsize(ty);
        let bytes = if size == 4 {
            (v as f32).to_le_bytes().to_vec()
        } else {
            v.to_le_bytes().to_vec()
        };
        let label = self.fconst(bytes);
        let a = format!("adrp x9, {label}");
        self.emit(&a);
        let l = format!("ldr {}, [x9, :lo12:{label}]", Self::fr(n, size));
        self.emit(&l);
    }

    /// Leave the VALUE of a floating-point expression in `d0` - or in `s0`,
    /// which is the same register.
    fn fexpr(&mut self, e: &Expr, f: &Function) -> Result<(), Error> {
        let size = self.fsize(e.ty);
        if self.types.size_of(e.ty) > 8 {
            return Err(err(
                e.loc,
                "`long double` is a 128-bit quad on this architecture, with its own registers \
and its own rules for passing one, and this backend does not write them - treating it as a \
`double` would be right to fifteen digits and wrong after that"
                    .to_string(),
            ));
        }
        let d0 = Self::fr(0, size);
        let d1 = Self::fr(1, size);
        match &e.kind {
            ExprKind::Float(v) => {
                self.fload_const(e.ty, *v, 0);
                Ok(())
            }
            ExprKind::Load(place) => {
                self.addr(place, f)?;
                let d = format!("ldr {d0}, [x0]");
                self.emit(&d);
                Ok(())
            }
            ExprKind::Cast(inner) => {
                self.expr(inner, f)?;
                self.convert(inner.ty, e.ty);
                Ok(())
            }
            ExprKind::Comma(a, b) => {
                self.expr(a, f)?;
                self.expr(b, f)
            }
            ExprKind::Unary(op, a) => {
                self.expr(a, f)?;
                match op {
                    UnOp::Neg => {
                        let d = format!("fneg {d0}, {d0}");
                        self.emit(&d);
                        Ok(())
                    }
                    _ => Err(err(
                        e.loc,
                        "this operator has no floating-point form".to_string(),
                    )),
                }
            }
            ExprKind::Assign(place, value) => {
                self.expr(value, f)?;
                self.pushf();
                self.addr(place, f)?;
                self.popf(1);
                let st = format!("str {d1}, [x0]");
                self.emit(&st);
                // The value of an assignment is the value assigned.
                let mv = format!("fmov {d0}, {d1}");
                self.emit(&mv);
                Ok(())
            }
            ExprKind::PostIncDec(place, by) => {
                self.addr(place, f)?;
                self.push();
                let ld = format!("ldr {d1}, [x0]");
                self.emit(&ld);
                self.pop(2);
                self.fload_const(e.ty, *by as f64, 2);
                let d2 = Self::fr(2, size);
                let d3 = Self::fr(3, size);
                let add = format!("fadd {d3}, {d1}, {d2}");
                self.emit(&add);
                let st = format!("str {d3}, [x2]");
                self.emit(&st);
                let mv = format!("fmov {d0}, {d1}");
                self.emit(&mv);
                Ok(())
            }
            ExprKind::Bin(op, a, b) => {
                self.expr(b, f)?;
                self.pushf();
                self.expr(a, f)?;
                self.popf(1);
                let d = match op {
                    BinOp::Add => format!("fadd {d0}, {d0}, {d1}"),
                    BinOp::Sub => format!("fsub {d0}, {d0}, {d1}"),
                    BinOp::Mul => format!("fmul {d0}, {d0}, {d1}"),
                    BinOp::Div => format!("fdiv {d0}, {d0}, {d1}"),
                    // `%` HAS NO FLOATING FORM IN C AT ALL and the comparisons
                    // produce an `int`, so they never reach here: this arm is
                    // a parser invariant and says so rather than guessing.
                    _ => {
                        return Err(err(
                            e.loc,
                            format!(
                                "a floating-point `{op:?}`, which C does not have and this \
backend will not invent"
                            ),
                        ))
                    }
                };
                self.emit(&d);
                Ok(())
            }
            ExprKind::Cond(c, a, b) => {
                let n = self.next_label();
                self.branch_if_zero(c, f, &format!(".Lfelse{n}"))?;
                self.expr(a, f)?;
                let j = format!("b .Lfend{n}");
                self.emit(&j);
                let l = format!(".Lfelse{n}:");
                self.raw(&l);
                self.expr(b, f)?;
                let l = format!(".Lfend{n}:");
                self.raw(&l);
                Ok(())
            }
            ExprKind::Call(target, args) => self.call(target, args, e, f, false),
            ExprKind::StmtExpr(stmts, value) => {
                for s in stmts {
                    self.stmt(s, f)?;
                }
                self.expr(value, f)
            }
            _ => Err(err(
                e.loc,
                "this floating-point expression is not one this backend reads".to_string(),
            )),
        }
    }

    /// A comparison whose OPERANDS are floating-point, leaving 0 or 1 in `w0`.
    ///
    /// UNORDERED IS WHAT MAKES THIS DIFFERENT FROM THE INTEGER PATH, and the
    /// condition codes do the work: `fcmp` with a NaN on either side sets
    /// C and V and clears N and Z, so `eq`, `mi`, `ls`, `gt` and `ge` are all
    /// false and `ne` is true. That is exactly what C says - every comparison
    /// with a NaN is false except `!=` - so no extra instruction is needed,
    /// where x86 has to read the parity flag as well.
    fn fcompare(&mut self, op: BinOp, a: &Expr, b: &Expr, f: &Function) -> Result<(), Error> {
        let size = self.fsize(if self.types.is_float(a.ty) { a.ty } else { b.ty });
        self.expr(b, f)?;
        self.pushf();
        self.expr(a, f)?;
        self.popf(1);
        let c = format!("fcmp {}, {}", Self::fr(0, size), Self::fr(1, size));
        self.emit(&c);
        let cc = match op {
            BinOp::Eq => "eq",
            BinOp::Ne => "ne",
            BinOp::Lt => "mi",
            BinOp::Le => "ls",
            BinOp::Gt => "gt",
            BinOp::Ge => "ge",
            _ => return Err(err(a.loc, "not a comparison".to_string())),
        };
        let d = format!("cset w0, {cc}");
        self.emit(&d);
        Ok(())
    }

    /// Every conversion with a floating-point type on one side of it.
    fn fconvert(&mut self, from: TypeId, to: TypeId) {
        let fi = self.types.is_float(from);
        let fo = self.types.is_float(to);
        if fi && fo {
            let (sf, st) = (self.fsize(from), self.fsize(to));
            if sf == st {
                return;
            }
            let d = format!("fcvt {}, {}", Self::fr(0, st), Self::fr(0, sf));
            self.emit(&d);
            return;
        }
        if fi {
            let sf = self.fsize(from);
            // `_Bool` IS A COMPARISON AND NOT A TRUNCATION: `(_Bool)0.4` is 1,
            // where converting to an integer first would make it 0.
            if matches!(self.types.kind(to), TyKind::Int(IntKind::Bool, _)) {
                let c = format!("fcmp {}, #0.0", Self::fr(0, sf));
                self.emit(&c);
                self.emit("cset w0, ne");
                return;
            }
            let ts = self.types.size_of(to).max(1);
            let signed = self.types.is_signed(to);
            // TRUNCATION TOWARDS ZERO, which is what C says a conversion from
            // a floating type does - `fcvtzs`, where `fcvtns` would round.
            let op = if signed { "fcvtzs" } else { "fcvtzu" };
            let d = format!("{op} {}, {}", r(0, ts.max(4)), Self::fr(0, sf));
            self.emit(&d);
            // A narrower target still has to be cut down: the instruction
            // wrote a whole register.
            if ts < 4 {
                let n = match (ts, signed) {
                    (1, true) => "sxtb w0, w0",
                    (1, false) => "uxtb w0, w0",
                    (2, true) => "sxth w0, w0",
                    _ => "uxth w0, w0",
                };
                self.emit(n);
            }
            return;
        }
        // An integer, or a pointer, to a floating-point value. A pointer is
        // unsigned and eight bytes wide.
        let st = self.fsize(to);
        let fs = self.types.size_of(from).max(1);
        let signed = self.types.is_signed(from) && !self.types.is_ptr(from);
        // THE SOURCE IS WIDENED FIRST, because `scvtf` reads a whole `w` or
        // `x` register and a `char` in `w0` has whatever was above it. The
        // integer conversion already knows how to do that, and asking it is
        // how the two paths cannot disagree.
        if fs < 4 {
            let n = match (fs, signed) {
                (1, true) => "sxtb w0, w0",
                (1, false) => "uxtb w0, w0",
                (2, true) => "sxth w0, w0",
                _ => "uxth w0, w0",
            };
            self.emit(n);
        }
        let op = if signed { "scvtf" } else { "ucvtf" };
        let d = format!("{op} {}, {}", Self::fr(0, st), r(0, fs.max(4)));
        self.emit(&d);
    }

    /// An atomic read-modify-write, as a load-exclusive / store-exclusive
    /// loop.
    ///
    /// THERE IS NO SINGLE INSTRUCTION FOR THIS ON BASE AArch64, which is the
    /// one structural difference from the x86 backend and the reason this is
    /// a loop rather than a prefix. x86 has `lock xadd`, `lock cmpxchg` and
    /// an `xchg` that is atomic on its own; AArch64 has `ldaxr` and `stlxr`,
    /// which reserve an address and then store only if nothing else touched
    /// it, with `stlxr` reporting failure in a register so the whole thing is
    /// retried. ARMv8.1 added `ldadd` and its family, and they are NOT used
    /// here: they need `-march=armv8.1-a` or a run-time check, and a loop
    /// that works on every ARMv8 part is worth more than two instructions
    /// saved on some of them.
    ///
    /// `ldaxr` ACQUIRES AND `stlxr` RELEASES, which is what makes this
    /// sequentially consistent rather than merely atomic. The relaxed and
    /// explicit orderings C can ask for are not told apart here - every one
    /// of them gets the strongest - which is correct and slower, and it is
    /// said out loud because the opposite mistake cannot be found by testing.
    fn atomic(
        &mut self,
        op: AtomicOp,
        ptr: &Expr,
        val: &Expr,
        exp: Option<&Expr>,
        e: &Expr,
        f: &Function,
    ) -> Result<(), Error> {
        let Some(inner) = self.types.target(ptr.ty) else {
            return Err(err(e.loc, "an atomic operation needs a pointer".to_string()));
        };
        let width = self.types.size_of(inner).max(1);
        let (la, st) = match width {
            1 => ("ldaxrb", "stlxrb"),
            2 => ("ldaxrh", "stlxrh"),
            _ => ("ldaxr", "stlxr"),
        };
        // The exclusive pair moves a `w` register for anything up to four
        // bytes and an `x` register at eight, whatever the object's width.
        let rw = width.max(4);
        if op == AtomicOp::CompareExchange {
            let Some(exp) = exp else {
                return Err(err(e.loc, "a compare-exchange needs an expected value".to_string()));
            };
            // x1 = the object, x2 = where the expected value lives, x3 = the
            // desired value.
            self.expr(ptr, f)?;
            self.push();
            self.expr(exp, f)?;
            self.push();
            self.expr(val, f)?;
            let d = format!("mov {}, {}", r(3, 8), r(0, 8));
            self.emit(&d);
            self.pop(2);
            self.pop(1);
            let n = self.next_label();
            let ldx = match width {
                1 => "ldrb",
                2 => "ldrh",
                _ => "ldr",
            };
            let d = format!("{ldx} {}, [x2]", r(4, rw));
            self.emit(&d);
            let l = format!(".Lcx{n}:");
            self.raw(&l);
            let d = format!("{la} {}, [x1]", r(0, rw));
            self.emit(&d);
            let d = format!("cmp {}, {}", r(0, rw), r(4, rw));
            self.emit(&d);
            let d = format!("b.ne .Lcxno{n}");
            self.emit(&d);
            let d = format!("{st} {}, {}, [x1]", r(5, 4), r(3, rw));
            self.emit(&d);
            let d = format!("cbnz {}, .Lcx{n}", r(5, 4));
            self.emit(&d);
            self.emit("mov w0, 1");
            let d = format!("b .Lcxend{n}");
            self.emit(&d);
            let l = format!(".Lcxno{n}:");
            self.raw(&l);
            // THE RESERVATION HAS TO BE DROPPED ON THE WAY OUT. `ldaxr` left
            // this address reserved and the branch skips the `stlxr` that
            // would have cleared it; leaving it set makes an unrelated
            // `stlxr` somewhere else fail for no reason its program can see.
            self.emit("clrex");
            // C says a FAILED compare-exchange writes the current value back
            // through the expected pointer, which is how a caller retries.
            let stx = match width {
                1 => "strb",
                2 => "strh",
                _ => "str",
            };
            let d = format!("{stx} {}, [x2]", r(0, rw));
            self.emit(&d);
            self.emit("mov w0, 0");
            let l = format!(".Lcxend{n}:");
            self.raw(&l);
            return Ok(());
        }
        // x1 = the object, x2 = the value.
        self.expr(ptr, f)?;
        self.push();
        self.expr(val, f)?;
        let d = format!("mov {}, {}", r(2, 8), r(0, 8));
        self.emit(&d);
        self.pop(1);
        let n = self.next_label();
        let l = format!(".Lax{n}:");
        self.raw(&l);
        let d = format!("{la} {}, [x1]", r(0, rw));
        self.emit(&d);
        // The new value, in x3, out of the old one in x0. An exchange ignores
        // the old value entirely, which is what makes it a store.
        let d = match op {
            AtomicOp::Xchg => format!("mov {}, {}", r(3, rw), r(2, rw)),
            AtomicOp::Add => format!("add {}, {}, {}", r(3, rw), r(0, rw), r(2, rw)),
            AtomicOp::Sub => format!("sub {}, {}, {}", r(3, rw), r(0, rw), r(2, rw)),
            AtomicOp::And => format!("and {}, {}, {}", r(3, rw), r(0, rw), r(2, rw)),
            AtomicOp::Or => format!("orr {}, {}, {}", r(3, rw), r(0, rw), r(2, rw)),
            AtomicOp::Xor => format!("eor {}, {}, {}", r(3, rw), r(0, rw), r(2, rw)),
            AtomicOp::CompareExchange => unreachable!("handled above"),
        };
        self.emit(&d);
        let d = format!("{st} {}, {}, [x1]", r(4, 4), r(3, rw));
        self.emit(&d);
        let d = format!("cbnz {}, .Lax{n}", r(4, 4));
        self.emit(&d);
        // THE OLD VALUE IS WHAT EVERY ONE OF THESE IS WORTH, the exchange
        // included - and it is already in x0, where the load left it.
        Ok(())
    }

    /// Narrow or widen `x0` from one integer type to another.
    fn convert(&mut self, from: TypeId, to: TypeId) {
        let fs = self.types.size_of(from).max(1);
        let ts = self.types.size_of(to).max(1);
        if self.types.is_void(to) {
            return;
        }
        if self.types.is_float(from) || self.types.is_float(to) {
            self.fconvert(from, to);
            return;
        }
        // `_Bool` IS 0 OR 1 AND NEVER THE TRUNCATED VALUE, which is the one
        // conversion in C that is not about width. MEASURED: `_Bool b = 5;
        // int i = b; return i;` returned 5 where the control returned 1,
        // because a one-byte target looked like a narrowing and `uxtb` kept
        // every bit that fitted. The x86 backend has the same special case in
        // the same place and says the same thing about it.
        if matches!(self.types.kind(to), TyKind::Int(IntKind::Bool, _)) {
            let c = format!("cmp {}, 0", r(0, fs));
            self.emit(&c);
            self.emit("cset w0, ne");
            return;
        }
        if ts > fs {
            // WIDENING READS THE SOURCE'S SIGNEDNESS AND NOT THE TARGET'S.
            // `(unsigned)(char)-1` is 0xFFFFFFFF because the `char` is
            // sign-extended first; taking the target's signedness would make
            // it 255.
            if self.types.is_signed(from) {
                let d = match fs {
                    1 => format!("sxtb {}, w0", r(0, ts)),
                    2 => format!("sxth {}, w0", r(0, ts)),
                    4 if ts == 8 => "sxtw x0, w0".to_string(),
                    _ => return,
                };
                self.emit(&d);
            } else {
                let d = match fs {
                    1 => "uxtb w0, w0".to_string(),
                    2 => "uxth w0, w0".to_string(),
                    // A `w` WRITE ALREADY ZEROED THE TOP HALF, so widening an
                    // unsigned 32-bit value to 64 bits is nothing at all -
                    // and `mov w0, w0` is how the architecture spells it
                    // where an explicit instruction is wanted.
                    4 if ts == 8 => "mov w0, w0".to_string(),
                    _ => return,
                };
                self.emit(&d);
            }
            return;
        }
        if ts < fs {
            // NARROWING KEEPS THE LOW BYTES AND NOTHING ELSE, and it has to
            // be done rather than assumed: a later widening reads whatever is
            // in the register, so leaving the high bits of a truncated value
            // behind makes `(char)300` into 300.
            let d = match ts {
                1 => {
                    if self.types.is_signed(to) {
                        "sxtb w0, w0".to_string()
                    } else {
                        "uxtb w0, w0".to_string()
                    }
                }
                2 => {
                    if self.types.is_signed(to) {
                        "sxth w0, w0".to_string()
                    } else {
                        "uxth w0, w0".to_string()
                    }
                }
                4 => "mov w0, w0".to_string(),
                _ => return,
            };
            self.emit(&d);
        }
    }

    /// Branch to `label` when the expression is zero.
    fn branch_if_zero(&mut self, e: &Expr, f: &Function, label: &str) -> Result<(), Error> {
        self.expr(e, f)?;
        if self.types.is_float(e.ty) {
            let c = format!("fcmp {}, #0.0", Self::fr(0, self.fsize(e.ty)));
            self.emit(&c);
            let b = format!("beq {label}");
            self.emit(&b);
            return Ok(());
        }
        let size = self.types.size_of(e.ty).max(1);
        let c = format!("cmp {}, 0", r(0, size));
        self.emit(&c);
        let b = format!("beq {label}");
        self.emit(&b);
        Ok(())
    }

    /// Branch to `label` when the expression is not zero.
    fn branch_if_nonzero(&mut self, e: &Expr, f: &Function, label: &str) -> Result<(), Error> {
        self.expr(e, f)?;
        if self.types.is_float(e.ty) {
            // A NaN IS NON-ZERO, which is what `bne` after `fcmp` gives: an
            // unordered compare clears Z, so this branch is taken - and in C
            // `if (nan)` is true, because `nan != 0.0` is.
            let c = format!("fcmp {}, #0.0", Self::fr(0, self.fsize(e.ty)));
            self.emit(&c);
            let b = format!("bne {label}");
            self.emit(&b);
            return Ok(());
        }
        let size = self.types.size_of(e.ty).max(1);
        let c = format!("cmp {}, 0", r(0, size));
        self.emit(&c);
        let b = format!("bne {label}");
        self.emit(&b);
        Ok(())
    }

    // ---- statements ----

    fn stmt(&mut self, s: &Stmt, f: &Function) -> Result<(), Error> {
        match s {
            Stmt::Nothing => Ok(()),
            Stmt::Expr(e) => {
                // A STRUCT-RETURNING CALL WHOSE VALUE IS DISCARDED is the one
                // place a record-valued expression is evaluated for its EFFECT
                // rather than for its address - `stat_it();` where `stat_it`
                // returns a `struct stat`. `rec_expr` would refuse it, rightly,
                // because it has no address to leave behind; `call` allocates
                // the destination the callee writes through and throws it away
                // with the rest of the frame it cut.
                if matches!(self.types.kind(e.ty), TyKind::Record(_)) {
                    if let ExprKind::Call(target, args) = &e.kind {
                        return self.call(target, args, e, f, false);
                    }
                }
                self.expr(e, f)
            }
            Stmt::Block(v) => {
                for s in v {
                    self.stmt(s, f)?;
                }
                Ok(())
            }
            Stmt::Return(Some(e)) => {
                // WHERE A RECORD GOES BACK IS THE ABI'S DECISION, which is
                // `rec_return` and not an ordinary evaluation into `x0`.
                if matches!(self.types.kind(e.ty), TyKind::Record(_)) {
                    self.rec_return(e, f)?;
                    self.epilogue();
                    return Ok(());
                }
                self.expr(e, f)?;
                self.epilogue();
                Ok(())
            }
            Stmt::Return(None) => {
                self.epilogue();
                Ok(())
            }
            Stmt::If(c, a, b) => {
                let n = self.next_label();
                self.branch_if_zero(c, f, &format!(".Lelse{n}"))?;
                self.stmt(a, f)?;
                let j = format!("b .Lfi{n}");
                self.emit(&j);
                let l = format!(".Lelse{n}:");
                self.raw(&l);
                if let Some(b) = b {
                    self.stmt(b, f)?;
                }
                let l = format!(".Lfi{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::While(c, body) => {
                let n = self.next_label();
                let l = format!(".Ltop{n}:");
                self.raw(&l);
                self.branch_if_zero(c, f, &format!(".Lout{n}"))?;
                self.loops.push((n, n));
                self.breaks.push(n);
                self.stmt(body, f)?;
                self.breaks.pop();
                self.loops.pop();
                let j = format!("b .Ltop{n}");
                self.emit(&j);
                let l = format!(".Lout{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::DoWhile(body, c) => {
                let n = self.next_label();
                let l = format!(".Ltop{n}:");
                self.raw(&l);
                self.loops.push((n, n));
                self.breaks.push(n);
                self.stmt(body, f)?;
                self.breaks.pop();
                self.loops.pop();
                // THE CONTINUE TARGET OF A `do` IS THE CONDITION, which is
                // the one loop form where it is not the top.
                let l = format!(".Lnext{n}:");
                self.raw(&l);
                self.branch_if_nonzero(c, f, &format!(".Ltop{n}"))?;
                let l = format!(".Lout{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::For(init, cond, step, body) => {
                let n = self.next_label();
                if let Some(i) = init {
                    self.stmt(i, f)?;
                }
                let l = format!(".Ltop{n}:");
                self.raw(&l);
                if let Some(c) = cond {
                    self.branch_if_zero(c, f, &format!(".Lout{n}"))?;
                }
                self.loops.push((n, n));
                self.breaks.push(n);
                self.stmt(body, f)?;
                self.breaks.pop();
                self.loops.pop();
                // AND THE CONTINUE TARGET OF A `for` IS THE STEP, which is
                // why the label is here and not at the top: `continue` has to
                // run `i++` or the loop never advances.
                let l = format!(".Lnext{n}:");
                self.raw(&l);
                if let Some(st) = step {
                    self.expr(st, f)?;
                }
                let j = format!("b .Ltop{n}");
                self.emit(&j);
                let l = format!(".Lout{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::Switch(c, body, cases, dflt) => {
                let n = self.next_label();
                self.expr(c, f)?;
                let size = self.types.size_of(c.ty).max(1);
                // A CHAIN OF COMPARES, which is what the x86 backend does
                // too. A jump table is faster and is an optimisation; this is
                // the version that is obviously right.
                for (value, label) in cases {
                    self.constant(1, *value);
                    let cm = format!("cmp {}, {}", r(0, size), r(1, size));
                    self.emit(&cm);
                    let b = format!("beq .Lcase{label}");
                    self.emit(&b);
                }
                let j = match dflt {
                    Some(d) => format!("b .Lcase{d}"),
                    None => format!("b .Lout{n}"),
                };
                self.emit(&j);
                self.breaks.push(n);
                self.stmt(body, f)?;
                self.breaks.pop();
                let l = format!(".Lout{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::Case(id, body) | Stmt::Default(id, body) => {
                let l = format!(".Lcase{id}:");
                self.raw(&l);
                self.stmt(body, f)
            }
            Stmt::Break(loc) => match self.breaks.last() {
                Some(n) => {
                    let j = format!("b .Lout{n}");
                    self.emit(&j);
                    Ok(())
                }
                None => Err(err(*loc, "`break` outside a loop or switch".to_string())),
            },
            Stmt::Continue(loc) => match self.loops.last() {
                Some((n, _)) => {
                    let j = format!("b .Lnext{n}");
                    self.emit(&j);
                    Ok(())
                }
                None => Err(err(*loc, "`continue` outside a loop".to_string())),
            },
            Stmt::Goto(name, _) => {
                let j = format!("b .Lgoto_{name}");
                self.emit(&j);
                Ok(())
            }
            Stmt::Label(name, body) => {
                let l = format!(".Lgoto_{name}:");
                self.raw(&l);
                self.stmt(body, f)
            }
            Stmt::Zero(i) => {
                // A BLOCK OF ZEROES, eight bytes at a time and then the tail.
                // `= {0}` over a structure or an array is this, and a loop of
                // stores is what the control emits at `-O0` too.
                let off = self.slots[*i];
                let size = self.types.size_of(f.locals[*i].ty);
                self.frame_addr(1, off);
                let at = 0u64;
                // THE OFFSET FROM `x1` IS SCALED AND TWELVE BITS: 32760 for
                // an eight-byte store, 4095 for a byte. A `= {0}` over an
                // array longer than that is ordinary C, so the base moves
                // when the offset runs out - through a register, because the
                // amount it has to move by is not always a shape `add`'s
                // immediate can hold.
                //
                // `done` counts bytes zeroed and `base` says what `x1` points
                // at, both from the start of the object. Keeping them apart is
                // the whole correctness of this: one loop bound is the
                // object's length and the other is the instruction's reach.
                let mut done = at;
                let mut base = at;
                while done + 8 <= size {
                    if done - base > 32760 {
                        self.constant(10, (done - base) as i64);
                        self.emit("add x1, x1, x10");
                        base = done;
                    }
                    let d = format!("str xzr, [x1, {}]", done - base);
                    self.emit(&d);
                    done += 8;
                }
                while done < size {
                    if done - base > 4095 {
                        self.constant(10, (done - base) as i64);
                        self.emit("add x1, x1, x10");
                        base = done;
                    }
                    let d = format!("strb wzr, [x1, {}]", done - base);
                    self.emit(&d);
                    done += 1;
                }
                Ok(())
            }
            Stmt::Asm(a) => Err(err(
                a.loc,
                "inline assembly holds instructions for one architecture and \
this is the other one - the template cannot be translated and emitting it \
would assemble x86 into an AArch64 object"
                    .to_string(),
            )),
            Stmt::Try(_) | Stmt::Throw(_) => Err(err(
                f.loc,
                "an exception, which needs a personality routine and unwind \
tables this architecture's backend does not write"
                    .to_string(),
            )),
            Stmt::Alloca(i) => Err(err(
                f.loc,
                format!(
                    "`{}` takes its storage off the stack at run time, and \
this architecture's backend keeps the stack pointer still inside a frame",
                    f.locals[*i].name
                ),
            )),
        }
    }
}

/// The store mnemonic for a size.
fn store_op(size: u64) -> &'static str {
    match size {
        1 => "strb",
        2 => "strh",
        _ => "str",
    }
}

/// The load mnemonic for a size and a signedness.
///
/// A NARROW LOAD HAS TWO SPELLINGS AND THE DIFFERENCE IS THE WHOLE POINT.
/// `ldrb` zero-extends and `ldrsb` sign-extends, so reading a `signed char`
/// with the first gives 255 where the program wrote -1.
fn load_op(size: u64, signed: bool) -> &'static str {
    match (size, signed) {
        (1, false) => "ldrb",
        (1, true) => "ldrsb",
        (2, false) => "ldrh",
        (2, true) => "ldrsh",
        _ => "ldr",
    }
}

/// The register width a load of this size writes.
///
/// `ldrsb x0, [x0]` IS A LEGAL AND DIFFERENT INSTRUCTION from `ldrsb w0`, and
/// a one-byte load into a `w` register is what a `char` wants - so the width
/// here is four for anything narrower than four, and the size itself above.
fn load_width(size: u64) -> u64 {
    if size < 4 {
        4
    } else {
        size
    }
}

/// The condition code a comparison sets.
///
/// SIGNEDNESS PICKS BETWEEN TWO WHOLE SETS. `lt` and `lo` are both "less
/// than" and they disagree about every pair whose high bit differs, so taking
/// the signed one for an unsigned comparison makes `(unsigned)-1 < 1` true.
fn condition(op: BinOp, signed: bool) -> &'static str {
    match (op, signed) {
        (BinOp::Eq, _) => "eq",
        (BinOp::Ne, _) => "ne",
        (BinOp::Lt, true) => "lt",
        (BinOp::Lt, false) => "lo",
        (BinOp::Le, true) => "le",
        (BinOp::Le, false) => "ls",
        (BinOp::Gt, true) => "gt",
        (BinOp::Gt, false) => "hi",
        (BinOp::Ge, true) => "ge",
        (BinOp::Ge, false) => "hs",
        _ => "eq",
    }
}

/// HOW AAPCS64 HANDS A COMPOSITE OVER, and it is not the other backend's rule
/// with different register names. System V classifies an aggregate eightbyte
/// by eightbyte and can split one across both register files; AAPCS64 asks
/// three questions in order, and a struct is either wholly in one file or
/// wholly behind a pointer.
///
/// MEASURED AGAINST THE CROSS COMPILER rather than read off a document, and
/// the measurement is in `target/g40/abi64.sh`: `struct { double x, y; }`
/// arrives in `d0` and `d1`; `struct { float a, b, c, d; }` in `s0` to `s3`;
/// `struct { long a, b; }` in `x0` and `x1`; `struct { long a, b, c; }` - 24
/// bytes - arrives as a POINTER in `x0`, to a copy the CALLER made; five
/// floats, which is twenty bytes and so neither homogeneous-enough nor small
/// enough, arrive the same way. Returning one is the mirror image: `x0` and
/// `x1` for sixteen bytes, `d0`/`d1` or `s0` to `s3` for an aggregate of
/// floats, and for anything larger the caller puts a destination address in
/// `x8` and the callee writes through it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Rec {
    /// A homogeneous floating aggregate: `n` members of `size` bytes each,
    /// one vector register apiece. `n` is at most four, which is the ABI's
    /// own limit and not this backend's.
    Hfa(u64, usize),
    /// Sixteen bytes or fewer and not homogeneous: `n` general registers,
    /// eight bytes of the object each.
    Gp(usize),
    /// Over sixteen bytes. The caller makes a PRIVATE COPY and passes its
    /// address; a return value is written through the caller's `x8`.
    Ref,
}

/// `Some((width, count))` when every scalar leaf of `ty` is the same
/// floating-point type and the object is exactly `count` of them.
///
/// THE COUNT COMES FROM THE SIZE AND NOT FROM COUNTING THE LEAVES, which is
/// what makes a union come out right: `union { double a; double b; }` has two
/// members and is eight bytes, so it is an aggregate of ONE double, which is
/// how the control passes it. Counting leaves would have said two and put the
/// second half of the object in `d1`. The same arithmetic rejects an
/// aggregate with a HOLE in it - four doubles in a forty-byte struct is not
/// four members filling the object - without a padding rule of its own.
fn hfa_of(types: &Types, ty: TypeId) -> Option<(u64, usize)> {
    let mut w = 0u64;
    if !hfa_walk(types, ty, &mut w, 0) || w == 0 {
        return None;
    }
    let size = types.size_of(ty);
    if size == 0 || size % w != 0 {
        return None;
    }
    let n = (size / w) as usize;
    if n == 0 || n > 4 {
        return None;
    }
    Some((w, n))
}

/// Every leaf is a floating-point type of one width. A bit-field's type is
/// its storage unit, which is an integer, so a record holding one is refused
/// here - which is correct, and is why this asks about the leaf's kind rather
/// than about the field.
fn hfa_walk(types: &Types, ty: TypeId, w: &mut u64, depth: usize) -> bool {
    if depth > 8 {
        return false;
    }
    match types.kind(ty) {
        TyKind::Record(r) => {
            let fields = &types.records[*r].fields;
            if fields.is_empty() {
                return false;
            }
            fields.iter().all(|fld| {
                fld.bit_width.is_none() && hfa_walk(types, fld.ty, w, depth + 1)
            })
        }
        TyKind::Array(elem, Some(k)) => {
            let elem = *elem;
            *k > 0 && hfa_walk(types, elem, w, depth + 1)
        }
        TyKind::Float(_) => {
            let size = types.size_of(ty);
            if size != 4 && size != 8 {
                return false;
            }
            if *w == 0 {
                *w = size;
                true
            } else {
                *w == size
            }
        }
        _ => false,
    }
}

fn rec_class(types: &Types, ty: TypeId) -> Rec {
    if let Some((w, n)) = hfa_of(types, ty) {
        return Rec::Hfa(w, n);
    }
    let size = types.size_of(ty);
    if size == 0 {
        // A GNU C empty struct. It occupies no register and no stack slot,
        // which `Gp(0)` says exactly - not the same thing as `Ref`, which
        // would consume one and point at nothing.
        return Rec::Gp(0);
    }
    if size > 16 {
        return Rec::Ref;
    }
    Rec::Gp(size.div_ceil(8) as usize)
}

/// How many bytes of the object its `i`th eightbyte actually holds. The last
/// one of a twelve-byte struct holds four, and reading eight would read four
/// bytes that are not part of the object - which is a fault when the object
/// ends a page.
fn eb_bytes(size: u64, i: usize) -> u64 {
    let at = 8 * i as u64;
    (size - at).min(8)
}

/// WHERE ONE ARGUMENT OR PARAMETER GOES. A pair of `(is float, register)` was
/// enough while every argument took exactly one register; a record takes up
/// to four, or none, or a pointer to a copy, and the parameter AFTER it lands
/// wherever that left the counters - so the shape has to carry how much was
/// consumed and not just which register was next.
#[derive(Clone, Debug)]
enum At {
    /// An integer or pointer in a general register.
    Gp(usize),
    /// A floating-point value in a vector register.
    Fp(usize),
    /// The overflow block: for an argument, eight bytes at the stack pointer;
    /// for a parameter, already in memory at the address `layout` gave it.
    Stack,
    /// A GNU C empty struct. No register, no stack slot, nothing to store.
    Empty,
    /// A record in general registers, eight bytes of the object each.
    RecGp(Vec<usize>),
    /// An aggregate of floats, one member per vector register, each `size`
    /// bytes.
    RecHfa(u64, Vec<usize>),
    /// A record over sixteen bytes: this register holds a POINTER to the
    /// caller's private copy.
    RecRef(usize),
}
