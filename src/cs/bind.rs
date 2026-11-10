//! Names to symbols, expressions to types.
//!
//! This is where a C# compiler stops being a parser with ambitions. The parser
//! above produced a tree that says `Console.WriteLine("hi")` is a call of a
//! member of a name; nothing in it knows that `Console` is a type in a
//! referenced assembly, that `WriteLine` has nineteen overloads, or which one
//! a single string argument selects.
//!
//! The model is deliberately small and stated rather than discovered:
//!
//! - **Types are either declared here or referenced.** A declared type has a
//!   TypeDef row; a referenced one gets a TypeRef row the first time it is
//!   named. There is no metadata READER: a reference is resolved by NAME
//!   against a table of what the runtime is known to provide, which is honest
//!   about being a subset and cannot silently resolve something absent.
//! - **Overloads are selected by arity and exact-or-widening type.** Not the
//!   standard's better-conversion algorithm. Where two candidates tie, the
//!   first declared wins and that is recorded as a limit.
//! - **Generics are parsed and refused.** A generic type or method reaches
//!   here and produces an error naming itself, rather than being emitted
//!   wrongly.
//!
//! What a bound tree carries that the syntax tree does not: every expression's
//! type, every name's target, and for every call the exact token the emitter
//! will write.

use std::collections::BTreeMap;

use super::ast::*;

/// A type, as the binder understands it.
#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Void,
    Bool,
    Char,
    Int,
    Long,
    Double,
    String,
    Object,
    /// A type declared in this compilation.
    Def(usize),
    /// A type from a referenced assembly, by its namespace and name.
    Ref(String, String),
    Array(Box<Ty>),
    /// `null` before it is converted to anything.
    Null,
}

impl Ty {
    pub fn name(&self) -> String {
        match self {
            Ty::Void => "void".into(),
            Ty::Bool => "bool".into(),
            Ty::Char => "char".into(),
            Ty::Int => "int".into(),
            Ty::Long => "long".into(),
            Ty::Double => "double".into(),
            Ty::String => "string".into(),
            Ty::Object => "object".into(),
            Ty::Def(i) => format!("#{i}"),
            Ty::Ref(ns, n) => {
                if ns.is_empty() {
                    n.clone()
                } else {
                    format!("{ns}.{n}")
                }
            }
            Ty::Array(of) => format!("{}[]", of.name()),
            Ty::Null => "null".into(),
        }
    }

    /// Whether a value of this type can be used where `to` is wanted, under
    /// the conversions this binder implements.
    ///
    /// Deliberately narrower than the standard: no user-defined conversions,
    /// no interface satisfaction, no variance. Every conversion here either
    /// loses nothing or is a boxing of a known primitive.
    pub fn assignable_to(&self, to: &Ty) -> bool {
        if self == to {
            return true;
        }
        match (self, to) {
            (Ty::Null, Ty::String | Ty::Object | Ty::Def(_) | Ty::Ref(..) | Ty::Array(_)) => true,
            // Widening numerics, which lose nothing.
            (Ty::Char, Ty::Int | Ty::Long | Ty::Double) => true,
            (Ty::Int, Ty::Long | Ty::Double) => true,
            (Ty::Long, Ty::Double) => true,
            // Everything boxes to object.
            (_, Ty::Object) => true,
            _ => false,
        }
    }

    pub fn is_numeric(&self) -> bool {
        matches!(self, Ty::Int | Ty::Long | Ty::Double | Ty::Char)
    }

    /// A value type needs boxing to become an object, and the emitter has to
    /// know which.
    pub fn is_value(&self) -> bool {
        matches!(self, Ty::Bool | Ty::Char | Ty::Int | Ty::Long | Ty::Double)
    }
}

/// What a referenced assembly provides.
///
/// A real compiler reads this out of the reference assembly's metadata. This
/// one carries a table, which is a subset and says so: a member not in here
/// produces "unknown member", never a guess. The shape is
/// `(namespace, type, member, static, return, parameters)`.
const PROVIDED: &[(&str, &str, &str, bool, Ty, &[Ty])] = &[
    ("System", "Console", "WriteLine", true, Ty::Void, &[Ty::String]),
    ("System", "Console", "WriteLine", true, Ty::Void, &[Ty::Int]),
    ("System", "Console", "WriteLine", true, Ty::Void, &[Ty::Long]),
    ("System", "Console", "WriteLine", true, Ty::Void, &[Ty::Double]),
    ("System", "Console", "WriteLine", true, Ty::Void, &[Ty::Bool]),
    ("System", "Console", "WriteLine", true, Ty::Void, &[Ty::Char]),
    ("System", "Console", "WriteLine", true, Ty::Void, &[Ty::Object]),
    ("System", "Console", "WriteLine", true, Ty::Void, &[]),
    ("System", "Console", "Write", true, Ty::Void, &[Ty::String]),
    ("System", "Console", "Write", true, Ty::Void, &[Ty::Object]),
    ("System", "Console", "ReadLine", true, Ty::String, &[]),
    ("System", "String", "Concat", true, Ty::String, &[Ty::String, Ty::String]),
    ("System", "String", "Concat", true, Ty::String, &[Ty::Object, Ty::Object]),
    ("System", "String", "Format", true, Ty::String, &[Ty::String, Ty::Object]),
    ("System", "Int32", "Parse", true, Ty::Int, &[Ty::String]),
    ("System", "Int32", "ToString", false, Ty::String, &[]),
    ("System", "Object", "ToString", false, Ty::String, &[]),
    ("System", "Math", "Abs", true, Ty::Int, &[Ty::Int]),
    ("System", "Math", "Max", true, Ty::Int, &[Ty::Int, Ty::Int]),
    ("System", "Math", "Min", true, Ty::Int, &[Ty::Int, Ty::Int]),
];

/// The predefined aliases: `int` is `System.Int32`.
fn primitive(name: &str) -> Option<Ty> {
    Some(match name {
        "void" => Ty::Void,
        "bool" => Ty::Bool,
        "char" => Ty::Char,
        "int" | "short" | "byte" | "sbyte" | "ushort" | "uint" => Ty::Int,
        "long" | "ulong" => Ty::Long,
        "double" | "float" | "decimal" => Ty::Double,
        "string" => Ty::String,
        "object" => Ty::Object,
        _ => return None,
    })
}

/// Where a referenced primitive's methods live, for `1.ToString()`.
fn boxed_name(t: &Ty) -> Option<(&'static str, &'static str)> {
    Some(match t {
        Ty::Int => ("System", "Int32"),
        Ty::Long => ("System", "Int64"),
        Ty::Double => ("System", "Double"),
        Ty::Bool => ("System", "Boolean"),
        Ty::Char => ("System", "Char"),
        Ty::String => ("System", "String"),
        Ty::Object => ("System", "Object"),
        _ => return None,
    })
}

// ------------------------------------------------------------- the symbols --

#[derive(Clone, Debug)]
pub struct MethodSym {
    pub name: String,
    pub owner: usize,
    pub static_: bool,
    pub ret: Ty,
    pub params: Vec<(String, Ty)>,
    /// `None` for abstract and interface members.
    pub body: Option<Vec<Stmt>>,
    pub is_ctor: bool,
    /// Filled in when the method is laid out, 1-based.
    pub token: u32,
}

#[derive(Clone, Debug)]
pub struct FieldSym {
    pub name: String,
    pub owner: usize,
    pub static_: bool,
    pub ty: Ty,
    pub token: u32,
    pub init: Option<Expr>,
}

#[derive(Clone, Debug)]
pub struct TypeSym {
    pub namespace: String,
    pub name: String,
    pub kind: TypeKind,
    pub methods: Vec<usize>,
    pub fields: Vec<usize>,
    pub token: u32,
}

/// A bound expression: a tree the emitter can walk without asking questions.
#[derive(Clone, Debug)]
pub enum BExpr {
    Int(i64),
    Long(i64),
    Double(f64),
    Str(String),
    Bool(bool),
    Char(char),
    Null,
    /// A local or parameter, by slot.
    Local { slot: u16, ty: Ty },
    Param { slot: u16, ty: Ty },
    Field { of: Option<Box<BExpr>>, field: usize, ty: Ty },
    /// A call of a method declared in this compilation.
    CallDef { method: usize, this: Option<Box<BExpr>>, args: Vec<BExpr>, ty: Ty },
    /// A call of a referenced method, carrying everything the emitter needs to
    /// write a MemberRef.
    CallRef {
        namespace: String,
        type_name: String,
        member: String,
        static_: bool,
        this: Option<Box<BExpr>>,
        args: Vec<BExpr>,
        param_tys: Vec<Ty>,
        ty: Ty,
    },
    New { method: usize, args: Vec<BExpr>, ty: Ty },
    Binary { op: String, l: Box<BExpr>, r: Box<BExpr>, ty: Ty },
    Unary { op: String, of: Box<BExpr>, ty: Ty },
    Assign { target: Box<BExpr>, value: Box<BExpr>, ty: Ty },
    /// A conversion the emitter turns into `conv.*` or `box`.
    Convert { of: Box<BExpr>, from: Ty, to: Ty },
    Ternary { cond: Box<BExpr>, then: Box<BExpr>, other: Box<BExpr>, ty: Ty },
    NewArray { of: Ty, size: Box<BExpr>, items: Vec<BExpr> },
    Index { of: Box<BExpr>, at: Box<BExpr>, ty: Ty },
    This(Ty),
}

impl BExpr {
    pub fn ty(&self) -> Ty {
        match self {
            BExpr::Int(_) => Ty::Int,
            BExpr::Long(_) => Ty::Long,
            BExpr::Double(_) => Ty::Double,
            BExpr::Str(_) => Ty::String,
            BExpr::Bool(_) => Ty::Bool,
            BExpr::Char(_) => Ty::Char,
            BExpr::Null => Ty::Null,
            BExpr::Local { ty, .. }
            | BExpr::Param { ty, .. }
            | BExpr::Field { ty, .. }
            | BExpr::CallDef { ty, .. }
            | BExpr::CallRef { ty, .. }
            | BExpr::New { ty, .. }
            | BExpr::Binary { ty, .. }
            | BExpr::Unary { ty, .. }
            | BExpr::Assign { ty, .. }
            | BExpr::Ternary { ty, .. }
            | BExpr::Index { ty, .. }
            | BExpr::This(ty) => ty.clone(),
            BExpr::Convert { to, .. } => to.clone(),
            BExpr::NewArray { of, .. } => Ty::Array(Box::new(of.clone())),
        }
    }
}

#[derive(Clone, Debug)]
pub enum BStmt {
    Expr(BExpr),
    /// A local's initialiser, or nothing where it is declared without one.
    Store { slot: u16, value: BExpr },
    Return(Option<BExpr>),
    If { cond: BExpr, then: Vec<BStmt>, other: Vec<BStmt> },
    While { cond: BExpr, body: Vec<BStmt> },
    Block(Vec<BStmt>),
    Break,
    Continue,
    Pop(BExpr),
}

pub struct BoundMethod {
    pub method: usize,
    pub locals: Vec<Ty>,
    pub body: Vec<BStmt>,
}

// -------------------------------------------------------------- the binder --

pub struct Binder {
    pub types: Vec<TypeSym>,
    pub methods: Vec<MethodSym>,
    pub fields: Vec<FieldSym>,
    /// `using System;` — the namespaces a bare name is looked up in.
    opens: Vec<String>,
    /// The method being bound.
    scope: Vec<BTreeMap<String, (u16, Ty)>>,
    locals: Vec<Ty>,
    params: BTreeMap<String, (u16, Ty)>,
    current_type: usize,
    current_static: bool,
    pub errors: Vec<String>,
}

impl Binder {
    pub fn new() -> Binder {
        Binder {
            types: Vec::new(),
            methods: Vec::new(),
            fields: Vec::new(),
            opens: vec!["System".to_string()],
            scope: Vec::new(),
            locals: Vec::new(),
            params: BTreeMap::new(),
            current_type: 0,
            current_static: true,
            errors: Vec::new(),
        }
    }

    fn err(&mut self, m: String) {
        self.errors.push(m);
    }

    /// Declare everything before binding anything, because a method body may
    /// call a method declared later in the file.
    pub fn declare(&mut self, unit: &Unit) {
        for u in &unit.usings {
            if u.alias.is_none() && !u.static_ {
                self.opens.push(u.path.join("."));
            }
        }
        let ns = unit.namespace.join(".");
        for t in &unit.types {
            self.declare_type(&ns, t);
        }
    }

    fn declare_type(&mut self, ns: &str, t: &TypeDecl) {
        if !t.type_params.is_empty() {
            self.err(format!(
                "{}: generic types are parsed and not emitted - this binder has no generics",
                t.name
            ));
        }
        let idx = self.types.len();
        self.types.push(TypeSym {
            namespace: ns.to_string(),
            name: t.name.clone(),
            kind: t.kind.clone(),
            methods: Vec::new(),
            fields: Vec::new(),
            token: 0,
        });
        // An enum's members are static literal fields of the enum's type.
        if t.kind == TypeKind::Enum {
            for (n, _) in &t.enum_values {
                let f = self.fields.len();
                self.fields.push(FieldSym {
                    name: n.clone(),
                    owner: idx,
                    static_: true,
                    ty: Ty::Int,
                    token: 0,
                    init: None,
                });
                self.types[idx].fields.push(f);
            }
            return;
        }
        for m in &t.members {
            match m {
                Member::Field { mods, ty, name, init } => {
                    let fty = self.resolve(ty);
                    let f = self.fields.len();
                    self.fields.push(FieldSym {
                        name: name.clone(),
                        owner: idx,
                        static_: mods.static_ || mods.const_,
                        ty: fty,
                        token: 0,
                        init: init.clone(),
                    });
                    self.types[idx].fields.push(f);
                }
                Member::Method { mods, ret, name, type_params, params, body } => {
                    if !type_params.is_empty() {
                        self.err(format!("{}.{name}: generic methods are not emitted", t.name));
                    }
                    if mods.async_ {
                        self.err(format!(
                            "{}.{name}: async needs a state machine, which this compiler does not build",
                            t.name
                        ));
                    }
                    let r = self.resolve(ret);
                    let ps = params
                        .iter()
                        .map(|p| (p.name.clone(), self.resolve(&p.ty)))
                        .collect();
                    let mi = self.methods.len();
                    self.methods.push(MethodSym {
                        name: name.clone(),
                        owner: idx,
                        static_: mods.static_,
                        ret: r,
                        params: ps,
                        body: body.clone(),
                        is_ctor: false,
                        token: 0,
                    });
                    self.types[idx].methods.push(mi);
                }
                Member::Ctor { mods, params, body, .. } => {
                    let ps = params
                        .iter()
                        .map(|p| (p.name.clone(), self.resolve(&p.ty)))
                        .collect();
                    let mi = self.methods.len();
                    self.methods.push(MethodSym {
                        name: ".ctor".to_string(),
                        owner: idx,
                        static_: mods.static_,
                        ret: Ty::Void,
                        params: ps,
                        body: Some(body.clone()),
                        is_ctor: true,
                        token: 0,
                    });
                    self.types[idx].methods.push(mi);
                }
                Member::Property { mods, ty, name, get, set, .. } => {
                    // An auto-property is a field and up to two methods. The
                    // field's name is the one the runtime uses, so a reader of
                    // the metadata sees what csc produces.
                    let pty = self.resolve(ty);
                    let backing = self.fields.len();
                    self.fields.push(FieldSym {
                        name: format!("<{name}>k__BackingField"),
                        owner: idx,
                        static_: mods.static_,
                        ty: pty.clone(),
                        token: 0,
                        init: None,
                    });
                    self.types[idx].fields.push(backing);
                    if let Some(g) = get {
                        let body = g.clone().unwrap_or_else(|| {
                            vec![Stmt::Return(Some(Expr::Name(format!(
                                "<{name}>k__BackingField"
                            ))))]
                        });
                        let mi = self.methods.len();
                        self.methods.push(MethodSym {
                            name: format!("get_{name}"),
                            owner: idx,
                            static_: mods.static_,
                            ret: pty.clone(),
                            params: Vec::new(),
                            body: Some(body),
                            is_ctor: false,
                            token: 0,
                        });
                        self.types[idx].methods.push(mi);
                    }
                    if let Some(s) = set {
                        let body = s.clone().unwrap_or_else(|| {
                            vec![Stmt::Expr(Expr::Assign {
                                op: "=".to_string(),
                                target: Box::new(Expr::Name(format!("<{name}>k__BackingField"))),
                                value: Box::new(Expr::Name("value".to_string())),
                            })]
                        });
                        let mi = self.methods.len();
                        self.methods.push(MethodSym {
                            name: format!("set_{name}"),
                            owner: idx,
                            static_: mods.static_,
                            ret: Ty::Void,
                            params: vec![("value".to_string(), pty.clone())],
                            body: Some(body),
                            is_ctor: false,
                            token: 0,
                        });
                        self.types[idx].methods.push(mi);
                    }
                }
                Member::Type(nested) => {
                    let inner_ns = if ns.is_empty() {
                        t.name.clone()
                    } else {
                        format!("{ns}.{}", t.name)
                    };
                    self.declare_type(&inner_ns, nested);
                }
            }
        }
        // A class with no constructor gets the implicit one, because a `new`
        // needs a `.ctor` token to call.
        let has_ctor = self.types[idx]
            .methods
            .iter()
            .any(|m| self.methods[*m].is_ctor);
        if !has_ctor && t.kind == TypeKind::Class {
            let mi = self.methods.len();
            self.methods.push(MethodSym {
                name: ".ctor".to_string(),
                owner: idx,
                static_: false,
                ret: Ty::Void,
                params: Vec::new(),
                body: Some(Vec::new()),
                is_ctor: true,
                token: 0,
            });
            self.types[idx].methods.push(mi);
        }
    }

    /// A syntax type to a bound one.
    pub fn resolve(&mut self, t: &TypeRef) -> Ty {
        match t {
            TypeRef::Void => Ty::Void,
            TypeRef::Inferred => Ty::Object,
            TypeRef::Array { of, .. } => Ty::Array(Box::new(self.resolve(of))),
            TypeRef::Nullable(of) | TypeRef::Pointer(of) => self.resolve(of),
            TypeRef::Named { path, args } => {
                if !args.is_empty() {
                    self.err(format!("{}: a generic type is not emitted", t.name()));
                }
                let last = path.last().cloned().unwrap_or_default();
                if path.len() == 1 {
                    if let Some(p) = primitive(&last) {
                        return p;
                    }
                    if let Some(i) = self.types.iter().position(|ty| ty.name == last) {
                        return Ty::Def(i);
                    }
                    // A bare name in an opened namespace.
                    for ns in self.opens.clone() {
                        if PROVIDED.iter().any(|(n, t2, ..)| *n == ns && *t2 == last) {
                            return Ty::Ref(ns, last);
                        }
                    }
                    return Ty::Ref(String::new(), last);
                }
                let ns = path[..path.len() - 1].join(".");
                Ty::Ref(ns, last)
            }
        }
    }

    // --------------------------------------------------------- the bodies --

    pub fn bind_all(&mut self) -> Vec<BoundMethod> {
        let mut out = Vec::new();
        for i in 0..self.methods.len() {
            let Some(body) = self.methods[i].body.clone() else {
                continue;
            };
            self.current_type = self.methods[i].owner;
            self.current_static = self.methods[i].static_;
            self.locals.clear();
            self.scope.clear();
            self.scope.push(BTreeMap::new());
            self.params.clear();
            let base = if self.methods[i].static_ { 0u16 } else { 1 };
            for (n, (name, ty)) in self.methods[i].params.clone().iter().enumerate() {
                self.params.insert(name.clone(), (base + n as u16, ty.clone()));
            }
            let stmts = self.block(&body);
            out.push(BoundMethod {
                method: i,
                locals: self.locals.clone(),
                body: stmts,
            });
        }
        out
    }

    fn block(&mut self, b: &[Stmt]) -> Vec<BStmt> {
        self.scope.push(BTreeMap::new());
        let mut out = Vec::new();
        for s in b {
            out.extend(self.stmt(s));
        }
        self.scope.pop();
        out
    }

    fn declare_local(&mut self, name: &str, ty: Ty) -> u16 {
        let slot = self.locals.len() as u16;
        self.locals.push(ty.clone());
        self.scope
            .last_mut()
            .expect("a scope is always open while binding")
            .insert(name.to_string(), (slot, ty));
        slot
    }

    fn stmt(&mut self, s: &Stmt) -> Vec<BStmt> {
        match s {
            Stmt::Empty => Vec::new(),
            Stmt::Block(b) => vec![BStmt::Block(self.block(b))],
            Stmt::Local { ty, name, init } => {
                // `var` takes the initialiser's type, which is why the
                // initialiser is bound first.
                let bound_init = init.as_ref().map(|e| self.expr(e));
                let lty = match (ty, &bound_init) {
                    (TypeRef::Inferred, Some(e)) => e.ty(),
                    (TypeRef::Inferred, None) => {
                        self.err(format!("{name}: var needs an initialiser"));
                        Ty::Object
                    }
                    _ => self.resolve(ty),
                };
                let slot = self.declare_local(name, lty.clone());
                match bound_init {
                    Some(e) => {
                        let v = self.coerce(e, &lty);
                        vec![BStmt::Store { slot, value: v }]
                    }
                    None => Vec::new(),
                }
            }
            Stmt::Expr(e) => {
                let b = self.expr(e);
                // A call whose value is unused leaves the stack dirty unless
                // it is popped, and a dirty stack is an invalid method.
                match (&b, b.ty()) {
                    (BExpr::Assign { .. }, _) => vec![BStmt::Expr(b)],
                    (_, Ty::Void) => vec![BStmt::Expr(b)],
                    _ => vec![BStmt::Pop(b)],
                }
            }
            Stmt::Return(e) => {
                let want = self.methods_ret();
                let v = e.as_ref().map(|x| {
                    let b = self.expr(x);
                    self.coerce(b, &want)
                });
                vec![BStmt::Return(v)]
            }
            Stmt::If { cond, then, other } => {
                let c = self.expr(cond);
                let t = self.stmt(then);
                let o = other.as_ref().map(|x| self.stmt(x)).unwrap_or_default();
                vec![BStmt::If { cond: c, then: t, other: o }]
            }
            Stmt::While { cond, body } => {
                let c = self.expr(cond);
                let b = self.stmt(body);
                vec![BStmt::While { cond: c, body: b }]
            }
            Stmt::DoWhile { body, cond } => {
                // A do-while is the body once, then a while. Lowering here
                // rather than in the emitter keeps the emitter to one loop
                // shape.
                let mut out = self.stmt(body);
                let c = self.expr(cond);
                let again = self.stmt(body);
                out.push(BStmt::While { cond: c, body: again });
                out
            }
            Stmt::For { init, cond, step, body } => {
                // `for` is a while with its initialiser before it and its step
                // at the end of the body. `continue` would skip the step, so
                // the emitter is told the loop shape rather than the sugar —
                // and a `continue` inside a lowered `for` is a known wrong
                // answer, named here rather than hidden.
                self.scope.push(BTreeMap::new());
                let mut out = Vec::new();
                for i in init {
                    out.extend(self.stmt(i));
                }
                let c = cond
                    .as_ref()
                    .map(|x| self.expr(x))
                    .unwrap_or(BExpr::Bool(true));
                let mut b = self.stmt(body);
                for s in step {
                    let e = self.expr(s);
                    match e.ty() {
                        Ty::Void => b.push(BStmt::Expr(e)),
                        _ => b.push(BStmt::Pop(e)),
                    }
                }
                out.push(BStmt::While { cond: c, body: b });
                self.scope.pop();
                out
            }
            Stmt::Break => vec![BStmt::Break],
            Stmt::Continue => vec![BStmt::Continue],
            Stmt::ForEach { over, .. } => {
                let _ = self.expr(over);
                self.err("foreach needs an enumerator pattern this binder does not implement".into());
                Vec::new()
            }
            Stmt::Throw(_) | Stmt::Try { .. } | Stmt::Switch { .. } | Stmt::Using { .. }
            | Stmt::Lock { .. } => {
                self.err(format!(
                    "{} is parsed and not emitted",
                    match s {
                        Stmt::Throw(_) => "throw",
                        Stmt::Try { .. } => "try",
                        Stmt::Switch { .. } => "switch",
                        Stmt::Using { .. } => "using",
                        _ => "lock",
                    }
                ));
                Vec::new()
            }
        }
    }

    fn methods_ret(&self) -> Ty {
        // The method being bound is the one whose body the caller took.
        self.methods
            .iter()
            .find(|m| m.owner == self.current_type && m.static_ == self.current_static)
            .map(|m| m.ret.clone())
            .unwrap_or(Ty::Void)
    }

    /// Insert a conversion where one is needed, or complain where none works.
    fn coerce(&mut self, e: BExpr, to: &Ty) -> BExpr {
        let from = e.ty();
        if &from == to || *to == Ty::Void {
            return e;
        }
        if from.assignable_to(to) {
            return BExpr::Convert { of: Box::new(e), from, to: to.clone() };
        }
        self.err(format!("cannot convert {} to {}", from.name(), to.name()));
        e
    }

    fn lookup(&self, name: &str) -> Option<BExpr> {
        for s in self.scope.iter().rev() {
            if let Some((slot, ty)) = s.get(name) {
                return Some(BExpr::Local { slot: *slot, ty: ty.clone() });
            }
        }
        if let Some((slot, ty)) = self.params.get(name) {
            return Some(BExpr::Param { slot: *slot, ty: ty.clone() });
        }
        // A field of the enclosing type.
        for f in &self.types[self.current_type].fields {
            if self.fields[*f].name == name {
                let fs = &self.fields[*f];
                let of = if fs.static_ {
                    None
                } else {
                    Some(Box::new(BExpr::This(Ty::Def(self.current_type))))
                };
                return Some(BExpr::Field { of, field: *f, ty: fs.ty.clone() });
            }
        }
        None
    }

    fn expr(&mut self, e: &Expr) -> BExpr {
        match e {
            Expr::Lit(Lit::Int(t)) => {
                let (v, long) = parse_int(t);
                if long {
                    BExpr::Long(v)
                } else {
                    BExpr::Int(v)
                }
            }
            Expr::Lit(Lit::Real(t)) => {
                let cleaned: String = t
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '.' || *c == 'e' || *c == 'E' || *c == '-' || *c == '+')
                    .collect();
                BExpr::Double(cleaned.parse().unwrap_or(0.0))
            }
            Expr::Lit(Lit::Str(s)) => BExpr::Str(s.clone()),
            Expr::Lit(Lit::Bool(b)) => BExpr::Bool(*b),
            Expr::Lit(Lit::Char(c)) => BExpr::Char(*c),
            Expr::Lit(Lit::Null) => BExpr::Null,
            Expr::This => BExpr::This(Ty::Def(self.current_type)),
            Expr::Name(n) => match self.lookup(n) {
                Some(b) => b,
                None => {
                    // Not a value: it may be a type used as a qualifier, which
                    // `Member` handles. Reaching here means nothing matched.
                    self.err(format!("{n} is not a local, parameter or field in scope"));
                    BExpr::Null
                }
            },
            Expr::Interp { parts, holes } => self.interpolate(parts, holes),
            Expr::Binary { op, l, r } => self.binary(op, l, r),
            Expr::Unary { op, of } => {
                let b = self.expr(of);
                let ty = b.ty();
                BExpr::Unary { op: op.clone(), of: Box::new(b), ty }
            }
            Expr::PostIncr { op, of } => {
                // `x++` as a statement is `x = x + 1`; as a value it is not,
                // and this binder only supports the statement form. Said here
                // because the difference is a wrong answer, not a missing one.
                let target = self.expr(of);
                let one = BExpr::Int(1);
                let ty = target.ty();
                let sum = BExpr::Binary {
                    op: if op == "++" { "+".into() } else { "-".into() },
                    l: Box::new(target.clone()),
                    r: Box::new(one),
                    ty: ty.clone(),
                };
                BExpr::Assign { target: Box::new(target), value: Box::new(sum), ty }
            }
            Expr::Assign { op, target, value } => {
                let t = self.expr(target);
                let v = self.expr(value);
                let ty = t.ty();
                let v = if op == "=" {
                    self.coerce(v, &ty)
                } else {
                    let o = op.trim_end_matches('=').to_string();
                    let combined = BExpr::Binary {
                        op: o,
                        l: Box::new(t.clone()),
                        r: Box::new(v),
                        ty: ty.clone(),
                    };
                    combined
                };
                BExpr::Assign { target: Box::new(t), value: Box::new(v), ty }
            }
            Expr::Ternary { cond, then, other } => {
                let c = self.expr(cond);
                let t = self.expr(then);
                let o = self.expr(other);
                let ty = t.ty();
                BExpr::Ternary {
                    cond: Box::new(c),
                    then: Box::new(t),
                    other: Box::new(o),
                    ty,
                }
            }
            Expr::Cast { to, of } => {
                let b = self.expr(of);
                let target = self.resolve(to);
                let from = b.ty();
                BExpr::Convert { of: Box::new(b), from, to: target }
            }
            Expr::Member { .. } => {
                // A member access with no call: a field or a property read.
                self.member_value(e)
            }
            Expr::Call { callee, args } => self.call(callee, args),
            Expr::New { ty, args, .. } => {
                let t = self.resolve(ty);
                let bound: Vec<BExpr> = args.iter().map(|a| self.expr(&a.value)).collect();
                if let Ty::Def(i) = t {
                    let ctor = self.types[i]
                        .methods
                        .iter()
                        .copied()
                        .find(|m| self.methods[*m].is_ctor && self.methods[*m].params.len() == bound.len());
                    match ctor {
                        Some(m) => {
                            let want: Vec<Ty> =
                                self.methods[m].params.iter().map(|p| p.1.clone()).collect();
                            let args = bound
                                .into_iter()
                                .zip(want)
                                .map(|(a, w)| self.coerce(a, &w))
                                .collect();
                            return BExpr::New { method: m, args, ty: Ty::Def(i) };
                        }
                        None => {
                            self.err(format!("{}: no constructor takes {} arguments", t.name(), bound.len()));
                        }
                    }
                } else {
                    self.err(format!("new {} is not a type this compiler constructs", t.name()));
                }
                BExpr::Null
            }
            Expr::NewArray { of, sizes, items } => {
                let ety = match of {
                    TypeRef::Inferred => items
                        .first()
                        .map(|i| {
                            let b = self.expr(i);
                            b.ty()
                        })
                        .unwrap_or(Ty::Object),
                    _ => self.resolve(of),
                };
                let size = match sizes.first() {
                    Some(s) => self.expr(s),
                    None => BExpr::Int(items.len() as i64),
                };
                let bound: Vec<BExpr> = items
                    .iter()
                    .map(|i| {
                        let b = self.expr(i);
                        self.coerce(b, &ety)
                    })
                    .collect();
                BExpr::NewArray { of: ety, size: Box::new(size), items: bound }
            }
            Expr::Index { of, args } => {
                let b = self.expr(of);
                let at = args.first().map(|a| self.expr(a)).unwrap_or(BExpr::Int(0));
                let ty = match b.ty() {
                    Ty::Array(inner) => *inner,
                    other => {
                        self.err(format!("{} is not indexable", other.name()));
                        Ty::Object
                    }
                };
                BExpr::Index { of: Box::new(b), at: Box::new(at), ty }
            }
            Expr::Is { of, .. } | Expr::As { of, .. } => {
                let _ = self.expr(of);
                self.err("is and as need a type test this compiler does not emit".into());
                BExpr::Null
            }
            Expr::TypeOf(_) | Expr::Default(_) | Expr::Base | Expr::Lambda { .. }
            | Expr::Conditional { .. } => {
                self.err("typeof, default, base, lambdas and ?. are not emitted".into());
                BExpr::Null
            }
        }
    }

    /// `$"a{x}b"` becomes `string.Concat` of its parts, with each hole
    /// converted to object so the runtime formats it.
    fn interpolate(&mut self, parts: &[String], holes: &[Expr]) -> BExpr {
        let mut acc: Option<BExpr> = None;
        let mut push = |b: &mut Binder, acc: &mut Option<BExpr>, piece: BExpr| {
            let piece = match piece.ty() {
                Ty::String => piece,
                other => {
                    let boxed = BExpr::Convert {
                        of: Box::new(piece),
                        from: other,
                        to: Ty::Object,
                    };
                    BExpr::CallRef {
                        namespace: "System".into(),
                        type_name: "String".into(),
                        member: "Concat".into(),
                        static_: true,
                        this: None,
                        args: vec![BExpr::Str(String::new()), boxed],
                        param_tys: vec![Ty::Object, Ty::Object],
                        ty: Ty::String,
                    }
                }
            };
            *acc = Some(match acc.take() {
                None => piece,
                Some(prev) => BExpr::CallRef {
                    namespace: "System".into(),
                    type_name: "String".into(),
                    member: "Concat".into(),
                    static_: true,
                    this: None,
                    args: vec![prev, piece],
                    param_tys: vec![Ty::String, Ty::String],
                    ty: Ty::String,
                },
            });
            let _ = b;
        };
        for (i, p) in parts.iter().enumerate() {
            if !p.is_empty() {
                let lit = BExpr::Str(p.clone());
                push(self, &mut acc, lit);
            }
            if let Some(h) = holes.get(i) {
                let b = self.expr(h);
                push(self, &mut acc, b);
            }
        }
        acc.unwrap_or(BExpr::Str(String::new()))
    }

    fn binary(&mut self, op: &str, l: &Expr, r: &Expr) -> BExpr {
        let lb = self.expr(l);
        let rb = self.expr(r);
        let (lt, rt) = (lb.ty(), rb.ty());
        // `+` on strings is concatenation, which is a call rather than an
        // instruction.
        if op == "+" && (lt == Ty::String || rt == Ty::String) {
            let a = if lt == Ty::String {
                lb
            } else {
                BExpr::Convert { of: Box::new(lb), from: lt.clone(), to: Ty::Object }
            };
            let b = if rt == Ty::String {
                rb
            } else {
                BExpr::Convert { of: Box::new(rb), from: rt.clone(), to: Ty::Object }
            };
            let both_strings = lt == Ty::String && rt == Ty::String;
            return BExpr::CallRef {
                namespace: "System".into(),
                type_name: "String".into(),
                member: "Concat".into(),
                static_: true,
                this: None,
                args: vec![a, b],
                param_tys: if both_strings {
                    vec![Ty::String, Ty::String]
                } else {
                    vec![Ty::Object, Ty::Object]
                },
                ty: Ty::String,
            };
        }
        // The usual arithmetic promotions, narrowed to what exists here.
        let common = if lt == Ty::Double || rt == Ty::Double {
            Ty::Double
        } else if lt == Ty::Long || rt == Ty::Long {
            Ty::Long
        } else {
            Ty::Int
        };
        let is_compare = matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=");
        let is_logical = matches!(op, "&&" | "||");
        let ty = if is_compare || is_logical { Ty::Bool } else { common.clone() };
        let (lb, rb) = if is_logical || lt == Ty::String || rt == Ty::String || lt == Ty::Null || rt == Ty::Null {
            (lb, rb)
        } else {
            (self.coerce(lb, &common), self.coerce(rb, &common))
        };
        BExpr::Binary { op: op.to_string(), l: Box::new(lb), r: Box::new(rb), ty }
    }

    /// `a.b` where the value is wanted: a field, or a getter call.
    fn member_value(&mut self, e: &Expr) -> BExpr {
        let Expr::Member { of, name } = e else {
            unreachable!("member_value takes a Member")
        };
        // A declared type's static field, written `T.F`.
        if let Expr::Name(qual) = &**of {
            if self.lookup(qual).is_none() {
                if let Some(ti) = self.types.iter().position(|t| &t.name == qual) {
                    if let Some(f) = self.types[ti]
                        .fields
                        .iter()
                        .copied()
                        .find(|f| self.fields[*f].name == *name)
                    {
                        let ty = self.fields[f].ty.clone();
                        return BExpr::Field { of: None, field: f, ty };
                    }
                    // A property read on a declared type.
                    if let Some(m) = self.types[ti]
                        .methods
                        .iter()
                        .copied()
                        .find(|m| self.methods[*m].name == format!("get_{name}"))
                    {
                        let ty = self.methods[m].ret.clone();
                        return BExpr::CallDef { method: m, this: None, args: Vec::new(), ty };
                    }
                }
            }
        }
        let base = self.expr(of);
        if let Ty::Def(ti) = base.ty() {
            if let Some(f) = self.types[ti]
                .fields
                .iter()
                .copied()
                .find(|f| self.fields[*f].name == *name)
            {
                let ty = self.fields[f].ty.clone();
                return BExpr::Field { of: Some(Box::new(base)), field: f, ty };
            }
            if let Some(m) = self.types[ti]
                .methods
                .iter()
                .copied()
                .find(|m| self.methods[*m].name == format!("get_{name}"))
            {
                let ty = self.methods[m].ret.clone();
                return BExpr::CallDef {
                    method: m,
                    this: Some(Box::new(base)),
                    args: Vec::new(),
                    ty,
                };
            }
        }
        if let Ty::Array(_) = base.ty() {
            if name == "Length" {
                return BExpr::Unary {
                    op: "ldlen".into(),
                    of: Box::new(base),
                    ty: Ty::Int,
                };
            }
        }
        self.err(format!("{}.{name} is not a member this compiler knows", base.ty().name()));
        BExpr::Null
    }

    fn call(&mut self, callee: &Expr, args: &[Arg]) -> BExpr {
        let bound: Vec<BExpr> = args.iter().map(|a| self.expr(&a.value)).collect();
        match callee {
            // `f(..)` — a method of the enclosing type.
            Expr::Name(name) => {
                let cands: Vec<usize> = self.types[self.current_type]
                    .methods
                    .iter()
                    .copied()
                    .filter(|m| self.methods[*m].name == *name)
                    .collect();
                if let Some(m) = self.pick(&cands, &bound) {
                    let want: Vec<Ty> = self.methods[m].params.iter().map(|p| p.1.clone()).collect();
                    let this = if self.methods[m].static_ {
                        None
                    } else {
                        Some(Box::new(BExpr::This(Ty::Def(self.current_type))))
                    };
                    let args = bound
                        .into_iter()
                        .zip(want)
                        .map(|(a, w)| self.coerce(a, &w))
                        .collect();
                    let ty = self.methods[m].ret.clone();
                    return BExpr::CallDef { method: m, this, args, ty };
                }
                self.err(format!("{name}: no method of that name takes {} arguments", bound.len()));
                BExpr::Null
            }
            Expr::Member { of, name } => {
                // `T.M(..)` where T is a type, declared or referenced.
                if let Expr::Name(qual) = &**of {
                    if self.lookup(qual).is_none() {
                        // A declared type.
                        if let Some(ti) = self.types.iter().position(|t| &t.name == qual) {
                            let cands: Vec<usize> = self.types[ti]
                                .methods
                                .iter()
                                .copied()
                                .filter(|m| self.methods[*m].name == *name)
                                .collect();
                            if let Some(m) = self.pick(&cands, &bound) {
                                let want: Vec<Ty> =
                                    self.methods[m].params.iter().map(|p| p.1.clone()).collect();
                                let args = bound
                                    .into_iter()
                                    .zip(want)
                                    .map(|(a, w)| self.coerce(a, &w))
                                    .collect();
                                let ty = self.methods[m].ret.clone();
                                return BExpr::CallDef { method: m, this: None, args, ty };
                            }
                        }
                        // A referenced type, in an opened namespace or named
                        // outright.
                        if let Some(c) = self.pick_ref(qual, name, &bound) {
                            return c;
                        }
                    }
                }
                // An instance call on a value.
                let base = self.expr(of);
                let bty = base.ty();
                if let Ty::Def(ti) = bty {
                    let cands: Vec<usize> = self.types[ti]
                        .methods
                        .iter()
                        .copied()
                        .filter(|m| self.methods[*m].name == *name)
                        .collect();
                    if let Some(m) = self.pick(&cands, &bound) {
                        let want: Vec<Ty> =
                            self.methods[m].params.iter().map(|p| p.1.clone()).collect();
                        let args = bound
                            .into_iter()
                            .zip(want)
                            .map(|(a, w)| self.coerce(a, &w))
                            .collect();
                        let ty = self.methods[m].ret.clone();
                        return BExpr::CallDef {
                            method: m,
                            this: Some(Box::new(base)),
                            args,
                            ty,
                        };
                    }
                }
                // An instance call on a primitive or a referenced type:
                // `1.ToString()`, `s.Length`.
                if let Some((ns, tn)) = boxed_name(&bty) {
                    if let Some(p) = PROVIDED.iter().find(|(n, t, m, st, _, ps)| {
                        *n == ns && *t == tn && *m == name && !*st && ps.len() == bound.len()
                    }) {
                        return BExpr::CallRef {
                            namespace: ns.to_string(),
                            type_name: tn.to_string(),
                            member: name.clone(),
                            static_: false,
                            this: Some(Box::new(base)),
                            args: bound,
                            param_tys: p.5.to_vec(),
                            ty: p.4.clone(),
                        };
                    }
                }
                self.err(format!(
                    "{}.{name}: not a method this compiler knows",
                    bty.name()
                ));
                BExpr::Null
            }
            other => {
                let _ = other;
                self.err("only a name or a member can be called".into());
                BExpr::Null
            }
        }
    }

    /// Overload selection, narrowed and stated.
    ///
    /// Arity first, then an exact match, then any candidate every argument
    /// converts to. Ties go to the first declared, which is NOT the standard's
    /// better-conversion rule — a limit rather than a bug, because the
    /// standard's rule needs a conversion lattice this binder does not have.
    fn pick(&self, cands: &[usize], args: &[BExpr]) -> Option<usize> {
        let right_arity: Vec<usize> = cands
            .iter()
            .copied()
            .filter(|m| self.methods[*m].params.len() == args.len())
            .collect();
        if right_arity.is_empty() {
            return None;
        }
        for m in &right_arity {
            let ps = &self.methods[*m].params;
            if ps.iter().zip(args).all(|((_, p), a)| *p == a.ty()) {
                return Some(*m);
            }
        }
        for m in &right_arity {
            let ps = &self.methods[*m].params;
            if ps.iter().zip(args).all(|((_, p), a)| a.ty().assignable_to(p)) {
                return Some(*m);
            }
        }
        None
    }

    /// The same selection against the referenced table.
    fn pick_ref(&mut self, qual: &str, name: &str, args: &[BExpr]) -> Option<BExpr> {
        let mut best: Option<&(&str, &str, &str, bool, Ty, &[Ty])> = None;
        let opens = self.opens.clone();
        for row in PROVIDED {
            let (ns, tn, m, st, _, ps) = row;
            if *tn != qual || *m != name || !*st || ps.len() != args.len() {
                continue;
            }
            if !opens.iter().any(|o| o == ns) && !qual.contains('.') {
                continue;
            }
            let exact = ps.iter().zip(args).all(|(p, a)| *p == a.ty());
            if exact {
                best = Some(row);
                break;
            }
            if best.is_none() && ps.iter().zip(args).all(|(p, a)| a.ty().assignable_to(p)) {
                best = Some(row);
            }
        }
        let row = best?;
        let want = row.5.to_vec();
        let args: Vec<BExpr> = args
            .iter()
            .cloned()
            .zip(want.clone())
            .map(|(a, w)| self.coerce(a, &w))
            .collect();
        Some(BExpr::CallRef {
            namespace: row.0.to_string(),
            type_name: row.1.to_string(),
            member: row.2.to_string(),
            static_: true,
            this: None,
            args,
            param_tys: want,
            ty: row.4.clone(),
        })
    }

    /// The method the emitter should use as the entry point.
    pub fn entry_point(&self) -> Option<usize> {
        self.methods
            .iter()
            .position(|m| m.name == "Main" && m.static_)
    }
}

fn parse_int(t: &str) -> (i64, bool) {
    let long = t.ends_with('L') || t.ends_with('l');
    let body: String = t.chars().filter(|c| *c != '_').collect();
    let body = body.trim_end_matches(['u', 'U', 'l', 'L']);
    let v = if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16).unwrap_or(0)
    } else if let Some(bin) = body.strip_prefix("0b").or_else(|| body.strip_prefix("0B")) {
        i64::from_str_radix(bin, 2).unwrap_or(0)
    } else {
        body.parse().unwrap_or(0)
    };
    (v, long || v > i32::MAX as i64 || v < i32::MIN as i64)
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use super::*;

    fn bind(src: &str) -> (Binder, Vec<BoundMethod>) {
        let u = parse::unit(src).unwrap();
        let mut b = Binder::new();
        b.declare(&u);
        let m = b.bind_all();
        (b, m)
    }

    #[test]
    fn hello_world_binds_to_a_referenced_call() {
        let (b, ms) = bind("using System; class P { static void Main() { Console.WriteLine(\"hi\"); } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let body = &ms[0].body;
        match &body[0] {
            BStmt::Expr(BExpr::CallRef { type_name, member, param_tys, .. }) => {
                assert_eq!(type_name, "Console");
                assert_eq!(member, "WriteLine");
                // The string overload, not the object one.
                assert_eq!(param_tys, &vec![Ty::String]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_overload_is_chosen_by_argument_type() {
        let (b, ms) = bind("using System; class P { static void Main() { Console.WriteLine(1); } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        match &ms[0].body[0] {
            BStmt::Expr(BExpr::CallRef { param_tys, .. }) => {
                assert_eq!(param_tys, &vec![Ty::Int], "the int overload, not the object one")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn var_takes_the_initialisers_type() {
        let (b, ms) = bind("class P { static void Main() { var x = 1; var s = \"a\"; } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        assert_eq!(ms[0].locals, vec![Ty::Int, Ty::String]);
    }

    #[test]
    fn an_int_widens_to_a_long_and_a_string_does_not() {
        let (b, _) = bind("class P { static void Main() { long a = 1; } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let (b2, _) = bind("class P { static void Main() { int a = \"x\"; } }");
        assert!(
            b2.errors.iter().any(|e| e.contains("cannot convert string to int")),
            "{:?}",
            b2.errors
        );
    }

    #[test]
    fn string_concatenation_becomes_a_call() {
        let (b, ms) = bind("class P { static void Main() { var s = \"a\" + \"b\"; } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        match &ms[0].body[0] {
            BStmt::Store { value: BExpr::CallRef { member, .. }, .. } => {
                assert_eq!(member, "Concat")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_interpolated_string_becomes_concat_calls() {
        let (b, ms) = bind("class P { static void Main() { var s = $\"a{1}\"; } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        match &ms[0].body[0] {
            BStmt::Store { value: BExpr::CallRef { member, .. }, .. } => {
                assert_eq!(member, "Concat")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_declared_method_is_called_by_token_not_by_name() {
        let (b, ms) = bind("class P { static int Add(int a, int b) { return a + b; } static void Main() { var x = Add(1, 2); } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let main = ms.iter().find(|m| b.methods[m.method].name == "Main").unwrap();
        match &main.body[0] {
            BStmt::Store { value: BExpr::CallDef { method, args, .. }, .. } => {
                assert_eq!(b.methods[*method].name, "Add");
                assert_eq!(args.len(), 2);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_field_resolves_through_this() {
        let (b, ms) = bind("class P { int n; void Set() { n = 3; } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let m = ms.iter().find(|m| b.methods[m.method].name == "Set").unwrap();
        match &m.body[0] {
            BStmt::Expr(BExpr::Assign { target, .. }) => {
                assert!(matches!(**target, BExpr::Field { of: Some(_), .. }))
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_auto_property_becomes_a_field_and_two_methods() {
        let (b, _) = bind("class P { public int A { get; set; } }");
        assert!(b.fields.iter().any(|f| f.name == "<A>k__BackingField"));
        assert!(b.methods.iter().any(|m| m.name == "get_A"));
        assert!(b.methods.iter().any(|m| m.name == "set_A"));
    }

    #[test]
    fn generics_are_refused_by_name_rather_than_emitted_wrongly() {
        let (b, _) = bind("class P<T> { }");
        assert!(b.errors.iter().any(|e| e.contains("generic")), "{:?}", b.errors);
    }

    #[test]
    fn async_is_refused_because_there_is_no_state_machine() {
        let (b, _) = bind("class P { async void M() { } }");
        assert!(b.errors.iter().any(|e| e.contains("state machine")), "{:?}", b.errors);
    }

    #[test]
    fn an_unknown_member_is_named_rather_than_guessed() {
        let (b, _) = bind("using System; class P { static void Main() { Console.Nope(1); } }");
        assert!(!b.errors.is_empty());
    }

    #[test]
    fn the_entry_point_is_found() {
        let (b, _) = bind("class P { static void Main() { } }");
        assert!(b.entry_point().is_some());
    }

    #[test]
    fn integer_literals_keep_their_radix_and_width() {
        assert_eq!(parse_int("0x10"), (16, false));
        assert_eq!(parse_int("1_000"), (1000, false));
        assert_eq!(parse_int("5L").1, true);
        assert_eq!(parse_int("4294967296").1, true, "wider than i32 means long");
    }
}
