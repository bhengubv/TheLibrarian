//! Resolving C++ and lowering it to the C compiler's tree.
//!
//! ONE PASS OVER THE SYNTAX, TWO OVER THE DECLARATIONS. Everything is
//! declared before any body is bound, because a member function may name a
//! member declared below it and a function may call one defined later. That
//! is the same reason the C# binder in this project separates `declare` from
//! `bind_all`, and the same shape.
//!
//! WHAT A C++ CONSTRUCT BECOMES:
//!
//!   a member function      a free function whose first parameter is `this`
//!   a constructor          a function returning void, called after the
//!                          object's storage exists
//!   a destructor           the same, called at the end of the scope
//!   a reference            a pointer, with the dereference inserted at
//!                          every use - which is where `T&` stops existing
//!   a virtual function     a slot in a table, and a call through it
//!   a vtable               an array of pointers in `.data`, with the two
//!                          leading slots the Itanium ABI puts there
//!   a base class           a member at offset zero, so a pointer to the
//!                          derived object is already a pointer to the base
//!   a template             nothing, until it is used; then a function or a
//!                          class with the arguments substituted in and the
//!                          arguments in its mangled name
//!
//! THE LAYOUT RULES ARE SYSTEM V's AND THEY ARE WRITTEN TWICE IN THIS
//! PROJECT, which is worth saying out loud: `cc::parse::layout` does it for
//! C and `layout` below does it for C++, because the C one is a method on a
//! parser that is mid-parse. They must agree, and the thing that holds them
//! together is `cc::ast::Types::size_of` - both ask it rather than computing
//! sizes of their own.

use std::collections::BTreeMap;

use crate::cc::ast as c;
use crate::cc::lex::{Error, Loc, Sources};

use super::ast::{self as x, Init, TypeExpr};
use super::mangle::{expr_op_code, Arg, Bound, Mangler, PExpr, Pat};
use super::ty::{self, Class, Classes, EnumDef, FnTy, Func, MemberVar, Rank, TParamTy, Ty};

fn err(loc: Loc, m: impl Into<String>) -> Error {
    Error { loc, message: m.into() }
}

/// What a name means.
#[derive(Clone, Debug)]
pub enum Sym {
    Local(usize),
    /// A namespace-scope object, by its symbol and type.
    Global(String, Ty),
    /// An enumerator.
    Const(i64, Ty),
    /// A type name.
    Type(Ty),
    /// Every function of this name, by index.
    Funcs(Vec<usize>),
}

pub struct Lower<'a> {
    pub types: c::Types,
    pub unit: c::Unit,
    pub classes: Classes,
    pub funcs: Vec<Func>,
    /// The class templates and function templates, by name, as syntax.
    pub(crate) class_templates: BTreeMap<String, x::ClassDecl>,
    /// The EXPLICIT SPECIALISATIONS of each class template, as written.
    ///
    /// A full specialisation names every argument, so selecting one is a
    /// lookup: resolve its arguments and compare them with the ones asked
    /// for. The partial form, which needs real matching, is refused in the
    /// parser where the two can be told apart.
    pub(crate) class_specs: BTreeMap<String, Vec<x::ClassDecl>>,
    /// Where each class template was DECLARED.
    ///
    /// An instantiation belongs to the scope the template was written in, not
    /// to the scope that first used it. Taking the scope from the use site
    /// made `MemPoolT<40>` a member of `tinyxml2` in one translation unit and
    /// of the global namespace in another, so the two mangled names differed
    /// and the linker could not match them - and which name a unit produced
    /// depended on where the first use happened to be.
    pub(crate) class_template_scope: BTreeMap<String, Vec<String>>,
    /// Where each function template was declared - see
    /// `class_template_scope`, which this is the other half of.
    pub(crate) fn_template_scope: BTreeMap<String, Vec<String>>,
    /// The value of each `const` integral global that had a constant
    /// initialiser, by symbol, for use in later constant expressions.
    pub(crate) global_consts: BTreeMap<String, i64>,
    /// Each class's own scope, kept after its body closed - see the note at
    /// the end of `complete_class`.
    pub(crate) class_scopes: BTreeMap<usize, BTreeMap<String, Sym>>,
    /// `__va_list_tag[1]`, built on first use.
    pub(crate) va_list: Option<c::TypeId>,
    pub(crate) fn_templates: BTreeMap<String, Vec<x::FnDecl>>,
    /// Instantiations already made, so `Box<int>` is one class however many
    /// times it is written.
    pub(crate) class_insts: BTreeMap<(String, Vec<Ty>), usize>,
    pub(crate) fn_insts: BTreeMap<(String, Vec<Ty>), usize>,
    pub(crate) scopes: Vec<BTreeMap<String, Sym>>,
    /// Namespaces open through `using namespace`.
    pub(crate) opens: Vec<Vec<String>>,
    /// The namespace path being declared into.
    pub(crate) path: Vec<String>,
    pub(crate) src: &'a Sources,
    /// The function being bound.
    pub(crate) locals: Vec<c::Local>,
    /// Which locals are REFERENCES, so a use inserts the dereference. The
    /// local itself holds a pointer.
    pub(crate) refs: Vec<bool>,
    /// The C++ type of each local, which the C tree cannot carry.
    pub(crate) local_ty: Vec<Ty>,
    pub(crate) current: Option<usize>,
    /// Destructors to run at the end of each open scope, innermost last.
    pub(crate) dtors: Vec<Vec<(usize, usize)>>,
    pub(crate) strings: usize,
    /// The case labels of each open switch, and its default, collected while
    /// its body is bound because a `case` may be anywhere inside it.
    pub(crate) cases: Vec<Vec<(i64, usize)>>,
    pub(crate) default: Vec<Option<usize>>,
    /// The scope depth at each enclosing loop or switch, so a `break` knows
    /// which scopes' destructors it is leaving.
    pub(crate) loop_marks: Vec<usize>,
    pub(crate) labels: usize,
    /// NAMESPACE-SCOPE OBJECTS THAT HAVE TO BE CONSTRUCTED BEFORE `main`, in
    /// the order they were declared, as `(symbol, class, constructor
    /// arguments)`.
    ///
    /// Collected while the globals are lowered and turned into one function
    /// per translation unit by `emit_static_init`, whose symbol goes into
    /// `c::Unit::init_array`. The order matters within a unit and the standard
    /// leaves it unspecified between units, so this records what it can
    /// promise and nothing more.
    pub(crate) static_ctors: Vec<(String, usize, Vec<x::Expr>)>,
    /// HOW MANY CLOSURE TYPES THIS UNIT HAS BUILT, which is what makes each
    /// one's name unique within its enclosing function - see `exprs::lambda`.
    pub(crate) lambdas: usize,
    /// SET WHILE A LAMBDA'S RETURN TYPE IS BEING DEDUCED, holding the type of
    /// the first `return` once one has been bound.
    ///
    /// The outer `Option` is the mode and the inner one the answer. In this
    /// mode a `return` binds its expression and records the type instead of
    /// converting the value to a return type that is not known yet, and the
    /// statement itself produces nothing: the pass is speculative and
    /// `exprs::deduce_ret` throws its output away.
    pub(crate) deduce: Option<Option<Ty>>,
    pub errors: Vec<String>,
}

impl<'a> Lower<'a> {
    pub fn new(src: &'a Sources) -> Lower<'a> {
        Lower {
            types: c::Types::new(),
            unit: c::Unit::default(),
            classes: Classes::new(),
            funcs: Vec::new(),
            class_templates: BTreeMap::new(),
            class_specs: BTreeMap::new(),
            class_template_scope: BTreeMap::new(),
            fn_template_scope: BTreeMap::new(),
            global_consts: BTreeMap::new(),
            class_scopes: BTreeMap::new(),
            va_list: None,
            fn_templates: BTreeMap::new(),
            class_insts: BTreeMap::new(),
            fn_insts: BTreeMap::new(),
            scopes: vec![BTreeMap::new()],
            opens: Vec::new(),
            path: Vec::new(),
            src,
            locals: Vec::new(),
            refs: Vec::new(),
            local_ty: Vec::new(),
            current: None,
            dtors: Vec::new(),
            strings: 0,
            cases: Vec::new(),
            default: Vec::new(),
            loop_marks: Vec::new(),
            labels: 0,
            static_ctors: Vec::new(),
            lambdas: 0,
            deduce: None,
            errors: Vec::new(),
        }
    }

    pub(crate) fn fail(&mut self, loc: Loc, m: impl Into<String>) {
        let mut m = m.into();
        // WHERE A REFUSAL CAME FROM, on request. A message that names the
        // types but not the step that wanted them sends the reader hunting
        // through the lowering; `LIBRARIAN_TRACE=1` says which call asked.
        if std::env::var_os("LIBRARIAN_TRACE").is_some() {
            m.push_str(&format!("
{}", std::backtrace::Backtrace::force_capture()));
        }
        self.errors.push(if self.src.is_empty() {
            m
        } else {
            format!("{}: {m}", self.src.where_is(loc))
        });
    }

    // ------------------------------------------------------------- scopes

    pub(crate) fn push(&mut self) {
        self.scopes.push(BTreeMap::new());
        self.dtors.push(Vec::new());
    }

    pub(crate) fn pop(&mut self) -> Vec<(usize, usize)> {
        self.scopes.pop();
        self.dtors.pop().unwrap_or_default()
    }

    pub(crate) fn declare_pub(&mut self, name: &str, s: Sym) {
        self.declare(name, s)
    }

    pub(crate) fn lookup_pub(&self, name: &str) -> Option<&Sym> {
        self.lookup(name)
    }

    /// The syntax of a function template, for argument inference.
    pub(crate) fn fn_templates_pub(&self, name: &str) -> Option<Vec<super::ast::FnDecl>> {
        self.fn_templates.get(name).cloned()
    }

    pub(crate) fn instantiate_fn_pub(
        &mut self,
        name: &str,
        args: Vec<Ty>,
        loc: Loc,
    ) -> Option<usize> {
        self.instantiate_fn(name, args, loc)
    }

    /// Bring a class's own names into the scope now open, bases first so a
    /// derived name shadows the one it hides.
    pub(crate) fn open_class_scope(&mut self, ci: usize) {
        let mut order = Vec::new();
        self.class_chain(ci, &mut order);
        for c in order {
            let Some(cap) = self.class_scopes.get(&c).cloned() else {
                continue;
            };
            let scope = self.scopes.last_mut().expect("a scope is always open");
            for (k, v) in cap {
                scope.insert(k, v);
            }
        }
    }

    pub(crate) fn class_chain_pub(&self, ci: usize, out: &mut Vec<usize>) {
        self.class_chain(ci, out)
    }

    /// `ci` and its bases, most-base first.
    fn class_chain(&self, ci: usize, out: &mut Vec<usize>) {
        if out.contains(&ci) {
            return;
        }
        let bases: Vec<usize> = self.classes.list[ci].bases.clone();
        for b in bases {
            self.class_chain(b, out);
        }
        out.push(ci);
    }

    /// A name written with a CLASS qualifier: `XMLUtil::GetCharacterRef`.
    ///
    /// `None` when the qualifier is not a class - a namespace qualifier is
    /// resolved by the flat table, because this compiler keeps one set of
    /// names per scope and a namespace's names stay in it.
    pub(crate) fn lookup_in_class(&mut self, steps: &[x::PathStep]) -> Option<Sym> {
        if steps.len() < 2 {
            return None;
        }
        let owner = steps[steps.len() - 2].clone();
        let last = &steps[steps.len() - 1].name.clone();
        // A TEMPLATE-ID CAN BE THE QUALIFIER: `Vec<const char*,10>::Cell` is
        // a nested type of an instantiation, and the instantiation has to
        // exist before it can be looked inside. Taking the qualifier as a
        // plain name found the TEMPLATE, which is not a type, and the nested
        // name resolved to nothing.
        let loc = Loc::new(crate::cc::lex::FileId(0), 0, 0);
        let args: Vec<Ty> = if owner.had_args {
            owner.args.iter().map(|a| self.resolve_targ(a, loc)).collect()
        } else {
            Vec::new()
        };
        // A TEMPLATE NAMING ITSELF IS NOT AN INSTANTIATION. `MemPoolT<
        // ITEM_SIZE >::Clear()` written inside MemPoolT refers to the one
        // being completed, and `ITEM_SIZE` there is the PARAMETER - a
        // constant, not a type. Instantiating on it built a second class
        // whose parameter was bound as a type, and the template's own body
        // then reported `ITEM_SIZE` as a type where it wanted a value.
        let open = args.iter().any(|a| a.is_open());
        let ci = if owner.had_args && !open {
            self.instantiate_class(&owner.name, args, loc)?
        } else {
            match self.lookup(&owner.name) {
                Some(Sym::Type(t)) => t.class_of()?,
                _ => return None,
            }
        };
        let mut order = Vec::new();
        self.class_chain(ci, &mut order);
        // Most derived first, so an override is found before what it hides.
        for c in order.into_iter().rev() {
            // ITS METHODS FIRST. A class's own member functions are not in
            // the scope that `complete_class` kept - they live on the class -
            // and without this `XMLNode::ParseDeep(p, ...)`, written inside
            // `XMLElement::ParseDeep` to call the BASE's version, fell back
            // to the flat table and found the DERIVED one. The element parser
            // then re-entered itself on the text it should have handed to the
            // node parser, and the document failed to parse with an error
            // four frames away from the cause.
            let named: Vec<usize> = self.classes.list[c]
                .methods
                .iter()
                .copied()
                .filter(|m| &self.funcs[*m].name == last)
                .collect();
            if !named.is_empty() {
                return Some(Sym::Funcs(named));
            }
            if let Some(s) = self.class_scopes.get(&c).and_then(|m| m.get(last)) {
                return Some(s.clone());
            }
        }
        None
    }

    fn declare(&mut self, name: &str, s: Sym) {
        let scope = self.scopes.last_mut().expect("a scope is always open");
        // Two functions of one name are an overload set rather than a
        // replacement, which is the single most invasive difference from C:
        // the C parser's table holds one symbol per name and an insert
        // silently wins.
        match (scope.get_mut(name), &s) {
            (Some(Sym::Funcs(have)), Sym::Funcs(add)) => {
                for f in add {
                    if !have.contains(f) {
                        have.push(*f);
                    }
                }
            }
            _ => {
                scope.insert(name.to_string(), s);
            }
        }
    }

    fn lookup(&self, name: &str) -> Option<&Sym> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    // ------------------------------------------------------- declaring

    pub fn run(&mut self, unit: &x::Unit) -> Result<(), Error> {
        self.declare_items(&unit.items);
        self.define_all();
        // AFTER the bodies, because the constructors this calls have to exist
        // as functions before anything can call them.
        self.emit_static_init();
        Ok(())
    }

    fn declare_items(&mut self, items: &[x::Item]) {
        // TWO PASSES, AND THE FIRST ONE REGISTERS NAMES ONLY.
        //
        // Declaring every class fully before anything else lets a function
        // signature name a class defined below it - and breaks every class
        // whose MEMBERS use a typedef defined above it, because the typedefs
        // had not been reached. `struct _IO_FILE { __off_t _offset; }` in
        // glibc's `struct_FILE.h` is eighteen of those in one header.
        //
        // So the first pass only says "this name is a type", which is all the
        // grammar and a forward reference need, and the second completes the
        // definitions IN SOURCE ORDER alongside the typedefs. That is the
        // order the language specifies and the only one that serves both.
        self.register_names(items);
        for it in items {
            match it {
                x::Item::Class(d) => {
                    // A specialisation is registered by `register_names` and
                    // has nothing to declare until it is used.
                    if d.spec.is_some() || !d.tparams.is_empty() || d.forward {
                        continue;
                    }
                    self.complete_class(d, Vec::new(), None);
                }
                x::Item::Enum(d) => self.declare_enum(d),
                x::Item::Alias { name, ty } => {
                    let t = self.resolve(ty, Loc::new(crate::cc::lex::FileId(0), 0, 0));
                    self.declare(name, Sym::Type(t));
                }
                x::Item::Namespace { name, items } => {
                    if !name.is_empty() {
                        self.path.push(name.clone());
                    }
                    // The names were registered by the outer pass, so this is
                    // the completing half only.
                    for inner in items {
                        self.declare_one(inner);
                    }
                    if !name.is_empty() {
                        self.path.pop();
                    }
                }
                x::Item::Using { path, whole_namespace } => {
                    if *whole_namespace {
                        self.opens.push(path.clone());
                    }
                }
                x::Item::Function(f) => {
                    if !f.tparams.is_empty() {
                        // A MEMBER TEMPLATE IS FILED UNDER ITS CLASS, the
                        // same key `complete_class` uses for the declaration
                        // inside the class body - so the out-of-line
                        // definition, which is the half that has the BODY,
                        // joins the declaration rather than sitting under a
                        // bare name nothing looks up.
                        let key = match f.qualifier.last() {
                            Some(c) => format!("{c}::{}", f.name),
                            None => f.name.clone(),
                        };
                        self.fn_template_scope
                            .entry(key.clone())
                            .or_insert_with(|| self.path.clone());
                        self.fn_templates.entry(key).or_default().push(f.clone());
                        continue;
                    }
                    self.declare_fn(f, None, Vec::new());
                }
                x::Item::Var { ty, name, init, is_static, is_extern, qualifier, inline } => {
                    self.declare_global(
                        ty,
                        name,
                        init.as_ref(),
                        *is_static,
                        *is_extern,
                        qualifier,
                        *inline,
                    );
                }
            }
        }
    }

    /// The FIRST pass: every class, struct and union name becomes a type,
    /// with no members and no layout. A template is remembered as syntax
    /// instead, because there is nothing to register until it is used.
    fn register_names(&mut self, items: &[x::Item]) {
        for it in items {
            match it {
                x::Item::Class(d) => {
                    if d.spec.is_some() {
                        self.class_specs
                            .entry(d.name.clone())
                            .or_default()
                            .push(d.clone());
                        continue;
                    }
                    if !d.tparams.is_empty() {
                        self.class_templates.insert(d.name.clone(), d.clone());
                        self.class_template_scope
                            .insert(d.name.clone(), self.path.clone());
                        continue;
                    }
                    self.register_class_name(&d.name, d.is_union);
                }
                x::Item::Namespace { name, items } => {
                    if !name.is_empty() {
                        self.path.push(name.clone());
                    }
                    self.register_names(items);
                    if !name.is_empty() {
                        self.path.pop();
                    }
                }
                _ => {}
            }
        }
    }

    /// Register a class NAME as an incomplete type, if it is not one already.
    fn register_class_name(&mut self, name: &str, is_union: bool) -> usize {
        if let Some(Sym::Type(t)) = self.lookup(name) {
            if let Some(i) = t.class_of() {
                return i;
            }
        }
        let idx = self.classes.list.len();
        self.classes.list.push(Class {
            name: name.to_string(),
            scope: self.path.clone(),
            parent: None,
            bases: Vec::new(),
            base_slots: Vec::new(),
            fields: Vec::new(),
            methods: Vec::new(),
            is_union,
            complete: false,
            targs: Vec::new(),
            tparams: Vec::new(),
            template: None,
            vslots: Vec::new(),
            secondary: Vec::new(),
            record: None,
            as_base: None,
            pod_layout: false,
        });
        self.declare(name, Sym::Type(Ty::Class(idx)));
        idx
    }

    /// The second pass, for one item.
    fn declare_one(&mut self, it: &x::Item) {
        let one = std::slice::from_ref(it);
        for it in one {
            match it {
                x::Item::Class(d) => {
                    // A specialisation is registered by `register_names` and
                    // has nothing to declare until it is used.
                    if d.spec.is_some() || !d.tparams.is_empty() || d.forward {
                        continue;
                    }
                    self.complete_class(d, Vec::new(), None);
                }
                x::Item::Enum(d) => self.declare_enum(d),
                x::Item::Alias { name, ty } => {
                    let t = self.resolve(ty, Loc::new(crate::cc::lex::FileId(0), 0, 0));
                    self.declare(name, Sym::Type(t));
                }
                x::Item::Namespace { name, items } => {
                    if !name.is_empty() {
                        self.path.push(name.clone());
                    }
                    self.register_names(items);
                    for inner in items {
                        self.declare_one(inner);
                    }
                    if !name.is_empty() {
                        self.path.pop();
                    }
                }
                x::Item::Using { path, whole_namespace } => {
                    if *whole_namespace {
                        self.opens.push(path.clone());
                    }
                }
                x::Item::Function(f) => {
                    if !f.tparams.is_empty() {
                        // A MEMBER TEMPLATE IS FILED UNDER ITS CLASS, the
                        // same key `complete_class` uses for the declaration
                        // inside the class body - so the out-of-line
                        // definition, which is the half that has the BODY,
                        // joins the declaration rather than sitting under a
                        // bare name nothing looks up.
                        let key = match f.qualifier.last() {
                            Some(c) => format!("{c}::{}", f.name),
                            None => f.name.clone(),
                        };
                        self.fn_template_scope
                            .entry(key.clone())
                            .or_insert_with(|| self.path.clone());
                        self.fn_templates.entry(key).or_default().push(f.clone());
                        continue;
                    }
                    self.declare_fn(f, None, Vec::new());
                }
                x::Item::Var { ty, name, init, is_static, is_extern, qualifier, inline } => {
                    self.declare_global(
                        ty,
                        name,
                        init.as_ref(),
                        *is_static,
                        *is_extern,
                        qualifier,
                        *inline,
                    );
                }
            }
        }
    }

    fn declare_enum(&mut self, d: &x::EnumDecl) {
        let idx = self.classes.enums.len();
        self.classes.enums.push(EnumDef {
            name: if d.name.is_empty() { format!("<anon{idx}>") } else { d.name.clone() },
            scope: self.path.clone(),
            values: Vec::new(),
        });
        let t = Ty::Enum(idx);
        let mut next = 0i64;
        for (n, v) in &d.values {
            if let Some(e) = v {
                // `enum { ITEMS_PER_BLOCK = (4*1024)/ITEM_SIZE }` - an
                // enumerator may be written in terms of a template
                // parameter, so this needs the symbol table too.
                let e = e.clone();
                match self.const_eval(&e) {
                    Some(k) => next = k,
                    None => self.fail(d.loc, format!("`{n}` is not a constant")),
                }
            }
            self.classes.enums[idx].values.push((n.clone(), next));
            self.declare(n, Sym::Const(next, t.clone()));
            next += 1;
        }
        if !d.name.is_empty() {
            self.declare(&d.name, Sym::Type(t));
        }
    }

    /// Declare a class: its fields, its methods' signatures, its layout and
    /// its vtable slots.
    fn complete_class(
        &mut self,
        d: &x::ClassDecl,
        targs: Vec<Ty>,
        template: Option<String>,
    ) -> usize {
        // The first pass may already hold this name, in which case its
        // members are what is still missing. A template instantiation never
        // went through that pass, so it makes its own entry.
        let existing = if targs.is_empty() && template.is_none() {
            match self.lookup(&d.name) {
                Some(Sym::Type(t)) => t.class_of().filter(|i| !self.classes.list[*i].complete),
                _ => None,
            }
        } else {
            None
        };
        let idx = match existing {
            Some(i) => i,
            None => {
                let i = self.classes.list.len();
                self.classes.list.push(Class {
                    name: d.name.clone(),
                    scope: self.path.clone(),
                    parent: None,
                    bases: Vec::new(),
            base_slots: Vec::new(),
                    fields: Vec::new(),
                    methods: Vec::new(),
                    is_union: d.is_union,
                    complete: false,
                    targs: targs.clone(),
                    tparams: Vec::new(),
                    template,
                    vslots: Vec::new(),
            secondary: Vec::new(),
                    record: None,
            as_base: None,
            pod_layout: false,
                });
                self.declare(&d.name, Sym::Type(Ty::Class(i)));
                i
            }
        };
        // THE RECORD EXISTS BEFORE THE MEMBERS DO.
        //
        // `struct _IO_FILE { struct _IO_FILE *_chain; };` needs a pointer to
        // itself while it is still being laid out, and `to_c` of a class with
        // no record reported it incomplete - so every self-referential struct
        // failed, which is most of glibc's. The id is handed out empty and
        // `layout_class` fills in the same one.
        if self.classes.list[idx].record.is_none() {
            let qname = self.classes.list[idx].qualified();
            let r = self.types.new_record(Some(qname), d.is_union);
            let id = self.types.add(c::TyKind::Record(r));
            self.classes.list[idx].record = Some(id);
        }
        // A template's parameters are types while its members are resolved -
        // except a NON-TYPE parameter, which is a constant and is declared as
        // one, so that `ITEM_SIZE` can be used as the value it is.
        self.push();
        let written = d.tparams.clone();
        let mut tps: Vec<TParamTy> = Vec::new();
        for (k, p) in written.iter().enumerate() {
            // THE PARAMETER'S OWN TYPE, where it is a non-type one. It is
            // what `ITEM_SIZE` means as a value inside the body, and what
            // the ABI writes the argument with - see `ty::TParamTy`.
            let pt = p.ty.clone().map(|w| self.resolve(&w, d.loc));
            let t = targs.get(k).cloned().unwrap_or(Ty::Param(k));
            match t {
                Ty::Value(v) => {
                    let vt = pt.clone().unwrap_or(Ty::ULong);
                    self.declare(&p.name, Sym::Const(v, vt));
                }
                t => self.declare(&p.name, Sym::Type(t)),
            }
            tps.push(TParamTy { name: p.name.clone(), ty: pt });
        }
        self.classes.list[idx].tparams = tps;

        for b in &d.bases {
            let t = self.resolve(b, d.loc);
            match t.class_of() {
                Some(bi) => self.classes.list[idx].bases.push(bi),
                None => self.fail(d.loc, "a base class must be a class"),
            }
        }
        // THE PRIMARY BASE HAS TO BE THE ONE WRITTEN FIRST.
        //
        // The ABI puts the primary base - the first base that has a vtable -
        // at offset zero, ahead of every other base, so that a pointer to it
        // and a pointer to the object are the same address and one vtable
        // pointer serves both. This compiler lays bases out IN THE ORDER
        // WRITTEN, which agrees with the ABI in every case but one: a
        // polymorphic base written after a non-polymorphic one. There the ABI
        // reorders and this does not, so the two would disagree about where
        // every member of both bases lives - and an object built by one and
        // read by the other would read the wrong bytes with nothing to say
        // so. It is refused instead, and the program can swap the two bases.
        if self.classes.list[idx].bases.len() > 1 {
            let bases = self.classes.list[idx].bases.clone();
            let first_poly = bases.iter().position(|b| self.classes.is_polymorphic(*b));
            if let Some(k) = first_poly {
                if k != 0 {
                    let name = self.classes.list[bases[k]].qualified();
                    self.fail(
                        d.loc,
                        format!(
                            "`{name}` has virtual functions and is not the first base, which is not implemented: \
                             the ABI places the primary base at offset zero, ahead of the bases \
                             written before it, and this compiler lays them out in the order \
                             written - write `{name}` first"
                        ),
                    );
                }
            }
        }

        // THE ACCESS IN EFFECT, which starts at the keyword's default -
        // private for `class`, public for `struct` and `union` - and changes
        // at every `public:` or `private:`. It is read for one reason: a
        // private or protected non-static data member stops the class being
        // a POD, and a non-POD base's tail padding is reusable by whatever
        // derives from it. See `ty::Class::as_base`.
        let mut access = if d.is_class { x::Access::Private } else { x::Access::Public };
        // Fields, then methods: a method's signature may name a field's type.
        for m in &d.members {
            match m {
                x::Member::Field { ty, name, is_static, init } => {
                    let t = self.resolve(ty, d.loc);
                    if *is_static {
                        // A static data member is a namespace-scope object
                        // whose name happens to be qualified.
                        let mut scope = self.path.clone();
                        scope.push(d.name.clone());
                        let sym = Mangler::new(&self.classes).variable(&scope, name);
                        let cty = self.to_c(&t, d.loc);
                        self.unit.globals.push(c::Global {
                            // A static data member has ONE definition.
                            is_comdat: false,
                            align: None,
                            name: sym.clone(),
                            ty: cty,
                            init: c::Init::None,
                            is_static: false,
                            is_extern: init.is_none(),
                            loc: d.loc,
                        });
                        self.declare(name, Sym::Global(sym, t));
                        continue;
                    }
                    self.classes.list[idx].fields.push(MemberVar {
                        name: name.clone(),
                        ty: t,
                        hidden: access != x::Access::Public,
                        slot: 0,
                        // KEPT, not dropped. See `MemberVar::default_init`:
                        // dropping it here was G-49.
                        default_init: init.clone(),
                    });
                }
                x::Member::Class(inner) => {
                    // A FORWARD DECLARATION WRITTEN INSIDE A CLASS BODY names
                    // a type in the ENCLOSING scope, not a nested one.
                    // `struct _IO_FILE { struct _IO_marker *_markers; };` is
                    // how glibc declares three of them, and treating them as
                    // nested classes left every one unknown.
                    if inner.forward {
                        self.register_class_name(&inner.name, inner.is_union);
                        continue;
                    }
                    if inner.tparams.is_empty() {
                        self.path.push(d.name.clone());
                        let child = self.complete_class(inner, Vec::new(), None);
                        self.path.pop();
                        self.classes.list[child].parent = Some(idx);
                    }
                }
                x::Member::Enum(e) => {
                    // A NESTED ENUM'S SCOPE INCLUDES ITS CLASS, because that
                    // is what its mangled name says:
                    // `XMLPrinter::EscapeAposCharsInAttributes` as a
                    // parameter is `NS0_27EscapeAposCharsInAttributesE`,
                    // where `S0_` is `tinyxml2::XMLPrinter`. Recording only
                    // the namespace made it `NS_27...`, which substitutes
                    // `tinyxml2` alone - one symbol out of 105, and the last
                    // one the linker was still asking for.
                    self.path.push(d.name.clone());
                    self.declare_enum(e);
                    self.path.pop();
                }
                x::Member::Alias { name, ty } => {
                    let t = self.resolve(ty, d.loc);
                    self.declare(name, Sym::Type(t));
                }
                x::Member::Access(a) => access = *a,
                x::Member::Method(_) => {}
            }
        }
        for m in &d.members {
            if let x::Member::Method(f) = m {
                if !f.tparams.is_empty() {
                    self.fn_templates
                        .entry(format!("{}::{}", d.name, f.name))
                        .or_default()
                        .push(f.clone());
                    continue;
                }
                let fi = self.declare_fn(f, Some(idx), targs.clone());
                if let Some(fi) = fi {
                    if !targs.is_empty() {
                        self.funcs[fi].inline = true;
                    }
                    self.classes.list[idx].methods.push(fi);
                }
            }
        }
        // THE CLASS'S OWN SCOPE IS KEPT, not thrown away.
        //
        // Its enumerators, nested types, aliases and static members were
        // declared in this scope, and two places need them again: the body
        // of a member written OUT OF LINE, where `NEEDS_FLUSH` is in scope
        // without a qualifier, and a QUALIFIED name from anywhere else, as
        // in `XMLUtil::GetCharacterRef(...)`. Dropping the scope at the
        // closing brace made both of those undeclared names, and tinyxml2
        // writes about a hundred of them.
        if let Some(mut cap) = self.scopes.last().cloned() {
            // NOT THE CLASS'S OWN NAME. A constructor is declared under it,
            // and keeping that entry would shadow the TYPE inside every
            // member - `return Vec2(..)` becomes a call of a void function,
            // which `open_class` already learned the hard way.
            cap.remove(&d.name);
            self.class_scopes.insert(idx, cap);
        }
        self.pop();
        self.assign_vslots(idx);
        // BEFORE `implicit_ctor`, which declares a constructor - and a class
        // with a constructor is not a POD, so asking afterwards would answer
        // about a class the program did not write.
        self.set_pod_layout(idx);
        self.implicit_ctor(idx, d.loc);
        self.layout_class(idx, d.loc);
        // AFTER THE LAYOUT, because where a secondary group's base sits in
        // the object is a question only the layout can answer.
        self.place_secondaries(idx);
        self.classes.list[idx].complete = true;
        idx
    }

    /// Which vtable slot each virtual function occupies.
    ///
    /// A derived class starts from its base's table and OVERRIDES the slot
    /// whose name and parameters match. Matching on the mangled name would be
    /// wrong - a derived override has a different mangled name, because the
    /// class in it differs - so the comparison is on the source name and the
    /// parameter types.
    fn assign_vslots(&mut self, idx: usize) {
        let bases = self.classes.list[idx].bases.clone();
        let base = bases.first().copied().filter(|b| self.classes.is_polymorphic(*b));
        let mut slots: Vec<usize> = match base {
            Some(b) => self.classes.list[b].vslots.clone(),
            None => Vec::new(),
        };
        // ONE SECONDARY GROUP PER POLYMORPHIC BASE AFTER THE PRIMARY ONE,
        // each starting as a copy of that base's own table. An override found
        // below replaces the entry in the group it belongs to, and the entries
        // it does not touch stay the base's - which are already right for a
        // receiver that is a pointer to that base.
        let mut groups: Vec<ty::Secondary> = Vec::new();
        for b in bases.iter().skip(1).copied() {
            if !self.classes.is_polymorphic(b) {
                continue;
            }
            groups.push(ty::Secondary {
                base: b,
                offset: 0,
                slots: self.classes.list[b].vslots.clone(),
                at: 0,
            });
        }
        let methods = self.classes.list[idx].methods.clone();
        for m in methods {
            // AN OVERRIDE IS VIRTUAL WHETHER OR NOT IT SAYS SO. C++ makes a
            // function virtual if it overrides one, and reading only the
            // keyword left every override out of the table: the base's own
            // function stayed in the slot, so `shapes[0]->area()` called
            // `Shape::area` and returned 0 for every shape. The match is on
            // the SOURCE name and the parameters, never on the mangled name -
            // an override's mangled name differs, because the class in it
            // does.
            let sig: Vec<Ty> = self.funcs[m]
                .params
                .iter()
                .skip(usize::from(!self.funcs[m].is_static))
                .map(|p| p.1.clone())
                .collect();
            let name = self.funcs[m].name.clone();
            let is_dtor = self.funcs[m].is_dtor;
            let konst = self.funcs[m].konst;
            let found = slots.iter().position(|s| {
                let g = &self.funcs[*s];
                let gsig: Vec<Ty> = g
                    .params
                    .iter()
                    .skip(usize::from(!g.is_static))
                    .map(|p| p.1.clone())
                    .collect();
                // A destructor overrides a destructor whatever it is called:
                // `~Square` and `~Shape` are different names for the same
                // slot.
                //
                // AND `const` IS PART OF THE SIGNATURE. `virtual XMLText*
                // ToText()` and `virtual const XMLText* ToText() const` are
                // TWO virtual functions with two slots, and matching on the
                // name and parameters alone collapsed them into one. Every
                // slot after the pair then shifted, so a virtual call went to
                // a different function - XMLNode declares six such pairs, and
                // the first call through one of them crashed.
                ((g.is_dtor && is_dtor) || (g.name == name && g.konst == konst))
                    && gsig == sig
            });
            // THE SAME QUESTION, ASKED OF EACH SECONDARY GROUP. A method
            // that overrides one of a second base's virtual functions keeps
            // THAT base's slot number, and the entry in that group becomes
            // this function - reached through a thunk, because a caller
            // holding a pointer to the second base is pointing into the
            // middle of the object and the override expects the top of it.
            //
            // A DESTRUCTOR IS NOT ONE OF THESE CASES, even though it matches
            // in every group. Its slot is the primary table's, because a
            // `delete` through a pointer to the most-derived type dispatches
            // there; the secondary groups get the same destructor through a
            // thunk, which the loop at the end of this function installs. So
            // the groups are not searched for it at all.
            let mut in_group: Vec<(usize, usize)> = Vec::new();
            for (g, grp) in groups.iter().enumerate().filter(|_| !is_dtor) {
                let hit = grp.slots.iter().position(|s| {
                    let gf = &self.funcs[*s];
                    let gsig: Vec<Ty> = gf
                        .params
                        .iter()
                        .skip(usize::from(!gf.is_static))
                        .map(|p| p.1.clone())
                        .collect();
                    ((gf.is_dtor && is_dtor) || (gf.name == name && gf.konst == konst))
                        && gsig == sig
                });
                if let Some(k) = hit {
                    in_group.push((g, k));
                }
            }
            // OVERRIDING THE SAME FUNCTION IN TWO BASES NEEDS TWO SLOTS FOR
            // ONE FUNCTION, and `Func::vslot` holds one. The ABI's answer is
            // a second entry and a second thunk; this compiler's is to say so
            // rather than pick a base and dispatch the other one wrongly.
            if in_group.len() > 1 || (found.is_some() && !in_group.is_empty()) {
                let qn = self.classes.list[idx].qualified();
                self.fail(
                    self.funcs[m].loc,
                    format!(
                        "`{qn}::{name}` overrides a virtual function in more than one base, which is not implemented: each base's table wants its own slot for it and a function here records one"
                    ),
                );
            }
            if found.is_none() {
                if let Some((g, k)) = in_group.first().copied() {
                    groups[g].slots[k] = m;
                    if is_dtor && k + 1 < groups[g].slots.len() {
                        groups[g].slots[k + 1] = m;
                    }
                    self.funcs[m].vslot = Some(k);
                    self.funcs[m].vbase = Some(groups[g].base);
                    self.funcs[m].is_virtual = true;
                    continue;
                }
            }
            match found {
                Some(k) => {
                    slots[k] = m;
                    // A DESTRUCTOR OCCUPIES TWO SLOTS - see below - and an
                    // override replaces both.
                    if is_dtor && k + 1 < slots.len() {
                        slots[k + 1] = m;
                    }
                    self.funcs[m].vslot = Some(k);
                    self.funcs[m].is_virtual = true;
                }
                None if self.funcs[m].is_virtual => {
                    self.funcs[m].vslot = Some(slots.len());
                    slots.push(m);
                    // A DESTRUCTOR OCCUPIES TWO SLOTS IN THE ABI'S VTABLE:
                    // the complete-object destructor `D1` and the DELETING
                    // destructor `D0`, which destroys and then frees.
                    //
                    // Emitting one slot made every virtual function after it
                    // sit one slot earlier than every other compiler puts it.
                    // A program compiled entirely by this compiler is
                    // self-consistent and works; the moment a g++-compiled
                    // caller holds the same object - or the linker keeps
                    // g++'s copy of the vtable, which it may, since both are
                    // comdat - a virtual call lands on the wrong function.
                    // That is what `doc.Accept(&printer)` did.
                    if is_dtor {
                        slots.push(m);
                    }
                }
                None => {}
            }
        }
        // A VIRTUAL DESTRUCTOR REACHES EVERY GROUP. A class whose primary
        // base has a virtual destructor destroys the whole object through
        // that slot, and a caller that holds a pointer to the SECOND base and
        // writes `delete p` goes through the second group's destructor slots -
        // which must run the same destructor, through a thunk.
        if let Some(d) = slots
            .iter()
            .copied()
            .find(|f| self.funcs[*f].is_dtor)
        {
            for g in groups.iter_mut() {
                for k in 0..g.slots.len() {
                    if self.funcs[g.slots[k]].is_dtor {
                        g.slots[k] = d;
                    }
                }
            }
        }
        // A class with a virtual base is polymorphic even with no virtual
        // function of its own, and its destructor must be virtual if the
        // base's is - which `slots` already carries.
        self.classes.list[idx].vslots = slots;
        self.classes.list[idx].secondary = groups;
    }

    /// WHETHER THIS CLASS IS A POD FOR THE PURPOSE OF LAYOUT.
    ///
    /// C++03's definition, which is the one the ABI uses whatever the
    /// dialect, because the answer decides a SIZE and a size cannot change
    /// between standard versions without breaking every object file compiled
    /// against the old one.
    ///
    /// What it is for: a POD's tail padding is NOT reusable by a class that
    /// derives from it, because C++03 promised that copying `sizeof(T)` bytes
    /// of a POD copied the object and nothing else. A non-POD makes no such
    /// promise, so the derived class may put its own members in the padding -
    /// which is why `struct A { int n; virtual void f(); }` is sixteen bytes
    /// alone and twelve as a base.
    fn set_pod_layout(&mut self, idx: usize) {
        let cl = self.classes.list[idx].clone();
        let mut pod = cl.bases.is_empty() && cl.vslots.is_empty();
        if pod {
            pod = !cl.methods.iter().any(|m| {
                let g = &self.funcs[*m];
                g.is_ctor || g.is_dtor || g.name == "operator="
            });
        }
        if pod {
            pod = !cl.fields.iter().any(|f| f.hidden);
        }
        if pod {
            for f in &cl.fields {
                // THROUGH AN ARRAY, because `T a[4]` is a POD member exactly
                // when `T` is one.
                let mut t = f.ty.bare().clone();
                while let Ty::Array(e, _) = t {
                    t = e.bare().clone();
                }
                if let Some(cj) = t.class_of() {
                    if !self.classes.list[cj].pod_layout {
                        pod = false;
                        break;
                    }
                }
            }
        }
        self.classes.list[idx].pod_layout = pod;
    }

    /// WHERE EACH SECONDARY GROUP SITS - in the vtable object, and in the
    /// object whose base it serves.
    ///
    /// The vtable object is one symbol holding the primary group and then each
    /// secondary group, every group being an offset-to-top, a typeinfo
    /// pointer and then its function pointers. A base's own vtable POINTER has
    /// to point at the function pointers, past those two, which is what `at`
    /// records; `offset` is where that base's subobject starts, and a thunk
    /// subtracts it to get back to the top of the object.
    fn place_secondaries(&mut self, idx: usize) {
        let mut at = 16 + 8 * self.classes.list[idx].vslots.len() as u64;
        let groups = self.classes.list[idx].secondary.clone();
        let mut out = Vec::with_capacity(groups.len());
        for mut g in groups {
            g.offset = self.base_offset(idx, g.base).unwrap_or(0);
            g.at = at + 16;
            at = g.at + 8 * g.slots.len() as u64;
            out.push(g);
        }
        self.classes.list[idx].secondary = out;
    }

    /// THE IMPLICIT DEFAULT CONSTRUCTOR, where one is needed and none is
    /// written.
    ///
    /// `class Dog : public Animal { ... };` declares no constructor, and
    /// `new Dog()` therefore called none - so the vtable pointer was never
    /// installed and the first virtual call went through whatever the heap
    /// happened to hold. The crash was a segmentation fault with no output
    /// at all, which is the least informative way for this to be wrong.
    ///
    /// Only where it does something: a class with a vtable to install, or a
    /// base whose own constructor has to run. A plain aggregate gets none,
    /// so `struct P { int a; }; P p;` stays a declaration and not a call.
    fn implicit_ctor(&mut self, idx: usize, loc: Loc) {
        let cl = self.classes.list[idx].clone();
        let has_ctor = cl
            .methods
            .iter()
            .any(|m| self.funcs[*m].is_ctor);
        if has_ctor {
            return;
        }
        let needs_base = cl
            .bases
            .iter()
            .any(|b| self.find_ctor(*b, 0).is_some());
        // A MEMBER WITH A CONSTRUCTOR ALSO NEEDS ONE GENERATED. Without
        // this a class whose only reason to have a constructor is a member
        // got none, so `Doc d;` left that member's fields as whatever was on
        // the stack - and the first thing the member did with them was out of
        // range. It printed `used=32766` and then crashed.
        let needs_member = cl.fields.iter().any(|f| {
            f.ty.class_of()
                .map(|cj| self.find_ctor(cj, 0).is_some())
                .unwrap_or(false)
        });
        // AND A MEMBER WITH A DEFAULT INITIALISER NEEDS ONE TOO, which was
        // the second half of G-49. `struct B { int a = 3; };` declares no
        // constructor and needs none by the old reasons - no base, no vtable,
        // no member that is itself a class - so no constructor was generated,
        // and there was nowhere for `= 3` to run even once the field carried
        // it. An `int` member with an initialiser is a reason on its own.
        let needs_default_init = cl.fields.iter().any(|f| f.default_init.is_some());
        if cl.vslots.is_empty() && !needs_base && !needs_member && !needs_default_init {
            return;
        }
        let mi = self.funcs.len();
        let mut g = Func {
            // COMPILER-GENERATED, so every unit that needs it makes its own
            // and the linker keeps one.
            inline: true,
            name: cl.name.clone(),
            scope: cl.scope.clone(),
            owner: Some(idx),
            ret: Ty::Void,
            params: vec![("this".into(), Ty::Ptr(Box::new(Ty::Class(idx))))],
            defaults: vec![None],
            variadic: false,
            is_static: false,
            is_virtual: false,
            is_ctor: true,
            is_dtor: false,
            konst: false,
            extern_c: false,
            body: Some(Vec::new()),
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
        self.classes.list[idx].methods.push(mi);
    }

    /// The class's record in the C tree: a vtable pointer where it is
    /// polymorphic, then the base subobject, then the declared fields.
    pub(crate) fn layout_class_pub(&mut self, idx: usize, loc: Loc) {
        self.layout_class(idx, loc)
    }

    /// The namespace path being declared into, for a closure type's scope.
    pub(crate) fn path_pub(&self) -> &[String] {
        &self.path
    }

    fn layout_class(&mut self, idx: usize, loc: Loc) {
        let cl = self.classes.list[idx].clone();
        let mut fields: Vec<c::Field> = Vec::new();
        let inherits_vptr = cl.bases.iter().any(|b| self.classes.is_polymorphic(*b));
        if !cl.vslots.is_empty() && !inherits_vptr {
            // ONLY THE CLASS THAT INTRODUCES THE POINTER CARRIES IT. A class
            // whose base already has one inherits it inside that base's
            // subobject, which is at offset zero - which is what makes a
            // derived pointer usable as a base pointer with no adjustment.
            //
            // THE TEST IS WHETHER A BASE IS POLYMORPHIC, not whether there is
            // a base at all. `struct C : A { virtual void f(); };` with a
            // plain `A` has a vtable that no base supplies, and the condition
            // that asked only about `bases.is_empty()` gave it no pointer
            // field: `install_vptr` then wrote the table's address over `A`'s
            // first member, and the first virtual call jumped through an
            // integer. It needed two bases to be reached often, which is why
            // it surfaced with this row and not with the one that added
            // vtables - but it was wrong for single inheritance too.
            let vp = self.types.ptr(c::VOID);
            let vpp = self.types.ptr(vp);
            fields.push(c::Field {
                name: "<vptr>".into(),
                ty: vpp,
                offset: 0,
                bit_width: None,
                bit_offset: 0,
                align: None,
            });
        }
        // ONE SUBOBJECT PER BASE, IN THE ORDER WRITTEN. The first one shares
        // the object's address; every one after it sits past the last, which
        // is what makes a conversion to it an ADJUSTMENT and not a cast.
        let mut base_slots: Vec<usize> = Vec::new();
        for b in cl.bases.iter().copied() {
            // THE AS-BASE TYPE WHERE THERE IS ONE, which is the base
            // without its tail padding - see `ty::Class::as_base`. Using the
            // full record here put every derived member past padding that the
            // ABI says is the derived class's to use, so every such size
            // differed from every other compiler's.
            let bty = match self.classes.list[b].as_base.or(self.classes.list[b].record) {
                Some(r) => r,
                None => {
                    self.fail(loc, "a base class must be complete");
                    c::VOID
                }
            };
            base_slots.push(fields.len());
            fields.push(c::Field {
                name: format!("<base {}>", self.classes.list[b].name),
                ty: bty,
                offset: 0,
                bit_width: None,
                bit_offset: 0,
                align: None,
            });
        }
        self.classes.list[idx].base_slots = base_slots;
        let first_field = fields.len();
        for f in &cl.fields {
            let ty = self.to_c(&f.ty, loc);
            fields.push(c::Field {
                name: f.name.clone(),
                ty,
                offset: 0,
                bit_width: None,
                bit_offset: 0,
                align: None,
            });
        }
        // The record the class was given before its members were resolved.
        let id = match self.classes.list[idx].record {
            Some(id) => id,
            None => {
                let r = self.types.new_record(Some(cl.qualified()), cl.is_union);
                let id = self.types.add(c::TyKind::Record(r));
                self.classes.list[idx].record = Some(id);
                id
            }
        };
        let c::TyKind::Record(r) = *self.types.kind(id) else {
            self.fail(loc, "a class must be a record");
            return;
        };
        layout(&mut self.types, r, fields, cl.is_union);
        for (k, f) in self.classes.list[idx].fields.iter_mut().enumerate() {
            f.slot = first_field + k;
        }
        // AN EMPTY CLASS IS ONE BYTE. Two distinct objects must have distinct
        // addresses, so a class with no members still occupies storage - and
        // a record of size zero would make an array of them all alias.
        if self.types.records[r].size == 0 {
            self.types.records[r].size = 1;
            self.types.records[r].align = 1;
        }
        self.make_as_base(idx, r);
    }

    /// THE AS-BASE RECORD: the same fields, the tail padding taken off.
    ///
    /// Built for two kinds of class and no others:
    ///
    ///   - an EMPTY one, which occupies no storage as a base however POD it
    ///     is. `struct E {}; struct D : E { int n; };` is four bytes in every
    ///     compiler, and it was eight here because the one byte an empty
    ///     class occupies ON ITS OWN was also given to it as a base.
    ///   - a NON-POD one, whose tail padding the derived class may use.
    ///
    /// A POD with padding keeps its full size, because C++03 promised that
    /// `sizeof` bytes of it were the whole object.
    ///
    /// Giving the subobject a TYPE of this size, rather than computing
    /// offsets by hand, means the ordinary layout rules produce the right
    /// answer AND a byte copy of a base subobject copies the right number of
    /// bytes. The second half is not a detail: a copy that wrote the padding
    /// would overwrite the derived class's first member every time a base was
    /// assigned to, silently, with the program's own data.
    fn make_as_base(&mut self, idx: usize, r: usize) {
        let fields = self.types.records[r].fields.clone();
        let size = self.types.records[r].size;
        let align = self.types.records[r].align;
        let mut dsize = 0u64;
        for f in &fields {
            dsize = dsize.max(f.offset + self.types.size_of(f.ty));
        }
        let empty = fields.is_empty();
        let pod = self.classes.list[idx].pod_layout;
        if !(empty || !pod) || dsize >= size {
            return;
        }
        let name = format!("{} as a base", self.classes.list[idx].qualified());
        let ab = self.types.new_record(Some(name), self.classes.list[idx].is_union);
        self.types.records[ab].fields = fields;
        self.types.records[ab].size = dsize;
        self.types.records[ab].align = align;
        self.types.records[ab].complete = true;
        let id = self.types.add(c::TyKind::Record(ab));
        self.classes.list[idx].as_base = Some(id);
    }

    /// Declare one function and hand back its index.
    fn declare_fn(
        &mut self,
        f: &x::FnDecl,
        owner: Option<usize>,
        targs: Vec<Ty>,
    ) -> Option<usize> {
        // An out-of-line definition - `void C::f() { }` - is not a new
        // function: it is the body of one already declared.
        if !f.qualifier.is_empty() {
            let cname = f.qualifier.last().cloned().unwrap_or_default();
            let ci = match self.lookup(&cname) {
                Some(Sym::Type(t)) => t.class_of(),
                _ => None,
            };
            let Some(ci) = ci else {
                self.fail(f.loc, format!("`{cname}` is not a class"));
                return None;
            };
            // THE CLASS'S SCOPE IS IN EFFECT after the `Class::` qualifier,
            // so the parameter types are resolved with it open.
            // `XMLPrinter::XMLPrinter( FILE*, bool, int,
            // EscapeAposCharsInAttributes )` names its own nested enum, and
            // resolving that at file scope produced a dependent type that
            // matched no declaration - reported as a missing declaration,
            // which is not what was wrong.
            self.push();
            self.open_class_scope(ci);
            let want: Vec<Ty> = f
                .params
                .iter()
                .map(|p| self.resolve(&p.ty, f.loc).decay())
                .collect();
            self.pop();
            let methods = self.classes.list[ci].methods.clone();
            let hit = methods.into_iter().find(|m| {
                let g = &self.funcs[*m];
                // `THIS` IS THE FIRST PARAMETER of a declared non-static
                // member and is NOT written in the definition's parameter
                // list, so the two lists are compared with it skipped.
                // Comparing them whole made every length differ by one, so
                // NO out-of-line member definition ever matched - and the
                // message said the declaration was missing, which it was
                // not. tinyxml2 writes 190 of them.
                let skip = usize::from(g.owner.is_some() && !g.is_static);
                let have = &g.params[skip.min(g.params.len())..];
                (g.name == f.name || (f.is_dtor && g.is_dtor))
                    && have.len() == want.len()
                    && have
                        .iter()
                        .zip(&want)
                        .all(|((_, a), b)| a.bare() == b.bare())
            });
            match hit {
                Some(m) => {
                    self.funcs[m].body = f.body.clone();
                    if !f.inits.is_empty() {
                        self.funcs[m].inits = f.inits.clone();
                    }
                    // The parameter NAMES come from the definition, not the
                    // declaration, because the body refers to those - and
                    // they line up only after `this`.
                    let skip = usize::from(
                        self.funcs[m].owner.is_some() && !self.funcs[m].is_static,
                    );
                    for (k, p) in f.params.iter().enumerate() {
                        if let Some(n) = &p.name {
                            if let Some(slot) = self.funcs[m].params.get_mut(k + skip) {
                                slot.0 = n.clone();
                            }
                        }
                    }
                    return Some(m);
                }
                None => {
                    self.fail(
                        f.loc,
                        format!("no declaration of `{}::{}` matches this definition", cname, f.name),
                    );
                    return None;
                }
            }
        }

        let tps = self.tparam_tys(&f.tparams, f.loc);
        let ret = if f.is_ctor || f.is_dtor {
            Ty::Void
        } else {
            self.resolve(&f.ret, f.loc)
        };
        let mut params: Vec<(String, Ty)> = Vec::new();
        let mut defaults: Vec<Option<x::Expr>> = Vec::new();
        for (k, p) in f.params.iter().enumerate() {
            let t = self.resolve(&p.ty, f.loc).decay();
            let n = p.name.clone().unwrap_or_else(|| format!("<p{k}>"));
            params.push((n, t));
            defaults.push(p.default.clone());
        }
        let idx = self.funcs.len();
        let mut g = Func {
            // A TEMPLATE'S INSTANTIATION IS ALWAYS INLINE in this sense: the
            // unit that uses it is the unit that emits it.
            inline: f.inline || !f.tparams.is_empty() || !targs.is_empty(),
            name: f.name.clone(),
            scope: self.path.clone(),
            owner,
            ret,
            params,
            defaults,
            variadic: f.variadic,
            is_static: f.is_static,
            is_virtual: f.is_virtual,
            is_ctor: f.is_ctor,
            is_dtor: f.is_dtor,
            konst: f.konst,
            extern_c: f.extern_c,
            body: f.body.clone(),
            symbol: String::new(),
            vslot: None,
            vbase: None,
            tparams: tps,
            targs: Vec::new(),
            pat_ret: None,
            pat_params: None,
            inits: f.inits.clone(),
            loc: f.loc,
        };
        let _ = targs;
        // A non-static member function takes `this` first, and that is where
        // `const` on the function becomes a const pointer.
        if let Some(c) = owner {
            if !f.is_static {
                let mut this = Ty::Class(c);
                if f.konst {
                    this = Ty::Const(Box::new(this));
                }
                g.params.insert(0, ("this".into(), Ty::Ptr(Box::new(this))));
                // `defaults` stays aligned with `params`.
                g.defaults.insert(0, None);
            }
        }
        // AN `__asm__` LABEL IS THE SYMBOL, not a name to mangle. It names
        // the object file's symbol exactly, which is the whole point of it:
        // `extern int fscanf (...) __asm__ ("" "__isoc99_fscanf")` must ask
        // the linker for the second name and not the first.
        g.symbol = match &f.asm_label {
            Some(sym) => sym.clone(),
            None => Mangler::new(&self.classes).function(&g),
        };
        self.funcs.push(g);
        // A CONSTRUCTOR AND A DESTRUCTOR ARE NOT DECLARED BY NAME. A
        // constructor's name IS the class's, so declaring it as a function
        // shadowed `Sym::Type` for the class inside its own body - and every
        // member whose type was that class resolved to a dependent name
        // instead. They are reached through the class, which is what
        // `pick_ctor` and `find_dtor` do.
        if !f.is_ctor && !f.is_dtor {
            let name = f.name.clone();
            self.declare(&name, Sym::Funcs(vec![idx]));
        }
        Some(idx)
    }

    fn declare_global(
        &mut self,
        tyx: &TypeExpr,
        name: &str,
        init: Option<&Init>,
        is_static: bool,
        is_extern: bool,
        qualifier: &[String],
        inline: bool,
    ) {
        let loc = Loc::new(crate::cc::lex::FileId(0), 0, 0);
        // A QUALIFIED DEFINITION IS THE SAME OBJECT the class declared.
        //
        // `const char* XMLUtil::writeBoolTrue = "true";` defines the static
        // member that `class XMLUtil` declared `extern`. Mangling it from the
        // scope it is WRITTEN in gave `_ZN8tinyxml213writeBoolTrueE` - a
        // second object nobody refers to - and left the declared
        // `_ZN8tinyxml27XMLUtil13writeBoolTrueE` with no definition, which
        // the LINKER caught.
        let qualified = match qualifier.last() {
            Some(cname) => {
                let ci = match self.lookup(cname) {
                    Some(Sym::Type(t)) => t.class_of(),
                    _ => None,
                };
                let found = ci.and_then(|ci| {
                    let mut order = Vec::new();
                    self.class_chain_pub(ci, &mut order);
                    order.into_iter().rev().find_map(|c| {
                        match self.class_scopes.get(&c).and_then(|m| m.get(name)) {
                            Some(Sym::Global(sym, t)) => Some((sym.clone(), t.clone())),
                            _ => None,
                        }
                    })
                });
                match found {
                    Some(pair) => Some(pair),
                    None => {
                        self.fail(
                            loc,
                            format!(
                                "no static data member `{cname}::{name}` was declared for \
                                 this definition"
                            ),
                        );
                        return;
                    }
                }
            }
            None => None,
        };
        let t = match &qualified {
            // The DECLARED type, so the definition cannot disagree with it.
            Some((_, t)) => t.clone(),
            None => {
                let t = self.resolve(tyx, loc);
                self.size_from_init(t, init)
            }
        };
        let sym = match &qualified {
            Some((sym, _)) => sym.clone(),
            None => {
                if is_extern || self.path.is_empty() {
                    name.to_string()
                } else {
                    Mangler::new(&self.classes).variable(&self.path, name)
                }
            }
        };
        let cty = self.to_c(&t, loc);
        // A GLOBAL WITH A CONSTRUCTOR IS CONSTRUCTED BEFORE `main`, which is
        // what `.init_array` is for and what this compiler now emits.
        //
        // This used to be a refusal, and the refusal was written for the case
        // that HAS an initialiser - `S g(3);` - so `S g;` fell through it and
        // was left as zeroes with nothing said. That was G-52: a default
        // constructor that set a field to 7 left it 0, the program ran, and
        // zero is a plausible enough value that nothing looked wrong.
        //
        // A `static` object is recorded the same way: its constructor runs
        // before `main` whether or not its name is visible outside this unit.
        // An `extern` declaration with no initialiser defines nothing here and
        // is left alone.
        if t.is_class() && !(is_extern && init.is_none()) {
            if let Some(ci) = t.class_of() {
                let args: Vec<x::Expr> = match init {
                    Some(Init::Paren(a)) | Some(Init::Brace(a)) => a.clone(),
                    Some(Init::Eq(e)) => vec![e.clone()],
                    None => Vec::new(),
                };
                // ONLY IF THERE IS SOMETHING TO CALL. A plain aggregate with
                // no constructor is initialised by its bytes, which
                // `static_aggregate` below already writes, and giving it an
                // entry here would emit a call to nothing.
                let has = if args.is_empty() {
                    self.find_ctor(ci, 0).is_some()
                } else {
                    self.classes.list[ci]
                        .methods
                        .iter()
                        .any(|m| self.funcs[*m].is_ctor)
                };
                if has {
                    self.static_ctors.push((sym.clone(), ci, args));
                }
            }
        }
        let cinit = match init {
            Some(Init::Eq(e)) => self.static_scalar(e, &t, cty, name, loc),
            // AN AGGREGATE INITIALISER: `const char* XMLDocument::
            // _errorNames[XML_ERROR_COUNT] = { "XML_SUCCESS", ... };`.
            //
            // Dropping it left the array full of nulls, and the only sign was
            // that every error message said `(null)` - the array is read by
            // `ErrorIDToName`, which asserts the name is non-empty in a debug
            // build and returns the null in a release one.
            Some(Init::Brace(items)) => self.static_aggregate(items, &t, name, loc),
            _ => c::Init::None,
        };
        self.unit.globals.push(c::Global {
            // An INLINE VARIABLE is a comdat like an inline function.
            is_comdat: inline,
            align: None,
            name: sym.clone(),
            ty: cty,
            init: cinit,
            is_static,
            is_extern: is_extern && init.is_none(),
            loc,
        });
        if qualified.is_some() {
            // The name is the class's, not one to add at this scope.
            return;
        }
        // A `const` INTEGRAL GLOBAL WITH A CONSTANT INITIALISER is usable in
        // a constant expression, which is how tinyxml2 writes its character
        // constants: `static const char LF = LINE_FEED;`. The value is
        // remembered under the symbol so `const_eval` can find it, and the
        // object is still emitted - its address is still taken.
        if let (Some(Init::Eq(e)), true) = (init, t.is_integral() && t.is_const()) {
            if let Some(v) = self.const_eval(e) {
                self.global_consts.insert(sym.clone(), v);
            }
        }
        self.declare(name, Sym::Global(sym, t));
    }

    // ------------------------------------------------- types, C++ to C

    /// A WRITTEN TEMPLATE ARGUMENT, which may be a type or a value.
    ///
    /// The parser tries a type-id first, and a non-type parameter's name
    /// reads as one: `MemPoolT<PoolElementSize>` names a class by a NUMBER,
    /// and nothing in the syntax says so. Resolving that name as a type
    /// gives a dependent name, the class gets instantiated on it, and every
    /// use of the parameter inside the instantiation then reports a type
    /// where it wanted a value - four errors, none of them at the cause.
    ///
    /// So a bare name that turns out to be a CONSTANT is the constant. Every
    /// argument list goes through this rather than through `resolve`.
    pub(crate) fn resolve_targ(&mut self, t: &TypeExpr, loc: Loc) -> Ty {
        if let TypeExpr::Path(steps) = t {
            if steps.len() == 1 && !steps[0].had_args {
                if let Some(Sym::Const(v, _)) = self.lookup(&steps[0].name) {
                    return Ty::Value(*v);
                }
            }
        }
        self.resolve(t, loc)
    }

    /// A written type to a C++ type.
    pub fn resolve(&mut self, t: &TypeExpr, loc: Loc) -> Ty {
        match t {
            TypeExpr::Builtin(b) => b.clone(),
            TypeExpr::Ptr(i) => Ty::Ptr(Box::new(self.resolve(i, loc))),
            TypeExpr::Ref(i) => Ty::Ref(Box::new(self.resolve(i, loc))),
            TypeExpr::RvalueRef(i) => Ty::RvalueRef(Box::new(self.resolve(i, loc))),
            TypeExpr::Const(i) => Ty::Const(Box::new(self.resolve(i, loc))),
            TypeExpr::Volatile(i) => Ty::Volatile(Box::new(self.resolve(i, loc))),
            TypeExpr::Array(i, n) => {
                let inner = self.resolve(i, loc);
                // `char itemData[ITEM_SIZE]` - the bound may name a
                // non-type template parameter, which only the symbol table
                // knows the value of.
                let k = match n {
                    Some(e) => {
                        let e = (**e).clone();
                        self.const_eval(&e).map(|v| v as u64)
                    }
                    None => None,
                };
                Ty::Array(Box::new(inner), k)
            }
            TypeExpr::Auto => Ty::Dependent("auto".into()),
            TypeExpr::DeclType(e) => {
                // THE OPERAND IS NOT EVALUATED - only its type is taken - so
                // whatever binding it produced is thrown away afterwards,
                // including any temporary it wanted and any refusal it made.
                // glibc writes `__typeof__` in `<stdatomic.h>` and in several
                // `<sys/...>` macros, so a compiler without it cannot read
                // those headers at all.
                let e = e.clone();
                let locals = self.locals.len();
                let errs = self.errors.len();
                let strings = self.unit.strings.len();
                let v = self.expr(&e);
                self.locals.truncate(locals);
                self.refs.truncate(locals);
                self.local_ty.truncate(locals);
                self.errors.truncate(errs);
                self.unit.strings.truncate(strings);
                v.ty
            }
            TypeExpr::Func { ret, params, variadic } => {
                let r = self.resolve(ret, loc);
                let ps = params.iter().map(|p| self.resolve(p, loc)).collect();
                Ty::Func(Box::new(FnTy { ret: r, params: ps, variadic: *variadic }))
            }
            TypeExpr::Path(steps) => self.resolve_path(steps, loc),
            TypeExpr::Value(e) => match self.const_eval(e) {
                Some(v) => Ty::Value(v),
                None => {
                    self.fail(loc, "a non-type template argument must be a constant");
                    Ty::Value(0)
                }
            },
        }
    }

    /// `__va_list_tag[1]`, built once.
    ///
    /// THE LAYOUT IS THE REAL ONE - two `unsigned int` offsets and two
    /// pointers, 24 bytes, aligned to 8 - and the same one `cc::parse`
    /// builds, because `cc::x86` reads those offsets when it generates
    /// `va_start`. A `void*` placeholder would parse and then be wrong.
    pub(crate) fn va_list_type(&mut self) -> c::TypeId {
        if let Some(t) = self.va_list {
            return t;
        }
        let uint = self.types.int(c::IntKind::Int, false);
        let vptr = self.types.ptr(c::VOID);
        let r = self.types.new_record(Some("__va_list_tag".into()), false);
        let fields = vec![
            c::Field {
                name: "gp_offset".into(),
                ty: uint,
                offset: 0,
                bit_width: None,
                bit_offset: 0,
                align: None,
            },
            c::Field {
                name: "fp_offset".into(),
                ty: uint,
                offset: 4,
                bit_width: None,
                bit_offset: 0,
                align: None,
            },
            c::Field {
                name: "overflow_arg_area".into(),
                ty: vptr,
                offset: 8,
                bit_width: None,
                bit_offset: 0,
                align: None,
            },
            c::Field {
                name: "reg_save_area".into(),
                ty: vptr,
                offset: 16,
                bit_width: None,
                bit_offset: 0,
                align: None,
            },
        ];
        {
            let rec = &mut self.types.records[r];
            rec.fields = fields;
            rec.size = 24;
            rec.align = 8;
            rec.complete = true;
        }
        let tag = self.types.add(c::TyKind::Record(r));
        let arr = self.types.array(tag, Some(1));
        self.va_list = Some(arr);
        arr
    }

    /// One scalar's static initialiser: a folded constant, or the address of
    /// a string.
    pub(crate) fn static_scalar(
        &mut self,
        e: &x::Expr,
        _t: &Ty,
        cty: c::TypeId,
        name: &str,
        loc: Loc,
    ) -> c::Init {
        if let Some(v) = self.const_eval(e) {
            let size = self.types.size_of(cty).clamp(1, 8) as usize;
            return c::Init::Bytes(v.to_le_bytes()[..size].to_vec());
        }
        if let x::ExprKind::Str(b) = &e.kind {
            let mut bytes = b.clone();
            bytes.push(0);
            let label = format!(".Lstr{}", self.strings);
            self.strings += 1;
            self.unit.strings.push((label.clone(), bytes));
            return c::Init::Addr(label, 0);
        }
        self.fail(loc, format!("`{name}`'s initialiser is not a constant"));
        c::Init::None
    }

    /// An aggregate's static initialiser, element by element at its offset.
    ///
    /// Arrays only. A namespace-scope STRUCT with a braced initialiser is
    /// refused by name rather than half-written: the fields would have to be
    /// matched to the list in declaration order, and a silent mismatch there
    /// is a wrong object with no error.
    pub(crate) fn static_aggregate(
        &mut self,
        items: &[x::Expr],
        t: &Ty,
        name: &str,
        loc: Loc,
    ) -> c::Init {
        // A STRUCT: the items go to the fields in declaration order, at the
        // offsets the record was laid out with. `static const Entity
        // entities[NUM_ENTITIES] = { { "quot", 4, DOUBLE_QUOTE }, ... };` is
        // tinyxml2's entity table, and without this the table was all zeros -
        // every entity decoded as a NUL.
        if let Some(ci) = t.bare().class_of() {
            let cl = self.classes.list[ci].clone();
            if !cl.vslots.is_empty() || !cl.bases.is_empty() {
                self.fail(
                    loc,
                    format!(
                        "`{name}` is initialised as an aggregate but `{}` has a base or a \
                         vtable, whose layout this compiler does not fill in statically",
                        cl.qualified()
                    ),
                );
                return c::Init::None;
            }
            let Some(id) = cl.record else {
                self.fail(loc, format!("`{name}`'s type has no layout yet"));
                return c::Init::None;
            };
            let c::TyKind::Record(r) = *self.types.kind(id) else {
                self.fail(loc, format!("`{name}`'s type is not a record"));
                return c::Init::None;
            };
            let offsets: Vec<u64> =
                self.types.records[r].fields.iter().map(|f| f.offset).collect();
            let mut parts: Vec<(u64, c::Init)> = Vec::new();
            for (k, e) in items.iter().enumerate() {
                let Some(fld) = cl.fields.get(k) else {
                    self.fail(
                        loc,
                        format!(
                            "`{name}` has {} initialisers for a struct with {} fields",
                            items.len(),
                            cl.fields.len()
                        ),
                    );
                    return c::Init::None;
                };
                let fty = fld.ty.clone();
                let fcty = self.to_c(&fty, loc);
                let one = match &e.kind {
                    x::ExprKind::Braced(inner) => {
                        self.static_aggregate(inner, &fty, name, loc)
                    }
                    _ => self.static_scalar(e, &fty, fcty, name, loc),
                };
                parts.push((offsets.get(k).copied().unwrap_or(0), one));
            }
            return c::Init::Parts(parts);
        }
        let Ty::Array(elem, _) = t.bare() else {
            if items.len() == 1 {
                let cty = self.to_c(t, loc);
                return self.static_scalar(&items[0], t, cty, name, loc);
            }
            self.fail(
                loc,
                format!(
                    "`{name}` has a braced initialiser for a type this compiler does not \
                     lay out statically"
                ),
            );
            return c::Init::None;
        };
        let elem = (**elem).clone();
        let ecty = self.to_c(&elem, loc);
        let step = self.types.size_of(ecty).max(1);
        let mut parts: Vec<(u64, c::Init)> = Vec::new();
        for (k, e) in items.iter().enumerate() {
            let one = match &e.kind {
                x::ExprKind::Braced(inner) => {
                    self.static_aggregate(inner, &elem, name, loc)
                }
                _ => self.static_scalar(e, &elem, ecty, name, loc),
            };
            parts.push((k as u64 * step, one));
        }
        c::Init::Parts(parts)
    }

    /// AN ARRAY SIZED BY ITS INITIALISER.
    ///
    /// `static const unsigned char bom[] = { 0xef, 0xbb, 0xbf, 0 };` is four
    /// bytes long, and the length is in the initialiser rather than in the
    /// declaration. Leaving the bound unknown made the object ONE byte - the
    /// back end clamps an unknown size to 1 and stops writing - so the
    /// byte-order mark this compiler emitted was `ef` alone, and every
    /// document saved with one came out malformed. The C compiler learned the
    /// same lesson from libuv; this is the C++ front end's half of it.
    pub(crate) fn size_from_init(&mut self, t: Ty, init: Option<&Init>) -> Ty {
        let Ty::Array(elem, None) = &t else { return t };
        let n = match init {
            Some(Init::Brace(items)) | Some(Init::Paren(items)) => {
                Some(items.len() as u64)
            }
            Some(Init::Eq(e)) => match &e.kind {
                // A string literal counts its terminator.
                x::ExprKind::Str(b) => Some(b.len() as u64 + 1),
                x::ExprKind::Braced(items) => Some(items.len() as u64),
                _ => None,
            },
            None => None,
        };
        match n {
            Some(n) => Ty::Array(elem.clone(), Some(n)),
            None => t,
        }
    }

    /// A constant expression's value, WITH THE SYMBOL TABLE.
    ///
    /// `ty::fold` folds literals and has no way to ask what a name means.
    /// Three things in real code need more than that: a non-type template
    /// argument (`MemPoolT< sizeof(XMLElement) >`), the use of such a
    /// parameter as a value (`char itemData[ITEM_SIZE]`), and an enumerator
    /// defined in terms of one (`ITEMS_PER_BLOCK = (4*1024)/ITEM_SIZE`). The
    /// operator tables are `ty::apply_*`, shared with `fold`, so the two
    /// cannot drift apart.
    pub fn const_eval(&mut self, e: &x::Expr) -> Option<i64> {
        use x::ExprKind as K;
        match &e.kind {
            K::Int(v) => Some(*v),
            K::IntSuffixed(v, _) => Some(*v),
            K::UInt(v) => Some(*v as i64),
            K::Bool(b) => Some(i64::from(*b)),
            K::Char(c) => Some(*c as i64),
            K::Paren(i) => self.const_eval(i),
            K::Cast(_, i) | K::Reinterpret(_, i) => self.const_eval(i),
            K::Unary(op, a) => {
                let a = self.const_eval(a)?;
                ty::apply_unary(op, a)
            }
            K::Binary(op, a, b) => {
                let x = self.const_eval(a)?;
                let y = self.const_eval(b)?;
                ty::apply_binary(op, x, y)
            }
            K::Cond(c, a, b) => {
                if self.const_eval(c)? != 0 {
                    self.const_eval(a)
                } else {
                    self.const_eval(b)
                }
            }
            K::SizeofType(t) => {
                let t = t.clone();
                let ty = self.resolve(&t, e.loc);
                let cty = self.to_c(&ty, e.loc);
                Some(self.types.size_of(cty) as i64)
            }
            K::SizeofExpr(inner) => {
                // THE OPERAND IS NOT EVALUATED, so whatever binding it
                // produced is rolled back - the same discipline `decltype`
                // uses, and for the same reason.
                let inner = (**inner).clone();
                let locals = self.locals.len();
                let errs = self.errors.len();
                let strings = self.unit.strings.len();
                let v = self.expr(&inner);
                self.locals.truncate(locals);
                self.refs.truncate(locals);
                self.local_ty.truncate(locals);
                self.errors.truncate(errs);
                self.unit.strings.truncate(strings);
                let cty = self.to_c(&v.ty, e.loc);
                Some(self.types.size_of(cty) as i64)
            }
            K::Name(steps) => {
                let last = steps.last()?;
                match self.lookup(&last.name) {
                    Some(Sym::Const(v, _)) => Some(*v),
                    // A non-type parameter substituted by an instantiation.
                    Some(Sym::Type(Ty::Value(v))) => Some(*v),
                    // A `const` integral global with a constant initialiser.
                    Some(Sym::Global(sym, _)) => self.global_consts.get(sym).copied(),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn resolve_path(&mut self, steps: &[x::PathStep], loc: Loc) -> Ty {
        let Some(last) = steps.last() else {
            return Ty::Int;
        };
        // A class template used as a type: instantiate it.
        if last.had_args {
            let args: Vec<Ty> =
                last.args.iter().map(|a| self.resolve_targ(a, loc)).collect();
            if let Some(i) = self.instantiate_class(&last.name, args, loc) {
                return Ty::Class(i);
            }
            return Ty::Int;
        }
        if last.name == "__builtin_va_list" {
            return Ty::VaList;
        }
        // A CLASS QUALIFIER names that class's own scope:
        // `XMLDocument::DepthTracker tracker(_document);` reaches a nested
        // type from outside the class.
        if let Some(Sym::Type(t)) = self.lookup_in_class(steps) {
            return t;
        }
        // The last step is the name; earlier ones qualify it, and a qualified
        // lookup is done by walking the same table because this compiler has
        // one flat set of names per scope.
        match self.lookup(&last.name) {
            Some(Sym::Type(t)) => t.clone(),
            _ => {
                // A name only an instantiation can resolve stays dependent.
                Ty::Dependent(last.name.clone())
            }
        }
    }

    /// A C++ type to the C tree's, for layout and code generation. This is
    /// where `const` and `T&` stop existing.
    pub fn to_c(&mut self, t: &Ty, loc: Loc) -> c::TypeId {
        match t.bare() {
            Ty::Void => c::VOID,
            // `std::nullptr_t` IS A POINTER IN THE OBJECT CODE and a type of
            // its own in the language - the same shape as `T&`, three lines
            // above. `void *` is the right C type for it: the size and the
            // alignment are a pointer's, which is all codegen needs, and the
            // language's own rules about where it may go were settled in
            // `rank` before anything got here.
            Ty::NullPtr => {
                let v = c::VOID;
                self.types.ptr(v)
            }
            Ty::Bool => self.types.int(c::IntKind::Bool, false),
            Ty::Char => self.types.int(c::IntKind::Char, true),
            Ty::SChar => self.types.int(c::IntKind::Char, true),
            Ty::UChar => self.types.int(c::IntKind::Char, false),
            Ty::Short => self.types.int(c::IntKind::Short, true),
            Ty::UShort => self.types.int(c::IntKind::Short, false),
            Ty::Int => self.types.int(c::IntKind::Int, true),
            Ty::UInt => self.types.int(c::IntKind::Int, false),
            Ty::Long => self.types.int(c::IntKind::Long, true),
            Ty::ULong => self.types.int(c::IntKind::Long, false),
            Ty::LongLong => self.types.int(c::IntKind::LongLong, true),
            Ty::ULongLong => self.types.int(c::IntKind::LongLong, false),
            Ty::Float => self.types.float(4),
            Ty::Double => self.types.float(8),
            // STORED AS A DOUBLE, which `cc::ast` records as a real ABI
            // divergence rather than a missing feature: a struct holding one
            // has the wrong layout. The TYPE stays distinct so the two
            // `std::abs` overloads keep two names.
            Ty::LongDouble => self.types.float(8),
            // AN ENUM IS AN INT HERE. The C tree has its own enum kind, but
            // it carries the enumerators, and nothing downstream reads them -
            // so an int is the same four bytes with less to go wrong.
            Ty::Enum(_) => self.types.int(c::IntKind::Int, true),
            // A REFERENCE IS A POINTER, which is the whole of what lowering
            // one means.
            Ty::Ref(i) | Ty::RvalueRef(i) => {
                let inner = self.to_c(i, loc);
                self.types.ptr(inner)
            }
            Ty::Ptr(i) => {
                let inner = self.to_c(i, loc);
                self.types.ptr(inner)
            }
            Ty::Array(i, n) => {
                let inner = self.to_c(i, loc);
                self.types.array(inner, *n)
            }
            Ty::Func(f) => {
                let ret = self.to_c(&f.ret, loc);
                let params = f
                    .params
                    .iter()
                    .map(|p| {
                        let ty = self.to_c(p, loc);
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
            Ty::Class(i) => match self.classes.list[*i].record {
                Some(r) => r,
                None => {
                    // AN INCOMPLETE CLASS STILL GETS A RECORD, so a pointer
                    // to it can be laid out. Only something that needs its
                    // SIZE has to wait, and that is caught where the size is
                    // asked for rather than here.
                    let i = *i;
                    let name = self.classes.list[i].qualified();
                    let union = self.classes.list[i].is_union;
                    let r = self.types.new_record(Some(name), union);
                    let id = self.types.add(c::TyKind::Record(r));
                    self.classes.list[i].record = Some(id);
                    id
                }
            },
            Ty::Param(_) | Ty::Dependent(_) => {
                self.fail(loc, format!("`{}` is not a type here", ty::name_of(t)));
                self.types.int(c::IntKind::Int, true)
            }
            Ty::Value(v) => {
                self.fail(loc, format!("`{v}` is a value, not a type"));
                self.types.int(c::IntKind::Int, true)
            }
            Ty::VaList => self.va_list_type(),
            Ty::Const(_) | Ty::Volatile(_) => unreachable!("bare() removed these"),
        }
    }

    // ------------------------------------------------ signatures as written

    /// A written template-parameter list with each non-type parameter's type
    /// RESOLVED. See `ty::TParamTy`.
    pub(crate) fn tparam_tys(&mut self, tps: &[x::TParam], loc: Loc) -> Vec<TParamTy> {
        let tps = tps.to_vec();
        let mut out = Vec::new();
        for p in &tps {
            // A parameter's type may name an earlier parameter -
            // `template <class T, T N>` - so each is resolved in turn, with
            // the ones before it already declared.
            let t = p.ty.clone().map(|w| self.resolve(&w, loc));
            out.push(TParamTy { name: p.name.clone(), ty: t });
        }
        out
    }

    /// THE PATTERN FOR ONE WRITTEN TYPE: the parts that mention a template
    /// parameter kept as written, the rest resolved. See `mangle::Pat` for
    /// why a template instantiation's mangled name needs this and cannot be
    /// built from the substituted types.
    pub(crate) fn pattern(
        &mut self,
        t: &TypeExpr,
        tps: &[TParamTy],
        names: &[String],
        loc: Loc,
    ) -> Pat {
        // The ordinary case, and the one that keeps this from touching
        // anything: a type naming no parameter is resolved and mangled
        // exactly as it was before any of this existed.
        if !mentions(t, names) {
            return Pat::Done(self.resolve(t, loc));
        }
        match t {
            TypeExpr::Ptr(i) => Pat::Ptr(Box::new(self.pattern(i, tps, names, loc))),
            TypeExpr::Ref(i) => Pat::Ref(Box::new(self.pattern(i, tps, names, loc))),
            TypeExpr::RvalueRef(i) => Pat::RvalueRef(Box::new(self.pattern(i, tps, names, loc))),
            TypeExpr::Const(i) => Pat::Const(Box::new(self.pattern(i, tps, names, loc))),
            TypeExpr::Volatile(i) => Pat::Volatile(Box::new(self.pattern(i, tps, names, loc))),
            TypeExpr::Array(i, n) => {
                let inner = self.pattern(i, tps, names, loc);
                let bound = match n {
                    None => Bound::Unsized,
                    Some(e) => {
                        let e = (**e).clone();
                        // AN ARRAY BOUND IS AN EXPRESSION AND NOT A TEMPLATE
                        // ARGUMENT, so a dependent one is written bare:
                        // `T (&)[N]` is `RAT0__T_` and not `RAXT0_E_T_`.
                        match self.pat_expr(&e, tps, names) {
                            Some(pe) if pexpr_is_open(&pe) => Bound::Expr(pe),
                            _ => match self.const_eval(&e) {
                                Some(v) => Bound::Fixed(v as u64),
                                None => Bound::Unsized,
                            },
                        }
                    }
                };
                Pat::Array(Box::new(inner), bound)
            }
            TypeExpr::Func { ret, params, .. } => {
                let r = self.pattern(ret, tps, names, loc);
                let mut ps = Vec::new();
                for p in params {
                    ps.push(self.pattern(p, tps, names, loc));
                }
                Pat::Func { ret: Box::new(r), params: ps }
            }
            TypeExpr::Path(steps) => self.pattern_path(steps, tps, names, loc),
            // `decltype(e)` whose operand mentions a parameter has no
            // pattern form here: it is mangled as the type it resolved to,
            // which is a divergence with the same loud failure as the one
            // this whole mechanism removed. Nothing in this project writes
            // one.
            other => Pat::Done(self.resolve(other, loc)),
        }
    }

    /// The pattern for a written PATH that mentions a template parameter.
    fn pattern_path(
        &mut self,
        steps: &[x::PathStep],
        tps: &[TParamTy],
        names: &[String],
        loc: Loc,
    ) -> Pat {
        let first = &steps[0];
        if let Some(k) = names.iter().position(|n| *n == first.name) {
            if !first.had_args {
                // `T` on its own.
                if steps.len() == 1 {
                    return Pat::Param(k);
                }
                // `typename T::value` - a name reached THROUGH a parameter,
                // which the ABI writes as a nested name on `T_`.
                if steps[1..].iter().all(|s| !s.had_args) {
                    let rest: Vec<String> =
                        steps[1..].iter().map(|s| s.name.clone()).collect();
                    return Pat::Nested(Box::new(Pat::Param(k)), rest);
                }
            }
        }
        // A CLASS TEMPLATE NAMED WITH AT LEAST ONE PATTERN ARGUMENT:
        // `Vec<T, N>`. The ABI writes the TEMPLATE's name - not the
        // instantiation's - with the arguments as written, so the scope is
        // the one the template was DECLARED in, exactly as
        // `instantiate_class` takes it.
        let last = &steps[steps.len() - 1];
        if last.had_args && steps.len() == 1 {
            let owner = self.class_templates.get(&last.name).cloned();
            let scope = self.class_template_scope.get(&last.name).cloned();
            if let (Some(owner), Some(scope)) = (owner, scope) {
                let own = self.tparam_tys(&owner.tparams, owner.loc);
                let written = last.args.clone();
                let mut args = Vec::new();
                for (k, a) in written.iter().enumerate() {
                    args.push(self.pat_arg(a, &own, k, tps, names, loc));
                }
                return Pat::Inst { scope, name: last.name.clone(), args };
            }
        }
        Pat::Done(self.resolve(&TypeExpr::Path(steps.to_vec()), loc))
    }

    /// One written template argument of a class template named inside a
    /// template's signature.
    ///
    /// `own` is the CLASS template's parameters, which say what type a
    /// constant argument is written with; `tps` is the FUNCTION template's,
    /// which a dependent argument refers to.
    fn pat_arg(
        &mut self,
        a: &TypeExpr,
        own: &[TParamTy],
        k: usize,
        tps: &[TParamTy],
        names: &[String],
        loc: Loc,
    ) -> Arg {
        let declared = own.get(k).and_then(|p| p.ty.clone());
        if let TypeExpr::Value(e) = a {
            let e = (**e).clone();
            if let Some(pe) = self.pat_expr(&e, tps, names) {
                if pexpr_is_open(&pe) {
                    return Arg::Expr(pe);
                }
            }
            return Arg::Value(self.const_eval(&e).unwrap_or(0), declared);
        }
        // A BARE NAME IN AN ARGUMENT POSITION MAY BE A VALUE. The parser
        // tries a type-id first and `N` in `Vec<T, N>` reads as one, because
        // a non-type parameter's name is registered like a type's. Only the
        // parameter list says which it is.
        if let TypeExpr::Path(steps) = a {
            if steps.len() == 1 && !steps[0].had_args {
                if let Some(i) = names.iter().position(|n| *n == steps[0].name) {
                    if tps[i].ty.is_some() {
                        return Arg::Expr(PExpr::Param(i));
                    }
                }
            }
        }
        // AN ARGUMENT THAT MENTIONS NO PARAMETER OF THIS TEMPLATE may still
        // be a value rather than a type - an ENCLOSING class template's
        // parameter, which is already substituted here and so is a constant.
        // Resolving it as a type gave a dependent name.
        if !mentions(a, names) {
            return match self.resolve_targ(a, loc) {
                Ty::Value(v) => Arg::Value(v, declared),
                t => Arg::Ty(Pat::Done(t)),
            };
        }
        Arg::Ty(self.pattern(a, tps, names, loc))
    }

    /// A written expression as the ABI's `<expression>`, as far as a
    /// non-type template argument needs it: a parameter, a literal, and the
    /// operators between them.
    ///
    /// `None` where the shape is not one of those. The caller then falls
    /// back to the VALUE the argument folded to, which is what this compiler
    /// always wrote and which fails as an unresolved symbol rather than as a
    /// wrong program.
    fn pat_expr(&mut self, e: &x::Expr, tps: &[TParamTy], names: &[String]) -> Option<PExpr> {
        use x::ExprKind as K;
        match &e.kind {
            K::Paren(i) => {
                let i = (**i).clone();
                self.pat_expr(&i, tps, names)
            }
            K::Int(v) => Some(PExpr::Int(*v, Some(Ty::Int))),
            K::IntSuffixed(v, t) => Some(PExpr::Int(*v, Some(t.clone()))),
            K::Bool(b) => Some(PExpr::Int(i64::from(*b), Some(Ty::Bool))),
            K::Name(steps) if steps.len() == 1 && !steps[0].had_args => {
                let k = names.iter().position(|n| *n == steps[0].name)?;
                // A TYPE parameter is not a value, whatever position it is
                // written in.
                tps.get(k)?.ty.as_ref()?;
                Some(PExpr::Param(k))
            }
            K::Unary(op, a) => {
                let code = expr_op_code(op, true)?;
                let a = (**a).clone();
                Some(PExpr::Unary(code, Box::new(self.pat_expr(&a, tps, names)?)))
            }
            K::Binary(op, a, b) => {
                let code = expr_op_code(op, false)?;
                let (a, b) = ((**a).clone(), (**b).clone());
                let x = self.pat_expr(&a, tps, names)?;
                let y = self.pat_expr(&b, tps, names)?;
                Some(PExpr::Binary(code, Box::new(x), Box::new(y)))
            }
            _ => None,
        }
    }

    // ---------------------------------------------------- instantiation

    fn instantiate_class(&mut self, name: &str, args: Vec<Ty>, loc: Loc) -> Option<usize> {
        let key = (name.to_string(), args.clone());
        if let Some(i) = self.class_insts.get(&key) {
            return Some(*i);
        }
        // AN EXPLICIT SPECIALISATION WINS, when its arguments are the ones
        // asked for. `<cstddef>` declares `__byte_operand<bool>` and four
        // more like it; using the primary template for one of those would be
        // a different class under the same name.
        let cands = self.class_specs.get(name).cloned().unwrap_or_default();
        for cand in &cands {
            // A PARTIAL specialisation is skipped here; it is handled below.
            if !cand.tparams.is_empty() {
                continue;
            }
            let want: Vec<Ty> = cand
                .spec
                .as_ref()
                .map(|a| a.iter().map(|t| self.resolve_targ(t, cand.loc)).collect())
                .unwrap_or_default();
            if want == args {
                let idx = self.classes.list.len();
                self.class_insts.insert((name.to_string(), args.clone()), idx);
                let mut d = cand.clone();
                d.spec = None;
                let made = self.complete_class(&d, args, Some(name.to_string()));
                debug_assert_eq!(made, idx);
                return Some(made);
            }
        }
        // A PARTIAL SPECIALISATION EXISTS AND NONE OF THE FULL ONES MATCHED.
        //
        // Whether `A<const int>` means `A<const T>` or the primary template
        // is a matching problem with a partial-ordering rule behind it, and
        // guessing the primary would silently build a DIFFERENT CLASS under
        // the same name. So this refuses, by name, with the arguments it was
        // asked for. The cost is only to a program that instantiates such a
        // template; the declaration itself is read without complaint.
        if cands.iter().any(|c| !c.tparams.is_empty()) {
            self.fail(
                loc,
                format!(
                    "`{name}<{}>` may mean a partial specialisation, and choosing between \
                     one and the primary template is not implemented",
                    args.iter().map(ty::name_of).collect::<Vec<_>>().join(", ")
                ),
            );
            return None;
        }
        let Some(d) = self.class_templates.get(name).cloned() else {
            self.fail(loc, format!("`{name}` is not a class template"));
            return None;
        };
        if args.len() != d.tparams.len() {
            self.fail(
                loc,
                format!(
                    "`{name}` takes {} template argument(s) and {} were given",
                    d.tparams.len(),
                    args.len()
                ),
            );
            return None;
        }
        // Reserved before the members are declared, so a template that names
        // itself - `Node<T> *next;` - finds the instantiation in progress
        // rather than starting a second one.
        let idx = self.classes.list.len();
        self.class_insts.insert(key, idx);
        // THE TEMPLATE'S OWN SCOPE, not the one that used it.
        let outer = match self.class_template_scope.get(name).cloned() {
            Some(sc) => Some(std::mem::replace(&mut self.path, sc)),
            None => None,
        };
        let made = self.complete_class(&d, args, Some(name.to_string()));
        if let Some(outer) = outer {
            self.path = outer;
        }
        debug_assert_eq!(made, idx);
        Some(made)
    }

    /// Instantiate a function template for one set of arguments.
    fn instantiate_fn(&mut self, name: &str, args: Vec<Ty>, loc: Loc) -> Option<usize> {
        self.instantiate_fn_keyed(name, None, args, loc)
    }

    /// A MEMBER function template, which `complete_class` files under
    /// `Class::name` and which is called unqualified from inside the class.
    ///
    /// `XMLDocument::CreateUnlinkedNode<XMLElement, sizeof(XMLElement)>` is
    /// how tinyxml2 creates every node, twelve times, and a lookup by the
    /// bare name found nothing.
    pub(crate) fn instantiate_member_fn(
        &mut self,
        ci: usize,
        name: &str,
        args: Vec<Ty>,
        loc: Loc,
    ) -> Option<usize> {
        let mut order = Vec::new();
        self.class_chain(ci, &mut order);
        for c in order.into_iter().rev() {
            let key = format!("{}::{}", self.classes.list[c].name, name);
            if !self.fn_templates.contains_key(&key) {
                continue;
            }
            if let Some(fi) = self.instantiate_fn_keyed(&key, Some(c), args.clone(), loc) {
                return Some(fi);
            }
        }
        None
    }

    fn instantiate_fn_keyed(
        &mut self,
        name: &str,
        owner: Option<usize>,
        args: Vec<Ty>,
        loc: Loc,
    ) -> Option<usize> {
        let key = (name.to_string(), args.clone());
        if let Some(i) = self.fn_insts.get(&key) {
            return Some(*i);
        }
        let Some(cands) = self.fn_templates.get(name).cloned() else {
            return None;
        };
        // THE ONE WITH A BODY, where both halves of a member template were
        // filed under the same key: the declaration inside the class has
        // none, and instantiating that half emits an empty function.
        let mut d = cands
            .iter()
            .filter(|d| d.tparams.len() == args.len())
            .max_by_key(|d| usize::from(d.body.is_some()))?
            .clone();
        // An instantiation is a NEW function, not the body of one already
        // declared, so the qualifier that made it an out-of-line definition
        // does not apply to it.
        d.qualifier.clear();
        self.push();
        let tps = self.tparam_tys(&d.tparams, d.loc);
        for (k, p) in tps.iter().enumerate() {
            // A NON-TYPE PARAMETER IS A VALUE, not a type. Declaring it as a
            // type left `N` unusable as the number it is anywhere the body
            // or the signature wanted one.
            match (&p.ty, args[k].clone()) {
                (Some(vt), Ty::Value(v)) => {
                    let (name, vt) = (p.name.clone(), vt.clone());
                    self.declare(&name, Sym::Const(v, vt));
                }
                (_, a) => {
                    let name = p.name.clone();
                    self.declare(&name, Sym::Type(a));
                }
            }
        }
        let idx = self.funcs.len();
        self.fn_insts.insert(key, idx);
        // A member template's instantiation is a MEMBER, so it takes `this`.
        if let Some(c) = owner {
            self.open_class_scope(c);
        }
        // AND IT BELONGS TO THE TEMPLATE'S OWN SCOPE, not the one that used
        // it: `ns::grow<T,N>` instantiated from `main` was mangled with no
        // namespace at all.
        let outer = match self.fn_template_scope.get(name).cloned() {
            Some(sc) => Some(std::mem::replace(&mut self.path, sc)),
            None => None,
        };
        let made = self.declare_fn(&d, owner, Vec::new());
        // THE SIGNATURE AS WRITTEN, built while the template's own scope is
        // still open - the resolved parts of it have to see what the
        // declaration saw. See `Func::pat_ret`.
        let names: Vec<String> = tps.iter().map(|p| p.name.clone()).collect();
        // A constructor or destructor has no return type in the ABI's
        // encoding - `Mangler::function` is where that is honoured - and
        // `d.ret` for one is whatever the declarator happened to carry.
        let pat_ret = if d.is_ctor || d.is_dtor {
            None
        } else {
            let r = d.ret.clone();
            Some(self.pattern(&r, &tps, &names, d.loc))
        };
        let mut pat_params = Vec::new();
        for p in d.params.clone() {
            let q = self.pattern(&p.ty, &tps, &names, d.loc);
            pat_params.push(decay_pat(q));
        }
        if let Some(outer) = outer {
            self.path = outer;
        }
        self.pop();
        let made = made?;
        self.funcs[made].inline = true;
        self.funcs[made].targs = args;
        self.funcs[made].tparams = tps;
        self.funcs[made].pat_ret = pat_ret;
        self.funcs[made].pat_params = Some(pat_params);
        // The arguments are part of the name, so the symbol is recomputed.
        let g = self.funcs[made].clone();
        self.funcs[made].symbol = Mangler::new(&self.classes).function(&g);
        Some(made)
    }
}

/// Whether a WRITTEN type names one of these template parameters anywhere
/// inside it.
///
/// This is the gate on the whole pattern mechanism: a type that names none
/// of them is resolved and mangled exactly as before, so nothing but a
/// template's own signature can be changed by any of it.
fn mentions(t: &TypeExpr, names: &[String]) -> bool {
    match t {
        TypeExpr::Builtin(_) | TypeExpr::Auto => false,
        TypeExpr::Ptr(i)
        | TypeExpr::Ref(i)
        | TypeExpr::RvalueRef(i)
        | TypeExpr::Const(i)
        | TypeExpr::Volatile(i) => mentions(i, names),
        TypeExpr::Array(i, n) => {
            mentions(i, names) || n.as_ref().is_some_and(|e| expr_mentions(e, names))
        }
        TypeExpr::Func { ret, params, .. } => {
            mentions(ret, names) || params.iter().any(|p| mentions(p, names))
        }
        TypeExpr::Path(steps) => steps.iter().any(|s| {
            names.iter().any(|n| *n == s.name) || s.args.iter().any(|a| mentions(a, names))
        }),
        TypeExpr::Value(e) => expr_mentions(e, names),
        TypeExpr::DeclType(_) => false,
    }
}

/// Whether a written expression names one of these template parameters.
///
/// The shapes are the ones `Lower::pat_expr` can encode. Anything else is
/// `false`, which means the argument is written as the constant it folded
/// to - this compiler's long-standing spelling, kept where the ABI's
/// expression encoding is not reached.
fn expr_mentions(e: &x::Expr, names: &[String]) -> bool {
    use x::ExprKind as K;
    match &e.kind {
        K::Paren(i) | K::Unary(_, i) => expr_mentions(i, names),
        K::Binary(_, a, b) => expr_mentions(a, names) || expr_mentions(b, names),
        K::Name(steps) => steps.iter().any(|s| names.iter().any(|n| *n == s.name)),
        _ => false,
    }
}

/// A PARAMETER'S PATTERN DECAYS like its resolved type does: an array
/// parameter is a pointer and a function parameter is a pointer to one, so
/// `void f(T a[4])` is `vPT_` and not `vA4_T_`.
fn decay_pat(p: Pat) -> Pat {
    match p {
        Pat::Array(inner, _) => Pat::Ptr(inner),
        Pat::Func { .. } => Pat::Ptr(Box::new(p)),
        // The resolved half decays the same way `declare_fn` decays what it
        // resolves, so the two halves of one parameter list agree.
        Pat::Done(t) => Pat::Done(t.decay()),
        other => other,
    }
}

/// Whether an encoded expression still mentions a template parameter, which
/// is what tells `Vec<T, N>` from `Vec<T, 10>`.
fn pexpr_is_open(e: &PExpr) -> bool {
    match e {
        PExpr::Param(_) => true,
        PExpr::Int(..) => false,
        PExpr::Unary(_, a) => pexpr_is_open(a),
        PExpr::Binary(_, a, b) => pexpr_is_open(a) || pexpr_is_open(b),
    }
}

/// System V record layout: each member at the next offset satisfying its own
/// alignment, the whole padded to the record's.
///
/// THE SAME RULES AS `cc::parse::layout`, which is a method on a parser that
/// is mid-parse and so cannot be called from here. Both ask
/// `Types::size_of` and `Types::align_of` rather than computing their own, so
/// the one thing that could differ between them cannot.
fn layout(types: &mut c::Types, r: usize, fields: Vec<c::Field>, is_union: bool) {
    let mut offset: u64 = 0;
    let mut align: u64 = 1;
    let mut out: Vec<c::Field> = Vec::with_capacity(fields.len());
    for mut f in fields {
        let size = types.size_of(f.ty);
        let fa = types.align_of(f.ty).max(1);
        align = align.max(fa);
        if is_union {
            f.offset = 0;
            offset = offset.max(size);
        } else {
            f.offset = (offset + fa - 1) / fa * fa;
            offset = f.offset + size;
        }
        out.push(f);
    }
    let rec = &mut types.records[r];
    rec.fields = out;
    rec.align = align;
    rec.size = (offset + align - 1) / align * align;
    rec.complete = true;
}

/// How well an argument of type `from` converts to a parameter of type `to`.
pub fn rank(classes: &Classes, from: &Ty, to: &Ty) -> Option<Rank> {
    // A reference parameter binds to the thing itself: `const T&` takes a T
    // without a copy, and ranks as an exact match when the types agree.
    if to.is_ref() {
        let want = to.deref_ref();
        let give = from.deref_ref();
        if want.bare() == give.bare() {
            // Binding a non-const reference to a const object is not allowed,
            // and getting that wrong silently discards the qualifier.
            if give.is_const() && !want.is_const() {
                return None;
            }
            return Some(if want.is_const() == give.is_const() {
                Rank::Exact
            } else {
                Rank::Qualify
            });
        }
        if let (Some(d), Some(b)) = (give.class_of(), want.class_of()) {
            if classes.derives(d, b) {
                return Some(Rank::ToBase);
            }
        }
        // A reference to a base from a derived VALUE, and nothing else.
        return None;
    }
    // AN ARRAY ARGUMENT DECAYS. A string literal is `const char[14]` and
    // every function that takes one declares `const char *`; without the
    // decay every such call was "no `printf` takes (const char[14])".
    let decayed = from.deref_ref().decay();
    let from = &decayed;
    let to = to.bare();
    if from.bare() == to {
        return Some(Rank::Exact);
    }
    // A CAPTURE-LESS LAMBDA CONVERTS TO A PLAIN FUNCTION POINTER, which is
    // what lets one be handed to a C callback - the commonest thing anybody
    // does with a lambda that captures nothing. It has to be here as well as
    // in `coerce`, because overload resolution asks this function first and a
    // `None` here means the call is refused before any conversion runs.
    if let (Some(ci), Some(_)) = (from.deref_ref().bare().class_of(), to.target()) {
        if to.target().and_then(|t| t.as_func()).is_some()
            && classes.list[ci].name.starts_with("__lambda_")
            && classes.list[ci].fields.is_empty()
        {
            return Some(Rank::Convert);
        }
    }
    // A pointer conversion up the hierarchy, and to `void*`.
    if let (Ty::Ptr(a), Ty::Ptr(b)) = (from.bare(), to) {
        if a.bare() == b.bare() {
            return Some(if a.is_const() == b.is_const() { Rank::Exact } else { Rank::Qualify });
        }
        if a.is_const() && !b.is_const() {
            return None;
        }
        if matches!(b.bare(), Ty::Void) {
            return Some(Rank::Convert);
        }
        if let (Some(d), Some(bb)) = (a.class_of(), b.class_of()) {
            if classes.derives(d, bb) {
                return Some(Rank::ToBase);
            }
        }
        return None;
    }
    // A null pointer goes to any pointer.
    if matches!(from.bare(), Ty::Int) && to.is_ptr() {
        return Some(Rank::Convert);
    }
    // AND SO DOES `std::nullptr_t`, WHICH IS THE WHOLE OF WHAT IT IS FOR.
    //
    // Its conversions are exactly three - to any pointer, to any
    // pointer-to-member this compiler does not have, and to `bool` - and
    // nothing else, which is what makes `int n = nullptr;` an error in C++ and
    // `int n = 0;` fine. Ranked `Convert` like the literal-zero case above, so
    // an overload set of `f(int)` and `f(char *)` picks the pointer: the `int`
    // candidate does not rank at all.
    if matches!(from.bare(), Ty::NullPtr) {
        if to.is_ptr() {
            return Some(Rank::Exact);
        }
        if matches!(to, Ty::Bool) {
            return Some(Rank::Convert);
        }
        if matches!(to, Ty::NullPtr) {
            return Some(Rank::Exact);
        }
        return None;
    }
    // A POINTER CONVERTS TO `std::nullptr_t` NOWHERE, and saying so here keeps
    // the error on the program rather than on a later stage: `nullptr_t p = q;`
    // is not C++.
    if matches!(to, Ty::NullPtr) {
        return None;
    }
    if from.is_arithmetic() && to.is_arithmetic() {
        // A promotion keeps the value; anything else is an ordinary
        // conversion, which ranks worse and is what makes `f(int)` beat
        // `f(double)` for a `char` argument.
        let promote = matches!(
            (from.bare(), to),
            // An unscoped enumeration PROMOTES to int - it does not merely
            // convert. `ToStr(v, buf, BUF_SIZE)` passes an enumerator where
            // an `int` is wanted, and ranking that as an ordinary conversion
            // made it the worst conversion of every candidate, which hid the
            // one that actually differed.
            (Ty::Enum(_), Ty::Int)
                | (Ty::Bool, Ty::Int)
                | (Ty::Char, Ty::Int)
                | (Ty::SChar, Ty::Int)
                | (Ty::UChar, Ty::Int)
                | (Ty::Short, Ty::Int)
                | (Ty::UShort, Ty::Int)
                | (Ty::Float, Ty::Double)
        );
        return Some(if promote { Rank::Promote } else { Rank::Convert });
    }
    if from.is_class() && to.is_class() {
        if let (Some(d), Some(b)) = (from.class_of(), to.class_of()) {
            if classes.derives(d, b) {
                return Some(Rank::ToBase);
            }
        }
    }
    None
}
