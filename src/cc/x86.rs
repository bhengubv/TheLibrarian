//! x86-64 System V code generation.
//!
//! Straight from the typed tree to assembly, with no intermediate form. That
//! is a decision and not a shortcut: an IR earns its keep when there are
//! optimisation passes to run over it or several targets to lower to, and this
//! compiler has neither yet. Adding one now would be structure without a
//! purpose, and `mod.rs` is corrected to say so.
//!
//! THE MACHINE MODEL IS A STACK MACHINE ON TOP OF x86-64, which is how every
//! small C compiler starts. An expression leaves its value in `%rax`; a binary
//! operator evaluates its right side, pushes, evaluates its left, pops the
//! right into `%rdi`, and operates. That wastes registers and it is correct by
//! construction, which is the right order to do those two things in.
//!
//! FLOATING POINT lives in `%xmm0` under the same rule: an expression leaves
//! its value there, a push spills it through `%rax`, and the integer and the
//! floating stack are the same stack. `float` and `double` keep their own
//! precision rather than everything being widened to double, because C's
//! arithmetic says `float + float` is a `float` and a program can see the
//! difference.
//!
//! INLINE ASSEMBLY is emitted rather than refused - see `asm`, which covers
//! the register, memory, immediate and specific-register constraints and
//! refuses any other BY NAME. An operand understood wrongly puts an
//! instruction on the wrong register and nothing downstream can notice, so
//! there is no fallback in that function on purpose.
//!
//! WHAT IS REFUSED RATHER THAN GUESSED. Passing or returning a struct by value
//! needs System V's eightbyte classification, and this emits a diagnostic for
//! it instead of plausible-looking wrong code. A compiler that silently
//! miscompiles is worse than one that says no: the first costs a day of
//! debugging somebody else's program, and `false-pass-is-a-lie` is the rule
//! this project holds itself to.

use std::fmt::Write as _;

use super::ast::*;
use super::lex::{Loc, Sources};

pub struct Error {
    pub loc: Loc,
    pub message: String,
}

fn err(loc: Loc, m: impl Into<String>) -> Error {
    Error { loc, message: m.into() }
}

/// The integer argument registers, in order, and the sub-register names for
/// each width. System V puts the first six integer arguments here and the rest
/// on the stack.
const ARGS64: [&str; 6] = ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9"];
const ARGS32: [&str; 6] = ["%edi", "%esi", "%edx", "%ecx", "%r8d", "%r9d"];
const ARGS16: [&str; 6] = ["%di", "%si", "%dx", "%cx", "%r8w", "%r9w"];
const ARGS8: [&str; 6] = ["%dil", "%sil", "%dl", "%cl", "%r8b", "%r9b"];

/// The floating-point argument registers. System V counts these separately
/// from the integer ones, so `f(1, 1.0, 2, 2.0)` uses `%rdi`, `%xmm0`, `%rsi`,
/// `%xmm1` - not the fourth register of one list.
const ARGSF: [&str; 8] =
    ["%xmm0", "%xmm1", "%xmm2", "%xmm3", "%xmm4", "%xmm5", "%xmm6", "%xmm7"];

pub struct Gen<'a> {
    out: String,
    types: &'a Types,
    src: &'a Sources,
    label: usize,
    /// The innermost loop's continue and break labels, for `continue` and
    /// `break`. A switch pushes only a break label, which is why these are two
    /// stacks and not one.
    loops: Vec<(usize, usize)>,
    breaks: Vec<usize>,
    /// Depth of pushes since the function's prologue, so the stack can be kept
    /// 16-byte aligned at every call - the ABI requires it and glibc's SSE code
    /// crashes rather than misbehaves when it is wrong.
    depth: usize,
    /// Floating-point constants, as (label, little-endian bytes). There is no
    /// instruction that takes a double as an immediate, so every one of them
    /// has to be a memory operand; they are collected here and emitted once at
    /// the end, deduplicated by their bytes so that a loop comparing against
    /// `0.0` does not grow the object by a word per iteration.
    fconsts: Vec<(String, Vec<u8>)>,
}

pub fn generate(unit: &Unit, types: &Types, src: &Sources) -> Result<String, Error> {
    let mut g = Gen {
        out: String::with_capacity(64 * 1024),
        types,
        src,
        label: 0,
        loops: Vec::new(),
        breaks: Vec::new(),
        depth: 0,
        fconsts: Vec::new(),
    };
    g.unit(unit)?;
    Ok(g.out)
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

    fn push(&mut self) {
        self.emit("push %rax");
        self.depth += 1;
    }

    fn pop(&mut self, reg: &str) {
        let s = format!("pop {reg}");
        self.emit(&s);
        self.depth -= 1;
    }

    // ------------------------------------------------------- floating point

    /// `ss` for a `float`, `sd` for a `double`: the suffix that picks the
    /// scalar single or scalar double form of every SSE instruction.
    fn fs(&self, ty: TypeId) -> &'static str {
        if self.types.size_of(ty) == 4 {
            "ss"
        } else {
            "sd"
        }
    }

    /// Spill `%xmm0` onto the same stack the integer values use. `movq` moves
    /// all 64 bits, which carries a `float`'s 32 unchanged, so one pair of
    /// instructions serves both precisions.
    fn pushf(&mut self) {
        self.emit("movq %xmm0, %rax");
        self.emit("push %rax");
        self.depth += 1;
    }

    fn popf(&mut self, reg: &str) {
        self.emit("pop %rax");
        let s = format!("movq %rax, {reg}");
        self.emit(&s);
        self.depth -= 1;
    }

    /// A floating-point constant, as a label in the pool. There is no
    /// instruction that takes a double as an immediate, so a constant is
    /// always a memory operand. Identical bytes share a label.
    fn fconst(&mut self, bytes: Vec<u8>) -> String {
        if let Some((l, _)) = self.fconsts.iter().find(|(_, b)| *b == bytes) {
            return l.clone();
        }
        let label = format!(".Lfc{}", self.fconsts.len());
        self.fconsts.push((label.clone(), bytes));
        label
    }

    fn fbytes(&self, ty: TypeId, v: f64) -> Vec<u8> {
        if self.types.size_of(ty) == 4 {
            (v as f32).to_le_bytes().to_vec()
        } else {
            v.to_le_bytes().to_vec()
        }
    }

    /// Load a floating constant of `ty` into `reg`.
    fn fload_const(&mut self, ty: TypeId, v: f64, reg: &str) {
        let bytes = self.fbytes(ty, v);
        let label = self.fconst(bytes);
        let s = format!("mov{} {}(%rip), {}", self.fs(ty), label, reg);
        self.emit(&s);
    }

    /// Leave 0 or 1 in `%eax` for "is this value non-zero", for both kinds of
    /// value.
    ///
    /// A NaN IS NON-ZERO. `ucomis*` reports unordered as ZF=1, the same bit it
    /// uses for equal, so `setne` alone would make `if (nan)` false - and in C
    /// it is true, because `nan != 0.0` is true. The parity flag is what
    /// separates the two cases.
    fn truthy(&mut self, ty: TypeId) {
        if !self.types.is_float(ty) {
            self.test_cond(ty);
            self.emit("setne %al");
            self.emit("movzbl %al, %eax");
            return;
        }
        let suf = self.fs(ty);
        self.emit("pxor %xmm1, %xmm1");
        let s = format!("ucomi{suf} %xmm1, %xmm0");
        self.emit(&s);
        self.emit("setne %al");
        self.emit("setp %dl");
        self.emit("or %dl, %al");
        self.emit("movzbl %al, %eax");
    }

    fn unit(&mut self, unit: &Unit) -> Result<(), Error> {
        // AT&T syntax, which is what `as` defaults to and what every other
        // tool in this project prints, so the output stays comparable with
        // `cc -S`. (An earlier version emitted `.intel_syntax noprefix` and
        // then cleared the buffer, which left a directive that was written and
        // thrown away in the same breath.)
        self.raw("  .text");

        for (label, bytes) in &unit.strings {
            self.raw("  .section .rodata");
            let l = format!("{label}:");
            self.raw(&l);
            let d = format!("  .byte {}", bytes.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","));
            self.raw(&d);
        }

        for g in &unit.globals {
            if g.is_extern && matches!(g.init, Init::None) {
                continue;
            }
            self.global(g)?;
        }

        self.raw("  .text");
        // File-scope assembly, before the functions and in the order written.
        for text in &unit.file_asm {
            let lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).collect();
            for line in lines {
                if !line.is_empty() {
                    self.emit(&line);
                }
            }
        }
        for f in &unit.functions {
            self.function(f)?;
        }

        // The floating-point constant pool, after the code, because it is only
        // known once every function has been generated.
        if !self.fconsts.is_empty() {
            self.raw("  .section .rodata");
            let pool = std::mem::take(&mut self.fconsts);
            for (label, bytes) in &pool {
                let a = format!("  .align {}", bytes.len().max(4));
                self.raw(&a);
                let l = format!("{label}:");
                self.raw(&l);
                let d = format!(
                    "  .byte {}",
                    bytes.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(",")
                );
                self.raw(&d);
            }
            self.fconsts = pool;
        }
        Ok(())
    }

    fn global(&mut self, g: &Global) -> Result<(), Error> {
        let size = self.types.size_of(g.ty).max(1);
        let align = self.types.align_of(g.ty).max(1);
        if !g.is_static {
            let s = format!("  .globl {}", g.name);
            self.raw(&s);
        }
        let zero = matches!(g.init, Init::None);
        let sect = if zero { "  .bss" } else { "  .data" };
        self.raw(sect);
        let a = format!("  .align {align}");
        self.raw(&a);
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
    /// any gap. The gaps matter: a struct initialiser that skips a member must
    /// still place the next one at its real offset.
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
                let take = b.len().min((limit.saturating_sub(*written)) as usize);
                if take > 0 {
                    let d = format!(
                        "  .byte {}",
                        b[..take].iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
                    );
                    self.raw(&d);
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
                    format!("  .quad {name}")
                } else {
                    format!("  .quad {name}+{addend}")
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

    fn function(&mut self, f: &Function) -> Result<(), Error> {
        // Frame layout: parameters and locals get offsets below %rbp, each
        // aligned to its own requirement, and the total rounded to 16.
        let mut offsets = vec![0i64; f.locals.len()];
        let mut off: i64 = 0;
        for (i, l) in f.locals.iter().enumerate() {
            let size = self.types.size_of(l.ty).max(1) as i64;
            let align = self.types.align_of(l.ty).max(1) as i64;
            off += size;
            off = (off + align - 1) / align * align;
            offsets[i] = -off;
        }
        // A VARIADIC FUNCTION NEEDS A REGISTER SAVE AREA: six integer
        // registers (48 bytes) then eight vector ones (128), which is where
        // `va_arg` reads the arguments that arrived in registers from. It is
        // 16-byte aligned because the vector half is stored with `movaps`,
        // which faults on a misaligned address rather than being slow.
        let fty = self.types.as_func(f.ty);
        let variadic = fty.map(|x| x.variadic).unwrap_or(false);
        let mut va_base: i64 = 0;
        if variadic {
            off = (off + 15) / 16 * 16;
            off += 176;
            va_base = -off;
        }
        let frame = ((off + 15) / 16 * 16) as u64;

        if !f.is_static {
            let s = format!("  .globl {}", f.name);
            self.raw(&s);
        }
        self.raw("  .text");
        let t = format!("  .type {}, @function", f.name);
        self.raw(&t);
        let l = format!("{}:", f.name);
        self.raw(&l);
        self.emit("push %rbp");
        self.emit("mov %rsp, %rbp");
        if frame > 0 {
            let s = format!("sub ${frame}, %rsp");
            self.emit(&s);
        }
        self.depth = 0;

        // Parameters arrive in registers; a function's body only knows frame
        // slots, so they are stored on entry.
        //
        // In a variadic function the registers are ALSO spilled wholesale to
        // the save area, named parameters included: `va_start` then just sets
        // its offsets past the named ones. The vector half is stored only when
        // %al says the caller passed vector arguments, which is what %al is
        // for - 128 bytes of stores on every call to a function nobody passed
        // a double to is what the branch exists to avoid, and gcc branches
        // here too.
        if variadic {
            for (k, r) in ARGS64.iter().enumerate() {
                let s = format!("mov {}, {}(%rbp)", r, va_base + 8 * k as i64);
                self.emit(&s);
            }
            let n = self.next_label();
            self.emit("test %al, %al");
            let j = format!("je .Lnofp{n}");
            self.emit(&j);
            for k in 0..8 {
                let s = format!("movaps %xmm{}, {}(%rbp)", k, va_base + 48 + 16 * k as i64);
                self.emit(&s);
            }
            let l = format!(".Lnofp{n}:");
            self.raw(&l);
        }
        // The two register files are counted separately, so a float parameter
        // does not consume an integer register or the other way round.
        let mut ni = 0usize;
        let mut nf = 0usize;
        let mut stack_params = 0usize;
        for i in 0..f.params {
            let ty = f.locals[i].ty;
            if self.types.is_float(ty) {
                if nf >= 8 {
                    offsets[i] = 16 + 8 * stack_params as i64;
                    stack_params += 1;
                    continue;
                }
                let s = format!("mov{} {}, {}(%rbp)", self.fs(ty), ARGSF[nf], offsets[i]);
                self.emit(&s);
                nf += 1;
                continue;
            }
            if matches!(self.types.kind(ty), TyKind::Record(_)) {
                return Err(err(
                    f.loc,
                    format!(
                        "`{}` takes a struct by value, which needs System V's eightbyte classification",
                        f.name
                    ),
                ));
            }
            if ni >= 6 {
                // A PARAMETER PAST THE SIXTH ARRIVES ON THE STACK, just above
                // the saved %rbp and the return address, one eightbyte each.
                // Rather than copying it into a frame slot, the parameter IS
                // that slot: its offset is positive instead of negative, and
                // everything else in the compiler goes on treating it as an
                // ordinary local. A narrow parameter sits in the low bytes of
                // its eightbyte, which is what little-endian means, so reading
                // one byte from the same address is right.
                offsets[i] = 16 + 8 * stack_params as i64;
                stack_params += 1;
                continue;
            }
            let size = self.types.size_of(ty);
            let s = match size {
                1 => format!("mov {}, {}(%rbp)", ARGS8[ni], offsets[i]),
                2 => format!("mov {}, {}(%rbp)", ARGS16[ni], offsets[i]),
                4 => format!("mov {}, {}(%rbp)", ARGS32[ni], offsets[i]),
                _ => format!("mov {}, {}(%rbp)", ARGS64[ni], offsets[i]),
            };
            self.emit(&s);
            ni += 1;
        }

        // Where `va_start` must start reading: past the named parameters of
        // each kind, counted separately.
        let mut named_gp = 0usize;
        let mut named_fp = 0usize;
        for i in 0..f.params {
            if self.types.is_float(f.locals[i].ty) {
                named_fp += 1;
            } else {
                named_gp += 1;
            }
        }
        let fctx = Fn {
            locals: &f.locals,
            offsets: &offsets,
            name: &f.name,
            va_base,
            named_gp,
            named_fp,
        };
        for s in &f.body {
            self.stmt(s, &fctx)?;
        }

        // A function that runs off the end returns 0, which is what `main` is
        // allowed to do and what every other function gets for free.
        let e = format!(".Lret.{}:", f.name);
        self.raw(&e);
        self.emit("mov %rbp, %rsp");
        self.emit("pop %rbp");
        self.emit("ret");
        self.raw("");
        Ok(())
    }

    // ------------------------------------------------------------ statements

    fn stmt(&mut self, s: &Stmt, f: &Fn) -> Result<(), Error> {
        match s {
            Stmt::Nothing => Ok(()),
            Stmt::Asm(a) => self.asm(a, f),
            Stmt::Zero(i) => {
                // A block fill. `rep stosb` clobbers %rdi, %rcx and %rax, none
                // of which is live between statements in this machine model.
                // The direction flag is guaranteed clear by the ABI on entry
                // and nothing here ever sets it.
                let size = self.types.size_of(f.locals[*i].ty);
                if size == 0 {
                    return Ok(());
                }
                let s = format!("lea {}(%rbp), %rdi", f.offsets[*i]);
                self.emit(&s);
                let s = format!("mov ${size}, %rcx");
                self.emit(&s);
                self.emit("xor %eax, %eax");
                self.emit("rep stosb");
                Ok(())
            }
            Stmt::Expr(e) => {
                self.expr(e, f)?;
                Ok(())
            }
            Stmt::Block(b) => {
                for s in b {
                    self.stmt(s, f)?;
                }
                Ok(())
            }
            Stmt::Return(None) => {
                let j = format!("jmp .Lret.{}", f.name);
                self.emit(&j);
                Ok(())
            }
            Stmt::Return(Some(e)) => {
                self.expr(e, f)?;
                let j = format!("jmp .Lret.{}", f.name);
                self.emit(&j);
                Ok(())
            }
            Stmt::If(c, then, els) => {
                let n = self.next_label();
                self.expr(c, f)?;
                self.test_cond(c.ty);
                let j = format!("je .Lelse{n}");
                self.emit(&j);
                self.stmt(then, f)?;
                let j = format!("jmp .Lend{n}");
                self.emit(&j);
                let l = format!(".Lelse{n}:");
                self.raw(&l);
                if let Some(e) = els {
                    self.stmt(e, f)?;
                }
                let l = format!(".Lend{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::While(c, body) => {
                let n = self.next_label();
                let l = format!(".Lbegin{n}:");
                self.raw(&l);
                self.expr(c, f)?;
                self.test_cond(c.ty);
                let j = format!("je .Lend{n}");
                self.emit(&j);
                self.loops.push((n, n));
                self.breaks.push(n);
                self.stmt(body, f)?;
                self.loops.pop();
                self.breaks.pop();
                let l = format!(".Lcont{n}:");
                self.raw(&l);
                let j = format!("jmp .Lbegin{n}");
                self.emit(&j);
                let l = format!(".Lend{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::DoWhile(body, c) => {
                let n = self.next_label();
                let l = format!(".Lbegin{n}:");
                self.raw(&l);
                self.loops.push((n, n));
                self.breaks.push(n);
                self.stmt(body, f)?;
                self.loops.pop();
                self.breaks.pop();
                let l = format!(".Lcont{n}:");
                self.raw(&l);
                self.expr(c, f)?;
                self.test_cond(c.ty);
                let j = format!("jne .Lbegin{n}");
                self.emit(&j);
                let l = format!(".Lend{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::For(init, cond, step, body) => {
                let n = self.next_label();
                if let Some(i) = init {
                    self.stmt(i, f)?;
                }
                let l = format!(".Lbegin{n}:");
                self.raw(&l);
                if let Some(c) = cond {
                    self.expr(c, f)?;
                    self.test_cond(c.ty);
                    let j = format!("je .Lend{n}");
                    self.emit(&j);
                }
                self.loops.push((n, n));
                self.breaks.push(n);
                self.stmt(body, f)?;
                self.loops.pop();
                self.breaks.pop();
                // `continue` jumps HERE, to the step, not to the condition.
                let l = format!(".Lcont{n}:");
                self.raw(&l);
                if let Some(s) = step {
                    self.expr(s, f)?;
                }
                let j = format!("jmp .Lbegin{n}");
                self.emit(&j);
                let l = format!(".Lend{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::Switch(c, body, cases, dflt) => {
                let n = self.next_label();
                self.expr(c, f)?;
                // A chain of compares. A jump table would be faster and is an
                // optimisation; this is the version that is obviously right.
                for (value, label) in cases {
                    let s = if self.types.size_of(c.ty) == 8 {
                        format!("cmp ${value}, %rax")
                    } else {
                        format!("cmp ${value}, %eax")
                    };
                    self.emit(&s);
                    let j = format!("je .Lcase{label}");
                    self.emit(&j);
                }
                match dflt {
                    Some(d) => {
                        let j = format!("jmp .Lcase{d}");
                        self.emit(&j);
                    }
                    None => {
                        let j = format!("jmp .Lend{n}");
                        self.emit(&j);
                    }
                }
                self.breaks.push(n);
                self.stmt(body, f)?;
                self.breaks.pop();
                let l = format!(".Lend{n}:");
                self.raw(&l);
                Ok(())
            }
            Stmt::Case(id, body) | Stmt::Default(id, body) => {
                let l = format!(".Lcase{id}:");
                self.raw(&l);
                self.stmt(body, f)
            }
            Stmt::Break => match self.breaks.last() {
                Some(n) => {
                    let j = format!("jmp .Lend{n}");
                    self.emit(&j);
                    Ok(())
                }
                None => Err(err(Loc::new(super::lex::FileId(0), 0, 0), "`break` outside a loop or switch")),
            },
            Stmt::Continue => match self.loops.last() {
                Some((n, _)) => {
                    let j = format!("jmp .Lcont{n}");
                    self.emit(&j);
                    Ok(())
                }
                None => Err(err(Loc::new(super::lex::FileId(0), 0, 0), "`continue` outside a loop")),
            },
            Stmt::Goto(name) => {
                let j = format!("jmp .Luser.{}.{}", f.name, name);
                self.emit(&j);
                Ok(())
            }
            Stmt::Label(name, body) => {
                // Scoped to the function, so two functions may use the same
                // label name - which they routinely do (`done:`, `error:`).
                let l = format!(".Luser.{}.{}:", f.name, name);
                self.raw(&l);
                self.stmt(body, f)
            }
        }
    }

    /// Set the flags from the value in hand, so a following `je` jumps when it
    /// is zero. Comparing only `%eax` when the value is a 64-bit pointer makes
    /// `if (p)` wrong for any pointer whose low 32 bits are zero, which is why
    /// the width is read from the type rather than assumed.
    fn test_cond(&mut self, ty: TypeId) {
        if self.types.is_float(ty) {
            // A float condition goes through `truthy`, which knows what to do
            // about NaN, and then is tested as the integer 0 or 1 it produced.
            self.truthy(ty);
            self.emit("cmp $0, %eax");
            return;
        }
        if self.types.size_of(ty) == 8 || self.types.is_ptr(ty) {
            self.emit("cmp $0, %rax");
        } else {
            self.emit("cmp $0, %eax");
        }
    }

    // ----------------------------------------------------------- expressions

    /// The ADDRESS of a place, in %rax.
    fn addr(&mut self, e: &Expr, f: &Fn) -> Result<(), Error> {
        match &e.kind {
            ExprKind::Local(i) => {
                let s = format!("lea {}(%rbp), %rax", f.offsets[*i]);
                self.emit(&s);
                Ok(())
            }
            ExprKind::Global(name) => {
                // Through the GOT-less PIE-safe form: a RIP-relative lea works
                // for anything in this object and for anything the linker can
                // resolve directly.
                let s = format!("lea {name}(%rip), %rax");
                self.emit(&s);
                Ok(())
            }
            ExprKind::Deref(inner) => self.expr(inner, f),
            ExprKind::Member(base, idx) => {
                self.addr(base, f)?;
                let TyKind::Record(r) = *self.types.kind(base.ty) else {
                    return Err(err(e.loc, "member access on a non-record"));
                };
                let fld = &self.types.records[r].fields[*idx];
                if fld.bit_width.is_some() {
                    return Err(err(
                        e.loc,
                        "taking the address of, or assigning to, a bit-field is not implemented",
                    ));
                }
                let off = fld.offset;
                if off != 0 {
                    let s = format!("add ${off}, %rax");
                    self.emit(&s);
                }
                Ok(())
            }
            _ => Err(err(e.loc, "this expression has no address")),
        }
    }

    fn load(&mut self, ty: TypeId, loc: Loc) -> Result<(), Error> {
        if matches!(self.types.kind(ty), TyKind::Array(..) | TyKind::Func(_)) {
            // An array's value IS its address; there is nothing to load.
            return Ok(());
        }
        if matches!(self.types.kind(ty), TyKind::Record(_)) {
            // A struct rvalue would have to be copied somewhere. Refused
            // rather than loading its first eight bytes and calling it the
            // struct.
            return Err(err(loc, "reading a whole struct by value is not implemented"));
        }
        if self.types.is_float(ty) {
            let s = format!("mov{} (%rax), %xmm0", self.fs(ty));
            self.emit(&s);
            return Ok(());
        }
        let signed = self.types.is_signed(ty);
        let s = match (self.types.size_of(ty), signed) {
            (1, true) => "movsbl (%rax), %eax",
            (1, false) => "movzbl (%rax), %eax",
            (2, true) => "movswl (%rax), %eax",
            (2, false) => "movzwl (%rax), %eax",
            (4, _) => "movl (%rax), %eax",
            _ => "mov (%rax), %rax",
        };
        self.emit(s);
        Ok(())
    }

    fn store(&mut self, ty: TypeId, loc: Loc) -> Result<(), Error> {
        // The value is in %rax and the destination address on the stack.
        self.pop("%rdi");
        if matches!(self.types.kind(ty), TyKind::Record(_)) {
            let size = self.types.size_of(ty);
            // A struct assignment is a copy. Byte at a time: correct, and slow
            // in a way a later pass can fix without changing what it means.
            for k in 0..size {
                let s = format!("mov {k}(%rax), %r10b");
                self.emit(&s);
                let s = format!("mov %r10b, {k}(%rdi)");
                self.emit(&s);
            }
            return Ok(());
        }
        if self.types.is_float(ty) {
            let s = format!("mov{} %xmm0, (%rdi)", self.fs(ty));
            self.emit(&s);
            return Ok(());
        }
        let s = match self.types.size_of(ty) {
            1 => "mov %al, (%rdi)",
            2 => "mov %ax, (%rdi)",
            4 => "mov %eax, (%rdi)",
            _ => "mov %rax, (%rdi)",
        };
        self.emit(s);
        Ok(())
    }

    fn expr(&mut self, e: &Expr, f: &Fn) -> Result<(), Error> {
        match &e.kind {
            ExprKind::Int(v) => {
                let s = format!("mov ${v}, %rax");
                self.emit(&s);
                Ok(())
            }
            ExprKind::Float(v) => {
                self.fload_const(e.ty, *v, "%xmm0");
                Ok(())
            }
            ExprKind::Str(_) => Err(err(e.loc, "a string literal should have become a global")),
            ExprKind::Local(_) | ExprKind::Global(_) | ExprKind::Member(..) => {
                // A place used as a value only reaches here for an array or a
                // function, whose value is its address.
                self.addr(e, f)
            }
            ExprKind::Load(inner) => {
                self.addr(inner, f)?;
                self.load(e.ty, e.loc)
            }
            ExprKind::Addr(inner) => self.addr(inner, f),
            ExprKind::Deref(inner) => {
                // A bare deref as a VALUE happens for an array member: the
                // value is the address.
                self.expr(inner, f)?;
                if matches!(self.types.kind(e.ty), TyKind::Array(..)) {
                    return Ok(());
                }
                self.load(e.ty, e.loc)
            }
            ExprKind::Assign(lhs, rhs) => {
                self.addr(lhs, f)?;
                self.push();
                // A STRUCT ASSIGNMENT IS A COPY, so the right side wants its
                // ADDRESS and not its value. The parser wraps every rvalue in
                // a `Load`, and loading a struct is refused - correctly, since
                // a struct does not fit in a register - so `b = a;` failed
                // with "reading a whole struct by value is not implemented".
                // `store` already copies record bytes from (%rax) to (%rdi);
                // all that was missing was handing it an address.
                if matches!(self.types.kind(lhs.ty), TyKind::Record(_)) {
                    match &rhs.kind {
                        ExprKind::Load(inner) => self.addr(inner, f)?,
                        // `buf = uv_buf_init(NULL, 0);` - the right side is a
                        // struct arriving in registers, with no address to
                        // copy from. It used to reach `addr` and come out as
                        // "this expression has no address", which is true and
                        // tells nobody what is wrong. It is the same
                        // eightbyte-classification gap as returning one, and
                        // says so now: two of libuv's units stop here.
                        ExprKind::Call(..) => {
                            return Err(err(
                                e.loc,
                                "assigning a struct returned by value needs System V's eightbyte classification, which is not implemented",
                            ))
                        }
                        _ => self.addr(rhs, f)?,
                    }
                } else {
                    self.expr(rhs, f)?;
                }
                self.store(lhs.ty, e.loc)?;
                Ok(())
            }
            ExprKind::Comma(a, b) => {
                self.expr(a, f)?;
                self.expr(b, f)
            }
            ExprKind::Cast(inner) => {
                self.expr(inner, f)?;
                self.cast(inner.ty, e.ty, e.loc)
            }
            ExprKind::Unary(op, a) => {
                self.expr(a, f)?;
                // Keyed on the OPERAND's type and not the result's: `!d` is an
                // int, so `e.ty` says nothing about which registers hold the
                // value being operated on.
                if self.types.is_float(a.ty) {
                    match op {
                        // THE SIGN BIT, FLIPPED - not `0 - x`. Subtracting from
                        // zero gets `-0.0` wrong: `0.0 - 0.0` is `+0.0`, while
                        // `-0.0` must keep its sign, and a program can see the
                        // difference through `signbit` or a division.
                        UnOp::Neg => {
                            let bytes = if self.types.size_of(a.ty) == 4 {
                                0x8000_0000u32.to_le_bytes().to_vec()
                            } else {
                                0x8000_0000_0000_0000u64.to_le_bytes().to_vec()
                            };
                            let label = self.fconst(bytes);
                            let s =
                                format!("mov{} {}(%rip), %xmm1", self.fs(a.ty), label);
                            self.emit(&s);
                            self.emit("xorps %xmm1, %xmm0");
                        }
                        UnOp::Not => {
                            self.truthy(a.ty);
                            self.emit("xor $1, %eax");
                        }
                        UnOp::BitNot => {
                            return Err(err(
                                e.loc,
                                "`~` has no meaning on a floating-point value",
                            ))
                        }
                    }
                    return Ok(());
                }
                match op {
                    UnOp::Neg => {
                        if self.types.size_of(e.ty) == 8 {
                            self.emit("neg %rax");
                        } else {
                            self.emit("neg %eax");
                        }
                    }
                    UnOp::BitNot => {
                        if self.types.size_of(e.ty) == 8 {
                            self.emit("not %rax");
                        } else {
                            self.emit("not %eax");
                        }
                    }
                    UnOp::Not => {
                        self.test_cond(a.ty);
                        self.emit("sete %al");
                        self.emit("movzbl %al, %eax");
                    }
                }
                Ok(())
            }
            ExprKind::PostIncDec(place, delta) if self.types.is_float(place.ty) => {
                // `d++` on a double. Same shape as the integer case: address
                // on the stack, old value kept, new value stored, old value
                // produced.
                let ty = place.ty;
                let suf = self.fs(ty);
                self.addr(place, f)?;
                self.push();
                self.addr(place, f)?;
                self.load(ty, e.loc)?;
                self.pushf();
                self.fload_const(ty, 1.0, "%xmm1");
                let m = if *delta < 0 { "sub" } else { "add" };
                let s = format!("{m}{suf} %xmm1, %xmm0");
                self.emit(&s);
                self.popf("%xmm2");
                self.pop("%rdi");
                let s = format!("mov{suf} %xmm0, (%rdi)");
                self.emit(&s);
                self.emit("movaps %xmm2, %xmm0");
                Ok(())
            }
            ExprKind::PostIncDec(place, delta) => {
                // The old value is the result, so it is kept while the new one
                // is stored. For a pointer the step is the element size, which
                // the parser did not scale because this node carries the raw
                // delta.
                let step = match self.types.target(place.ty) {
                    Some(t) if self.types.is_ptr(place.ty) => {
                        self.types.size_of(t).max(1) as i64 * delta
                    }
                    _ => *delta,
                };
                self.addr(place, f)?;
                self.push();
                self.addr(place, f)?;
                self.load(place.ty, e.loc)?;
                self.push();
                let s = format!("add ${step}, %rax");
                self.emit(&s);
                self.pop("%r11");
                // %rax has the new value, %r11 the old, and the address is
                // below. Store the new, then produce the old.
                self.pop("%rdi");
                let st = match self.types.size_of(place.ty) {
                    1 => "mov %al, (%rdi)",
                    2 => "mov %ax, (%rdi)",
                    4 => "mov %eax, (%rdi)",
                    _ => "mov %rax, (%rdi)",
                };
                self.emit(st);
                self.emit("mov %r11, %rax");
                Ok(())
            }
            ExprKind::Cond(c, a, b) => {
                let n = self.next_label();
                self.expr(c, f)?;
                self.test_cond(c.ty);
                let j = format!("je .Lcelse{n}");
                self.emit(&j);
                self.expr(a, f)?;
                let j = format!("jmp .Lcend{n}");
                self.emit(&j);
                let l = format!(".Lcelse{n}:");
                self.raw(&l);
                self.expr(b, f)?;
                let l = format!(".Lcend{n}:");
                self.raw(&l);
                Ok(())
            }
            ExprKind::StmtExpr(body, value) => {
                // The statements, then the value - which is just a statement
                // list inside an expression, and needs nothing new from the
                // machine model.
                for s in body {
                    self.stmt(s, f)?;
                }
                self.expr(value, f)
            }
            ExprKind::VaStart(ap) => {
                // Fill in the four fields of the `__va_list_tag` whose address
                // the operand produces. The offsets are the ABI's: gp_offset
                // at 0, fp_offset at 4, overflow_arg_area at 8,
                // reg_save_area at 16.
                self.expr(ap, f)?;
                let gp = 8 * f.named_gp;
                let fp = 48 + 16 * f.named_fp;
                let s = format!("movl ${gp}, (%rax)");
                self.emit(&s);
                let s = format!("movl ${fp}, 4(%rax)");
                self.emit(&s);
                // The arguments that did not fit in registers start just above
                // the saved %rbp and the return address.
                self.emit("lea 16(%rbp), %rdi");
                self.emit("mov %rdi, 8(%rax)");
                let s = format!("lea {}(%rbp), %rdi", f.va_base);
                self.emit(&s);
                self.emit("mov %rdi, 16(%rax)");
                Ok(())
            }
            ExprKind::VaArg(ap) => {
                if matches!(self.types.kind(e.ty), TyKind::Record(_)) {
                    return Err(err(
                        e.loc,
                        "`va_arg` of a struct needs System V's eightbyte classification",
                    ));
                }
                let is_f = self.types.is_float(e.ty);
                // A float argument's slot in the save area is 16 bytes wide
                // and the area's vector half ends at 176; an integer one is 8
                // wide and its half ends at 48. Past that, the argument came
                // on the stack and the overflow pointer walks forward 8 bytes
                // at a time.
                let (field, limit, step) = if is_f { (4, 176, 16) } else { (0, 48, 8) };
                let n = self.next_label();
                self.expr(ap, f)?;
                let s = format!("mov {field}(%rax), %ecx");
                self.emit(&s);
                let s = format!("cmp ${limit}, %ecx");
                self.emit(&s);
                let j = format!("jae .Lvao{n}");
                self.emit(&j);
                self.emit("mov 16(%rax), %rdx");
                self.emit("add %rcx, %rdx");
                let s = format!("add ${step}, %ecx");
                self.emit(&s);
                let s = format!("mov %ecx, {field}(%rax)");
                self.emit(&s);
                let j = format!("jmp .Lvad{n}");
                self.emit(&j);
                let l = format!(".Lvao{n}:");
                self.raw(&l);
                self.emit("mov 8(%rax), %rdx");
                self.emit("lea 8(%rdx), %rcx");
                self.emit("mov %rcx, 8(%rax)");
                let l = format!(".Lvad{n}:");
                self.raw(&l);
                self.emit("mov %rdx, %rax");
                self.load(e.ty, e.loc)
            }
            ExprKind::Atomic(op, ptr, val, exp) => self.atomic(*op, ptr, val, exp.as_deref(), e, f),
            ExprKind::Bin(op, a, b) => self.binary(*op, a, b, e, f),
            ExprKind::Call(callee, args) => self.call(callee, args, e, f),
        }
    }

    fn cast(&mut self, from: TypeId, to: TypeId, loc: Loc) -> Result<(), Error> {
        if self.types.is_void(to) {
            return Ok(());
        }
        if self.types.is_float(from) || self.types.is_float(to) {
            return self.fcast(from, to, loc);
        }
        // _Bool is 0 or 1, never the truncated value.
        if matches!(self.types.kind(to), TyKind::Int(IntKind::Bool, _)) {
            self.test_cond(from);
            self.emit("setne %al");
            self.emit("movzbl %al, %eax");
            return Ok(());
        }
        let size = self.types.size_of(to);
        let signed = self.types.is_signed(to);
        let s = match (size, signed) {
            (1, true) => "movsbl %al, %eax",
            (1, false) => "movzbl %al, %eax",
            (2, true) => "movswl %ax, %eax",
            (2, false) => "movzwl %ax, %eax",
            // Narrowing to 32 bits clears the top half, which is the
            // conversion. Widening a signed 32 to 64 needs the sign.
            (4, _) => "mov %eax, %eax",
            (8, true) if self.types.size_of(from) < 8 => "movsx %eax, %rax",
            (8, false) if self.types.size_of(from) < 8 => "mov %eax, %eax",
            _ => return Ok(()),
        };
        self.emit(s);
        Ok(())
    }

    /// Every conversion with a floating-point type on one side of it.
    ///
    /// THE UNSIGNED 64-BIT CASES ARE THE ONLY HARD ONES. x86-64 has no
    /// instruction that converts between a double and an unsigned 64-bit
    /// integer: `cvtsi2sd` and `cvttsd2si` are both signed, so a `u64` above
    /// 2^63 and a double above 2^63 each need a correction around them. Every
    /// other width goes through a 64-bit signed conversion, where it fits
    /// exactly.
    fn fcast(&mut self, from: TypeId, to: TypeId, loc: Loc) -> Result<(), Error> {
        let fi = self.types.is_float(from);
        let fo = self.types.is_float(to);

        if fi && fo {
            // float <-> double, or nothing at all.
            let (sf, st) = (self.types.size_of(from), self.types.size_of(to));
            if sf == st {
                return Ok(());
            }
            let s = if st == 8 {
                "cvtss2sd %xmm0, %xmm0"
            } else {
                "cvtsd2ss %xmm0, %xmm0"
            };
            self.emit(s);
            return Ok(());
        }

        if fi {
            // float -> integer. `_Bool` is a comparison, not a conversion:
            // `(_Bool)0.4` is 1, where a truncating conversion would give 0.
            if matches!(self.types.kind(to), TyKind::Int(IntKind::Bool, _)) {
                self.truthy(from);
                return Ok(());
            }
            if !self.types.is_integer(to) && !self.types.is_ptr(to) {
                return Err(err(loc, format!("cannot convert a floating-point value to {}", self.types.name_of(to))));
            }
            let suf = self.fs(from);
            let size = self.types.size_of(to);
            let signed = self.types.is_signed(to);
            if size == 8 && !signed {
                // An unsigned 64-bit target. Below 2^63 the signed instruction
                // is exact; at or above it, subtract 2^63, convert, and put the
                // bit back by hand.
                let n = self.next_label();
                self.fload_const(from, 9223372036854775808.0, "%xmm1");
                let s = format!("comi{suf} %xmm1, %xmm0");
                self.emit(&s);
                let j = format!("jae .Lfu{n}");
                self.emit(&j);
                let s = format!("cvtt{suf}2si %xmm0, %rax");
                self.emit(&s);
                let j = format!("jmp .Lfud{n}");
                self.emit(&j);
                let l = format!(".Lfu{n}:");
                self.raw(&l);
                let s = format!("sub{suf} %xmm1, %xmm0");
                self.emit(&s);
                let s = format!("cvtt{suf}2si %xmm0, %rax");
                self.emit(&s);
                self.emit("btc $63, %rax");
                let l = format!(".Lfud{n}:");
                self.raw(&l);
                return Ok(());
            }
            // Everything else: convert to a 64-bit signed integer, which holds
            // any value the narrower target can, then narrow.
            let s = format!("cvtt{suf}2si %xmm0, %rax");
            self.emit(&s);
            let narrow = match (size, signed) {
                (1, true) => "movsbl %al, %eax",
                (1, false) => "movzbl %al, %eax",
                (2, true) => "movswl %ax, %eax",
                (2, false) => "movzwl %ax, %eax",
                (4, _) => "mov %eax, %eax",
                _ => return Ok(()),
            };
            self.emit(narrow);
            return Ok(());
        }

        // integer -> float.
        if !self.types.is_integer(from) && !self.types.is_ptr(from) {
            return Err(err(loc, format!("cannot convert {} to a floating-point value", self.types.name_of(from))));
        }
        let suf = self.fs(to);
        let size = self.types.size_of(from);
        let signed = self.types.is_signed(from) && !self.types.is_ptr(from);
        if size == 8 && !signed {
            // An unsigned 64-bit source. Halve it, convert, and double the
            // result: the halving loses at most the low bit, which is put back
            // first. This is the sequence gcc emits, and it is exact.
            let n = self.next_label();
            self.emit("test %rax, %rax");
            let j = format!("js .Lif{n}");
            self.emit(&j);
            let s = format!("cvtsi2{suf}q %rax, %xmm0");
            self.emit(&s);
            let j = format!("jmp .Lifd{n}");
            self.emit(&j);
            let l = format!(".Lif{n}:");
            self.raw(&l);
            self.emit("mov %rax, %rdx");
            self.emit("shr %rdx");
            self.emit("and $1, %eax");
            self.emit("or %rax, %rdx");
            let s = format!("cvtsi2{suf}q %rdx, %xmm0");
            self.emit(&s);
            let s = format!("add{suf} %xmm0, %xmm0");
            self.emit(&s);
            let l = format!(".Lifd{n}:");
            self.raw(&l);
            return Ok(());
        }
        if size == 8 || !signed {
            // A 64-bit signed source converts directly; an unsigned source
            // narrower than 64 bits is zero-extended into one, where it is
            // exact and positive.
            if size < 8 {
                self.emit("mov %eax, %eax");
            }
            let s = format!("cvtsi2{suf}q %rax, %xmm0");
            self.emit(&s);
            return Ok(());
        }
        // A signed source of 32 bits or fewer. Loads and casts already leave
        // such a value sign-extended in %eax.
        let s = format!("cvtsi2{suf}l %eax, %xmm0");
        self.emit(&s);
        Ok(())
    }

    fn binary(
        &mut self,
        op: BinOp,
        a: &Expr,
        b: &Expr,
        e: &Expr,
        f: &Fn,
    ) -> Result<(), Error> {
        // Short circuit first: both sides must not be evaluated.
        if matches!(op, BinOp::LogAnd | BinOp::LogOr) {
            let n = self.next_label();
            self.expr(a, f)?;
            self.test_cond(a.ty);
            let j = if matches!(op, BinOp::LogAnd) {
                format!("je .Lfalse{n}")
            } else {
                format!("jne .Ltrue{n}")
            };
            self.emit(&j);
            self.expr(b, f)?;
            self.test_cond(b.ty);
            let j = if matches!(op, BinOp::LogAnd) {
                format!("je .Lfalse{n}")
            } else {
                format!("jne .Ltrue{n}")
            };
            self.emit(&j);
            if matches!(op, BinOp::LogAnd) {
                self.emit("mov $1, %rax");
                let j = format!("jmp .Llend{n}");
                self.emit(&j);
                let l = format!(".Lfalse{n}:");
                self.raw(&l);
                self.emit("mov $0, %rax");
            } else {
                self.emit("mov $0, %rax");
                let j = format!("jmp .Llend{n}");
                self.emit(&j);
                let l = format!(".Ltrue{n}:");
                self.raw(&l);
                self.emit("mov $1, %rax");
            }
            let l = format!(".Llend{n}:");
            self.raw(&l);
            return Ok(());
        }

        if self.types.is_float(a.ty) || self.types.is_float(b.ty) {
            return self.fbinary(op, a, b, e, f);
        }

        // Right first, then left, so the left ends up in %rax where the
        // division and shift instructions need it.
        self.expr(b, f)?;
        self.push();
        self.expr(a, f)?;
        self.pop("%rdi");

        let wide = self.types.size_of(a.ty).max(self.types.size_of(b.ty)) == 8
            || self.types.is_ptr(a.ty)
            || self.types.is_ptr(b.ty);
        let (ax, di) = if wide { ("%rax", "%rdi") } else { ("%eax", "%edi") };
        let signed = self.types.is_signed(a.ty) || self.types.is_ptr(a.ty);

        match op {
            BinOp::Add => {
                let s = format!("add {di}, {ax}");
                self.emit(&s);
            }
            BinOp::Sub => {
                let s = format!("sub {di}, {ax}");
                self.emit(&s);
            }
            BinOp::Mul => {
                let s = format!("imul {di}, {ax}");
                self.emit(&s);
            }
            BinOp::Div | BinOp::Rem => {
                // cqo/cdq sign-extends into the high half; an unsigned divide
                // must zero it instead. Getting this backwards turns a small
                // negative dividend into an enormous positive one.
                if signed {
                    if wide {
                        self.emit("cqo");
                    } else {
                        self.emit("cdq");
                    }
                    let s = format!("idiv {di}");
                    self.emit(&s);
                } else {
                    if wide {
                        self.emit("mov $0, %rdx");
                    } else {
                        self.emit("mov $0, %edx");
                    }
                    let s = format!("div {di}");
                    self.emit(&s);
                }
                if matches!(op, BinOp::Rem) {
                    if wide {
                        self.emit("mov %rdx, %rax");
                    } else {
                        self.emit("mov %edx, %eax");
                    }
                }
            }
            BinOp::And => {
                let s = format!("and {di}, {ax}");
                self.emit(&s);
            }
            BinOp::Or => {
                let s = format!("or {di}, {ax}");
                self.emit(&s);
            }
            BinOp::Xor => {
                let s = format!("xor {di}, {ax}");
                self.emit(&s);
            }
            BinOp::Shl | BinOp::Shr => {
                self.emit("mov %rdi, %rcx");
                let s = match (op, signed, wide) {
                    (BinOp::Shl, _, true) => "shl %cl, %rax",
                    (BinOp::Shl, _, false) => "shl %cl, %eax",
                    (_, true, true) => "sar %cl, %rax",
                    (_, true, false) => "sar %cl, %eax",
                    (_, false, true) => "shr %cl, %rax",
                    (_, false, false) => "shr %cl, %eax",
                };
                self.emit(s);
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let s = format!("cmp {di}, {ax}");
                self.emit(&s);
                // The unsigned conditions are different instructions, not a
                // different interpretation of the same ones.
                let cc = match (op, signed) {
                    (BinOp::Eq, _) => "sete",
                    (BinOp::Ne, _) => "setne",
                    (BinOp::Lt, true) => "setl",
                    (BinOp::Le, true) => "setle",
                    (BinOp::Gt, true) => "setg",
                    (BinOp::Ge, true) => "setge",
                    (BinOp::Lt, false) => "setb",
                    (BinOp::Le, false) => "setbe",
                    (BinOp::Gt, false) => "seta",
                    (BinOp::Ge, false) => "setae",
                    // Not reachable: the outer match already selected a
                    // comparison. Written out rather than left as a wildcard,
                    // so that adding a comparison operator to BinOp fails to
                    // compile here instead of silently emitting `setae`.
                    (other, _) => {
                        return Err(err(
                            e.loc,
                            format!("{other:?} is not a comparison but reached the comparison path"),
                        ))
                    }
                };
                let s = format!("{cc} %al");
                self.emit(&s);
                self.emit("movzbl %al, %eax");
            }
            BinOp::LogAnd | BinOp::LogOr => unreachable!("handled above"),
        }
        Ok(())
    }

    /// Floating-point arithmetic and comparison.
    ///
    /// THE COMPARISONS ARE NOT SYMMETRICAL, which is the whole difficulty.
    /// `ucomis*` reports "unordered" by setting CF, ZF and PF together, so the
    /// below-conditions (`setb`, `setbe`) come out TRUE for a NaN - and in C
    /// every comparison with a NaN except `!=` is false. The fix is the one
    /// gcc uses: compare the other way round and use the above-conditions,
    /// which are false when CF is set. So `a < b` is emitted as `b > a`.
    fn fbinary(
        &mut self,
        op: BinOp,
        a: &Expr,
        b: &Expr,
        e: &Expr,
        f: &Fn,
    ) -> Result<(), Error> {
        // The usual arithmetic conversions have already made both sides the
        // same type; this reads the width off one of them.
        let ty = if self.types.is_float(a.ty) { a.ty } else { b.ty };
        let suf = self.fs(ty);

        self.expr(b, f)?;
        self.pushf();
        self.expr(a, f)?;
        self.popf("%xmm1");
        // %xmm0 is the left side, %xmm1 the right.

        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                let m = match op {
                    BinOp::Add => "add",
                    BinOp::Sub => "sub",
                    BinOp::Mul => "mul",
                    _ => "div",
                };
                let s = format!("{m}{suf} %xmm1, %xmm0");
                self.emit(&s);
                Ok(())
            }
            BinOp::Lt | BinOp::Le => {
                // Swapped, as above: `a < b` is `b > a`.
                let s = format!("ucomi{suf} %xmm0, %xmm1");
                self.emit(&s);
                let cc = if matches!(op, BinOp::Lt) { "seta" } else { "setae" };
                let s = format!("{cc} %al");
                self.emit(&s);
                self.emit("movzbl %al, %eax");
                Ok(())
            }
            BinOp::Gt | BinOp::Ge => {
                let s = format!("ucomi{suf} %xmm1, %xmm0");
                self.emit(&s);
                let cc = if matches!(op, BinOp::Gt) { "seta" } else { "setae" };
                let s = format!("{cc} %al");
                self.emit(&s);
                self.emit("movzbl %al, %eax");
                Ok(())
            }
            BinOp::Eq => {
                // Equal AND ordered: a NaN sets ZF the same way equality does,
                // and the parity flag is what tells them apart.
                let s = format!("ucomi{suf} %xmm1, %xmm0");
                self.emit(&s);
                self.emit("sete %al");
                self.emit("setnp %dl");
                self.emit("and %dl, %al");
                self.emit("movzbl %al, %eax");
                Ok(())
            }
            BinOp::Ne => {
                // Unequal OR unordered, which is why `x != x` is true for NaN.
                let s = format!("ucomi{suf} %xmm1, %xmm0");
                self.emit(&s);
                self.emit("setne %al");
                self.emit("setp %dl");
                self.emit("or %dl, %al");
                self.emit("movzbl %al, %eax");
                Ok(())
            }
            // These have no floating-point form at all. C rejects them on a
            // double rather than converting, and so does the parser; this is
            // the backstop.
            BinOp::Rem
            | BinOp::Shl
            | BinOp::Shr
            | BinOp::And
            | BinOp::Or
            | BinOp::Xor => Err(err(
                e.loc,
                format!("`{op:?}` has no meaning on a floating-point value"),
            )),
            BinOp::LogAnd | BinOp::LogOr => unreachable!("short-circuited above"),
        }
    }

    /// An atomic read-modify-write.
    ///
    /// `xchg` and the `lock`-prefixed instructions are the only things on this
    /// target that make a read and a write indivisible. `and`, `or` and `xor`
    /// have no form that returns the old value, so those go through the
    /// compare-exchange loop that every lock-free algorithm is built on: read
    /// it, compute the new value, swap it in if nothing else changed it, and
    /// go round again if something did.
    fn atomic(
        &mut self,
        op: AtomicOp,
        ptr: &Expr,
        val: &Expr,
        exp: Option<&Expr>,
        e: &Expr,
        f: &Fn,
    ) -> Result<(), Error> {
        let Some(inner) = self.types.target(ptr.ty) else {
            return Err(err(e.loc, "an atomic operation needs a pointer"));
        };
        let width = self.types.size_of(inner);
        // The accumulator, the value and the pointer, at this width. %rax is
        // reserved: `cmpxchg` compares against it and `xadd` is written with
        // it nowhere, but the loop below needs it as the old value.
        let (ax, di, suffix) = match width {
            1 => ("%al", "%dil", "b"),
            2 => ("%ax", "%di", "w"),
            4 => ("%eax", "%edi", "l"),
            _ => ("%rax", "%rdi", "q"),
        };

        if op == AtomicOp::CompareExchange {
            let Some(exp) = exp else {
                return Err(err(e.loc, "a compare-exchange needs an expected value"));
            };
            // %rcx = the object, %rsi = where the expected value lives,
            // %rdi = the desired value, %rax = the expected value.
            self.expr(ptr, f)?;
            self.push();
            self.expr(exp, f)?;
            self.push();
            self.expr(val, f)?;
            self.emit("mov %rax, %rdi");
            self.pop("%rsi");
            self.pop("%rcx");
            let s = format!("mov{suffix} (%rsi), {ax}");
            self.emit(&s);
            let s = format!("lock cmpxchg{suffix} {di}, (%rcx)");
            self.emit(&s);
            // On failure the instruction leaves the CURRENT value in the
            // accumulator, and C says it must be written back through the
            // expected pointer - that is how a caller retries.
            let n = self.next_label();
            self.emit("sete %dl");
            let j = format!("je .Lcx{n}");
            self.emit(&j);
            let s = format!("mov{suffix} {ax}, (%rsi)");
            self.emit(&s);
            let l = format!(".Lcx{n}:");
            self.raw(&l);
            self.emit("movzbl %dl, %eax");
            return Ok(());
        }

        // %rcx = the object's address, %rdi = the value.
        self.expr(ptr, f)?;
        self.push();
        self.expr(val, f)?;
        self.emit("mov %rax, %rdi");
        self.pop("%rcx");

        match op {
            AtomicOp::Xchg => {
                // Atomic without a `lock` prefix, and a full barrier, which is
                // exactly what a sequentially consistent store needs.
                let s = format!("xchg{suffix} {di}, (%rcx)");
                self.emit(&s);
                let s = format!("mov %rdi, %rax");
                self.emit(&s);
            }
            AtomicOp::Add | AtomicOp::Sub => {
                if op == AtomicOp::Sub {
                    let s = format!("neg {di}");
                    self.emit(&s);
                }
                // `xadd` puts the OLD value in the source register, which is
                // what `__atomic_fetch_add` returns.
                let s = format!("lock xadd{suffix} {di}, (%rcx)");
                self.emit(&s);
                self.emit("mov %rdi, %rax");
            }
            AtomicOp::And | AtomicOp::Or | AtomicOp::Xor => {
                let m = match op {
                    AtomicOp::And => "and",
                    AtomicOp::Or => "or",
                    _ => "xor",
                };
                let n = self.next_label();
                let s = format!("mov{suffix} (%rcx), {ax}");
                self.emit(&s);
                let l = format!(".Lat{n}:");
                self.raw(&l);
                self.emit("mov %rax, %rdx");
                let dx = match width {
                    1 => "%dl",
                    2 => "%dx",
                    4 => "%edx",
                    _ => "%rdx",
                };
                let s = format!("{m} {di}, {dx}");
                self.emit(&s);
                // Swap the new value in only if the object still holds the old
                // one; if it does not, `cmpxchg` has loaded what it does hold
                // into the accumulator, so going straight round again is
                // correct.
                let s = format!("lock cmpxchg{suffix} {dx}, (%rcx)");
                self.emit(&s);
                let j = format!("jne .Lat{n}");
                self.emit(&j);
            }
            AtomicOp::CompareExchange => unreachable!("handled above"),
        }
        // The result is the OLD value, in %rax, and a narrow one arrives with
        // the high bits holding whatever was there.
        if width < 4 {
            let s = if self.types.is_signed(inner) {
                if width == 1 { "movsbl %al, %eax" } else { "movswl %ax, %eax" }
            } else if width == 1 {
                "movzbl %al, %eax"
            } else {
                "movzwl %ax, %eax"
            };
            self.emit(s);
        }
        Ok(())
    }

    /// Inline assembly.
    ///
    /// WHAT IS SUPPORTED AND WHAT IS REFUSED, because the difference matters
    /// more here than anywhere else in this file: a constraint understood
    /// wrongly produces an instruction operating on the wrong register, and
    /// nothing downstream can notice. So every constraint is either handled or
    /// named in a diagnostic, and there is no fallback.
    ///
    /// Handled: `r` (any register), `a`/`b`/`c`/`d`/`S`/`D` (a specific one),
    /// `m` (memory, as `(%reg)` holding the address), `i`/`n` (an immediate
    /// from a constant expression), a digit (the same place as that operand),
    /// and the `=`, `+`, `&` and `%` prefixes. Alternatives separated by `,`
    /// are read left to right and the first handled one is taken.
    ///
    /// Refused: everything else, including `asm goto`, floating-point
    /// constraints, and any operand whose type does not fit in a register.
    ///
    /// Clobbered registers are kept out of the pool. `"memory"` and `"cc"`
    /// need nothing: this compiler keeps no value in a register across a
    /// statement and reads no condition flag across one either, so there is
    /// nothing for a barrier to invalidate. That will stop being true the day
    /// there is a register allocator, and this comment is where that
    /// assumption is written down.
    fn asm(&mut self, a: &Asm, f: &Fn) -> Result<(), Error> {
        // The order is GCC's: outputs are numbered first, then inputs.
        let n_out = a.outputs.len();
        let total = n_out + a.inputs.len();
        if total > 8 {
            return Err(err(
                a.loc,
                format!("inline assembly with {total} operands; this allocates at most 8"),
            ));
        }

        // A pool of caller-saved registers, minus anything clobbered. %rax is
        // last so that a statement which also wants it by name ("a") is more
        // likely to get it.
        const POOL: [&str; 8] =
            ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9", "%r10", "%r11"];
        let mut free: Vec<&str> = POOL
            .iter()
            .copied()
            .filter(|r| !a.clobbers.iter().any(|c| reg_matches(c, r)))
            .collect();
        if !a.clobbers.iter().any(|c| reg_matches(c, "%rax")) {
            free.push("%rax");
        }

        #[derive(Clone)]
        enum Where {
            /// A 64-bit register name; the operand's width picks the spelling.
            Reg(&'static str),
            /// An immediate, already rendered.
            Imm(String),
            /// Memory at an address held in this register.
            Mem(&'static str),
        }

        let mut place: Vec<Where> = Vec::with_capacity(total);
        let mut is_output = vec![false; total];
        let mut read_write = vec![false; total];

        for i in 0..total {
            let op = if i < n_out { &a.outputs[i] } else { &a.inputs[i - n_out] };
            let (kind, body) = split_constraint(&op.constraint);
            is_output[i] = i < n_out || kind.contains('=') || kind.contains('+');
            read_write[i] = kind.contains('+');

            // A digit means "the same place as that operand", which is how
            // `"+r"` is usually written as an output and an input pair.
            if let Some(d) = body.chars().next().filter(|c| c.is_ascii_digit()) {
                let k = d as usize - '0' as usize;
                let Some(p) = place.get(k).cloned() else {
                    return Err(err(
                        a.loc,
                        format!("constraint `{}` refers to operand {k}, which does not exist yet", op.constraint),
                    ));
                };
                place.push(p);
                continue;
            }

            let mut chosen: Option<Where> = None;
            for alt in body.split(',') {
                let alt = alt.trim();
                let Some(c) = alt.chars().next() else { continue };
                chosen = match c {
                    'r' | 'q' | 'Q' | 'R' => {
                        let Some(r) = free.pop() else {
                            return Err(err(a.loc, "inline assembly ran out of registers"));
                        };
                        Some(Where::Reg(r))
                    }
                    'a' | 'b' | 'c' | 'd' | 'S' | 'D' => {
                        let r = match c {
                            'a' => "%rax",
                            'b' => "%rbx",
                            'c' => "%rcx",
                            'd' => "%rdx",
                            'S' => "%rsi",
                            _ => "%rdi",
                        };
                        if r == "%rbx" {
                            // Callee-saved: using it would need a save and a
                            // restore around the statement, and getting that
                            // wrong corrupts the caller.
                            return Err(err(
                                a.loc,
                                "the `b` constraint wants %rbx, which is callee-saved and not saved here",
                            ));
                        }
                        free.retain(|x| *x != r);
                        Some(Where::Reg(r))
                    }
                    'm' | 'o' | 'V' => {
                        let Some(r) = free.pop() else {
                            return Err(err(a.loc, "inline assembly ran out of registers"));
                        };
                        Some(Where::Mem(r))
                    }
                    'i' | 'n' | 'I' | 'J' | 'K' | 'L' | 'M' | 'N' => {
                        let Some(v) = const_of(&op.expr) else {
                            return Err(err(
                                a.loc,
                                format!("constraint `{}` needs a constant, and this operand is not one", op.constraint),
                            ));
                        };
                        Some(Where::Imm(format!("${v}")))
                    }
                    _ => None,
                };
                if chosen.is_some() {
                    break;
                }
            }
            let Some(w) = chosen else {
                return Err(err(
                    a.loc,
                    format!(
                        "constraint `{}` is not implemented; it is refused rather than guessed at",
                        op.constraint
                    ),
                ));
            };
            if matches!(w, Where::Imm(_)) && is_output[i] {
                return Err(err(a.loc, "an immediate cannot be an output operand"));
            }
            place.push(w);
        }

        // EVERY OPERAND IS EVALUATED ONTO THE STACK BEFORE ANY REGISTER IS
        // LOADED, which is the same reason `call` does it: evaluating the
        // second operand can use %rdi, %rcx, %rdx, %r10 or %r11, and if the
        // first operand is already sitting in one of those it is destroyed. A
        // subtraction is enough to do it, because the stack machine pops its
        // right-hand side into %rdi.
        let mut spilled: Vec<usize> = Vec::new();
        for i in 0..total {
            let op = if i < n_out { &a.outputs[i] } else { &a.inputs[i - n_out] };
            let needs_value = i >= n_out || read_write[i];
            match &place[i] {
                Where::Imm(_) => {}
                Where::Mem(_) => {
                    // The operand's ADDRESS, whether it is read or written.
                    self.addr(strip_load(&op.expr), f)?;
                    self.push();
                    spilled.push(i);
                }
                Where::Reg(_) => {
                    if !needs_value {
                        continue;
                    }
                    if self.types.is_float(op.expr.ty) {
                        return Err(err(
                            a.loc,
                            "a floating-point operand needs an SSE constraint, which is not implemented",
                        ));
                    }
                    if matches!(self.types.kind(op.expr.ty), TyKind::Record(_)) {
                        return Err(err(a.loc, "a struct cannot be an assembly operand"));
                    }
                    if i < n_out {
                        // A `+` operand is held as a PLACE, because it also has
                        // to be stored back into. Reading it is therefore a
                        // load from its address rather than an evaluation.
                        self.addr(strip_load(&op.expr), f)?;
                        self.load(op.expr.ty, a.loc)?;
                    } else {
                        self.expr(&op.expr, f)?;
                    }
                    self.push();
                    spilled.push(i);
                }
            }
        }
        for &i in spilled.iter().rev() {
            let r = match &place[i] {
                Where::Reg(r) | Where::Mem(r) => *r,
                Where::Imm(_) => continue,
            };
            self.pop(r);
        }

        // The template, with the operands substituted. A register operand is
        // named at the width the template asks for; a memory one is the
        // address register in parentheses; an immediate is already rendered.
        let names: Vec<String> = place
            .iter()
            .map(|w| match w {
                Where::Reg(r) => (*r).to_string(),
                Where::Mem(r) => format!("({r})"),
                Where::Imm(v) => v.clone(),
            })
            .collect();
        // THE DEFAULT WIDTH IS THE OPERAND'S OWN, not 64 bits. `movl %0` with
        // an `int` operand must come out as `movl %eax`; substituting `%rax`
        // there is an instruction the assembler will reject - loudly, which is
        // the right way for this to be wrong, but wrong all the same.
        let widths: Vec<u64> = (0..total)
            .map(|i| {
                let op = if i < n_out { &a.outputs[i] } else { &a.inputs[i - n_out] };
                self.types.size_of(op.expr.ty).clamp(1, 8)
            })
            .collect();
        let body = self.asm_template(a, &names, &widths)?;
        for line in body.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            self.emit(line);
        }

        // STORE THE OUTPUTS BACK, VALUES FIRST. Computing a destination
        // address runs `addr`, which leaves it in %rax and may clobber %rdi,
        // %rcx, %rdx, %r10 and %r11 on the way - so every output value is
        // pushed before any address is computed. %rax is the first register
        // the pool hands out, so an output in %rax storing through an address
        // also in %rax wrote the ADDRESS into the variable, and that is the
        // common case rather than a corner.
        let outs: Vec<usize> = (0..n_out)
            .filter(|i| matches!(place[*i], Where::Reg(_)))
            .collect();
        for &i in &outs {
            let Where::Reg(r) = &place[i] else { continue };
            let s = format!("mov {r}, %rax");
            self.emit(&s);
            self.push();
        }
        for &i in outs.iter().rev() {
            let op = &a.outputs[i];
            // The address first, into %rdi - `addr` is balanced, so the value
            // pushed above is still exactly one pop away afterwards.
            self.addr(strip_load(&op.expr), f)?;
            self.emit("mov %rax, %rdi");
            self.pop("%rax");
            let st = match self.types.size_of(op.expr.ty) {
                1 => "mov %al, (%rdi)",
                2 => "mov %ax, (%rdi)",
                4 => "mov %eax, (%rdi)",
                _ => "mov %rax, (%rdi)",
            };
            self.emit(st);
        }
        Ok(())
    }

    /// Substitute `%0`, `%[name]`, `%%` and the width modifiers in a template.
    fn asm_template(
        &self,
        a: &Asm,
        names: &[String],
        widths: &[u64],
    ) -> Result<String, Error> {
        let mut out = String::with_capacity(a.template.len() + 32);
        let b: Vec<char> = a.template.chars().collect();
        let mut i = 0;
        while i < b.len() {
            if b[i] != '%' {
                out.push(b[i]);
                i += 1;
                continue;
            }
            i += 1;
            if i >= b.len() {
                return Err(err(a.loc, "an assembly template ending in `%`"));
            }
            // `%%` is a literal percent, and `%=` a unique number.
            if b[i] == '%' {
                out.push('%');
                i += 1;
                continue;
            }
            // A width modifier: %b0, %w0, %k0, %q0 for 8, 16, 32 and 64 bits.
            let mut width: Option<char> = None;
            if matches!(b[i], 'b' | 'w' | 'k' | 'q' | 'h' | 'l') && i + 1 < b.len() {
                if b[i + 1].is_ascii_digit() || b[i + 1] == '[' {
                    width = Some(b[i]);
                    i += 1;
                }
            }
            let which = if b[i] == '[' {
                let mut name = String::new();
                i += 1;
                while i < b.len() && b[i] != ']' {
                    name.push(b[i]);
                    i += 1;
                }
                if i >= b.len() {
                    return Err(err(a.loc, "an unterminated `%[name]` in an assembly template"));
                }
                i += 1;
                let mut found = None;
                for (k, op) in a.outputs.iter().chain(a.inputs.iter()).enumerate() {
                    if op.name.as_deref() == Some(name.as_str()) {
                        found = Some(k);
                    }
                }
                match found {
                    Some(k) => k,
                    None => {
                        return Err(err(
                            a.loc,
                            format!("`%[{name}]` names no operand of this statement"),
                        ))
                    }
                }
            } else if b[i].is_ascii_digit() {
                let k = b[i] as usize - '0' as usize;
                i += 1;
                k
            } else {
                return Err(err(
                    a.loc,
                    format!("`%{}` in an assembly template is not understood", b[i]),
                ));
            };
            let Some(base) = names.get(which) else {
                return Err(err(
                    a.loc,
                    format!("`%{which}` names no operand of this statement"),
                ));
            };
            let size = match width {
                Some('b') | Some('h') => 1,
                Some('w') => 2,
                Some('k') => 4,
                Some('q') => 8,
                _ => widths.get(which).copied().unwrap_or(8),
            };
            out.push_str(&reg_at(base, size));
        }
        Ok(out)
    }

    fn call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        e: &Expr,
        f: &Fn,
    ) -> Result<(), Error> {
        // WHICH REGISTER AN ARGUMENT GOES IN depends on how many arguments of
        // ITS OWN KIND came before it, not on its position: `f(1, 1.5, 2)`
        // passes 1 in %rdi, 1.5 in %xmm0 and 2 in %rsi. Working that out
        // before emitting anything also gives the count of vector registers
        // that %al has to carry.
        #[derive(Clone, Copy)]
        enum Dest {
            Int(usize),
            Flt(usize),
            Stack,
        }
        let mut plan: Vec<Dest> = Vec::with_capacity(args.len());
        let mut ni = 0usize;
        let mut nf = 0usize;
        let mut ns = 0usize;
        for a in args {
            if matches!(self.types.kind(a.ty), TyKind::Record(_)) {
                return Err(err(a.loc, "passing a struct by value is not implemented"));
            }
            if self.types.is_float(a.ty) {
                if nf >= 8 {
                    plan.push(Dest::Stack);
                    ns += 1;
                } else {
                    plan.push(Dest::Flt(nf));
                    nf += 1;
                }
            } else if ni >= 6 {
                plan.push(Dest::Stack);
                ns += 1;
            } else {
                plan.push(Dest::Int(ni));
                ni += 1;
            }
        }
        if matches!(self.types.kind(e.ty), TyKind::Record(_)) {
            return Err(err(e.loc, "returning a struct by value is not implemented"));
        }

        // ARGUMENTS PAST THE REGISTERS GO ON THE STACK, the leftmost of them at
        // %rsp and each following one eight bytes higher. A push moves
        // DOWNWARDS, so they are pushed rightmost first and the leftmost ends
        // up on top - at %rsp - which is where the callee looks for it.
        //
        // The register-bound arguments are then pushed on top of that block
        // and popped straight back off into their registers, which leaves the
        // block untouched below them. Evaluating an argument into a register
        // directly would let the next argument's own call overwrite it.
        //
        // %rsp must be a multiple of 16 at the call. Every push is eight
        // bytes, so what matters is whether the number of eightbytes live at
        // that moment is even: the outer expression's pushes, plus the stack
        // arguments, plus any padding. glibc's SSE code faults rather than
        // misbehaves when this is wrong, so it is computed rather than hoped
        // for.
        //
        // AN INDIRECT CALLEE IS EVALUATED FIRST, before any argument. It used
        // to be evaluated last, right before `call *%rax` - which is wrong the
        // moment the callee is anything but a plain variable: `table[i](1, 2)`
        // computes the index with the same %rdi that already holds the first
        // argument. Nothing in the suite caught it, because the one function
        // pointer tested was a local read straight out of its frame slot.
        //
        // Its value goes to the BOTTOM of everything pushed here, so the
        // stack-argument block above it stays exactly where the callee expects
        // it, and the call reads the pointer back with a load rather than a
        // pop.
        let indirect = !matches!(
            &callee.kind,
            ExprKind::Addr(inner) if matches!(inner.kind, ExprKind::Global(_))
        );
        if indirect {
            match &callee.kind {
                ExprKind::Addr(inner) => self.addr(inner, f)?,
                _ => self.expr(callee, f)?,
            }
            self.push();
        }
        let pad = (self.depth + ns) % 2;
        if pad == 1 {
            self.emit("sub $8, %rsp");
            self.depth += 1;
        }
        for i in (0..args.len()).rev() {
            if !matches!(plan[i], Dest::Stack) {
                continue;
            }
            self.expr(&args[i], f)?;
            if self.types.is_float(args[i].ty) {
                self.pushf();
            } else {
                self.push();
            }
        }
        for i in (0..args.len()).rev() {
            if matches!(plan[i], Dest::Stack) {
                continue;
            }
            self.expr(&args[i], f)?;
            if self.types.is_float(args[i].ty) {
                self.pushf();
            } else {
                self.push();
            }
        }
        for i in 0..args.len() {
            match plan[i] {
                Dest::Int(k) => self.pop(ARGS64[k]),
                Dest::Flt(k) => self.popf(ARGSF[k]),
                Dest::Stack => {}
            }
        }
        // %al is the number of vector registers used, which a variadic callee
        // reads to know how much of its register save area holds arguments.
        // `printf("%f", 1.0)` with this left at zero prints garbage.
        let s = format!("mov ${nf}, %al");
        self.emit(&s);

        if indirect {
            // Just above the stack-argument block AND the padding. %r11 is
            // caller-saved and is not an argument register, and it is loaded in
            // the instruction before the call, so nothing can get between the
            // two.
            //
            // The padding was left out of this offset at first, which read the
            // pad slot instead of the callee and jumped to whatever was in it:
            // four function-pointer cases went from passing to SIGSEGV. The
            // padding is pushed AFTER the callee, so it sits between the callee
            // and the stack arguments, and both have to be stepped over.
            let s = format!("mov {}(%rsp), %r11", 8 * (ns + pad));
            self.emit(&s);
            self.emit("call *%r11");
        } else {
            let ExprKind::Addr(inner) = &callee.kind else {
                return Err(err(e.loc, "a direct call needs a function name"));
            };
            let ExprKind::Global(name) = &inner.kind else {
                return Err(err(e.loc, "a direct call needs a function name"));
            };
            let s = format!("call {name}");
            self.emit(&s);
        }
        // Reclaim the stack arguments, the padding, and the callee slot.
        let slots = ns + pad + usize::from(indirect);
        if slots > 0 {
            let s = format!("add ${}, %rsp", 8 * slots);
            self.emit(&s);
            self.depth -= slots;
        }

        // A narrow return value arrives with the high bits undefined.
        if self.types.is_integer(e.ty) && self.types.size_of(e.ty) < 4 {
            let s = if self.types.is_signed(e.ty) {
                match self.types.size_of(e.ty) {
                    1 => "movsbl %al, %eax",
                    _ => "movswl %ax, %eax",
                }
            } else {
                match self.types.size_of(e.ty) {
                    1 => "movzbl %al, %eax",
                    _ => "movzwl %ax, %eax",
                }
            };
            self.emit(s);
        }
        Ok(())
    }
}

/// Does a clobber string name this register, in any of its spellings?
fn reg_matches(clobber: &str, reg64: &str) -> bool {
    let c = clobber.trim().trim_start_matches('%').to_ascii_lowercase();
    let want = reg64.trim_start_matches('%');
    if c == want {
        return true;
    }
    // The 8, 16 and 32-bit spellings of the same register.
    let group: &[&str] = match want {
        "rax" => &["eax", "ax", "al", "ah"],
        "rbx" => &["ebx", "bx", "bl", "bh"],
        "rcx" => &["ecx", "cx", "cl", "ch"],
        "rdx" => &["edx", "dx", "dl", "dh"],
        "rsi" => &["esi", "si", "sil"],
        "rdi" => &["edi", "di", "dil"],
        "r8" => &["r8d", "r8w", "r8b"],
        "r9" => &["r9d", "r9w", "r9b"],
        "r10" => &["r10d", "r10w", "r10b"],
        "r11" => &["r11d", "r11w", "r11b"],
        _ => &[],
    };
    group.contains(&c.as_str())
}

/// The leading `=`, `+`, `&`, `%` and `*` of a constraint, split from the rest.
fn split_constraint(c: &str) -> (String, String) {
    let mut kind = String::new();
    let mut rest = String::new();
    for ch in c.chars() {
        if rest.is_empty() && matches!(ch, '=' | '+' | '&' | '%' | '*' | '#') {
            kind.push(ch);
        } else {
            rest.push(ch);
        }
    }
    (kind, rest)
}

/// A constant operand's value, for an `i` constraint.
fn const_of(e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Int(v) => Some(*v),
        ExprKind::Cast(inner) | ExprKind::Load(inner) => const_of(inner),
        _ => None,
    }
}

/// An operand expression's PLACE rather than its value, for an output or a
/// memory constraint. The parser wraps every rvalue in a `Load`, and what is
/// wanted here is what it wrapped.
fn strip_load(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Load(inner) => inner,
        _ => e,
    }
}

/// A register spelled at a given width in bytes.
///
/// Anything that is not a bare register - a memory operand's `(%rdi)`, an
/// immediate's `$7` - is returned untouched. A width modifier on one of those
/// means something this does not implement, and quietly rewriting it would be
/// the kind of silent wrong answer the whole statement is written to avoid.
fn reg_at(reg64: &str, size: u64) -> String {
    if !reg64.starts_with('%') {
        return reg64.to_string();
    }
    let name = reg64.trim_start_matches('%');
    if size == 8 {
        return reg64.to_string();
    }
    // %r8 to %r11 are spelled with a suffix; the older registers change their
    // name entirely.
    let numbered =
        name.starts_with('r') && name.len() > 1 && name[1..].chars().all(|c| c.is_ascii_digit());
    if numbered {
        return match size {
            1 => format!("%{name}b"),
            2 => format!("%{name}w"),
            _ => format!("%{name}d"),
        };
    }
    let core = &name[1..];
    match (size, name) {
        (1, "rax") => "%al".into(),
        (1, "rbx") => "%bl".into(),
        (1, "rcx") => "%cl".into(),
        (1, "rdx") => "%dl".into(),
        (1, "rsi") => "%sil".into(),
        (1, "rdi") => "%dil".into(),
        (1, _) => format!("%{core}l"),
        (2, _) => format!("%{core}"),
        _ => format!("%e{core}"),
    }
}

/// The function being generated: its locals and their frame offsets.
struct Fn<'a> {
    locals: &'a [Local],
    offsets: &'a [i64],
    name: &'a str,
    /// Frame offset of the register save area, or 0 if this function is not
    /// variadic.
    va_base: i64,
    /// How many named parameters of each kind the function has, which is where
    /// `va_start` sets its two offsets to.
    named_gp: usize,
    named_fp: usize,
}

/// A diagnostic with the source line under it.
pub fn diag(src: &Sources, e: &Error) -> String {
    if src.is_empty() || e.loc.line == 0 {
        return e.message.clone();
    }
    let mut s = String::new();
    let _ = write!(
        s,
        "{}: {}\n  {}\n  {}^",
        src.where_is(e.loc),
        e.message,
        src.line_text(e.loc).replace('\t', " "),
        " ".repeat(e.loc.col.saturating_sub(1) as usize)
    );
    s
}
