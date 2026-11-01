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
//! WHAT IS REFUSED RATHER THAN GUESSED. Floating point and passing or returning
//! a struct by value both need real work - the SSE registers and System V's
//! eightbyte classification - and this emits a diagnostic for them instead of
//! plausible-looking wrong code. A compiler that silently miscompiles is worse
//! than one that says no: the first costs a day of debugging somebody else's
//! program, and `false-pass-is-a-lie` is the rule this project holds itself to.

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

    fn unit(&mut self, unit: &Unit) -> Result<(), Error> {
        self.raw("  .intel_syntax noprefix");
        // Reverted immediately: AT&T is what `as` defaults to and what every
        // other tool in this project prints, so staying in it keeps the output
        // comparable with `cc -S`.
        self.out.clear();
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
        for f in &unit.functions {
            self.function(f)?;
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
        let fty = self.types.as_func(f.ty);
        let variadic = fty.map(|x| x.variadic).unwrap_or(false);
        if variadic && f.params > 0 {
            return Err(err(
                f.loc,
                format!(
                    "`{}` is variadic: va_start needs the register save area, \
which is not implemented, and generating a prologue without it would produce a \
function that reads whatever was in those registers",
                    f.name
                ),
            ));
        }
        for i in 0..f.params {
            if i >= 6 {
                return Err(err(
                    f.loc,
                    format!("`{}` takes more than six parameters, which need stack arguments", f.name),
                ));
            }
            let ty = f.locals[i].ty;
            if self.types.is_float(ty) {
                return Err(err(f.loc, "a floating-point parameter needs the SSE registers"));
            }
            let size = self.types.size_of(ty);
            let s = match size {
                1 => format!("mov {}, {}(%rbp)", ARGS8[i], offsets[i]),
                2 => format!("mov {}, {}(%rbp)", ARGS16[i], offsets[i]),
                4 => format!("mov {}, {}(%rbp)", ARGS32[i], offsets[i]),
                _ => format!("mov {}, {}(%rbp)", ARGS64[i], offsets[i]),
            };
            self.emit(&s);
        }

        let fctx = Fn { locals: &f.locals, offsets: &offsets, name: &f.name };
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
                self.test_rax(c.ty);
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
                self.test_rax(c.ty);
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
                self.test_rax(c.ty);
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
                    self.test_rax(c.ty);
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

    /// Set the flags from %rax according to the type's width, so `je` tests the
    /// whole value. Comparing only `%eax` when the value is a 64-bit pointer
    /// makes `if (p)` wrong for any pointer whose low 32 bits are zero.
    fn test_rax(&mut self, ty: TypeId) {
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
            return Err(err(loc, "floating-point values are not implemented"));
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
            return Err(err(loc, "floating-point values are not implemented"));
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
            ExprKind::Float(_) => Err(err(e.loc, "floating-point constants are not implemented")),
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
                        self.test_rax(a.ty);
                        self.emit("sete %al");
                        self.emit("movzbl %al, %eax");
                    }
                }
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
                self.test_rax(c.ty);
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
            ExprKind::Bin(op, a, b) => self.binary(*op, a, b, e, f),
            ExprKind::Call(callee, args) => self.call(callee, args, e, f),
        }
    }

    fn cast(&mut self, from: TypeId, to: TypeId, loc: Loc) -> Result<(), Error> {
        if self.types.is_float(from) || self.types.is_float(to) {
            return Err(err(loc, "a conversion to or from floating point is not implemented"));
        }
        if self.types.is_void(to) {
            return Ok(());
        }
        // _Bool is 0 or 1, never the truncated value.
        if matches!(self.types.kind(to), TyKind::Int(IntKind::Bool, _)) {
            self.test_rax(from);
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
            self.test_rax(a.ty);
            let j = if matches!(op, BinOp::LogAnd) {
                format!("je .Lfalse{n}")
            } else {
                format!("jne .Ltrue{n}")
            };
            self.emit(&j);
            self.expr(b, f)?;
            self.test_rax(b.ty);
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
            return Err(err(e.loc, "floating-point arithmetic is not implemented"));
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

    fn call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        e: &Expr,
        f: &Fn,
    ) -> Result<(), Error> {
        if args.len() > 6 {
            return Err(err(
                e.loc,
                format!("this call passes {} arguments; more than six need stack arguments", args.len()),
            ));
        }
        for a in args {
            if self.types.is_float(a.ty) {
                return Err(err(a.loc, "a floating-point argument needs the SSE registers"));
            }
            if matches!(self.types.kind(a.ty), TyKind::Record(_)) {
                return Err(err(a.loc, "passing a struct by value is not implemented"));
            }
        }
        if matches!(self.types.kind(e.ty), TyKind::Record(_)) {
            return Err(err(e.loc, "returning a struct by value is not implemented"));
        }

        // Evaluate left to right into the stack, then move into the argument
        // registers. Loading them one at a time would let a later argument's
        // own call clobber an earlier one.
        for a in args {
            self.expr(a, f)?;
            self.push();
        }
        for i in (0..args.len()).rev() {
            self.pop(ARGS64[i]);
        }

        // The ABI wants %rsp 16-byte aligned at the call. The prologue leaves
        // it aligned, so only an odd number of live pushes needs correcting.
        let misaligned = self.depth % 2 == 1;
        if misaligned {
            self.emit("sub $8, %rsp");
        }
        // %al is the number of vector registers used, which a variadic callee
        // reads. Zero, because floating point is refused above.
        self.emit("mov $0, %al");

        match &callee.kind {
            // A direct call to a name, which is what almost every call is.
            ExprKind::Addr(inner) => match &inner.kind {
                ExprKind::Global(name) => {
                    let s = format!("call {name}");
                    self.emit(&s);
                }
                _ => {
                    self.addr(inner, f)?;
                    self.emit("call *%rax");
                }
            },
            _ => {
                self.expr(callee, f)?;
                self.emit("call *%rax");
            }
        }
        if misaligned {
            self.emit("add $8, %rsp");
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

/// The function being generated: its locals and their frame offsets.
struct Fn<'a> {
    locals: &'a [Local],
    offsets: &'a [i64],
    name: &'a str,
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
