//! Expressions, and the pieces every other part of lowering stands on.
//!
//! A `Val` is a C expression and the C++ type the C tree cannot carry. The
//! place/value distinction is the C parser's - a place is a `Local`, a
//! `Global`, a `Deref` or a `Member`, and `load` wraps one - because the code
//! generator reads that tree and no other.
//!
//! THE THREE THINGS THAT ARE NOT OBVIOUS:
//!
//!   - A REFERENCE-TYPED name is a place holding a POINTER. `rvalue` of one
//!     dereferences it, which is the single point where `T&` stops existing.
//!     Everything downstream sees a pointer, and nothing downstream has to
//!     know.
//!   - A CLASS VALUE IS AN ADDRESS, as it is in the C back end, so `load` of
//!     one does nothing. That is why a member of a temporary works and why a
//!     copy is a `rep movsb` rather than a register move.
//!   - A BASE SUBOBJECT IS AT OFFSET ZERO, so converting a derived pointer to
//!     a base pointer emits nothing - but reaching an inherited MEMBER still
//!     walks the chain, because the field index is per record.

use crate::cc::ast as c;
use crate::cc::lex::{FileId, Loc};

use super::ast as x;
use super::body::{score, Val, OP_DELETE, OP_DELETE_ARRAY, OP_NEW, OP_NEW_ARRAY};
use super::lower::{rank, Lower, Sym};
use super::mangle::Mangler;
use super::ty::{self, MemberVar, Rank, Ty};

fn nowhere() -> Loc {
    Loc::new(FileId(0), 0, 0)
}

impl<'a> Lower<'a> {
    // -------------------------------------------------------- the plumbing

    pub(crate) fn set_current(&mut self, fi: usize) {
        self.current = Some(fi);
    }

    pub(crate) fn declare_name(&mut self, n: &str, s: Sym) {
        self.declare_pub(n, s);
    }

    /// Bring a class's members into scope unqualified, which is what a member
    /// function's body sees.
    pub(crate) fn open_class(&mut self, ci: usize) {
        // MOST DERIVED FIRST, and a name already taken is NOT added to: a
        // derived declaration HIDES the base's rather than joining it in an
        // overload set. See `methods_named`.
        let mut taken: std::collections::BTreeSet<String> =
            std::collections::BTreeSet::new();
        for cj in self.classes.chain(ci) {
            let methods = self.classes.list[cj].methods.clone();
            let mut here: std::collections::BTreeSet<String> =
                std::collections::BTreeSet::new();
            for m in &methods {
                if !self.funcs[*m].is_ctor && !self.funcs[*m].is_dtor {
                    here.insert(self.funcs[*m].name.clone());
                }
            }
            for m in methods {
                // NOT A CONSTRUCTOR OR A DESTRUCTOR. A constructor's name is
                // the class's, so declaring it here shadowed the class inside
                // its own member functions: `return Vec2(..)` stopped being a
                // temporary and became a call of a void function, and the
                // return reported "cannot convert void to Vec2" four stages
                // from the cause.
                if self.funcs[m].is_ctor || self.funcs[m].is_dtor {
                    continue;
                }
                let name = self.funcs[m].name.clone();
                if taken.contains(&name) {
                    continue;
                }
                self.declare_pub(&name, Sym::Funcs(vec![m]));
            }
            taken.extend(here);
        }
    }

    /// Whether `this` is a pointer to const in the function being bound -
    /// `None` when there is no `this`.
    ///
    /// An UNQUALIFIED call of a member is a call on `this`, so this is the
    /// receiver's const-ness for overload resolution. Without it,
    /// `FirstChild()->SetValue(x)` inside a non-const member picked the
    /// const `FirstChild()`, and the error landed on `SetValue`.
    pub(crate) fn this_const(&self) -> Option<bool> {
        let i = self.current?;
        let f = &self.funcs[i];
        if f.owner.is_none() || f.is_static {
            return None;
        }
        Some(f.konst)
    }

    pub(crate) fn current_ret(&self) -> Ty {
        self.current
            .map(|i| self.funcs[i].ret.clone())
            .unwrap_or(Ty::Void)
    }

    pub(crate) fn new_label(&mut self) -> usize {
        self.labels += 1;
        self.labels
    }

    pub(crate) fn add_local(&mut self, name: &str, t: &Ty, is_param: bool) -> usize {
        let cty = self.to_c(t, nowhere());
        let slot = self.locals.len();
        self.locals.push(c::Local {
            name: name.to_string(),
            ty: cty,
            offset: 0,
            is_param,
            vla_size: None,
            align: None,
            // G-37 is the C front end's row and the C++ front end does not ask
            // the question yet, so this is the honest starting value rather
            // than a `true` that would silently suppress the answer if it ever
            // did. Nothing reads it on this path: the unused-local report walks
            // a list of DECLARED locals that only the C parser fills in.
            used: false,
            // AND `volatile` IS NOT CARRIED EITHER, for a reason worth
            // naming rather than leaving to the `false`: the C++ parser has
            // no qualifier on a local declaration at all yet, so there is
            // nothing here to read. A `volatile` C++ local therefore gets the
            // promoter and the peephole applied to it, which is wrong - and
            // it is wrong in `cxx` and not in `cc`, where the qualifier now
            // reaches codegen. G-13 is the row that will meet this.
            is_volatile: false,
        });
        self.refs.push(t.is_ref());
        self.local_ty.push(t.clone());
        slot
    }

    pub(crate) fn local_place(&mut self, slot: usize) -> Val {
        let t = self.local_ty[slot].clone();
        let cty = self.locals[slot].ty;
        let e = c::Expr { kind: c::ExprKind::Local(slot), ty: cty, loc: nowhere() };
        // A reference's slot holds a pointer, and the PLACE it names is what
        // the pointer points at.
        if t.is_ref() {
            let inner = t.deref_ref().clone();
            let ity = self.to_c(&inner, nowhere());
            let load = c::Expr { kind: c::ExprKind::Load(Box::new(e)), ty: cty, loc: nowhere() };
            return Val {
                e: c::Expr { kind: c::ExprKind::Deref(Box::new(load)), ty: ity, loc: nowhere() },
                ty: inner,
            };
        }
        Val { e, ty: t }
    }

    /// The place a reference-typed local itself occupies, for initialising it.
    pub(crate) fn ref_slot_place(&mut self, slot: usize) -> Val {
        let t = self.local_ty[slot].clone();
        let cty = self.locals[slot].ty;
        Val {
            e: c::Expr { kind: c::ExprKind::Local(slot), ty: cty, loc: nowhere() },
            ty: Ty::Ptr(Box::new(t.deref_ref().clone())),
        }
    }

    pub(crate) fn load(&mut self, v: Val) -> Val {
        if is_place(&v.e.kind) && !v.ty.is_class() {
            let ty = v.e.ty;
            let loc = v.e.loc;
            return Val {
                e: c::Expr { kind: c::ExprKind::Load(Box::new(v.e)), ty, loc },
                ty: v.ty,
            };
        }
        v
    }

    /// A value: a place loaded, an array or function decayed, a class left as
    /// its address.
    pub(crate) fn rvalue(&mut self, v: Val) -> Val {
        match v.ty.bare().clone() {
            Ty::Array(elem, _) => {
                let p = Ty::Ptr(elem);
                let cty = self.to_c(&p, nowhere());
                let loc = v.e.loc;
                Val {
                    e: c::Expr { kind: c::ExprKind::Addr(Box::new(v.e)), ty: cty, loc },
                    ty: p,
                }
            }
            Ty::Func(_) => {
                let p = Ty::Ptr(Box::new(v.ty.bare().clone()));
                let cty = self.to_c(&p, nowhere());
                let loc = v.e.loc;
                Val {
                    e: c::Expr { kind: c::ExprKind::Addr(Box::new(v.e)), ty: cty, loc },
                    ty: p,
                }
            }
            _ => self.load(v),
        }
    }

    /// A value that must be a PLACE, bound to a temporary where it is not.
    ///
    /// `bv.get().x` is the case: a call returns a class BY VALUE, and the C
    /// tree reaches a member through a field index on something that has an
    /// address. The shape is the C parser's own - `*(tmp = f(), &tmp)` - and
    /// it is a place, because a dereference is, so a member of it can be
    /// taken and its address can be taken again.
    /// Statements, then a value.
    ///
    /// THE VALUE MUST BE LOADED IF IT IS A PLACE. `cc::x86::expr` of a
    /// `Local` yields its ADDRESS, because the only non-class places that
    /// reach it as values are arrays and functions - so handing it a scalar
    /// place produced the address of the temporary instead of what was in it.
    /// `int *n = new int(99);` put a stack address in `n`, and `*n`
    /// dereferenced it: a segmentation fault with no output at all.
    pub(crate) fn stmt_expr(&mut self, sts: Vec<c::Stmt>, value: Val) -> Val {
        let value = if value.ty.is_class() { value } else { self.load(value) };
        let ty = value.e.ty;
        let loc = value.e.loc;
        Val {
            e: c::Expr { kind: c::ExprKind::StmtExpr(sts, Box::new(value.e)), ty, loc },
            ty: value.ty,
        }
    }

    pub(crate) fn materialise(&mut self, v: Val) -> Val {
        if is_place(&v.e.kind) {
            return v;
        }
        let t = v.ty.clone();
        let loc = v.e.loc;
        let slot = self.add_local("<obj>", &t, false);
        let place = self.local_place(slot);
        let cty = place.e.ty;
        let assign = c::Expr {
            kind: c::ExprKind::Assign(Box::new(place.e.clone()), Box::new(v.e)),
            ty: cty,
            loc,
        };
        let pt = Ty::Ptr(Box::new(t.clone()));
        let pcty = self.to_c(&pt, loc);
        let addr = c::Expr {
            kind: c::ExprKind::Addr(Box::new(place.e)),
            ty: pcty,
            loc,
        };
        let comma = c::Expr {
            kind: c::ExprKind::Comma(Box::new(assign), Box::new(addr)),
            ty: pcty,
            loc,
        };
        Val {
            e: c::Expr { kind: c::ExprKind::Deref(Box::new(comma)), ty: cty, loc },
            ty: t,
        }
    }

    pub(crate) fn addr_of(&mut self, v: Val) -> Val {
        if !is_place(&v.e.kind) {
            // Not addressable as written, so it goes through a temporary -
            // which is what a reference to a temporary needs too.
            let t = v.ty.clone();
            let slot = self.add_local("<tmp>", &t, false);
            let place = self.local_place(slot);
            let st = self.assign_to(place.clone(), v, nowhere());
            let addr = self.addr_of(place);
            let stmts: Vec<c::Stmt> = st;
            let ty = addr.e.ty;
            let loc = addr.e.loc;
            return Val {
                e: c::Expr {
                    kind: c::ExprKind::StmtExpr(stmts, Box::new(addr.e)),
                    ty,
                    loc,
                },
                ty: addr.ty,
            };
        }
        let p = Ty::Ptr(Box::new(v.ty.clone()));
        let cty = self.to_c(&p, nowhere());
        let loc = v.e.loc;
        Val {
            e: c::Expr { kind: c::ExprKind::Addr(Box::new(v.e)), ty: cty, loc },
            ty: p,
        }
    }

    /// A conversion this compiler builds for itself, with no check.
    ///
    /// `operator new` returns `void *` and `new T` has to produce a `T *`.
    /// That is not a conversion the language performs implicitly, so putting
    /// it through `coerce` would refuse the compiler's own lowering - which
    /// it did, as "cannot convert void* to int*" on every `new`.
    pub(crate) fn cast_to(&mut self, v: Val, to: &Ty) -> Val {
        let v = self.rvalue(v);
        // A WRITTEN CAST BETWEEN RELATED CLASS POINTERS ADJUSTS, in whichever
        // direction it goes. `(B *)&c` and `static_cast<C *>(pb)` are the
        // same conversion the compiler performs on its own for an assignment,
        // and leaving the explicit form unadjusted meant the two forms of one
        // conversion disagreed: `B *p = &c;` was right and `B *p = (B *)&c;`
        // was four bytes early.
        //
        // A DOWNCAST SUBTRACTS, and it is the programmer's assertion that the
        // object really is a `C` - `static_cast` with no check is what C++
        // defines it as, and `dynamic_cast`, which would check, is refused by
        // name elsewhere.
        if let (Ty::Ptr(a), Ty::Ptr(b)) = (v.ty.bare().clone(), to.bare().clone()) {
            if let (Some(x), Some(y)) = (a.class_of(), b.class_of()) {
                if x != y {
                    if self.classes.derives(x, y) {
                        return self.to_base_ptr(v, x, y, to);
                    }
                    if self.classes.derives(y, x) {
                        let off = self.base_offset(y, x).unwrap_or(0);
                        if off != 0 {
                            let loc = v.e.loc;
                            return self.shift_ptr(v, -(off as i64), to, loc);
                        }
                    }
                }
            }
        }
        let cty = self.to_c(to, nowhere());
        let loc = v.e.loc;
        Val {
            e: c::Expr { kind: c::ExprKind::Cast(Box::new(v.e)), ty: cty, loc },
            ty: to.clone(),
        }
    }

    pub(crate) fn int_val(&mut self, k: i64, t: Ty) -> Val {
        let cty = self.to_c(&t, nowhere());
        Val {
            e: c::Expr { kind: c::ExprKind::Int(k), ty: cty, loc: nowhere() },
            ty: t,
        }
    }

    /// A value as a condition.
    pub(crate) fn truth(&mut self, v: Val) -> c::Expr {
        let v = self.rvalue(v);
        v.e
    }

    /// An expression evaluated for its effect.
    pub(crate) fn discard(&mut self, v: Val) -> c::Expr {
        // An assignment and a void call leave nothing; anything else is a
        // value the C back end would have to pop. Its tree has no pop, so a
        // value is cast to void instead, which `cc::x86::cast` emits as
        // nothing at all.
        if matches!(v.e.kind, c::ExprKind::Assign(..)) || matches!(v.ty, Ty::Void) {
            return v.e;
        }
        let v = self.rvalue(v);
        c::Expr { kind: c::ExprKind::Cast(Box::new(v.e)), ty: c::VOID, loc: nowhere() }
    }

    /// Convert a value to a wanted type, complaining where it cannot.
    pub(crate) fn coerce(&mut self, v: Val, to: &Ty) -> Val {
        if matches!(to, Ty::Void) {
            return v;
        }
        // A reference parameter takes the ADDRESS rather than a copy.
        if to.is_ref() {
            let want = to.deref_ref().clone();
            // A REFERENCE TO A BASE NAMES THE BASE SUBOBJECT. `B &r = c;`
            // where `B` is `C`'s second base has to adjust, exactly as a
            // pointer does; taking the address of the `C` and calling it a
            // `B&` would read `C`'s own first member as `B`'s.
            if let (Some(d), Some(bb)) = (v.ty.deref_ref().class_of(), want.class_of()) {
                if d != bb && self.classes.derives(d, bb) {
                    let sub = self.base_place(v, d, bb);
                    let a = self.addr_of(sub);
                    let cty = self.to_c(to, nowhere());
                    return Val {
                        e: c::Expr {
                            kind: c::ExprKind::Cast(Box::new(a.e)),
                            ty: cty,
                            loc: nowhere(),
                        },
                        ty: to.clone(),
                    };
                }
            }
            if v.ty.deref_ref().bare() == want.bare() || v.ty.deref_ref().class_of().is_some() {
                let a = self.addr_of(v);
                let cty = self.to_c(to, nowhere());
                return Val {
                    e: c::Expr { kind: c::ExprKind::Cast(Box::new(a.e)), ty: cty, loc: nowhere() },
                    ty: to.clone(),
                };
            }
            let a = self.addr_of(v);
            return Val { e: a.e, ty: to.clone() };
        }
        // A CAPTURE-LESS LAMBDA AS A PLAIN FUNCTION POINTER.
        if let Some(ci) = v.ty.deref_ref().bare().class_of() {
            if self.is_closure(ci) && to.target().and_then(|t| t.as_func()).is_some() {
                if let Some(p) = self.closure_as_fn_ptr(ci, to, nowhere()) {
                    return p;
                }
            }
        }
        let v = self.rvalue(v);
        if v.ty.bare() == to.bare() {
            return v;
        }
        // UP THE HIERARCHY A POINTER MAY NEED AN ADJUSTMENT. For the primary
        // base it is nothing - the subobject is at offset zero - and for any
        // other base it is the offset of the subobject, which `to_base_ptr`
        // takes from the layout rather than computing a second time.
        if let (Ty::Ptr(a), Ty::Ptr(b)) = (v.ty.bare().clone(), to.bare().clone()) {
            if let (Some(d), Some(bb)) = (a.class_of(), b.class_of()) {
                if d != bb && self.classes.derives(d, bb) {
                    return self.to_base_ptr(v, d, bb, to);
                }
            }
        }
        let cty = self.to_c(to, nowhere());
        let loc = v.e.loc;
        if rank(&self.classes, &v.ty, to).is_none() {
            self.fail(
                loc,
                format!(
                    "cannot convert {} to {}",
                    ty::name_of(&v.ty),
                    ty::name_of(to)
                ),
            );
        }
        Val {
            e: c::Expr { kind: c::ExprKind::Cast(Box::new(v.e)), ty: cty, loc },
            ty: to.clone(),
        }
    }

    /// Put a value in a place. A class is copied; anything else is stored.
    pub(crate) fn assign_to(&mut self, place: Val, v: Val, loc: Loc) -> Vec<c::Stmt> {
        let want = place.ty.clone();
        // A class assignment goes through `operator=` where one is declared,
        // and is a byte copy otherwise - which is what the C back end's
        // `store` of a record already does.
        if let Some(ci) = want.class_of() {
            let mut cands = Vec::new();
            for cj in self.classes.chain(ci) {
                for m in self.classes.list[cj].methods.clone() {
                    if self.funcs[m].name == "operator=" {
                        cands.push(m);
                    }
                }
            }
            if !cands.is_empty() {
                let args = vec![v.clone()];
                if let Some(f) = self.pick(&cands, &args, true) {
                    let this = self.addr_of(place);
                    let mut full = vec![this];
                    full.extend(self.fit_args(f, args, loc));
                    let call = self.direct_call(f, full);
                    return vec![c::Stmt::Expr(call.e)];
                }
            }
        }
        let v = self.coerce(v, &want);
        self.store_raw(place, v, loc)
    }

    /// A store with no conversion and no operator, for the places this
    /// compiler builds itself.
    pub(crate) fn store_raw(&mut self, place: Val, v: Val, loc: Loc) -> Vec<c::Stmt> {
        let ty = place.e.ty;
        vec![c::Stmt::Expr(c::Expr {
            kind: c::ExprKind::Assign(Box::new(place.e), Box::new(v.e)),
            ty,
            loc,
        })]
    }

    // ---------------------------------------------------- objects and members

    /// The object a member function is operating on, as a place.
    pub(crate) fn this_val(&mut self, ci: usize) -> Val {
        let t = Ty::Class(ci);
        let cty = self.to_c(&t, nowhere());
        let pt = Ty::Ptr(Box::new(t.clone()));
        let pcty = self.to_c(&pt, nowhere());
        let p = c::Expr { kind: c::ExprKind::Local(0), ty: pcty, loc: nowhere() };
        let load = c::Expr { kind: c::ExprKind::Load(Box::new(p)), ty: pcty, loc: nowhere() };
        Val {
            e: c::Expr { kind: c::ExprKind::Deref(Box::new(load)), ty: cty, loc: nowhere() },
            ty: t,
        }
    }

    /// The base subobject of an object, as a place. Its address is the
    /// object's, but its FIELD INDEX is not - so the chain is walked.
    pub(crate) fn base_place(&mut self, obj: Val, from: usize, to: usize) -> Val {
        if from == to {
            return obj;
        }
        // THE ROUTE IS LOOKED UP, NOT GUESSED. With several bases there is no
        // "the base": each one has its own field index, which `layout_class`
        // recorded in `base_slots`, and an index is not an offset - a second
        // base can be at offset zero too, when the first one is empty.
        let Some(path) = self.classes.base_path(from, to) else {
            return obj;
        };
        let mut at = obj;
        let mut cur = from;
        for next in path {
            let Some(k) = self.classes.list[cur].bases.iter().position(|b| *b == next) else {
                return at;
            };
            let idx = self.classes.list[cur].base_slots.get(k).copied().unwrap_or(0);
            let t = Ty::Class(next);
            let cty = self.to_c(&t, nowhere());
            at = Val {
                e: c::Expr {
                    kind: c::ExprKind::Member(Box::new(at.e), idx),
                    ty: cty,
                    loc: nowhere(),
                },
                ty: t,
            };
            cur = next;
        }
        at
    }

    /// A POINTER TO A BASE SUBOBJECT, FROM A POINTER TO A DERIVED ONE.
    ///
    /// With one base this was nothing at all: the subobject is at offset
    /// zero, so the two pointers are the same address and the conversion was
    /// a cast that emitted no instruction. A SECOND base is not at offset
    /// zero, and the adjustment is the whole of what makes multiple
    /// inheritance work - a `B*` that still pointed at the top of a `C`
    /// would read `C`'s first bytes as `B`'s members.
    ///
    /// IT IS NOT ARITHMETIC HERE. Dereferencing and walking to the subobject
    /// with `base_place`, then taking its address, puts the offset where the
    /// record layout already knows it. Writing the number in by hand would
    /// be a second copy of the layout rules, and the two would part company
    /// the first time a base gained a member.
    pub(crate) fn to_base_ptr(&mut self, v: Val, d: usize, b: usize, to: &Ty) -> Val {
        let loc = v.e.loc;
        let off = self.base_offset(d, b).unwrap_or(0);
        let cty = self.to_c(to, loc);
        if off == 0 {
            return Val {
                e: c::Expr { kind: c::ExprKind::Cast(Box::new(v.e)), ty: cty, loc },
                ty: to.clone(),
            };
        }
        self.shift_ptr(v, off as i64, to, loc)
    }

    /// A POINTER MOVED BY A BASE SUBOBJECT'S OFFSET, AND A NULL LEFT NULL.
    ///
    /// The second half is not decoration: C++ says a null pointer converts to
    /// a null pointer, so `B *p = (C *)0;` must be null and not the offset of
    /// `B` inside `C` - which would be a small non-zero address that every
    /// `if (p)` in the program accepts.
    fn shift_ptr(&mut self, v: Val, by: i64, to: &Ty, loc: Loc) -> Val {
        let cty = self.to_c(to, loc);
        let cht = self.types.char_t();
        let ch = self.types.ptr(cht);
        let as_bytes = c::Expr { kind: c::ExprKind::Cast(Box::new(v.e.clone())), ty: ch, loc };
        let long = self.types.long_t();
        let k = c::Expr { kind: c::ExprKind::Int(by), ty: long, loc };
        let moved = c::Expr {
            kind: c::ExprKind::Bin(c::BinOp::Add, Box::new(as_bytes), Box::new(k)),
            ty: ch,
            loc,
        };
        let moved = c::Expr { kind: c::ExprKind::Cast(Box::new(moved)), ty: cty, loc };
        let zero = c::Expr { kind: c::ExprKind::Int(0), ty: cty, loc };
        Val {
            e: c::Expr {
                kind: c::ExprKind::Cond(Box::new(v.e), Box::new(moved), Box::new(zero)),
                ty: cty,
                loc,
            },
            ty: to.clone(),
        }
    }

    /// WHERE `b`'s SUBOBJECT SITS INSIDE AN OBJECT OF `d`, in bytes.
    ///
    /// Taken from the record layout, step by step down the path, so there is
    /// one copy of the offsets in this compiler and not two.
    pub(crate) fn base_offset(&mut self, d: usize, b: usize) -> Option<u64> {
        let path = self.classes.base_path(d, b)?;
        let mut off = 0u64;
        let mut cur = d;
        for next in path {
            let k = self.classes.list[cur].bases.iter().position(|x| *x == next)?;
            let idx = self.classes.list[cur].base_slots.get(k).copied()?;
            let id = self.classes.list[cur].record?;
            let c::TyKind::Record(r) = *self.types.kind(id) else { return None };
            off += self.types.records[r].fields.get(idx)?.offset;
            cur = next;
        }
        Some(off)
    }

    pub(crate) fn find_field(&self, ci: usize, name: &str) -> Option<MemberVar> {
        for cj in self.classes.chain(ci) {
            if let Some(f) = self.classes.list[cj].fields.iter().find(|f| f.name == name) {
                return Some(f.clone());
            }
        }
        None
    }

    /// A member's place, reached through however many base subobjects.
    pub(crate) fn field_place(&mut self, obj: Val, ci: usize, name: &str) -> Option<Val> {
        let owner = self
            .classes
            .chain(ci)
            .into_iter()
            .find(|cj| self.classes.list[*cj].fields.iter().any(|f| f.name == name))?;
        let f = self
            .classes
            .list[owner]
            .fields
            .iter()
            .find(|f| f.name == name)?
            .clone();
        let base = self.base_place(obj, ci, owner);
        let cty = self.to_c(&f.ty, nowhere());
        let slot = c::Expr {
            kind: c::ExprKind::Member(Box::new(base.e), f.slot),
            ty: cty,
            loc: nowhere(),
        };
        // A REFERENCE MEMBER'S SLOT HOLDS A POINTER, AND THE PLACE IT NAMES IS
        // WHAT THE POINTER POINTS AT - exactly as `local_place` says for a
        // reference local. This did not, which was half of G-51: `s.r` was the
        // slot itself, so reading an `int &r` gave the low half of an address.
        // The two had to agree, because a member and a local differ in where
        // the storage is and in nothing else.
        if f.ty.is_ref() {
            let inner = f.ty.deref_ref().clone();
            let ity = self.to_c(&inner, nowhere());
            let load = c::Expr { kind: c::ExprKind::Load(Box::new(slot)), ty: cty, loc: nowhere() };
            return Some(Val {
                e: c::Expr { kind: c::ExprKind::Deref(Box::new(load)), ty: ity, loc: nowhere() },
                ty: inner,
            });
        }
        Some(Val { e: slot, ty: f.ty })
    }

    /// The place a reference MEMBER itself occupies, for binding it.
    ///
    /// The counterpart of [`Self::ref_slot_place`] for a member, and needed
    /// for the same reason: `field_place` is the place the reference names, so
    /// a constructor's `: r(x)` would store the address THROUGH an
    /// uninitialised pointer instead of into the slot. That was the other half
    /// of G-51, and it is the worse half - the local version of this mistake
    /// once wrote sixteen bytes into a caller's stack frame.
    pub(crate) fn ref_field_slot_place(&mut self, obj: Val, ci: usize, name: &str) -> Option<Val> {
        let owner = self
            .classes
            .chain(ci)
            .into_iter()
            .find(|cj| self.classes.list[*cj].fields.iter().any(|f| f.name == name))?;
        let f = self.classes.list[owner]
            .fields
            .iter()
            .find(|f| f.name == name)?
            .clone();
        if !f.ty.is_ref() {
            return None;
        }
        let base = self.base_place(obj, ci, owner);
        let cty = self.to_c(&f.ty, nowhere());
        Some(Val {
            e: c::Expr {
                kind: c::ExprKind::Member(Box::new(base.e), f.slot),
                ty: cty,
                loc: nowhere(),
            },
            ty: Ty::Ptr(Box::new(f.ty.deref_ref().clone())),
        })
    }

    pub(crate) fn find_dtor(&self, ci: usize) -> Option<usize> {
        for cj in self.classes.chain(ci) {
            if let Some(m) = self.classes.list[cj]
                .methods
                .iter()
                .copied()
                .find(|m| self.funcs[*m].is_dtor)
            {
                return Some(m);
            }
        }
        None
    }

    pub(crate) fn find_ctor(&self, ci: usize, nargs: usize) -> Option<usize> {
        self.classes.list[ci]
            .methods
            .iter()
            .copied()
            .find(|m| self.funcs[*m].is_ctor && self.funcs[*m].params.len() == nargs + 1)
    }

    pub(crate) fn pick_ctor(&mut self, ci: usize, args: &[Val]) -> Option<usize> {
        let cands: Vec<usize> = self.classes.list[ci]
            .methods
            .iter()
            .copied()
            .filter(|m| self.funcs[*m].is_ctor)
            .collect();
        if cands.is_empty() {
            return None;
        }
        self.pick(&cands, args, true)
    }

    pub(crate) fn ctor_inits(&self, fi: usize) -> Vec<(String, Vec<x::Expr>)> {
        self.funcs[fi].inits.clone()
    }

    // --------------------------------------------------------------- calls

    /// OVERLOAD RESOLUTION, ranked rather than first-match.
    ///
    /// Every candidate of the right arity is scored conversion by conversion,
    /// and the one whose WORST conversion is best wins. That is enough to get
    /// `f(int)` chosen over `f(double)` for a `char`, which first-match order
    /// gets wrong half the time depending on declaration order.
    ///
    /// NOT the standard's full rule: where two candidates have the same worst
    /// rank this takes the first, where the standard would call it ambiguous.
    /// A wrong choice between two equally good conversions is a narrower
    /// error than refusing a program every other compiler accepts.
    pub(crate) fn pick(&mut self, cands: &[usize], args: &[Val], skip_this: bool) -> Option<usize> {
        self.pick_on(cands, args, skip_this, None)
    }

    /// Overload resolution, WITH THE RECEIVER'S CONST-NESS when there is a
    /// receiver.
    ///
    /// `XMLNode` declares `FirstChild()` twice, const and not, and they take
    /// the same arguments - so without this the first declared always won and
    /// `_node->FirstChild()` on a non-const node returned `const XMLNode*`.
    /// The error that followed was four steps away: "no constructor of
    /// XMLHandle takes 1 argument", because `const XMLNode*` does not convert
    /// to `XMLNode*`. A const member on a const object is the only
    /// combination that is REFUSED; a const member on a non-const object is
    /// merely worse than the non-const one, which is what picks between them.
    pub(crate) fn pick_on(
        &mut self,
        cands: &[usize],
        args: &[Val],
        skip_this: bool,
        recv_const: Option<bool>,
    ) -> Option<usize> {
        let mut best: Option<(usize, Vec<Rank>)> = None;
        for m in cands {
            let f = &self.funcs[*m];
            let skip = usize::from(skip_this && f.owner.is_some() && !f.is_static);
            let this_rank = match recv_const {
                Some(is_const) if f.owner.is_some() && !f.is_static => {
                    if is_const && !f.konst {
                        // Calling a non-const member on a const object.
                        continue;
                    }
                    if !is_const && f.konst {
                        Some(Rank::Qualify)
                    } else {
                        Some(Rank::Exact)
                    }
                }
                _ => None,
            };
            let want: Vec<Ty> = f.params.iter().skip(skip).map(|p| p.1.clone()).collect();
            // A variadic function takes anything past its named parameters.
            if f.variadic && args.len() >= want.len() {
                let head: Vec<Val> = args[..want.len()].to_vec();
                if let Some(mut s) = score(&self.classes, &want, &head) {
                    s.extend(this_rank);
                    if better(&s, best.as_ref().map(|(_, b)| &b[..])) {
                        best = Some((*m, s));
                    }
                }
                continue;
            }
            // A DEFAULT ARGUMENT fills a parameter the call left out, so
            // fewer arguments than parameters is a match when every
            // parameter past the last one given has one. `SetStr( const
            // char* str, int flags = 0 )` called with one argument is the
            // same function, and requiring exact arity refused it.
            let mut want = want;
            if args.len() < want.len() {
                let all_defaulted = (args.len()..want.len())
                    .all(|k| f.defaults.get(skip + k).is_some_and(|d| d.is_some()));
                if !all_defaulted {
                    continue;
                }
                want.truncate(args.len());
            }
            let Some(mut s) = score(&self.classes, &want, args) else { continue };
            s.extend(this_rank);
            if better(&s, best.as_ref().map(|(_, b)| &b[..])) {
                best = Some((*m, s));
            }
        }
        best.map(|(m, _)| m)
    }

    /// Convert each argument to the parameter it goes to.
    pub(crate) fn fit_args(&mut self, fi: usize, args: Vec<Val>, _loc: Loc) -> Vec<Val> {
        let f = self.funcs[fi].clone();
        let skip = usize::from(f.owner.is_some() && !f.is_static);
        let given = args.len();
        let mut out = Vec::new();
        for (k, a) in args.into_iter().enumerate() {
            match f.params.get(skip + k) {
                Some((_, want)) => {
                    let v = self.coerce(a, &want.clone());
                    out.push(v);
                }
                None => {
                    // A variadic argument: promoted, as C requires.
                    let v = self.rvalue(a);
                    let v = match v.ty.bare() {
                        Ty::Float => self.coerce(v, &Ty::Double),
                        t if t.is_integer() && matches!(
                            t,
                            Ty::Bool | Ty::Char | Ty::SChar | Ty::UChar | Ty::Short | Ty::UShort
                        ) =>
                        {
                            self.coerce(v, &Ty::Int)
                        }
                        _ => v,
                    };
                    out.push(v);
                }
            }
        }
        // THE DEFAULTS THE CALL LEFT OUT, bound here and converted like any
        // other argument. A variadic function has nothing to fill.
        if !f.variadic {
            // THE CALLEE'S CLASS IS IN SCOPE while its defaults are bound.
            // `XMLPrinter( FILE* file=0, ..., int escape = ESCAPE_ALL )` has
            // a default that is one of XMLPrinter's own enumerators, and the
            // caller cannot see it.
            let opened = f.owner.is_some();
            if let Some(ci) = f.owner {
                self.push();
                self.open_class_scope(ci);
            }
            for k in given..f.params.len().saturating_sub(skip) {
                let Some(Some(d)) = f.defaults.get(skip + k).cloned() else {
                    break;
                };
                let v = self.expr(&d);
                let want = f.params[skip + k].1.clone();
                let v = self.coerce(v, &want);
                out.push(v);
            }
            if opened {
                self.pop();
            }
        }
        out
    }

    /// A call of a known function by its symbol.
    /// A CALL THAT RETURNS A REFERENCE RETURNS A PLACE.
    ///
    /// `T& operator[](int i)` returns a pointer in the object code, and the
    /// language says the expression `a[i]` IS the element. Leaving the
    /// pointer as the value made `a[i]` the element's ADDRESS: `int& `
    /// printed as a truncated pointer, `Base*&` compared unequal to the
    /// pointer that had been stored in it, and `a[i]->x` reported "`->` on
    /// class*&, which is not a pointer". Dereferencing here makes it a place,
    /// which is what every later step - a load, a member, an address, an
    /// assignment - already knows how to handle.
    fn deref_ret(&mut self, v: Val) -> Val {
        let inner = match &v.ty {
            Ty::Ref(t) | Ty::RvalueRef(t) => (**t).clone(),
            _ => return v,
        };
        let cty = self.to_c(&inner, v.e.loc);
        let loc = v.e.loc;
        Val {
            e: c::Expr { kind: c::ExprKind::Deref(Box::new(v.e)), ty: cty, loc },
            ty: inner,
        }
    }

    pub(crate) fn direct_call(&mut self, fi: usize, args: Vec<Val>) -> Val {
        let f = self.funcs[fi].clone();
        let fty = self.fn_c_type_of(fi);
        let pty = self.types.ptr(fty);
        let g = c::Expr {
            kind: c::ExprKind::Global(f.symbol.clone()),
            ty: fty,
            loc: f.loc,
        };
        let callee = c::Expr { kind: c::ExprKind::Addr(Box::new(g)), ty: pty, loc: f.loc };
        let ret = self.to_c(&f.ret, f.loc);
        let out = Val {
            e: c::Expr {
                kind: c::ExprKind::Call(Box::new(callee), args.into_iter().map(|a| a.e).collect()),
                ty: ret,
                loc: f.loc,
            },
            ty: f.ret,
        };
        self.deref_ret(out)
    }

    pub(crate) fn fn_c_type_of(&mut self, fi: usize) -> c::TypeId {
        let f = self.funcs[fi].clone();
        let ret = self.to_c(&f.ret, f.loc);
        let params = f
            .params
            .iter()
            .map(|p| {
                let ty = self.to_c(&p.1, f.loc);
                c::Param { name: None, ty }
            })
            .collect();
        self.types.add(c::TyKind::Func(c::FuncTy {
            ret,
            params,
            variadic: f.variadic,
            has_proto: true,
        }))
    }

    /// A virtual call: load the table from the object, index the slot, call
    /// through it.
    fn virtual_call(&mut self, fi: usize, obj: Val, args: Vec<Val>) -> Val {
        let f = self.funcs[fi].clone();
        let slot = f.vslot.expect("a virtual function has a slot");
        let ci = f.owner.expect("a virtual function is a member");
        let loc = f.loc;
        // WHICH TABLE CARRIES THE SLOT. For almost every function it is its
        // own class's; for an override of a SECONDARY base's virtual function
        // it is that base's, because that is the table a caller holding a
        // pointer to the base will read - see `ty::Func::vbase`.
        let holder = f.vbase.unwrap_or(ci);
        let root = self.vptr_owner(holder);
        let obj_ci = obj.ty.class_of().unwrap_or(ci);
        // The vptr lives at field 0 of the root subobject.
        let rootp = self.base_place(obj.clone(), obj_ci, root);
        // AND `this` IS THAT SUBOBJECT'S ADDRESS, not the object's. They are
        // the same for the primary chain, which is why passing the object's
        // own address was right for as long as there was one chain; for a
        // second base they differ by the subobject's offset, and the entry in
        // that base's table is a thunk that expects the base's address and
        // moves it back itself. Handing it the derived address would make it
        // subtract the offset twice.
        let recv = self.base_place(obj, obj_ci, root);
        let this = self.addr_of(recv);
        let vp = self.types.ptr(c::VOID);
        let vpp = self.types.ptr(vp);
        let vptr_place = c::Expr {
            kind: c::ExprKind::Member(Box::new(rootp.e), 0),
            ty: vpp,
            loc,
        };
        let table = c::Expr {
            kind: c::ExprKind::Load(Box::new(vptr_place)),
            ty: vpp,
            loc,
        };
        let long = self.types.long_t();
        let off = c::Expr { kind: c::ExprKind::Int(8 * slot as i64), ty: long, loc };
        let at = c::Expr {
            kind: c::ExprKind::Bin(c::BinOp::Add, Box::new(table), Box::new(off)),
            ty: vpp,
            loc,
        };
        let cell = c::Expr { kind: c::ExprKind::Deref(Box::new(at)), ty: vp, loc };
        let raw = c::Expr { kind: c::ExprKind::Load(Box::new(cell)), ty: vp, loc };
        let fty = self.fn_c_type_of(fi);
        let pty = self.types.ptr(fty);
        let callee = c::Expr { kind: c::ExprKind::Cast(Box::new(raw)), ty: pty, loc };
        let ret = self.to_c(&f.ret, loc);
        let mut all = vec![this.e];
        all.extend(args.into_iter().map(|a| a.e));
        let out = Val {
            e: c::Expr {
                kind: c::ExprKind::Call(Box::new(callee), all),
                ty: ret,
                loc,
            },
            ty: f.ret,
        };
        self.deref_ret(out)
    }

    /// A call of a function known only as a symbol, for the runtime's own.
    pub(crate) fn runtime_call_pub(&mut self, name: &str, args: Vec<Val>, ret: Ty) -> Val {
        self.runtime_call(name, args, ret)
    }

    fn runtime_call(&mut self, name: &str, args: Vec<Val>, ret: Ty) -> Val {
        let loc = nowhere();
        let rc = self.to_c(&ret, loc);
        let params = args
            .iter()
            .map(|a| c::Param { name: None, ty: a.e.ty })
            .collect();
        let fty = self.types.add(c::TyKind::Func(c::FuncTy {
            ret: rc,
            params,
            variadic: false,
            has_proto: true,
        }));
        let pty = self.types.ptr(fty);
        let g = c::Expr { kind: c::ExprKind::Global(name.to_string()), ty: fty, loc };
        let callee = c::Expr { kind: c::ExprKind::Addr(Box::new(g)), ty: pty, loc };
        Val {
            e: c::Expr {
                kind: c::ExprKind::Call(Box::new(callee), args.into_iter().map(|a| a.e).collect()),
                ty: rc,
                loc,
            },
            ty: ret,
        }
    }

    // --------------------------------------------------------- expressions

    pub(crate) fn expr(&mut self, e: &x::Expr) -> Val {
        let loc = e.loc;
        match &e.kind {
            x::ExprKind::Int(v) => self.int_val(*v, Ty::Int),
            x::ExprKind::IntSuffixed(v, t) => self.int_val(*v, t.clone()),
            x::ExprKind::UInt(v) => self.int_val(*v as i64, Ty::UInt),
            x::ExprKind::Bool(b) => self.int_val(i64::from(*b), Ty::Bool),
            x::ExprKind::Char(c) => self.int_val(*c as i64, Ty::Char),
            x::ExprKind::NullPtr => {
                // `std::nullptr_t`, not `void *` - `cxx::ty::Ty::NullPtr` says
                // why at length. The VALUE is still a zero of pointer width,
                // which is what the ABI says a null pointer is.
                let t = Ty::NullPtr;
                let cty = self.to_c(&t, loc);
                Val {
                    e: c::Expr { kind: c::ExprKind::Int(0), ty: cty, loc },
                    ty: t,
                }
            }
            x::ExprKind::Float(v, single) => {
                let t = if *single { Ty::Float } else { Ty::Double };
                let cty = self.to_c(&t, loc);
                Val {
                    e: c::Expr { kind: c::ExprKind::Float(*v), ty: cty, loc },
                    ty: t,
                }
            }
            x::ExprKind::Str(bytes) => {
                let mut b = bytes.clone();
                b.push(0);
                let n = b.len() as u64;
                let label = format!(".Lstr{}", self.strings);
                self.strings += 1;
                self.unit.strings.push((label.clone(), b));
                let t = Ty::Array(Box::new(Ty::Const(Box::new(Ty::Char))), Some(n));
                let cty = self.to_c(&t, loc);
                Val {
                    e: c::Expr { kind: c::ExprKind::Global(label), ty: cty, loc },
                    ty: t,
                }
            }
            x::ExprKind::Paren(inner) => self.expr(inner),
            x::ExprKind::This => {
                let Some(ci) = self.current.and_then(|i| self.funcs[i].owner) else {
                    self.fail(loc, "`this` outside a member function");
                    return self.int_val(0, Ty::Int);
                };
                let t = Ty::Ptr(Box::new(Ty::Class(ci)));
                let cty = self.to_c(&t, loc);
                let p = c::Expr { kind: c::ExprKind::Local(0), ty: cty, loc };
                Val {
                    e: c::Expr { kind: c::ExprKind::Load(Box::new(p)), ty: cty, loc },
                    ty: t,
                }
            }
            x::ExprKind::Name(steps) => self.name(steps, loc),
            x::ExprKind::Lambda(l) => self.lambda(l, loc),
            x::ExprKind::Member { .. } => self.member_value(e),
            x::ExprKind::Index(base, idx) => {
                let b = self.expr(base);
                let i = self.expr(idx);
                self.index_val(b, i, loc)
            }
            x::ExprKind::Unary(op, of) => self.unary(op, of, loc),
            x::ExprKind::PostIncDec(op, of) => {
                let place = self.expr(of);
                let delta = if op == "++" { 1 } else { -1 };
                let ty = place.e.ty;
                let t = place.ty.clone();
                Val {
                    e: c::Expr {
                        kind: c::ExprKind::PostIncDec(Box::new(place.e), delta),
                        ty,
                        loc,
                    },
                    ty: t,
                }
            }
            x::ExprKind::Binary(op, a, b) => {
                let l = self.expr(a);
                let r = self.expr(b);
                self.binary_vals(op, l, r, loc)
            }
            x::ExprKind::Assign(op, t, v) => {
                let place = self.expr(t);
                let val = self.expr(v);
                if op == "=" {
                    let sts = self.assign_to(place.clone(), val, loc);
                    // The value of an assignment is its left operand.
                    return self.stmt_expr(sts, place);
                }
                let bare = op.trim_end_matches('=');
                let cur = self.load(place.clone());
                let combined = self.binary_vals(bare, cur, val, loc);
                let sts = self.assign_to(place.clone(), combined, loc);
                self.stmt_expr(sts, place)
            }
            x::ExprKind::Cond(c0, a, b) => {
                let cv = self.expr(c0);
                let cv = self.truth(cv);
                let av = self.expr(a);
                let av = self.rvalue(av);
                let bv = self.expr(b);
                let bv = self.rvalue(bv);
                let t = if av.ty.is_arithmetic() && bv.ty.is_arithmetic() {
                    ty::usual(&av.ty, &bv.ty)
                } else {
                    av.ty.clone()
                };
                let av = self.coerce(av, &t);
                let bv = self.coerce(bv, &t);
                let cty = self.to_c(&t, loc);
                Val {
                    e: c::Expr {
                        kind: c::ExprKind::Cond(
                            Box::new(cv),
                            Box::new(av.e),
                            Box::new(bv.e),
                        ),
                        ty: cty,
                        loc,
                    },
                    ty: t,
                }
            }
            x::ExprKind::Comma(a, b) => {
                let av = self.expr(a);
                let av = self.discard(av);
                let bv = self.expr(b);
                let ty = bv.e.ty;
                let bt = bv.ty.clone();
                Val {
                    e: c::Expr {
                        kind: c::ExprKind::Comma(Box::new(av), Box::new(bv.e)),
                        ty,
                        loc,
                    },
                    ty: bt,
                }
            }
            // `(T)e`, `static_cast<T>(e)` and `T(e)`, all of which go
            // through `cast_to` - which is where a conversion between related
            // class pointers adjusts. It did not, and the result was that
            // `B *p = &c;` and `B *p = (B *)&c;` gave different addresses for
            // one conversion.
            x::ExprKind::Cast(t, inner) => {
                let want = self.resolve(t, loc);
                let v = self.expr(inner);
                self.cast_to(v, &want)
            }
            x::ExprKind::Reinterpret(t, inner) => {
                let want = self.resolve(t, loc);
                let v = self.expr(inner);
                let v = self.rvalue(v);
                let cty = self.to_c(&want, loc);
                Val {
                    e: c::Expr { kind: c::ExprKind::Cast(Box::new(v.e)), ty: cty, loc },
                    ty: want,
                }
            }
            x::ExprKind::SizeofType(t) => {
                let want = self.resolve(t, loc);
                let cty = self.to_c(&want, loc);
                let n = self.types.size_of(cty) as i64;
                self.int_val(n, Ty::ULong)
            }
            x::ExprKind::SizeofExpr(inner) => {
                let v = self.expr(inner);
                let n = self.types.size_of(v.e.ty) as i64;
                self.int_val(n, Ty::ULong)
            }
            x::ExprKind::Call(callee, args) => self.call(callee, args, loc),
            x::ExprKind::New { ty, args, count, place } => {
                self.new_expr(ty, args, count.as_deref(), place.as_deref(), loc)
            }
            x::ExprKind::Delete { of, array } => self.delete_expr(of, *array, loc),
            x::ExprKind::Braced(items) => {
                if items.len() == 1 {
                    return self.expr(&items[0]);
                }
                self.fail(loc, "a braced initialiser is only allowed where a type is known");
                self.int_val(0, Ty::Int)
            }
            x::ExprKind::Throw(_) => {
                self.fail(
                    loc,
                    "`throw` needs stack unwinding, which this compiler's code generator does \
                     not emit",
                );
                self.int_val(0, Ty::Int)
            }
        }
    }

    fn name(&mut self, steps: &[x::PathStep], loc: Loc) -> Val {
        let Some(last) = steps.last() else {
            return self.int_val(0, Ty::Int);
        };
        // A CLASS QUALIFIER is answered from that class's own scope:
        // `XMLUtil::NUM_ENTITIES` names something that is not in any scope
        // open here.
        let mut found = self
            .lookup_in_class(steps)
            .or_else(|| self.lookup_pub(&last.name).cloned());
        // A DATA MEMBER HIDES A NAMESPACE-SCOPE NAME inside a member
        // function. Fields are not symbols in this compiler's tables - they
        // live on the class - so an unqualified field was only found AFTER
        // every scope had been searched, and a global of the same name won.
        // `Tracker::depth` and a file-scope `depth` are then two different
        // objects and the constructor writes the wrong one.
        if steps.len() == 1 && matches!(found, None | Some(Sym::Global(..))) {
            if let Some(ci) = self.current.and_then(|i| self.funcs[i].owner) {
                if self.find_field(ci, &last.name).is_some() {
                    let this = self.this_val(ci);
                    if let Some(p) = self.field_place(this, ci, &last.name) {
                        return p;
                    }
                }
                found = found.take();
            }
        }
        match found {
            Some(Sym::Local(i)) => self.local_place(i),
            Some(Sym::Global(sym, t)) => {
                let cty = self.to_c(&t, loc);
                Val {
                    e: c::Expr { kind: c::ExprKind::Global(sym), ty: cty, loc },
                    ty: t,
                }
            }
            Some(Sym::Const(v, t)) => self.int_val(v, t),
            Some(Sym::Funcs(fs)) => {
                // A function used as a value: its address. An overload set
                // with more than one member has no single address.
                if fs.len() != 1 {
                    self.fail(loc, format!("`{}` is overloaded; which one is meant?", last.name));
                    return self.int_val(0, Ty::Int);
                }
                let fi = fs[0];
                // A member function named bare inside its own class is a call
                // on `this`, which `call` handles; as a VALUE it is a pointer
                // to member, which this compiler does not have.
                if self.funcs[fi].owner.is_some() && !self.funcs[fi].is_static {
                    self.fail(loc, "a pointer to a member function is not implemented");
                    return self.int_val(0, Ty::Int);
                }
                let fty = self.fn_c_type_of(fi);
                let t = self.funcs[fi].fn_ty();
                let sym = self.funcs[fi].symbol.clone();
                Val {
                    e: c::Expr { kind: c::ExprKind::Global(sym), ty: fty, loc },
                    ty: t,
                }
            }
            Some(Sym::Type(t)) => {
                self.fail(loc, format!("`{}` is a type, not a value", ty::name_of(&t)));
                self.int_val(0, Ty::Int)
            }
            None => {
                // A member of the enclosing class, written without `this->`.
                if let Some(ci) = self.current.and_then(|i| self.funcs[i].owner) {
                    let this = self.this_val(ci);
                    if let Some(p) = self.field_place(this, ci, &last.name) {
                        return p;
                    }
                }
                self.fail(loc, format!("`{}` has not been declared", last.name));
                self.int_val(0, Ty::Int)
            }
        }
    }

    fn member_value(&mut self, e: &x::Expr) -> Val {
        let x::ExprKind::Member { of, arrow, name, .. } = &e.kind else {
            unreachable!("member_value takes a Member")
        };
        let loc = e.loc;
        let base = self.object_of(of, *arrow, loc);
        let Some(ci) = base.ty.class_of() else {
            self.fail(
                loc,
                format!("{} has no members", ty::name_of(&base.ty)),
            );
            return self.int_val(0, Ty::Int);
        };
        match self.field_place(base, ci, name) {
            Some(p) => p,
            None => {
                self.fail(
                    loc,
                    format!(
                        "`{}` has no member named `{name}`",
                        self.classes.list[ci].qualified()
                    ),
                );
                self.int_val(0, Ty::Int)
            }
        }
    }

    /// The object on the left of a `.` or `->`, as a place of class type.
    fn object_of(&mut self, of: &x::Expr, arrow: bool, loc: Loc) -> Val {
        let base = self.expr(of);
        if !arrow {
            // A class value that is not a place - a call's result - needs an
            // address before a member of it can have one.
            if base.ty.is_class() {
                return self.materialise(base);
            }
            return base;
        }
        let v = self.rvalue(base);
        let Some(inner) = v.ty.target().cloned() else {
            self.fail(loc, format!("`->` on {}, which is not a pointer", ty::name_of(&v.ty)));
            return self.int_val(0, Ty::Int);
        };
        let cty = self.to_c(&inner, loc);
        Val {
            e: c::Expr { kind: c::ExprKind::Deref(Box::new(v.e)), ty: cty, loc },
            ty: inner,
        }
    }

    pub(crate) fn index_val(&mut self, base: Val, idx: Val, loc: Loc) -> Val {
        // An overloaded `[]`.
        if let Some(ci) = base.ty.class_of() {
            let cands = self.methods_named(ci, "operator[]");
            if !cands.is_empty() {
                let args = vec![idx.clone()];
                if let Some(f) = self.pick(&cands, &args, true) {
                    return self.call_method(f, base, args, loc);
                }
            }
        }
        let b = self.rvalue(base);
        let i = self.rvalue(idx);
        let Some(elem) = b.ty.target().cloned() else {
            self.fail(loc, format!("{} cannot be indexed", ty::name_of(&b.ty)));
            return self.int_val(0, Ty::Int);
        };
        let sum = self.ptr_add(b, i, loc);
        let cty = self.to_c(&elem, loc);
        Val {
            e: c::Expr { kind: c::ExprKind::Deref(Box::new(sum.e)), ty: cty, loc },
            ty: elem,
        }
    }

    fn ptr_add(&mut self, p: Val, i: Val, loc: Loc) -> Val {
        let elem = p.ty.target().cloned().unwrap_or(Ty::Void);
        let ecty = self.to_c(&elem, loc);
        let size = self.types.size_of(ecty).max(1) as i64;
        let long = self.types.long_t();
        let i = self.coerce(i, &Ty::Long);
        let scaled = if size == 1 {
            i.e
        } else {
            let k = c::Expr { kind: c::ExprKind::Int(size), ty: long, loc };
            c::Expr {
                kind: c::ExprKind::Bin(c::BinOp::Mul, Box::new(i.e), Box::new(k)),
                ty: long,
                loc,
            }
        };
        let ty = p.e.ty;
        let pt = p.ty.clone();
        Val {
            e: c::Expr {
                kind: c::ExprKind::Bin(c::BinOp::Add, Box::new(p.e), Box::new(scaled)),
                ty,
                loc,
            },
            ty: pt,
        }
    }

    /// The functions of this name, from the MOST DERIVED CLASS THAT DECLARES
    /// IT and no further.
    ///
    /// C++ hides a base's declarations of a name as soon as a derived class
    /// declares that name - the base's are not overloads, they are out of
    /// scope. Collecting the whole chain put them in one set, and
    /// `XMLDocument::Clear` calling `DeleteNode(_unlinked[0])` could pick
    /// `XMLNode::DeleteNode`, a STATIC function of the same signature that
    /// skips the unlinking and the pool bookkeeping. The two differ by a
    /// double free.
    fn methods_named(&self, ci: usize, name: &str) -> Vec<usize> {
        for cj in self.classes.chain(ci) {
            let mut out = Vec::new();
            for m in &self.classes.list[cj].methods {
                if self.funcs[*m].name == name {
                    out.push(*m);
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
        Vec::new()
    }

    fn unary(&mut self, op: &str, of: &x::Expr, loc: Loc) -> Val {
        if op == "&" {
            let v = self.expr(of);
            return self.addr_of(v);
        }
        if op == "*" {
            let v = self.expr(of);
            let v = self.rvalue(v);
            let Some(inner) = v.ty.target().cloned() else {
                self.fail(loc, format!("cannot dereference {}", ty::name_of(&v.ty)));
                return self.int_val(0, Ty::Int);
            };
            let cty = self.to_c(&inner, loc);
            return Val {
                e: c::Expr { kind: c::ExprKind::Deref(Box::new(v.e)), ty: cty, loc },
                ty: inner,
            };
        }
        if op == "++" || op == "--" {
            let place = self.expr(of);
            let cur = self.load(place.clone());
            let one = self.int_val(1, Ty::Int);
            let sum = self.binary_vals(if op == "++" { "+" } else { "-" }, cur, one, loc);
            let sts = self.assign_to(place.clone(), sum, loc);
            return self.stmt_expr(sts, place);
        }
        let v = self.expr(of);
        // An overloaded unary operator.
        if let Some(ci) = v.ty.class_of() {
            let cands = self.methods_named(ci, &format!("operator{op}"));
            if let Some(f) = self.pick(&cands, &[], true) {
                return self.call_method(f, v, Vec::new(), loc);
            }
        }
        let v = self.rvalue(v);
        let (uop, t) = match op {
            "-" => (c::UnOp::Neg, ty::usual(&v.ty, &Ty::Int)),
            "~" => (c::UnOp::BitNot, ty::usual(&v.ty, &Ty::Int)),
            "!" => (c::UnOp::Not, Ty::Bool),
            "+" => return v,
            _ => {
                self.fail(loc, format!("`{op}` is not implemented"));
                return v;
            }
        };
        let v = if matches!(uop, c::UnOp::Not) { v } else { self.coerce(v, &t) };
        let cty = self.to_c(&t, loc);
        Val {
            e: c::Expr { kind: c::ExprKind::Unary(uop, Box::new(v.e)), ty: cty, loc },
            ty: t,
        }
    }

    pub(crate) fn binary_vals(&mut self, op: &str, l: Val, r: Val, loc: Loc) -> Val {
        // AN OVERLOADED OPERATOR IS A CALL, and it is looked for before any
        // conversion: `a + b` on two classes must not become arithmetic.
        if l.ty.class_of().is_some() || r.ty.class_of().is_some() {
            let name = format!("operator{op}");
            if let Some(ci) = l.ty.class_of() {
                let cands = self.methods_named(ci, &name);
                let args = vec![r.clone()];
                if let Some(f) = self.pick(&cands, &args, true) {
                    return self.call_method(f, l, args, loc);
                }
            }
            // A free operator, which is how `operator<<` for a stream is
            // written.
            if let Some(Sym::Funcs(fs)) = self.lookup_pub(&name).cloned() {
                let args = vec![l.clone(), r.clone()];
                if let Some(f) = self.pick(&fs, &args, false) {
                    let fitted = self.fit_args(f, args, loc);
                    return self.direct_call(f, fitted);
                }
            }
            self.fail(
                loc,
                format!(
                    "no `{name}` for {} and {}",
                    ty::name_of(&l.ty),
                    ty::name_of(&r.ty)
                ),
            );
            return self.int_val(0, Ty::Int);
        }
        let l = self.rvalue(l);
        let r = self.rvalue(r);
        // Pointer arithmetic.
        if matches!(op, "+" | "-") && l.ty.is_ptr() {
            if op == "-" && r.ty.is_ptr() {
                let long = self.types.long_t();
                let elem = l.ty.target().cloned().unwrap_or(Ty::Void);
                let ecty = self.to_c(&elem, loc);
                let size = self.types.size_of(ecty).max(1) as i64;
                let diff = c::Expr {
                    kind: c::ExprKind::Bin(c::BinOp::Sub, Box::new(l.e), Box::new(r.e)),
                    ty: long,
                    loc,
                };
                if size == 1 {
                    return Val { e: diff, ty: Ty::Long };
                }
                let k = c::Expr { kind: c::ExprKind::Int(size), ty: long, loc };
                return Val {
                    e: c::Expr {
                        kind: c::ExprKind::Bin(c::BinOp::Div, Box::new(diff), Box::new(k)),
                        ty: long,
                        loc,
                    },
                    ty: Ty::Long,
                };
            }
            let r = if op == "-" {
                let zero = self.int_val(0, Ty::Long);
                let rr = self.coerce(r, &Ty::Long);
                let long = self.types.long_t();
                Val {
                    e: c::Expr {
                        kind: c::ExprKind::Bin(c::BinOp::Sub, Box::new(zero.e), Box::new(rr.e)),
                        ty: long,
                        loc,
                    },
                    ty: Ty::Long,
                }
            } else {
                r
            };
            return self.ptr_add(l, r, loc);
        }
        if matches!(op, "+") && r.ty.is_ptr() {
            return self.ptr_add(r, l, loc);
        }
        let compare = matches!(op, "==" | "!=" | "<" | "<=" | ">" | ">=");
        let logical = matches!(op, "&&" | "||");
        let bop = match op {
            "+" => c::BinOp::Add,
            "-" => c::BinOp::Sub,
            "*" => c::BinOp::Mul,
            "/" => c::BinOp::Div,
            "%" => c::BinOp::Rem,
            "<<" => c::BinOp::Shl,
            ">>" => c::BinOp::Shr,
            "&" => c::BinOp::And,
            "|" => c::BinOp::Or,
            "^" => c::BinOp::Xor,
            "==" => c::BinOp::Eq,
            "!=" => c::BinOp::Ne,
            "<" => c::BinOp::Lt,
            "<=" => c::BinOp::Le,
            ">" => c::BinOp::Gt,
            ">=" => c::BinOp::Ge,
            "&&" => c::BinOp::LogAnd,
            "||" => c::BinOp::LogOr,
            other => {
                self.fail(loc, format!("`{other}` is not implemented"));
                return l;
            }
        };
        let (l, r, t) = if logical {
            (l, r, Ty::Bool)
        } else if l.ty.is_ptr() || r.ty.is_ptr() {
            let t = if compare { Ty::Bool } else { l.ty.clone() };
            (l, r, t)
        } else {
            let common = ty::usual(&l.ty, &r.ty);
            let lc = self.coerce(l, &common);
            let rc = self.coerce(r, &common);
            let t = if compare { Ty::Bool } else { common };
            (lc, rc, t)
        };
        let cty = self.to_c(&t, loc);
        Val {
            e: c::Expr {
                kind: c::ExprKind::Bin(bop, Box::new(l.e), Box::new(r.e)),
                ty: cty,
                loc,
            },
            ty: t,
        }
    }

    /// A call of a member function on an object, virtual or not.
    fn call_method(&mut self, fi: usize, obj: Val, args: Vec<Val>, loc: Loc) -> Val {
        let fitted = self.fit_args(fi, args, loc);
        if self.funcs[fi].is_virtual {
            return self.virtual_call(fi, obj, fitted);
        }
        // A non-virtual member wants `this` as a pointer to ITS class, which
        // for an inherited member is the base subobject - at the same address,
        // so the conversion emits nothing.
        let owner = self.funcs[fi].owner.expect("a member has an owner");
        let obj_ci = obj.ty.class_of().unwrap_or(owner);
        let base = self.base_place(obj, obj_ci, owner);
        let this = self.addr_of(base);
        let mut all = vec![this];
        all.extend(fitted);
        self.direct_call(fi, all)
    }

    /// One of gcc's `__builtin_*` functions.
    ///
    /// Most of them ARE the library function under another name - gcc's own
    /// documentation says `__builtin_memchr` is equivalent to `memchr` - and
    /// libstdc++'s `<cstring>` calls them directly rather than the plain
    /// names, so a compiler that does not know them cannot read that header.
    /// Five of them are the whole of `<cstring>` and five more are
    /// `bits/std_abs.h`.
    ///
    /// The rule is STRIP AND LOOK UP: if the name without the prefix is
    /// declared, this is a call of it. That is not a guess - it is what the
    /// name means. Where it is not declared, a small table carries the
    /// signatures that are stable and documented, and anything else is
    /// REFUSED BY NAME rather than given an invented return type, which is
    /// the defect the C compiler refuses implicit declarations over.
    fn builtin_call(&mut self, name: &str, args: Vec<Val>, loc: Loc) -> Option<Val> {
        let bare = name.strip_prefix("__builtin_")?;
        // THE VARARGS BUILTINS, which are not library calls at all: the C
        // tree has nodes for them and `cc::x86` generates the register save
        // area from the function's own parameter list. gcc's `stdarg.h`
        // defines `va_start`, `va_end` and `va_copy` as calls to these, so a
        // compiler without them cannot compile a variadic function -
        // tinyxml2 has three.
        //
        // A `va_list` is `__va_list_tag[1]`, so using it as a value decays to
        // a pointer to its one element, which is the address all of these
        // want.
        match bare {
            "va_start" => {
                let mut it = args.into_iter();
                let ap = it.next()?;
                let ap = if matches!(ap.ty.bare(), Ty::VaList) {
                    // A `va_list` OBJECT, which decays to the address of its
                    // one element - the same address a `va_list` parameter
                    // already holds.
                    self.addr_of(ap)
                } else {
                    self.rvalue(ap)
                };
                // The second argument names the last named parameter.
                // Nothing is computed from it: the counts come from the
                // function's own parameter list, where they are known.
                let _ = it.next();
                if ap.ty.target().is_none() {
                    self.fail(loc, "`va_start` needs a va_list");
                    return Some(self.int_val(0, Ty::Int));
                }
                return Some(Val {
                    e: c::Expr {
                        kind: c::ExprKind::VaStart(Box::new(ap.e)),
                        ty: c::VOID,
                        loc,
                    },
                    ty: Ty::Void,
                });
            }
            "va_end" => {
                let ap = args.into_iter().next()?;
                let ap = self.rvalue(ap);
                // Nothing to release on this ABI, and the operand is still
                // evaluated because it may have side effects.
                let zero = c::Expr { kind: c::ExprKind::Int(0), ty: c::VOID, loc };
                return Some(Val {
                    e: c::Expr {
                        kind: c::ExprKind::Comma(Box::new(ap.e), Box::new(zero)),
                        ty: c::VOID,
                        loc,
                    },
                    ty: Ty::Void,
                });
            }
            "va_copy" => {
                let mut it = args.into_iter();
                let dst = it.next()?;
                let src = it.next()?;
                let dst = self.rvalue(dst);
                let src = self.rvalue(src);
                let Some(inner) = dst.ty.target().cloned() else {
                    self.fail(loc, "`va_copy` needs two va_lists");
                    return Some(self.int_val(0, Ty::Int));
                };
                let cty = self.to_c(&inner, loc);
                let d = Val {
                    e: c::Expr { kind: c::ExprKind::Deref(Box::new(dst.e)), ty: cty, loc },
                    ty: inner.clone(),
                };
                let sv = Val {
                    e: c::Expr { kind: c::ExprKind::Deref(Box::new(src.e)), ty: cty, loc },
                    ty: inner,
                };
                let sts = self.assign_to(d, sv, loc);
                let zero = c::Expr { kind: c::ExprKind::Int(0), ty: c::VOID, loc };
                return Some(Val {
                    e: c::Expr {
                        kind: c::ExprKind::StmtExpr(sts, Box::new(zero)),
                        ty: c::VOID,
                        loc,
                    },
                    ty: Ty::Void,
                });
            }
            _ => {}
        }
        // The ones that are not a library call at all.
        match bare {
            // A branch hint. Its value is its first argument.
            "expect" | "expect_with_probability" => {
                return args.into_iter().next().map(|v| self.rvalue(v));
            }
            // "is this a compile-time constant" - answered no, which is
            // always a legal answer and never changes what a program means.
            "constant_p" => return Some(self.int_val(0, Ty::Int)),
            "unreachable" | "trap" => {
                let c = self.runtime_call_pub("abort", Vec::new(), Ty::Void);
                return Some(c);
            }
            _ => {}
        }
        if let Some(Sym::Funcs(fs)) = self.lookup_pub(bare).cloned() {
            if let Some(fi) = self.pick(&fs, &args, true) {
                let fitted = self.fit_args(fi, args, loc);
                return Some(self.direct_call(fi, fitted));
            }
        }
        // The signatures that are stable, documented, and not always
        // declared where the builtin is used: `bits/std_abs.h` calls
        // `__builtin_fabs` without `<cmath>` in sight.
        let shape: Option<(Ty, Vec<Ty>)> = match bare {
            "labs" => Some((Ty::Long, vec![Ty::Long])),
            "llabs" => Some((Ty::LongLong, vec![Ty::LongLong])),
            "abs" => Some((Ty::Int, vec![Ty::Int])),
            "fabs" | "fabsl" => Some((Ty::Double, vec![Ty::Double])),
            "fabsf" => Some((Ty::Float, vec![Ty::Float])),
            _ => None,
        };
        let (ret, want) = shape?;
        let mut fitted = Vec::new();
        for (k, a) in args.into_iter().enumerate() {
            match want.get(k) {
                Some(w) => {
                    let w = w.clone();
                    fitted.push(self.coerce(a, &w));
                }
                None => fitted.push(self.rvalue(a)),
            }
        }
        Some(self.runtime_call_pub(bare, fitted, ret))
    }

    fn call(&mut self, callee: &x::Expr, args: &[x::Expr], loc: Loc) -> Val {
        let mut vals: Vec<Val> = Vec::new();
        for a in args {
            let v = self.expr(a);
            vals.push(v);
        }
        match &callee.kind {
            x::ExprKind::Name(steps) => {
                let Some(last) = steps.last() else {
                    return self.int_val(0, Ty::Int);
                };
                if last.name == "__builtin_va_arg" {
                    self.fail(
                        loc,
                        "`va_arg` is not implemented: its second argument is a TYPE, which \
                         this front end's call path cannot carry, and reading the wrong width \
                         off the save area would be a silently wrong value",
                    );
                    return self.int_val(0, Ty::Int);
                }
                if last.name.starts_with("__builtin_")
                    && self.lookup_pub(&last.name).is_none()
                {
                    if let Some(v) = self.builtin_call(&last.name, vals.clone(), loc) {
                        return v;
                    }
                    self.fail(
                        loc,
                        format!(
                            "`{}` is a compiler builtin this compiler does not provide, and \
                             giving it an invented signature would be a wrong-sized return \
                             value rather than a missing one",
                            last.name
                        ),
                    );
                    return self.int_val(0, Ty::Int);
                }
                // A template-id: instantiate.
                if last.had_args {
                    let targs: Vec<Ty> =
                        last.args.iter().map(|a| self.resolve_targ(a, loc)).collect();
                    if let Some(fi) =
                        self.instantiate_fn_pub(&last.name, targs.clone(), loc)
                    {
                        let fitted = self.fit_args(fi, vals, loc);
                        return self.direct_call(fi, fitted);
                    }
                    // SOME of the arguments written and the rest deduced.
                    if let Some(full) =
                        self.infer_targs_from(&last.name, &targs, &vals)
                    {
                        if full.len() != targs.len() {
                            if let Some(fi) =
                                self.instantiate_fn_pub(&last.name, full, loc)
                            {
                                let fitted = self.fit_args(fi, vals, loc);
                                return self.direct_call(fi, fitted);
                            }
                        }
                    }
                    // A MEMBER function template, filed under its class.
                    let here = self.current.and_then(|i| self.funcs[i].owner);
                    if let Some(ci) = here {
                        let key = {
                            let mut k = None;
                            let mut order = Vec::new();
                            self.class_chain_pub(ci, &mut order);
                            for c in order.into_iter().rev() {
                                let cand =
                                    format!("{}::{}", self.classes.list[c].name, last.name);
                                if self.fn_templates_pub(&cand).is_some() {
                                    k = Some(cand);
                                    break;
                                }
                            }
                            k
                        };
                        if let Some(key) = key {
                            if let Some(full) =
                                self.infer_targs_from(&key, &targs, &vals)
                            {
                                if let Some(fi) =
                                    self.instantiate_member_fn(ci, &last.name, full, loc)
                                {
                                    if self.funcs[fi].owner.is_some()
                                        && !self.funcs[fi].is_static
                                    {
                                        let owner =
                                            self.funcs[fi].owner.expect("a member");
                                        let this = self.this_val(owner);
                                        return self.call_method(fi, this, vals, loc);
                                    }
                                    let fitted = self.fit_args(fi, vals, loc);
                                    return self.direct_call(fi, fitted);
                                }
                            }
                        }
                        if let Some(fi) =
                            self.instantiate_member_fn(ci, &last.name, targs, loc)
                        {
                            if self.funcs[fi].owner.is_some() && !self.funcs[fi].is_static {
                                let owner = self.funcs[fi].owner.expect("a member");
                                let this = self.this_val(owner);
                                return self.call_method(fi, this, vals, loc);
                            }
                            let fitted = self.fit_args(fi, vals, loc);
                            return self.direct_call(fi, fitted);
                        }
                    }
                }
                // A CLASS QUALIFIER - `XMLUtil::GetCharacterRef(...)` - is
                // answered from that class's own scope.
                if let Some(Sym::Funcs(fs)) = self.lookup_in_class(steps) {
                    let recv = self.this_const();
                    if let Some(fi) = self.pick_on(&fs, &vals, true, recv) {
                        if self.funcs[fi].owner.is_some() && !self.funcs[fi].is_static {
                            // A qualified call of a NON-static member needs an
                            // object, and the only one in reach is `this` -
                            // which is what `Base::f()` inside a derived
                            // member means.
                            //
                            // AND IT IS NOT A VIRTUAL CALL. Naming the class
                            // is how C++ says "this one, not the override" -
                            // `XMLNode::ParseDeep` from inside
                            // `XMLElement::ParseDeep` would otherwise dispatch
                            // straight back to itself.
                            let ci = self.funcs[fi].owner.expect("a member");
                            let this = self.this_val(ci);
                            let obj_ci = this.ty.class_of().unwrap_or(ci);
                            let base = self.base_place(this, obj_ci, ci);
                            let addr = self.addr_of(base);
                            let fitted = self.fit_args(fi, vals, loc);
                            let mut all = vec![addr];
                            all.extend(fitted);
                            return self.direct_call(fi, all);
                        }
                        let fitted = self.fit_args(fi, vals, loc);
                        return self.direct_call(fi, fitted);
                    }
                }
                // A CONSTRUCTOR CALL SPELLED AS A TYPE: `C(1)`.
                if let Some(Sym::Type(t)) = self.lookup_pub(&last.name).cloned() {
                    if let Some(ci) = t.class_of() {
                        return self.temp_object(ci, vals, loc);
                    }
                    // A conversion written as a function: `int(x)`.
                    if vals.len() == 1 {
                        let v = vals.remove(0);
                        return self.coerce(v, &t);
                    }
                }
                let set = match self.lookup_pub(&last.name).cloned() {
                    Some(Sym::Funcs(fs)) => fs,
                    Some(Sym::Local(i)) => {
                        // A call through a function pointer.
                        let p = self.local_place(i);
                        return self.indirect_call(p, vals, loc);
                    }
                    Some(Sym::Global(sym, t)) if t.as_func().is_some() => {
                        let cty = self.to_c(&t, loc);
                        let v = Val {
                            e: c::Expr { kind: c::ExprKind::Global(sym), ty: cty, loc },
                            ty: t,
                        };
                        return self.indirect_call(v, vals, loc);
                    }
                    _ => {
                        // A function template with its arguments inferred.
                        let targs = self.infer_targs(&last.name, &vals);
                        if let Some(targs) = targs {
                            if let Some(fi) =
                                self.instantiate_fn_pub(&last.name, targs, loc)
                            {
                                let fitted = self.fit_args(fi, vals, loc);
                                return self.direct_call(fi, fitted);
                            }
                        }
                        self.fail(loc, format!("`{}` has not been declared", last.name));
                        return self.int_val(0, Ty::Int);
                    }
                };
                let recv = self.this_const();
                let Some(fi) = self.pick_on(&set, &vals, true, recv) else {
                    self.fail(
                        loc,
                        format!(
                            "no `{}` takes ({})",
                            last.name,
                            vals.iter().map(|v| ty::name_of(&v.ty)).collect::<Vec<_>>().join(", ")
                        ),
                    );
                    return self.int_val(0, Ty::Int);
                };
                // A member function called unqualified inside its own class.
                if self.funcs[fi].owner.is_some() && !self.funcs[fi].is_static {
                    let ci = self.funcs[fi].owner.expect("a member");
                    let this = self.this_val(ci);
                    return self.call_method(fi, this, vals, loc);
                }
                let fitted = self.fit_args(fi, vals, loc);
                self.direct_call(fi, fitted)
            }
            x::ExprKind::Member { of, arrow, name, args: targs, had_args } => {
                let obj = self.object_of(of, *arrow, loc);
                let Some(ci) = obj.ty.class_of() else {
                    // A call through a member that holds a function pointer.
                    self.fail(
                        loc,
                        format!("{} has no member functions", ty::name_of(&obj.ty)),
                    );
                    return self.int_val(0, Ty::Int);
                };
                // An explicit destructor call.
                if name.starts_with('~') {
                    if let Some(d) = self.find_dtor(ci) {
                        return self.call_method(d, obj, Vec::new(), loc);
                    }
                    return self.int_val(0, Ty::Int);
                }
                let recv_const = Some(obj.ty.is_const());
                let cands = self.methods_named(ci, name);
                if cands.is_empty() {
                    // A MEMBER FUNCTION TEMPLATE REACHED THROUGH AN OBJECT:
                    // `pool.create<int>(1)`. A template is not among its
                    // class's methods - it is filed under `Class::name` as
                    // syntax until something instantiates it - so this
                    // lookup found nothing and the message said the class
                    // had no such member, which was never what was wrong.
                    let targs = targs.clone();
                    if let Some(fi) =
                        self.member_template_on(ci, name, &targs, *had_args, &vals, loc)
                    {
                        if self.funcs[fi].is_static {
                            let fitted = self.fit_args(fi, vals, loc);
                            return self.direct_call(fi, fitted);
                        }
                        return self.call_method(fi, obj, vals, loc);
                    }
                    // A member that is a function pointer.
                    if let Some(p) = self.field_place(obj.clone(), ci, name) {
                        if p.ty.as_func().is_some() {
                            return self.indirect_call(p, vals, loc);
                        }
                    }
                    self.fail(
                        loc,
                        format!(
                            "`{}` has no member function named `{name}`",
                            self.classes.list[ci].qualified()
                        ),
                    );
                    return self.int_val(0, Ty::Int);
                }
                let Some(fi) = self.pick_on(&cands, &vals, true, recv_const) else {
                    self.fail(
                        loc,
                        format!(
                            "no `{}::{name}` takes ({})",
                            self.classes.list[ci].qualified(),
                            vals.iter().map(|v| ty::name_of(&v.ty)).collect::<Vec<_>>().join(", ")
                        ),
                    );
                    return self.int_val(0, Ty::Int);
                };
                self.call_method(fi, obj, vals, loc)
            }
            other => {
                let v = self.expr(&x::Expr { kind: other.clone(), loc });
                self.indirect_call(v, vals, loc)
            }
        }
    }

    fn indirect_call(&mut self, f: Val, args: Vec<Val>, loc: Loc) -> Val {
        // A CALLABLE OBJECT IS CALLED THROUGH `operator()`. `f(7)` where `f`
        // is a class - a lambda's closure, or any class with the operator -
        // is a member call on `f` and not a jump through a function pointer,
        // and every path that reaches a call with something that is not a
        // name or a member comes through here. Deciding it in one place is
        // why `f(7)`, `pair.second(7)` and `make()(7)` all work.
        if let Some(ci) = f.ty.deref_ref().class_of() {
            let cands = self.methods_named(ci, "operator()");
            if !cands.is_empty() {
                let recv = Some(f.ty.deref_ref().is_const());
                if let Some(fi) = self.pick_on(&cands, &args, true, recv) {
                    return self.call_method(fi, f, args, loc);
                }
                self.fail(
                    loc,
                    format!(
                        "no `{}::operator()` takes ({})",
                        self.classes.list[ci].qualified(),
                        args.iter().map(|v| ty::name_of(&v.ty)).collect::<Vec<_>>().join(", ")
                    ),
                );
                return self.int_val(0, Ty::Int);
            }
        }
        let v = self.rvalue(f);
        let Some(fty) = v.ty.as_func().cloned() else {
            self.fail(loc, format!("{} is not callable", ty::name_of(&v.ty)));
            return self.int_val(0, Ty::Int);
        };
        let mut fitted = Vec::new();
        for (k, a) in args.into_iter().enumerate() {
            match fty.params.get(k) {
                Some(w) => {
                    let w = w.clone();
                    fitted.push(self.coerce(a, &w));
                }
                None => fitted.push(self.rvalue(a)),
            }
        }
        let rc = self.to_c(&fty.ret, loc);
        let out = Val {
            e: c::Expr {
                kind: c::ExprKind::Call(
                    Box::new(v.e),
                    fitted.into_iter().map(|a| a.e).collect(),
                ),
                ty: rc,
                loc,
            },
            ty: fty.ret,
        };
        self.deref_ret(out)
    }

    /// `C(args)` as a value: a temporary, constructed in place.
    fn temp_object(&mut self, ci: usize, args: Vec<Val>, loc: Loc) -> Val {
        let t = Ty::Class(ci);
        let slot = self.add_local("<temp>", &t, false);
        let place = self.local_place(slot);
        let Some(ctor) = self.pick_ctor(ci, &args) else {
            if args.len() == 1 && args[0].ty.deref_ref().class_of() == Some(ci) {
                return args.into_iter().next().expect("one argument");
            }
            self.fail(
                loc,
                format!(
                    "no constructor of `{}` takes {} argument(s)",
                    self.classes.list[ci].qualified(),
                    args.len()
                ),
            );
            return place;
        };
        let addr = self.addr_of(place.clone());
        let fitted = self.fit_args(ctor, args, loc);
        let mut full = vec![addr];
        full.extend(fitted);
        let call = self.direct_call(ctor, full);
        let ty = place.e.ty;
        Val {
            e: c::Expr {
                kind: c::ExprKind::StmtExpr(
                    vec![c::Stmt::Expr(call.e)],
                    Box::new(place.e),
                ),
                ty,
                loc,
            },
            ty: t,
        }
    }

    // --------------------------------------------------------------- lambdas

    /// A LAMBDA IS A CLASS, AND THAT IS NOT A SHORTCUT - IT IS THE DEFINITION.
    ///
    /// The standard says `[x](int a) { return x + a; }` means a unique class
    /// with a member `x`, a member function `operator()(int) const` holding
    /// the body, and one object of it. Every piece of that already exists in
    /// this compiler: classes, const member functions, and reference members
    /// that hold a pointer and read through it. So there is no closure
    /// machinery to invent; the work is to BUILD the class.
    ///
    /// THREE THINGS THE PARSER COULD NOT DO AND THIS CAN:
    ///
    ///   - THE NAME. A closure type is unique per lambda, and it has to be
    ///     the SAME name in every unit that reads the same inline function or
    ///     the linker sees two types where there is one. It is built from the
    ///     enclosing function's mangled symbol and a counter, so two units
    ///     compiling one header agree and two different functions never
    ///     collide.
    ///   - WHAT `[=]` AND `[&]` CAPTURE: whatever the body names and the
    ///     enclosing function owns. That needs the symbol table.
    ///   - THE RETURN TYPE, with no `-> R` written: the type of the first
    ///     `return`, which means binding the body to find out. See
    ///     `deduce_ret`.
    pub(crate) fn lambda(&mut self, l: &x::Lambda, loc: Loc) -> Val {
        let pnames: Vec<String> = l.params.iter().filter_map(|p| p.name.clone()).collect();
        let mut used: Vec<String> = Vec::new();
        for st in &l.body {
            names_in_stmt(st, &mut used);
        }
        // (name, by reference, where it was written)
        let mut want: Vec<(String, bool, Loc)> = Vec::new();
        for c in &l.captures {
            if c.is_this {
                self.fail(
                    c.loc,
                    "a capture of `this` is not implemented: the body is bound as a member \
                     function of the CLOSURE, so `this` inside it is the closure, and reaching \
                     the enclosing object would mean rewriting every member access in the body \
                     to go through a captured pointer",
                );
                return self.int_val(0, Ty::Int);
            }
            if want.iter().any(|w| w.0 == c.name) {
                self.fail(c.loc, format!("`{}` is captured twice", c.name));
                return self.int_val(0, Ty::Int);
            }
            want.push((c.name.clone(), c.by_ref, c.loc));
        }
        // A DEFAULT CAPTURES WHAT THE BODY NAMES AND THE ENCLOSING FUNCTION
        // OWNS, and nothing else: a global, a type, an enumerator and a
        // function are all named the same way in a body and none of them is
        // captured. Only `Sym::Local` is.
        if let Some(d) = l.default {
            for n in &used {
                if pnames.contains(n) || want.iter().any(|w| w.0 == *n) {
                    continue;
                }
                if !matches!(self.lookup_pub(n), Some(Sym::Local(_))) {
                    continue;
                }
                want.push((n.clone(), d == x::CaptureDefault::Ref, loc));
            }
        }
        // A MEMBER OF THE ENCLOSING CLASS NEEDS `this`, WHICH IS REFUSED
        // ABOVE - so say that here rather than letting the body fail to bind
        // with a message about an undeclared name. This is also what catches
        // a nested lambda reaching for the outer lambda's own capture: the
        // outer closure is the enclosing class.
        if let Some(ci) = self.current.and_then(|i| self.funcs[i].owner) {
            for n in &used {
                if pnames.contains(n) || want.iter().any(|w| w.0 == *n) {
                    continue;
                }
                if matches!(self.lookup_pub(n), Some(Sym::Local(_))) {
                    continue;
                }
                let member = self.find_field(ci, n).is_some()
                    || self
                        .methods_named(ci, n)
                        .iter()
                        .any(|m| !self.funcs[*m].is_static);
                if member {
                    let owner = self.classes.list[ci].qualified();
                    self.fail(
                        loc,
                        format!(
                            "this lambda names `{n}`, which belongs to `{owner}` and so needs a \
                             capture of `this` - and that is not implemented, for the reason a \
                             written `[this]` gives"
                        ),
                    );
                    return self.int_val(0, Ty::Int);
                }
            }
        }
        // THE CAPTURED VARIABLES' TYPES, AND HOW EACH IS HELD.
        let mut fields: Vec<MemberVar> = Vec::new();
        let mut from: Vec<usize> = Vec::new();
        for (n, by_ref, cloc) in &want {
            let Some(Sym::Local(slot)) = self.lookup_pub(n).cloned() else {
                self.fail(
                    *cloc,
                    format!(
                        "`{n}` is not a variable of the enclosing function, so there is nothing \
                         to capture"
                    ),
                );
                return self.int_val(0, Ty::Int);
            };
            // CAPTURING A REFERENCE CAPTURES WHAT IT NAMES. `int &r = n;`
            // captured by copy is a copy of `n`, not of the pointer.
            let t = self.local_ty[slot].deref_ref().clone();
            if !*by_ref && matches!(t.bare(), Ty::Array(..)) {
                self.fail(
                    *cloc,
                    format!(
                        "capturing the array `{n}` by copy is not implemented: an array member \
                         is copied element by element and `store_raw` of one would move the \
                         first element only"
                    ),
                );
                return self.int_val(0, Ty::Int);
            }
            let held = if *by_ref {
                Ty::Ref(Box::new(t))
            } else {
                // `const` COMES OFF A BY-COPY CAPTURE'S MEMBER. The copy is
                // the closure's own object; whether it can be written is the
                // business of `mutable`, which is on `operator()`.
                t.bare().clone()
            };
            fields.push(MemberVar {
                name: n.clone(),
                ty: held,
                hidden: false,
                slot: 0,
                default_init: None,
            });
            from.push(slot);
        }
        // THE CLOSURE'S TYPE.
        let n = self.lambdas;
        self.lambdas += 1;
        let outer = self
            .current
            .map(|i| self.funcs[i].symbol.clone())
            .unwrap_or_else(|| "_".into());
        let cname = format!("__lambda_{outer}_{n}");
        let idx = self.classes.list.len();
        self.classes.list.push(ty::Class {
            name: cname,
            scope: self.path_pub().to_vec(),
            parent: None,
            bases: Vec::new(),
            base_slots: Vec::new(),
            fields,
            methods: Vec::new(),
            is_union: false,
            complete: true,
            targs: Vec::new(),
            tparams: Vec::new(),
            template: None,
            vslots: Vec::new(),
            secondary: Vec::new(),
            record: None,
            as_base: None,
            pod_layout: false,
        });
        self.layout_class_pub(idx, loc);
        // ITS `operator()`. `this` is the first parameter, as it is for every
        // non-static member here, and `const` unless the lambda said
        // `mutable`.
        let written = l.ret.as_ref().map(|t| self.resolve(t, loc));
        let mut params: Vec<(String, Ty)> = Vec::new();
        let mut defaults: Vec<Option<x::Expr>> = Vec::new();
        let this = if l.mutable {
            Ty::Class(idx)
        } else {
            Ty::Const(Box::new(Ty::Class(idx)))
        };
        params.push(("this".into(), Ty::Ptr(Box::new(this))));
        defaults.push(None);
        for (k, p) in l.params.iter().enumerate() {
            let t = self.resolve(&p.ty, loc).decay();
            params.push((p.name.clone().unwrap_or_else(|| format!("<p{k}>")), t));
            defaults.push(p.default.clone());
        }
        let fi = self.funcs.len();
        // A LAMBDA IN AN INLINE FUNCTION IS ITSELF EMITTED BY EVERY UNIT that
        // reads it, and merged by the linker on the strength of the name
        // above. One in an ordinary function is emitted once, by this unit.
        let inline = self.current.map(|i| self.funcs[i].inline).unwrap_or(false);
        let mut g = ty::Func {
            name: "operator()".into(),
            scope: self.path_pub().to_vec(),
            owner: Some(idx),
            ret: written.clone().unwrap_or(Ty::Void),
            params,
            defaults,
            variadic: l.variadic,
            is_static: false,
            is_virtual: false,
            is_ctor: false,
            is_dtor: false,
            konst: !l.mutable,
            extern_c: false,
            inline,
            body: None,
            symbol: String::new(),
            vslot: None,
            vbase: None,
            tparams: Vec::new(),
            targs: Vec::new(),
            pat_ret: None,
            pat_params: None,
            inits: Vec::new(),
            loc,
        };
        g.symbol = Mangler::new(&self.classes).function(&g);
        self.funcs.push(g);
        self.classes.list[idx].methods.push(fi);
        // THE RETURN TYPE, DEDUCED WHERE IT WAS NOT WRITTEN. The mangled name
        // of an ordinary member function does not carry the return type, so
        // this needs no second mangle - the ABI writes it only for a
        // template, which a lambda is not.
        let ret = match written {
            Some(t) => t,
            None => {
                let t = self.deduce_ret(fi, &l.body);
                if t.class_of().is_some_and(|c| self.is_closure(c)) {
                    self.fail(
                        loc,
                        "a lambda that returns another lambda is not implemented: the closure \
                         built while the return type was being deduced is not the one the body \
                         goes on to build, so the two would be different types with one name",
                    );
                    return self.int_val(0, Ty::Int);
                }
                t
            }
        };
        self.funcs[fi].ret = ret;
        // THE BODY IS NOT INSTALLED WHILE A RETURN TYPE IS BEING DEDUCED.
        // Deduction binds a body speculatively and throws the result away; a
        // lambda met during it must leave nothing behind to emit, or the unit
        // carries a function nothing calls - with a name that differs from the
        // real one only by the counter.
        if self.deduce.is_none() {
            self.funcs[fi].body = Some(l.body.clone());
        }
        // THE OBJECT: one local, one store per capture, and the local as the
        // value - the same shape `temp_object` uses for `C(1)`.
        let t = Ty::Class(idx);
        let slot = self.add_local("<closure>", &t, false);
        let place = self.local_place(slot);
        let mut pre: Vec<c::Stmt> = Vec::new();
        for (k, (n, by_ref, _)) in want.iter().enumerate() {
            let src = self.local_place(from[k]);
            if *by_ref {
                // A REFERENCE MEMBER'S SLOT TAKES AN ADDRESS, and writing
                // through `field_place` instead would store it through an
                // uninitialised pointer - G-51's worse half, in a new place.
                let Some(dst) = self.ref_field_slot_place(place.clone(), idx, n) else {
                    self.fail(loc, format!("the capture `{n}` has no member"));
                    return self.int_val(0, Ty::Int);
                };
                let a = self.addr_of(src);
                let st = self.assign_to(dst, a, loc);
                pre.extend(st);
                continue;
            }
            let Some(dst) = self.field_place(place.clone(), idx, n) else {
                self.fail(loc, format!("the capture `{n}` has no member"));
                return self.int_val(0, Ty::Int);
            };
            let st = self.assign_to(dst, src, loc);
            pre.extend(st);
        }
        if pre.is_empty() {
            return place;
        }
        let cty = place.e.ty;
        Val {
            e: c::Expr {
                kind: c::ExprKind::StmtExpr(pre, Box::new(place.e)),
                ty: cty,
                loc,
            },
            ty: t,
        }
    }

    /// THE CLASS WHOSE SUBOBJECT HOLDS THE VTABLE POINTER `ci` USES.
    ///
    /// It is the deepest POLYMORPHIC class in `ci`'s primary chain: that one
    /// introduced the pointer, every class derived from it shares it, and the
    /// ABI puts it at offset zero so the address is the object's own.
    ///
    /// It used to be the last class in `chain(ci)` - the most-base class,
    /// polymorphic or not. That is the same class whenever every base is
    /// polymorphic, which was every case a single-inheritance compiler could
    /// build; `struct D : Plain { virtual void f(); }` is the first shape
    /// where it differs, and there the pointer was read out of `Plain`'s
    /// first member. A virtual call then jumped to whatever integer the
    /// program had put there, which is a segmentation fault at the best and
    /// an arbitrary jump at the worst.
    pub(crate) fn vptr_owner(&self, ci: usize) -> usize {
        self.classes
            .primary_chain(ci)
            .into_iter()
            .filter(|c| self.classes.is_polymorphic(*c))
            .next_back()
            .unwrap_or(ci)
    }

    /// A CAPTURE-LESS CLOSURE AS A PLAIN FUNCTION POINTER.
    ///
    /// `int (*fp)(int) = [](int a) { return a + 1; };` is legal C++ and it is
    /// how a lambda reaches a C callback - `qsort`, a signal handler, a
    /// window procedure. The language allows it only for a lambda that
    /// captures nothing, and the reason is visible in the lowering: the
    /// closure's `operator()` takes `this` first, and a plain function
    /// pointer has nowhere to put it. With no captures there is nothing in
    /// the closure to read, so a small function that calls the operator with
    /// a null `this` has exactly the right signature and exactly the right
    /// behaviour. That is what the ABI's own `_FUN` member does, and this
    /// writes the same thing under a name derived from the operator's.
    ///
    /// `None` where the signature does not line up, so `coerce` falls through
    /// to its ordinary refusal and the reader is told which types did not
    /// match rather than handed a pointer to the wrong function.
    fn closure_as_fn_ptr(&mut self, ci: usize, to: &Ty, loc: Loc) -> Option<Val> {
        let op = self
            .classes
            .list[ci]
            .methods
            .iter()
            .copied()
            .find(|m| self.funcs[*m].name == "operator()")?;
        if !self.classes.list[ci].fields.is_empty() {
            return None;
        }
        let want = to.target()?.as_func()?.clone();
        let f = self.funcs[op].clone();
        let have: Vec<Ty> = f.params.iter().skip(1).map(|p| p.1.clone()).collect();
        if want.params.len() != have.len() {
            return None;
        }
        if want.ret.bare() != f.ret.bare() {
            return None;
        }
        if want
            .params
            .iter()
            .zip(&have)
            .any(|(a, b)| a.bare() != b.bare())
        {
            return None;
        }
        let sym = format!("{}_FUN", f.symbol);
        // ONCE PER CLOSURE, however many times the conversion is written.
        if !self.unit.functions.iter().any(|g| g.name == sym) {
            let saved_locals = std::mem::take(&mut self.locals);
            let saved_refs = std::mem::take(&mut self.refs);
            let saved_ty = std::mem::take(&mut self.local_ty);
            let mut cparams: Vec<c::Param> = Vec::new();
            let this_ty = f.params[0].1.clone();
            let this_cty = self.to_c(&this_ty, loc);
            let mut args = vec![c::Expr {
                kind: c::ExprKind::Cast(Box::new(c::Expr {
                    kind: c::ExprKind::Int(0),
                    ty: this_cty,
                    loc,
                })),
                ty: this_cty,
                loc,
            }];
            for (name, t) in f.params.iter().skip(1) {
                let slot = self.add_local(name, t, true);
                let cty = self.to_c(t, loc);
                cparams.push(c::Param { name: Some(name.clone()), ty: cty });
                let p = c::Expr { kind: c::ExprKind::Local(slot), ty: cty, loc };
                args.push(c::Expr { kind: c::ExprKind::Load(Box::new(p)), ty: cty, loc });
            }
            let ret = self.to_c(&f.ret, loc);
            let cty = self.types.add(c::TyKind::Func(c::FuncTy {
                ret,
                params: cparams,
                variadic: false,
                has_proto: true,
            }));
            let fty = self.fn_c_type_of(op);
            let pty = self.types.ptr(fty);
            let g = c::Expr { kind: c::ExprKind::Global(f.symbol.clone()), ty: fty, loc };
            let callee = c::Expr { kind: c::ExprKind::Addr(Box::new(g)), ty: pty, loc };
            let call = c::Expr {
                kind: c::ExprKind::Call(Box::new(callee), args),
                ty: ret,
                loc,
            };
            let body = if matches!(f.ret, Ty::Void) {
                vec![c::Stmt::Expr(call), c::Stmt::Return(None)]
            } else {
                vec![c::Stmt::Return(Some(call))]
            };
            let nparams = self.locals.len();
            self.unit.functions.push(c::Function {
            // THE C++ FRONT END RECORDS NO DECLARATION SITE FOR A LOCAL,
            // so this is empty and the debug information for a C++ unit
            // describes its functions and not their variables. Named in
            // G-36's entry rather than filled with the function's own line,
            // which would point every local at the signature.
            declared_at: Vec::new(),
                is_comdat: true,
                aliases: Vec::new(),
                name: sym.clone(),
                ty: cty,
                locals: std::mem::take(&mut self.locals),
                params: nparams,
                body,
                is_static: false,
                stack_size: 0,
                loc,
                mentions: Vec::new(),
                from_header: false,
            });
            self.unit.mentions.push(sym.clone());
            self.locals = saved_locals;
            self.refs = saved_refs;
            self.local_ty = saved_ty;
        }
        let cty = self.to_c(to, loc);
        let fty = self.fn_c_type_of(op);
        let g = c::Expr { kind: c::ExprKind::Global(sym), ty: fty, loc };
        let addr = c::Expr { kind: c::ExprKind::Addr(Box::new(g)), ty: cty, loc };
        Some(Val { e: addr, ty: to.clone() })
    }

    /// Whether a class is one of this module's own closure types.
    pub(crate) fn is_closure(&self, ci: usize) -> bool {
        self.classes.list[ci].name.starts_with("__lambda_")
    }

    /// THE TYPE OF A LAMBDA'S FIRST `return`, FOUND BY BINDING THE BODY.
    ///
    /// There is no way around binding it. `return x + a;` has a type only
    /// once `x` is known to be a member of the closure and `a` a parameter,
    /// and that is what binding does - so the body is bound here, the type is
    /// taken, and everything the binding touched is put back. The real pass
    /// over the same body happens later, in `define_all`, with the return type
    /// now known.
    ///
    /// WHAT IS SAVED AND RESTORED IS EVERY PIECE OF PER-FUNCTION STATE, and
    /// the list is exactly `define`'s: the locals, which function is being
    /// bound, the scopes, the pending destructors, the open switches and
    /// loops. What is NOT restored is the type arena and the class and
    /// function tables, because a body may legitimately instantiate a
    /// template and the instantiation is wanted either way. Errors ARE rolled
    /// back: a body that fails to bind here will fail again in the real pass,
    /// and reporting it twice would make one mistake look like two.
    fn deduce_ret(&mut self, fi: usize, body: &[x::Stmt]) -> Ty {
        let locals = std::mem::take(&mut self.locals);
        let refs = std::mem::take(&mut self.refs);
        let local_ty = std::mem::take(&mut self.local_ty);
        let scopes = std::mem::take(&mut self.scopes);
        let dtors = std::mem::take(&mut self.dtors);
        let cases = std::mem::take(&mut self.cases);
        let default = std::mem::take(&mut self.default);
        let marks = std::mem::take(&mut self.loop_marks);
        let current = self.current;
        let labels = self.labels;
        let was = self.deduce.take();
        let errs = self.errors.len();

        self.scopes.push(std::collections::BTreeMap::new());
        self.deduce = Some(None);
        self.set_current(fi);
        self.push();
        let f = self.funcs[fi].clone();
        if let Some(ci) = f.owner {
            self.open_class_scope(ci);
            self.open_class(ci);
        }
        for (name, t) in &f.params {
            let slot = self.add_local(name, t, true);
            self.declare_name(name, Sym::Local(slot));
        }
        for st in body {
            let _ = self.stmt(st);
        }
        // NO `return` AT ALL IS `void`, and that is the language's rule
        // rather than a fallback: `[]{ }` is a lambda returning void.
        let got = self.deduce.take().flatten().unwrap_or(Ty::Void);

        self.locals = locals;
        self.refs = refs;
        self.local_ty = local_ty;
        self.scopes = scopes;
        self.dtors = dtors;
        self.cases = cases;
        self.default = default;
        self.loop_marks = marks;
        self.current = current;
        self.labels = labels;
        self.deduce = was;
        self.errors.truncate(errs);
        got
    }

    fn new_expr(
        &mut self,
        tyx: &x::TypeExpr,
        args: &[x::Expr],
        count: Option<&x::Expr>,
        place: Option<&x::Expr>,
        loc: Loc,
    ) -> Val {
        let t = self.resolve(tyx, loc);
        let cty = self.to_c(&t, loc);
        let size = self.types.size_of(cty).max(1) as i64;
        let pt = Ty::Ptr(Box::new(t.clone()));
        // A PLACEMENT NEW ALLOCATES NOTHING. `operator new(size_t, void*)`
        // returns its second argument, so the allocation IS the pointer that
        // was handed in, and the rest - the constructor, through that pointer
        // - is identical to the ordinary case.
        if let Some(p) = place {
            if count.is_some() {
                self.fail(loc, "a placement `new T[n]` is not implemented");
                return self.int_val(0, Ty::Int);
            }
            let pv = self.expr(p);
            let pv = self.rvalue(pv);
            if pv.ty.target().is_none() {
                self.fail(
                    loc,
                    format!(
                        "a placement `new` needs a pointer, and this is `{}`",
                        ty::name_of(&pv.ty)
                    ),
                );
                return self.int_val(0, Ty::Int);
            }
            let p = self.cast_to(pv, &pt);
            return self.construct_at(p, &t, args, loc);
        }
        if let Some(n) = count {
            let nv = self.expr(n);
            let nv = self.coerce(nv, &Ty::ULong);
            let k = self.int_val(size, Ty::ULong);
            let bytes = self.binary_vals("*", nv, k, loc);
            let raw = self.runtime_call(OP_NEW_ARRAY, vec![bytes], Ty::Ptr(Box::new(Ty::Void)));
            // AN ARRAY OF OBJECTS WITH CONSTRUCTORS would need a loop and the
            // ABI's cookie in front of the block for `delete[]` to know the
            // count. Refused rather than constructed wrongly.
            if t.class_of().is_some() {
                self.fail(
                    loc,
                    "`new T[n]` where T has a constructor is not implemented: the ABI puts a \
                     count in front of the block and `delete[]` reads it",
                );
            }
            return self.cast_to(raw, &pt);
        }
        let k = self.int_val(size, Ty::ULong);
        let raw = self.runtime_call(OP_NEW, vec![k], Ty::Ptr(Box::new(Ty::Void)));
        let p = self.cast_to(raw, &pt);
        self.construct_at(p, &t, args, loc)
    }

    /// Build an object of type `t` at the address `p`, and give back `p`.
    ///
    /// The same code serves an ordinary `new` and a placement one: they
    /// differ only in where the address came from.
    fn construct_at(&mut self, p: Val, t: &Ty, args: &[x::Expr], loc: Loc) -> Val {
        let t = t.clone();
        let pt = Ty::Ptr(Box::new(t.clone()));
        let Some(ci) = t.class_of() else {
            // `new int(5)` - a scalar with an initialiser.
            if args.len() == 1 {
                let slot = self.add_local("<new>", &pt, false);
                let place = self.local_place(slot);
                let mut sts = self.store_raw(place.clone(), p, loc);
                let v = self.expr(&args[0]);
                let target = self.load(place.clone());
                let cty2 = self.to_c(&t, loc);
                let deref = Val {
                    e: c::Expr {
                        kind: c::ExprKind::Deref(Box::new(target.e)),
                        ty: cty2,
                        loc,
                    },
                    ty: t.clone(),
                };
                sts.extend(self.assign_to(deref, v, loc));
                return self.stmt_expr(sts, place);
            }
            return p;
        };
        // A class: hold the pointer, run the constructor through it.
        let slot = self.add_local("<new>", &pt, false);
        let place = self.local_place(slot);
        let mut sts = self.store_raw(place.clone(), p, loc);
        let mut vals = Vec::new();
        for a in args {
            let v = self.expr(a);
            vals.push(v);
        }
        if let Some(ctor) = self.pick_ctor(ci, &vals) {
            let held = self.load(place.clone());
            let fitted = self.fit_args(ctor, vals, loc);
            let mut full = vec![held];
            full.extend(fitted);
            let call = self.direct_call(ctor, full);
            sts.push(c::Stmt::Expr(call.e));
        } else if !vals.is_empty() {
            self.fail(
                loc,
                format!(
                    "no constructor of `{}` takes {} argument(s)",
                    self.classes.list[ci].qualified(),
                    vals.len()
                ),
            );
        }
        self.stmt_expr(sts, place)
    }

    fn delete_expr(&mut self, of: &x::Expr, array: bool, loc: Loc) -> Val {
        let v = self.expr(of);
        let v = self.rvalue(v);
        let mut sts = Vec::new();
        if let Some(inner) = v.ty.target().cloned() {
            if let Some(ci) = inner.class_of() {
                if let Some(d) = self.find_dtor(ci) {
                    let cty = self.to_c(&inner, loc);
                    let obj = Val {
                        e: c::Expr {
                            kind: c::ExprKind::Deref(Box::new(v.e.clone())),
                            ty: cty,
                            loc,
                        },
                        ty: inner,
                    };
                    // A VIRTUAL DESTRUCTOR IS CALLED THROUGH ITS DELETING
                    // SLOT, and that slot frees the storage itself.
                    //
                    // Running the destructor and then freeing THE POINTER WE
                    // HOLD is right only while every subobject shares the
                    // object's address. `delete b`, where `b` points at a
                    // second base, holds an address partway into the object -
                    // so the free was handed a pointer the allocator never
                    // returned, and glibc aborted with `free(): invalid
                    // pointer`. The ABI's deleting destructor exists for
                    // exactly this: it is reached through the same table the
                    // caller can see, and the thunk in that slot moves `this`
                    // back to the top of the object before freeing it.
                    if self.funcs[d].is_virtual && !array {
                        let call = self.delete_through_vtable(d, obj, loc);
                        return Val {
                            e: c::Expr {
                                kind: c::ExprKind::StmtExpr(
                                    vec![c::Stmt::Expr(call.e)],
                                    Box::new(c::Expr {
                                        kind: c::ExprKind::Int(0),
                                        ty: c::VOID,
                                        loc,
                                    }),
                                ),
                                ty: c::VOID,
                                loc,
                            },
                            ty: Ty::Void,
                        };
                    }
                    let call = self.call_method(d, obj, Vec::new(), loc);
                    sts.push(c::Stmt::Expr(call.e));
                }
            }
        }
        let name = if array { OP_DELETE_ARRAY } else { OP_DELETE };
        let p = self.cast_to(v, &Ty::Ptr(Box::new(Ty::Void)));
        let call = self.runtime_call(name, vec![p], Ty::Void);
        sts.push(c::Stmt::Expr(call.e));
        let zero = c::Expr { kind: c::ExprKind::Int(0), ty: c::VOID, loc };
        Val {
            e: c::Expr {
                kind: c::ExprKind::StmtExpr(sts, Box::new(zero)),
                ty: c::VOID,
                loc,
            },
            ty: Ty::Void,
        }
    }

    /// THE DELETING DESTRUCTOR, THROUGH THE VTABLE: slot `vslot + 1`, which
    /// `assign_vslots` reserved beside the complete-object one.
    ///
    /// It takes the receiver and returns nothing, and it is the one call in
    /// this compiler that both destroys and frees - so nothing follows it.
    fn delete_through_vtable(&mut self, d: usize, obj: Val, loc: Loc) -> Val {
        let f = self.funcs[d].clone();
        let ci = f.owner.expect("a destructor is a member");
        let slot = f.vslot.expect("a virtual destructor has a slot") + 1;
        let holder = f.vbase.unwrap_or(ci);
        let root = self.vptr_owner(holder);
        let obj_ci = obj.ty.class_of().unwrap_or(ci);
        let rootp = self.base_place(obj.clone(), obj_ci, root);
        let recv = self.base_place(obj, obj_ci, root);
        let this = self.addr_of(recv);
        let vp = self.types.ptr(c::VOID);
        let vpp = self.types.ptr(vp);
        let vptr_place = c::Expr {
            kind: c::ExprKind::Member(Box::new(rootp.e), 0),
            ty: vpp,
            loc,
        };
        let table = c::Expr { kind: c::ExprKind::Load(Box::new(vptr_place)), ty: vpp, loc };
        let long = self.types.long_t();
        let off = c::Expr { kind: c::ExprKind::Int(8 * slot as i64), ty: long, loc };
        let at = c::Expr {
            kind: c::ExprKind::Bin(c::BinOp::Add, Box::new(table), Box::new(off)),
            ty: vpp,
            loc,
        };
        let cell = c::Expr { kind: c::ExprKind::Deref(Box::new(at)), ty: vp, loc };
        let raw = c::Expr { kind: c::ExprKind::Load(Box::new(cell)), ty: vp, loc };
        let fr = self.types.add(c::TyKind::Func(c::FuncTy {
            ret: c::VOID,
            params: vec![c::Param { name: None, ty: this.e.ty }],
            variadic: false,
            has_proto: true,
        }));
        let frp = self.types.ptr(fr);
        let callee = c::Expr { kind: c::ExprKind::Cast(Box::new(raw)), ty: frp, loc };
        Val {
            e: c::Expr {
                kind: c::ExprKind::Call(Box::new(callee), vec![this.e]),
                ty: c::VOID,
                loc,
            },
            ty: Ty::Void,
        }
    }

    /// A MEMBER FUNCTION TEMPLATE REACHED THROUGH AN OBJECT, with whatever
    /// template arguments were written and the rest deduced from the call.
    ///
    /// The class that FILES the template may be a base, which is why this
    /// walks the chain for the key before asking for the instantiation.
    fn member_template_on(
        &mut self,
        ci: usize,
        name: &str,
        args: &[x::TypeExpr],
        had_args: bool,
        vals: &[Val],
        loc: Loc,
    ) -> Option<usize> {
        let mut order = Vec::new();
        self.class_chain_pub(ci, &mut order);
        let key = order.into_iter().rev().find_map(|c| {
            let cand = format!("{}::{}", self.classes.list[c].name, name);
            self.fn_templates_pub(&cand).map(|_| cand)
        })?;
        let written: Vec<Ty> = if had_args {
            let args = args.to_vec();
            args.iter().map(|a| self.resolve_targ(a, loc)).collect()
        } else {
            Vec::new()
        };
        let full = self
            .infer_targs_from(&key, &written, vals)
            .unwrap_or_else(|| written.clone());
        if full.is_empty() {
            return None;
        }
        self.instantiate_member_fn(ci, name, full, loc)
    }

    /// The template arguments a call implies, by matching each parameter
    /// against the argument in that position.
    fn infer_targs(&mut self, name: &str, args: &[Val]) -> Option<Vec<Ty>> {
        self.infer_targs_from(name, &[], args)
    }

    /// The template arguments a call implies, given the ones WRITTEN OUT.
    ///
    /// `CreateUnlinkedNode<XMLElement>( _elementPool )` writes one of two:
    /// the second comes from the parameter, `MemPoolT<PoolElementSize>&`,
    /// matched against the argument's own `MemPoolT<...>` instantiation.
    /// Requiring every argument to be written refused all twelve of
    /// tinyxml2's calls.
    pub(crate) fn infer_targs_from(
        &mut self,
        name: &str,
        explicit: &[Ty],
        args: &[Val],
    ) -> Option<Vec<Ty>> {
        let cands = self.fn_templates_pub(name)?;
        let d = cands
            .iter()
            .filter(|d| d.params.len() == args.len() && d.tparams.len() >= explicit.len())
            .max_by_key(|d| usize::from(d.body.is_some()))?
            .clone();
        let n = d.tparams.len();
        let tnames: Vec<String> = d.tparams.iter().map(|p| p.name.clone()).collect();
        let mut found: Vec<Option<Ty>> = vec![None; n];
        for (k, t) in explicit.iter().enumerate() {
            if k < n {
                found[k] = Some(t.clone());
            }
        }
        for (p, a) in d.params.iter().zip(args) {
            let pat = p.ty.clone();
            let ty = a.ty.clone();
            self.deduce(&pat, &ty, &tnames, &mut found);
        }
        found.into_iter().collect()
    }

    /// Match a written parameter type against an argument's type, binding
    /// whichever template parameters it names.
    fn deduce(
        &self,
        pat: &x::TypeExpr,
        ty: &Ty,
        names: &[String],
        found: &mut Vec<Option<Ty>>,
    ) {
        match pat {
            x::TypeExpr::Const(i)
            | x::TypeExpr::Volatile(i)
            | x::TypeExpr::Ref(i)
            | x::TypeExpr::RvalueRef(i) => self.deduce(i, ty, names, found),
            x::TypeExpr::Ptr(i) => {
                if let Some(t) = ty.deref_ref().bare().target() {
                    self.deduce(i, t, names, found);
                }
            }
            x::TypeExpr::Path(steps) if steps.len() == 1 && !steps[0].had_args => {
                if let Some(k) = names.iter().position(|n| *n == steps[0].name) {
                    if found.get(k).is_some_and(|v| v.is_none()) {
                        found[k] = Some(ty.deref_ref().bare().clone());
                    }
                }
            }
            // `MemPoolT<PoolElementSize>&` against an argument that IS a
            // `MemPoolT<...>`: the written arguments line up with the
            // instantiation's, one for one.
            x::TypeExpr::Path(steps) if steps.len() == 1 && steps[0].had_args => {
                let Some(ci) = ty.deref_ref().bare().class_of() else { return };
                let cl = &self.classes.list[ci];
                if cl.template.as_deref() != Some(steps[0].name.as_str()) {
                    return;
                }
                let targs = cl.targs.clone();
                for (w, t) in steps[0].args.iter().zip(targs.iter()) {
                    self.deduce(w, t, names, found);
                }
            }
            _ => {}
        }
    }
}

/// Which template parameter a written type names, if it names one directly.
fn tparam_position(t: &x::TypeExpr, names: &[String]) -> Option<usize> {
    match t {
        x::TypeExpr::Path(steps) if steps.len() == 1 && !steps[0].had_args => {
            names.iter().position(|n| *n == steps[0].name)
        }
        x::TypeExpr::Const(i)
        | x::TypeExpr::Volatile(i)
        | x::TypeExpr::Ref(i)
        | x::TypeExpr::RvalueRef(i)
        | x::TypeExpr::Ptr(i) => tparam_position(i, names),
        _ => None,
    }
}

/// Whether one candidate's conversions beat another's.
///
/// ARGUMENT BY ARGUMENT, which is what the language says: a candidate wins
/// when it is no worse on every argument and better on at least one.
/// Comparing only the WORST conversion of each let a bad argument they SHARE
/// hide the one that distinguishes them - `XMLUtil::ToStr(v, buf, BUF_SIZE)`
/// passes an enumerator as the third argument, and with that counted as the
/// worst conversion every overload tied, so the FIRST declared won.
/// `ToStr(bool)` and `ToStr(double)` both became `ToStr(int)`: `true` was
/// written as "1" and 1.5 as "1".
///
/// Where neither is better the first declared is kept. The language calls
/// that ambiguous and refuses it; keeping the first accepts a program another
/// compiler would reject, which is the laxer of the two mistakes.
fn better(new: &[Rank], old: Option<&[Rank]>) -> bool {
    let Some(old) = old else { return true };
    if new.len() != old.len() {
        // Different arity - the one needing fewer defaults wins, which the
        // caller has already filtered for viability.
        return new.len() > old.len();
    }
    let mut any_better = false;
    for (a, b) in new.iter().zip(old.iter()) {
        if a > b {
            return false;
        }
        if a < b {
            any_better = true;
        }
    }
    any_better
}

fn is_place(k: &c::ExprKind) -> bool {
    matches!(
        k,
        c::ExprKind::Local(_)
            | c::ExprKind::Global(_)
            | c::ExprKind::Deref(_)
            | c::ExprKind::Member(..)
    )
}

/// EVERY UNQUALIFIED NAME A STATEMENT WRITES, first use first, no repeats.
///
/// What a capture default captures is decided from this: `[&]` holds whatever
/// the body names and the enclosing function owns, so the names come from the
/// syntax and the ownership from the symbol table. A QUALIFIED name - `C::k`,
/// `std::cout` - is left out, because nothing qualified is a local variable
/// and a default capture never reaches one.
fn names_in_stmt(s: &x::Stmt, out: &mut Vec<String>) {
    match s {
        x::Stmt::Expr(e) => names_in_expr(e, out),
        x::Stmt::DoWhile { body, cond } => {
            names_in_stmt(body, out);
            names_in_expr(cond, out);
        }
        x::Stmt::Local { init, ty, .. } => {
            names_in_type(ty, out);
            match init {
                Some(x::Init::Eq(e)) => names_in_expr(e, out),
                Some(x::Init::Paren(v)) | Some(x::Init::Brace(v)) => {
                    for e in v {
                        names_in_expr(e, out);
                    }
                }
                None => {}
            }
        }
        x::Stmt::Return(e) => {
            if let Some(e) = e {
                names_in_expr(e, out);
            }
        }
        x::Stmt::If { cond, then, other } => {
            names_in_stmt(cond, out);
            names_in_stmt(then, out);
            if let Some(o) = other {
                names_in_stmt(o, out);
            }
        }
        x::Stmt::While { cond, body } => {
            names_in_stmt(cond, out);
            names_in_stmt(body, out);
        }
        x::Stmt::For { init, cond, step, body } => {
            if let Some(i) = init {
                names_in_stmt(i, out);
            }
            if let Some(c) = cond {
                names_in_expr(c, out);
            }
            if let Some(st) = step {
                names_in_expr(st, out);
            }
            names_in_stmt(body, out);
        }
        x::Stmt::RangeFor { over, body, ty, .. } => {
            names_in_type(ty, out);
            names_in_expr(over, out);
            names_in_stmt(body, out);
        }
        x::Stmt::Switch { on, body } => {
            names_in_expr(on, out);
            names_in_stmt(body, out);
        }
        x::Stmt::Case(e, body) => {
            if let Some(e) = e {
                names_in_expr(e, out);
            }
            names_in_stmt(body, out);
        }
        x::Stmt::Block(v) | x::Stmt::Decls(v) => {
            for st in v {
                names_in_stmt(st, out);
            }
        }
        x::Stmt::Label(_, body) => names_in_stmt(body, out),
        x::Stmt::Try { body, catches } => {
            for st in body {
                names_in_stmt(st, out);
            }
            for c in catches {
                for st in &c.body {
                    names_in_stmt(st, out);
                }
            }
        }
        x::Stmt::Break | x::Stmt::Continue | x::Stmt::Goto(_) | x::Stmt::Empty
        | x::Stmt::Deferred(..) => {}
    }
}

/// A TYPE CAN NAME A VARIABLE TOO: `decltype(n)` and `int a[n]` both do, and a
/// capture default that missed them would leave the body naming something the
/// closure does not hold.
fn names_in_type(t: &x::TypeExpr, out: &mut Vec<String>) {
    match t {
        x::TypeExpr::Ptr(i)
        | x::TypeExpr::Ref(i)
        | x::TypeExpr::RvalueRef(i)
        | x::TypeExpr::Const(i)
        | x::TypeExpr::Volatile(i) => names_in_type(i, out),
        x::TypeExpr::Array(i, n) => {
            names_in_type(i, out);
            if let Some(n) = n {
                names_in_expr(n, out);
            }
        }
        x::TypeExpr::DeclType(e) | x::TypeExpr::Value(e) => names_in_expr(e, out),
        x::TypeExpr::Func { ret, params, .. } => {
            names_in_type(ret, out);
            for p in params {
                names_in_type(p, out);
            }
        }
        x::TypeExpr::Path(steps) => {
            for st in steps {
                for a in &st.args {
                    names_in_type(a, out);
                }
            }
        }
        x::TypeExpr::Builtin(_) | x::TypeExpr::Auto => {}
    }
}

fn names_in_expr(e: &x::Expr, out: &mut Vec<String>) {
    match &e.kind {
        x::ExprKind::Name(steps) => {
            if steps.len() == 1 && !out.contains(&steps[0].name) {
                out.push(steps[0].name.clone());
            }
            for st in steps {
                for a in &st.args {
                    names_in_type(a, out);
                }
            }
        }
        x::ExprKind::Paren(i)
        | x::ExprKind::Unary(_, i)
        | x::ExprKind::PostIncDec(_, i)
        | x::ExprKind::SizeofExpr(i)
        | x::ExprKind::Delete { of: i, .. } => names_in_expr(i, out),
        x::ExprKind::Binary(_, a, b)
        | x::ExprKind::Assign(_, a, b)
        | x::ExprKind::Comma(a, b)
        | x::ExprKind::Index(a, b) => {
            names_in_expr(a, out);
            names_in_expr(b, out);
        }
        x::ExprKind::Cond(a, b, c) => {
            names_in_expr(a, out);
            names_in_expr(b, out);
            names_in_expr(c, out);
        }
        x::ExprKind::Call(f, args) => {
            names_in_expr(f, out);
            for a in args {
                names_in_expr(a, out);
            }
        }
        x::ExprKind::Member { of, args, .. } => {
            names_in_expr(of, out);
            for a in args {
                names_in_type(a, out);
            }
        }
        x::ExprKind::Cast(t, i) | x::ExprKind::Reinterpret(t, i) => {
            names_in_type(t, out);
            names_in_expr(i, out);
        }
        x::ExprKind::SizeofType(t) => names_in_type(t, out),
        x::ExprKind::New { ty, args, count, place } => {
            names_in_type(ty, out);
            for a in args {
                names_in_expr(a, out);
            }
            if let Some(c) = count {
                names_in_expr(c, out);
            }
            if let Some(p) = place {
                names_in_expr(p, out);
            }
        }
        x::ExprKind::Braced(v) => {
            for i in v {
                names_in_expr(i, out);
            }
        }
        x::ExprKind::Throw(i) => {
            if let Some(i) = i {
                names_in_expr(i, out);
            }
        }
        // A NESTED LAMBDA'S BODY COUNTS. `[&]{ return [&]{ return n; }(); }`
        // captures `n` in the outer lambda too, because the inner one can
        // only reach it through the outer closure's member.
        x::ExprKind::Lambda(l) => {
            for st in &l.body {
                names_in_stmt(st, out);
            }
            for p in &l.params {
                names_in_type(&p.ty, out);
            }
            if let Some(r) = &l.ret {
                names_in_type(r, out);
            }
            for c in &l.captures {
                if !c.is_this && !out.contains(&c.name) {
                    out.push(c.name.clone());
                }
            }
        }
        x::ExprKind::Int(_)
        | x::ExprKind::IntSuffixed(..)
        | x::ExprKind::UInt(_)
        | x::ExprKind::Float(..)
        | x::ExprKind::Str(_)
        | x::ExprKind::Char(_)
        | x::ExprKind::Bool(_)
        | x::ExprKind::NullPtr
        | x::ExprKind::This => {}
    }
}
