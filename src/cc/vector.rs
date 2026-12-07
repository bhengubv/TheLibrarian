//! The loop vectoriser's recogniser - G-29 of the gap register.
//!
//! WHY THIS IS A FILE OF ITS OWN AND NOT A METHOD ON `Gen`. Deciding whether
//! a loop may be vectorised is a question about the tree and the types, and
//! nothing about x86: it needs no output string, no label counter and no
//! frame layout. Separating it means the decision can be tested by asking it
//! rather than by reading assembly for a pattern, which is the mistake G-29's
//! own probe used to make - `%xmm` appeared in scalar double code and the row
//! would have gone green with nothing vectorised at all.
//!
//! WHAT IT RECOGNISES, exactly, and the shape is narrow on purpose:
//!
//! ```c
//! for (i = <anything>; i < n; i++) a[i] = b[i] <op> c[i];
//! ```
//!
//! one statement, unit stride, the same induction variable subscripting
//! every array, the element type four or eight bytes, and `<op>` one the
//! processor has a packed form of. `a[i] += b[i]` is this shape, because the
//! parser writes a compound assignment as `a[i] = a[i] + b[i]`. Either
//! operand may be a constant instead of an array, which is broadcast to
//! every lane. A plain copy, `a[i] = b[i]`, is the shape with no operator.
//!
//! WHAT IT DOES NOT RECOGNISE, and each of these is a decision rather than an
//! oversight:
//!
//! - **One and two-byte elements.** `char` and `short` arithmetic in C
//!   promotes to `int` and truncates on the store, so the tree for
//!   `c[i] += d[i]` is a cast around a cast around an `int` addition.
//!   `paddb` computes exactly that, for `+`, `-`, `&`, `|` and `^` - but
//!   proving it from the cast chain is a different argument from the one
//!   below, and an argument I have not made is not an argument.
//! - **Integer multiply and divide.** There is no packed 32-bit multiply
//!   before SSE4.1 and no packed integer divide at any level.
//! - **Reductions.** `s += a[i]` accumulates across lanes, which needs a
//!   horizontal add at the end and a different safety argument.
//! - **Anything but unit stride**, anything with a second statement, and any
//!   loop whose body could branch, call or return.
//!
//! THE SAFETY ARGUMENT, which is the whole of why this is sound. Four lanes
//! at a time give the same answer as one at a time exactly when no lane's
//! store is read by a later lane's load. `a` and `b` are pointers this
//! compiler knows nothing about - `const` on `b` says the function does not
//! write through it and says NOTHING about whether it aliases `a` - so the
//! question cannot be settled here. It is settled at RUN TIME, by the code
//! `cc::x86` emits around the vector loop: the two spans are the same length
//! and start at the same offset, so they are disjoint exactly when the
//! distance between the base pointers is at least the span, and a single
//! unsigned compare decides it. When they are not disjoint the vector loop is
//! stepped over and the ordinary scalar loop runs the whole range. The one
//! case needing no check is a source that is the SAME pointer local as the
//! destination, where the spans are not merely disjoint but identical and
//! every lane reads only its own element.
//!
//! The counter is left where the vector loop stopped, and the scalar loop -
//! generated exactly as it would have been - finishes the remainder. That is
//! why there is no epilogue to get wrong, and why a loop whose trip count is
//! not a multiple of the lane count needs no special case.

use super::ast::{BinOp, Expr, ExprKind, Function, Local, Stmt, TyKind, TypeId, Types};

/// What one lane computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// `a[i] = b[i]`, with no operator at all.
    Copy,
    Add,
    Sub,
    Mul,
    Div,
    And,
    Or,
    Xor,
}

/// WHERE AN ARRAY'S ELEMENTS ARE, and there are two answers rather than one.
///
/// THE DIFFERENCE IS NOT COSMETIC: it decides whether the disjointness check
/// has to exist. A pointer's value is read out of a local once and nothing
/// here knows where it points, so two pointers may be the same address. Two
/// DIFFERENT array locals are two different objects, and no conforming
/// program can make one overlap the other - so that pair needs no check at
/// all, and the vector loop runs unconditionally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    /// A pointer held in a local, read once into a register.
    Ptr(usize),
    /// An array local, whose address is a fixed offset in the frame.
    Array(usize),
}

impl Base {
    pub fn local(self) -> usize {
        match self {
            Base::Ptr(i) | Base::Array(i) => i,
        }
    }
}

/// One operand of the lane expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// `p[i]`.
    Elem(Base),
    /// A constant, as the element's own bytes, to be broadcast to every lane.
    Imm(Vec<u8>),
}

/// What the loop compares the counter against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Local(usize),
    Const(i64),
}

/// A loop that may be vectorised, and everything the emitter needs to do it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vectorised {
    /// The induction variable, by local index. Four bytes, signed.
    pub iv: usize,
    pub bound: Bound,
    /// Where the stores go.
    pub dst: Base,
    pub op: Op,
    pub lhs: Source,
    /// `None` only for [`Op::Copy`].
    pub rhs: Option<Source>,
    /// The element size in bytes: 4 or 8.
    pub elem: u8,
    pub float: bool,
    /// Sixteen divided by the element size.
    pub lanes: u8,
}

impl Vectorised {
    /// The packed mnemonic this loop's operation needs, or `None` when the
    /// processor has no packed form of it at this width.
    ///
    /// THE INTEGER AND FLOAT TABLES ARE NOT THE SAME TABLE and the gaps are
    /// in different places: there is a packed float divide and no packed
    /// integer one, and the bitwise three have no float form because a float
    /// `&` is not an operation C has.
    pub fn mnemonic(&self) -> Option<&'static str> {
        Some(match (self.op, self.float, self.elem) {
            (Op::Copy, _, _) => return None,
            (Op::Add, false, 4) => "paddd",
            (Op::Add, false, 8) => "paddq",
            (Op::Sub, false, 4) => "psubd",
            (Op::Sub, false, 8) => "psubq",
            (Op::And, false, _) => "pand",
            (Op::Or, false, _) => "por",
            (Op::Xor, false, _) => "pxor",
            (Op::Add, true, 4) => "addps",
            (Op::Add, true, 8) => "addpd",
            (Op::Sub, true, 4) => "subps",
            (Op::Sub, true, 8) => "subpd",
            (Op::Mul, true, 4) => "mulps",
            (Op::Mul, true, 8) => "mulpd",
            (Op::Div, true, 4) => "divps",
            (Op::Div, true, 8) => "divpd",
            _ => return None,
        })
    }

    /// The pointer locals this loop reads, each with whether the runtime
    /// disjointness check has to cover it.
    ///
    /// A SOURCE THAT IS THE DESTINATION NEEDS NO CHECK, because `a[i] +=
    /// b[i]` reads and writes the same element in the same lane and the two
    /// spans are identical rather than overlapping. Checking it anyway would
    /// mean `+=` never vectorised - the check would always fail, the loop
    /// would always be stepped over, and the row would close on a vector
    /// instruction nothing ever executes.
    pub fn reads(&self) -> Vec<(Base, bool)> {
        let mut out: Vec<(Base, bool)> = Vec::new();
        for s in [Some(&self.lhs), self.rhs.as_ref()].into_iter().flatten() {
            if let Source::Elem(b) = s {
                if out.iter().any(|(q, _)| q == b) {
                    continue;
                }
                // TWO DIFFERENT ARRAY LOCALS ARE TWO DIFFERENT OBJECTS and
                // nothing can make them overlap, so that pair is settled here
                // rather than at run time. Everything else is a pointer whose
                // value this file does not know.
                let needed = match (self.dst, *b) {
                    (d, s) if d == s => false,
                    (Base::Array(_), Base::Array(_)) => false,
                    _ => true,
                };
                out.push((*b, needed));
            }
        }
        out
    }

    /// Every local this loop's decision rests on. Each of them must be a
    /// local whose address the function never takes - see [`unaddressed`].
    /// Every local whose VALUE this loop reads once and then relies on, and
    /// so every local whose address the function must never have taken.
    ///
    /// AN ARRAY BASE IS NOT ONE OF THEM, which is why this is not simply
    /// every local the loop mentions. An array's address is a fixed offset
    /// from the frame pointer rather than a value read out of a slot, so
    /// there is nothing a store could overwrite to make it wrong - and an
    /// array local is ALWAYS addressed, because the decay from `int a[8]` to
    /// `int *` is the `&` this walk looks for. Demanding it be unaddressed
    /// would refuse every local array there is.
    pub fn locals(&self) -> Vec<usize> {
        let mut out = vec![self.iv];
        if let Base::Ptr(p) = self.dst {
            out.push(p);
        }
        if let Bound::Local(n) = self.bound {
            out.push(n);
        }
        for (b, _) in self.reads() {
            if let Base::Ptr(p) = b {
                out.push(p);
            }
        }
        out
    }
}

/// Which locals the function never takes the address of.
///
/// WHY THE VECTORISER NEEDS THIS AT ALL, and it is not an abundance of
/// caution. The vector loop reads the counter, the bound and the base
/// pointers ONCE, into registers, and then stores through one of those
/// pointers. If the program had taken the address of the counter and handed
/// it to something that made `a` point at it, the store would overwrite the
/// counter - and the scalar loop, which re-reads it from its slot every
/// iteration, would not agree. A conforming program can only get a pointer to
/// a local by writing `&`, so this walk is the whole of the question.
///
/// It is `cc::x86::mark`'s question with a narrower answer: that one asks
/// whether a local can live in a register for a whole function, which is
/// false for several reasons besides being addressed.
pub fn unaddressed(f: &Function) -> Vec<bool> {
    let mut ok = vec![true; f.locals.len()];
    // A `volatile` LOCAL IS TREATED AS IF ITS ADDRESS HAD BEEN TAKEN, which
    // is not a trick: both facts say the same thing to every caller of this
    // walk - the object lives in memory and each access in the program is an
    // access to that memory. Holding one in a register (which is what the
    // promoter does with the `true`s here) is the plainest way to get
    // `volatile` wrong, and it is what this compiler did until 2026-12-06,
    // because `cc::parse` dropped the qualifier before codegen could ask.
    for (i, l) in f.locals.iter().enumerate() {
        if l.is_volatile {
            ok[i] = false;
        }
    }
    for s in &f.body {
        walk(s, &mut ok);
    }
    ok
}

fn walk(s: &Stmt, ok: &mut [bool]) {
    match s {
        Stmt::Expr(e) | Stmt::Return(Some(e)) => addr(e, ok),
        Stmt::Return(None) => {}
        Stmt::Block(b) => b.iter().for_each(|s| walk(s, ok)),
        Stmt::If(c, a, b) => {
            addr(c, ok);
            walk(a, ok);
            if let Some(b) = b {
                walk(b, ok);
            }
        }
        Stmt::While(c, b) => {
            addr(c, ok);
            walk(b, ok);
        }
        Stmt::DoWhile(b, c) => {
            walk(b, ok);
            addr(c, ok);
        }
        Stmt::For(i, c, p, b) => {
            if let Some(i) = i {
                walk(i, ok);
            }
            if let Some(c) = c {
                addr(c, ok);
            }
            if let Some(p) = p {
                addr(p, ok);
            }
            walk(b, ok);
        }
        Stmt::Switch(c, b, _, _) => {
            addr(c, ok);
            walk(b, ok);
        }
        Stmt::Case(_, b) | Stmt::Default(_, b) | Stmt::Label(_, b) => walk(b, ok),
        // INLINE ASSEMBLY TAKES EVERY LOCAL IT NAMES. An `"m"` constraint is
        // an address by definition, and a template this file does not read
        // can do anything to it, so no local an `asm` mentions is safe here.
        Stmt::Asm(a) => {
            for o in a.outputs.iter().chain(a.inputs.iter()) {
                addr(&o.expr, ok);
                if let ExprKind::Local(i) = o.expr.kind {
                    ok[i] = false;
                }
            }
        }
        Stmt::Try(t) => {
            for s in &t.body {
                walk(s, ok);
            }
            for c in &t.catches {
                if let Some(i) = c.slot {
                    ok[i] = false;
                }
                for s in &c.body {
                    walk(s, ok);
                }
            }
        }
        Stmt::Throw(t) => {
            if let Some(e) = &t.value {
                addr(e, ok);
            }
        }
        // A BLOCK FILL AND A VARIABLE-LENGTH ALLOCATION ADDRESS THEIR LOCAL
        // directly, outside any expression: `Zero` writes a run of bytes
        // through its address and `Alloca` moves the stack pointer and stores
        // it. Neither is a local a vector loop may rest on.
        Stmt::Zero(i) | Stmt::Alloca(i) => ok[*i] = false,
        Stmt::Break(_) | Stmt::Continue(_) | Stmt::Goto(..) | Stmt::Nothing => {}
    }
}

fn addr(e: &Expr, ok: &mut [bool]) {
    if let ExprKind::Addr(a) = &e.kind {
        if let ExprKind::Local(i) = a.kind {
            ok[i] = false;
        }
    }
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) => {}
        ExprKind::Local(_) | ExprKind::Global(_) => {}
        ExprKind::Unary(_, a)
        | ExprKind::Deref(a)
        | ExprKind::Addr(a)
        | ExprKind::Member(a, _)
        | ExprKind::Cast(a)
        | ExprKind::Load(a)
        | ExprKind::PostIncDec(a, _)
        | ExprKind::VaStart(a)
        | ExprKind::VaArg(a) => addr(a, ok),
        ExprKind::Bin(_, a, b) | ExprKind::Comma(a, b) | ExprKind::Assign(a, b) => {
            addr(a, ok);
            addr(b, ok);
        }
        ExprKind::Cond(a, b, c) => {
            addr(a, ok);
            addr(b, ok);
            addr(c, ok);
        }
        ExprKind::Call(c, args) => {
            addr(c, ok);
            for a in args {
                addr(a, ok);
            }
        }
        ExprKind::StmtExpr(body, v) => {
            for s in body {
                walk(s, ok);
            }
            addr(v, ok);
        }
        ExprKind::Atomic(_, a, b, c) => {
            addr(a, ok);
            addr(b, ok);
            if let Some(c) = c {
                addr(c, ok);
            }
        }
    }
}

/// Look through a cast that only changes the width of an integer on its way
/// to being an index.
///
/// THIS IS THE ONLY PLACE A CAST IS LOOKED THROUGH, and it is a cast this
/// compiler inserted rather than one the program wrote: `a[i]` with `i` an
/// `int` becomes `*(a + (long)i * 4)`, and the `(long)` is the parser's. Any
/// other cast in the tree is left alone, because looking through one changes
/// what the operation means.
fn through_index_cast(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Cast(a) => a,
        _ => e,
    }
}

/// `Load(Local(i))`, or `None`.
fn load_local(e: &Expr) -> Option<usize> {
    match &e.kind {
        ExprKind::Load(a) => match a.kind {
            ExprKind::Local(i) => Some(i),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `e` is this loop's index expression scaled by `size`: the
/// induction variable, widened, times the element size.
fn is_scaled_index(e: &Expr, iv: usize, size: u64) -> bool {
    if size == 1 {
        return load_local(through_index_cast(e)) == Some(iv);
    }
    match &e.kind {
        ExprKind::Bin(BinOp::Mul, a, b) => {
            let k = match b.kind {
                ExprKind::Int(k) => k,
                _ => return false,
            };
            k as u64 == size && load_local(through_index_cast(a)) == Some(iv)
        }
        _ => false,
    }
}

/// The base of a subscript: a pointer in a local, or a local array.
///
/// A VARIABLE-LENGTH ARRAY IS REFUSED. Its local holds a POINTER and not the
/// array - the storage is taken off the stack where the declaration stands -
/// so `&a` is the address of that pointer rather than of the elements, and an
/// `lea` from the frame would give the wrong address with no diagnostic.
fn base_of(e: &Expr, locals: &[Local], types: &Types) -> Option<Base> {
    if let Some(p) = load_local(e) {
        return Some(Base::Ptr(p));
    }
    if let ExprKind::Addr(a) = &e.kind {
        if let ExprKind::Local(p) = a.kind {
            if locals[p].vla_size.is_none() && matches!(types.kind(locals[p].ty), TyKind::Array(..))
            {
                return Some(Base::Array(p));
            }
        }
    }
    None
}

/// `p[i]` as a PLACE: where the elements are, and the element type.
fn elem_place(
    e: &Expr,
    iv: usize,
    locals: &[Local],
    types: &Types,
) -> Option<(Base, TypeId)> {
    let ExprKind::Deref(sum) = &e.kind else {
        return None;
    };
    let ExprKind::Bin(BinOp::Add, base, idx) = &sum.kind else {
        return None;
    };
    let b = base_of(base, locals, types)?;
    let elem = types.target(base.ty)?;
    if !is_scaled_index(idx, iv, types.size_of(elem)) {
        return None;
    }
    Some((b, elem))
}

/// An element type this vectoriser will work on: four or eight bytes, and an
/// integer or a float rather than a struct, an array or a pointer.
///
/// A POINTER ELEMENT IS REFUSED DELIBERATELY. `p[i] = q[i]` over an array of
/// pointers is eight bytes a lane and `movdqu` would copy it correctly - but
/// the only operation on it would be `Copy`, and a pointer that moves through
/// a vector register is a pointer this compiler's relocation machinery has
/// not been asked about. The two bytes of generality are not worth the
/// question.
fn elem_shape(ty: TypeId, types: &Types) -> Option<(u8, bool)> {
    let size = types.size_of(ty);
    if !matches!(size, 4 | 8) {
        return None;
    }
    match types.kind(ty) {
        TyKind::Int(..) | TyKind::Enum(_) => Some((size as u8, false)),
        TyKind::Float(_) => Some((size as u8, true)),
        _ => None,
    }
}

/// A constant operand's bytes, in the element's own representation.
fn imm_bytes(e: &Expr, elem: u8, float: bool, types: &Types) -> Option<Vec<u8>> {
    if types.size_of(e.ty) != elem as u64 || types.is_float(e.ty) != float {
        return None;
    }
    match (&e.kind, float, elem) {
        (ExprKind::Int(v), false, 4) => Some((*v as i32).to_le_bytes().to_vec()),
        (ExprKind::Int(v), false, 8) => Some(v.to_le_bytes().to_vec()),
        (ExprKind::Float(v), true, 4) => Some((*v as f32).to_le_bytes().to_vec()),
        (ExprKind::Float(v), true, 8) => Some(v.to_le_bytes().to_vec()),
        _ => None,
    }
}

/// One operand of the lane expression: another array, or a constant.
fn source(
    e: &Expr,
    iv: usize,
    elem: u8,
    float: bool,
    locals: &[Local],
    types: &Types,
) -> Option<Source> {
    if let ExprKind::Load(place) = &e.kind {
        let (b, ety) = elem_place(place, iv, locals, types)?;
        if elem_shape(ety, types)? != (elem, float) {
            return None;
        }
        return Some(Source::Elem(b));
    }
    imm_bytes(e, elem, float, types).map(Source::Imm)
}

/// Unwrap a block that holds exactly one statement, however deeply.
fn only(s: &Stmt) -> &Stmt {
    match s {
        Stmt::Block(b) if b.len() == 1 => only(&b[0]),
        _ => s,
    }
}

/// Whether the step clause advances the counter by exactly one.
fn steps_by_one(e: &Expr, iv: usize) -> bool {
    match &e.kind {
        ExprKind::PostIncDec(a, 1) => matches!(a.kind, ExprKind::Local(i) if i == iv),
        ExprKind::Assign(a, b) => {
            if !matches!(a.kind, ExprKind::Local(i) if i == iv) {
                return false;
            }
            match &b.kind {
                ExprKind::Bin(BinOp::Add, l, r) => {
                    load_local(l) == Some(iv) && matches!(r.kind, ExprKind::Int(1))
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// Decide whether this `for` statement may be vectorised.
///
/// `init` IS NOT LOOKED AT. The vector loop reads the counter from wherever
/// the initialiser left it and the scalar loop carries on from wherever the
/// vector loop stopped, so a loop starting at 3 or at `k` vectorises the same
/// way one starting at 0 does - and a requirement that it start at zero would
/// be a requirement nothing needs.
pub fn recognise(
    cond: Option<&Expr>,
    step: Option<&Expr>,
    body: &Stmt,
    locals: &[Local],
    safe: &[bool],
    types: &Types,
) -> Option<Vectorised> {
    // ---- `i < n`, with `i` a plain four-byte signed counter
    let ExprKind::Bin(BinOp::Lt, l, r) = &cond?.kind else {
        return None;
    };
    let iv = load_local(l)?;
    if types.size_of(locals[iv].ty) != 4
        || !matches!(types.kind(locals[iv].ty), TyKind::Int(_, true))
    {
        return None;
    }
    // THE BOUND MUST BE THE SAME WIDTH AND SIGNEDNESS, because the vector
    // loop sign-extends both to 64 bits once and compares them there. An
    // `unsigned` bound against a signed counter is a comparison C does in
    // unsigned, and doing it signed would run the loop a different number of
    // times.
    if types.size_of(r.ty) != 4 || !matches!(types.kind(r.ty), TyKind::Int(_, true)) {
        return None;
    }
    let bound = match (load_local(r), &r.kind) {
        (Some(n), _) => Bound::Local(n),
        (None, ExprKind::Int(k)) => Bound::Const(*k),
        _ => return None,
    };

    // ---- `i++`
    if !steps_by_one(step?, iv) {
        return None;
    }

    // ---- one assignment, and nothing else
    let Stmt::Expr(e) = only(body) else {
        return None;
    };
    let ExprKind::Assign(place, value) = &e.kind else {
        return None;
    };
    let (dst, ety) = elem_place(place, iv, locals, types)?;
    let (elem, float) = elem_shape(ety, types)?;
    // THE WHOLE EXPRESSION'S TYPE MUST BE THE ELEMENT'S TYPE. A store that
    // converts - `int a[i] = d[i]` over doubles - is a conversion per lane
    // and not an operation any of these instructions performs, and this is
    // the one test that rules every such case out at once.
    if types.size_of(value.ty) != elem as u64 || types.is_float(value.ty) != float {
        return None;
    }

    let (op, lhs, rhs) = match &value.kind {
        ExprKind::Bin(b, l, r) => {
            let op = match b {
                BinOp::Add => Op::Add,
                BinOp::Sub => Op::Sub,
                BinOp::Mul => Op::Mul,
                BinOp::Div => Op::Div,
                BinOp::And => Op::And,
                BinOp::Or => Op::Or,
                BinOp::Xor => Op::Xor,
                _ => return None,
            };
            let lhs = source(l, iv, elem, float, locals, types)?;
            let rhs = source(r, iv, elem, float, locals, types)?;
            // TWO CONSTANTS IS NOT A LOOP WORTH VECTORISING and would also
            // be a store of a value that does not depend on `i` at all.
            if matches!(lhs, Source::Imm(_)) && matches!(rhs, Source::Imm(_)) {
                return None;
            }
            (op, lhs, Some(rhs))
        }
        ExprKind::Load(_) => (Op::Copy, source(value, iv, elem, float, locals, types)?, None),
        _ => return None,
    };
    if matches!(lhs, Source::Imm(_)) && matches!(op, Op::Copy) {
        return None;
    }

    let v = Vectorised {
        iv,
        bound,
        dst,
        op,
        lhs,
        rhs,
        elem,
        float,
        lanes: 16 / elem,
    };
    if v.op != Op::Copy && v.mnemonic().is_none() {
        return None;
    }
    // ---- and every local it rests on must be one nothing has addressed
    if v.locals().into_iter().any(|i| !safe[i]) {
        return None;
    }
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cc::ast::Unit;
    use crate::cc::lex::Sources;

    /// Ask the DECISION, not the assembly.
    ///
    /// This is the whole reason `recognise` is a function in a file of its
    /// own: a test that read the output for `paddd` would pass on a vector
    /// instruction that is emitted and jumped over, and would say nothing at
    /// all about the cases this file REFUSES. There are 23 cases in
    /// `src/cc/check.sh` that compile and run these shapes against the control
    /// compiler at both levels; these are the ones that ask whether the
    /// decision itself is the decision intended.
    fn decide(source: &str) -> Option<Vectorised> {
        let mut src = Sources::default();
        let f = src.add("t.c", source);
        // THE NEWLINES COME OUT, because `lex::tokenise` produces
        // preprocessing tokens - a directive ends at a newline - and the
        // parser never sees one. The driver's path strips them in the
        // preprocessor; this one has no preprocessor to strip them.
        let mut toks = crate::cc::lex::tokenise(f, source).expect("this should lex");
        toks.retain(|t| t.kind != crate::cc::lex::Kind::Newline);
        let (unit, types): (Unit, Types) =
            crate::cc::parse::parse(toks, &src, f).expect("this should parse");
        let func = unit.functions.first().expect("one function");
        let safe = unaddressed(func);
        // THE FIRST `for` AT ANY DEPTH, because a test source puts the loop
        // inside the function's body and sometimes inside a block.
        fn first<'a>(body: &'a [Stmt]) -> Option<&'a Stmt> {
            for s in body {
                match s {
                    Stmt::For(..) => return Some(s),
                    Stmt::Block(b) => {
                        if let Some(x) = first(b) {
                            return Some(x);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        let Some(Stmt::For(_, cond, step, body)) = first(&func.body) else {
            panic!("no `for` in the source");
        };
        recognise(cond.as_ref(), step.as_ref(), body, &func.locals, &safe, &types)
    }

    #[test]
    fn the_loop_every_vectoriser_is_measured_on_is_recognised() {
        let v = decide("void f(int *a, const int *b, int n) { for (int i = 0; i < n; i++) a[i] += b[i]; }\n")
            .expect("G-29's own loop must be recognised");
        assert_eq!(v.op, Op::Add);
        assert_eq!(v.elem, 4, "an int is four bytes");
        assert_eq!(v.lanes, 4, "sixteen bytes over four");
        assert_eq!(v.mnemonic(), Some("paddd"));
        // AND THE SOURCE THAT IS THE DESTINATION NEEDS NO CHECK. If this said
        // `true`, `+=` would compile to a vector loop that is always stepped
        // over, and every measurement of this row would be of the scalar
        // path - a pass on a vector instruction nothing executes.
        let reads = v.reads();
        assert_eq!(reads.len(), 2, "a[i] and b[i]");
        assert!(!reads[0].1, "a[i] is the destination's own span");
        assert!(reads[1].1, "b[i] is a pointer that may alias");
    }

    #[test]
    fn two_different_local_arrays_need_no_runtime_check() {
        let v = decide(
            "int f(int n) { int a[32]; int b[32]; for (int i = 0; i < n; i++) a[i] += b[i]; return a[0]; }\n",
        )
        .expect("local arrays must be recognised");
        assert!(matches!(v.dst, Base::Array(_)));
        let reads = v.reads();
        assert!(
            reads.iter().all(|(_, needed)| !needed),
            "two different objects cannot overlap, so neither pair needs a run-time test"
        );
    }

    #[test]
    fn the_widths_and_the_operations_pick_the_right_instruction() {
        for (source, want) in [
            ("void f(long *a, const long *b, int n) { for (int i = 0; i < n; i++) a[i] += b[i]; }", "paddq"),
            ("void f(long *a, const long *b, int n) { for (int i = 0; i < n; i++) a[i] -= b[i]; }", "psubq"),
            ("void f(int *a, const int *b, int n) { for (int i = 0; i < n; i++) a[i] -= b[i]; }", "psubd"),
            ("void f(int *a, const int *b, int n) { for (int i = 0; i < n; i++) a[i] &= b[i]; }", "pand"),
            ("void f(int *a, const int *b, int n) { for (int i = 0; i < n; i++) a[i] |= b[i]; }", "por"),
            ("void f(int *a, const int *b, int n) { for (int i = 0; i < n; i++) a[i] ^= b[i]; }", "pxor"),
            ("void f(double *a, const double *b, int n) { for (int i = 0; i < n; i++) a[i] += b[i]; }", "addpd"),
            ("void f(double *a, const double *b, int n) { for (int i = 0; i < n; i++) a[i] *= b[i]; }", "mulpd"),
            ("void f(double *a, const double *b, int n) { for (int i = 0; i < n; i++) a[i] /= b[i]; }", "divpd"),
            ("void f(float *a, const float *b, int n) { for (int i = 0; i < n; i++) a[i] += b[i]; }", "addps"),
            ("void f(float *a, const float *b, int n) { for (int i = 0; i < n; i++) a[i] *= b[i]; }", "mulps"),
        ] {
            let v = decide(&format!("{source}\n")).unwrap_or_else(|| panic!("refused: {source}"));
            assert_eq!(v.mnemonic(), Some(want), "{source}");
        }
    }

    /// EVERY ONE OF THESE IS A DECISION AND NOT AN OVERSIGHT, and this is the
    /// test that says so out loud. A recogniser that quietly widened to cover
    /// one of them would be making a claim about C that nothing here has
    /// checked - which is the shape of the five wrong answers in §4 of the gap
    /// register, not of a missing feature.
    #[test]
    fn what_it_refuses_and_why() {
        for (why, source) in [
            (
                "a reduction accumulates across lanes and needs a horizontal add",
                "int f(const int *a, int n) { int s = 0; for (int i = 0; i < n; i++) s += a[i]; return s; }",
            ),
            (
                "an integer multiply has no packed form before SSE4.1",
                "void f(int *a, const int *b, int n) { for (int i = 0; i < n; i++) a[i] *= b[i]; }",
            ),
            (
                "an integer divide has no packed form at all",
                "void f(int *a, const int *b, int n) { for (int i = 0; i < n; i++) a[i] /= b[i]; }",
            ),
            (
                "a one-byte element promotes to int and truncates on the store",
                "void f(char *a, const char *b, int n) { for (int i = 0; i < n; i++) a[i] += b[i]; }",
            ),
            (
                "a two-byte element promotes the same way",
                "void f(short *a, const short *b, int n) { for (int i = 0; i < n; i++) a[i] += b[i]; }",
            ),
            (
                "a second statement is a second thing to prove",
                "void f(int *a, int *c, const int *b, int n) { for (int i = 0; i < n; i++) { a[i] += b[i]; c[i] = a[i]; } }",
            ),
            (
                "a stride of two is not a contiguous vector",
                "void f(int *a, const int *b, int n) { for (int i = 0; i < n; i++) a[i * 2] += b[i]; }",
            ),
            (
                "a counter stepping by two leaves gaps",
                "void f(int *a, const int *b, int n) { for (int i = 0; i < n; i += 2) a[i] += b[i]; }",
            ),
            (
                "a counter whose address is taken could be written by the store",
                "void f(int *a, const int *b, int n) { int i; int *p = &i; for (i = 0; i < n; i++) a[i] += b[i]; (void)p; }",
            ),
            (
                "a call in the body may do anything to either array",
                "int g(int); void f(int *a, const int *b, int n) { for (int i = 0; i < n; i++) a[i] = g(b[i]); }",
            ),
            (
                "`<=` is a different trip count and this asks for `<`",
                "void f(int *a, const int *b, int n) { for (int i = 0; i < n + 1; i++) a[i] += b[i]; }",
            ),
            (
                "a pointer element is eight bytes this compiler's relocations were not asked about",
                "void f(int **a, int *const *b, int n) { for (int i = 0; i < n; i++) a[i] = b[i]; }",
            ),
            (
                "a store that converts is a conversion per lane",
                "void f(int *a, const double *b, int n) { for (int i = 0; i < n; i++) a[i] = (int)b[i]; }",
            ),
        ] {
            assert!(decide(&format!("{source}\n")).is_none(), "accepted, and should not be: {why}");
        }
    }
}
