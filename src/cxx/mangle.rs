//! Itanium C++ ABI name mangling.
//!
//! THE REAL ONE, NOT A SCHEME OF THIS COMPILER'S OWN. A C++ compiler is only
//! useful if its output links against everyone else's, and a mangled name is
//! the whole of that contract: `std::string`'s constructor is
//! `_ZNSt7__cxx1112basic_stringIcSt11char_traitsIcESaIcEEC1Ev` in every
//! compiler that follows the ABI, and a name invented here would be a
//! compiler that can only call itself.
//!
//! The shape, from the specification:
//!
//!   _Z <name> <parameter types>
//!
//! where a name is a length-prefixed identifier, a nested name is
//! `N <parts> E`, and a constructor and destructor are `C1` and `D1`. A
//! function with no parameters takes `v`, because an empty parameter list
//! would be ambiguous with the next thing in the string.
//!
//! SUBSTITUTIONS ARE THE HARD PART AND THEY ARE NOT OPTIONAL. The ABI says a
//! type already written is referred to again as `S_`, `S0_`, `S1_` and so on,
//! and a compiler that spells it out instead produces a name no other
//! compiler and no existing library will match. `void f(C*, C*)` is
//! `_Z1fP1CS1_` and not `_Z1fP1CP1C`; the second is a different symbol
//! altogether.
//!
//! WHAT IS NOT MANGLED: a function declared `extern "C"`, and `main`. Both
//! keep the name they are written with, which is what makes a C++ program
//! callable from C and linkable by a C runtime.

use std::collections::HashMap;

use super::ty::{Class, Classes, FnTy, Func, TParamTy, Ty};

/// A TYPE IN A TEMPLATE'S SIGNATURE, AS WRITTEN.
///
/// The ABI writes a function template's return and parameter types from the
/// DECLARATION, with the template parameters still in them, and not from the
/// arguments they were substituted with:
///
///     template <class T, unsigned long N>
///     void grow(T *p, Vec<T, N> &v);
///
///     grow<const char *, 10>   ->   _ZN2ns4growIPKcLm10EEEvPT_RNS_3VecIS3_XT0_EEE
///                                                            ^^^^ ^^^^^^^^^^^^^^
///
/// `PT_` is `T*` and `XT0_E` is `N`. Writing `PKc` and `Lm10E` there - the
/// substituted types, which is all a `Func` used to carry - produces a name
/// that is perfectly self-consistent and that no other compiler's object
/// file resolves.
///
/// ONLY THE PARTS THAT MENTION A PARAMETER ARE KEPT AS PATTERN. Everything
/// else is resolved at instantiation and mangled exactly as any other type,
/// which is what `Done` is: the ordinary path, unchanged, for the ordinary
/// case. `Lower::pattern` builds these.
#[derive(Clone, Debug)]
pub enum Pat {
    /// A subtree mentioning no template parameter: resolved, and mangled by
    /// `Mangler::ty` like anything else.
    Done(Ty),
    /// The template parameter at this position, used AS A TYPE: `T_`, `T0_`.
    Param(usize),
    Ptr(Box<Pat>),
    Ref(Box<Pat>),
    RvalueRef(Box<Pat>),
    Const(Box<Pat>),
    Volatile(Box<Pat>),
    Array(Box<Pat>, Bound),
    Func { ret: Box<Pat>, params: Vec<Pat> },
    /// A class template named with at least one pattern argument: the scope
    /// it was DECLARED in, its template name, and its arguments.
    Inst { scope: Vec<String>, name: String, args: Vec<Arg> },
    /// A name reached THROUGH a template parameter: `typename T::value` is
    /// `N T_ 5value E`.
    Nested(Box<Pat>, Vec<String>),
}

/// An array's bound in a pattern: a number, or an expression that depends on
/// a template parameter - `T (&)[N]` is `R A T0_ _ T_`.
#[derive(Clone, Debug)]
pub enum Bound {
    Unsized,
    Fixed(u64),
    Expr(PExpr),
}

/// ONE TEMPLATE ARGUMENT in a pattern.
#[derive(Clone, Debug)]
pub enum Arg {
    Ty(Pat),
    /// A non-type argument that is a constant, with the declared type of the
    /// parameter it is given for: `Li4E`, `Lm4E`.
    Value(i64, Option<Ty>),
    /// A non-type argument that DEPENDS on a parameter. The ABI wraps an
    /// expression written where a template argument belongs: `X <expr> E`.
    Expr(PExpr),
}

/// THE ABI's `<expression>`, as much of it as a non-type template argument
/// needs: `Box<T, N + 1>` is `...IT_XplT0_Li1EEE`.
#[derive(Clone, Debug)]
pub enum PExpr {
    /// The non-type template parameter at this position: `T_`, `T0_`.
    Param(usize),
    /// A literal, with the type it is written as.
    Int(i64, Option<Ty>),
    /// An operator from the ABI's table and its operands.
    Unary(&'static str, Box<PExpr>),
    Binary(&'static str, Box<PExpr>, Box<PExpr>),
}

/// The state one mangled name is built in. The substitution table is per
/// name, which is why this is a struct rather than a free function.
pub struct Mangler<'a> {
    /// Write a destructor as `D0`, the DELETING destructor, rather than `D1`.
    /// See the vtable's two destructor slots in `body::emit_vtables`.
    d0: bool,
    /// Write a constructor or destructor as the BASE-OBJECT one, `C2`/`D2`.
    base: bool,
    pub(crate) out: String,
    /// Every component already written, in the order it was first written, so
    /// a repeat becomes `S_`, `S0_`, `S1_`.
    seen: Vec<String>,
    classes: &'a Classes,
    subs: HashMap<String, usize>,
}

impl<'a> Mangler<'a> {
    pub fn new(classes: &'a Classes) -> Mangler<'a> {
        Mangler {
            d0: false,
            base: false,
            out: String::new(),
            seen: Vec::new(),
            classes,
            subs: HashMap::new(),
        }
    }

    /// The symbol for the BASE-OBJECT constructor or destructor, `C2` / `D2`.
    pub fn base_object(mut self, f: &Func) -> String {
        self.base = true;
        self.function(f)
    }

    /// The symbol for the DELETING destructor, `_ZN1CD0Ev`.
    pub fn deleting_dtor(mut self, f: &Func) -> String {
        self.d0 = true;
        self.function(f)
    }

    /// The symbol for a function.
    pub fn function(mut self, f: &Func) -> String {
        if f.extern_c || (f.name == "main" && f.owner.is_none() && f.scope.is_empty()) {
            return f.name.clone();
        }
        self.out.push_str("_Z");
        // A function template's arguments come after its name and before its
        // parameters - and, for a NESTED name, INSIDE it: g++ writes
        // `_ZN2ns4growIPKcLm10EEE...`, with the argument list before the `E`
        // that closes the nested name. Writing it after produced
        // `_ZN2ns4growEI...`, which is not a name at all.
        self.name_of(f);
        if !f.targs.is_empty() {
            // See `Func::pat_ret`: the ABI writes a template's own
            // declaration, not the arguments it was instantiated with.
            // THE TEMPLATE-ID IS ITSELF A SUBSTITUTION CANDIDATE, and leaving
            // it out shifts every later index by one: g++ writes
            // `_Z4echoIiET_S0_`, where `S0_` is the second candidate. Without
            // this the same name came out `_Z4echoIiET_S_`, which is a symbol
            // nothing resolves.
            self.remember(format!("TID:{}", f.name));
            // The return type is written too, and only for a template -
            // because two instantiations can differ in nothing else. A
            // CONSTRUCTOR OR DESTRUCTOR IS THE EXCEPTION: it has no return
            // type in the encoding, template or not, and writing the `v` its
            // `Func` carries would be a name no other compiler produces.
            if !f.is_ctor && !f.is_dtor {
                match f.pat_ret.clone() {
                    Some(p) => self.pat(&p),
                    None => {
                        let ret = f.ret.clone();
                        self.ty(&ret);
                    }
                }
            }
        }
        // `THIS` IS NOT A MANGLED PARAMETER.
        //
        // This front end gives a non-static member function an explicit first
        // parameter, because the C tree it lowers to has no notion of a
        // member - but the ABI does not write it. g++ mangles
        // `XMLElement::FindOrCreateAttribute(const char*)` as
        // `_ZN8tinyxml210XMLElement21FindOrCreateAttributeEPKc`, and writing
        // `this` as well produced `...EPS_PKc`: a name that is perfectly
        // self-consistent, so a program compiled entirely by this compiler
        // links and runs, and that NOTHING ELSE RESOLVES. It took a
        // g++-compiled caller to show it - the mangling unit tests build
        // their own `Func` values and never had a `this` to leave out.
        // A TEMPLATE INSTANTIATION'S PARAMETERS COME FROM ITS DECLARATION.
        // `pat_params` is already free of `this`, because the template wrote
        // no `this` either.
        if let Some(ps) = f.pat_params.clone() {
            if ps.is_empty() {
                self.out.push('v');
            } else {
                for p in &ps {
                    let p = p.bare().clone();
                    self.pat(&p);
                }
            }
            return self.out;
        }
        let skip = usize::from(f.owner.is_some() && !f.is_static);
        let written = &f.params[skip.min(f.params.len())..];
        if written.is_empty() {
            self.out.push('v');
        } else {
            // A TOP-LEVEL cv-QUALIFIER ON A PARAMETER IS NOT PART OF THE
            // TYPE. `void f(char * const)` and `void f(char *)` are one
            // function - the const only binds the callee's own copy - so g++
            // mangles both as `_Z1fPc`. Writing the `K` declares a second
            // overload that does not exist.
            let ps: Vec<Ty> = written.iter().map(|p| p.1.bare().clone()).collect();
            for p in &ps {
                self.ty(p);
            }
        }
        self.out
    }

    /// The symbol for a class's vtable: `_ZTV1C`, or
    /// `_ZTVN8tinyxml210XMLPrinterE` for one in a namespace.
    pub fn vtable(mut self, c: usize) -> String {
        self.out.push_str("_ZTV");
        self.class_name(c);
        self.out
    }

    /// The symbol for a static data member or a namespace-scope variable.
    pub fn variable(mut self, scope: &[String], name: &str) -> String {
        if scope.is_empty() {
            return name.to_string();
        }
        self.out.push_str("_ZN");
        for p in scope {
            self.source_name(p);
        }
        self.source_name(name);
        self.out.push('E');
        self.out
    }

    /// The name part: either a plain source name or a nested one.
    fn name_of(&mut self, f: &Func) {
        let nested = f.owner.is_some() || !f.scope.is_empty();
        if !nested {
            self.unqualified(f);
            self.template_args(f);
            return;
        }
        self.out.push('N');
        // A const member function's `this` is a pointer to const, and the ABI
        // writes that as a `K` on the nested name rather than on a parameter.
        if f.konst {
            self.out.push('K');
        }
        match f.owner {
            Some(c) => self.class_name_inner(c),
            None => {
                let scope = f.scope.clone();
                self.scope_prefix(&scope);
            }
        }
        self.unqualified(f);
        self.template_args(f);
        self.out.push('E');
    }

    /// `I <args> E` after an unqualified name, where there are any.
    fn template_args(&mut self, f: &Func) {
        if f.targs.is_empty() {
            return;
        }
        self.out.push('I');
        let targs = f.targs.clone();
        let tps = f.tparams.clone();
        for (k, a) in targs.iter().enumerate() {
            self.one_targ(a, &tps, k);
        }
        self.out.push('E');
    }

    /// One template argument, which needs the PARAMETER it is given for: a
    /// non-type argument is written `L <type> <value> E` and the type is the
    /// parameter's, not anything the value itself carries.
    fn one_targ(&mut self, a: &Ty, tps: &[TParamTy], k: usize) {
        if let Ty::Value(v) = a {
            let declared = tps.get(k).and_then(|p| p.ty.clone());
            self.value(*v, declared.as_ref());
            return;
        }
        self.ty(a);
    }

    /// `L <type> <value> E` - the ABI's `<expr-primary>` for an integer.
    ///
    /// NOT A SUBSTITUTION CANDIDATE, which is the detail that shifts every
    /// later index if it is got wrong.
    fn value(&mut self, v: i64, declared: Option<&Ty>) {
        self.out.push('L');
        match declared {
            Some(t) => {
                let t = t.bare().clone();
                self.ty(&t);
            }
            // THE PARAMETER'S TYPE WAS NOT RECORDED, which now happens only
            // where a value reaches here without the declaration behind it -
            // an argument deduced for a parameter this compiler never saw
            // declared. The sign is all there is to go on, and the failure
            // mode is an unresolved symbol naming what it wanted.
            None => self.out.push(if v < 0 { 'l' } else { 'm' }),
        }
        if v < 0 {
            self.out.push('n');
            self.out.push_str(&format!("{}", v.unsigned_abs()));
        } else {
            self.out.push_str(&format!("{v}"));
        }
        self.out.push('E');
    }

    /// One type IN A TEMPLATE'S SIGNATURE. See `Pat`.
    pub fn pat(&mut self, p: &Pat) {
        // A subtree that mentions no parameter is not a pattern at all: it
        // goes through the ordinary path, substitution table and all.
        if let Pat::Done(t) = p {
            let t = t.clone();
            self.ty(&t);
            return;
        }
        let key = key_of_pat(p);
        if self.write_sub(&key) {
            return;
        }
        match p {
            Pat::Done(_) => return,
            Pat::Param(i) => self.template_param(*i),
            Pat::Ptr(i) => {
                self.out.push('P');
                self.pat(i);
            }
            Pat::Ref(i) => {
                self.out.push('R');
                self.pat(i);
            }
            Pat::RvalueRef(i) => {
                self.out.push('O');
                self.pat(i);
            }
            Pat::Const(i) => {
                self.out.push('K');
                self.pat(i);
            }
            Pat::Volatile(i) => {
                self.out.push('V');
                self.pat(i);
            }
            Pat::Array(i, b) => {
                self.out.push('A');
                match b {
                    Bound::Unsized => {}
                    Bound::Fixed(n) => self.out.push_str(&n.to_string()),
                    Bound::Expr(e) => {
                        let e = e.clone();
                        self.pexpr(&e);
                    }
                }
                self.out.push('_');
                self.pat(i);
            }
            Pat::Func { ret, params } => {
                self.out.push('F');
                self.pat(ret);
                if params.is_empty() {
                    self.out.push('v');
                } else {
                    for q in params {
                        self.pat(q);
                    }
                }
                self.out.push('E');
            }
            Pat::Inst { scope, name, args } => {
                // `N ... E` wherever there is a scope, exactly as
                // `class_name` does for an instantiated class.
                let nested = !scope.is_empty();
                if nested {
                    self.out.push('N');
                }
                let scope = scope.clone();
                self.scope_prefix(&scope);
                let name = name.clone();
                self.source_name(&name);
                // THE TEMPLATE'S NAME WITHOUT ITS ARGUMENTS is a candidate of
                // its own - `class_name_inner` registers the same key for an
                // instantiated class, and the two must agree or the indices
                // differ between a pattern and a resolved mention of one
                // template in the same name.
                let mut parts = scope.clone();
                parts.push(name.clone());
                self.remember(format!("NS:{}", parts.join("::")));
                self.out.push('I');
                let args = args.clone();
                for a in &args {
                    self.targ(a);
                }
                self.out.push('E');
                if nested {
                    self.out.push('E');
                }
            }
            Pat::Nested(inner, names) => {
                self.out.push('N');
                self.pat(inner);
                let names = names.clone();
                for n in &names {
                    self.source_name(n);
                }
                self.out.push('E');
            }
        }
        self.remember(key);
    }

    /// One template argument in a pattern.
    fn targ(&mut self, a: &Arg) {
        match a {
            Arg::Ty(p) => self.pat(p),
            Arg::Value(v, t) => {
                let t = t.clone();
                self.value(*v, t.as_ref());
            }
            // AN EXPRESSION WHERE A TEMPLATE ARGUMENT BELONGS IS WRAPPED.
            // `Vec<T,N>`'s second argument is `XT0_E` and not `T0_`: the
            // bare form reads as a TYPE parameter in that position, which is
            // a different argument list.
            Arg::Expr(e) => {
                self.out.push('X');
                let e = e.clone();
                self.pexpr(&e);
                self.out.push('E');
            }
        }
    }

    /// The ABI's `<expression>`, for a non-type argument that depends on a
    /// template parameter: `Vec<T, N + 1>` is `...IT_XplT0_Li1EEE`.
    ///
    /// A template parameter written in an EXPRESSION is not a substitution
    /// candidate - only one written as a type is - so nothing is remembered
    /// here.
    fn pexpr(&mut self, e: &PExpr) {
        match e {
            PExpr::Param(i) => self.template_param(*i),
            PExpr::Int(v, t) => {
                let t = t.clone();
                self.value(*v, t.as_ref());
            }
            PExpr::Unary(op, a) => {
                self.out.push_str(op);
                self.pexpr(a);
            }
            PExpr::Binary(op, a, b) => {
                self.out.push_str(op);
                self.pexpr(a);
                self.pexpr(b);
            }
        }
    }

    /// `T_` is the first template parameter, `T0_` the second.
    fn template_param(&mut self, i: usize) {
        self.out.push('T');
        if i > 0 {
            self.out.push_str(&base36(i - 1));
        }
        self.out.push('_');
    }

    /// The last component of a name: a source name, `C1`, `D1`, or an
    /// operator.
    fn unqualified(&mut self, f: &Func) {
        if f.is_ctor {
            // C1 is the complete-object constructor and C2 the base-object
            // one. With no virtual inheritance they are the same code, and
            // `C2` is emitted as an alias - see `cc::ast::Function::aliases`.
            self.out.push_str(if self.base { "C2" } else { "C1" });
            return;
        }
        if f.is_dtor {
            self.out.push_str(if self.d0 {
                "D0"
            } else if self.base {
                "D2"
            } else {
                "D1"
            });
            return;
        }
        if let Some(op) = operator_code(&f.name) {
            self.out.push_str(op);
            return;
        }
        let name = f.name.clone();
        self.source_name(&name);
    }

    /// A class USED AS A TYPE, or as the thing a vtable belongs to.
    ///
    /// THE `N ... E` IS PART OF THE TYPE. A class in a namespace is a nested
    /// name wherever it is written, so `tinyxml2::XMLNode*` is
    /// `PNS_7XMLNodeE` and not `P8tinyxml27XMLNode` - the second reads as two
    /// source names with nothing joining them, and resolves to nothing.
    /// Inside a function's own name the `N` and `E` are written by `name_of`,
    /// which is why the components are a separate method.
    fn class_name(&mut self, c: usize) {
        let key = self.class_key(c);
        if self.write_sub(&key) {
            return;
        }
        let cl = &self.classes.list[c];
        // `::std::` IS WRITTEN `St`, AND IT IS NOT A NESTED NAME.
        //
        // `std::logic_error` mangles as `St11logic_error`, with no `N ... E`
        // around it, because `St` already stands for the qualification. Only
        // a name with a FURTHER component inside `std` - the real case being
        // `std::__cxx11::basic_string` - goes back to being nested, as
        // `NSt7__cxx1112basic_stringE`. Writing `N3std11logic_errorE` is a
        // name g++ never emits, so every reference to a standard type was to
        // a symbol nothing defines.
        let std_only =
            cl.parent.is_none() && cl.scope.len() == 1 && cl.scope[0] == "std";
        let nested = (!cl.scope.is_empty() || cl.parent.is_some()) && !std_only;
        if nested {
            self.out.push('N');
        }
        self.class_name_inner(c);
        if nested {
            self.out.push('E');
        }
    }

    /// The key a class is remembered under: its FULL NAME, so that a
    /// namespace prefix written for something else - an enum nested in the
    /// same class, say - finds it. `scope_prefix` builds the same keys.
    fn class_key(&self, c: usize) -> String {
        let cl = &self.classes.list[c];
        let mut parts: Vec<String> = match cl.parent {
            Some(p) => vec![self.class_key(p).trim_start_matches("NS:").to_string()],
            None => cl.scope.clone(),
        };
        let own = match &cl.template {
            Some(t) => format!("{t}<{:?}>", cl.targs),
            None => cl.name.clone(),
        };
        parts.push(own);
        format!("NS:{}", parts.join("::"))
    }

    /// A class's name components, with its namespaces and template
    /// arguments, and WITHOUT the `N ... E` of a nested name.
    fn class_name_inner(&mut self, c: usize) {
        let key = self.class_key(c);
        if self.write_sub(&key) {
            return;
        }
        let cl: Class = self.classes.list[c].clone();
        match cl.parent {
            // THE ENCLOSING CLASS, WITH ITS ARGUMENTS. A nested class's name
            // is its enclosing class's name followed by its own, and for an
            // instantiation that means the arguments too - see `Class::parent`.
            // The components form: the `N ... E` belongs to the whole name.
            Some(p) => self.class_name_inner(p),
            None => {
                let scope = cl.scope.clone();
                self.scope_prefix(&scope);
            }
        }
        match &cl.template {
            Some(t) => {
                let t = t.clone();
                self.source_name(&t);
                // `ns::Vec` - THE NAME WITHOUT ITS ARGUMENTS - is a candidate
                // of its own, written before the argument list. Leaving it
                // out shifted every later index down by one: g++ mangles
                // `Vec<const char*,10>::Push(const char*)` with `S2_` for the
                // parameter and we wrote `S1_`, which is a different symbol.
                let prefix = {
                    let mut parts = cl.scope.clone();
                    parts.push(t.clone());
                    format!("NS:{}", parts.join("::"))
                };
                self.remember(prefix);
                self.out.push('I');
                for (k, a) in cl.targs.iter().enumerate() {
                    self.one_targ(a, &cl.tparams, k);
                }
                self.out.push('E');
            }
            None => {
                let n = cl.name.clone();
                self.source_name(&n);
            }
        }
        self.remember(key);
    }

    fn source_name(&mut self, s: &str) {
        self.out.push_str(&s.len().to_string());
        self.out.push_str(s);
    }

    /// Write `S_`/`Sn_` if this component has been written before, and say so.
    fn write_sub(&mut self, key: &str) -> bool {
        let Some(i) = self.subs.get(key).copied() else {
            return false;
        };
        self.out.push('S');
        if i > 0 {
            // Candidate 0 is `S_`, candidate 1 is `S0_`, candidate 2 is
            // `S1_`. The index written is one less than the candidate's
            // position, and the first one writes nothing at all - which is
            // the detail that makes a hand-written mangler produce names
            // that look right and resolve to nothing.
            self.out.push_str(&base36(i - 1));
        }
        self.out.push('_');
        true
    }

    /// The namespace components of a nested name, substituting the longest
    /// prefix already written and registering each one it writes.
    ///
    /// EVERY PREFIX IS A CANDIDATE, not just the whole name. g++ mangles
    /// `tinyxml2::XMLNode::InsertEndChild(XMLNode*)` as
    /// `_ZN8tinyxml27XMLNode14InsertEndChildEPS0_`: candidate 0 is
    /// `tinyxml2` and candidate 1 is `tinyxml2::XMLNode`, so the parameter is
    /// `PS0_`. Registering only the whole class shifted every index down by
    /// one and produced `PS_` - a name that is internally consistent and that
    /// no other compiler's object file resolves. Sixteen of tinyxml2's
    /// symbols differed in exactly this.
    fn scope_prefix(&mut self, scope: &[String]) {
        let mut start = 0;
        let mut best: Option<(usize, String)> = None;
        for i in 1..=scope.len() {
            let k = format!("NS:{}", scope[..i].join("::"));
            if self.subs.contains_key(&k) {
                best = Some((i, k));
            }
        }
        if let Some((i, k)) = best {
            self.write_sub(&k);
            start = i;
        }
        // `std` AT THE FRONT IS A SUBSTITUTION THE ABI PREDEFINES. It is
        // written `St`, and - unlike a substitution this name earned - it
        // takes no numbered slot and is not remembered, because every name
        // may use it without having written it first.
        if start == 0 && scope.first().map(|s| s.as_str()) == Some("std") {
            self.out.push_str("St");
            start = 1;
        }
        for i in start..scope.len() {
            let part = scope[i].clone();
            self.source_name(&part);
            self.remember(format!("NS:{}", scope[..i + 1].join("::")));
        }
    }

    fn remember(&mut self, key: String) {
        if self.subs.contains_key(&key) {
            return;
        }
        let n = self.seen.len();
        self.seen.push(key.clone());
        self.subs.insert(key, n);
    }

    /// One type.
    pub fn ty(&mut self, t: &Ty) {
        // A built-in has a one-letter code and is never substituted; anything
        // built out of one is.
        if let Some(c) = builtin_code(t) {
            self.out.push(c);
            return;
        }
        // A CLASS KEEPS ITS OWN KEY - its full name - so that a namespace
        // prefix written elsewhere finds it. See `class_key`.
        if let Ty::Class(c) = t {
            self.class_name(*c);
            return;
        }
        let key = key_of(t);
        if self.write_sub(&key) {
            return;
        }
        match t {
            Ty::Const(inner) => {
                self.out.push('K');
                self.ty(inner);
            }
            Ty::Volatile(inner) => {
                self.out.push('V');
                self.ty(inner);
            }
            Ty::Ptr(inner) => {
                self.out.push('P');
                self.ty(inner);
            }
            Ty::Ref(inner) => {
                self.out.push('R');
                self.ty(inner);
            }
            Ty::RvalueRef(inner) => {
                self.out.push('O');
                self.ty(inner);
            }
            Ty::Array(inner, n) => {
                self.out.push('A');
                if let Some(n) = n {
                    self.out.push_str(&n.to_string());
                }
                self.out.push('_');
                self.ty(inner);
            }
            Ty::Func(f) => {
                let f: FnTy = (**f).clone();
                self.out.push('F');
                self.ty(&f.ret);
                if f.params.is_empty() {
                    self.out.push('v');
                } else {
                    for p in &f.params {
                        self.ty(p);
                    }
                }
                self.out.push('E');
            }
            // Handled above, before the generic substitution check.
            Ty::Class(_) => return,
            Ty::Enum(e) => {
                let en = self.classes.enums[*e].clone();
                let nested = !en.scope.is_empty();
                if nested {
                    self.out.push('N');
                    let scope = en.scope.clone();
                    self.scope_prefix(&scope);
                    self.source_name(&en.name);
                    self.out.push('E');
                } else {
                    let n = en.name.clone();
                    self.source_name(&n);
                }
            }
            Ty::Param(i) => {
                // A template parameter is substitutable like anything else,
                // and `Pat::Param` keys the same candidate - `key_of` and
                // `key_of_pat` agree on `T{i}` for exactly that reason.
                self.template_param(*i);
            }
            Ty::Dependent(n) => {
                let n = n.clone();
                self.source_name(&n);
            }
            // A NON-TYPE TEMPLATE ARGUMENT REACHED WITHOUT ITS PARAMETER.
            //
            // An argument list goes through `one_targ`, which has the
            // parameter and so the declared type the ABI wants. This is the
            // path for a `Ty::Value` that arrives anywhere else - inside a
            // pointer, say, where it is not a template argument at all and
            // is a lowering bug rather than a mangling one. The sign is all
            // there is, and the failure is an unresolved symbol.
            Ty::Value(v) => {
                let v = *v;
                self.value(v, None);
                // An `<expr-primary>` is NOT a substitution candidate.
                return;
            }
            // Handled by `builtin_code`.
            _ => {}
        }
        self.remember(key);
    }
}

/// The ABI's codes for the built-in types.
fn builtin_code(t: &Ty) -> Option<char> {
    Some(match t {
        Ty::Void => 'v',
        Ty::Bool => 'b',
        Ty::Char => 'c',
        Ty::SChar => 'a',
        Ty::UChar => 'h',
        Ty::Short => 's',
        Ty::UShort => 't',
        Ty::Int => 'i',
        Ty::UInt => 'j',
        Ty::Long => 'l',
        Ty::ULong => 'm',
        Ty::LongLong => 'x',
        Ty::ULongLong => 'y',
        Ty::Float => 'f',
        Ty::Double => 'd',
        Ty::LongDouble => 'e',
        // The ABI mangles `va_list` as the type it is, `__va_list_tag*`.
        // Nothing here declares a function taking one by name, so this is
        // only to keep `builtin_code` total.
        Ty::VaList => 'P',
        _ => return None,
    })
}

/// A key that is the same for two types the ABI considers the same
/// substitution candidate.
fn key_of(t: &Ty) -> String {
    match t {
        Ty::Const(i) => format!("K{}", key_of(i)),
        Ty::Volatile(i) => format!("V{}", key_of(i)),
        Ty::Ptr(i) => format!("P{}", key_of(i)),
        Ty::Ref(i) => format!("R{}", key_of(i)),
        Ty::RvalueRef(i) => format!("O{}", key_of(i)),
        Ty::Array(i, n) => format!("A{n:?}{}", key_of(i)),
        Ty::Class(c) => format!("C{c}"),
        Ty::Enum(e) => format!("E{e}"),
        Ty::Param(i) => format!("T{i}"),
        Ty::Dependent(n) => format!("D{n}"),
        Ty::Value(v) => format!("L{v}"),
        Ty::Func(f) => {
            let mut s = String::from("F");
            s.push_str(&key_of(&f.ret));
            for p in &f.params {
                s.push_str(&key_of(p));
            }
            s
        }
        other => format!("B{other:?}"),
    }
}

/// The substitution key of a pattern.
///
/// `Pat::Done` and `Pat::Param` deliberately give the SAME key as the `Ty`
/// they stand for, so that one template's resolved mention and another's
/// pattern mention of the same thing are one candidate and not two.
fn key_of_pat(p: &Pat) -> String {
    match p {
        Pat::Done(t) => key_of(t),
        Pat::Param(i) => format!("T{i}"),
        Pat::Ptr(i) => format!("P{}", key_of_pat(i)),
        Pat::Ref(i) => format!("R{}", key_of_pat(i)),
        Pat::RvalueRef(i) => format!("O{}", key_of_pat(i)),
        Pat::Const(i) => format!("K{}", key_of_pat(i)),
        Pat::Volatile(i) => format!("V{}", key_of_pat(i)),
        Pat::Array(i, b) => format!("A{b:?}{}", key_of_pat(i)),
        Pat::Func { ret, params } => {
            let mut s = String::from("F");
            s.push_str(&key_of_pat(ret));
            for q in params {
                s.push_str(&key_of_pat(q));
            }
            s
        }
        Pat::Inst { scope, name, args } => {
            let mut parts = scope.clone();
            parts.push(name.clone());
            let inner: Vec<String> = args
                .iter()
                .map(|a| match a {
                    Arg::Ty(p) => key_of_pat(p),
                    Arg::Value(v, _) => format!("L{v}"),
                    Arg::Expr(e) => format!("X{e:?}"),
                })
                .collect();
            format!("NS:{}<{}>", parts.join("::"), inner.join(","))
        }
        Pat::Nested(i, names) => format!("N{}{}E", key_of_pat(i), names.join("::")),
    }
}

impl Pat {
    /// The pattern without its top-level cv-qualifiers, which a PARAMETER
    /// does not carry into the mangled name - `void f(const T)` and
    /// `void f(T)` are one function. See `Mangler::function`.
    pub fn bare(&self) -> &Pat {
        match self {
            Pat::Const(i) | Pat::Volatile(i) => i.bare(),
            other => other,
        }
    }
}

/// The ABI's base-36 for a substitution index: 0-9 then A-Z.
fn base36(mut n: usize) -> String {
    let digits: Vec<char> = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ".chars().collect();
    let mut out = Vec::new();
    loop {
        out.push(digits[n % 36]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    out.into_iter().collect()
}

/// THE ABI's CODE FOR AN OPERATOR INSIDE AN EXPRESSION.
///
/// NOT THE SAME TABLE AS `operator_code`, and the difference is the thing
/// that would be got wrong: unary minus is `ng` and binary minus is `mi`,
/// unary `+` is `ps` and binary `+` is `pl`, unary `*` is `de` and binary
/// `*` is `ml`, unary `&` is `ad` and binary `&` is `an`. An expression
/// written in a non-type template argument - `Vec<T, N + 1>` - is encoded
/// with these.
pub fn expr_op_code(op: &str, unary: bool) -> Option<&'static str> {
    Some(if unary {
        match op {
            "-" => "ng",
            "+" => "ps",
            "!" => "nt",
            "~" => "co",
            "*" => "de",
            "&" => "ad",
            _ => return None,
        }
    } else {
        match op {
            "+" => "pl",
            "-" => "mi",
            "*" => "ml",
            "/" => "dv",
            "%" => "rm",
            "&" => "an",
            "|" => "or",
            "^" => "eo",
            "<<" => "ls",
            ">>" => "rs",
            "<" => "lt",
            ">" => "gt",
            "<=" => "le",
            ">=" => "ge",
            "==" => "eq",
            "!=" => "ne",
            "&&" => "aa",
            "||" => "oo",
            _ => return None,
        }
    })
}

/// The ABI's code for an overloaded operator, or `None` for an ordinary name.
pub fn operator_code(name: &str) -> Option<&'static str> {
    let op = name.strip_prefix("operator")?;
    Some(match op.trim() {
        "new" => "nw",
        "delete" => "dl",
        "new[]" => "na",
        "delete[]" => "da",
        "+" => "pl",
        "-" => "mi",
        "*" => "ml",
        "/" => "dv",
        "%" => "rm",
        "&" => "an",
        "|" => "or",
        "^" => "eo",
        "=" => "aS",
        "+=" => "pL",
        "-=" => "mI",
        "*=" => "mL",
        "/=" => "dV",
        "%=" => "rM",
        "&=" => "aN",
        "|=" => "oR",
        "^=" => "eO",
        "<<" => "ls",
        ">>" => "rs",
        "<<=" => "lS",
        ">>=" => "rS",
        "==" => "eq",
        "!=" => "ne",
        "<" => "lt",
        ">" => "gt",
        "<=" => "le",
        ">=" => "ge",
        "!" => "nt",
        "&&" => "aa",
        "||" => "oo",
        "++" => "pp",
        "--" => "mm",
        "," => "cm",
        "->*" => "pm",
        "->" => "pt",
        "()" => "cl",
        "[]" => "ix",
        "~" => "co",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cc::lex::{FileId, Loc};
    use crate::cxx::ty::{Class, EnumDef};

    fn classes() -> Classes {
        let mut c = Classes::new();
        c.list.push(Class {
            name: "C".into(),
            scope: Vec::new(),
            bases: Vec::new(),
            base_slots: Vec::new(),
            fields: Vec::new(),
            methods: Vec::new(),
            parent: None,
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
        c.list.push(Class {
            name: "Box".into(),
            scope: vec!["ns".into()],
            bases: Vec::new(),
            base_slots: Vec::new(),
            fields: Vec::new(),
            methods: Vec::new(),
            parent: None,
            is_union: false,
            complete: true,
            targs: vec![Ty::Int],
            tparams: vec![TParamTy { name: "T".into(), ty: None }],
            template: Some("Box".into()),
            vslots: Vec::new(),
            secondary: Vec::new(),
            record: None,
            as_base: None,
            pod_layout: false,
        });
        c.enums.push(EnumDef {
            name: "Colour".into(),
            scope: Vec::new(),
            values: Vec::new(),
        });
        c
    }

    fn func(name: &str, params: Vec<Ty>) -> Func {
        Func {
            inline: false,
            name: name.into(),
            scope: Vec::new(),
            owner: None,
            ret: Ty::Void,
            params: params.into_iter().map(|t| (String::new(), t)).collect(),
            defaults: Vec::new(),
            variadic: false,
            is_static: false,
            is_virtual: false,
            is_ctor: false,
            is_dtor: false,
            konst: false,
            extern_c: false,
            body: None,
            symbol: String::new(),
            vslot: None,
            vbase: None,
            tparams: Vec::new(),
            targs: Vec::new(),
            pat_ret: None,
            pat_params: None,
            inits: Vec::new(),
            loc: Loc::new(FileId(0), 1, 1),
        }
    }

    fn mangle(f: &Func) -> String {
        let c = classes();
        Mangler::new(&c).function(f)
    }

    /// A member function of class 0 (`C`), built the way `declare_fn` builds
    /// one: `this` is the FIRST PARAMETER, because the C tree this lowers to
    /// has no notion of a member.
    fn method(name: &str, params: Vec<Ty>, konst: bool) -> Func {
        let mut f = func(name, params);
        f.owner = Some(0);
        f.konst = konst;
        let this = Ty::Class(0);
        let this = if konst { Ty::Const(Box::new(this)) } else { this };
        f.params.insert(0, ("this".into(), Ty::Ptr(Box::new(this))));
        f.defaults.insert(0, None);
        f
    }

    /// `this` IS NOT A MANGLED PARAMETER, and these are the names g++ gives
    /// the same four declarations.
    ///
    /// Every other test here builds a `Func` with no owner, so none of them
    /// could ever have caught the extra parameter: the names were
    /// self-consistent and resolved against nothing else.
    #[test]
    fn this_is_not_mangled() {
        assert_eq!(mangle(&method("f", Vec::new(), false)), "_ZN1C1fEv");
        assert_eq!(mangle(&method("f", Vec::new(), true)), "_ZNK1C1fEv");
        assert_eq!(
            mangle(&method("g", vec![Ty::Ptr(Box::new(Ty::Const(Box::new(Ty::Char))))], false)),
            "_ZN1C1gEPKc"
        );
        assert_eq!(
            mangle(&method("h", vec![Ty::Int, Ty::Int], true)),
            "_ZNK1C1hEii"
        );
    }

    #[test]
    fn a_function_with_no_parameters_takes_v() {
        // Not an empty list: `_Z1f` would run into whatever follows.
        assert_eq!(mangle(&func("f", vec![])), "_Z1fv");
    }

    #[test]
    fn the_builtin_codes_are_the_abis() {
        assert_eq!(mangle(&func("f", vec![Ty::Int])), "_Z1fi");
        assert_eq!(mangle(&func("f", vec![Ty::Char, Ty::Bool])), "_Z1fcb");
        assert_eq!(mangle(&func("f", vec![Ty::ULong, Ty::Double])), "_Z1fmd");
        // `char`, `signed char` and `unsigned char` are three types.
        assert_eq!(mangle(&func("f", vec![Ty::Char, Ty::SChar, Ty::UChar])), "_Z1fcah");
    }

    #[test]
    fn a_const_pointee_is_written_where_it_is_not_top_level() {
        // Inside a pointer the qualifier is part of the type and must be
        // written: `const char *` is not `char *`.
        let c = classes();
        let mut m = Mangler::new(&c);
        m.ty(&Ty::Const(Box::new(Ty::Ptr(Box::new(Ty::Char)))));
        assert_eq!(m.out, "KPc");
    }

    #[test]
    fn a_pointer_and_a_reference_wrap_their_target() {
        assert_eq!(mangle(&func("f", vec![Ty::Ptr(Box::new(Ty::Int))])), "_Z1fPi");
        assert_eq!(mangle(&func("f", vec![Ty::Ref(Box::new(Ty::Int))])), "_Z1fRi");
        assert_eq!(
            mangle(&func("f", vec![Ty::Ptr(Box::new(Ty::Const(Box::new(Ty::Char))))])),
            "_Z1fPKc"
        );
        // `char * const` AS A PARAMETER is the same function as `char *`:
        // the qualifier binds the callee's own copy and nothing else, which
        // is why it is stripped rather than written. g++ agrees - see
        // `experiments/060`'s control.
        assert_eq!(
            mangle(&func("f", vec![Ty::Const(Box::new(Ty::Ptr(Box::new(Ty::Char))))])),
            "_Z1fPc"
        );
    }

    #[test]
    fn a_repeated_type_becomes_a_substitution() {
        // `_Z1fP1CP1C` is a DIFFERENT symbol from what every other compiler
        // produces, so this is not a size optimisation.
        let c = Ty::Class(0);
        let pc = Ty::Ptr(Box::new(c.clone()));
        assert_eq!(mangle(&func("f", vec![pc.clone(), pc.clone()])), "_Z1fP1CS0_");
        // The class itself is the first component, the pointer the second: so
        // a later bare `C` is `S_` and a later `C*` is `S1_`.
        assert_eq!(mangle(&func("f", vec![pc, c])), "_Z1fP1CS_");
    }

    #[test]
    fn a_member_function_is_a_nested_name() {
        let f = method("set", vec![Ty::Int], false);
        assert_eq!(mangle(&f), "_ZN1C3setEi");
    }

    #[test]
    fn a_const_member_function_carries_the_k_on_the_name() {
        // NOT on a parameter: the ABI puts it on the nested name, and putting
        // it anywhere else produces a symbol nothing resolves.
        let f = method("get", vec![], true);
        assert_eq!(mangle(&f), "_ZNK1C3getEv");
    }

    #[test]
    fn a_constructor_and_a_destructor_have_their_own_codes() {
        let mut f = method("C", vec![Ty::Int], false);
        f.is_ctor = true;
        assert_eq!(mangle(&f), "_ZN1CC1Ei");
        let mut d = method("~C", vec![], false);
        d.is_dtor = true;
        assert_eq!(mangle(&d), "_ZN1CD1Ev");
    }

    #[test]
    fn a_namespace_is_part_of_the_name() {
        let mut f = func("g", vec![Ty::Int]);
        f.scope = vec!["ns".into()];
        assert_eq!(mangle(&f), "_ZN2ns1gEi");
    }

    #[test]
    fn an_operator_has_a_code_rather_than_a_name() {
        let f = method("operator+", vec![Ty::Class(0)], false);
        assert_eq!(mangle(&f), "_ZN1CplES_");
    }

    #[test]
    fn a_template_instantiation_carries_its_arguments_and_its_return_type() {
        let mut f = func("echo", vec![Ty::Param(0)]);
        f.tparams = vec![TParamTy { name: "T".into(), ty: None }];
        f.targs = vec![Ty::Int];
        f.ret = Ty::Param(0);
        // `IiE` then the return type then the parameters.
        assert_eq!(mangle(&f), "_Z4echoIiET_S0_");
    }

    /// A function template built the way an instantiation is: the
    /// substituted parameters that code generation uses, AND the signature
    /// as the template wrote it, which is what the name is made from.
    fn template(
        name: &str,
        scope: &[&str],
        tparams: Vec<(&str, Option<Ty>)>,
        targs: Vec<Ty>,
        ret: Pat,
        params: Vec<Pat>,
    ) -> Func {
        let mut f = func(name, Vec::new());
        f.scope = scope.iter().map(|s| (*s).to_string()).collect();
        f.tparams = tparams
            .into_iter()
            .map(|(n, t)| TParamTy { name: n.into(), ty: t })
            .collect();
        f.targs = targs;
        f.pat_ret = Some(ret);
        f.pat_params = Some(params);
        f
    }

    /// EVERY NAME HERE CAME OUT OF G++, not out of the specification.
    ///
    /// `experiments/062-function-template-mangling` compiles twenty-three
    /// template shapes with g++ and reads the symbols back with `nm`; these
    /// are those symbols. The rule they establish is the one this compiler
    /// got wrong for as long as it had templates: after the argument list
    /// the ABI writes the DECLARATION's types, with the template parameters
    /// still in them, and not the arguments they were substituted with.
    #[test]
    fn a_templates_signature_is_mangled_from_its_declaration() {
        // template <class T> T echo(T);  ->  echo<int>
        //
        // `T_` is the return and the parameter is the same `T_` again - as a
        // SUBSTITUTION, because a template parameter is a candidate like any
        // other type. Candidate 0 is `ns`, 1 is the template-id, 2 is `T_`.
        assert_eq!(
            mangle(&template(
                "echo",
                &["ns"],
                vec![("T", None)],
                vec![Ty::Int],
                Pat::Param(0),
                vec![Pat::Param(0)],
            )),
            "_ZN2ns4echoIiEET_S1_"
        );
        // template <class T, unsigned long N> void grow(T*, Vec<T,N>&);
        //
        // The shape the old recorded divergence was written against. `S3_`
        // is the `T_` of the first parameter and `XT0_E` is `N` - an
        // expression where a template argument belongs, which the ABI wraps.
        assert_eq!(
            mangle(&template(
                "grow",
                &["ns"],
                vec![("T", None), ("N", Some(Ty::ULong))],
                vec![Ty::Ptr(Box::new(Ty::Const(Box::new(Ty::Char)))), Ty::Value(10)],
                Pat::Done(Ty::Void),
                vec![
                    Pat::Ptr(Box::new(Pat::Param(0))),
                    Pat::Ref(Box::new(Pat::Inst {
                        scope: vec!["ns".into()],
                        name: "Vec".into(),
                        args: vec![Arg::Ty(Pat::Param(0)), Arg::Expr(PExpr::Param(1))],
                    })),
                ],
            )),
            "_ZN2ns4growIPKcLm10EEEvPT_RNS_3VecIS3_XT0_EEE"
        );
        // template <class T, unsigned long N> void arr(T (&)[N]);
        //
        // AN ARRAY BOUND IS AN EXPRESSION AND NOT A TEMPLATE ARGUMENT, so
        // the same `N` is written bare here: `AT0__T_`, not `AXT0_E_T_`.
        assert_eq!(
            mangle(&template(
                "arr",
                &["ns"],
                vec![("T", None), ("N", Some(Ty::ULong))],
                vec![Ty::Int, Ty::Value(7)],
                Pat::Done(Ty::Void),
                vec![Pat::Ref(Box::new(Pat::Array(
                    Box::new(Pat::Param(0)),
                    Bound::Expr(PExpr::Param(1)),
                )))],
            )),
            "_ZN2ns3arrIiLm7EEEvRAT0__T_"
        );
        // template <class T> void callback(void (*)(T), T);
        assert_eq!(
            mangle(&template(
                "callback",
                &["ns"],
                vec![("T", None)],
                vec![Ty::Int],
                Pat::Done(Ty::Void),
                vec![
                    Pat::Ptr(Box::new(Pat::Func {
                        ret: Box::new(Pat::Done(Ty::Void)),
                        params: vec![Pat::Param(0)],
                    })),
                    Pat::Param(0),
                ],
            )),
            "_ZN2ns8callbackIiEEvPFvT_ES1_"
        );
        // template <class T, unsigned long N> void arith(Box<T, N + 1>&);
        //
        // THE ABI's EXPRESSION ENCODING, and `pl` is BINARY plus - the unary
        // one is `ps`, which is the sort of detail a mangler gets wrong once.
        assert_eq!(
            mangle(&template(
                "arith",
                &["ns2"],
                vec![("T", None), ("N", Some(Ty::ULong))],
                vec![Ty::Char, Ty::Value(3)],
                Pat::Done(Ty::Void),
                vec![Pat::Ref(Box::new(Pat::Inst {
                    scope: vec!["ns2".into()],
                    name: "Box".into(),
                    args: vec![
                        Arg::Ty(Pat::Param(0)),
                        Arg::Expr(PExpr::Binary(
                            "pl",
                            Box::new(PExpr::Param(1)),
                            Box::new(PExpr::Int(1, Some(Ty::Int))),
                        )),
                    ],
                }))],
            )),
            "_ZN3ns25arithIcLm3EEEvRNS_3BoxIT_XplT0_Li1EEEE"
        );
        // template <class T> void dep(typename T::value);
        assert_eq!(
            mangle(&template(
                "dep",
                &["ns2"],
                vec![("T", None)],
                vec![Ty::Class(0)],
                Pat::Done(Ty::Void),
                vec![Pat::Nested(Box::new(Pat::Param(0)), vec!["value".into()])],
            )),
            "_ZN3ns23depI1CEEvNT_5valueE"
        );
    }

    /// A NON-TYPE ARGUMENT IS WRITTEN WITH ITS PARAMETER'S DECLARED TYPE.
    ///
    /// `10` for an `unsigned long` parameter is `Lm10E` and for an `int` one
    /// `Li10E`: two different symbols. The parser read that type and threw
    /// it away, which left the sign to guess from and made `m` the answer
    /// for everything non-negative.
    #[test]
    fn a_non_type_argument_carries_its_parameters_type() {
        let nontype = |t: Option<Ty>| {
            mangle(&template(
                "nontype",
                &["ns"],
                vec![("N", t)],
                vec![Ty::Value(10)],
                Pat::Done(Ty::Void),
                Vec::new(),
            ))
        };
        assert_eq!(nontype(Some(Ty::ULong)), "_ZN2ns7nontypeILm10EEEvv");
        assert_eq!(nontype(Some(Ty::Int)), "_ZN2ns7nontypeILi10EEEvv");
        assert_eq!(nontype(Some(Ty::Bool)), "_ZN2ns7nontypeILb10EEEvv");
        // A negative value: the ABI's `n` goes after the type, not instead
        // of it.
        assert_eq!(
            mangle(&template(
                "nontype",
                &["ns"],
                vec![("N", Some(Ty::Int))],
                vec![Ty::Value(-3)],
                Pat::Done(Ty::Void),
                Vec::new(),
            )),
            "_ZN2ns7nontypeILin3EEEvv"
        );
    }

    /// A TOP-LEVEL QUALIFIER ON A PATTERN PARAMETER IS DROPPED, exactly as
    /// it is on a resolved one: `void f(const T)` and `void f(T)` are one
    /// function. A qualifier INSIDE the type stays - `const T&` is `RKT_`.
    #[test]
    fn a_patterns_top_level_qualifier_is_not_written() {
        assert_eq!(
            mangle(&template(
                "topconst",
                &["ns2"],
                vec![("T", None)],
                vec![Ty::Int],
                Pat::Done(Ty::Void),
                vec![Pat::Const(Box::new(Pat::Param(0)))],
            )),
            "_ZN3ns28topconstIiEEvT_"
        );
        assert_eq!(
            mangle(&template(
                "cref",
                &["ns"],
                vec![("T", None)],
                vec![Ty::Class(0)],
                Pat::Done(Ty::Void),
                vec![Pat::Ref(Box::new(Pat::Const(Box::new(Pat::Param(0)))))],
            )),
            "_ZN2ns4crefI1CEEvRKT_"
        );
    }

    #[test]
    fn a_class_template_writes_its_arguments() {
        let mut f = func("get", vec![]);
        f.owner = Some(1);
        assert_eq!(mangle(&f), "_ZN2ns3BoxIiE3getEv");
    }

    #[test]
    fn extern_c_and_main_are_not_mangled() {
        let mut f = func("puts", vec![Ty::Ptr(Box::new(Ty::Const(Box::new(Ty::Char))))]);
        f.extern_c = true;
        assert_eq!(mangle(&f), "puts");
        let m = func("main", vec![]);
        assert_eq!(mangle(&m), "main");
    }

    #[test]
    fn a_vtable_has_its_own_symbol() {
        let c = classes();
        assert_eq!(Mangler::new(&c).vtable(0), "_ZTV1C");
    }

    #[test]
    fn an_enum_is_named_like_a_class() {
        assert_eq!(mangle(&func("f", vec![Ty::Enum(0)])), "_Z1f6Colour");
    }

    #[test]
    fn the_substitution_index_is_base_36_and_one_less_than_the_ordinal() {
        // The first is `S_`, the second `S0_`, the third `S1_`. Getting the
        // off-by-one wrong produces names that look right and link to nothing.
        assert_eq!(base36(0), "0");
        assert_eq!(base36(9), "9");
        assert_eq!(base36(10), "A");
        assert_eq!(base36(35), "Z");
        assert_eq!(base36(36), "10");
    }
}
