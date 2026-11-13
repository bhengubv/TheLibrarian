//! Binding C++ bodies into the C tree.
//!
//! THE CONVENTION IS THE C PARSER'S, and it has to be: the code generator
//! this feeds reads that tree and no other. A PLACE is a `Local`, a
//! `Global`, a `Deref` or a `Member`; a VALUE is a place wrapped in `Load`,
//! or an array or function decayed to its address. A struct value is the
//! ADDRESS of its storage, which is why `cc::x86::load` of a record emits
//! nothing at all.
//!
//! WHERE C++ DIFFERS, AND WHAT IS DONE ABOUT IT:
//!
//!   - A REFERENCE holds a pointer and reads as the thing. Every use of a
//!     reference-typed name inserts the dereference here, which is the only
//!     place in this compiler that knows `T&` existed.
//!   - A MEMBER may be inherited. The base subobject is a field at offset
//!     zero, so reaching an inherited member is a chain of `Member` steps -
//!     and reaching a base POINTER is nothing at all, because the addresses
//!     coincide.
//!   - A VIRTUAL CALL loads the table from the object, indexes the slot and
//!     calls through it. `cc::x86::call` already does indirect calls, and
//!     already records the fix for an indirect callee being clobbered by its
//!     own arguments.
//!   - A DESTRUCTOR runs at the end of the scope, before a `return`, and
//!     before a `break` or `continue` that leaves the scope. The third is
//!     the one that is easy to miss and is a leak rather than a diagnostic,
//!     so the scopes carry their pending calls and every exit walks them.

use crate::cc::ast as c;
use crate::cc::lex::Loc;

use super::ast::{self as x, Init};
use super::lower::{rank, Lower, Sym};
use super::mangle::Mangler;
use super::ty::{self, Rank, Ty};

/// An expression, with the C++ type the C tree cannot carry.
#[derive(Clone, Debug)]
pub struct Val {
    pub e: c::Expr,
    pub ty: Ty,
}

/// `operator new` and `operator delete` as the ABI names them. They live in
/// libstdc++, which is what makes `new` work without this compiler having a
/// heap of its own.
pub(crate) const OP_NEW: &str = "_Znwm";
pub(crate) const OP_DELETE: &str = "_ZdlPv";
pub(crate) const OP_NEW_ARRAY: &str = "_Znam";
pub(crate) const OP_DELETE_ARRAY: &str = "_ZdaPv";

impl<'a> Lower<'a> {
    // ------------------------------------------------------ the definitions

    pub fn define_all(&mut self) {
        let mut i = 0;
        while i < self.funcs.len() {
            if self.funcs[i].body.is_some() && self.funcs[i].targs.is_empty()
                || (self.funcs[i].body.is_some() && !self.funcs[i].targs.is_empty())
            {
                self.define(i);
            }
            i += 1;
        }
        // THE VTABLES COME LAST, because binding a body can INSTANTIATE a
        // class: `sizeof(MemPoolT<40>)` in a function brings a whole
        // polymorphic class into being, and a pass made before the bodies
        // were read had no entry for it. Its constructor then referred to a
        // vtable this unit never defined, and the linker said so.
        self.emit_vtables();
    }

    /// One class's vtable: two leading slots the ABI puts there, then one
    /// pointer per virtual function.
    ///
    /// The offset-to-top is zero because there is no multiple inheritance
    /// here, and the typeinfo pointer is NULL - which is honest rather than
    /// convenient: a real one needs `_ZTI` objects built out of libstdc++'s
    /// own class hierarchy, and the two things that read it, `dynamic_cast`
    /// and `typeid`, are refused by name.
    fn emit_vtables(&mut self) {
        for ci in 0..self.classes.list.len() {
            let slots = self.classes.list[ci].vslots.clone();
            if slots.is_empty() {
                continue;
            }
            let mut parts: Vec<(u64, c::Init)> = vec![
                (0, c::Init::Bytes(0u64.to_le_bytes().to_vec())),
                (8, c::Init::Bytes(0u64.to_le_bytes().to_vec())),
            ];
            for (k, f) in slots.iter().enumerate() {
                // THE SECOND OF A DESTRUCTOR'S TWO SLOTS is the DELETING
                // destructor: it runs the destructor and then frees the
                // object. `assign_vslots` reserves the pair by putting the
                // same function in both.
                let deleting = self.funcs[*f].is_dtor
                    && k > 0
                    && slots[k - 1] == *f;
                let sym = if deleting {
                    let g = self.funcs[*f].clone();
                    Mangler::new(&self.classes).deleting_dtor(&g)
                } else {
                    self.funcs[*f].symbol.clone()
                };
                if self.funcs[*f].body.is_none() {
                    // A pure virtual with no override reaching here would be
                    // a call into nothing. The ABI puts
                    // `__cxa_pure_virtual` in the slot, which aborts.
                    parts.push((16 + 8 * k as u64, c::Init::Addr("__cxa_pure_virtual".into(), 0)));
                    continue;
                }
                if deleting {
                    self.emit_deleting_dtor(*f, &sym);
                }
                parts.push((16 + 8 * k as u64, c::Init::Addr(sym, 0)));
            }
            let vp = self.types.ptr(c::VOID);
            let arr = self.types.array(vp, Some(2 + slots.len() as u64));
            let name = Mangler::new(&self.classes).vtable(ci);
            self.unit.globals.push(c::Global {
                // A VTABLE IS A COMDAT. Every unit that constructs an object
                // of the class emits one, and the linker keeps a single copy.
                is_comdat: true,
                name,
                ty: arr,
                init: c::Init::Parts(parts),
                is_static: false,
                is_extern: false,
                loc: Loc::new(crate::cc::lex::FileId(0), 0, 0),
            });
        }
    }

    /// The DELETING destructor: run the destructor, then free the object.
    ///
    /// `delete p` through a base pointer calls this slot, so it has to exist
    /// and it has to do both halves. It is written here rather than lowered
    /// from source because there is no source for it.
    fn emit_deleting_dtor(&mut self, fi: usize, sym: &str) {
        let f = self.funcs[fi].clone();
        if f.body.is_none() {
            return;
        }
        // ONCE PER SYMBOL. A derived class that declares no destructor of its
        // own inherits the base's in both of its vtable slots, so the thunk
        // was asked for again for every such class and the assembler refused
        // the second definition.
        if self.unit.functions.iter().any(|g| g.name == sym) {
            return;
        }
        let Some(ci) = f.owner else { return };
        let loc = f.loc;
        let t = Ty::Ptr(Box::new(Ty::Class(ci)));
        let pcty = self.to_c(&t, loc);
        self.locals.clear();
        self.refs.clear();
        self.local_ty.clear();
        let slot = self.add_local("this", &t, true);
        let this = c::Expr {
            kind: c::ExprKind::Local(slot),
            ty: pcty,
            loc,
        };
        let held = c::Expr {
            kind: c::ExprKind::Load(Box::new(this)),
            ty: pcty,
            loc,
        };
        // The complete-object destructor, by its own symbol: NOT a virtual
        // call, or this would call itself.
        let fty = self.fn_c_type_of(fi);
        let pty = self.types.ptr(fty);
        let g = c::Expr { kind: c::ExprKind::Global(f.symbol.clone()), ty: fty, loc };
        let callee = c::Expr { kind: c::ExprKind::Addr(Box::new(g)), ty: pty, loc };
        let destroy = c::Expr {
            kind: c::ExprKind::Call(Box::new(callee), vec![held.clone()]),
            ty: c::VOID,
            loc,
        };
        let vptr = self.types.ptr(c::VOID);
        let raw = c::Expr { kind: c::ExprKind::Cast(Box::new(held)), ty: vptr, loc };
        let fr = self.types.add(c::TyKind::Func(c::FuncTy {
            ret: c::VOID,
            params: vec![c::Param { name: None, ty: vptr }],
            variadic: false,
            has_proto: true,
        }));
        let frp = self.types.ptr(fr);
        let dg = c::Expr { kind: c::ExprKind::Global(OP_DELETE.into()), ty: fr, loc };
        let dcallee = c::Expr { kind: c::ExprKind::Addr(Box::new(dg)), ty: frp, loc };
        let release = c::Expr {
            kind: c::ExprKind::Call(Box::new(dcallee), vec![raw]),
            ty: c::VOID,
            loc,
        };
        let body = vec![c::Stmt::Expr(destroy), c::Stmt::Expr(release)];
        let cty = self.types.add(c::TyKind::Func(c::FuncTy {
            ret: c::VOID,
            params: vec![c::Param { name: Some("this".into()), ty: pcty }],
            variadic: false,
            has_proto: true,
        }));
        self.unit.functions.push(c::Function {
            is_comdat: true,
            aliases: Vec::new(),
            name: sym.to_string(),
            ty: cty,
            locals: std::mem::take(&mut self.locals),
            params: 1,
            body,
            is_static: false,
            stack_size: 0,
            loc,
            mentions: Vec::new(),
            from_header: false,
        });
        self.unit.mentions.push(sym.to_string());
    }

    fn define(&mut self, fi: usize) {
        let f = self.funcs[fi].clone();
        let Some(body) = f.body.clone() else { return };
        self.locals.clear();
        self.refs.clear();
        self.local_ty.clear();
        self.scopes.truncate(1);
        self.dtors.clear();
        self.set_current(fi);
        self.push();
        // A template's parameters are in scope inside its body - a type
        // parameter as a type, and a NON-TYPE one as the value it is. `N` in
        // `T x[N]` is a constant, and declaring it as a type made every body
        // that used one report the parameter where it wanted a number.
        for (k, p) in f.tparams.iter().enumerate() {
            let Some(a) = f.targs.get(k).cloned() else { continue };
            match (&p.ty, a) {
                (Some(vt), Ty::Value(v)) => {
                    self.declare_name(&p.name, Sym::Const(v, vt.clone()))
                }
                (_, a) => self.declare_name(&p.name, Sym::Type(a)),
            }
        }
        // Members of the enclosing class are in scope unqualified - its
        // enumerators, nested types and aliases from the scope kept at the
        // end of `complete_class`, then its methods.
        if let Some(ci) = f.owner {
            self.open_class_scope(ci);
            self.open_class(ci);
        }
        for (name, t) in &f.params {
            let slot = self.add_local(name, t, true);
            self.declare_name(name, Sym::Local(slot));
        }
        let nparams = self.locals.len();
        let mut out: Vec<c::Stmt> = Vec::new();
        // A CONSTRUCTOR DOES THREE THINGS BEFORE ITS BODY: run the base's
        // constructor, install the vtable pointer, and initialise the members
        // its list names. The order is the language's and it matters - a base
        // constructor that calls a virtual function must see the base's own
        // table, so the pointer is installed after it returns.
        if f.is_ctor {
            if let Some(ci) = f.owner {
                out.extend(self.ctor_prologue(ci, fi, &body));
            }
        }
        for s in &body {
            let st = self.stmt(s);
            out.extend(st);
        }
        // A DESTRUCTOR RUNS ITS MEMBERS' AND ITS BASE'S AFTERWARDS.
        if f.is_dtor {
            if let Some(ci) = f.owner {
                out.extend(self.dtor_epilogue(ci));
            }
        }
        let ending = self.pop();
        out.extend(self.run_dtors(&ending));
        let cty = self.fn_c_type(fi);
        // A CONSTRUCTOR AND A DESTRUCTOR HAVE A SECOND NAME, for the base
        // subobject, which a separately compiled derived class calls.
        let aliases = if f.is_ctor || f.is_dtor {
            let g = self.funcs[fi].clone();
            vec![Mangler::new(&self.classes).base_object(&g)]
        } else {
            Vec::new()
        };
        self.unit.functions.push(c::Function {
            is_comdat: f.inline,
            aliases,
            name: f.symbol.clone(),
            ty: cty,
            locals: std::mem::take(&mut self.locals),
            params: nparams,
            body: out,
            // Everything this compiler emits is referred to by something it
            // emits, and the dead-code elimination in `cc::x86::reachable`
            // works from a unit's own token stream - which does not exist
            // here. So every definition is external and kept.
            is_static: false,
            stack_size: 0,
            loc: f.loc,
            mentions: Vec::new(),
            from_header: false,
        });
        // Every symbol this unit defines, so `cc::x86::reachable` keeps it.
        self.unit.mentions.push(f.symbol.clone());
    }

    fn fn_c_type(&mut self, fi: usize) -> c::TypeId {
        let f = self.funcs[fi].clone();
        let ret = self.to_c(&f.ret, f.loc);
        let params = f
            .params
            .iter()
            .map(|p| {
                let ty = self.to_c(&p.1, f.loc);
                c::Param { name: Some(p.0.clone()), ty }
            })
            .collect();
        self.types.add(c::TyKind::Func(c::FuncTy {
            ret,
            params,
            variadic: f.variadic,
            has_proto: true,
        }))
    }

    /// The statements a constructor runs before its own body.
    fn ctor_prologue(&mut self, ci: usize, fi: usize, _body: &[x::Stmt]) -> Vec<c::Stmt> {
        let mut out = Vec::new();
        let this = self.this_val(ci);
        let inits = self.ctor_inits(fi);
        // THE BASE'S CONSTRUCTOR, with the arguments the initialiser list
        // gives it where it names the base: `XMLText( XMLDocument* doc ) :
        // XMLNode( doc ) {}` is how every node in tinyxml2 is built, and a
        // compiler that only ever called the base's DEFAULT constructor left
        // the base half of each object uninitialised - with no error, since a
        // base with no default constructor simply got no call at all.
        if let Some(b) = self.classes.list[ci].bases.first().copied() {
            let bname = self.classes.list[b].name.clone();
            let written = inits.iter().find(|(n, _)| *n == bname).cloned();
            match written {
                Some((_, args)) => {
                    let mut vals: Vec<Val> = Vec::new();
                    for a in &args {
                        let v = self.expr(a);
                        vals.push(v);
                    }
                    let base = self.base_place(this.clone(), ci, b);
                    let addr = self.addr_of(base);
                    match self.pick_ctor(b, &vals) {
                        Some(ctor) => {
                            let fitted = self.fit_args(ctor, vals, self.funcs[fi].loc);
                            let mut full = vec![addr];
                            full.extend(fitted);
                            let call = self.direct_call(ctor, full);
                            out.push(c::Stmt::Expr(call.e));
                        }
                        None => self.fail(
                            self.funcs[fi].loc,
                            format!(
                                "no constructor of `{}` takes {} argument(s)",
                                self.classes.list[b].qualified(),
                                vals.len()
                            ),
                        ),
                    }
                }
                None => {
                    if let Some(ctor) = self.find_ctor(b, 0) {
                        let base = self.base_place(this.clone(), ci, b);
                        let addr = self.addr_of(base);
                        let call = self.direct_call(ctor, vec![addr]);
                        out.push(c::Stmt::Expr(call.e));
                    }
                }
            }
        }
        // The vtable pointer.
        if !self.classes.list[ci].vslots.is_empty() {
            out.push(self.install_vptr(ci, this.clone()));
        }
        // THE MEMBERS, IN DECLARATION ORDER, which is the order the language
        // specifies rather than the order the list happens to be written in.
        //
        // EVERY member with a constructor is constructed, named in the list or
        // not: `Pool<32> _pool;` left out of `Doc() {}` was never initialised
        // at all, and its first use read a stack value as a length.
        let base_name = self.classes.list[ci]
            .bases
            .first()
            .map(|b| self.classes.list[*b].name.clone());
        let fields = self.classes.list[ci].fields.clone();
        for field in &fields {
            let name = field.name.clone();
            let written = inits.iter().find(|(n, _)| *n == name).cloned();
            let place = self.field_place(this.clone(), ci, &name);
            let Some(place) = place else { continue };
            match written {
                Some((_, args)) => {
                    if field.ty.is_class() && !args.is_empty() {
                        // A member with a constructor and arguments for it.
                        let cj = field.ty.class_of().expect("a class member");
                        let mut vals: Vec<Val> = Vec::new();
                        for a in &args {
                            let v = self.expr(a);
                            vals.push(v);
                        }
                        if let Some(ctor) = self.pick_ctor(cj, &vals) {
                            let fitted = self.fit_args(ctor, vals, self.funcs[fi].loc);
                            let addr = self.addr_of(place);
                            let mut full = vec![addr];
                            full.extend(fitted);
                            let call = self.direct_call(ctor, full);
                            out.push(c::Stmt::Expr(call.e));
                            continue;
                        }
                    }
                    if args.len() == 1 {
                        let v = self.expr(&args[0]);
                        let st = self.assign_to(place, v, self.funcs[fi].loc);
                        out.extend(st);
                        continue;
                    }
                    // `_pool()` - named with no arguments is the default
                    // constructor, the same as not naming it at all.
                    if let Some(cj) = field.ty.class_of() {
                        if let Some(ctor) = self.find_ctor(cj, 0) {
                            let addr = self.addr_of(place);
                            let call = self.direct_call(ctor, vec![addr]);
                            out.push(c::Stmt::Expr(call.e));
                        }
                    }
                }
                None => {
                    if let Some(cj) = field.ty.class_of() {
                        if let Some(ctor) = self.find_ctor(cj, 0) {
                            let addr = self.addr_of(place);
                            let call = self.direct_call(ctor, vec![addr]);
                            out.push(c::Stmt::Expr(call.e));
                        }
                    }
                }
            }
        }
        // Anything the list names that is neither the base nor a member.
        for (name, _) in &inits {
            if Some(name) == base_name.as_ref() {
                continue;
            }
            if self.find_field(ci, name).is_none() {
                self.fail(self.funcs[fi].loc, format!("`{name}` is not a member"));
            }
        }
        out
    }

    /// A destructor's tail: every member's destructor in reverse order, then
    /// the base's.
    fn dtor_epilogue(&mut self, ci: usize) -> Vec<c::Stmt> {
        let mut out = Vec::new();
        let this = self.this_val(ci);
        let fields = self.classes.list[ci].fields.clone();
        for f in fields.iter().rev() {
            let Some(cj) = f.ty.class_of() else { continue };
            let Some(d) = self.find_dtor(cj) else { continue };
            if let Some(place) = self.field_place(this.clone(), ci, &f.name) {
                let addr = self.addr_of(place);
                let call = self.direct_call(d, vec![addr]);
                out.push(c::Stmt::Expr(call.e));
            }
        }
        if let Some(b) = self.classes.list[ci].bases.first().copied() {
            if let Some(d) = self.find_dtor(b) {
                let base = self.base_place(this, ci, b);
                let addr = self.addr_of(base);
                let call = self.direct_call(d, vec![addr]);
                out.push(c::Stmt::Expr(call.e));
            }
        }
        out
    }

    fn install_vptr(&mut self, ci: usize, this: Val) -> c::Stmt {
        let loc = Loc::new(crate::cc::lex::FileId(0), 0, 0);
        let name = Mangler::new(&self.classes).vtable(ci);
        let vp = self.types.ptr(c::VOID);
        let vpp = self.types.ptr(vp);
        let arr = self.types.array(vp, None);
        // `&_ZTV1C[2]` - past the offset-to-top and the typeinfo slot, which
        // is where the ABI says a vptr points.
        let g = c::Expr { kind: c::ExprKind::Global(name), ty: arr, loc };
        let base = c::Expr { kind: c::ExprKind::Addr(Box::new(g)), ty: vpp, loc };
        let long = self.types.long_t();
        let k = c::Expr { kind: c::ExprKind::Int(16), ty: long, loc };
        let at = c::Expr {
            kind: c::ExprKind::Bin(c::BinOp::Add, Box::new(base), Box::new(k)),
            ty: vpp,
            loc,
        };
        // The pointer lives at offset zero of the root of the hierarchy, and
        // the root's subobject is at offset zero of this one.
        let root = *self.classes.chain(ci).last().expect("a class is in its own chain");
        let place = self.base_place(this, ci, root);
        let slot = c::Expr {
            kind: c::ExprKind::Member(Box::new(place.e), 0),
            ty: vpp,
            loc,
        };
        c::Stmt::Expr(c::Expr {
            kind: c::ExprKind::Assign(Box::new(slot), Box::new(at)),
            ty: vpp,
            loc,
        })
    }

    // ------------------------------------------------------------ statements

    fn stmt(&mut self, s: &x::Stmt) -> Vec<c::Stmt> {
        match s {
            x::Stmt::Empty => Vec::new(),
            // A body the parser set aside and never came back for. It can
            // only happen if a member function's body escaped
            // `parse_deferred`, and emitting an empty function for it would
            // be a silently wrong program - a call that returns nothing.
            x::Stmt::Deferred(a, b) => {
                self.fail(
                    Loc::new(crate::cc::lex::FileId(0), 0, 0),
                    format!("a member function body (tokens {a}..{b}) was never parsed"),
                );
                Vec::new()
            }
            x::Stmt::Expr(e) => {
                let v = self.expr(e);
                let v = self.discard(v);
                vec![c::Stmt::Expr(v)]
            }
            x::Stmt::Block(b) => {
                self.push();
                let mut out = Vec::new();
                for s in b {
                    out.extend(self.stmt(s));
                }
                let ending = self.pop();
                out.extend(self.run_dtors(&ending));
                vec![c::Stmt::Block(out)]
            }
            x::Stmt::Local { ty, name, init, is_static } => {
                if *is_static {
                    self.static_local(ty, name, init.as_ref())
                } else {
                    self.local(ty, name, init.as_ref())
                }
            }
            x::Stmt::Return(e) => {
                let mut out = Vec::new();
                let want = self.current_ret();
                let v = e.as_ref().map(|x| {
                    let v = self.expr(x);
                    self.coerce(v, &want)
                });
                // EVERY OPEN SCOPE'S DESTRUCTORS RUN FIRST. The value is
                // computed before them, because it may name something about
                // to be destroyed.
                let pending: Vec<(usize, usize)> =
                    self.dtors.iter().flatten().copied().collect();
                let (v, pre) = match v {
                    Some(v) if !pending.is_empty() && !matches!(v.e.kind, c::ExprKind::Int(_)) => {
                        // Held in a temporary, so the destructors cannot
                        // disturb it.
                        let slot = self.add_local("<ret>", &want, false);
                        let place = self.local_place(slot);
                        let st = self.assign_to(place.clone(), v, Loc::new(crate::cc::lex::FileId(0), 0, 0));
                        (Some(self.load(place)), st)
                    }
                    other => (other, Vec::new()),
                };
                out.extend(pre);
                let mut rev = pending;
                rev.reverse();
                out.extend(self.run_dtors(&rev));
                out.push(c::Stmt::Return(v.map(|v| v.e)));
                out
            }
            x::Stmt::If { cond, then, other } => {
                self.push();
                let (c, pre) = self.condition(cond);
                let t = self.stmt(then);
                let o = other.as_ref().map(|s| self.stmt(s));
                let ending = self.pop();
                let mut out = pre;
                out.push(c::Stmt::If(
                    c,
                    Box::new(c::Stmt::Block(t)),
                    o.map(|o| Box::new(c::Stmt::Block(o))),
                ));
                out.extend(self.run_dtors(&ending));
                out
            }
            x::Stmt::While { cond, body } => {
                self.push();
                let (c, pre) = self.condition(cond);
                let mark = self.dtors.len();
                let b = self.in_loop(mark, |me| me.stmt(body));
                let ending = self.pop();
                let mut out = pre;
                out.push(c::Stmt::While(c, Box::new(c::Stmt::Block(b))));
                out.extend(self.run_dtors(&ending));
                out
            }
            x::Stmt::DoWhile { body, cond } => {
                let mark = self.dtors.len();
                let b = self.in_loop(mark, |me| me.stmt(body));
                let c = self.expr(cond);
                let c = self.truth(c);
                vec![c::Stmt::DoWhile(Box::new(c::Stmt::Block(b)), c)]
            }
            x::Stmt::For { init, cond, step, body } => {
                self.push();
                let mut out = Vec::new();
                let i = init.as_ref().map(|s| self.stmt(s)).unwrap_or_default();
                let cnd = cond.as_ref().map(|e| {
                    let v = self.expr(e);
                    self.truth(v)
                });
                let stp = step.as_ref().map(|e| {
                    let v = self.expr(e);
                    self.discard(v)
                });
                let mark = self.dtors.len();
                let b = self.in_loop(mark, |me| me.stmt(body));
                let ending = self.pop();
                out.push(c::Stmt::For(
                    Some(Box::new(c::Stmt::Block(i))),
                    cnd,
                    stp,
                    Box::new(c::Stmt::Block(b)),
                ));
                out.extend(self.run_dtors(&ending));
                out
            }
            x::Stmt::RangeFor { ty, name, over, body } => {
                self.range_for(ty, name, over, body)
            }
            x::Stmt::Switch { on, body } => {
                let v = self.expr(on);
                let v = self.rvalue(v);
                self.cases.push(Vec::new());
                self.default.push(None);
                let b = self.in_loop(self.dtors.len(), |me| me.stmt(body));
                let cases = self.cases.pop().unwrap_or_default();
                let dflt = self.default.pop().unwrap_or(None);
                vec![c::Stmt::Switch(v.e, Box::new(c::Stmt::Block(b)), cases, dflt)]
            }
            x::Stmt::Case(v, body) => {
                let id = self.new_label();
                match v {
                    Some(e) => {
                        let Some(k) = ty::fold(e) else {
                            self.fail(e.loc, "a case label must be a constant");
                            return Vec::new();
                        };
                        if let Some(last) = self.cases.last_mut() {
                            last.push((k, id));
                        }
                        let b = self.stmt(body);
                        vec![c::Stmt::Case(id, Box::new(c::Stmt::Block(b)))]
                    }
                    None => {
                        if let Some(last) = self.default.last_mut() {
                            *last = Some(id);
                        }
                        let b = self.stmt(body);
                        vec![c::Stmt::Default(id, Box::new(c::Stmt::Block(b)))]
                    }
                }
            }
            x::Stmt::Break | x::Stmt::Continue => {
                // The destructors of every scope inside the loop run first.
                let mark = self.loop_marks.last().copied().unwrap_or(0);
                let pending: Vec<(usize, usize)> = self
                    .dtors
                    .iter()
                    .skip(mark)
                    .flatten()
                    .copied()
                    .collect();
                let mut rev = pending;
                rev.reverse();
                let mut out = self.run_dtors(&rev);
                out.push(if matches!(s, x::Stmt::Break) {
                    c::Stmt::Break
                } else {
                    c::Stmt::Continue
                });
                out
            }
            x::Stmt::Goto(n) => vec![c::Stmt::Goto(n.clone())],
            x::Stmt::Label(n, body) => {
                let b = self.stmt(body);
                vec![c::Stmt::Label(n.clone(), Box::new(c::Stmt::Block(b)))]
            }
            x::Stmt::Try { body, .. } => {
                self.fail(
                    body.first()
                        .map(stmt_loc)
                        .unwrap_or(Loc::new(crate::cc::lex::FileId(0), 0, 0)),
                    "try and catch need stack unwinding, which this compiler's code generator \
                     does not emit: there are no CFI directives, no exception table and no \
                     personality routine, and a `try` that quietly caught nothing would be a \
                     wrong program rather than a missing feature",
                );
                Vec::new()
            }
        }
    }

    /// A condition, which may declare: `if (T x = e)`.
    fn condition(&mut self, s: &x::Stmt) -> (c::Expr, Vec<c::Stmt>) {
        match s {
            x::Stmt::Expr(e) => {
                let v = self.expr(e);
                (self.truth(v), Vec::new())
            }
            other => {
                let pre = self.stmt(other);
                // The declared name is the condition's value.
                let last = self.locals.len().saturating_sub(1);
                let place = self.local_place(last);
                let v = self.load(place);
                (self.truth(v), pre)
            }
        }
    }

    fn in_loop<T>(&mut self, mark: usize, f: impl FnOnce(&mut Self) -> T) -> T {
        self.loop_marks.push(mark);
        let out = f(self);
        self.loop_marks.pop();
        out
    }

    /// `for (T x : e)` over an array, which is the one form this lowers.
    fn range_for(
        &mut self,
        tyx: &x::TypeExpr,
        name: &str,
        over: &x::Expr,
        body: &x::Stmt,
    ) -> Vec<c::Stmt> {
        let loc = over.loc;
        let coll = self.expr(over);
        let Ty::Array(elem, Some(n)) = coll.ty.bare().clone() else {
            self.fail(
                loc,
                format!(
                    "a range `for` over {} is not implemented: only an array of known length, \
                     because anything else needs `begin` and `end` and the iterator protocol",
                    ty::name_of(&coll.ty)
                ),
            );
            return Vec::new();
        };
        self.push();
        let islot = self.add_local("<i>", &Ty::Long, false);
        let want = match tyx {
            x::TypeExpr::Auto => (*elem).clone(),
            t => self.resolve(t, loc),
        };
        let vslot = self.add_local(name, &want, false);
        self.declare_name(name, Sym::Local(vslot));
        let iplace = self.local_place(islot);
        let zero = self.int_val(0, Ty::Long);
        let mut out = self.assign_to(iplace.clone(), zero, loc);
        let limit = self.int_val(n as i64, Ty::Long);
        let at = self.load(iplace.clone());
        let cond = self.binary_vals("<", at, limit, loc);
        let one = self.int_val(1, Ty::Long);
        let at = self.load(iplace.clone());
        let next = self.binary_vals("+", at, one, loc);
        let step = self.assign_to(iplace.clone(), next, loc);
        let at = self.load(iplace);
        let item = self.index_val(coll, at, loc);
        let vplace = self.local_place(vslot);
        let mut inner = self.assign_to(vplace, item, loc);
        let mark = self.dtors.len();
        inner.extend(self.in_loop(mark, |me| me.stmt(body)));
        let ending = self.pop();
        inner.extend(self.run_dtors(&ending));
        out.push(c::Stmt::For(
            None,
            Some(self.truth(cond)),
            step.into_iter().next().map(|s| match s {
                c::Stmt::Expr(e) => e,
                _ => unreachable!("an assignment is an expression statement"),
            }),
            Box::new(c::Stmt::Block(inner)),
        ));
        out
    }

    /// One local declaration, with its constructor where it has one.
    /// A FUNCTION-LOCAL `static`: an object with the lifetime of the program
    /// and the name of a local.
    ///
    /// It is emitted as a global, with the ABI's own name for one -
    /// `_ZZ<function>E<name>` - so that two units which both inline the
    /// function share it rather than each keeping a copy.
    ///
    /// Treating it as an ordinary local is not a small difference. `static
    /// const unsigned char bom[] = { 0xef, 0xbb, 0xbf, 0 };` in
    /// `XMLPrinter::PushHeader` became a stack array with no initialiser, and
    /// `Write( reinterpret_cast<const char*>( bom ) )` then took `strlen` of
    /// whatever was on the stack and handed `fwrite` the result. Saving any
    /// document with a byte-order mark crashed.
    ///
    /// A static whose initialiser is not a constant needs a guard variable
    /// and a run-once check; that is REFUSED BY NAME rather than initialised
    /// on every call, which would be a different program.
    fn static_local(
        &mut self,
        tyx: &x::TypeExpr,
        name: &str,
        init: Option<&Init>,
    ) -> Vec<c::Stmt> {
        let loc = Loc::new(crate::cc::lex::FileId(0), 0, 0);
        let t = self.resolve(tyx, loc);
        let t = self.size_from_init(t, init);
        let cty = self.to_c(&t, loc);
        let inline = self.current.map(|i| self.funcs[i].inline).unwrap_or(false);
        let sym = match self.current {
            Some(i) => {
                let f = self.funcs[i].symbol.clone();
                let stem = f.strip_prefix("_Z").unwrap_or(&f);
                format!("_ZZ{stem}E{}{name}", name.len())
            }
            None => format!("_ZL{}{name}", name.len()),
        };
        if t.is_class() {
            self.fail(
                loc,
                format!(
                    "`static {name}` is a local object with a constructor, which needs a                      run-once guard this compiler does not emit"
                ),
            );
            return Vec::new();
        }
        let cinit = match init {
            Some(Init::Eq(e)) => self.static_scalar(e, &t, cty, name, loc),
            Some(Init::Brace(items)) => self.static_aggregate(items, &t, name, loc),
            Some(Init::Paren(items)) => self.static_aggregate(items, &t, name, loc),
            None => c::Init::None,
        };
        self.unit.globals.push(c::Global {
            is_comdat: inline,
            name: sym.clone(),
            ty: cty,
            init: cinit,
            is_static: !inline,
            is_extern: false,
            loc,
        });
        self.declare_name(name, Sym::Global(sym, t));
        Vec::new()
    }

    fn local(&mut self, tyx: &x::TypeExpr, name: &str, init: Option<&Init>) -> Vec<c::Stmt> {
        let loc = Loc::new(crate::cc::lex::FileId(0), 0, 0);
        // `auto` takes the initialiser's type, so the initialiser is bound
        // first - which is the one case where the order is forced.
        let (t, pre) = match tyx {
            x::TypeExpr::Auto => {
                let Some(Init::Eq(e)) = init else {
                    self.fail(loc, format!("`auto {name}` needs an initialiser"));
                    return Vec::new();
                };
                let v = self.expr(e);
                (v.ty.deref_ref().clone(), Some(v))
            }
            t => {
                let ty = self.resolve(t, loc);
                (self.size_from_init(ty, init), None)
            }
        };
        let slot = self.add_local(name, &t, false);
        self.declare_name(name, Sym::Local(slot));
        let place = self.local_place(slot);
        // A REFERENCE LOCAL HOLDS AN ADDRESS and is initialised with one.
        //
        // INTO THE SLOT, not through it. `local_place` of a reference is the
        // place the reference NAMES - a dereference of the slot - which is
        // right for every use of it and wrong for this one: storing the
        // address through it made `const Entity& entity = entities[i];` copy
        // the sixteen bytes of the Entity to whatever the uninitialised slot
        // happened to hold. The write landed in a caller's stack frame, 681
        // bytes above this function's, and corrupted an object three frames
        // up. Nothing reported anything.
        if t.is_ref() {
            let Some(Init::Eq(e)) = init else {
                self.fail(loc, format!("`{name}` is a reference and must be initialised"));
                return Vec::new();
            };
            let v = self.expr(e);
            let addr = self.addr_of(v);
            let slot_place = self.ref_slot_place(slot);
            return self.store_raw(slot_place, addr, loc);
        }
        if let Some(cj) = t.class_of() {
            if let Some(d) = self.find_dtor(cj) {
                if let Some(last) = self.dtors.last_mut() {
                    last.push((slot, d));
                }
            }
            let args: Vec<x::Expr> = match init {
                Some(Init::Paren(a)) | Some(Init::Brace(a)) => a.clone(),
                Some(Init::Eq(e)) => vec![e.clone()],
                None => Vec::new(),
            };
            // A single initialiser of the same class is a copy, not a
            // constructor call, unless a matching constructor exists.
            let mut vals = Vec::new();
            for a in &args {
                let v = self.expr(a);
                vals.push(v);
            }
            if let Some(ctor) = self.pick_ctor(cj, &vals) {
                // THROUGH `fit_args`, LIKE EVERY OTHER CALL. Without it a
                // copy constructor - whose parameter is `const T&` - was
                // handed the object's BYTES where it expected a pointer, and
                // read `o.n` through whatever that happened to be. `Tracked b
                // = a;` compiled without a word and crashed.
                let fitted = self.fit_args(ctor, vals, loc);
                let addr = self.addr_of(place);
                let mut full = vec![addr];
                full.extend(fitted);
                let call = self.direct_call(ctor, full);
                return vec![c::Stmt::Expr(call.e)];
            }
            if vals.len() == 1 && vals[0].ty.deref_ref().class_of() == Some(cj) {
                return self.assign_to(place, vals.remove(0), loc);
            }
            if !vals.is_empty() {
                self.fail(
                    loc,
                    format!(
                        "no constructor of `{}` takes {} argument(s)",
                        self.classes.list[cj].qualified(),
                        vals.len()
                    ),
                );
            }
            return Vec::new();
        }
        let mut out = Vec::new();
        match init {
            Some(Init::Eq(e)) => {
                let v = match pre {
                    Some(v) => v,
                    None => self.expr(e),
                };
                out.extend(self.assign_to(place, v, loc));
            }
            Some(Init::Brace(items)) | Some(Init::Paren(items)) => {
                if let Ty::Array(elem, _) = t.bare().clone() {
                    out.push(c::Stmt::Zero(slot));
                    for (k, it) in items.iter().enumerate() {
                        let v = self.expr(it);
                        let idx = self.int_val(k as i64, Ty::Long);
                        let base = self.local_place(slot);
                        let el = self.index_val(base, idx, loc);
                        let want = (*elem).clone();
                        let v = self.coerce(v, &want);
                        out.extend(self.store_raw(el, v, loc));
                    }
                } else if items.len() == 1 {
                    let v = self.expr(&items[0]);
                    out.extend(self.assign_to(place, v, loc));
                } else if items.is_empty() {
                    out.push(c::Stmt::Zero(slot));
                }
            }
            None => {}
        }
        out
    }

    fn run_dtors(&mut self, pending: &[(usize, usize)]) -> Vec<c::Stmt> {
        let mut out = Vec::new();
        for (slot, d) in pending.iter().rev() {
            let place = self.local_place(*slot);
            let addr = self.addr_of(place);
            let call = self.direct_call(*d, vec![addr]);
            out.push(c::Stmt::Expr(call.e));
        }
        out
    }
}

fn stmt_loc(s: &x::Stmt) -> Loc {
    match s {
        x::Stmt::Expr(e) | x::Stmt::Return(Some(e)) => e.loc,
        _ => Loc::new(crate::cc::lex::FileId(0), 0, 0),
    }
}

/// How well a set of arguments matches a function, worst conversion first, so
/// two candidates compare by their worst step as the standard requires.
pub fn score(classes: &super::ty::Classes, want: &[Ty], give: &[Val]) -> Option<Vec<Rank>> {
    if want.len() != give.len() {
        return None;
    }
    let mut out = Vec::with_capacity(want.len());
    for (w, g) in want.iter().zip(give) {
        out.push(rank(classes, &g.ty, w)?);
    }
    Some(out)
}
