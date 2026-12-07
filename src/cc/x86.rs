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

/// WHICH HARDENING THE COMMAND LINE ASKED FOR - G-38.
///
/// Two flags and not one bool, because they are two different mechanisms
/// that happen to be spelled near each other. `-fstack-protector*` puts ONE
/// word at the top of the frame and reads it from `%fs:40`, which is where
/// glibc keeps the per-thread guard, and a mismatch calls
/// `__stack_chk_fail`: it catches an overflow that reaches the saved
/// registers and nothing nearer. `-fsanitize=address` puts a RED ZONE above
/// every array in the frame and checks it on the way out, which catches an
/// overflow of that array whether or not anything else is above it.
///
/// WHAT NEITHER OF THEM IS. This is not AddressSanitizer: there is no shadow
/// memory, no instrumented allocator, no poisoning of freed storage and no
/// check at the point of the store, so a heap overflow, a use-after-free, an
/// overflow of a global and a read past an array are all invisible here, and
/// the report comes when the function RETURNS rather than when the write
/// happens. It is the stack half of what the flag names, honestly reported
/// as such by the message it prints, and `docs/GAPS.md` says so under G-38.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Harden {
    /// `-fstack-protector`, `-fstack-protector-all` or `-strong`: one guard
    /// word, read from `%fs:40` and checked before the epilogue.
    pub guard: bool,
    /// `-fsanitize=address`: sixteen bytes of magic above every array.
    pub redzones: bool,
}

/// The byte a red zone is filled with, repeated. AddressSanitizer writes
/// 0xf1 into the red zone before a stack frame, and the same byte is used
/// here so that anyone reading a core dump of a program this compiler built
/// finds the pattern they already know.
const REDZONE_BYTE: u8 = 0xf1;

/// How many bytes of red zone go above each array. Sixteen keeps the frame's
/// 16-byte alignment intact, so no local below it moves to a worse offset
/// than it would have had, and it is wide enough that a write of a long or a
/// double just past the end lands inside rather than over.
const REDZONE: i64 = 16;

/// What a red zone failure says. ONE LINE AND NO ADDRESSES, because the
/// check is at the end of the function and the address of the write is gone
/// by then: printing one would be printing the red zone's own address as
/// though it were the program's mistake. The second half of the line says
/// which mechanism found it, so nobody reads the first half as a shadow-
/// memory sanitizer catching the store.
const HARDMSG: &str =
    "ERROR: AddressSanitizer: stack-buffer-overflow (librarian red zone, checked on return)
";

/// The red zone pattern as a four-byte immediate, signed, because that is
/// what `movl $imm, mem` takes and 0xf1f1f1f1 does not fit in a positive
/// one. The same bytes either way.
fn redzone_word() -> i32 {
    i32::from_le_bytes([REDZONE_BYTE; 4])
}

pub struct Gen<'a> {
    out: String,
    types: &'a Types,
    src: &'a Sources,
    label: usize,
    /// WHETHER `-g` WAS GIVEN, which is the one flag in this compiler that
    /// changes the output and is therefore declared rather than inferred. See
    /// `crate::cc::driver::Options::debug`.
    dbg: bool,
    /// Which hardening was asked for. See [`Harden`].
    harden: Harden,
    /// WHAT `-O` ASKED FOR, as a level and not a bag of switches.
    ///
    /// Two things in this compiler read it and they read it at different
    /// times: `cc::peephole` runs over the finished text when the level is
    /// above zero, and `cc::vector` - G-29 - decides inside this generator
    /// whether a loop may be vectorised. The second one cannot be a pass over
    /// the text, because a vector loop is new control flow and a peephole over
    /// assembly has no way to prove the aliasing question it rests on.
    opt: u8,

    /// Whether any function emitted a red zone report, so the message it
    /// names is written into `.rodata` once and only when something refers
    /// to it.
    hardmsg: bool,
    /// The debug information for this unit, built as the functions are
    /// emitted and rendered after them. Empty and unrendered when `dbg` is
    /// false, which costs one unused allocation and keeps every `if` in this
    /// file to one place.
    dw: super::dwarf::Unit,
    /// The files named in `.file` directives, in the order they were named.
    /// The index plus one is the number a `.loc` uses, because DWARF 4's file
    /// table counts from one.
    files: Vec<u32>,
    /// How many functions have been emitted, which is where `.LFB` and `.LFE`
    /// get their numbers.
    funcs: usize,
    /// WHETHER ANY FUNCTION WENT INTO A SECTION OF ITS OWN.
    ///
    /// A `comdat` function is not in `.text`, so the unit's code is not one
    /// range and `DW_AT_low_pc`/`DW_AT_high_pc` on the unit would be a claim
    /// about where the rest of it lives. See `dwarf::Unit::span`.
    scattered: bool,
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
        Stmt::Goto(..) | Stmt::Switch(..) | Stmt::Case(..) | Stmt::Default(..) => true,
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
/// THE FIVE CALLEE-SAVED REGISTERS A LOCAL CAN LIVE IN, and the names of each
/// width.
///
/// CALLEE-SAVED IS THE WHOLE DESIGN, not a detail. A local given a
/// caller-saved register would have to be spilled round every call in the
/// function, which needs liveness information this compiler does not compute;
/// a local given a callee-saved one survives every call by the ABI's own
/// promise, so one register for the whole function is correct with no analysis
/// at all. The price is a push and a pop per register used and that it runs
/// out after five - honest costs rather than wrong code.
///
/// NOTHING ELSE IN THIS FILE TOUCHES THEM. `asm` refuses the `b` constraint by
/// name because %rbx is callee-saved, it allocates `r` operands from a pool of
/// caller-saved registers, and `promote` refuses a function containing inline
/// assembly outright - so nothing else can be holding one of these.
const SAVED64: [&str; 5] = ["%rbx", "%r12", "%r13", "%r14", "%r15"];
const SAVED32: [&str; 5] = ["%ebx", "%r12d", "%r13d", "%r14d", "%r15d"];
const SAVED16: [&str; 5] = ["%bx", "%r12w", "%r13w", "%r14w", "%r15w"];
const SAVED8: [&str; 5] = ["%bl", "%r12b", "%r13b", "%r14b", "%r15b"];

/// Their DWARF numbers, for `-g`: rbx is 3 and r12 through r15 are 12 through
/// 15. See `dwarf::OP_REG0`, which says why this is not the encoding order.
const SAVED_DW: [u8; 5] = [3, 12, 13, 14, 15];

/// One of the five at the width a type needs.
fn saved_at(r: usize, size: u64) -> &'static str {
    match size {
        1 => SAVED8[r],
        2 => SAVED16[r],
        4 => SAVED32[r],
        _ => SAVED64[r],
    }
}

/// WHICH LOCALS GET A REGISTER INSTEAD OF A FRAME SLOT - G-17.
///
/// The row this closes read "no register allocator: every virtual register
/// gets eight bytes in the frame and the machine registers are scratch - five
/// frame references for a two-argument function". This is the allocator. It
/// promotes rather than colours: no interference graph and no liveness,
/// because a callee-saved register held for a whole function needs neither.
///
/// WHAT MAKES IT SOUND IS ONE LOCAL RULE. Every access to a local in this
/// compiler goes through `addr`, which produces the local's ADDRESS, and a
/// local in a register has no address. There are exactly three places where a
/// `Local` node's parent consumes it WITHOUT needing that address, because
/// `expr` has a register path for each: `Load(Local)`, the left side of
/// `Assign(Local, _)`, and the place of `PostIncDec(Local, _)`. A `Local` in
/// any other position - under `&`, as the base of a member access, bare as an
/// array's value, as an `asm` operand, inside a `va_list` - reaches `addr`.
/// So the rule is: A LOCAL IS PROMOTABLE WHEN EVERY ONE OF ITS NODES HAS ONE
/// OF THOSE THREE PARENTS, and this walk marks every local that has a node
/// anywhere else.
///
/// `addr` RETURNS AN ERROR if it is ever handed a promoted local, so the two
/// halves cannot drift apart in silence: a shape this walk thinks safe and
/// `expr` does not would refuse the program rather than miscompile it. That
/// backstop is why the matches below are exhaustive with no wildcard: a new
/// `ExprKind` breaks the build here instead of quietly becoming a position
/// this walk has never heard of.
///
/// WHAT IS REFUSED FOR THE WHOLE FUNCTION, and why it is not per-local:
///
/// * INLINE ASSEMBLY anywhere in it. A clobber list can name `r12`, and a
///   local held there would be destroyed by a statement that said so.
/// * A `try` OR A `throw` anywhere in it. A landing pad is entered from the
///   unwinder, which restores callee-saved registers by reading this frame's
///   CFI - and the extra pushes would have to be described there first.
///
/// Neither hazard is tied to a particular name, so neither can be answered by
/// marking one.
fn promote(types: &Types, f: &Function, plan: &[Slot]) -> Vec<Option<usize>> {
    let none = vec![None; f.locals.len()];
    let (has_try, has_throw) = eh_in(&f.body);
    if has_try || has_throw || f.body.iter().any(asm_in) {
        return none;
    }
    // THE TYPE AND THE STORAGE FIRST. A register holds one scalar of one, two,
    // four or eight bytes; a struct, an array, a float and a variable-length
    // array each need memory for reasons of their own, and `_Alignas` past
    // eight is a request about an address.
    let mut ok: Vec<bool> = f
        .locals
        .iter()
        .map(|l| {
            l.vla_size.is_none()
                && matches!(
                    types.kind(l.ty),
                    TyKind::Int(..) | TyKind::Ptr(_) | TyKind::Enum(_)
                )
                && matches!(types.size_of(l.ty), 1 | 2 | 4 | 8)
                && l.align.unwrap_or(1) <= 8
        })
        .collect();
    // A PARAMETER THAT ARRIVED ON THE STACK IS ALREADY WHERE IT IS. Its slot
    // is the caller's, at a POSITIVE offset from %rbp, so promoting it would
    // buy a load in the prologue and save nothing: the frame traffic this row
    // is about is this compiler's own slots below %rbp.
    for (i, s) in plan.iter().enumerate().take(f.params.min(plan.len())) {
        if matches!(s, Slot::Stack(..)) {
            ok[i] = false;
        }
    }
    let mut m = Marks { ok, uses: vec![0; f.locals.len()] };
    for s in &f.body {
        mark_stmt(s, f, &mut m);
    }
    // THE MOST-USED FIRST, AND ONLY THE ONES THAT PAY - G-34. See
    // [`USES_MIN`] for what a register costs and what it buys. Ties go to the
    // lower index so that the choice is a function of the program and not of
    // a sort's internals - two builds of one source have to agree.
    let mut order: Vec<usize> =
        (0..f.locals.len()).filter(|i| m.ok[*i] && m.uses[*i] >= USES_MIN).collect();
    order.sort_by_key(|i| (std::cmp::Reverse(m.uses[*i]), *i));
    let mut regs = none;
    for (n, i) in order.into_iter().take(SAVED64.len()).enumerate() {
        regs[i] = Some(n);
    }
    regs
}

/// Whether this statement, or anything inside it at any depth, is inline
/// assembly - including an `asm` inside a statement expression inside an
/// ordinary expression, which is how glibc's macros arrive.
fn asm_in(s: &Stmt) -> bool {
    let mut found = false;
    walk_stmt(s, &mut |x| {
        if matches!(x, Stmt::Asm(_)) {
            found = true;
        }
    });
    found
}

/// Every statement in the tree rooted at `s`, `s` included, statement
/// expressions inside expressions included.
fn walk_stmt(s: &Stmt, visit: &mut impl FnMut(&Stmt)) {
    visit(s);
    match s {
        Stmt::Expr(e) => walk_expr_stmts(e, visit),
        Stmt::Return(e) => {
            if let Some(e) = e {
                walk_expr_stmts(e, visit);
            }
        }
        Stmt::Block(b) => {
            for s in b {
                walk_stmt(s, visit);
            }
        }
        Stmt::If(c, a, b) => {
            walk_expr_stmts(c, visit);
            walk_stmt(a, visit);
            if let Some(b) = b {
                walk_stmt(b, visit);
            }
        }
        Stmt::While(c, b) => {
            walk_expr_stmts(c, visit);
            walk_stmt(b, visit);
        }
        Stmt::DoWhile(b, c) => {
            walk_stmt(b, visit);
            walk_expr_stmts(c, visit);
        }
        Stmt::For(i, c, p, b) => {
            if let Some(c) = c {
                walk_expr_stmts(c, visit);
            }
            if let Some(p) = p {
                walk_expr_stmts(p, visit);
            }
            if let Some(i) = i {
                walk_stmt(i, visit);
            }
            walk_stmt(b, visit);
        }
        Stmt::Switch(c, b, _, _) => {
            walk_expr_stmts(c, visit);
            walk_stmt(b, visit);
        }
        Stmt::Case(_, b) | Stmt::Default(_, b) | Stmt::Label(_, b) => walk_stmt(b, visit),
        Stmt::Asm(a) => {
            for o in a.outputs.iter().chain(a.inputs.iter()) {
                walk_expr_stmts(&o.expr, visit);
            }
        }
        Stmt::Try(t) => {
            for s in &t.body {
                walk_stmt(s, visit);
            }
            for c in &t.catches {
                for s in &c.body {
                    walk_stmt(s, visit);
                }
            }
        }
        Stmt::Throw(t) => {
            if let Some(e) = &t.value {
                walk_expr_stmts(e, visit);
            }
        }
        Stmt::Break(_) | Stmt::Continue(_) | Stmt::Goto(..) => {}
        Stmt::Zero(_) | Stmt::Alloca(_) | Stmt::Nothing => {}
    }
}

/// The statements inside an expression, which is statement expressions and
/// nothing else.
fn walk_expr_stmts(e: &Expr, visit: &mut impl FnMut(&Stmt)) {
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) => {}
        ExprKind::Local(_) | ExprKind::Global(_) => {}
        ExprKind::Unary(_, a)
        | ExprKind::Deref(a)
        | ExprKind::Addr(a)
        | ExprKind::Member(a, _)
        | ExprKind::Cast(a)
        | ExprKind::PostIncDec(a, _)
        | ExprKind::Load(a)
        | ExprKind::VaStart(a)
        | ExprKind::VaArg(a) => walk_expr_stmts(a, visit),
        ExprKind::Bin(_, a, b) | ExprKind::Assign(a, b) | ExprKind::Comma(a, b) => {
            walk_expr_stmts(a, visit);
            walk_expr_stmts(b, visit);
        }
        ExprKind::Cond(a, b, c) => {
            walk_expr_stmts(a, visit);
            walk_expr_stmts(b, visit);
            walk_expr_stmts(c, visit);
        }
        ExprKind::Call(c, args) => {
            walk_expr_stmts(c, visit);
            for a in args {
                walk_expr_stmts(a, visit);
            }
        }
        ExprKind::StmtExpr(body, v) => {
            for s in body {
                walk_stmt(s, visit);
            }
            walk_expr_stmts(v, visit);
        }
        ExprKind::Atomic(_, a, b, c) => {
            walk_expr_stmts(a, visit);
            walk_expr_stmts(b, visit);
            if let Some(c) = c {
                walk_expr_stmts(c, visit);
            }
        }
    }
}

/// Mark every local this statement needs the ADDRESS of.
/// WHAT THE PROMOTION WALK COLLECTS: which locals may live in a register, and
/// HOW OFTEN each one is touched - G-34.
///
/// The count is the second half of the question and it used to be missing.
/// `promote` took the first five eligible locals IN DECLARATION ORDER, so a
/// counter used once took a register that the index used fifty times, two
/// declarations later, then did without. Measured on libuv's `fs.c`: 301
/// registers handed out saved 336 `mov` against the control - 1.1 each,
/// against a cost of a `push`, a `pop` and a `.cfi_offset` apiece.
struct Marks {
    /// False once a local has been seen anywhere that needs its address.
    ok: Vec<bool>,
    /// Every `Local` node, counted. For a local that is still promotable
    /// after the walk, every one of those nodes is an ACCESS - because the
    /// only positions that leave it promotable are the three `expr` has a
    /// register path for.
    uses: Vec<usize>,
}

/// HOW MANY ACCESSES PAY FOR A REGISTER - G-34.
///
/// A promoted local costs three lines that a frame slot does not: the
/// `push` in the prologue, the `pop` in the epilogue, and the `.cfi_offset`
/// that describes the save. What it buys is not the access itself - reading
/// `%r12d` and reading `-8(%rbp)` are one `mov` each - but the FOLDS that a
/// register makes possible and a slot does not: a register can be an operand
/// (`add %r12d, %eax`), a frame slot deliberately cannot (see
/// `direct_operand`), and `p->field` collapses to `104(%r12)` only when `p`
/// is in one.
///
/// The threshold was then MEASURED rather than reasoned about, by emitting
/// libuv's `src/unix/fs.c` at six values (the control emits 7,894 lines):
///
/// | USES_MIN | lines | instructions |
/// |---|---|---|
/// | 2 | 9,745 | 7,459 |
/// | 4 | 9,463 | 7,400 |
/// | 6 | 9,360 | 7,386 |
/// | 8 | **9,309** | 7,394 |
/// | 12 | 9,352 | 7,461 |
/// | 20 | 10,665 | 8,875 |
///
/// Eight is the floor for lines, which is what the row asks about; six is the
/// floor for instructions, by eight of them. The curve is shallow between
/// four and twelve and then CLIMBS HARD at twenty, where almost nothing is
/// promoted and every access becomes its own `mov` - which is the measurement
/// that says promotion pays for itself and the question is only how often.
const USES_MIN: usize = 8;

fn mark_stmt(s: &Stmt, f: &Function, m: &mut Marks) {
    match s {
        // A BLOCK FILL AND A VARIABLE-LENGTH ALLOCATION name a local by index
        // and emit a frame reference for it directly, outside any expression
        // tree. `Alloca` also reads the local holding the byte count from its
        // own slot.
        Stmt::Zero(i) => m.ok[*i] = false,
        Stmt::Alloca(i) => {
            m.ok[*i] = false;
            if let Some(n) = f.locals[*i].vla_size {
                m.ok[n] = false;
            }
        }
        Stmt::Expr(e) => mark(e, f, m),
        Stmt::Return(e) => {
            if let Some(e) = e {
                mark(e, f, m);
            }
        }
        Stmt::Block(b) => {
            for s in b {
                mark_stmt(s, f, m);
            }
        }
        Stmt::If(c, a, b) => {
            mark(c, f, m);
            mark_stmt(a, f, m);
            if let Some(b) = b {
                mark_stmt(b, f, m);
            }
        }
        Stmt::While(c, b) => {
            mark(c, f, m);
            mark_stmt(b, f, m);
        }
        Stmt::DoWhile(b, c) => {
            mark_stmt(b, f, m);
            mark(c, f, m);
        }
        Stmt::For(i, c, p, b) => {
            if let Some(i) = i {
                mark_stmt(i, f, m);
            }
            if let Some(c) = c {
                mark(c, f, m);
            }
            if let Some(p) = p {
                mark(p, f, m);
            }
            mark_stmt(b, f, m);
        }
        Stmt::Switch(c, b, _, _) => {
            mark(c, f, m);
            mark_stmt(b, f, m);
        }
        Stmt::Case(_, b) | Stmt::Default(_, b) | Stmt::Label(_, b) => mark_stmt(b, f, m),
        // NOT REACHED: `promote` returns before the walk when the function
        // holds inline assembly, a `try` or a `throw`. Written out rather
        // than wildcarded, so that lifting one of those refusals cannot leave
        // this walk silently not looking inside them.
        Stmt::Asm(a) => {
            for o in a.outputs.iter().chain(a.inputs.iter()) {
                mark(&o.expr, f, m);
            }
        }
        Stmt::Try(t) => {
            for s in &t.body {
                mark_stmt(s, f, m);
            }
            for c in &t.catches {
                if let Some(i) = c.slot {
                    m.ok[i] = false;
                }
                for s in &c.body {
                    mark_stmt(s, f, m);
                }
            }
        }
        Stmt::Throw(t) => {
            if let Some(e) = &t.value {
                mark(e, f, m);
            }
        }
        Stmt::Break(_) | Stmt::Continue(_) | Stmt::Goto(..) | Stmt::Nothing => {}
    }
}

/// Mark every local that needs an address in the tree rooted at `e`, where `e`
/// ITSELF is in a position that would need one.
fn mark(e: &Expr, f: &Function, m: &mut Marks) {
    if let ExprKind::Local(i) = e.kind {
        m.ok[i] = false;
        m.uses[i] += 1;
    }
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) => {}
        ExprKind::Local(_) | ExprKind::Global(_) => {}
        // THE THREE SAFE PARENTS. A bare `Local` directly under one of them
        // is read from or written to its register and never addressed, which
        // is the whole of what makes promotion correct; anything else there
        // is a place that has to be computed.
        ExprKind::Load(a) | ExprKind::PostIncDec(a, _) => place(a, f, m),
        ExprKind::Assign(a, b) => {
            place(a, f, m);
            mark(b, f, m);
        }
        ExprKind::Unary(_, a)
        | ExprKind::Deref(a)
        | ExprKind::Addr(a)
        | ExprKind::Member(a, _)
        | ExprKind::Cast(a)
        | ExprKind::VaStart(a)
        | ExprKind::VaArg(a) => mark(a, f, m),
        ExprKind::Bin(_, a, b) | ExprKind::Comma(a, b) => {
            mark(a, f, m);
            mark(b, f, m);
        }
        ExprKind::Cond(a, b, c) => {
            mark(a, f, m);
            mark(b, f, m);
            mark(c, f, m);
        }
        ExprKind::Call(c, args) => {
            mark(c, f, m);
            for a in args {
                mark(a, f, m);
            }
        }
        ExprKind::StmtExpr(body, v) => {
            for s in body {
                mark_stmt(s, f, m);
            }
            mark(v, f, m);
        }
        ExprKind::Atomic(_, a, b, c) => {
            mark(a, f, m);
            mark(b, f, m);
            if let Some(c) = c {
                mark(c, f, m);
            }
        }
    }
}

/// The place under one of the three safe parents: a bare local is the shape
/// `expr` has a register path for, and everything else is an address again.
fn place(e: &Expr, f: &Function, m: &mut Marks) {
    if let ExprKind::Local(i) = e.kind {
        // A READ, A WRITE OR A `++` OF A PROMOTABLE LOCAL. Counted here and
        // not in `mark`, because `mark` is never reached for this shape - it
        // is the shape that keeps the local promotable.
        m.uses[i] += 1;
        return;
    }
    mark(e, f, m)
}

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

/// WHERE A STATEMENT WAS WRITTEN, for the `.loc` in front of its bytes.
///
/// A `Stmt` HAS NO LOCATION OF ITS OWN and almost always has an expression
/// that does, which is why this is a function here rather than a field there:
/// adding one to the node would be a field every arm of the parser has to
/// fill and every other reader of the AST has to ignore. The three that have
/// no expression - `break`, `continue` and `goto` - carry a `Loc`, which is
/// what `ast::Stmt::Break`'s own note is about.
///
/// `None` is for the statements that are STRUCTURE rather than source: a
/// block, which is its contents; `Nothing`, which a declaration with an
/// initialiser leaves behind; and `Zero` and `Alloca`, which the compiler
/// writes for itself and which a programmer never typed. Each of those is
/// covered by the line of whatever surrounds it, and that is correct rather
/// than approximate - there is no line of the program to put there.
fn stmt_loc(s: &Stmt) -> Option<super::lex::Loc> {
    match s {
        Stmt::Expr(e) => Some(e.loc),
        Stmt::Return(Some(e)) => Some(e.loc),
        // A BARE `return;` HAS NO EXPRESSION AND SO NO LINE. The epilogue it
        // jumps to is covered by the line before it, which is the same
        // limitation as `break` had before `ast::Stmt::Break` carried a
        // `Loc`, and the same fix would be the same one field.
        Stmt::Return(None) => None,
        Stmt::If(c, ..) => Some(c.loc),
        Stmt::While(c, _) => Some(c.loc),
        Stmt::DoWhile(_, c) => Some(c.loc),
        // A `for`'s LINE IS ITS INITIALISER where it has one, and its
        // condition otherwise: all three clauses are written on the same line
        // in nearly every program, and the initialiser is the part that runs
        // first and the one a breakpoint on the `for` should stop at.
        Stmt::For(Some(init), cond, _, _) => {
            stmt_loc(init).or_else(|| cond.as_ref().map(|c| c.loc))
        }
        Stmt::For(None, cond, _, _) => cond.as_ref().map(|c| c.loc),
        Stmt::Switch(e, ..) => Some(e.loc),
        Stmt::Case(_, body) | Stmt::Default(_, body) | Stmt::Label(_, body) => stmt_loc(body),
        Stmt::Break(l) | Stmt::Continue(l) => Some(*l),
        Stmt::Goto(_, l) => Some(*l),
        Stmt::Asm(a) => Some(a.loc),
        Stmt::Try(t) => Some(t.loc),
        Stmt::Throw(t) => Some(t.loc),
        Stmt::Block(_) | Stmt::Zero(_) | Stmt::Alloca(_) | Stmt::Nothing => None,
    }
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
    generate_with(unit, types, src, false)
}

/// The same, told whether `-g` was given.
///
/// A SECOND ENTRY POINT RATHER THAN A CHANGED SIGNATURE, because the three
/// callers of `generate` are the C++ driver, the emitter table and this
/// compiler's own driver, and only the last of them has a command line to
/// read the flag from. A fourth argument on the shared one would have made
/// the other two pass a constant they have no opinion about.
pub fn generate_with(
    unit: &Unit,
    types: &Types,
    src: &Sources,
    dbg: bool,
) -> Result<String, Error> {
    generate_hardened(unit, types, src, dbg, Harden::default())
}

/// The same again, told which hardening flags were given - G-38.
///
/// A THIRD ENTRY POINT FOR THE SAME REASON AS THE SECOND. `-g` got its own
/// because only the driver has a command line to read it from, and the
/// hardening flags are in exactly that position: the C++ driver and the
/// emitter table have no opinion about them and would be made to pass a
/// constant. The default is "no hardening", which is what every caller that
/// does not ask gets.
pub fn generate_hardened(
    unit: &Unit,
    types: &Types,
    src: &Sources,
    dbg: bool,
    harden: Harden,
) -> Result<String, Error> {
    generate_optimised(unit, types, src, dbg, harden, 0)
}

/// The same again, told what `-O` asked for - G-29.
///
/// A FOURTH ENTRY POINT FOR THE REASON THE SECOND AND THIRD EXIST, and the
/// level belongs here rather than only in the driver's peephole call because
/// VECTORISING IS NOT A PEEPHOLE. `cc::peephole` reads the finished assembly
/// and shortens instruction pairs; a vector loop is a new block with its own
/// branches and its own runtime test, and the aliasing question it turns on is
/// a question about the TREE - which pointer came from which local - that no
/// reader of the text can answer. So the decision is made here, while the
/// types are still in hand, and the level has to reach here to make it.
pub fn generate_optimised(
    unit: &Unit,
    types: &Types,
    src: &Sources,
    dbg: bool,
    harden: Harden,
    opt: u8,
) -> Result<String, Error> {
    let name = unit
        .functions
        .first()
        .map(|f| src.name(f.loc.file).to_string())
        .or_else(|| (!src.is_empty()).then(|| src.name(super::lex::FileId(0)).to_string()))
        .unwrap_or_else(|| "<unknown>".to_string());
    let dir = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| ".".to_string());
    let producer = format!("librarian {}", env!("CARGO_PKG_VERSION"));
    let mut g = Gen {
        out: String::with_capacity(64 * 1024),
        types,
        src,
        label: 0,
        dbg,
        harden,
        opt,
        hardmsg: false,
        dw: super::dwarf::Unit::new(&name, &dir, &producer),
        files: Vec::new(),
        funcs: 0,
        scattered: false,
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

    /// The number a `.loc` uses for this file, declaring it the first time.
    ///
    /// DECLARED WHERE IT IS FIRST USED rather than all at once up front,
    /// because `Sources` holds every file the PREPROCESSOR opened - dozens of
    /// headers for one `#include <stdio.h>` - and almost none of them
    /// contributes a line to this unit's code. A table of all of them is
    /// bytes in every object for names no `.loc` ever names.
    fn file_number(&mut self, f: super::lex::FileId) -> usize {
        if let Some(i) = self.files.iter().position(|x| *x == f.0) {
            return i + 1;
        }
        self.files.push(f.0);
        let n = self.files.len();
        let name = self.src.name(f).replace('\\', "/");
        let d = format!("  .file {n} \"{name}\"");
        self.raw(&d);
        n
    }

    /// `.loc`, which is how the ASSEMBLER is told what line these bytes came
    /// from. See `crate::cc::dwarf` for why the line table is its work and
    /// not ours.
    ///
    /// A LINE OF ZERO IS NO LINE AND IS SKIPPED. A `Loc` with line 0 is one
    /// nothing recorded - the C++ front end's `break` is the case - and
    /// `.loc N 0` is a legal directive meaning "no source line here", which
    /// tells a debugger to step over the instruction rather than to show the
    /// statement before it. Skipping leaves the previous line covering those
    /// bytes, which is a breakpoint one statement early rather than a
    /// statement a debugger refuses to stop in at all.
    fn loc(&mut self, l: super::lex::Loc) {
        if !self.dbg || l.line == 0 {
            return;
        }
        let n = self.file_number(l.file);
        let d = format!("  .loc {n} {} {}", l.line, l.col);
        self.raw(&d);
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
        if self.dbg {
            // THE START OF THIS UNIT'S CODE, for the unit DIE's
            // `DW_AT_low_pc`. See `dwarf::Unit::span` for when it is used and
            // when the pair is left out instead.
            self.raw(".Ltext0:");
        }

        for g in &unit.globals {
            if g.is_extern && matches!(g.init, Init::None) {
                continue;
            }
            self.global(g)?;
        }

        // THE STATIC INITIALISERS, as pointers the linker will gather.
        //
        // `.init_array` is a progbits section of function pointers.
        // `__init_array_start` and `__init_array_end` are the LINKER's
        // symbols, and the C runtime calls every entry between them before
        // `main` - so emitting the pointer is the whole of the compiler's
        // part. The section carries `@init_array` rather than `@progbits`
        // because the two are not interchangeable to a linker deciding what
        // to group: see `crate::elf`, which has been grouping these from
        // other people's objects all along.
        //
        // In the order written, which is the order the standard gives for
        // objects in one translation unit. Across units it is unspecified,
        // and this emits nothing that would pretend otherwise.
        if !unit.init_array.is_empty() {
            self.raw("  .section .init_array,\"aw\",@init_array");
            self.raw("  .align 8");
            for sym in &unit.init_array {
                let s = format!("  .quad {sym}");
                self.raw(&s);
            }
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

        // THE STRING POOL, after the code and in ONE SECTION - G-34.
        //
        // One `.section .rodata` for the lot rather than one per string. The
        // directive is a line in the file and a switch to the section it is
        // already in; libuv's `fs.c` had 157 of them where `cc -S` has ten in
        // the whole unit.
        //
        // AND ONLY THE STRINGS SOMETHING NAMES. The parser makes a `__func__`
        // for every function whether the body mentions it or not, so 89 of
        // that file's strings were a label, a section and a row of bytes that
        // nothing could reach - the object carried the name of every function
        // in it twice. What names a string is known only once every body is
        // generated, which is why this moved from the top of the unit to here.
        let used: Vec<&(String, Vec<u8>)> =
            unit.strings.iter().filter(|(label, _)| mentions(&self.out, label)).collect();
        if !used.is_empty() {
            self.raw("  .section .rodata");
            for (label, bytes) in used {
                let l = format!("{label}:");
                self.raw(&l);
                let d = format!(
                    "  .byte {}",
                    bytes.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(",")
                );
                self.raw(&d);
            }
            self.raw("  .text");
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
        // THE RED ZONE MESSAGE, once per unit and only if a function
        // referred to it - G-38.
        if self.hardmsg {
            self.raw("  .section .rodata");
            self.raw(".Lhardmsg:");
            let bytes = HARDMSG
                .as_bytes()
                .iter()
                .map(|b| b.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let m = format!("  .byte {bytes}");
            self.raw(&m);
            self.raw("  .text");
        }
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
        if self.dbg && !self.dw.is_empty() {
            // BACK TO `.text` FOR THE END LABEL, because the sections above
            // left the output somewhere else and a label takes the section it
            // is written in. `.Letext0` in `.rodata` would make the unit's
            // code range a distance between two different sections, which the
            // assembler reports rather than writes - and which would have
            // been a build failure for every program with a string in it.
            self.raw("  .text");
            self.raw(".Letext0:");
            if !self.scattered {
                self.dw.span(".Ltext0", ".Letext0");
            }
            let text = self.dw.render();
            self.out.push_str(&text);
        }
        self.raw("  .section .note.GNU-stack,\"\",@progbits");
        // AND TWO PASSES OVER WHAT WAS WRITTEN - G-34. Both answer a question
        // that cannot be answered while the code is being generated: whether
        // anything ended up jumping to a label, and whether a jump's target
        // ended up being the next thing anyway.
        self.prune_jumps();
        self.prune_labels();
        Ok(())
    }

    /// DROP A JUMP TO THE NEXT INSTRUCTION - G-34.
    ///
    /// `if (c) { ... }` with no `else` ends with a jump to the end of the
    /// statement, and the end of the statement is the next line. The
    /// generator cannot tell: it writes the jump before it knows what follows
    /// the body. libuv's `fs.c` had 260 of them - 260 instructions that
    /// branch to where the processor was going anyway.
    ///
    /// ONLY OVER LABELS AND BLANK LINES. A directive between the jump and the
    /// label is still allowed, because a directive is not code - but anything
    /// else means an instruction stands between the two and the jump carries
    /// the program past it.
    fn prune_jumps(&mut self) {
        let text = std::mem::take(&mut self.out);
        let lines: Vec<&str> = text.lines().collect();
        let mut keep = vec![true; lines.len()];
        for (i, l) in lines.iter().enumerate() {
            let Some(target) = l.trim().strip_prefix("jmp ") else { continue };
            let target = target.trim();
            if !target.starts_with(".L") {
                continue;
            }
            for next in &lines[i + 1..] {
                let t = next.trim();
                if let Some(name) = is_label_def(next) {
                    if name == target {
                        keep[i] = false;
                    }
                    // A FUNCTION'S OWN LABEL ENDS THE SEARCH. Scanning past
                    // it would leave this function, and a jump that lands in
                    // the next one is not a jump to the next instruction
                    // however the labels are numbered.
                    if !name.starts_with(".L") {
                        break;
                    }
                    if keep[i] {
                        continue;
                    }
                    break;
                }
                // Blank lines, and the two directives that describe code
                // rather than placing any: a `.cfi` or a `.loc` between the
                // jump and its target does not put an instruction there.
                // ANYTHING ELSE STOPS THE SEARCH - including `.size`,
                // `.type` and `.text`, which are where one function ends and
                // the next begins.
                if t.is_empty() || t.starts_with(".cfi") || t.starts_with(".loc") {
                    continue;
                }
                break;
            }
        }
        let mut out = String::with_capacity(text.len());
        for (i, l) in lines.iter().enumerate() {
            if keep[i] {
                out.push_str(l);
                out.push('\n');
            }
        }
        self.out = out;
    }

    /// DROP A LOCAL LABEL NOTHING NAMES - G-34.
    ///
    /// Every `if`, every loop and every `return` gets a label when it is
    /// generated, because whether anything will jump to it is not known until
    /// the statement is finished - and for most of them nothing does. libuv's
    /// `fs.c` carried 452 label definitions with no reference anywhere in the
    /// file: 182 `.Lcont`, 176 `.Lend`, 89 `__func__` strings and one `.Lret`
    /// for each function that falls off its own end.
    ///
    /// ONLY A LOCAL LABEL. A global symbol is the object's interface and
    /// another unit may name it, so `.L` is the condition and not a
    /// convenience - the assembler itself keeps `.L` names out of the symbol
    /// table for the same reason.
    ///
    /// AND ONLY ONE WITH NOTHING AFTER IT BUT CODE. A label in front of a
    /// data directive OWNS those bytes, and dropping it would leave them
    /// anonymous in the middle of a pool with the next label's bytes - so a
    /// label whose next line is data is kept whatever names it.
    fn prune_labels(&mut self) {
        let text = std::mem::take(&mut self.out);
        let lines: Vec<&str> = text.lines().collect();
        // THE REFERENCES ARE EVERY LINE THAT IS NOT ITSELF A DEFINITION, so a
        // label mentioned only by its own definition counts as unnamed.
        let mut body = String::with_capacity(text.len());
        for l in &lines {
            if is_label_def(l).is_none() {
                body.push_str(l);
                body.push('\n');
            }
        }
        let mut out = String::with_capacity(text.len());
        for (i, l) in lines.iter().enumerate() {
            if let Some(name) = is_label_def(l) {
                if name.starts_with(".L") && !mentions(&body, name) {
                    let next = lines[i + 1..].iter().find(|n| !n.trim().is_empty());
                    if !next.map(|n| is_data_directive(n)).unwrap_or(false) {
                        continue;
                    }
                }
            }
            out.push_str(l);
            out.push('\n');
        }
        self.out = out;
    }

    fn global(&mut self, g: &Global) -> Result<(), Error> {
        let size = self.types.size_of(g.ty).max(1);
        // `_Alignas` on an object with static storage, as a floor - see the
        // frame layout in `function` for why it is a floor. There is no
        // ceiling here: the assembler will align a `.data` object to any
        // power of two asked for, so a global has none of the frame's limit.
        let align = self
            .types
            .align_of(g.ty)
            .max(1)
            .max(g.align.unwrap_or(1));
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
        // WHAT THE SYMBOL IS AND HOW BIG IT IS, which gcc says of every
        // object it defines and this said of none.
        //
        // MEASURED AGAINST THE CONTROL over eight globals: gcc writes
        // `OBJECT` with the real size for all seven it defines, and we wrote
        // `NOTYPE size=0` for all seven. A symbol with no type and no size is
        // not a cosmetic difference - `nm -S`, a debugger asked what a
        // variable is, a linker folding identical constants and `readelf -s`
        // all read those two fields, and an object that leaves them blank is
        // telling every one of them nothing.
        let t = format!("  .type {}, @object", g.name);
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
        // THE GUARD WORD GOES FIRST, which means closest to %rbp - G-38.
        // Every other slot is laid out below it, so an overflow that walks
        // up out of any local in this frame reaches the guard before it
        // reaches the saved registers and the return address. That is the
        // whole of what `-fstack-protector` promises and it is where gcc
        // puts it too: -8(%rbp), read from %fs:40.
        let mut guard_slot: i64 = 0;
        if self.harden.guard {
            off += 8;
            guard_slot = -off;
        }
        // WHERE EVERY RED ZONE IS, for the prologue to fill and the epilogue
        // to check. One per array local, each sixteen bytes directly ABOVE
        // its array, because this frame grows downward and a write past the
        // end of an array goes UP.
        let mut zones: Vec<i64> = Vec::new();

        // AN ALIGNMENT THIS FRAME CANNOT GIVE IS REFUSED BY NAME.
        //
        // %rbp is 16-aligned and no more: the call pushed eight bytes onto a
        // 16-aligned stack and the prologue pushed eight more. So a slot at a
        // multiple of 16 from %rbp is 16-aligned, and a slot at a multiple of
        // 32 is 32-aligned only half the time - which is the worst kind of
        // wrong, since it works in testing and faults in the field.
        //
        // Giving it would mean realigning the frame: `and $-32, %rsp` after
        // the prologue, a second register to hold the old stack pointer, and
        // every parameter offset recomputed against it. That is real work and
        // it is not done, so the program is refused with the number it asked
        // for in the message.
        if let Some(l) = f.locals.iter().find(|l| l.align.unwrap_or(1) > 16) {
            return Err(err(
                f.loc,
                format!(
                    "`_Alignas({})` on the local `{}` is not implemented: this frame has \
16-byte alignment and giving more would mean realigning the stack pointer, so the \
alignment would be right only half the time",
                    l.align.unwrap_or(1),
                    l.name
                ),
            ));
        }
        // WHAT THIS FUNCTION'S TYPE SAYS, read before the frame is laid out
        // because the allocator below needs it: where each parameter arrives
        // decides which ones are worth promoting, and a parameter that came in
        // on the stack already has a place.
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
        let ptys: Vec<TypeId> = f.locals[..f.params].iter().map(|l| l.ty).collect();
        let (plan, _, _) = plan_args(self.types, &ptys, sret);
        // WHICH LOCALS LIVE IN A REGISTER - G-17. See `promote`.
        let regs = promote(self.types, f, &plan);
        // THE REGISTERS THIS FUNCTION ACTUALLY USES, in the order they are
        // handed out, which is the order they are pushed in.
        let used: Vec<usize> = {
            let mut v: Vec<usize> = regs.iter().flatten().copied().collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        for (i, l) in f.locals.iter().enumerate() {
            // A LOCAL IN A REGISTER GETS NO FRAME SLOT AT ALL. Giving it one
            // anyway would be eight bytes of frame nothing ever writes to,
            // and `addr` refuses to hand its address out, so there would be
            // no way to notice the waste.
            if regs[i].is_some() {
                continue;
            }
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
                    // `_Alignas` IS A FLOOR AND NOT A CEILING. The larger of
                    // what the program asked for and what the type requires,
                    // because `_Alignas(1) double d;` cannot make a double
                    // byte-aligned and C says so - 6.7.5p5, a weaker
                    // alignment than the type's is ill-formed. Taking the max
                    // honours the request where it is a request and ignores
                    // it where it would break the type.
                    //
                    // This works because %rbp is 16-aligned on entry: the
                    // call pushed eight bytes onto a 16-aligned stack and the
                    // prologue's `push %rbp` pushed eight more, so a slot at a
                    // multiple of 16 from %rbp really is 16-aligned. Past 16
                    // that stops being true and the frame would have to be
                    // realigned, which is why `function` refuses above it.
                    self.types
                        .align_of(l.ty)
                        .max(1)
                        .max(l.align.unwrap_or(1)) as i64,
                )
            };
            // SIXTEEN BYTES OF RED ZONE ABOVE AN ARRAY - G-38. Allocated
            // BEFORE the array, which puts it at a smaller offset from %rbp
            // and therefore at a HIGHER address: the direction an overflow
            // goes. Only an array gets one, because an overflow is a write
            // past a length and a scalar has none to pass; a struct is left
            // out on purpose, since writing past one of its members lands in
            // the next member and that is a question about the member rather
            // than about the frame.
            if self.harden.redzones && matches!(self.types.kind(l.ty), TyKind::Array(..)) {
                off = (off + 15) / 16 * 16;
                off += REDZONE;
                zones.push(-off);
            }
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
        // EIGHT BYTES OF PAD WHEN THE NUMBER OF SAVES IS ODD, AND BEFORE
        // THEM - so that %rbp itself stays 16-byte aligned.
        //
        // The stack pointer is eight past a multiple of sixteen when a
        // function is entered: the call pushed a return address onto an
        // aligned stack. `push %rbp` used to put that right on its own, and
        // every slot in this frame is laid out on the strength of it - the
        // refusal of `_Alignas` past 16 above says so in as many words, and
        // a variadic function stores the vector half of its register save
        // area with `movaps`, which FAULTS on a misaligned address rather
        // than being slow.
        //
        // Each saved register is another eight bytes, so an odd number of
        // them would leave %rbp eight past where the whole layout assumes it
        // is. Padding the stack BEFORE the pushes fixes the frame pointer
        // rather than only the stack pointer; adding eight to `frame`
        // instead, which is what this did first, realigns the calls and
        // leaves %rbp wrong - `va_mixed` in `check.sh` segfaulted in
        // `movaps` and said so.
        let pad: i64 = 8 * (used.len() as i64 % 2);
        // HOW FAR THE CFA IS ABOVE %rbp, which is 16 when nothing is saved
        // and a multiple of 16 always. Everything above %rbp is measured
        // from it: the caller's stack arguments, a `va_list`'s overflow
        // area, and every `DW_OP_fbreg` offset `-g` writes.
        let cfa = 16 + pad + 8 * used.len() as i64;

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
        // THE LABELS `DW_AT_low_pc` AND `DW_AT_high_pc` ARE WRITTEN FROM, and
        // one pair per function rather than one per unit, because the
        // assembler is the only thing that knows where either address lands.
        let body_at = self.funcs;
        self.funcs += 1;
        self.scattered |= f.is_comdat;
        if self.dbg {
            let b = format!(".LFB{body_at}:");
            self.raw(&b);
            // THE FUNCTION'S OWN LINE, IN FRONT OF THE PROLOGUE. gcc puts it
            // exactly here, before `.cfi_startproc`, and a breakpoint set on
            // a function by name lands on this entry - so without it a
            // `break main` stops at whatever line the statement before the
            // function was on.
            self.loc(f.loc);
        }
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
        // THE CALLEE-SAVED REGISTERS GO ON BEFORE %rbp, NOT AFTER - G-17.
        //
        // After them the epilogue can be `mov %rbp, %rsp; pop %rbp` followed
        // by the pops in reverse, which is three instructions and NO FRAME
        // REFERENCE. Saving them after `mov %rsp, %rbp` instead would put
        // them below the frame pointer, and getting back to them would need
        // `lea -8k(%rbp), %rsp` - a reference to the frame in every function
        // that promotes anything, which is the very traffic this row is
        // about.
        //
        // The cost is that the CFA is further from %rbp, and every `.cfi_`
        // directive and every DWARF variable location moves with it: see
        // `dwarf::Sub::saved`, which is handed `used.len()` below.
        // EACH PUSH IS DESCRIBED AS IT HAPPENS, not all of them at the end.
        // An unwinder can be asked where the caller is from ANY instruction,
        // the three in the middle of this prologue included - a signal, or a
        // breakpoint on the function's entry line - and a CFA offset that is
        // only right once the last push has run is wrong for every
        // instruction before it. gcc interleaves them here too.
        if pad > 0 {
            let s = format!("sub ${pad}, %rsp");
            self.emit(&s);
            let o = format!("  .cfi_def_cfa_offset {}", 8 + pad);
            self.raw(&o);
        }
        for (k, r) in used.iter().enumerate() {
            let s = format!("push {}", SAVED64[*r]);
            self.emit(&s);
            let at = 16 + pad + 8 * k as i64;
            let o = format!("  .cfi_def_cfa_offset {at}");
            self.raw(&o);
            let q = format!("  .cfi_offset {}, -{at}", SAVED64[*r]);
            self.raw(&q);
        }
        self.emit("push %rbp");
        let o = format!("  .cfi_def_cfa_offset {cfa}");
        self.raw(&o);
        let p = format!("  .cfi_offset %rbp, -{cfa}");
        self.raw(&p);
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
                Slot::Stack(idx, _) => offsets[i] = cfa + 8 * *idx as i64,
                Slot::Flt(k) => {
                    let s = format!("mov{} {}, {}(%rbp)", self.fs(ty), ARGSF[*k], offsets[i]);
                    self.emit(&s);
                }
                Slot::Int(k) => {
                    // A PROMOTED PARAMETER IS MOVED TO ITS REGISTER INSTEAD
                    // OF TO A SLOT - G-17. The five it can land in are
                    // disjoint from the six arguments arrive in, so no
                    // argument still to be moved is ever overwritten and the
                    // order of this loop does not matter.
                    let dst = match regs[i] {
                        Some(r) => saved_at(r, self.types.size_of(ty)).to_string(),
                        None => format!("{}(%rbp)", offsets[i]),
                    };
                    let s = match self.types.size_of(ty) {
                        1 => format!("mov {}, {dst}", ARGS8[*k]),
                        2 => format!("mov {}, {dst}", ARGS16[*k]),
                        4 => format!("mov {}, {dst}", ARGS32[*k]),
                        _ => format!("mov {}, {dst}", ARGS64[*k]),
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
        // WHICH LOCALS THE FUNCTION NEVER TAKES THE ADDRESS OF, asked once
        // for every function - G-29 asked it first and G-34 gave it a second
        // reader. It used to be computed only when `-O` had asked for
        // something, because the vectoriser was the only caller; a frame slot
        // named as an operand across a call rests on the same answer and is
        // emitted at every level, so the walk is unconditional. It is one
        // pass over the body.
        let unaddr: Vec<bool> = super::vector::unaddressed(f);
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
            regs: &regs,
            unaddr: &unaddr,
            cfa,
        };
        self.vla_level = 0;
        self.eh_slot = eh_slot;
        self.eh.clear();
        self.ehtypes.clear();
        self.actions.clear();
        // THE HARDENING PROLOGUE - G-38. After the parameters are in place
        // and before the body runs, because a parameter spill writes to the
        // frame and the body is what may overflow it.
        if self.harden.guard {
            // %fs:40 IS WHERE THE GUARD LIVES, not a global this compiler
            // defines. glibc puts it in the thread control block at that
            // offset and gcc reads it from there, which matters for more
            // than agreement: a guard in a global would be the same value
            // in every thread and readable by anything that can read
            // memory, and the point of it is that the program cannot say
            // what it is.
            self.emit("mov %fs:40, %r11");
            let st = format!("mov %r11, {guard_slot}(%rbp)");
            self.emit(&st);
        }
        for z in &zones {
            // FOUR DOUBLE WORDS AND NOT ONE QUAD WORD, because a 64-bit
            // immediate move needs the ten-byte `movabs` form and the
            // pattern is four bytes repeated, so writing it in four-byte
            // pieces costs no more instructions and uses a form the
            // assembler already encodes byte-for-byte like the control.
            for k in 0..(REDZONE / 4) {
                let st = format!("movl ${}, {}(%rbp)", redzone_word(), z + k * 4);
                self.emit(&st);
            }
        }
        for s in &f.body {
            self.stmt(s, &fctx)?;
        }


        // A function that runs off the end returns 0, which is what `main` is
        // allowed to do and what every other function gets for free.
        let e = format!(".Lret.{}:", f.name);
        self.raw(&e);
        // THE HARDENING EPILOGUE - G-38, and it runs before the return value
        // is loaded. Every `return` in this function jumps here, so one copy
        // of the check covers all of them including the path that runs off
        // the end.
        //
        // %r11 AND NOTHING ELSE. It is caller-saved, it is not an argument
        // register and it is not a return register in any class, so reading
        // the guard into it cannot tread on a value this function is about
        // to hand back - which %rax would, and %rdx would for a two-register
        // return.
        let mut fail = String::new();
        if !zones.is_empty() {
            fail = format!(".Lhardfail.{}", f.name);
            for z in &zones {
                for k in 0..(REDZONE / 4) {
                    let c = format!("cmpl ${}, {}(%rbp)", redzone_word(), z + k * 4);
                    self.emit(&c);
                    let j = format!("jne {fail}");
                    self.emit(&j);
                }
            }
        }
        if self.harden.guard {
            let ld = format!("mov {guard_slot}(%rbp), %r11");
            self.emit(&ld);
            self.emit("sub %fs:40, %r11");
            let ok = self.next_label();
            let j = format!("je .Lguard{ok}");
            self.emit(&j);
            // `__stack_chk_fail` IS LIBC'S AND DOES NOT RETURN. Calling it
            // rather than writing our own report is the point: a program
            // built with this flag by any compiler ends the same way, and
            // the symbol in the object is what `nm` is asked for.
            self.emit("call __stack_chk_fail");
            let l = format!(".Lguard{ok}:");
            self.raw(&l);
        }

        if sret {
            // Every path out of a MEMORY-returning function returns the pointer
            // it was given, so it is loaded here once rather than at each
            // `return` - including the path that runs off the end.
            let s = format!("mov {sret_slot}(%rbp), %rax");
            self.emit(&s);
        }
        // `leave` IS THOSE TWO INSTRUCTIONS - G-34. It is exactly `mov %rbp,
        // %rsp` followed by `pop %rbp`, it is one byte, and it is what `cc
        // -S` writes here: 88 of these in libuv's `fs.c` were two lines where
        // the machine has one.
        self.emit("leave");
        // AND THE SAVES COME BACK IN REVERSE - G-17. They sit just above the
        // saved %rbp, so once that is popped the stack pointer is already on
        // them and three instructions put the caller's registers back without
        // naming the frame once.
        for r in used.iter().rev() {
            let s = format!("pop {}", SAVED64[*r]);
            self.emit(&s);
        }
        // AND THE PAD COMES OFF TOO. It was pushed below the return address
        // and above the saves, so after the last `pop` the stack pointer is
        // sitting on it and `ret` would take those eight bytes FOR the
        // return address. That is what a hundred and twenty cases of
        // `check.sh` segfaulted on - every program with an odd number of
        // promoted locals, which is most of them.
        if pad > 0 {
            let s = format!("add ${pad}, %rsp");
            self.emit(&s);
        }
        self.emit("ret");
        // THE RED ZONE REPORT, after the `ret` because nothing falls into it
        // - G-38. It writes to file descriptor 2 with `write` rather than
        // through stdio and then calls `abort`, for one reason: `abort` is
        // not required to flush a buffered stream, so a message handed to
        // `puts` can be lost exactly when it matters. `write` is a system
        // call and the bytes are out before the next instruction.
        //
        // THE MESSAGE NAMES WHAT THIS IS AND WHAT IT IS NOT. It says
        // AddressSanitizer and stack-buffer-overflow, because that is the
        // flag that was given and that is the fault that happened, and it
        // says `librarian red zone, checked on return` in the same line,
        // because a reader who sees the first half will otherwise believe a
        // shadow-memory sanitizer caught it at the store.
        if !fail.is_empty() {
            let l = format!("{fail}:");
            self.raw(&l);
            self.emit("mov $2, %edi");
            self.emit("lea .Lhardmsg(%rip), %rsi");
            let n = format!("mov ${}, %edx", HARDMSG.len());
            self.emit(&n);
            self.emit("call write");
            self.emit("call abort");
            self.hardmsg = true;
        }
        self.raw("  .cfi_endproc");
        if self.dbg {
            let e = format!(".LFE{body_at}:");
            self.raw(&e);
            // WHICH LOCALS ARE DESCRIBED, AND BY PROVENANCE RATHER THAN BY
            // SPELLING. `f.locals` holds the parameters, the variables the
            // program declared and this compiler's own temporaries all in
            // one list; a parameter is marked, a declaration has an entry in
            // `declared_at`, and a temporary has neither. So the two kinds a
            // debugger user typed are the two kinds taken, and `.Lrv7` is
            // left out because nothing recorded it rather than because its
            // name begins with a dot.
            let file = self.file_number(f.loc.file) as u32;
            let mut vars: Vec<super::dwarf::Var> = Vec::new();
            let declared: std::collections::HashMap<usize, u32> = f
                .declared_at
                .iter()
                .map(|(at, i)| (*i, at.line))
                .collect();
            for (i, l) in f.locals.iter().enumerate() {
                // A VARIABLE-LENGTH ARRAY'S SLOT HOLDS A POINTER AND NOT THE
                // ARRAY - see `ast::Local::vla_size` - so describing it as the
                // array would have a debugger read the pointer's own eight
                // bytes as the first elements. DWARF can say this with a
                // location expression that dereferences; this does not write
                // one, so the name is left out rather than described wrongly.
                if l.vla_size.is_some() {
                    continue;
                }
                // A PARAMETER'S LINE IS THE FUNCTION'S, which is where it was
                // written, and a declaration's is its own.
                let line = if l.is_param {
                    f.loc.line
                } else {
                    match declared.get(&i) {
                        Some(n) => *n,
                        None => continue,
                    }
                };
                vars.push(super::dwarf::Var {
                    name: l.name.clone(),
                    ty: l.ty,
                    is_param: l.is_param,
                    file,
                    line,
                    offset: offsets[i],
                    // WHERE IT REALLY IS. A promoted local has no frame slot,
                    // and `offsets[i]` is a zero nobody wrote to - so saying
                    // the offset would have a debugger print whatever the top
                    // of the frame holds under this variable's name. See
                    // `dwarf::OP_REG0`.
                    reg: regs[i].map(|r| SAVED_DW[r]),
                });
            }
            let sub = super::dwarf::Sub {
                name: f.name.clone(),
                ret: ret_ty,
                file,
                line: f.loc.line,
                begin: format!(".LFB{body_at}"),
                end: format!(".LFE{body_at}"),
                vars,
                cfa_from_rbp: cfa,
            };
            let types = self.types;
            self.dw.function(types, &sub);
        }
        if has_try {
            self.lsda(lsda, &f.name);
        }
        // HOW LONG THE FUNCTION TURNED OUT TO BE, which is the one size no
        // generator can write as a number: the code has not been encoded yet.
        // `.-NAME` is the location counter minus the label, and it is what
        // every assembler writes here for exactly that reason.
        let z = format!("  .size {}, .-{}", f.name, f.name);
        self.raw(&z);
        // AND NOTHING AFTER IT - G-34. A blank line between functions was
        // here to make the output readable, and 88 of them in libuv's `fs.c`
        // are 88 lines of a file whose length is what this row measures. `cc
        // -S` writes none.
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
        // IN FRONT OF THE STATEMENT'S BYTES AND NOT AFTER THEM. A `.loc`
        // names the line of the instructions that FOLLOW it, so one emitted
        // after a statement attributes every statement to the one before it -
        // off by exactly one and plausible in a stack trace. That is the first
        // of the four wrong answers G-45 found doing this for the JVM, and it
        // is the same mistake on this machine.
        if let Some(l) = stmt_loc(s) {
            self.loc(l);
        }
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
                let l = format!(".Lelse{n}");
                self.cond_jump(c, f, &l, true)?;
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
                let l = format!(".Lend{n}");
                self.cond_jump(c, f, &l, true)?;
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
                let l = format!(".Lbegin{n}");
                self.cond_jump(c, f, &l, false)?;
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
                // G-29: THE VECTOR LOOP, IF THIS IS A LOOP THAT MAY HAVE
                // ONE. Here and not lower down because it runs BEFORE the
                // scalar loop and leaves the counter where it stopped - see
                // `vector_prologue`, which is the whole argument.
                self.vector_prologue(cond.as_ref(), step.as_ref(), body, f);
                // AFTER THE INITIALISER, deliberately: an array the
                // initialiser declared lives for the whole loop, so the mark
                // has to be taken where the stack pointer already includes it.
                let mark = self.vla_save(body, f);
                let l = format!(".Lbegin{n}:");
                self.raw(&l);
                self.vla_restore(mark);
                if let Some(c) = cond {
                    let l = format!(".Lend{n}");
                    self.cond_jump(c, f, &l, true)?;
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
            Stmt::Break(_) => match self.breaks.last() {
                Some(n) => {
                    let j = format!("jmp .Lend{n}");
                    self.emit(&j);
                    Ok(())
                }
                None => Err(err(Loc::new(super::lex::FileId(0), 0, 0), "`break` outside a loop or switch")),
            },
            Stmt::Continue(_) => match self.loops.last() {
                Some((n, _)) => {
                    let j = format!("jmp .Lcont{n}");
                    self.emit(&j);
                    Ok(())
                }
                None => Err(err(Loc::new(super::lex::FileId(0), 0, 0), "`continue` outside a loop")),
            },
            Stmt::Goto(name, _) => {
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

    /// Branch on a condition WITHOUT materialising it as a 0 or a 1 - G-34.
    ///
    /// `if (a < b)` used to emit the comparison, then `setl %al`, then
    /// `movzbl %al, %eax`, then `cmp $0, %eax`, and only then the branch:
    /// five instructions where two will do, and the two in the middle exist
    /// only because the value was being computed for nobody. Measured on
    /// libuv's `fs.c` the cost was 337 `setcc` against the control
    /// compiler's 6 and 969 `cmp` against its 128.
    ///
    /// `&&` AND `||` ARE THE BIGGER HALF, and they are why this is a
    /// recursion rather than a special case in `Stmt::If`. `if (a && b)`
    /// used to run the whole of [`Gen::binary`]'s short-circuit path -
    /// which branches, materialises 1, jumps over, materialises 0, and lands
    /// on a label - and then tested the number it had just made. Asked for a
    /// BRANCH instead, the same expression is two comparisons and two jumps,
    /// with no value anywhere.
    ///
    /// `when_false` picks the sense: true means "jump to `label` when the
    /// condition does not hold". Every caller has one or the other, and
    /// giving the choice to the caller is what lets `!` cost nothing - it is
    /// the same branch with the sense flipped.
    ///
    /// THE FALLBACK IS THE OLD CODE. Anything this does not recognise is
    /// evaluated into %rax and tested against zero exactly as before, so a
    /// condition shape that is not handled here is slower and never wrong.
    fn cond_jump(
        &mut self,
        c: &Expr,
        f: &Fn,
        label: &str,
        when_false: bool,
    ) -> Result<(), Error> {
        match &c.kind {
            // A CAST OVER SOMETHING THAT IS ALREADY 0 OR 1 IS NOT A CAST THIS
            // HAS TO HONOUR. `sema` writes the controlling expression of an
            // `if` with a conversion on it, and without this the shapes below
            // would be hidden behind that node for every condition in every
            // program. The look-through is restricted to operands whose value
            // C DEFINES as 0 or 1 - a comparison, a logical operator, a `!` -
            // because for those no integral conversion can change whether the
            // value is zero, and for anything else one can: a cast of 256 to
            // `char` is a condition that was true and is false.
            ExprKind::Cast(inner)
                if !self.types.is_float(inner.ty)
                    && !self.types.is_float(c.ty)
                    && matches!(
                        &inner.kind,
                        ExprKind::Unary(UnOp::Not, _)
                            | ExprKind::Bin(
                                BinOp::Eq
                                    | BinOp::Ne
                                    | BinOp::Lt
                                    | BinOp::Le
                                    | BinOp::Gt
                                    | BinOp::Ge
                                    | BinOp::LogAnd
                                    | BinOp::LogOr,
                                _,
                                _
                            )
                    ) =>
            {
                return self.cond_jump(inner, f, label, when_false);
            }
            // `!x` IS THE SAME BRANCH THE OTHER WAY ROUND. C says `!x` is 1
            // or 0, but a branch does not need the number - and this is the
            // one rewrite here that removes instructions without adding any.
            ExprKind::Unary(UnOp::Not, inner) if !self.types.is_float(inner.ty) => {
                return self.cond_jump(inner, f, label, !when_false);
            }
            ExprKind::Bin(BinOp::LogAnd, a, b) => {
                if when_false {
                    // Jump when EITHER side is false, which is two branches
                    // to the same place and no label of our own.
                    self.cond_jump(a, f, label, true)?;
                    return self.cond_jump(b, f, label, true);
                }
                // Jump when BOTH hold. A false left side has to skip the
                // second test as well as the branch, so this one needs a
                // label to land on.
                let n = self.next_label();
                let over = format!(".Lcjmp{n}");
                self.cond_jump(a, f, &over, true)?;
                self.cond_jump(b, f, label, false)?;
                let l = format!("{over}:");
                self.raw(&l);
                return Ok(());
            }
            ExprKind::Bin(BinOp::LogOr, a, b) => {
                if !when_false {
                    self.cond_jump(a, f, label, false)?;
                    return self.cond_jump(b, f, label, false);
                }
                let n = self.next_label();
                let over = format!(".Lcjmp{n}");
                self.cond_jump(a, f, &over, false)?;
                self.cond_jump(b, f, label, true)?;
                let l = format!("{over}:");
                self.raw(&l);
                return Ok(());
            }
            ExprKind::Bin(op, a, b)
                if matches!(
                    op,
                    BinOp::Eq
                        | BinOp::Ne
                        | BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge
                ) && !self.types.is_float(a.ty)
                    && !self.types.is_float(b.ty) =>
            {
                let wide = self.types.size_of(a.ty).max(self.types.size_of(b.ty)) == 8
                    || self.types.is_ptr(a.ty)
                    || self.types.is_ptr(b.ty);
                let (ax, di) = if wide { ("%rax", "%rdi") } else { ("%eax", "%edi") };
                let signed = self.types.is_signed(a.ty) || self.types.is_ptr(a.ty);
                // THE SAME EVALUATION ORDER AS `binary`, right then left, so
                // that the left operand is the one in %rax. Changing it here
                // would make `a < b` and the value of `a < b` disagree about
                // which side runs first, which is observable the moment
                // either side has an effect - and a right-hand side the
                // machine can name has no code and so no order. See
                // [`Gen::direct_operand`].
                let direct = self
                    .direct_operand(b, f, wide)
                    .or_else(|| {
                        // A FIELD OR A SLOT, when the left side cannot disturb
                        // it - G-34. See [`Gen::no_effects`].
                        self.no_effects(a)
                            .then(|| self.memory_operand(b, f, wide))
                            .flatten()
                    })
                    // AND A SLOT THE LEFT SIDE CANNOT REACH EVEN THROUGH A
                    // CALL - G-34. See [`Gen::slot_operand`].
                    .or_else(|| self.slot_operand(b, a, f, wide));
                // AND HERE THE LEFT SIDE CAN STAY WHERE IT IS TOO - G-34.
                //
                // A comparison emitted for its VALUE has to leave that value
                // in %rax, so the left operand has to be there. A comparison
                // emitted for a BRANCH leaves nothing: the flags are the
                // answer, and `cmp %r14d, %r15d` is the whole of `i < n` for
                // two locals in registers. So this path, unlike
                // [`Gen::binary`], can take both operands as they are.
                //
                // A REGISTER AND NOT AN IMMEDIATE, because `cmp` compares
                // against a destination and an immediate is not one - and
                // `direct_operand` answers for both kinds, so the kind is
                // checked here rather than assumed.
                let left = direct.as_ref().and_then(|_| self.direct_operand(a, f, wide));
                let left = left.filter(|o| o.starts_with('%'));
                let (di, ax) = match (&direct, &left) {
                    (Some(o), Some(l)) => (o.as_str(), l.as_str()),
                    (Some(o), None) => {
                        self.expr(a, f)?;
                        (o.as_str(), ax)
                    }
                    _ => {
                        self.expr(b, f)?;
                        self.push();
                        self.expr(a, f)?;
                        self.pop("%rdi");
                        (di, ax)
                    }
                };
                let s = format!("cmp {di}, {ax}");
                self.emit(&s);
                // THE UNSIGNED CONDITIONS ARE DIFFERENT INSTRUCTIONS, not a
                // different reading of the same ones - the same point
                // `binary` makes about `setcc` - and the inverse of each is
                // written out rather than computed, because `jnbe` and `ja`
                // are the same instruction and a table that derived one from
                // the other would be a table of spellings.
                let cc = match (op, signed, when_false) {
                    (BinOp::Eq, _, false) => "e",
                    (BinOp::Eq, _, true) => "ne",
                    (BinOp::Ne, _, false) => "ne",
                    (BinOp::Ne, _, true) => "e",
                    (BinOp::Lt, true, false) => "l",
                    (BinOp::Lt, true, true) => "ge",
                    (BinOp::Le, true, false) => "le",
                    (BinOp::Le, true, true) => "g",
                    (BinOp::Gt, true, false) => "g",
                    (BinOp::Gt, true, true) => "le",
                    (BinOp::Ge, true, false) => "ge",
                    (BinOp::Ge, true, true) => "l",
                    (BinOp::Lt, false, false) => "b",
                    (BinOp::Lt, false, true) => "ae",
                    (BinOp::Le, false, false) => "be",
                    (BinOp::Le, false, true) => "a",
                    (BinOp::Gt, false, false) => "a",
                    (BinOp::Gt, false, true) => "be",
                    (BinOp::Ge, false, false) => "ae",
                    (BinOp::Ge, false, true) => "b",
                    // Not reachable: the guard above selected a comparison.
                    // Written out so that a new comparison in `BinOp` fails
                    // to compile here rather than branching on "above".
                    (other, _, _) => {
                        return Err(err(
                            c.loc,
                            format!(
                                "{other:?} is not a comparison but reached the branch path"
                            ),
                        ))
                    }
                };
                let j = format!("j{cc} {label}");
                self.emit(&j);
                return Ok(());
            }
            _ => {}
        }
        self.expr(c, f)?;
        self.test_cond(c.ty);
        let j = if when_false {
            format!("je {label}")
        } else {
            format!("jne {label}")
        };
        self.emit(&j);
        Ok(())
    }

    // ----------------------------------------------------------- expressions

    /// The ADDRESS of a place, in %rax.
    fn addr(&mut self, e: &Expr, f: &Fn) -> Result<(), Error> {
        match &e.kind {
            ExprKind::Local(i) => {
                // A PROMOTED LOCAL HAS NO ADDRESS, and this says so rather
                // than handing back a frame slot nothing writes to.
                //
                // THIS IS THE BACKSTOP THAT MAKES `promote` SAFE. That
                // function marks a local unpromotable the moment one of its
                // nodes appears anywhere but under the three parents `expr`
                // has a register path for. If the two ever disagree about a
                // tree's shape, the program is REFUSED here with the name in
                // the message - rather than compiled into reads of a slot
                // whose value is whatever the frame happened to hold, which
                // is the kind of wrong nothing downstream could notice.
                if let Some(r) = f.regs[*i] {
                    return Err(err(
                        e.loc,
                        format!(
                            "the local `{}` was given {} and then its address was asked for, which is this compiler's own bug: `cc::x86::promote` and `cc::x86::expr` disagree about the shape of this expression",
                            f.locals[*i].name, SAVED64[r]
                        ),
                    ));
                }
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
                    // A BIT-FIELD SHOULD NEVER ARRIVE HERE, and this says so
                    // rather than naming a feature.
                    //
                    // It used to read "taking the address of, or assigning to,
                    // a bit-field is not implemented", which was two different
                    // things in one message: taking the address is illegal C
                    // and the parser refuses it by name, and assigning is
                    // ordinary C and the parser lowers it into a
                    // read-modify-write. Neither reaches `addr`. So this is a
                    // backstop on this compiler's own invariant - not a gap,
                    // which is why it no longer says "is not implemented" and
                    // no longer has an entry in `mod.rs`'s register: no
                    // program can produce it, so no case could test it.
                    return Err(err(
                        e.loc,
                        "a bit-field reached code generation as a place, which is this \
compiler's own bug: `parse::bitfield_read` and `parse::bitfield_assign` are the only \
paths to one",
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

    /// READ A PROMOTED LOCAL INTO %rax, widened exactly as `load` widens the
    /// same type out of a frame slot - G-17.
    ///
    /// The narrow forms matter: a `short` in %r12 has whatever the last write
    /// left in its upper bits, and `movswl %r12w, %eax` is what makes
    /// `(int)s` the same number it would have been read from memory. A
    /// four-byte read writes %eax, which clears the top half on its own -
    /// that is the one widening the hardware does for free, and it is why the
    /// frame-slot path can use a plain `movl` too.
    /// The operand text for a right-hand side that needs NO CODE at all, or
    /// `None` - G-34.
    ///
    /// WHAT THIS BUYS. Every binary operation in this compiler used to be
    /// four instructions before the operation itself: evaluate the right
    /// side, push it, evaluate the left side, pop it into %rdi. For a right
    /// side that is a constant or a local living in a register, all four are
    /// unnecessary - the machine can name it as an operand. Measured on
    /// libuv's `fs.c` at `-O2` there were 1,263 moves of a promoted local
    /// into %rax and 1,787 pushes, against the control compiler's 134.
    ///
    /// THE TWO CASES AND WHY THERE ARE ONLY TWO.
    ///
    /// A constant, when it fits in the four bytes an x86 immediate carries.
    /// A wider one has no immediate form for these instructions and would
    /// have to be loaded, which is the path it already takes.
    ///
    /// A local that `promote` put in a register, when its width is EXACTLY
    /// the width of the operation. That condition is the whole of the
    /// soundness here and it is not a convenience: [`Gen::read_saved`] reads
    /// a one- or two-byte local with `movsbl` or `movzwl`, which means the
    /// register's upper bytes are NOT part of the value, so naming the
    /// register as a 32-bit operand would read bits the program never wrote.
    /// A four-byte local in a 64-bit operation has the same problem the other
    /// way round - it would need sign-extending first - so both are left to
    /// the general path.
    ///
    /// A FRAME SLOT IS DELIBERATELY NOT HERE. `add -8(%rbp), %eax` is a form
    /// the machine has, and it is sound only when nothing between the two
    /// evaluations writes memory; the left side is evaluated after this
    /// operand is chosen and may contain a call. The register cases have no
    /// such hazard, because a callee-saved register is exactly what survives
    /// a call.
    fn direct_operand(&self, e: &Expr, f: &Fn, wide: bool) -> Option<String> {
        let want = if wide { 8 } else { 4 };
        match &e.kind {
            ExprKind::Int(v) => {
                let fits = *v >= i32::MIN as i64 && *v <= i32::MAX as i64;
                fits.then(|| format!("${v}"))
            }
            ExprKind::Load(inner) => {
                let ExprKind::Local(i) = inner.kind else { return None };
                let r = f.regs[i]?;
                if self.types.size_of(e.ty) as usize != want {
                    return None;
                }
                Some(if wide { SAVED64[r] } else { SAVED32[r] }.to_string())
            }
            // A CONVERTED CONSTANT IS STILL AN IMMEDIATE - G-34, and the
            // width is not a condition for the same reason it is not one for
            // a literal: [`Gen::const_cast`] has already made the value the
            // one the target type holds, so naming it at either width reads
            // no bits the program did not write.
            ExprKind::Cast(inner) => {
                let v = self.const_cast(inner, e.ty)?;
                Some(format!("${v}"))
            }
            _ => None,
        }
    }

    /// THE VALUE OF A CONSTANT AFTER A CONVERSION, or `None` - G-34.
    ///
    /// Computed rather than emitted: the target's width decides which bits
    /// survive and the target's SIGN decides what the top one means, which is
    /// exactly what `movsx` and `movzx` do at run time to a number this
    /// compiler is holding in its hand.
    ///
    /// ONLY WHEN THE ANSWER FITS AN IMMEDIATE. `mov $imm, %rax` carries four
    /// bytes, so a constant that needs more has to be loaded whatever this
    /// says - and `0x8000_0000` as an `unsigned` is one of them, which is why
    /// the test is on the RESULT and not on the source.
    ///
    /// AND ONLY FROM A LITERAL. A `Load` is a memory read and a `Cast` over
    /// one has a value this function cannot know; looking through either
    /// would fold a variable into a number.
    fn const_cast(&self, inner: &Expr, to: TypeId) -> Option<i64> {
        let ExprKind::Int(v) = inner.kind else { return None };
        if self.types.is_float(inner.ty) || self.types.is_float(to) {
            return None;
        }
        if !(self.types.is_integer(to) || self.types.is_ptr(to)) {
            return None;
        }
        let n = self.types.size_of(to);
        if n != 4 && n != 8 {
            return None;
        }
        let w = 8 * n as u32;
        let keep = if w >= 64 { u64::MAX } else { (1u64 << w) - 1 };
        let bits = (v as u64) & keep;
        let signed = self.types.is_signed(to) || self.types.is_ptr(to);
        let out = if signed && w < 64 && (bits >> (w - 1)) & 1 == 1 {
            (bits | !keep) as i64
        } else {
            bits as i64
        };
        (out >= i64::from(i32::MIN) && out <= i64::from(i32::MAX)).then_some(out)
    }

    fn read_saved(&mut self, r: usize, ty: TypeId) {
        let signed = self.types.is_signed(ty);
        let s = match (self.types.size_of(ty), signed) {
            (1, true) => format!("movsbl {}, %eax", SAVED8[r]),
            (1, false) => format!("movzbl {}, %eax", SAVED8[r]),
            (2, true) => format!("movswl {}, %eax", SAVED16[r]),
            (2, false) => format!("movzwl {}, %eax", SAVED16[r]),
            (4, _) => format!("mov {}, %eax", SAVED32[r]),
            _ => format!("mov {}, %rax", SAVED64[r]),
        };
        self.emit(&s);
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

    /// A DESTINATION THE MACHINE CAN NAME, or `None` - G-34.
    ///
    /// An assignment used to cost four instructions around the value: take
    /// the destination's address, push it, evaluate the right-hand side, pop
    /// the address into %rdi and store through it. For a local in a frame
    /// slot the address is a constant offset from %rbp, so all four are
    /// unnecessary - `mov %eax, -40(%rbp)` is the whole statement. Measured
    /// on libuv's `fs.c` at `-O2` there were 630 of those round trips.
    ///
    /// A VARIABLE-LENGTH ARRAY IS NOT ONE. Its slot holds a POINTER to
    /// storage taken off the stack where the declaration ran, so its address
    /// is a load and not an offset - which is the same distinction `addr`
    /// makes, in as many words.
    ///
    /// A STRUCT IS NOT ONE EITHER. `store` copies a record with `rep movsb`,
    /// which wants the destination in %rdi and advances it; naming a frame
    /// slot would mean a `lea` into %rdi here and the saving would be the
    /// `push` alone. It is left out rather than done for half the benefit and
    /// twice the code.
    ///
    /// AND A PROMOTED LOCAL IS NOT ONE, because it has no slot at all: that
    /// case is handled above this one and answered with a register move.
    /// Whether evaluating this expression can be observed - G-34.
    ///
    /// WHAT THE QUESTION IS FOR. A memory operand like `104(%r12)` can stand
    /// in for the right-hand side of an operation only if evaluating the LEFT
    /// side cannot change what is at that address, because the left side runs
    /// first and the operand is read last. A call can change anything; a
    /// store through a pointer can change the very slot; an assignment and a
    /// `++` are stores.
    ///
    /// A WHITELIST AND NOT A BLACKLIST, with no wildcard arm. Every shape
    /// that is safe is named, so a new `ExprKind` fails to compile here
    /// rather than being treated as harmless by default - which is the same
    /// discipline `promote` uses for the same reason, and for the same
    /// consequence if it is got wrong.
    fn no_effects(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) => true,
            ExprKind::Local(_) | ExprKind::Global(_) => true,
            ExprKind::Load(a) | ExprKind::Cast(a) | ExprKind::Addr(a) | ExprKind::Deref(a) => {
                self.no_effects(a)
            }
            ExprKind::Member(a, _) => self.no_effects(a),
            ExprKind::Unary(_, a) => self.no_effects(a),
            ExprKind::Bin(_, a, b) => self.no_effects(a) && self.no_effects(b),
            ExprKind::Cond(a, b, c) => {
                self.no_effects(a) && self.no_effects(b) && self.no_effects(c)
            }
            ExprKind::Comma(a, b) => self.no_effects(a) && self.no_effects(b),
            // A store, a call, or something whose effect is the point.
            ExprKind::Assign(..)
            | ExprKind::Call(..)
            | ExprKind::PostIncDec(..)
            | ExprKind::StmtExpr(..)
            | ExprKind::VaStart(_)
            | ExprKind::VaArg(_)
            | ExprKind::Atomic(..) => false,
        }
    }

    /// The MEMORY operand for a right-hand side that is a place the machine
    /// can name, or `None` - G-34. The caller must have checked
    /// [`Gen::no_effects`] on the other side first.
    ///
    /// THE WIDTH HAS TO MATCH EXACTLY, for the reason
    /// [`Gen::direct_operand`] gives about registers: a one-byte field read
    /// into a 32-bit operation goes through `movsbl`, and naming the byte as
    /// a 32-bit operand would read three bytes of the next field.
    fn memory_operand(&self, e: &Expr, f: &Fn, wide: bool) -> Option<String> {
        let ExprKind::Load(inner) = &e.kind else { return None };
        if self.types.is_float(e.ty) || matches!(self.types.kind(e.ty), TyKind::Record(_)) {
            return None;
        }
        let want = if wide { 8 } else { 4 };
        if self.types.size_of(e.ty) as usize != want {
            return None;
        }
        let at = self.direct_place(inner, f)?;
        Some(Self::place_text(at))
    }

    /// A FRAME SLOT THE OTHER SIDE CANNOT REACH, EVEN THROUGH A CALL - G-34.
    ///
    /// [`Gen::memory_operand`] needs [`Gen::no_effects`] on the other side,
    /// because the other side is evaluated FIRST and a store anywhere in it
    /// could be a store to the address this operand names. That guard refuses
    /// every call, and a call is the common case: `n + len(p)` pushed `n`,
    /// called, and popped it back, three instructions for a value the machine
    /// could have named.
    ///
    /// FOR A LOCAL WHOSE ADDRESS THE FUNCTION NEVER TAKES, A CALL CANNOT
    /// REACH IT. A conforming program gets a pointer to a local only by
    /// writing `&` - which is the whole of `cc::vector::unaddressed`'s
    /// question, and `f.unaddr` is its answer. So the only thing that can
    /// write the slot is this function's own code for that local, and the
    /// only such code in an expression is an assignment or a `++` naming it:
    /// [`Gen::writes_local`] refuses those by index.
    ///
    /// WHAT IS STILL REFUSED, AND WHY EACH ONE.
    ///
    /// * A local that is not a plain scalar of exactly the operation's width,
    ///   for the reason `memory_operand` gives: a narrower read goes through
    ///   `movsbl` and naming the byte would read the bytes beside it.
    /// * A FIELD OR A GLOBAL, which `memory_operand` still answers for under
    ///   the old guard. A call can write either, and there is no walk that
    ///   says it cannot.
    ///
    /// AND ONE THING THIS COMPILER DOES NOT KNOW, written down rather than
    /// assumed away: `volatile` is parsed and DISCARDED by `cc::parse`, so
    /// nothing here can tell a volatile local from an ordinary one. Reading
    /// one after a call rather than before it is observable, and so is
    /// `promote` holding one in a register for a whole function, which this
    /// compiler has done since G-17. The hole is the qualifier being dropped
    /// at the front end and not this operand.
    fn slot_operand(&self, e: &Expr, other: &Expr, f: &Fn, wide: bool) -> Option<String> {
        let ExprKind::Load(inner) = &e.kind else { return None };
        let ExprKind::Local(i) = inner.kind else { return None };
        if !f.unaddr.get(i).copied().unwrap_or(false) {
            return None;
        }
        if Self::writes_local(other, i) {
            return None;
        }
        self.memory_operand(e, f, wide)
    }

    /// Whether this expression, anywhere inside it, could WRITE the local at
    /// `i` - G-34.
    ///
    /// A CALL IS NOT ONE OF THE WAYS, which is the whole point of the walk:
    /// the caller has already established that nothing holds the local's
    /// address, so a callee has no way to name it. What a call CAN carry is
    /// an argument that assigns to it - `f(n = 3) + n` - so the walk goes
    /// through the arguments.
    ///
    /// A STATEMENT EXPRESSION IS REFUSED WHOLE. `({ n = 3; n; })` is
    /// statements, and walking them here would be a second copy of
    /// `walk_stmt` kept in step with the first; one `true` costs a memory
    /// operand in a shape glibc's macros write and nothing else.
    fn writes_local(e: &Expr, i: usize) -> bool {
        let names = |x: &Expr| matches!(x.kind, ExprKind::Local(j) if j == i);
        match &e.kind {
            ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) => false,
            ExprKind::Local(_) | ExprKind::Global(_) => false,
            ExprKind::Load(a) | ExprKind::Cast(a) | ExprKind::Addr(a) | ExprKind::Deref(a) => {
                Self::writes_local(a, i)
            }
            ExprKind::Member(a, _) | ExprKind::Unary(_, a) => Self::writes_local(a, i),
            ExprKind::Bin(_, a, b) | ExprKind::Comma(a, b) => {
                Self::writes_local(a, i) || Self::writes_local(b, i)
            }
            ExprKind::Cond(a, b, c) => {
                Self::writes_local(a, i) || Self::writes_local(b, i) || Self::writes_local(c, i)
            }
            ExprKind::Assign(a, b) => names(a) || Self::writes_local(a, i) || Self::writes_local(b, i),
            ExprKind::PostIncDec(a, _) => names(a) || Self::writes_local(a, i),
            ExprKind::Call(callee, args) => {
                Self::writes_local(callee, i) || args.iter().any(|a| Self::writes_local(a, i))
            }
            // EVERYTHING WHOSE REACH THIS WALK CANNOT SEE.
            ExprKind::StmtExpr(..)
            | ExprKind::VaStart(_)
            | ExprKind::VaArg(_)
            | ExprKind::Atomic(..) => true,
        }
    }

    /// A CHAIN OF FIELDS AND THE CONSTANT IT COMES TO - G-34, or `None`.
    ///
    /// `a.b.c` is one address and two constants, and the constants are known
    /// here. What comes back is the object whose address has to be COMPUTED
    /// and the total offset to fold into whatever reads it.
    ///
    /// `None` FOR THE THREE KINDS A LOAD REFUSES - an array, a function and a
    /// record - because for those the value IS the address and the caller
    /// wants `lea`, not a load with an offset. Answering with an offset would
    /// make the caller emit the address twice, and the second one would be
    /// the wrong answer rather than a slower one.
    ///
    /// A BIT-FIELD IS NOT A FIELD HERE, the same way it is not a place in
    /// [`Gen::direct_place`]: the parser lowers one into a read-modify-write
    /// and never hands it over as an address.
    fn member_chain<'e>(&self, e: &'e Expr) -> Option<(&'e Expr, i64)> {
        let mut off = 0i64;
        let mut at = e;
        let mut depth = 0usize;
        while let ExprKind::Member(base, idx) = &at.kind {
            let TyKind::Record(r) = *self.types.kind(base.ty) else { return None };
            let fld = &self.types.records[r].fields[*idx];
            if fld.bit_width.is_some() {
                return None;
            }
            off += fld.offset as i64;
            at = base;
            depth += 1;
        }
        if depth == 0 {
            return None;
        }
        if matches!(
            self.types.kind(e.ty),
            TyKind::Array(..) | TyKind::Func(_) | TyKind::Record(_)
        ) {
            return None;
        }
        Some((at, off))
    }

    fn direct_place(&self, e: &Expr, f: &Fn) -> Option<(i64, &'static str)> {
        match &e.kind {
            ExprKind::Local(i) => {
                if f.regs[*i].is_some() || f.locals[*i].vla_size.is_some() {
                    return None;
                }
                Some((f.offsets[*i], "%rbp"))
            }
            // `*p` WHERE p IS A POINTER IN A REGISTER, which is what every
            // `p->field` in a real C file is once `promote` has had the
            // pointer parameter. The register case and no other: a pointer in
            // a FRAME slot has to be loaded before it can be followed, and a
            // load is code.
            ExprKind::Deref(inner) => {
                let ExprKind::Load(l) = &inner.kind else { return None };
                let ExprKind::Local(i) = l.kind else { return None };
                let r = f.regs[i]?;
                if self.types.size_of(l.ty) != 8 {
                    return None;
                }
                Some((0, SAVED64[r]))
            }
            // A FIELD IS A CONSTANT AWAY FROM ITS OBJECT, so a place plus a
            // field is still a place. This is what collapses `p->flags` from
            // three instructions to one.
            ExprKind::Member(base, idx) => {
                let (d, b) = self.direct_place(base, f)?;
                let TyKind::Record(r) = *self.types.kind(base.ty) else {
                    return None;
                };
                let fld = &self.types.records[r].fields[*idx];
                // A BIT-FIELD IS NOT A PLACE. `parse` lowers one into a
                // read-modify-write and never hands it here as an address;
                // this is the backstop that keeps it that way.
                if fld.bit_width.is_some() {
                    return None;
                }
                Some((d + fld.offset as i64, b))
            }
            _ => None,
        }
    }

    /// Where a scalar local lives, as an eight-byte operand.
    fn local64(&self, i: usize, f: &Fn) -> String {
        match f.regs[i] {
            Some(r) => SAVED64[r].to_string(),
            None => format!("{}(%rbp)", f.offsets[i]),
        }
    }

    /// The same, as a four-byte operand.
    fn local32(&self, i: usize, f: &Fn) -> String {
        match f.regs[i] {
            Some(r) => SAVED32[r].to_string(),
            None => format!("{}(%rbp)", f.offsets[i]),
        }
    }

    /// Put a vectorised loop's base address into `reg` - G-29.
    ///
    /// AN ARRAY IS AN `lea` AND NOT A LOAD, which is the whole difference
    /// between the two kinds of base: a pointer local HOLDS the address and a
    /// local array IS at the address, so loading the array's first eight bytes
    /// would take two of its elements for a pointer.
    fn vector_base(&mut self, b: super::vector::Base, reg: &str, f: &Fn) {
        let s = match b {
            super::vector::Base::Ptr(p) => format!("mov {}, {reg}", self.local64(p, f)),
            super::vector::Base::Array(p) => format!("lea {}(%rbp), {reg}", f.offsets[p]),
        };
        self.emit(&s);
    }

    /// G-29: A VECTOR LOOP IN FRONT OF THE SCALAR ONE.
    ///
    /// WHAT THIS DOES NOT DO IS REPLACE THE LOOP, and that is the whole
    /// design. The scalar loop is generated exactly as it would have been;
    /// this runs before it, four or two elements at a time, for as long as a
    /// whole vector fits before the bound, and leaves the counter where it
    /// stopped. The scalar loop then finishes the remainder because it reads
    /// the counter from the same place it always did.
    ///
    /// Three things follow from that, and all three are the reason it is done
    /// this way:
    ///
    /// - **There is no epilogue to get wrong.** A trip count that is not a
    ///   multiple of the lane count needs no special case, because the code
    ///   that handles the odd tail is the code that handled the whole loop
    ///   yesterday.
    /// - **Giving up is free.** Every test below that cannot be satisfied
    ///   jumps to one label past the end of this block, and what runs then is
    ///   the program that was already correct.
    /// - **The 424 cases of `check.sh` are still testing the scalar path**,
    ///   at `-O0`, where none of this is emitted - so a defect in here shows
    ///   as the two levels disagreeing rather than as both being wrong.
    ///
    /// THE ALIASING CHECK IS AT RUN TIME because it cannot be anywhere else.
    /// `void add(int *a, const int *b, int n)` says nothing about whether `a`
    /// and `b` overlap - `const` is a promise about what this function
    /// writes, not about what else points there - and C's answer for the loop
    /// is the scalar answer whether they overlap or not. Four lanes at a time
    /// give that same answer exactly when no lane's store is read by a later
    /// lane's load, which for unit stride means the two spans must not
    /// overlap. Both spans start at the same element and have the same
    /// length, so they are disjoint exactly when the distance between the two
    /// base pointers is at least the span in bytes: ONE SUBTRACT, ONE
    /// ABSOLUTE VALUE AND ONE UNSIGNED COMPARE, outside the loop. A source
    /// that is the same pointer local as the destination needs no check,
    /// because then the spans are identical rather than overlapping and every
    /// lane reads only the element it writes - which is what `a[i] += b[i]`
    /// does to `a`, and checking it would mean `+=` never vectorised at all.
    ///
    /// THE REGISTERS ARE ALL CALLER-SAVED AND THAT IS SAFE HERE because this
    /// block makes no call. `%r8` holds the destination, `%r9` and `%r10` the
    /// sources, `%rax` the counter sign-extended to 64 bits, `%rdx` the bound
    /// the same way, `%rsi` the span, and `%rcx` the one scratch the check
    /// needs. G-17's allocator only ever uses the five callee-saved
    /// registers, so none of these can be holding a local.
    ///
    /// Returns whether anything was emitted.
    fn vector_prologue(
        &mut self,
        cond: Option<&Expr>,
        step: Option<&Expr>,
        body: &Stmt,
        f: &Fn,
    ) -> bool {
        use super::vector::{Base, Bound, Op, Source};
        if self.opt == 0 || f.unaddr.is_empty() {
            return false;
        }
        let Some(v) =
            super::vector::recognise(cond, step, body, f.locals, f.unaddr, self.types)
        else {
            return false;
        };
        let k = self.next_label();
        let (elem, lanes) = (v.elem as i64, v.lanes as i64);
        let reads = v.reads();
        let skip = format!(".Lvskip{k}");

        // ---- every base read ONCE, before anything can move
        self.vector_base(v.dst, "%r8", f);
        let names: Vec<&str> = ["%r9", "%r10"].into_iter().take(reads.len()).collect();
        for ((b, _), r) in reads.iter().zip(names.iter()) {
            self.vector_base(*b, r, f);
        }

        // ---- the counter and the bound, both widened to 64 bits
        //
        // WIDENED BECAUSE `i + 4` MUST NOT OVERFLOW. Both are `int`; adding
        // the lane count to a counter near `INT_MAX` is undefined in C and
        // wraps in the machine, and a wrapped compare would run the vector
        // loop when it should have stopped. In 64 bits the sum of two
        // sign-extended 32-bit values cannot overflow at all.
        match v.bound {
            Bound::Const(n) => {
                let s = format!("mov ${n}, %rdx");
                self.emit(&s);
            }
            Bound::Local(n) => {
                let s = format!("mov {}, %edx", self.local32(n, f));
                self.emit(&s);
                self.emit("movsx %edx, %rdx");
            }
        }
        let s = format!("mov {}, %eax", self.local32(v.iv, f));
        self.emit(&s);
        self.emit("movsx %eax, %rax");

        // ---- the span, in bytes: (n - i) * element size
        self.emit("mov %rdx, %rsi");
        self.emit("sub %rax, %rsi");
        let s = format!("shl ${}, %rsi", elem.trailing_zeros());
        self.emit(&s);

        // ---- and the disjointness check, once per source that needs one
        for (j, ((_, needed), r)) in reads.iter().zip(names.iter()).enumerate() {
            if !needed {
                continue;
            }
            self.emit("mov %r8, %rcx");
            let s = format!("sub {r}, %rcx");
            self.emit(&s);
            let b = format!("jns .Lvpos{k}_{j}");
            self.emit(&b);
            self.emit("neg %rcx");
            let l = format!(".Lvpos{k}_{j}:");
            self.raw(&l);
            // UNSIGNED, which is what makes one compare enough: a span longer
            // than the distance is an overlap, and a span that came out
            // negative because the loop runs no iterations reads as enormous
            // and sends us to the scalar path, which then does nothing.
            self.emit("cmp %rsi, %rcx");
            let j = format!("jb {skip}");
            self.emit(&j);
        }

        // ---- a constant operand becomes sixteen bytes in `.rodata`
        let mut load = |g: &mut Self, src: &Source, reg: &str| match src {
            Source::Elem(b) => {
                let r = reads
                    .iter()
                    .zip(names.iter())
                    .find(|((q, _), _)| q == b)
                    .map(|(_, r)| *r)
                    .unwrap_or("%r9");
                let s = format!("movdqu ({r},%rax,{elem}), {reg}");
                g.emit(&s);
            }
            Source::Imm(bytes) => {
                let wide: Vec<u8> =
                    bytes.iter().cycle().take(16).copied().collect();
                let label = g.fconst(wide);
                let s = format!("movdqu {label}(%rip), {reg}");
                g.emit(&s);
            }
        };

        let l = format!(".Lvbegin{k}:");
        self.raw(&l);
        let s = format!("lea {lanes}(%rax), %rcx");
        self.emit(&s);
        self.emit("cmp %rdx, %rcx");
        let j = format!("jg .Lvend{k}");
        self.emit(&j);
        load(self, &v.lhs, "%xmm0");
        if let Some(rhs) = &v.rhs {
            load(self, rhs, "%xmm1");
            let mn = v.mnemonic().expect("recognise refuses an operation with no packed form");
            let s = format!("{mn} %xmm1, %xmm0");
            self.emit(&s);
        } else {
            debug_assert_eq!(v.op, Op::Copy, "no second operand and not a copy");
        }
        let s = format!("movdqu %xmm0, (%r8,%rax,{elem})");
        self.emit(&s);
        let s = format!("add ${lanes}, %rax");
        self.emit(&s);
        let j = format!("jmp .Lvbegin{k}");
        self.emit(&j);
        let l = format!(".Lvend{k}:");
        self.raw(&l);
        // THE COUNTER GOES BACK WHERE THE SCALAR LOOP READS IT, and this
        // store is the join between the two loops. Thirty-two bits because
        // the counter is an `int` and never grew past its bound.
        let s = format!("mov %eax, {}", self.local32(v.iv, f));
        self.emit(&s);
        let l = format!("{skip}:");
        self.raw(&l);
        true
    }

    /// `-40(%rbp)` or `104(%r12)`, from what `direct_place` answered.
    fn place_text(at: (i64, &str)) -> String {
        format!("{}({})", at.0, at.1)
    }

    /// Read a place into %rax, widened exactly as [`Gen::load`] widens the
    /// same type through a pointer - G-34. The two must agree, or a `short`
    /// read from a named slot and one read through an address would be
    /// different numbers.
    ///
    /// AN ARRAY, A FUNCTION AND A RECORD ARE REFUSED rather than loaded. For
    /// all three the VALUE is the address, which means the caller wanted
    /// `lea` and not a load, and answering with the first eight bytes of the
    /// object would be a wrong answer rather than a slower one.
    fn load_from(&mut self, at: (i64, &str), ty: TypeId) -> bool {
        if matches!(
            self.types.kind(ty),
            TyKind::Array(..) | TyKind::Func(_) | TyKind::Record(_)
        ) {
            return false;
        }
        let place = Self::place_text(at);
        if self.types.is_float(ty) {
            let s = format!("mov{} {place}, %xmm0", self.fs(ty));
            self.emit(&s);
            return true;
        }
        let signed = self.types.is_signed(ty);
        let s = match (self.types.size_of(ty), signed) {
            (1, true) => format!("movsbl {place}, %eax"),
            (1, false) => format!("movzbl {place}, %eax"),
            (2, true) => format!("movswl {place}, %eax"),
            (2, false) => format!("movzwl {place}, %eax"),
            (4, _) => format!("movl {place}, %eax"),
            _ => format!("mov {place}, %rax"),
        };
        self.emit(&s);
        true
    }

    /// Store what an expression just produced into a place `direct_place`
    /// named. The value stays where it was, because the value of an
    /// assignment is the value assigned.
    fn store_at(&mut self, at: (i64, &str), ty: TypeId) {
        let place = Self::place_text(at);
        if self.types.is_float(ty) {
            let s = format!("mov{} %xmm0, {place}", self.fs(ty));
            self.emit(&s);
            return;
        }
        let v = match self.types.size_of(ty) {
            1 => "%al",
            2 => "%ax",
            4 => "%eax",
            _ => "%rax",
        };
        let s = format!("mov {v}, {place}");
        self.emit(&s);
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
                // READING A PROMOTED LOCAL IS A REGISTER MOVE - G-17. The
                // widening is the same widening `load` does from memory, so
                // that a `signed char` in a register and one in a frame slot
                // produce the same value in %eax and nothing downstream has
                // to know which it was.
                if let ExprKind::Local(i) = inner.kind {
                    if let Some(r) = f.regs[i] {
                        self.read_saved(r, e.ty);
                        return Ok(());
                    }
                }
                // AND A PLACE THE MACHINE CAN NAME IS ONE INSTRUCTION - G-34.
                // `p->flags` was the address of `p`, then the field's offset
                // added, then a load through the result; the machine has an
                // addressing mode that does all three. See
                // [`Gen::direct_place`].
                if let Some(at) = self.direct_place(inner, f) {
                    if self.load_from(at, e.ty) {
                        return Ok(());
                    }
                }
                // AND WHEN THE BASE HAS TO BE COMPUTED, THE OFFSET STILL
                // BELONGS IN THE LOAD - G-34. `direct_place` above folds the
                // whole place, and only when the base is the frame or a
                // register. This folds the FIELD OFFSET for every other base:
                // the address of the object into %rax, and then `mov
                // 8(%rax), %rax` rather than `add $8, %rax` and a load
                // through the result.
                if let Some((base, off)) = self.member_chain(inner) {
                    self.addr(base, f)?;
                    if self.load_from((off, "%rax"), e.ty) {
                        return Ok(());
                    }
                    // NOT REACHED: `member_chain` answers `None` for the
                    // three kinds `load_from` refuses, so that this cannot
                    // emit the address twice. The load is written out anyway
                    // rather than left to fall through, because falling
                    // through would emit `addr` a second time and the fault
                    // would be a wrong program.
                    return self.load(e.ty, e.loc);
                }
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
                // ASSIGNING TO A PROMOTED LOCAL IS A REGISTER MOVE - G-17,
                // and no push, because there is no address to keep while the
                // right side is evaluated. The VALUE of the expression stays
                // the whole of %rax, which is exactly what the frame-slot
                // path leaves there too.
                if let ExprKind::Local(i) = lhs.kind {
                    if let Some(r) = f.regs[i] {
                        self.expr(rhs, f)?;
                        let w = self.types.size_of(lhs.ty);
                        let v = match w {
                            1 => "%al",
                            2 => "%ax",
                            4 => "%eax",
                            _ => "%rax",
                        };
                        let m = format!("mov {}, {}", v, saved_at(r, w));
                        self.emit(&m);
                        return Ok(());
                    }
                }
                // A FRAME SLOT NEEDS NO ADDRESS KEPT EITHER - G-34. See
                // [`Gen::direct_place`].
                if !matches!(self.types.kind(lhs.ty), TyKind::Record(_)) {
                    if let Some(at) = self.direct_place(lhs, f) {
                        self.expr(rhs, f)?;
                        self.store_at(at, lhs.ty);
                        return Ok(());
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
                // A CONSTANT WIDENED IS STILL A CONSTANT - G-34. `(long) 2047`
                // was two instructions, `mov $2047, %rax` and then `movsx
                // %eax, %rax` to sign-extend a value whose sign was known
                // when it was written. 462 of the 488 sign-extensions in
                // libuv's `fs.c` were that, because the usual arithmetic
                // conversions put a cast over every integer literal that
                // meets a `long`.
                if let Some(v) = self.const_cast(inner, e.ty) {
                    let s = format!("mov ${v}, %rax");
                    self.emit(&s);
                    return Ok(());
                }
                self.expr(inner, f)?;
                self.cast(inner.ty, e.ty, e.loc)
            }
            ExprKind::Unary(op, a) => {
                // A NEGATED CONSTANT IS A CONSTANT - G-34. `-1` was `mov $1,
                // %rax` and then `neg %eax`: 49 of the 57 negations in
                // libuv's `fs.c` were a literal with a minus sign in front of
                // it, which the parser keeps as an operator because that is
                // what the grammar says it is.
                //
                // THE COMPLEMENT AND THE LOGICAL NOT TOO, for the same reason
                // and with the same care about width: the value is computed
                // the way the machine would compute it, at the type's width,
                // by [`Gen::const_cast`] - which is the one place in this
                // file that knows which bits a type keeps and what its top
                // one means.
                if let ExprKind::Int(v) = a.kind {
                    if !self.types.is_float(a.ty) && !self.types.is_float(e.ty) {
                        let folded = match op {
                            UnOp::Neg => Some(v.wrapping_neg()),
                            UnOp::BitNot => Some(!v),
                            UnOp::Not => Some(i64::from(v == 0)),
                        };
                        // The result's type is the one the value has to fit:
                        // `!x` is an `int` whatever `x` was, and a negation
                        // keeps the operand's type after promotion.
                        if let Some(n) = folded {
                            let as_int = Expr { kind: ExprKind::Int(n), ..a.as_ref().clone() };
                            if let Some(w) = self.const_cast(&as_int, e.ty) {
                                let m = format!("mov ${w}, %rax");
                                self.emit(&m);
                                return Ok(());
                            }
                        }
                    }
                }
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
                // `x++` ON A PROMOTED LOCAL - G-17. The old value is the
                // result and it is already in %rax after the read, so the new
                // one is computed in %r11 and written back from there.
                if let ExprKind::Local(i) = place.kind {
                    if let Some(r) = f.regs[i] {
                        self.read_saved(r, place.ty);
                        self.emit("mov %rax, %r11");
                        let a = format!("add ${step}, %r11");
                        self.emit(&a);
                        let w = self.types.size_of(place.ty);
                        let v = match w {
                            1 => "%r11b",
                            2 => "%r11w",
                            4 => "%r11d",
                            _ => "%r11",
                        };
                        let m = format!("mov {}, {}", v, saved_at(r, w));
                        self.emit(&m);
                        return Ok(());
                    }
                }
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
                let l = format!(".Lcelse{n}");
                self.cond_jump(c, f, &l, true)?;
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
                // the saved %rbp, the registers saved before it and the return
                // address. See `Fn::saved`.
                let at = f.cfa;
                let o = format!("lea {at}(%rbp), %rdi");
                self.emit(&o);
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

        // THE WIDTH AND THE SIGN COME FROM THE TYPES ALONE, so they are read
        // before anything is emitted - which is what lets the right-hand side
        // be chosen as an operand rather than evaluated. See
        // [`Gen::direct_operand`].
        let wide = self.types.size_of(a.ty).max(self.types.size_of(b.ty)) == 8
            || self.types.is_ptr(a.ty)
            || self.types.is_ptr(b.ty);
        let (ax, di) = if wide { ("%rax", "%rdi") } else { ("%eax", "%edi") };
        let signed = self.types.is_signed(a.ty) || self.types.is_ptr(a.ty);

        // A RIGHT-HAND SIDE THE MACHINE CAN NAME COSTS NOTHING TO EVALUATE -
        // G-34. The order below is still right side first and left side
        // second where there is anything to evaluate; a direct operand has no
        // code and no effect, so there is no order for it to be in.
        //
        // THE DIVIDE AND THE SHIFTS STILL WANT A REGISTER. `idiv` takes one
        // operand and it may not be an immediate, and a shift counts in %cl.
        // Those three cases MATERIALISE the operand into %rdi instead, which
        // is still two instructions saved out of three.
        let needs_reg = matches!(
            op,
            BinOp::Div | BinOp::Rem | BinOp::Shl | BinOp::Shr
        );
        // AND WHEN THE OPERATION IS COMMUTATIVE, EITHER SIDE WILL DO - G-34.
        //
        // This is where the win is, and it is not the obvious half. Every
        // array index in this compiler is emitted as `base + i * width`, with
        // the base - a pointer parameter, which `promote` puts in a register -
        // as the LEFT operand and the scaled index as the right. So the
        // right-hand side is a computation and the left is a register, which
        // is exactly the wrong way round for the fold above: `b[i]` cost a
        // push, a move and a pop to fetch a base that the machine could have
        // named.
        //
        // SWAPPING IS SOUND BECAUSE A DIRECT OPERAND HAS NO CODE AND NO
        // EFFECT. C leaves the order of evaluation of the two sides of `+`
        // unspecified, but that is not what makes this safe - what makes it
        // safe is that the side being moved is a constant or a register read,
        // so there is no evaluation to reorder. A side with a call or an
        // assignment in it is never a direct operand and is never swapped.
        //
        // ONLY THE OPERATIONS THAT REALLY COMMUTE. `add`, `imul`, `and`,
        // `or`, `xor` and the two equalities give the same answer either way
        // round. `sub` does not, and the four orderings do not: `a < b` would
        // have to become `b > a`, which is a second table of conditions and
        // is left for the day it is measured to be worth one.
        let commutes = matches!(
            op,
            BinOp::Add | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Eq | BinOp::Ne
        );
        let mut direct = self.direct_operand(b, f, wide);
        let mut other = b;
        if direct.is_none() && commutes && !needs_reg {
            if let Some(o) = self.direct_operand(a, f, wide) {
                direct = Some(o);
                other = a;
            }
        }
        // AND A FIELD OR A SLOT IS A MEMORY OPERAND - G-34, with the one
        // condition a register operand does not need: the other side runs
        // first and must not be able to change what is at that address. See
        // [`Gen::no_effects`].
        if direct.is_none() && !needs_reg {
            if self.no_effects(a) {
                if let Some(o) = self.memory_operand(b, f, wide) {
                    direct = Some(o);
                    other = b;
                }
            }
            // AND A SLOT THE OTHER SIDE CANNOT REACH EVEN THROUGH A CALL -
            // G-34. `n + len(p)` used to push `n`, call, and pop it back; the
            // slot is an operand because nothing holds its address. See
            // [`Gen::slot_operand`].
            if direct.is_none() {
                if let Some(o) = self.slot_operand(b, a, f, wide) {
                    direct = Some(o);
                    other = b;
                }
            }
            if direct.is_none() && commutes {
                if let Some(o) = self.slot_operand(a, b, f, wide) {
                    direct = Some(o);
                    other = a;
                }
            }
            if direct.is_none() && commutes && self.no_effects(b) {
                if let Some(o) = self.memory_operand(a, f, wide) {
                    direct = Some(o);
                    other = a;
                }
            }
        }
        let di = match &direct {
            Some(o) if !needs_reg => {
                self.expr(if std::ptr::eq(other, b) { a } else { b }, f)?;
                o.as_str()
            }
            Some(o) => {
                self.expr(a, f)?;
                let m = format!("mov {o}, {}", if wide { "%rdi" } else { "%edi" });
                self.emit(&m);
                di
            }
            None => {
                // THE RIGHT-HAND SIDE IN A REGISTER RATHER THAN ON THE STACK -
                // G-34, and this is what is left of the expression stack once
                // the operands the machine can name are named. The pair was
                // `push %rax` then `pop %rdi` around the left side's
                // evaluation: two instructions and a round trip through
                // memory to keep one value alive. One `mov` does it when
                // there is a register nothing between here and the operation
                // can touch.
                //
                // %r11 AND NOT A CALLEE-SAVED ONE. %r11 is caller-saved and
                // is not an argument register, so it costs no prologue and no
                // CFI - and `promote` has already spent every callee-saved
                // register it could on locals, which is a whole function's
                // worth of value against one expression's.
                //
                // THE CONDITION IS THAT THE LEFT SIDE CANNOT OBSERVE OR
                // DISTURB ANYTHING, which [`Gen::no_effects`] already
                // decides for the memory-operand fold above. It excludes
                // every shape that writes %r11 or loses it: a CALL destroys
                // it, `PostIncDec` uses it as its own temporary, and a
                // statement expression can contain either. So the predicate
                // is not "no side effects" for its own sake here - it is the
                // list of things that would take this register away.
                //
                // AND A SECOND PATH THAT PARKED THE RIGHT SIDE IN %r11
                // BEFORE THE LEFT SIDE RAN WAS WRONG AND IS GONE - measured
                // 2026-12-06, and it is worth the space to say why, because
                // the argument for it reads convincingly. It was guarded by
                // [`Gen::no_effects`] on the left side, on the grounds that
                // the predicate "excludes every shape that writes %r11 or
                // loses it". IT DOES NOT. A WIDE BIT-FIELD READ WRITES %r11
                // AND HAS NO SIDE EFFECTS: a mask too big for an immediate is
                // loaded into %r11 and then `and`ed, which is this file
                // reaching for the same scratch from two directions.
                // `bitfield_wide` in `check.sh` - a 40-bit field - returned
                // the MASK where it should have returned the value, because
                // `add %r11d, %eax` added what the mask load had left there.
                // The path was measured at SEVENTEEN instructions on libuv's
                // `fs.c`, so what it bought was nothing and what it cost was
                // a silently wrong program. The lesson is the predicate:
                // "has no side effects" is not "does not touch this
                // register", and writing the second as the first is how an
                // allocator with no liveness goes wrong.
                //
                // THE THREE OPERATIONS THAT NAME %rdi THEMSELVES ARE OUT.
                // `idiv` and the shifts are in `needs_reg` and reach this arm
                // with their operand expected in %rdi - `shl` copies it to
                // %cl by name - so handing them %r11 would shift by whatever
                // %rdi held.
                // THE LEFT SIDE FIRST, AND THE RIGHT SIDE IN ONE INSTRUCTION
                // AFTER IT - G-34, and this is the half that reaches the
                // expressions a call is in.
                //
                // The memory-operand fold above needs `no_effects(a)`,
                // because its operand is read by the operation itself and so
                // after the left side has run. This needs nothing of the
                // kind, and that is not a relaxation - it is the same
                // argument the standard makes twice. If the left side's
                // effect is a CALL, C11 6.5.2.2p10 makes the call and this
                // read indeterminately sequenced: one runs entirely before
                // the other and which is unspecified, so after is a legal
                // choice. If its effect is a STORE to the object being read
                // here, the two are UNSEQUENCED, which 6.5p2 makes undefined
                // outright - `(x = 1) + x` is not a program with two
                // possible answers. Either way the order is ours to pick.
                //
                // AND NOTHING IS KEPT ALIVE ACROSS ANYTHING, which is the
                // whole of why this one is sound where the parking path was
                // not: the register is written AFTER the left side has
                // finished and is read by the very next instruction, so there
                // is no window for anything to take it.
                let late = if needs_reg { None } else { self.value_into(b, f, "%r11", "%r11d", Some(if wide { 8 } else { 4 })) };
                if let Some(ins) = late {
                    self.expr(a, f)?;
                    self.emit(&ins);
                    if wide {
                        "%r11"
                    } else {
                        "%r11d"
                    }
                } else {
                    self.expr(b, f)?;
                    self.push();
                    self.expr(a, f)?;
                    self.pop("%rdi");
                    di
                }
            }
        };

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

    /// AN ARGUMENT THE MACHINE CAN PUT STRAIGHT IN ITS REGISTER - G-34.
    ///
    /// Every argument used to be evaluated into %rax, pushed, and popped back
    /// into its register once they were all on the stack - three instructions
    /// for `memcpy(dst, src, 8)`'s `8`, where `mov $8, %rdx` is the whole of
    /// it. libuv's `fs.c` had about 430 of those round trips.
    ///
    /// WHY THE PUSH IS THERE AT ALL, and why this does not remove it: the
    /// next argument's own evaluation may contain a call, and a call destroys
    /// every argument register. So an argument can only go straight to its
    /// register if it is emitted AFTER every other argument is already done -
    /// which is what the caller does with what this returns - and only if
    /// putting it there is ONE instruction that touches nothing else.
    ///
    /// AND THE ORDER THAT MOVES IS A LEGAL ORDER. C11 6.5.2.2p10 makes every
    /// evaluation in the calling function indeterminately sequenced with
    /// respect to the body of a called one: one runs entirely before the
    /// other and WHICH is unspecified. So reading a frame slot after a
    /// sibling argument's call rather than before it is a choice the standard
    /// leaves open, not a race - and a constant or an address has no reading
    /// to reorder in the first place.
    ///
    /// THE WIDENING HAS TO MATCH [`Gen::load_from`] EXACTLY, for the reason
    /// that function gives: a `signed char` argument read into a register one
    /// way here and another way there would be two different numbers.
    fn arg_direct(&self, e: &Expr, f: &Fn, k: usize) -> Option<String> {
        self.value_into(e, f, ARGS64[k], ARGS32[k], None)
    }

    /// ONE INSTRUCTION THAT PUTS AN EXPRESSION'S VALUE IN A NAMED REGISTER,
    /// or `None` - G-34. `arg_direct` and the operand fold in
    /// [`Gen::binary`] are the same question asked about two different
    /// destinations, so they are one function.
    ///
    /// `want` is the WIDTH THE CALLER WILL USE the register at, when the
    /// caller has one: an operand of a 64-bit operation has to be 64 bits
    /// wide, and a value of another width would need a second instruction to
    /// extend it - which is not this function's contract. `None` means the
    /// caller takes the value at its own type's width, widened exactly as
    /// [`Gen::load_from`] widens it, which is what an argument wants.
    ///
    /// EVERY SHAPE HERE IS ONE THE MACHINE CAN REACH WITHOUT A TEMPORARY: a
    /// literal, a literal a conversion has been folded into, the address of
    /// something with a name, and a read of a place `direct_place` can name.
    /// Nothing here calls, stores, or touches a register other than the
    /// destination.
    fn value_into(
        &self,
        e: &Expr,
        f: &Fn,
        dst64: &str,
        dst32: &str,
        want: Option<u64>,
    ) -> Option<String> {
        if self.types.is_float(e.ty) || matches!(self.types.kind(e.ty), TyKind::Record(_)) {
            return None;
        }
        if let ExprKind::Int(v) = e.kind {
            return Some(format!("mov ${v}, {dst64}"));
        }
        if let ExprKind::Cast(inner) = &e.kind {
            let v = self.const_cast(inner, e.ty)?;
            return Some(format!("mov ${v}, {dst64}"));
        }
        // AN ADDRESS IS EIGHT BYTES and nothing else, so a caller that is
        // going to read the register as 32 bits is asking for half a pointer.
        let address = matches!(
            &e.kind,
            ExprKind::Addr(_) | ExprKind::Local(_) | ExprKind::Global(_)
        );
        if address && want == Some(4) {
            return None;
        }
        if let ExprKind::Addr(inner) = &e.kind {
            return self.addr_text(inner, f, dst64);
        }
        // A place used as a VALUE is an array or a function, whose value is
        // its address - which is the one case `expr` sends to `addr`.
        if matches!(e.kind, ExprKind::Local(_) | ExprKind::Global(_)) {
            return self.addr_text(e, f, dst64);
        }
        let ExprKind::Load(inner) = &e.kind else { return None };
        if matches!(self.types.kind(e.ty), TyKind::Array(..) | TyKind::Func(_)) {
            return None;
        }
        let sz = self.types.size_of(e.ty);
        if let Some(w) = want {
            if sz != w {
                return None;
            }
        }
        let signed = self.types.is_signed(e.ty);
        if let ExprKind::Local(i) = inner.kind {
            if let Some(r) = f.regs[i] {
                return Some(match (sz, signed) {
                    (1, true) => format!("movsbl {}, {dst32}", SAVED8[r]),
                    (1, false) => format!("movzbl {}, {dst32}", SAVED8[r]),
                    (2, true) => format!("movswl {}, {dst32}", SAVED16[r]),
                    (2, false) => format!("movzwl {}, {dst32}", SAVED16[r]),
                    (4, _) => format!("mov {}, {dst32}", SAVED32[r]),
                    _ => format!("mov {}, {dst64}", SAVED64[r]),
                });
            }
        }
        let at = self.direct_place(inner, f)?;
        let place = Self::place_text(at);
        Some(match (sz, signed) {
            (1, true) => format!("movsbl {place}, {dst32}"),
            (1, false) => format!("movzbl {place}, {dst32}"),
            (2, true) => format!("movswl {place}, {dst32}"),
            (2, false) => format!("movzwl {place}, {dst32}"),
            (4, _) => format!("movl {place}, {dst32}"),
            _ => format!("mov {place}, {dst64}"),
        })
    }

    /// The ONE instruction that puts the address of a named place in a
    /// register, or `None` where [`Gen::addr`] would need more than one. The
    /// two forms a global can take are that function's, not a simplification
    /// of them: a symbol this unit does not define is not at a link-time
    /// offset and has to come through the GOT.
    fn addr_text(&self, e: &Expr, f: &Fn, reg: &str) -> Option<String> {
        match &e.kind {
            ExprKind::Local(i) => {
                // A promoted local has NO address - `addr` answers that with a
                // refusal naming this compiler's own bug, and this must not
                // answer it with a frame slot nothing writes to. A VLA's
                // address is a load rather than an offset.
                if f.regs[*i].is_some() || f.locals[*i].vla_size.is_some() {
                    return None;
                }
                Some(format!("lea {}(%rbp), {reg}", f.offsets[*i]))
            }
            ExprKind::Global(name) => Some(if self.defined.contains(name) {
                format!("lea {name}(%rip), {reg}")
            } else {
                format!("mov {name}@GOTPCREL(%rip), {reg}")
            }),
            _ => None,
        }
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
        // WHICH ARGUMENTS NEED NO STACK AT ALL - G-34. Decided before any of
        // them is emitted, so that the ones that do need the stack are still
        // pushed in the same right-to-left order they always were.
        let mut straight: Vec<(usize, String)> = Vec::new();
        for i in 0..args.len() {
            let Slot::Int(k) = &plan[i] else { continue };
            if let Some(ins) = self.arg_direct(&args[i], f, *k) {
                straight.push((i, ins));
            }
        }
        // AND THE LAST ONE PUSHED IS THE FIRST ONE POPPED - G-34, so for that
        // one the stack is a round trip with nothing in between. The pushes
        // run right to left and the pops left to right, which means the
        // LEFTMOST register argument is pushed last and popped first: `push
        // %rax` then `pop %rdi`, two instructions where `mov %rax, %rdi` is
        // the whole of it. 152 of them in libuv's `fs.c`.
        //
        // NOT WHEN A HIDDEN RETURN POINTER COMES BETWEEN THEM. `addr` for the
        // destination is emitted after the last push and before the first
        // pop, and it is code - so the two are no longer adjacent and the
        // value has to be on the stack.
        //
        // ONLY AN INTEGER SLOT. A float goes through `pushf`, and a struct's
        // eightbytes are several pushes whose first pop is not the last of
        // them.
        let mut moved = None;
        if !(sret && dest.is_some()) {
            for i in 0..args.len() {
                if straight.iter().any(|(j, _)| *j == i) {
                    continue;
                }
                if matches!(&plan[i], Slot::Stack(..)) {
                    continue;
                }
                if matches!(&plan[i], Slot::Int(_)) {
                    moved = Some(i);
                }
                break;
            }
        }
        for i in (0..args.len()).rev() {
            if straight.iter().any(|(j, _)| *j == i) || moved == Some(i) {
                continue;
            }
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
        // The one argument that needs no stack because its pop was the next
        // instruction - G-34. Emitted exactly where its push was, so every
        // other argument's evaluation is in the same order it always was.
        if let Some(i) = moved {
            let Slot::Int(k) = &plan[i] else {
                return Err(err(e.loc, "an argument chosen for the register path is not in one"));
            };
            let k = *k;
            self.expr(&args[i], f)?;
            let m = format!("mov %rax, {}", ARGS64[k]);
            self.emit(&m);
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
            if straight.iter().any(|(j, _)| *j == i) || moved == Some(i) {
                continue;
            }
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
        // AND THE REST STRAIGHT INTO THEIR REGISTERS, LAST - G-34. After
        // every other argument is in place, so nothing left to evaluate can
        // clobber one; each instruction writes its own argument register and
        // reads only %rbp, %rip or a callee-saved register, so they cannot
        // clobber each other either.
        for (_, ins) in &straight {
            self.emit(ins);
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
        //
        // AND A CALLEE THAT CANNOT BE VARIADIC DOES NOT READ IT - G-34. This
        // used to be emitted before every call: 354 instructions in libuv's
        // `fs.c` against the control compiler's 5, one per call, every one of
        // them setting a register nothing goes on to read. The rule is the
        // ABI's and it is exact rather than a guess: %al is part of the
        // variadic calling convention, so a callee whose prototype is KNOWN
        // and says it takes a fixed number of arguments never looks at it.
        //
        // `has_proto` IS THE OTHER HALF OF THE CONDITION AND NOT AN EXTRA.
        // `int f();` in C is a function with an unspecified parameter list,
        // which `FuncTy::has_proto` keeps apart from `int f(void);` for
        // exactly this kind of question - and a call to one of those may
        // reach a definition that is variadic, so %al still has to be right.
        let known_fixed = self
            .types
            .target(callee.ty)
            .and_then(|t| self.types.as_func(t))
            .or_else(|| self.types.as_func(callee.ty))
            .map(|ft| ft.has_proto && !ft.variadic)
            .unwrap_or(false);
        if !known_fixed {
            let s = format!("mov ${nf}, %al");
            self.emit(&s);
        }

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

/// Does this assembly text name `label`, as a whole symbol - G-34.
///
/// A plain `contains` would find `.Lstr1` inside `.Lstr10` and keep a string
/// nothing reads - or worse, keep a label alive because a longer name happens
/// to start with it. The test is for a character that could CONTINUE an
/// identifier on either side, which is the same rule the assembler's own
/// lexer uses to decide where a symbol ends.
fn mentions(text: &str, label: &str) -> bool {
    fn cont(c: u8) -> bool {
        c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'$')
    }
    let b = text.as_bytes();
    let mut from = 0;
    while let Some(i) = text[from..].find(label) {
        let s = from + i;
        let e = s + label.len();
        if (s == 0 || !cont(b[s - 1])) && (e >= b.len() || !cont(b[e])) {
            return true;
        }
        from = s + 1;
    }
    false
}

/// The name a line defines, when the line is NOTHING BUT a label.
///
/// A leading space means an instruction or a directive, so the test for one
/// is the first character and not the last: `  jmp .Lx` ends in no colon but
/// `  .size f, .-f` could, and neither defines anything.
fn is_label_def(l: &str) -> Option<&str> {
    let t = l.trim_end();
    if t.starts_with(|c: char| c.is_whitespace()) {
        return None;
    }
    let name = t.strip_suffix(':')?;
    if name.is_empty() || name.contains(char::is_whitespace) {
        return None;
    }
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$' | '@'))
        .then_some(name)
}

/// Does this line place BYTES rather than code? The directives that do, by
/// name: a label in front of one of them owns what it writes.
fn is_data_directive(l: &str) -> bool {
    const DATA: [&str; 16] = [
        ".byte", ".word", ".short", ".long", ".int", ".quad", ".zero", ".space", ".fill",
        ".ascii", ".asciz", ".string", ".align", ".p2align", ".uleb128", ".sleb128",
    ];
    let t = l.trim_start();
    DATA.iter().any(|d| t == *d || t.starts_with(&format!("{d} ")))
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
    /// WHICH OF THE FIVE CALLEE-SAVED REGISTERS EACH LOCAL LIVES IN, or
    /// `None` for one that lives in the frame. See `promote`, which is G-17.
    regs: &'a [Option<usize>],
    /// WHICH LOCALS THE FUNCTION NEVER TAKES THE ADDRESS OF - G-29.
    ///
    /// Computed once per function rather than per loop, and empty when `-O`
    /// asked for nothing, because the only reader is the vectoriser. See
    /// `cc::vector::unaddressed` for why a vector loop may not rest on a
    /// local something could hold a pointer to.
    unaddr: &'a [bool],
    /// HOW FAR THE CFA IS ABOVE %rbp: 16 when the prologue is just
    /// `push %rbp`, and eight more for each register saved before it.
    ///
    /// EVERYTHING ABOVE %rbp MOVES WITH IT. The caller's
    /// stack arguments sit just past the return address, and the frame
    /// pointer is now that much further below them - so the arguments that
    /// did not fit in registers, and the `overflow_arg_area` a `va_list`
    /// points at, are both at `16 + 8 * saved` rather than at a constant 16.
    /// Getting this wrong is not a crash: the callee reads the word next to
    /// the one it wanted and the program returns a plausible wrong number,
    /// which is what fifteen cases of `check.sh` caught.
    cfa: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cc::ast::{Field, Types};

    /// Compile one source through the driver and hand back the assembly - the
    /// same route `peephole`'s own shape test uses, and for the same reason:
    /// a test that built a `Unit` by hand would assert about a shape the
    /// front end might never produce.
    fn asm_of(name: &str, source: &str, flags: &[&str]) -> String {
        let dir = std::env::temp_dir().join(format!("librarian-harden-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = dir.join("t.c");
        let out = dir.join("t.s");
        std::fs::write(&c, source).unwrap();
        let mut args: Vec<String> = vec!["-S".to_string()];
        args.extend(flags.iter().map(|f| f.to_string()));
        args.push(c.display().to_string());
        args.push("-o".to_string());
        args.push(out.display().to_string());
        crate::cc::driver::run(&args).expect("our compiler should accept this");
        let asm = std::fs::read_to_string(&out).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        asm
    }

    const OVERFLOWS: &str =
        "int f(void) { char b[8]; for (int i = 0; i < 9; i++) { b[i] = (char)i; } return b[7]; }
";

    /// G-38. WITHOUT THE FLAGS NOTHING IS ADDED, which is the half of this
    /// that a test can forget: hardening that cannot be turned off is a cost
    /// every program pays, and the row was about a flag that did nothing
    /// rather than about a compiler that always hardens.
    #[test]
    fn no_hardening_flag_means_no_guard_and_no_red_zone() {
        let asm = asm_of("off", OVERFLOWS, &[]);
        assert!(!asm.contains("%fs:40"), "a guard was read with no flag asking for one:
{asm}");
        assert!(
            !asm.contains("__stack_chk_fail"),
            "a guard check was emitted with no flag asking for one:
{asm}"
        );
        assert!(
            !asm.contains(".Lhardmsg"),
            "a red zone report was emitted with no flag asking for one:
{asm}"
        );
    }

    /// G-38. The guard is read from `%fs:40`, stored, read back and compared,
    /// and the failure path calls libc's own `__stack_chk_fail` - which is
    /// the symbol `nm` is asked for and the reason this is that call and not
    /// a message of ours.
    #[test]
    fn the_stack_protector_reads_the_guard_and_calls_the_libc_handler() {
        let asm = asm_of("guard", OVERFLOWS, &["-fstack-protector-all"]);
        assert_eq!(
            asm.matches("%fs:40").count(),
            2,
            "the guard is read twice - once into the frame and once to compare:
{asm}"
        );
        assert!(asm.contains("call __stack_chk_fail"), "no handler call:
{asm}");
        // THE GUARD IS AT THE TOP OF THE FRAME. Every other slot is below it,
        // so an overflow out of any local reaches it before the saved
        // registers. gcc puts it at -8(%rbp) too.
        assert!(
            asm.contains("mov %r11, -8(%rbp)"),
            "the guard is not the first slot in the frame:
{asm}"
        );
    }

    /// G-38. A red zone above the array, filled on the way in and checked on
    /// the way out, and the report names what found it.
    #[test]
    fn the_address_sanitizer_flag_puts_a_red_zone_above_an_array() {
        let asm = asm_of("asan", OVERFLOWS, &["-fsanitize=address"]);
        let word = redzone_word();
        let fill = format!("movl ${word}, ");
        assert_eq!(
            asm.matches(&fill).count(),
            (REDZONE / 4) as usize,
            "the red zone is not filled in four-byte pieces:
{asm}"
        );
        let check = format!("cmpl ${word}, ");
        assert_eq!(
            asm.matches(&check).count(),
            (REDZONE / 4) as usize,
            "the red zone is not checked piece for piece:
{asm}"
        );
        assert!(asm.contains("call write"), "the report does not reach a file descriptor:
{asm}");
        assert!(asm.contains("call abort"), "the report does not stop the program:
{asm}");
        assert!(asm.contains(".Lhardmsg:"), "the message is not in the object:
{asm}");
        // AND IT IS ABOVE THE ARRAY AND NOT BELOW IT. This frame grows
        // downward, so a write past the end of an array goes UP: a red zone
        // at a more negative offset than the array would never be touched.
        let zone: i64 = asm
            .lines()
            .find_map(|l| l.trim().strip_prefix(&fill)?.strip_suffix("(%rbp)")?.parse().ok())
            .expect("a fill of the red zone");
        assert!(zone > -24, "the red zone is below the array rather than above it: {zone}");
    }

    /// G-38. A function with no array gets no red zone, because an overflow
    /// is a write past a length and a scalar has none to pass.
    #[test]
    fn a_function_with_no_array_gets_no_red_zone() {
        let asm = asm_of("scalar", "int f(int a) { int b = a + 1; return b; }
", &["-fsanitize=address"]);
        assert!(
            !asm.contains(".Lhardmsg"),
            "a scalar frame was given a red zone:
{asm}"
        );
    }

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
