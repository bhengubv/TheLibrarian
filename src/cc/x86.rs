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
//! A STRUCT VALUE IS THE ADDRESS OF ITS STORAGE, in `%rax`, because no register
//! is wide enough for the thing itself. Every struct value in the tree comes
//! from a place - a local, a global, a member, a dereference, or the unnamed
//! local the parser binds a call's result to - so that address always points at
//! real storage. `load` of a record is therefore nothing at all, and the three
//! things that consume a struct value (an assignment, an argument, a `return`)
//! read its bytes from there.
//!
//! PASSING AND RETURNING ONE goes through System V's eightbyte classification -
//! see `classify` and `plan_args`. The plan is computed by ONE function that
//! both sides call: the caller asks it which register each argument goes in and
//! the callee asks it which register each parameter arrives in, and those have
//! to be the same answer. A struct the caller puts in registers and the callee
//! reads off the stack is not a diagnostic, it is a wrong program.
//!
//! WHAT IS STILL REFUSED RATHER THAN GUESSED: `va_arg` of a struct, and a
//! struct as an inline-assembly operand. Both say so by name. A compiler that
//! silently miscompiles is worse than one that says no, and
//! `false-pass-is-a-lie` is the rule this project holds itself to.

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

/// Where a struct comes BACK in: the integer eightbytes in `%rax` then `%rdx`,
/// the SSE ones in `%xmm0` then `%xmm1`, each file counted on its own. So
/// `struct { double a; long b; }` returns in `%xmm0` and `%rax` - not in the
/// first two of one list.
const RETI: [&str; 2] = ["%rax", "%rdx"];
const RETF: [&str; 2] = ["%xmm0", "%xmm1"];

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
    /// EVERY SYMBOL THIS UNIT DEFINES ITSELF - its functions and its globals
    /// that have storage here. Taking the address of one of these is a
    /// RIP-relative `lea`; taking the address of anything else has to go
    /// through the GOT, because the address is not known until load time.
    /// See `addr`.
    defined: std::collections::HashSet<String>,
    /// The protected instruction ranges of the function being emitted, as
    /// (start, end, landing pad, action index), and the typeinfo symbols its
    /// handlers name. Both become the function's exception table; see `lsda`.
    eh: Vec<(String, String, String, usize)>,
    ehtypes: Vec<Option<String>>,
    /// The action records, as (types-table index, is the last of its chain).
    actions: Vec<(usize, bool)>,
    /// Frame offset of the three words a landing pad and a throw need. See
    /// where it is reserved in `function`.
    eh_slot: i64,
    /// How many loops that declare a variable-length array this statement is
    /// inside, which picks which of the function's mark words to use. It is a
    /// lexical depth, so it is the same number on every path to a given
    /// statement - which is what makes a `break` out of an inner loop harmless
    /// to an outer one's word.
    vla_level: usize,
    /// Emitting a `try`'s body, so that a nested one can be refused rather
    /// than written into a table the unwinder would read wrongly.
    in_try: bool,
    /// Every symbol that needs a `DW.ref` cell. A pc-relative exception table
    /// cannot name a typeinfo that lives in another object directly - the
    /// address is not known until load time - so it names a pointer to it in
    /// this object's own data, and the loader fills that in.
    dwrefs: std::collections::BTreeSet<String>,
    /// The typeinfo objects this unit defines, emitted after the code.
    unit_typeinfos: Vec<super::ast::TypeInfo>,
}

/// Whether a function's body contains a `try`, and whether it contains a
/// `throw`, anywhere at any depth.
///
/// Both answers are needed before the frame is laid out, because either one
/// costs the three words a landing pad and a throw store to, and the frame is
/// fixed by the time a statement is reached.
fn eh_in(body: &[Stmt]) -> (bool, bool) {
    let mut t = false;
    let mut h = false;
    fn walk(s: &Stmt, t: &mut bool, h: &mut bool) {
        match s {
            Stmt::Try(x) => {
                *t = true;
                for s in &x.body {
                    walk(s, t, h);
                }
                for c in &x.catches {
                    for s in &c.body {
                        walk(s, t, h);
                    }
                }
            }
            Stmt::Throw(_) => *h = true,
            Stmt::Block(b) => {
                for s in b {
                    walk(s, t, h);
                }
            }
            Stmt::If(_, a, b) => {
                walk(a, t, h);
                if let Some(b) = b {
                    walk(b, t, h);
                }
            }
            Stmt::While(_, b) => walk(b, t, h),
            Stmt::DoWhile(b, _) => walk(b, t, h),
            Stmt::For(i, _, _, b) => {
                if let Some(i) = i {
                    walk(i, t, h);
                }
                walk(b, t, h);
            }
            Stmt::Switch(_, b, _, _) => walk(b, t, h),
            Stmt::Case(_, b) | Stmt::Default(_, b) | Stmt::Label(_, b) => walk(b, t, h),
            _ => {}
        }
    }
    for s in body {
        walk(s, &mut t, &mut h);
    }
    (t, h)
}

/// Whether anything inside this statement takes its storage off the stack.
fn alloca_in(s: &Stmt) -> bool {
    match s {
        Stmt::Alloca(_) => true,
        Stmt::Block(v) => v.iter().any(alloca_in),
        Stmt::If(_, a, b) => alloca_in(a) || b.as_deref().map(alloca_in).unwrap_or(false),
        Stmt::While(_, b) | Stmt::DoWhile(b, _) => alloca_in(b),
        Stmt::For(i, _, _, b) => {
            i.as_deref().map(alloca_in).unwrap_or(false) || alloca_in(b)
        }
        Stmt::Switch(_, b, _, _) | Stmt::Case(_, b) | Stmt::Default(_, b) | Stmt::Label(_, b) => {
            alloca_in(b)
        }
        Stmt::Try(t) => {
            t.body.iter().any(alloca_in)
                || t.catches.iter().any(|c| c.body.iter().any(alloca_in))
        }
        _ => false,
    }
}

/// Whether anything inside this statement can be reached by a jump that does
/// not run the code above it - a `goto`, or a `case` label.
///
/// C99 forbids jumping INTO the scope of a variable-length array, and the
/// reason is the reason this question is asked here: the allocation happens
/// where the declaration stands, so a jump past it leaves the array's slot
/// holding whatever the frame held. The parser cannot see a label's scope
/// relative to a declaration - labels are a function-wide namespace here - so
/// a function with both is refused by name rather than compiled into a wrong
/// answer. The refusal is wider than the rule: a `goto` that stays well clear
/// of the array is refused too.
fn jumps_in(s: &Stmt) -> bool {
    match s {
        Stmt::Goto(_) | Stmt::Switch(..) | Stmt::Case(..) | Stmt::Default(..) => true,
        Stmt::Block(v) => v.iter().any(jumps_in),
        Stmt::If(_, a, b) => jumps_in(a) || b.as_deref().map(jumps_in).unwrap_or(false),
        Stmt::While(_, b) | Stmt::DoWhile(b, _) => jumps_in(b),
        Stmt::For(i, _, _, b) => {
            i.as_deref().map(jumps_in).unwrap_or(false) || jumps_in(b)
        }
        Stmt::Label(_, b) => jumps_in(b),
        Stmt::Try(t) => {
            t.body.iter().any(jumps_in)
                || t.catches.iter().any(|c| c.body.iter().any(jumps_in))
        }
        _ => false,
    }
}

/// How many frame words are needed to remember where the stack pointer was.
///
/// One per loop that declares a variable-length array inside it, counted by
/// NESTING rather than by number: two such loops side by side take turns with
/// one word, and a loop inside a loop needs two. The level a loop uses is its
/// own nesting among loops like it, which is a lexical property - so a `break`
/// or a `continue` out of an inner one cannot disturb an outer one's word, and
/// that is the whole reason the depth is counted this way instead of handing
/// every loop a word of its own.
///
/// A `for` whose INITIALISER declares one is not a loop like it: the
/// initialiser runs once, so the array lives for the whole loop and freeing it
/// at the top of each iteration would be freeing it while it is in use.
fn marks_needed(s: &Stmt) -> usize {
    match s {
        Stmt::While(_, b) | Stmt::DoWhile(b, _) => {
            marks_needed(b) + usize::from(alloca_in(b))
        }
        Stmt::For(i, _, _, b) => {
            let init = i.as_deref().map(marks_needed).unwrap_or(0);
            init.max(marks_needed(b) + usize::from(alloca_in(b)))
        }
        Stmt::Block(v) => v.iter().map(marks_needed).max().unwrap_or(0),
        Stmt::If(_, a, b) => {
            marks_needed(a).max(b.as_deref().map(marks_needed).unwrap_or(0))
        }
        Stmt::Switch(_, b, _, _) | Stmt::Case(_, b) | Stmt::Default(_, b) | Stmt::Label(_, b) => {
            marks_needed(b)
        }
        Stmt::Try(t) => t
            .body
            .iter()
            .chain(t.catches.iter().flat_map(|c| c.body.iter()))
            .map(marks_needed)
            .max()
            .unwrap_or(0),
        _ => 0,
    }
}

/// Which definitions this object has to contain.
///
/// See the comment at the call site. The answer is deliberately too large
/// wherever it is unsure: an extra function in an object is bytes, and a
/// missing one is a link failure.
fn reachable(unit: &Unit) -> std::collections::HashSet<String> {
    use std::collections::HashSet;
    let mut want: Vec<String> = Vec::new();
    // Anything the unit's own source writes.
    want.extend(unit.mentions.iter().cloned());
    // Anything a global's initialiser points at, and the globals themselves.
    for g in &unit.globals {
        want.push(g.name.clone());
        collect_init(&g.init, &mut want);
    }
    // File-scope assembly can name anything, and we cannot parse it, so every
    // identifier-like word in it counts.
    for text in &unit.file_asm {
        let mut word = String::new();
        for c in text.chars() {
            if c == '_' || c.is_ascii_alphanumeric() {
                word.push(c);
            } else if !word.is_empty() {
                want.push(std::mem::take(&mut word));
            }
        }
        if !word.is_empty() {
            want.push(word);
        }
    }
    let mut out: HashSet<String> = HashSet::new();
    // External linkage is always emitted: this object's job is to provide it.
    for f in &unit.functions {
        if !f.is_static {
            out.insert(f.name.clone());
            want.extend(f.mentions.iter().cloned());
        }
    }
    let mut queue: Vec<String> = want;
    while let Some(name) = queue.pop() {
        if !out.insert(name.clone()) {
            continue;
        }
        if let Some(f) = unit.functions.iter().find(|f| f.name == name) {
            queue.extend(f.mentions.iter().cloned());
        }
    }
    out
}

fn collect_init(init: &super::ast::Init, out: &mut Vec<String>) {
    match init {
        super::ast::Init::Addr(label, _) => out.push(label.clone()),
        super::ast::Init::Parts(parts) => {
            for (_, p) in parts {
                collect_init(p, out);
            }
        }
        _ => {}
    }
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
        eh: Vec::new(),
        ehtypes: Vec::new(),
        actions: Vec::new(),
        eh_slot: 0,
        vla_level: 0,
        in_try: false,
        dwrefs: std::collections::BTreeSet::new(),
        unit_typeinfos: unit.typeinfos.clone(),
        defined: unit
            .functions
            .iter()
            .map(|f| f.name.clone())
            .chain(
                unit.globals
                    .iter()
                    .filter(|g| !(g.is_extern && matches!(g.init, Init::None)))
                    .map(|g| g.name.clone()),
            )
            // STRING LITERALS BELONG IN HERE TOO. The parser turns one into a
            // `Global` naming a `.Lstr` label in this unit's own `.rodata`,
            // which is as local as a symbol gets - and a local label has no
            // GOT entry at all, so leaving them out would turn every string
            // in the program into an assembler error.
            .chain(unit.strings.iter().map(|(label, _)| label.clone()))
            .collect(),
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

    // -------------------------------------------------- partial-width moves

    /// Load the low `n` bytes at `off(base)` into `dst`, zero-extended. `n` is
    /// 1 to 8; `%r11` is the scratch, so neither `dst` nor `base` may be it.
    ///
    /// AN ODD TAIL IS READ A BYTE AT A TIME rather than as a whole eightbyte. A
    /// 12-byte struct's second eightbyte holds four bytes of object and four of
    /// nothing, and those four may be the first bytes of a page that is not
    /// mapped - a struct at the end of an allocation is an ordinary thing, not a
    /// corner. gcc reads it piecewise for the same reason.
    fn load_bytes(&mut self, dst: &str, base: &str, off: i64, n: u64) {
        let s = match n {
            8 => format!("mov {off}({base}), {dst}"),
            4 => format!("mov {off}({base}), {}", reg_at(dst, 4)),
            2 => format!("movzwl {off}({base}), {}", reg_at(dst, 4)),
            1 => format!("movzbl {off}({base}), {}", reg_at(dst, 4)),
            _ => {
                let z = format!("xor {}, {}", reg_at(dst, 4), reg_at(dst, 4));
                self.emit(&z);
                for k in (0..n).rev() {
                    let s = format!("shl $8, {dst}");
                    self.emit(&s);
                    let s = format!("movzbl {}({base}), %r11d", off + k as i64);
                    self.emit(&s);
                    let s = format!("or %r11, {dst}");
                    self.emit(&s);
                }
                return;
            }
        };
        self.emit(&s);
    }

    /// Store the low `n` bytes of `src` to `off(base)`. DESTROYS `src`, which
    /// is why every caller hands it a scratch copy rather than the register the
    /// value arrived in.
    fn store_bytes(&mut self, src: &str, base: &str, off: i64, n: u64) {
        let s = match n {
            8 => format!("mov {src}, {off}({base})"),
            4 => format!("mov {}, {off}({base})", reg_at(src, 4)),
            2 => format!("mov {}, {off}({base})", reg_at(src, 2)),
            1 => format!("mov {}, {off}({base})", reg_at(src, 1)),
            _ => {
                for k in 0..n {
                    let s = format!("mov {}, {}({base})", reg_at(src, 1), off + k as i64);
                    self.emit(&s);
                    let s = format!("shr $8, {src}");
                    self.emit(&s);
                }
                return;
            }
        };
        self.emit(&s);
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
        // ONLY WHAT IS REACHABLE. A `static` function defined in a header
        // and referred to by nothing is dead code, and a real compiler drops
        // it. This one used to emit all of them, which made every object
        // depend on the text of every inline function in every header it
        // read - so editing one body moved 40 of 44 objects in 032's M8,
        // including units that never call it. No key can be more precise than
        // the compiler's dead-code elimination.
        //
        // Conservative in every direction that matters: external linkage is
        // always emitted, because another unit may call it; the roots include
        // every identifier the unit's own file writes, every label a global's
        // initialiser points at, and every word of file-scope assembly; and
        // the closure runs to a fixed point over what each emitted body
        // mentions.
        let emit = reachable(unit);
        for f in &unit.functions {
            if !emit.contains(&f.name) {
                continue;
            }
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

        // EVERY OBJECT HAS TO SAY THAT IT DOES NOT NEED AN EXECUTABLE STACK.
        //
        // The note is empty and its absence is what matters: a linker that
        // finds no `.note.GNU-stack` in an input object assumes the object was
        // built by a toolchain too old to say, and marks the stack of the
        // whole program executable. One object without it is enough. It
        // announced itself as a warning while linking libuv -
        //
        //   missing .note.GNU-stack section implies executable stack
        //
        // - and a warning is all it would ever have been, while the program it
        // produced ran with a weaker memory protection than every other object
        // in the link asked for.
        let infos = std::mem::take(&mut self.unit_typeinfos);
        for t in &infos {
            self.typeinfo(t);
        }
        // THE INDIRECTION CELLS THE EXCEPTION TABLES NAME. One per symbol,
        // weak and in a group of its own, so that the many objects that
        // throw an `int` do not each contribute a different cell for
        // `_ZTIi`; hidden, so the cell is never the one another shared object
        // resolves to.
        let refs: Vec<String> = self.dwrefs.iter().cloned().collect();
        for s in refs {
            let d = format!("  .hidden DW.ref.{s}");
            self.raw(&d);
            let d = format!("  .weak DW.ref.{s}");
            self.raw(&d);
            let d = format!(
                "  .section .data.rel.ro.local.DW.ref.{s},\"awG\",@progbits,DW.ref.{s},comdat"
            );
            self.raw(&d);
            self.raw("  .align 8");
            let d = format!("  .type DW.ref.{s}, @object");
            self.raw(&d);
            let d = format!("  .size DW.ref.{s}, 8");
            self.raw(&d);
            let d = format!("DW.ref.{s}:");
            self.raw(&d);
            let d = format!("  .quad {s}");
            self.raw(&d);
        }
        self.raw("  .section .note.GNU-stack,\"\",@progbits");
        Ok(())
    }

    fn global(&mut self, g: &Global) -> Result<(), Error> {
        let size = self.types.size_of(g.ty).max(1);
        let align = self.types.align_of(g.ty).max(1);
        let zero = matches!(g.init, Init::None);
        if g.is_comdat {
            let sect = if zero { "bss" } else { "data" };
            let s = format!(
                "  .section .{}.{},\"awG\",@progbits,{},comdat",
                sect, g.name, g.name
            );
            self.raw(&s);
            let w = format!("  .weak {}", g.name);
            self.raw(&w);
        } else {
            if !g.is_static {
                let s = format!("  .globl {}", g.name);
                self.raw(&s);
            }
            let sect = if zero { "  .bss" } else { "  .data" };
            self.raw(sect);
        }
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
            // A VARIABLE-LENGTH ARRAY'S SLOT HOLDS A POINTER. Its type says
            // nothing about its size - the length is a value the program
            // computes, not a property of the type - so asking `size_of` for
            // one answers zero, which is right about the type and useless as a
            // frame slot.
            let (size, align) = if l.vla_size.is_some() {
                (8i64, 8i64)
            } else {
                (
                    self.types.size_of(l.ty).max(1) as i64,
                    self.types.align_of(l.ty).max(1) as i64,
                )
            };
            off += size;
            off = (off + align - 1) / align * align;
            offsets[i] = -off;
        }
        // A FUNCTION THAT DECLARES ONE AND ALSO JUMPS IS REFUSED BY NAME,
        // rather than compiled into a wrong answer. See `jumps_in`.
        let allocates = f.body.iter().any(alloca_in);
        if allocates && f.body.iter().any(jumps_in) {
            return Err(err(
                f.loc,
                "a variable-length array in a function that also contains a `goto` or a \
`switch` is not implemented: the storage is taken where the declaration stands, so a \
jump past it would leave the array pointing at whatever the frame held",
            ));
        }
        // WHERE THE STACK POINTER WAS, one word per nesting level of loops
        // that declare one. See `marks_needed`.
        let marks = f.body.iter().map(marks_needed).max().unwrap_or(0);
        let mut mark_base: i64 = 0;
        if marks > 0 {
            off = (off + 7) / 8 * 8;
            off += 8 * marks as i64;
            mark_base = -off;
        }
        // THREE WORDS FOR THE UNWINDER, in any function that throws or
        // catches. A landing pad is entered from the unwinder rather than
        // from a jump in this function's own code, with the exception object
        // in %rax and the matched handler's index in %rdx, so nothing has had
        // the chance to make room: the pad's first act has to be a store to a
        // slot that already exists. The third word holds the buffer
        // `__cxa_allocate_exception` returns while the thrown value is
        // evaluated into it.
        let (has_try, has_throw) = eh_in(&f.body);
        let mut eh_slot: i64 = 0;
        if has_try || has_throw {
            off = (off + 7) / 8 * 8;
            off += 24;
            eh_slot = -off;
        }
        // A VARIADIC FUNCTION NEEDS A REGISTER SAVE AREA: six integer
        // registers (48 bytes) then eight vector ones (128), which is where
        // `va_arg` reads the arguments that arrived in registers from. It is
        // 16-byte aligned because the vector half is stored with `movaps`,
        // which faults on a misaligned address rather than being slow.
        let fty = self.types.as_func(f.ty);
        let variadic = fty.map(|x| x.variadic).unwrap_or(false);
        let ret_ty = fty.map(|x| x.ret).unwrap_or(VOID);
        // A MEMORY-CLASS RETURN VALUE IS WRITTEN THROUGH A HIDDEN POINTER that
        // the caller passes in %rdi. %rdi does not survive the body, so it is
        // spilled to a frame slot of its own on entry, and the epilogue hands
        // it back in %rax - which the ABI requires even of a caller that
        // already knows where it told the callee to write.
        let sret = matches!(self.types.kind(ret_ty), TyKind::Record(_))
            && classify(self.types, ret_ty).is_none();
        let mut sret_slot: i64 = 0;
        if sret {
            off += 8;
            off = (off + 7) / 8 * 8;
            sret_slot = -off;
        }
        let mut va_base: i64 = 0;
        if variadic {
            off = (off + 15) / 16 * 16;
            off += 176;
            va_base = -off;
        }
        let frame = ((off + 15) / 16 * 16) as u64;

        if f.is_comdat {
            // Its own section group, so the linker keeps one copy of the
            // many that every unit using it emits.
            let s = format!(
                "  .section .text.{},\"axG\",@progbits,{},comdat",
                f.name, f.name
            );
            self.raw(&s);
            let w = format!("  .weak {}", f.name);
            self.raw(&w);
        } else {
            if !f.is_static {
                let s = format!("  .globl {}", f.name);
                self.raw(&s);
            }
            self.raw("  .text");
        }
        let t = format!("  .type {}, @function", f.name);
        self.raw(&t);
        let l = format!("{}:", f.name);
        self.raw(&l);
        // The other names for this code, in the same section group.
        for a in &f.aliases {
            let g = if f.is_comdat {
                format!("  .weak {a}")
            } else {
                format!("  .globl {a}")
            };
            self.raw(&g);
            let s = format!("  .set {a}, {}", f.name);
            self.raw(&s);
        }
        // CFI IN EVERY FUNCTION, NOT ONLY THE ONES THAT CATCH. The unwinder
        // walks the stack by reading these directives, so a function in the
        // middle of the stack that knows nothing about exceptions still has
        // to describe its own prologue, or a throw below it can never reach a
        // handler above it. Three directives cover this prologue because it
        // is the same prologue every time: the frame pointer is always set
        // up, which costs an instruction and buys an unwind description that
        // does not change as the body is emitted.
        let lsda = self.next_label();
        self.raw("  .cfi_startproc");
        if has_try {
            self.raw("  .cfi_personality 0x9b, DW.ref.__gxx_personality_v0");
            let s = format!("  .cfi_lsda 0x1b, .LLSDA{lsda}");
            self.raw(&s);
            self.dwrefs.insert("__gxx_personality_v0".to_string());
        }
        self.emit("push %rbp");
        self.raw("  .cfi_def_cfa_offset 16");
        self.raw("  .cfi_offset %rbp, -16");
        self.emit("mov %rsp, %rbp");
        self.raw("  .cfi_def_cfa_register %rbp");
        if frame > 0 {
            let s = format!("sub ${frame}, %rsp");
            self.emit(&s);
        }
        self.depth = 0;
        if sret {
            let s = format!("mov %rdi, {sret_slot}(%rbp)");
            self.emit(&s);
        }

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
        // WHERE EACH PARAMETER ARRIVES IS THE CALLER'S PLAN, READ BACK. The two
        // register files are counted separately, so a float parameter does not
        // consume an integer register or the other way round, and a struct may
        // consume one of each.
        let ptys: Vec<TypeId> = f.locals[..f.params].iter().map(|l| l.ty).collect();
        let (plan, _, _) = plan_args(self.types, &ptys, sret);
        for i in 0..f.params {
            let ty = ptys[i];
            match &plan[i] {
                // A PARAMETER PAST THE REGISTERS ARRIVES ON THE STACK, just
                // above the saved %rbp and the return address, one eightbyte
                // per slot. Rather than copying it into a frame slot, the
                // parameter IS that slot: its offset is positive instead of
                // negative, and everything else in the compiler goes on
                // treating it as an ordinary local. A narrow parameter sits in
                // the low bytes of its eightbyte, which is what little-endian
                // means, so reading one byte from the same address is right -
                // and a MEMORY-class struct is simply laid out there already.
                Slot::Stack(idx, _) => offsets[i] = 16 + 8 * *idx as i64,
                Slot::Flt(k) => {
                    let s = format!("mov{} {}, {}(%rbp)", self.fs(ty), ARGSF[*k], offsets[i]);
                    self.emit(&s);
                }
                Slot::Int(k) => {
                    let s = match self.types.size_of(ty) {
                        1 => format!("mov {}, {}(%rbp)", ARGS8[*k], offsets[i]),
                        2 => format!("mov {}, {}(%rbp)", ARGS16[*k], offsets[i]),
                        4 => format!("mov {}, {}(%rbp)", ARGS32[*k], offsets[i]),
                        _ => format!("mov {}, {}(%rbp)", ARGS64[*k], offsets[i]),
                    };
                    self.emit(&s);
                }
                Slot::Parts(parts) => {
                    // A struct that arrived in registers is written into its
                    // frame slot eightbyte by eightbyte, so that the rest of
                    // the compiler sees an ordinary local with an address.
                    // %r11 is the scratch: it is caller-saved and is not an
                    // argument register, so nothing still to be stored is in
                    // it.
                    let size = self.types.size_of(ty);
                    let parts: Vec<Part> = parts.clone();
                    for (j, p) in parts.iter().enumerate() {
                        let n = eb_bytes(size, j);
                        let at = offsets[i] + 8 * j as i64;
                        match p {
                            Part::Flt(k) if n == 8 => {
                                let s = format!("movsd {}, {}(%rbp)", ARGSF[*k], at);
                                self.emit(&s);
                            }
                            Part::Flt(k) if n == 4 => {
                                let s = format!("movss {}, {}(%rbp)", ARGSF[*k], at);
                                self.emit(&s);
                            }
                            Part::Flt(k) => {
                                let s = format!("movq {}, %r11", ARGSF[*k]);
                                self.emit(&s);
                                self.store_bytes("%r11", "%rbp", at, n);
                            }
                            Part::Int(k) => {
                                let s = format!("mov {}, %r11", ARGS64[*k]);
                                self.emit(&s);
                                self.store_bytes("%r11", "%rbp", at, n);
                            }
                        }
                    }
                }
            }
        }

        // Where `va_start` must start reading: past the named parameters of
        // each kind, counted from the plan rather than from the parameter list,
        // because a parameter is not always one register - a struct can be two,
        // one of each file, and a parameter that arrived on the stack is none.
        let mut named_gp = usize::from(sret);
        let mut named_fp = 0usize;
        for s in &plan {
            match s {
                Slot::Int(_) => named_gp += 1,
                Slot::Flt(_) => named_fp += 1,
                Slot::Parts(ps) => {
                    for p in ps {
                        match p {
                            Part::Int(_) => named_gp += 1,
                            Part::Flt(_) => named_fp += 1,
                        }
                    }
                }
                Slot::Stack(..) => {}
            }
        }
        let fctx = Fn {
            locals: &f.locals,
            offsets: &offsets,
            name: &f.name,
            ret: ret_ty,
            sret: sret_slot,
            va_base,
            named_gp,
            named_fp,
            mark_base,
            marks,
        };
        self.vla_level = 0;
        self.eh_slot = eh_slot;
        self.eh.clear();
        self.ehtypes.clear();
        self.actions.clear();
        for s in &f.body {
            self.stmt(s, &fctx)?;
        }

        // A function that runs off the end returns 0, which is what `main` is
        // allowed to do and what every other function gets for free.
        let e = format!(".Lret.{}:", f.name);
        self.raw(&e);
        if sret {
            // Every path out of a MEMORY-returning function returns the pointer
            // it was given, so it is loaded here once rather than at each
            // `return` - including the path that runs off the end.
            let s = format!("mov {sret_slot}(%rbp), %rax");
            self.emit(&s);
        }
        self.emit("mov %rbp, %rsp");
        self.emit("pop %rbp");
        self.emit("ret");
        self.raw("  .cfi_endproc");
        if has_try {
            self.lsda(lsda, &f.name);
        }
        self.raw("");
        Ok(())
    }

    // ------------------------------------------------------------ exceptions

    /// `try { ... } catch (T x) { ... }`.
    ///
    /// THE HANDLER IS NOT REACHED BY A JUMP, and that is the whole difficulty.
    /// The instructions between the two labels below are recorded in this
    /// function's exception table; when a throw happens anywhere inside them,
    /// including several frames down inside a function called from them, the
    /// unwinder walks back to this frame, asks the personality routine whether
    /// this region handles the thrown type, and resumes execution AT THE
    /// LANDING PAD with the exception object in %rax and the matched handler's
    /// index in %rdx. Everything after the pad label is working out which
    /// handler that index means.
    fn try_stmt(&mut self, t: &super::ast::Try, f: &Fn) -> Result<(), Error> {
        if self.in_try {
            return Err(err(
                t.loc,
                "a `try` inside another `try`'s body is not emitted yet: the call-site \
                 table the unwinder reads has to be sorted and non-overlapping, so a \
                 nested region would have to split the enclosing one into the part \
                 before it and the part after, with the inner handlers tried first. \
                 Refused rather than written wrongly, because a region the unwinder \
                 reads past is a handler that silently never runs",
            ));
        }
        let n = self.next_label();
        let start = format!(".LTS{n}");
        let end = format!(".LTE{n}");
        let pad = format!(".LTP{n}");
        let after = format!(".LTX{n}");

        // EACH HANDLER GETS AN INDEX INTO THIS FUNCTION'S TYPES TABLE, and
        // the indices are chained into one list of action records in the
        // order the handlers were written, which is the order the standard
        // says they are tried in.
        let first = self.actions.len();
        let mut filters = Vec::new();
        for (k, c) in t.catches.iter().enumerate() {
            self.ehtypes.push(c.info.clone());
            if let Some(s) = &c.info {
                self.dwrefs.insert(s.clone());
            }
            filters.push(self.ehtypes.len());
            self.actions.push((self.ehtypes.len(), k + 1 == t.catches.len()));
        }
        // An action index in a call-site entry is a one-based byte offset
        // into the action table, and each record here is two bytes.
        self.eh.push((start.clone(), end.clone(), pad.clone(), 2 * first + 1));

        let l = format!("{start}:");
        self.raw(&l);
        self.in_try = true;
        let mut r = Ok(());
        for s in &t.body {
            r = self.stmt(s, f);
            if r.is_err() {
                break;
            }
        }
        self.in_try = false;
        r?;
        let l = format!("{end}:");
        self.raw(&l);
        let j = format!("jmp {after}");
        self.emit(&j);

        // THE HANDLERS NEED A CALL-SITE ENTRY OF THEIR OWN, with no landing
        // pad, and leaving it out cost an afternoon. The personality routine
        // does not treat an address missing from this table as "nothing to do
        // here": it treats it as the compiler having lost track, and calls
        // `terminate`. A `throw` inside a handler - a re-throw - is in exactly
        // that position, so `throw;` aborted the program instead of reaching
        // the handler one frame up. The entry below says "unwind through".
        self.eh.push((end.clone(), after.clone(), String::new(), 0));

        let l = format!("{pad}:");
        self.raw(&l);
        let eh = self.eh_slot;
        let s = format!("mov %rax, {eh}(%rbp)");
        self.emit(&s);
        let s = format!("mov %rdx, {}(%rbp)", eh + 8);
        self.emit(&s);
        for (k, filter) in filters.iter().enumerate() {
            let s = format!("cmp ${filter}, %edx");
            self.emit(&s);
            let j = format!("je .LTH{n}.{k}");
            self.emit(&j);
        }
        // NO HANDLER CLAIMED IT. This region is only ever entered for a catch
        // at present, so reaching here would be the unwinder and this table
        // disagreeing; handing the exception back is the one safe answer, and
        // it is also what the frame will need once destructors run on the way
        // out and a region is entered as a cleanup.
        let s = format!("mov {eh}(%rbp), %rdi");
        self.emit(&s);
        self.emit("call _Unwind_Resume@PLT");

        for (k, c) in t.catches.iter().enumerate() {
            let l = format!(".LTH{n}.{k}:");
            self.raw(&l);
            let s = format!("mov {eh}(%rbp), %rdi");
            self.emit(&s);
            self.emit("call __cxa_begin_catch@PLT");
            // %rax is now the address of the thrown object.
            if let Some(slot) = c.slot {
                let dst = f.offsets[slot];
                if c.by_ref {
                    let s = format!("mov %rax, {dst}(%rbp)");
                    self.emit(&s);
                } else if matches!(c.size, 1 | 2 | 4 | 8) {
                    let (ld, st) = match c.size {
                        1 => ("movzbl (%rax), %ecx", format!("mov %cl, {dst}(%rbp)")),
                        2 => ("movzwl (%rax), %ecx", format!("mov %cx, {dst}(%rbp)")),
                        4 => ("mov (%rax), %ecx", format!("mov %ecx, {dst}(%rbp)")),
                        _ => ("mov (%rax), %rcx", format!("mov %rcx, {dst}(%rbp)")),
                    };
                    self.emit(ld);
                    self.emit(&st);
                } else if c.size > 0 {
                    let s = format!("lea {dst}(%rbp), %rdi");
                    self.emit(&s);
                    self.emit("mov %rax, %rsi");
                    let s = format!("mov ${}, %rcx", c.size);
                    self.emit(&s);
                    self.emit("rep movsb");
                }
            }
            for s in &c.body {
                self.stmt(s, f)?;
            }
            self.emit("call __cxa_end_catch@PLT");
            let j = format!("jmp {after}");
            self.emit(&j);
        }
        let l = format!("{after}:");
        self.raw(&l);
        Ok(())
    }

    /// `throw e`, and a bare `throw` inside a handler.
    ///
    /// The runtime allocates the exception, this writes the value into it, and
    /// `__cxa_throw` never returns.
    fn throw_stmt(&mut self, t: &super::ast::Throw, f: &Fn) -> Result<(), Error> {
        let Some(v) = &t.value else {
            self.emit("call __cxa_rethrow@PLT");
            return Ok(());
        };
        let buf = self.eh_slot + 16;
        let s = format!("mov ${}, %rdi", t.size.max(1));
        self.emit(&s);
        self.emit("call __cxa_allocate_exception@PLT");
        let s = format!("mov %rax, {buf}(%rbp)");
        self.emit(&s);
        // THE VALUE GOES INTO THAT BUFFER. A record evaluates to the address
        // of its own storage, so it is copied; anything else arrives in a
        // register. The buffer is read back out of its frame slot each time
        // because evaluating the value is free to clobber every register.
        self.expr(v, f)?;
        if matches!(self.types.kind(t.ty), TyKind::Record(_)) {
            self.emit("mov %rax, %rsi");
            let s = format!("mov {buf}(%rbp), %rdi");
            self.emit(&s);
            let s = format!("mov ${}, %rcx", t.size);
            self.emit(&s);
            self.emit("rep movsb");
        } else if matches!(self.types.kind(t.ty), TyKind::Float(_)) {
            let s = format!("mov {buf}(%rbp), %rax");
            self.emit(&s);
            let s = format!("mov{} %xmm0, (%rax)", self.fs(t.ty));
            self.emit(&s);
        } else {
            let s = format!("mov {buf}(%rbp), %rcx");
            self.emit(&s);
            self.emit(match t.size {
                1 => "mov %al, (%rcx)",
                2 => "mov %ax, (%rcx)",
                4 => "mov %eax, (%rcx)",
                _ => "mov %rax, (%rcx)",
            });
        }
        let s = format!("mov {buf}(%rbp), %rdi");
        self.emit(&s);
        // THROUGH THE GOT, ALWAYS. A typeinfo for a built-in type lives in
        // libstdc++ and its address is not known until load time; one for a
        // class defined here is in this object, and the indirection costs a
        // load. Being right in both cases is worth the load.
        let s = format!("mov {}@GOTPCREL(%rip), %rsi", t.info);
        self.emit(&s);
        self.emit("xor %edx, %edx");
        self.emit("call __cxa_throw@PLT");
        Ok(())
    }

    /// A class's `type_info` object and the name string it points at.
    fn typeinfo(&mut self, t: &super::ast::TypeInfo) {
        let name = format!("_ZTS{}", t.mangled);
        let d = format!("  .weak {name}");
        self.raw(&d);
        let d = format!("  .section .rodata.{name},\"aG\",@progbits,{name},comdat");
        self.raw(&d);
        let d = format!("  .type {name}, @object");
        self.raw(&d);
        let d = format!("  .size {name}, {}", t.mangled.len() + 1);
        self.raw(&d);
        let d = format!("{name}:");
        self.raw(&d);
        let d = format!("  .asciz \"{}\"", t.mangled);
        self.raw(&d);

        let d = format!("  .weak {}", t.symbol);
        self.raw(&d);
        let d = format!(
            "  .section .data.rel.ro.{},\"awG\",@progbits,{},comdat",
            t.symbol, t.symbol
        );
        self.raw(&d);
        self.raw("  .align 8");
        let d = format!("  .type {}, @object", t.symbol);
        self.raw(&d);
        let words = if t.base.is_some() { 3 } else { 2 };
        let d = format!("  .size {}, {}", t.symbol, 8 * words);
        self.raw(&d);
        let d = format!("{}:", t.symbol);
        self.raw(&d);
        // THE FIRST WORD IS THE VTABLE OF THE type_info SUBCLASS, past its two
        // leading words, which is how the runtime tells one shape from the
        // other. `__si_class_type_info` is the shape with one base at offset
        // zero, and single inheritance is the only kind this compiler has.
        match &t.base {
            None => self.raw("  .quad _ZTVN10__cxxabiv117__class_type_infoE+16"),
            Some(_) => self.raw("  .quad _ZTVN10__cxxabiv120__si_class_type_infoE+16"),
        }
        let d = format!("  .quad {name}");
        self.raw(&d);
        if let Some(b) = &t.base {
            let d = format!("  .quad {b}");
            self.raw(&d);
        }
    }

    /// The function's exception table: which ranges are protected, where each
    /// one's landing pad is, and which typeinfos its handlers name.
    fn lsda(&mut self, n: usize, func: &str) {
        self.raw("  .section .gcc_except_table,\"a\",@progbits");
        self.raw("  .align 4");
        let l = format!(".LLSDA{n}:");
        self.raw(&l);
        // @LPStart omitted, so a landing pad is an offset from the function
        // itself. @TType indirect, pc-relative and four bytes, which is what
        // naming a typeinfo in another object requires.
        self.raw("  .byte 0xff");
        self.raw("  .byte 0x9b");
        let s = format!("  .uleb128 .LTTB{n}-.LTTR{n}");
        self.raw(&s);
        let l = format!(".LTTR{n}:");
        self.raw(&l);
        self.raw("  .byte 0x01");
        let s = format!("  .uleb128 .LCSE{n}-.LCSB{n}");
        self.raw(&s);
        let l = format!(".LCSB{n}:");
        self.raw(&l);
        for (start, end, pad, action) in std::mem::take(&mut self.eh) {
            let s = format!("  .uleb128 {start}-{func}");
            self.raw(&s);
            let s = format!("  .uleb128 {end}-{start}");
            self.raw(&s);
            // A range with no landing pad is written as offset zero, which is
            // never a real pad because a function's first instruction cannot
            // be one.
            if pad.is_empty() {
                self.raw("  .uleb128 0");
            } else {
                let s = format!("  .uleb128 {pad}-{func}");
                self.raw(&s);
            }
            let s = format!("  .uleb128 {action}");
            self.raw(&s);
        }
        let l = format!(".LCSE{n}:");
        self.raw(&l);
        // Two bytes each: the types-table index this record matches, and how
        // far on the next record of the chain is, zero ending it.
        for (filter, last) in std::mem::take(&mut self.actions) {
            let s = format!("  .sleb128 {filter}");
            self.raw(&s);
            let s = format!("  .sleb128 {}", i32::from(!last));
            self.raw(&s);
        }
        // THE TYPES TABLE IS INDEXED BACKWARDS FROM ITS END, so it is written
        // in reverse: index 1 is the entry immediately before the base.
        self.raw("  .align 4");
        let types = std::mem::take(&mut self.ehtypes);
        for t in types.iter().rev() {
            match t {
                Some(s) => {
                    let d = format!("  .long DW.ref.{s}-.");
                    self.raw(&d);
                }
                // `catch (...)`, which the ABI spells as a null entry.
                None => self.raw("  .long 0"),
            }
        }
        let l = format!(".LTTB{n}:");
        self.raw(&l);
        self.raw("  .text");
    }

    // ------------------------------------------------------------ statements

    fn stmt(&mut self, s: &Stmt, f: &Fn) -> Result<(), Error> {
        match s {
            Stmt::Try(t) => self.try_stmt(t, f),
            Stmt::Throw(t) => self.throw_stmt(t, f),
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
            Stmt::Alloca(i) => {
                // The byte count is already in its own local, put there by the
                // statement before this one. Rounding up to sixteen keeps the
                // stack pointer as aligned as the prologue left it, which
                // every call in the rest of the body depends on.
                let Some(s) = f.locals[*i].vla_size else {
                    return Err(err(
                        Loc::new(super::lex::FileId(0), 0, 0),
                        "an allocation for a local that carries no size",
                    ));
                };
                let s = format!("mov {}(%rbp), %rax", f.offsets[s]);
                self.emit(&s);
                self.emit("add $15, %rax");
                self.emit("and $-16, %rax");
                self.emit("sub %rax, %rsp");
                let s = format!("mov %rsp, {}(%rbp)", f.offsets[*i]);
                self.emit(&s);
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
                if matches!(self.types.kind(f.ret), TyKind::Record(_)) {
                    self.return_struct(e, f)?;
                } else {
                    self.expr(e, f)?;
                }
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
                let mark = self.vla_save(body, f);
                let l = format!(".Lbegin{n}:");
                self.raw(&l);
                self.vla_restore(mark);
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
                // `break` leaves by here too, which is why the stack pointer
                // comes back at the end as well as at the top.
                self.vla_restore(mark);
                self.vla_done(mark);
                Ok(())
            }
            Stmt::DoWhile(body, c) => {
                let n = self.next_label();
                let mark = self.vla_save(body, f);
                let l = format!(".Lbegin{n}:");
                self.raw(&l);
                self.vla_restore(mark);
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
                self.vla_restore(mark);
                self.vla_done(mark);
                Ok(())
            }
            Stmt::For(init, cond, step, body) => {
                let n = self.next_label();
                if let Some(i) = init {
                    self.stmt(i, f)?;
                }
                // AFTER THE INITIALISER, deliberately: an array the
                // initialiser declared lives for the whole loop, so the mark
                // has to be taken where the stack pointer already includes it.
                let mark = self.vla_save(body, f);
                let l = format!(".Lbegin{n}:");
                self.raw(&l);
                self.vla_restore(mark);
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
                self.vla_restore(mark);
                self.vla_done(mark);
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

    /// `return s;` where the function returns a struct.
    ///
    /// The source is an ADDRESS, like every other struct value here. Where it
    /// has to go is the ABI's decision: into the caller's buffer if the type is
    /// MEMORY class, otherwise into up to two registers of each file.
    /// Remember where the stack pointer is, for a loop whose body declares a
    /// variable-length array, and take the next mark word. `None` for every
    /// other loop, and then `vla_restore` and `vla_done` do nothing.
    fn vla_save(&mut self, body: &Stmt, f: &Fn) -> Option<i64> {
        if f.marks == 0 || !alloca_in(body) {
            return None;
        }
        let at = f.mark_base + 8 * self.vla_level as i64;
        self.vla_level += 1;
        let s = format!("mov %rsp, {at}(%rbp)");
        self.emit(&s);
        Some(at)
    }

    /// Put the stack pointer back where the mark says. Emitted at the top of
    /// every iteration, so a loop that allocates a thousand times uses the
    /// space of one, and after the loop, so a `break` leaves nothing behind.
    fn vla_restore(&mut self, mark: Option<i64>) {
        if let Some(at) = mark {
            let s = format!("mov {at}(%rbp), %rsp");
            self.emit(&s);
        }
    }

    /// Give the mark word back, so the loop beside this one reuses it.
    fn vla_done(&mut self, mark: Option<i64>) {
        if mark.is_some() {
            self.vla_level -= 1;
        }
    }

    fn return_struct(&mut self, e: &Expr, f: &Fn) -> Result<(), Error> {
        let ty = f.ret;
        if !self.types.compatible(ty, e.ty) {
            return Err(err(
                e.loc,
                format!(
                    "returning {} from a function that returns {}",
                    self.types.name_of(e.ty),
                    self.types.name_of(ty)
                ),
            ));
        }
        let size = self.types.size_of(ty);
        self.expr(e, f)?;
        match classify(self.types, ty) {
            None => {
                // The pointer is in the frame slot the prologue spilled it to,
                // and %rax already holds the source. `rep movsb` clobbers
                // %rdi, %rsi and %rcx, none of which is live between
                // statements in this machine model, and the direction flag is
                // clear by the ABI on entry and is never set here.
                self.emit("mov %rax, %rsi");
                let s = format!("mov {}(%rbp), %rdi", f.sret);
                self.emit(&s);
                let s = format!("mov ${size}, %rcx");
                self.emit(&s);
                self.emit("rep movsb");
            }
            Some(ebs) => {
                // The source address moves out of %rax first, because %rax is
                // where the first integer eightbyte has to end up.
                self.emit("mov %rax, %r10");
                let mut ni = 0usize;
                let mut nf = 0usize;
                for (j, c) in ebs.iter().enumerate() {
                    let n = eb_bytes(size, j);
                    let at = 8 * j as i64;
                    match c {
                        Eb::Int => {
                            let r = RETI[ni];
                            self.load_bytes(r, "%r10", at, n);
                            ni += 1;
                        }
                        Eb::Sse => {
                            let r = RETF[nf];
                            if n == 8 {
                                let s = format!("movsd {at}(%r10), {r}");
                                self.emit(&s);
                            } else if n == 4 {
                                let s = format!("movss {at}(%r10), {r}");
                                self.emit(&s);
                            } else {
                                self.load_bytes("%rax", "%r10", at, n);
                                let s = format!("movq %rax, {r}");
                                self.emit(&s);
                            }
                            nf += 1;
                        }
                    }
                }
            }
        }
        Ok(())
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
                // A VARIABLE-LENGTH ARRAY'S ADDRESS IS A LOAD, not an offset
                // from the frame pointer: its storage is somewhere below the
                // frame, wherever the stack pointer had reached when the
                // declaration was run, and the slot holds that address.
                let s = if f.locals[*i].vla_size.is_some() {
                    format!("mov {}(%rbp), %rax", f.offsets[*i])
                } else {
                    format!("lea {}(%rbp), %rax", f.offsets[*i])
                };
                self.emit(&s);
                Ok(())
            }
            ExprKind::Global(name) => {
                // A SYMBOL THIS UNIT DOES NOT DEFINE NEEDS THE GOT.
                //
                // The earlier form here was `lea name(%rip), %rax` for every
                // global, with a comment claiming it "works for anything in
                // this object and for anything the linker can resolve
                // directly". The second half of that is false, and libuv is
                // where it showed: `uv_pipe_getsockname` passes `getsockname`
                // itself as an argument, and `getsockname` lives in libc.so,
                // so its address is not known until the program is loaded.
                // A RIP-relative lea asks the linker to write that unknown
                // address into `.text`, and the link fails outright -
                //
                //   relocation R_X86_64_PC32 against symbol `getsockname'
                //   can not be used when making a PIE object
                //
                // - which is the only reason this was caught rather than
                // shipped: PIE is the default on this toolchain, and without
                // it the link would have succeeded with a wrong address in a
                // writable-at-load-time `.text`.
                //
                // The GOT is a table the loader fills, so the address is
                // fetched rather than embedded. Through it, the address of
                // anything is correct wherever it turns out to live; the lea
                // stays for this unit's own symbols, where the offset really
                // is a link-time constant and there is nothing to look up.
                let s = if self.defined.contains(name) {
                    format!("lea {name}(%rip), %rax")
                } else {
                    format!("mov {name}@GOTPCREL(%rip), %rax")
                };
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

    fn load(&mut self, ty: TypeId, _loc: Loc) -> Result<(), Error> {
        if matches!(self.types.kind(ty), TyKind::Array(..) | TyKind::Func(_)) {
            // An array's value IS its address; there is nothing to load.
            return Ok(());
        }
        if matches!(self.types.kind(ty), TyKind::Record(_)) {
            // A STRUCT VALUE IS THE ADDRESS OF ITS STORAGE, which `addr` has
            // just put in %rax, so there is nothing to load. No register is
            // wide enough to hold the thing itself, and copying it somewhere
            // here would need a temporary that outlives this expression.
            //
            // That address always points at real storage, because a struct
            // value in this tree only ever comes from a place: a local, a
            // global, a member, a dereference, or the unnamed local the parser
            // binds a call's result to - see `materialise` in `parse.rs`.
            //
            // This used to be a refusal, and the refusal was right while
            // nothing downstream could do anything with an address. Now
            // assignment, argument passing and `return` all can.
            return Ok(());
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
            // A STRUCT ASSIGNMENT IS A COPY, and `rep movsb` is the instruction
            // for it. This was a byte-at-a-time loop - two instructions per
            // byte of struct - which was fine while a struct was copied only by
            // an explicit `b = a;`. Now that a call's result goes through an
            // unnamed local, copies are common enough for that to have become
            // the bulk of the output.
            //
            // The destination is kept in %r10 across the copy because `movsb`
            // advances %rdi, and the VALUE of an assignment expression is its
            // left operand - which here means the destination's address.
            self.emit("mov %rdi, %r10");
            self.emit("mov %rax, %rsi");
            let s = format!("mov ${size}, %rcx");
            self.emit(&s);
            self.emit("rep movsb");
            self.emit("mov %r10, %rax");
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
                // `buf = uv_buf_init(NULL, 0);` - A STRUCT ARRIVING FROM A CALL
                // is the one right-hand side that cannot go through the
                // ordinary path, because the value does not exist until the
                // call has been made and where it lands is the ABI's decision
                // rather than this expression's. See `assign_call`.
                if matches!(self.types.kind(lhs.ty), TyKind::Record(_)) {
                    if let ExprKind::Call(callee, args) = &rhs.kind {
                        return self.assign_call(lhs, callee, args, rhs, f);
                    }
                }
                self.addr(lhs, f)?;
                self.push();
                // A struct right-hand side leaves its ADDRESS in %rax, which is
                // what `store` copies the record's bytes from. Nothing special
                // is needed here for it any more.
                self.expr(rhs, f)?;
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
            // A call reached as a plain expression has nowhere to put a struct,
            // so its value is being discarded - `f();` as a statement, or the
            // left side of a comma. Every struct-valued call whose value is
            // USED is bound to an unnamed local by the parser first, so it
            // arrives here as the right-hand side of an assignment instead.
            ExprKind::Call(callee, args) => self.call(callee, args, e, f, None),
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
            // conversion.
            (4, _) => "mov %eax, %eax",
            // WIDENING IS KEYED ON THE SOURCE'S SIGN, NOT THE DESTINATION'S.
            //
            // C converts the VALUE first and only then reduces it modulo the
            // destination's range, so `(unsigned long)(int)-1` is
            // 0xFFFFFFFFFFFFFFFF: the -1 widens by sign extension and the
            // reinterpretation changes no bits. Keying on the destination
            // zero-extended it to 0x00000000FFFFFFFF instead - a different
            // number, and one that compares unequal to the same expression
            // written any other way.
            //
            // tinyxml2 asks `nBytes == static_cast<size_t>(-1)` to find out
            // whether a length was given. The comparison was false, so it
            // never called `strlen`, and `new char[nBytes+1]` asked for
            // 0xFFFFFFFF+1 bytes of... it allocated, and then `memcpy` was
            // handed a length of 4 billion. The C test suite never caught
            // this: libuv passes 426 tests identically with it in place.
            (8, _) if self.types.size_of(from) < 8 => {
                if self.types.is_signed(from) {
                    "movsx %eax, %rax"
                } else {
                    "mov %eax, %eax"
                }
            }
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

        // A pool of caller-saved registers, minus anything clobbered.
        //
        // %rax IS FIRST IN THE VECTOR BECAUSE REGISTERS ARE TAKEN FROM THE
        // BACK. The comment here used to say "%rax is last so that a statement
        // which also wants it by name (`a`) is more likely to get it", and the
        // code below it pushed %rax onto the end and handed out `free.pop()` -
        // so %rax was the FIRST register given to an `r` operand, and every
        // statement combining `r` with `a` collided on it. `check.sh`'s
        // `asm_specific_register` case passed through the collision because
        // the instruction it produced was `movl %eax, %eax`, a self-move with
        // the value already in the right place.
        const POOL: [&str; 8] =
            ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9", "%r10", "%r11"];
        let mut free: Vec<&str> = Vec::with_capacity(9);
        if !a.clobbers.iter().any(|c| reg_matches(c, "%rax")) {
            free.push("%rax");
        }
        free.extend(
            POOL.iter()
                .copied()
                .filter(|r| !a.clobbers.iter().any(|c| reg_matches(c, r))),
        );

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
            // A NAMED REGISTER THAT IS NOT AVAILABLE, remembered so the
            // diagnostic can say which one rather than "not implemented".
            let mut unavailable: Option<&'static str> = None;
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
                        // IT HAS TO STILL BE FREE. This was
                        // `free.retain(|x| *x != r)` - which removes it if it
                        // is there and succeeds just the same if another
                        // operand of this statement is already holding it, so
                        // two operands got one register and the instruction
                        // operated on the wrong value with nothing downstream
                        // able to notice. Not chosen rather than refused
                        // outright, so a later alternative in the same
                        // constraint still gets its turn.
                        match free.iter().position(|x| *x == r) {
                            Some(at) => {
                                free.remove(at);
                                Some(Where::Reg(r))
                            }
                            None => {
                                unavailable = Some(r);
                                None
                            }
                        }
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
                if let Some(r) = unavailable {
                    return Err(err(
                        a.loc,
                        format!(
                            "constraint `{}` wants {r}, which is clobbered or already \
held by another operand of this statement; no second copy is allocated, and \
sharing it would operate on the wrong value",
                            op.constraint
                        ),
                    ));
                }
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

    /// `s = f(...)` where the value is a struct.
    ///
    /// WHERE IT ARRIVES IS THE ABI'S DECISION. A MEMORY-class return value is
    /// written by the callee through a pointer this call passes in %rdi, and the
    /// destination of the assignment is exactly the right buffer to hand it -
    /// which is what gcc does too, and why there is no temporary on that path. A
    /// register-class one comes back in up to two registers of each file and has
    /// to be stored.
    ///
    /// THE DESTINATION'S ADDRESS IS COMPUTED ONCE either way. Recomputing it
    /// after the call would be simpler and would make `*p++ = f()` increment
    /// twice, so for the register case it is kept on the stack across the call -
    /// there is no register that survives one.
    fn assign_call(
        &mut self,
        lhs: &Expr,
        callee: &Expr,
        args: &[Expr],
        call: &Expr,
        f: &Fn,
    ) -> Result<(), Error> {
        let ty = lhs.ty;
        let size = self.types.size_of(ty);
        let Some(ebs) = classify(self.types, ty) else {
            // MEMORY. The callee fills the destination itself and hands the
            // pointer back in %rax, which is the value of the assignment.
            return self.call(callee, args, call, f, Some(lhs));
        };
        if ebs.is_empty() {
            // An empty struct: the call still happens, and there is nothing to
            // store. The destination's address is still evaluated exactly once,
            // for the same reason as below.
            self.addr(lhs, f)?;
            self.push();
            self.call(callee, args, call, f, None)?;
            self.pop("%rax");
            return Ok(());
        }
        // `dest` is for the hidden pointer and this is not that case, so the
        // call is told nothing: the value comes back in registers and the
        // storing is done here.
        self.addr(lhs, f)?;
        self.push();
        self.call(callee, args, call, f, None)?;
        let n = ebs.len();
        let mut ni = 0usize;
        let mut nf = 0usize;
        for c in &ebs {
            match c {
                Eb::Int => {
                    let s = format!("push {}", RETI[ni]);
                    self.emit(&s);
                    self.depth += 1;
                    ni += 1;
                }
                Eb::Sse => {
                    // Through %r11 rather than %rax, because %rax may be
                    // carrying the other eightbyte.
                    let s = format!("movq {}, %r11", RETF[nf]);
                    self.emit(&s);
                    self.emit("push %r11");
                    self.depth += 1;
                    nf += 1;
                }
            }
        }
        let s = format!("mov {}(%rsp), %rdi", 8 * n);
        self.emit(&s);
        for j in (0..n).rev() {
            self.pop("%r10");
            self.store_bytes("%r10", "%rdi", 8 * j as i64, eb_bytes(size, j));
        }
        // The destination's address is the value of the assignment.
        self.pop("%rax");
        Ok(())
    }

    fn call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        e: &Expr,
        f: &Fn,
        dest: Option<&Expr>,
    ) -> Result<(), Error> {
        // WHICH REGISTER AN ARGUMENT GOES IN depends on how many arguments of
        // ITS OWN KIND came before it, not on its position: `f(1, 1.5, 2)`
        // passes 1 in %rdi, 1.5 in %xmm0 and 2 in %rsi. `plan_args` works that
        // out - for the callee as well as here, from the same code - and also
        // gives the count of vector registers that %al has to carry.
        let ret_record = matches!(self.types.kind(e.ty), TyKind::Record(_));
        let sret = ret_record && classify(self.types, e.ty).is_none();
        let atys: Vec<TypeId> = args.iter().map(|a| a.ty).collect();
        let (plan, nf, ns) = plan_args(self.types, &atys, sret);

        // A MEMORY-CLASS RETURN VALUE WITH NOWHERE TO GO still has to be
        // written somewhere: the callee writes through that pointer
        // unconditionally, and `uv_fs_t f; stat_it();` - a struct-returning
        // call whose value is discarded - is ordinary C. A buffer at the bottom
        // of this call's stack use serves, and is reclaimed with everything
        // else. When there IS a destination it is used directly instead, so
        // this costs nothing in the common case.
        let bslots = if sret && dest.is_none() {
            ((self.types.size_of(e.ty) + 7) / 8).max(1) as usize
        } else {
            0
        };
        if bslots > 0 {
            let s = format!("sub ${}, %rsp", 8 * bslots);
            self.emit(&s);
            self.depth += bslots;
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
        // A STRUCT SPANNING SEVERAL EIGHTBYTES IS PUSHED FROM ITS LAST TO ITS
        // FIRST, for the same reason the arguments are: a push moves
        // downwards, so the eightbyte pushed last ends up lowest, and the
        // callee reads the struct's first eightbyte at the lowest address.
        for i in (0..args.len()).rev() {
            let Slot::Stack(_, slots) = &plan[i] else { continue };
            let slots = *slots;
            if matches!(self.types.kind(args[i].ty), TyKind::Record(_)) {
                let size = self.types.size_of(args[i].ty);
                self.expr(&args[i], f)?;
                self.emit("mov %rax, %r10");
                for j in (0..slots).rev() {
                    self.load_bytes("%rax", "%r10", 8 * j as i64, eb_bytes(size, j));
                    self.push();
                }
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
            match &plan[i] {
                Slot::Stack(..) => continue,
                Slot::Parts(parts) => {
                    let np = parts.len();
                    if np == 0 {
                        // An empty struct argument: the expression is still
                        // evaluated, because it may have side effects, and
                        // nothing is passed.
                        self.expr(&args[i], f)?;
                        continue;
                    }
                    let size = self.types.size_of(args[i].ty);
                    self.expr(&args[i], f)?;
                    self.emit("mov %rax, %r10");
                    for j in (0..np).rev() {
                        self.load_bytes("%rax", "%r10", 8 * j as i64, eb_bytes(size, j));
                        self.push();
                    }
                }
                Slot::Int(_) => {
                    self.expr(&args[i], f)?;
                    self.push();
                }
                Slot::Flt(_) => {
                    self.expr(&args[i], f)?;
                    self.pushf();
                }
            }
        }
        // THE HIDDEN RETURN POINTER, when there is a destination to use. It is
        // computed after every argument is already on the stack, so that
        // whatever `addr` does on the way cannot disturb one - and before the
        // pops, because `addr` may use the very registers they fill. No
        // argument can be in %rdi: `plan_args` was told about the pointer and
        // started at the second register.
        if sret {
            if let Some(d) = dest {
                self.addr(d, f)?;
                self.emit("mov %rax, %rdi");
            }
        }
        for i in 0..args.len() {
            match &plan[i] {
                Slot::Int(k) => self.pop(ARGS64[*k]),
                Slot::Flt(k) => self.popf(ARGSF[*k]),
                Slot::Parts(parts) => {
                    for p in parts.clone() {
                        match p {
                            Part::Int(k) => self.pop(ARGS64[k]),
                            Part::Flt(k) => self.popf(ARGSF[k]),
                        }
                    }
                }
                Slot::Stack(..) => {}
            }
        }
        // The scratch buffer's address, now that the stack above it is exactly
        // the argument block, the padding and the callee slot. A `lea` touches
        // nothing else, so this is safe after the registers are loaded - which
        // `addr` would not be.
        if bslots > 0 {
            let s = format!(
                "lea {}(%rsp), %rdi",
                8 * (ns + pad + usize::from(indirect))
            );
            self.emit(&s);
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
        // Reclaim the stack arguments, the padding, the callee slot and any
        // buffer for a discarded return value.
        let slots = ns + pad + usize::from(indirect) + bslots;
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

// ------------------------------------------- System V eightbyte classification

/// One eightbyte's class.
///
/// The ABI has more of them - X87, X87UP, COMPLEX_X87 - but this compiler maps
/// `long double` to `double` (a narrowing recorded in `ast.rs` rather than
/// pretended away) and has no complex types, so these two are the only ones
/// that can arise.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Eb {
    Int,
    Sse,
}

/// WHICH REGISTER FILE EACH EIGHTBYTE OF AN AGGREGATE BELONGS IN, which decides
/// everything about how a struct is passed and returned.
///
/// `None` is the MEMORY class: on the stack as an argument, through a hidden
/// pointer as a return value. Anything larger than two eightbytes is MEMORY,
/// and so is anything this cannot classify - an incomplete array member, a
/// nesting deeper than eight levels, a leaf that reaches past the size the
/// layout came to. That default is safe in one direction only, and it is this
/// one: MEMORY is always a CORRECT way to pass an object, merely a slower one,
/// while a register class guessed wrongly puts half a struct in the wrong file
/// and nothing downstream can notice.
///
/// `Some(classes)` has one entry per eightbyte. The fields are walked down to
/// their scalar leaves and each leaf merges its own class into every eightbyte
/// it touches; INTEGER beats SSE, because a pointer sharing an eightbyte with a
/// float has to arrive in a general register for the pointer to be usable.
///
/// A UNION NEEDS NOTHING SPECIAL. Every member is at offset 0, so the walk
/// merges them all into the same eightbyte - which is exactly what the ABI says
/// to do. Nor do the aliases this compiler appends for an anonymous member's
/// fields: merging is idempotent, so counting those bytes twice cannot change
/// the answer.
///
/// A FIELD AT AN OFFSET ITS OWN ALIGNMENT DOES NOT PERMIT MAKES THE WHOLE
/// OBJECT MEMORY. The ABI's first classification step says so, gcc obeys it,
/// and `classify_into` checks it on the way down.
///
/// THIS COMMENT USED TO SAY THE CHECK WAS NOT IMPLEMENTED AND COULD NOT
/// ARISE, "because there is no `__attribute__((packed))` and `layout` always
/// aligns a field naturally - and the day there is one, this is where the
/// check belongs". Both halves stopped being true the day `packed` was
/// implemented for libuv's epoll structures, and the sentence stayed: a
/// five-byte packed struct with an `int` at offset 1 was classified into a
/// general register while gcc passed the same object on the stack, so a call
/// across that boundary read the wrong bytes and nothing downstream could
/// notice. A precondition is only as good as the day it was written, which is
/// why this one is now a test - `a_packed_struct_with_an_unaligned_field_is_memory_class`
/// - and not a paragraph.
///
/// `layout` does still align every field of an UNPACKED record naturally: a
/// plain member goes at `align_to(offset, align_of(ty))` and a bit-field's
/// storage unit at `align_to(offset, falign)`. That matters, because MEMORY
/// is the safe direction only INSIDE this compiler. Classifying an object
/// MEMORY that gcc passes in registers is the same ABI break the other way
/// round, so the check has to fire for the packed records and for nothing
/// else.
fn classify(types: &Types, ty: TypeId) -> Option<Vec<Eb>> {
    let size = types.size_of(ty);
    if size == 0 {
        // An empty struct: GNU C allows one, and it occupies no register and no
        // stack slot. Not the same thing as MEMORY, which would pass zero bytes
        // of stack and still consume a slot.
        return Some(Vec::new());
    }
    if size > 16 {
        return None;
    }
    let n = ((size + 7) / 8) as usize;
    let mut cls: Vec<Option<Eb>> = vec![None; n];
    if !classify_into(types, ty, 0, &mut cls, 0) {
        return None;
    }
    // An eightbyte of nothing but padding has no class of its own. INTEGER is
    // the answer gcc gives, and a general register can carry padding bytes that
    // an SSE one would be the wrong file for.
    Some(cls.into_iter().map(|c| c.unwrap_or(Eb::Int)).collect())
}

/// The walk down to the scalar leaves. `false` means MEMORY.
fn classify_into(
    types: &Types,
    ty: TypeId,
    at: u64,
    cls: &mut [Option<Eb>],
    depth: usize,
) -> bool {
    if depth > 8 {
        return false;
    }
    match types.kind(ty) {
        TyKind::Record(r) => {
            for fld in &types.records[*r].fields {
                // STEP ONE OF THE CLASSIFICATION, and the one that was
                // missing. The offset is the absolute one inside the object
                // being classified, not the one inside this record: a
                // naturally-laid-out struct nested at an odd offset has
                // unaligned fields too, and gcc classifies it by where the
                // bytes actually are.
                //
                // Against the TYPE's alignment. A member-level `aligned(n)`
                // raises where `layout` put the field and cannot make it
                // unaligned for its type; a member-level `packed` lowers it
                // to 1 and can, which is exactly the case this catches.
                let need = types.align_of(fld.ty).max(1);
                if (at + fld.offset) % need != 0 {
                    return false;
                }
                if !classify_into(types, fld.ty, at + fld.offset, cls, depth + 1) {
                    return false;
                }
            }
            true
        }
        TyKind::Array(elem, Some(k)) => {
            let elem = *elem;
            let esz = types.size_of(elem);
            if esz == 0 {
                return true;
            }
            for i in 0..*k {
                if !classify_into(types, elem, at + i * esz, cls, depth + 1) {
                    return false;
                }
            }
            true
        }
        // An incomplete array is a flexible member, which cannot be passed by
        // value at all. MEMORY rather than a guess.
        TyKind::Array(_, None) => false,
        TyKind::Func(_) => false,
        TyKind::Void => true,
        TyKind::Float(_) => merge_class(cls, at, types.size_of(ty), Eb::Sse),
        // An integer, a pointer, an enum - and a bit-field, whose `offset` is
        // its storage unit's and whose type is the unit's, which is the right
        // thing to merge.
        _ => merge_class(cls, at, types.size_of(ty), Eb::Int),
    }
}

fn merge_class(cls: &mut [Option<Eb>], at: u64, size: u64, c: Eb) -> bool {
    if size == 0 {
        return true;
    }
    let first = (at / 8) as usize;
    let last = ((at + size - 1) / 8) as usize;
    if last >= cls.len() {
        // A leaf reaching past the record's own size. Nothing should produce
        // one; MEMORY rather than writing outside the vector or ignoring it.
        return false;
    }
    for i in first..=last {
        cls[i] = Some(match cls[i] {
            None => c,
            Some(Eb::Int) => Eb::Int,
            Some(Eb::Sse) => {
                if c == Eb::Int {
                    Eb::Int
                } else {
                    Eb::Sse
                }
            }
        });
    }
    true
}

/// How many bytes of the object the `i`th eightbyte actually holds. The last
/// one of a 12-byte struct holds four, and reading eight would read four bytes
/// that are not part of the object.
fn eb_bytes(size: u64, i: usize) -> u64 {
    size.saturating_sub(8 * i as u64).min(8)
}

/// Where ONE argument goes.
#[derive(Clone, Debug)]
enum Slot {
    Int(usize),
    Flt(usize),
    /// A struct in registers: one entry per eightbyte, in order.
    Parts(Vec<Part>),
    /// On the stack: the index of its first eightbyte slot in the argument
    /// block, and how many slots it takes. A scalar takes one; a MEMORY-class
    /// struct takes one per eightbyte.
    Stack(usize, usize),
}

#[derive(Clone, Copy, Debug)]
enum Part {
    Int(usize),
    Flt(usize),
}

/// THE ARGUMENT PLAN, computed once and read by both sides of the call.
///
/// `sret` says the function returns a MEMORY-class struct, which spends `%rdi`
/// on the hidden pointer before any argument is placed.
///
/// A STRUCT THAT WOULD NOT FIT GOES WHOLLY ON THE STACK. There is no splitting
/// one half into a register and the other into the argument block - the ABI is
/// explicit about it - and getting that wrong would be invisible on every call
/// where the registers happened to be free.
///
/// Returns the slots, how many vector registers were used (which `%al` has to
/// carry to a variadic callee), and how many eightbytes of stack the argument
/// block needs.
fn plan_args(types: &Types, tys: &[TypeId], sret: bool) -> (Vec<Slot>, usize, usize) {
    let mut ni = usize::from(sret);
    let mut nf = 0usize;
    let mut ns = 0usize;
    let mut out: Vec<Slot> = Vec::with_capacity(tys.len());
    for &ty in tys {
        if matches!(types.kind(ty), TyKind::Record(_)) {
            let size = types.size_of(ty);
            let slots = ((size + 7) / 8) as usize;
            match classify(types, ty) {
                None => {
                    out.push(Slot::Stack(ns, slots));
                    ns += slots;
                }
                Some(ebs) if ebs.is_empty() => out.push(Slot::Parts(Vec::new())),
                Some(ebs) => {
                    let want_i = ebs.iter().filter(|c| **c == Eb::Int).count();
                    let want_f = ebs.len() - want_i;
                    if ni + want_i <= 6 && nf + want_f <= 8 {
                        let mut parts = Vec::with_capacity(ebs.len());
                        for c in &ebs {
                            match c {
                                Eb::Int => {
                                    parts.push(Part::Int(ni));
                                    ni += 1;
                                }
                                Eb::Sse => {
                                    parts.push(Part::Flt(nf));
                                    nf += 1;
                                }
                            }
                        }
                        out.push(Slot::Parts(parts));
                    } else {
                        out.push(Slot::Stack(ns, slots));
                        ns += slots;
                    }
                }
            }
            continue;
        }
        if types.is_float(ty) {
            if nf >= 8 {
                out.push(Slot::Stack(ns, 1));
                ns += 1;
            } else {
                out.push(Slot::Flt(nf));
                nf += 1;
            }
        } else if ni >= 6 {
            out.push(Slot::Stack(ns, 1));
            ns += 1;
        } else {
            out.push(Slot::Int(ni));
            ni += 1;
        }
    }
    (out, nf, ns)
}

/// The function being generated: its locals and their frame offsets.
struct Fn<'a> {
    locals: &'a [Local],
    offsets: &'a [i64],
    name: &'a str,
    /// What the function returns, which `return` needs in order to know how.
    ret: TypeId,
    /// Frame offset of the hidden pointer a MEMORY-class return value is
    /// written through, or 0 when the return value is not one.
    sret: i64,
    /// Frame offset of the register save area, or 0 if this function is not
    /// variadic.
    va_base: i64,
    /// How many named parameters of each kind the function has, which is where
    /// `va_start` sets its two offsets to.
    named_gp: usize,
    named_fp: usize,
    /// Frame offset of the first word remembering where the stack pointer was,
    /// and how many there are. Both zero in a function that declares no
    /// variable-length array inside a loop.
    mark_base: i64,
    marks: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cc::ast::{Field, Types};

    /// SYSTEM V: AN AGGREGATE WITH AN UNALIGNED FIELD IS MEMORY CLASS.
    ///
    /// `classify`'s own doc used to say that check was not implemented and
    /// that it could not arise "because there is no
    /// `__attribute__((packed))`". That precondition was false: `parse::attributes` sets `Attrs::packed` and
    /// `parse::layout` gives every member an alignment of 1 - which is the fix
    /// that got libuv's epoll events right. So a packed struct really can put
    /// an `int` at offset 1, the ABI calls such an object MEMORY, and this
    /// classifies it into a register.
    ///
    /// Nothing in the tree notices, because both halves of every call in
    /// `src/cc/check.sh` come from this one plan: the ten packed cases there
    /// assert `sizeof` and member offsets only, and not one of the twenty
    /// `cross` cases - the only kind that can catch a wrong ABI - passes a
    /// packed struct by value.
    fn packed_char_then_int(t: &mut Types) -> TypeId {
        let ch = t.char_t();
        let i = t.int_t();
        let r = t.new_record(Some("packed_ci".into()), false);
        {
            let rec = &mut t.records[r];
            rec.fields = vec![
                Field { name: "c".into(), ty: ch, offset: 0, bit_width: None, bit_offset: 0, align: Some(1) },
                // At ONE, which is what `packed` does and what `int`'s own
                // alignment forbids.
                Field { name: "i".into(), ty: i, offset: 1, bit_width: None, bit_offset: 0, align: Some(1) },
            ];
            rec.size = 5;
            rec.align = 1;
            rec.complete = true;
        }
        t.add(TyKind::Record(r))
    }

    #[test]
    fn a_packed_struct_with_an_unaligned_field_is_memory_class() {
        let mut t = Types::new();
        let id = packed_char_then_int(&mut t);
        assert_eq!(
            classify(&t, id),
            None,
            "System V: an object with a field at an offset its own alignment \
does not permit is MEMORY class. This one is five bytes with an `int` at \
offset 1 and was classified into a register, so a gcc caller passes it on the \
stack while this callee reads it out of %rdi"
        );
    }

    #[test]
    fn a_packed_struct_is_passed_and_returned_in_memory() {
        // The two places the classification is acted on, so the finding is
        // about how the struct TRAVELS and not only about one helper.
        let mut t = Types::new();
        let id = packed_char_then_int(&mut t);
        let (plan, _, stack) = plan_args(&t, &[id], false);
        assert!(
            matches!(plan[0], Slot::Stack(..)),
            "a packed struct must be passed on the stack, and the plan says {:?}",
            plan[0]
        );
        assert_eq!(stack, 1, "it takes one eightbyte of the argument block");
        // And the same struct as a RETURN value is written through the hidden
        // pointer, which is what `classify(..).is_none()` decides in
        // `function` and in `assign_call`.
        assert!(
            classify(&t, id).is_none(),
            "a packed struct returned by value needs the hidden pointer"
        );
    }

    /// The other direction, so the fix cannot be "call everything MEMORY".
    #[test]
    fn an_ordinary_two_int_struct_still_travels_in_a_register() {
        let mut t = Types::new();
        let i = t.int_t();
        let r = t.new_record(Some("pair".into()), false);
        {
            let rec = &mut t.records[r];
            rec.fields = vec![
                Field { name: "x".into(), ty: i, offset: 0, bit_width: None, bit_offset: 0, align: None },
                Field { name: "y".into(), ty: i, offset: 4, bit_width: None, bit_offset: 0, align: None },
            ];
            rec.size = 8;
            rec.align = 4;
            rec.complete = true;
        }
        let id = t.add(TyKind::Record(r));
        assert_eq!(classify(&t, id), Some(vec![Eb::Int]));
    }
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
