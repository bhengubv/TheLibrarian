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
//! - **Generics are emitted.** A declared generic type gets its GenericParam
//!   rows, a member of a constructed one is reached through a TypeSpec, and a
//!   generic method call carries a MethodSpec. Constraints are parsed and not
//!   checked, which is said out loud because it accepts a program csc
//!   refuses.
//! - **A base list is split here, because only a lookup can split it.** C#
//!   writes the base class and the interfaces as one comma-separated list and
//!   marks neither; which is which depends on what the names resolve to. So
//!   the parser keeps them undistinguished, this decides, and this is also
//!   where a method is marked as implementing an interface member - the
//!   runtime matches one only against `virtual newslot final`.
//!
//! What a bound tree carries that the syntax tree does not: every expression's
//! type, every name's target, and for every call the exact token the emitter
//! will write.

use std::collections::{BTreeMap, BTreeSet};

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
    /// A constructed generic type: the definition, then its arguments.
    ///
    /// `List<int>` is `Inst(Ref("System.Collections.Generic", "List`1"),
    /// [Int])`. The definition keeps the mangled name metadata uses, because
    /// arity is part of a generic type's identity: `Func<int>` and
    /// `Func<int,int>` are different types, not one type used two ways.
    Inst(Box<Ty>, Vec<Ty>),
    /// `!n`: a type parameter of the enclosing type.
    Var(usize),
    /// `!!n`: a type parameter of the enclosing method.
    MVar(usize),
    /// `native int`. It exists for one reason: the second parameter of every
    /// delegate's constructor is a method pointer.
    IntPtr,
    /// `ref T`. Needed to call an async builder at all.
    ByRef(Box<Ty>),
}

/// A generic type's arity, from the name metadata gives it.
pub fn arity_of(name: &str) -> usize {
    name.rsplit_once('`')
        .and_then(|(_, n)| n.parse().ok())
        .unwrap_or(0)
}

/// The name without its arity suffix, for a message a person reads.
fn unmangle(name: &str) -> &str {
    name.rsplit_once('`').map(|(n, _)| n).unwrap_or(name)
}

/// Replace `!n` with the type argument it stands for.
///
/// Every member of a generic type is DECLARED in the definition's own
/// parameters and USED at an instantiation, so one of these has to happen at
/// every lookup. Metadata keeps the declared form, which is why the bound
/// tree carries both.
pub fn subst(t: &Ty, targs: &[Ty], margs: &[Ty]) -> Ty {
    match t {
        Ty::Var(i) => targs.get(*i).cloned().unwrap_or_else(|| t.clone()),
        Ty::MVar(i) => margs.get(*i).cloned().unwrap_or_else(|| t.clone()),
        Ty::Array(of) => Ty::Array(Box::new(subst(of, targs, margs))),
        Ty::ByRef(of) => Ty::ByRef(Box::new(subst(of, targs, margs))),
        Ty::Inst(def, args) => Ty::Inst(
            Box::new(subst(def, targs, margs)),
            args.iter().map(|a| subst(a, targs, margs)).collect(),
        ),
        other => other.clone(),
    }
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
            Ty::Inst(def, args) => {
                let inner: Vec<String> = args.iter().map(|a| a.name()).collect();
                let base = match &**def {
                    Ty::Ref(ns, n) if ns.is_empty() => unmangle(n).to_string(),
                    Ty::Ref(ns, n) => format!("{ns}.{}", unmangle(n)),
                    other => other.name(),
                };
                format!("{base}<{}>", inner.join(","))
            }
            Ty::Var(i) => format!("!{i}"),
            Ty::MVar(i) => format!("!!{i}"),
            Ty::IntPtr => "native int".into(),
            Ty::ByRef(of) => format!("ref {}", of.name()),
        }
    }

    /// The definition behind an instantiation, or the type itself.
    pub fn definition(&self) -> &Ty {
        match self {
            Ty::Inst(def, _) => def,
            other => other,
        }
    }

    /// The arguments an instantiation was made with.
    pub fn type_args(&self) -> &[Ty] {
        match self {
            Ty::Inst(_, args) => args,
            _ => &[],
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
            // A derived reference where a base is wanted.
            (Ty::Ref(ns, n), Ty::Ref(tns, tn)) => {
                ref_chain(ns, n).iter().any(|(a, b)| a == tns && b == tn)
            }
            (Ty::Object, Ty::Ref(..)) => false,
            // Two instantiations of the same definition, argument for
            // argument. No variance: `List<string>` is not a `List<object>`,
            // which is the language's rule and not a simplification.
            (Ty::Inst(d1, a1), Ty::Inst(d2, a2)) => {
                d1 == d2 && a1.len() == a2.len() && a1 == a2
            }
            // A type parameter is only itself; a constraint would say more and
            // this compiler does not read them.
            (Ty::Var(a), Ty::Var(b)) => a == b,
            (Ty::MVar(a), Ty::MVar(b)) => a == b,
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

    /// Whether anything inside this type is still a type parameter, which
    /// decides whether a call needs a MethodSpec.
    pub fn is_open(&self) -> bool {
        match self {
            Ty::Var(_) | Ty::MVar(_) => true,
            Ty::Array(of) | Ty::ByRef(of) => of.is_open(),
            Ty::Inst(def, args) => def.is_open() || args.iter().any(|a| a.is_open()),
            _ => false,
        }
    }
}

/// What an async `MoveNext` needs while its body is bound.
#[derive(Clone)]
struct AsyncCtx {
    /// The state machine type, and `this` as an expression of it.
    sm: usize,
    this: BExpr,
    /// `<>1__state`.
    state: BExpr,
    /// `<>t__builder`, and its type.
    builder: BExpr,
    builder_ty: Ty,
    /// What the method returns inside the task: `Void` for a plain `Task`.
    result: Ty,
    /// Where a `return v` puts its value.
    result_slot: Option<u16>,
    /// Where a COMPLETED body goes: just past the try, so the builder is
    /// still told the result.
    done_label: usize,
    /// Where a SUSPENDED body and a thrown one go: past the builder call,
    /// because neither has a result to report yet.
    ret_label: usize,
}

/// What a `MoveNext` needs to know while its body is bound.
#[derive(Clone)]
struct IterCtx {
    state: BExpr,
    current: BExpr,
    elem: Ty,
}

/// One scope's display class: the type, the local holding the instance, that
/// local's type, and the field pointing at the enclosing scope's instance.
#[derive(Clone)]
pub struct Disp {
    ty: usize,
    /// Where the instance is: a local in the method that made it, or `this`
    /// inside a method OF it. An iterator's state machine is the second
    /// case, which is why this is an expression and not a slot.
    at: BExpr,
    inst: Ty,
    parent: Option<usize>,
    /// Whether entering the scope has to create it.
    made: bool,
}

/// The name of a display class, which is also how one is recognised again.
const DISPLAY: &str = "<>c__DisplayClass";
/// The field linking a scope's display class to the one outside it.
const PARENT: &str = "<>8__parent";
/// The field holding the `this` of the method a lambda was written in.
const OUTER_THIS: &str = "<>4__this";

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
    // String equality is a CALL, not `ceq`. `ceq` on two strings compares
    // references, which is right for interned literals and wrong for anything
    // built at run time - a wrong answer rather than a missing one, which is
    // why it is here and not on the limits list.
    ("System", "String", "op_Equality", true, Ty::Bool, &[Ty::String, Ty::String]),
    ("System", "String", "op_Inequality", true, Ty::Bool, &[Ty::String, Ty::String]),
    ("System", "String", "get_Chars", false, Ty::Char, &[Ty::Int]),
    ("System", "String", "get_Length", false, Ty::Int, &[]),
    ("System", "String", "IsNullOrEmpty", true, Ty::Bool, &[Ty::String]),
    // The exception hierarchy `throw` and `catch` need.
    ("System", "Exception", ".ctor", false, Ty::Void, &[]),
    ("System", "Exception", ".ctor", false, Ty::Void, &[Ty::String]),
    ("System", "Exception", "get_Message", false, Ty::String, &[]),
    ("System", "Exception", "ToString", false, Ty::String, &[]),
    ("System", "InvalidOperationException", ".ctor", false, Ty::Void, &[Ty::String]),
    ("System", "InvalidOperationException", ".ctor", false, Ty::Void, &[]),
    ("System", "ArgumentException", ".ctor", false, Ty::Void, &[Ty::String]),
    ("System", "ArgumentNullException", ".ctor", false, Ty::Void, &[Ty::String]),
    ("System", "ArgumentOutOfRangeException", ".ctor", false, Ty::Void, &[Ty::String]),
    ("System", "NotSupportedException", ".ctor", false, Ty::Void, &[Ty::String]),
    ("System", "NotImplementedException", ".ctor", false, Ty::Void, &[]),
    ("System", "FormatException", ".ctor", false, Ty::Void, &[Ty::String]),
    ("System", "DivideByZeroException", ".ctor", false, Ty::Void, &[]),
    ("System", "NullReferenceException", ".ctor", false, Ty::Void, &[]),
    ("System", "IndexOutOfRangeException", ".ctor", false, Ty::Void, &[]),
    // `using` and `lock`.
    ("System", "IDisposable", "Dispose", false, Ty::Void, &[]),
    // Enough of the task API for `await` to have something to await.
    ("System.Threading.Tasks", "Task", "Wait", false, Ty::Void, &[]),
    ("System", "Object", ".ctor", false, Ty::Void, &[]),
    ("System.Threading", "Monitor", "Enter", true, Ty::Void, &[Ty::Object]),
    ("System.Threading", "Monitor", "Exit", true, Ty::Void, &[Ty::Object]),
];

/// What a referenced type derives from.
///
/// There is no metadata reader, so the hierarchy is a table like the member
/// list - and it is needed for a reason narrower than it looks: `catch
/// (InvalidOperationException)` and `throw new ArgumentException(..)` both
/// require knowing that those derive from `Exception`, and `e.Message` is
/// declared on the base. Without it every exception type is unrelated to
/// every other and nothing with a `catch` compiles.
fn base_ref(ns: &str, name: &str) -> Option<(&'static str, &'static str)> {
    if ns != "System" {
        return None;
    }
    Some(match name {
        "Exception" => ("System", "Object"),
        "SystemException" | "ArithmeticException" => ("System", "Exception"),
        "InvalidOperationException"
        | "ArgumentException"
        | "FormatException"
        | "NotSupportedException"
        | "NotImplementedException"
        | "NullReferenceException"
        | "IndexOutOfRangeException"
        | "InvalidCastException"
        | "ObjectDisposedException"
        | "TimeoutException" => ("System", "Exception"),
        "DivideByZeroException" | "OverflowException" => ("System", "ArithmeticException"),
        "ArgumentNullException" | "ArgumentOutOfRangeException" => ("System", "ArgumentException"),
        _ => return None,
    })
}

/// A referenced type and everything it derives from, nearest first.
fn ref_chain(ns: &str, name: &str) -> Vec<(String, String)> {
    let mut out = vec![(ns.to_string(), name.to_string())];
    let mut cur = base_ref(ns, name);
    while let Some((bns, bn)) = cur {
        out.push((bns.to_string(), bn.to_string()));
        cur = base_ref(bns, bn);
    }
    out
}

/// Members of referenced GENERIC types, written in the definition's own type
/// parameters, which is the form metadata keeps.
///
/// `(definition, member, static, return, parameters)`. The namespace comes
/// from [`generic_home`], because a generic type's identity is its mangled
/// name and the namespace follows from it.
const PROVIDED_GENERIC: &[(&str, &str, bool, Ty, &[Ty])] = &[
    ("List`1", ".ctor", false, Ty::Void, &[]),
    ("List`1", "Add", false, Ty::Void, &[Ty::Var(0)]),
    ("List`1", "Insert", false, Ty::Void, &[Ty::Int, Ty::Var(0)]),
    ("List`1", "Remove", false, Ty::Bool, &[Ty::Var(0)]),
    ("List`1", "RemoveAt", false, Ty::Void, &[Ty::Int]),
    ("List`1", "Contains", false, Ty::Bool, &[Ty::Var(0)]),
    ("List`1", "IndexOf", false, Ty::Int, &[Ty::Var(0)]),
    ("List`1", "Clear", false, Ty::Void, &[]),
    ("List`1", "get_Count", false, Ty::Int, &[]),
    ("List`1", "get_Item", false, Ty::Var(0), &[Ty::Int]),
    ("List`1", "set_Item", false, Ty::Void, &[Ty::Int, Ty::Var(0)]),
    ("Dictionary`2", ".ctor", false, Ty::Void, &[]),
    ("Dictionary`2", "Add", false, Ty::Void, &[Ty::Var(0), Ty::Var(1)]),
    ("Dictionary`2", "Remove", false, Ty::Bool, &[Ty::Var(0)]),
    ("Dictionary`2", "ContainsKey", false, Ty::Bool, &[Ty::Var(0)]),
    ("Dictionary`2", "Clear", false, Ty::Void, &[]),
    ("Dictionary`2", "get_Count", false, Ty::Int, &[]),
    ("Dictionary`2", "get_Item", false, Ty::Var(1), &[Ty::Var(0)]),
    ("Dictionary`2", "set_Item", false, Ty::Void, &[Ty::Var(0), Ty::Var(1)]),
    ("HashSet`1", ".ctor", false, Ty::Void, &[]),
    ("HashSet`1", "Add", false, Ty::Bool, &[Ty::Var(0)]),
    ("HashSet`1", "Contains", false, Ty::Bool, &[Ty::Var(0)]),
    ("HashSet`1", "Remove", false, Ty::Bool, &[Ty::Var(0)]),
    ("HashSet`1", "get_Count", false, Ty::Int, &[]),
    ("Queue`1", ".ctor", false, Ty::Void, &[]),
    ("Queue`1", "Enqueue", false, Ty::Void, &[Ty::Var(0)]),
    ("Queue`1", "Dequeue", false, Ty::Var(0), &[]),
    ("Queue`1", "get_Count", false, Ty::Int, &[]),
    ("Stack`1", ".ctor", false, Ty::Void, &[]),
    ("Stack`1", "Push", false, Ty::Void, &[Ty::Var(0)]),
    ("Stack`1", "Pop", false, Ty::Var(0), &[]),
    ("Stack`1", "get_Count", false, Ty::Int, &[]),
    ("IEnumerator`1", "get_Current", false, Ty::Var(0), &[]),
    ("Task`1", "get_Result", false, Ty::Var(0), &[]),
    ("Task`1", "Wait", false, Ty::Void, &[]),
    ("KeyValuePair`2", "get_Key", false, Ty::Var(0), &[]),
    ("KeyValuePair`2", "get_Value", false, Ty::Var(1), &[]),
];

/// What `foreach` over a constructed type yields.
///
/// A table rather than a search for `GetEnumerator`, for the same reason the
/// member list is a table: there is no metadata reader. A type not in here is
/// refused by name.
fn element_of(t: &Ty) -> Option<Ty> {
    let Ty::Inst(def, args) = t else { return None };
    let Ty::Ref(_, name) = &**def else { return None };
    match name.as_str() {
        "List`1" | "IEnumerable`1" | "HashSet`1" | "Queue`1" | "Stack`1" | "IList`1"
        | "ICollection`1" | "IReadOnlyList`1" | "IReadOnlyCollection`1" | "LinkedList`1"
        | "SortedSet`1" => args.first().cloned(),
        "Dictionary`2" | "SortedDictionary`2" | "IDictionary`2" => Some(Ty::Inst(
            Box::new(Ty::Ref(
                "System.Collections.Generic".into(),
                "KeyValuePair`2".into(),
            )),
            args.clone(),
        )),
        _ => None,
    }
}

/// Where every LINQ extension method lives.
const LINQ_NS: &str = "System.Linq";
const LINQ_TY: &str = "Enumerable";
const GEN_NS: &str = "System.Collections.Generic";

/// `IEnumerable<T>`.
fn seq_of(elem: &Ty) -> Ty {
    Ty::Inst(
        Box::new(Ty::Ref(GEN_NS.into(), "IEnumerable`1".into())),
        vec![elem.clone()],
    )
}

/// What a value can be enumerated AS, which is wider than what `foreach`
/// walks: an array and a string are sequences and neither is a constructed
/// generic type.
fn sequence_elem(t: &Ty) -> Option<Ty> {
    match t {
        Ty::Array(of) => Some((**of).clone()),
        Ty::String => Some(Ty::Char),
        _ => element_of(t),
    }
}

/// The sequence interfaces a type satisfies with no base list of its own.
///
/// An array implements `IEnumerable<T>` and four more, and the runtime
/// provides that rather than any metadata saying so - which is why it cannot
/// come out of [`Binder::supers`], and why `xs.Sum()` on an `int[]` needs it:
/// the extension method's parameter is `IEnumerable<int>`.
fn seq_supers(t: &Ty) -> Vec<Ty> {
    let Some(e) = sequence_elem(t) else {
        return Vec::new();
    };
    let names: &[&str] = match t {
        Ty::Array(_) => &[
            "IEnumerable`1",
            "ICollection`1",
            "IList`1",
            "IReadOnlyCollection`1",
            "IReadOnlyList`1",
        ],
        Ty::Inst(def, _) => match &**def {
            Ty::Ref(_, n) if n == "List`1" => &[
                "IEnumerable`1",
                "ICollection`1",
                "IList`1",
                "IReadOnlyCollection`1",
                "IReadOnlyList`1",
            ],
            _ => &["IEnumerable`1"],
        },
        _ => &["IEnumerable`1"],
    };
    names
        .iter()
        .map(|n| Ty::Inst(Box::new(Ty::Ref(GEN_NS.into(), (*n).into())), vec![e.clone()]))
        .collect()
}

/// One LINQ method, written in the form metadata keeps it in.
///
/// `(type arguments, return, parameters)`, where the return and the
/// parameters are the DEFINITION's - `!!0` where the method's own type
/// parameter stands - because that is what the MemberRef signature has to
/// say and the MethodSpec supplies the rest. Writing the CLOSED type there
/// instead is the kind of mistake that looks right: the compile succeeds, the
/// token is well formed, and the runtime reports `MissingMethodException` for
/// a method the platform certainly has.
///
/// The receiver is the first parameter and nothing else: an extension method
/// is a static method called with the receiver in front, which is why this
/// needs no new call shape and no new instruction.
fn linq_method(name: &str, elem: &Ty, extra: usize) -> Option<(Vec<Ty>, Ty, Vec<Ty>)> {
    let m = Ty::MVar(0);
    let open = seq_of(&m);
    let closed = seq_of(elem);
    let gen = |ret: Ty, ps: Vec<Ty>| Some((vec![elem.clone()], ret, ps));
    // The numeric reductions are NOT generic: the platform declares one
    // overload per arithmetic type, because no constraint exists that would
    // let a single generic one add its elements.
    let numeric = matches!(elem, Ty::Int | Ty::Long | Ty::Double);
    match (name, extra) {
        ("Sum", 0) | ("Max", 0) | ("Min", 0) if numeric => {
            Some((Vec::new(), elem.clone(), vec![closed]))
        }
        ("Average", 0) if numeric => Some((Vec::new(), Ty::Double, vec![closed])),
        ("Count", 0) => gen(Ty::Int, vec![open]),
        ("First", 0) | ("Last", 0) | ("Single", 0) => gen(m.clone(), vec![open]),
        ("ElementAt", 1) => gen(m.clone(), vec![open, Ty::Int]),
        ("Any", 0) => gen(Ty::Bool, vec![open]),
        ("Contains", 1) => gen(Ty::Bool, vec![open, m.clone()]),
        ("ToArray", 0) => gen(Ty::Array(Box::new(m.clone())), vec![open]),
        ("ToList", 0) => gen(
            Ty::Inst(Box::new(Ty::Ref(GEN_NS.into(), "List`1".into())), vec![m.clone()]),
            vec![open],
        ),
        ("Reverse", 0) | ("Distinct", 0) => gen(open.clone(), vec![open]),
        ("Skip", 1) | ("Take", 1) => gen(open.clone(), vec![open, Ty::Int]),
        ("Concat", 1) | ("Union", 1) | ("Intersect", 1) | ("Except", 1) => {
            gen(open.clone(), vec![open.clone(), open])
        }
        // The predicate forms. Their delegate is fully determined by the
        // element type, so a lambda written for one has somewhere to get its
        // parameter from.
        ("Where", 1) | ("TakeWhile", 1) | ("SkipWhile", 1) => {
            gen(open.clone(), vec![open, pred_of(&m)])
        }
        ("Any", 1) | ("All", 1) => gen(Ty::Bool, vec![open, pred_of(&m)]),
        ("Count", 1) => gen(Ty::Int, vec![open, pred_of(&m)]),
        ("First", 1) | ("Last", 1) | ("Single", 1) => gen(m.clone(), vec![open, pred_of(&m)]),
        _ => None,
    }
}

/// A LINQ method this compiler declines, named rather than left to produce
/// the lambda binder's own message about having no context.
///
/// Every one of these takes a SELECTOR rather than a predicate, and a
/// selector's result type is a second type parameter that only the lambda's
/// own body decides. Inferring it means binding the body before its target
/// exists and reading the type back out - the same two-pass shape a C++
/// `auto` return needs - and this compiler does not do it here. A guess
/// would compile: `Func<int, object>` accepts any body and boxes the result,
/// so `xs.Select(x => x + 1).Sum()` would then fail further on, about
/// something else.
fn linq_selector(name: &str, extra: usize) -> bool {
    matches!(
        (name, extra),
        ("Select", 1)
            | ("SelectMany", 1)
            | ("OrderBy", 1)
            | ("OrderByDescending", 1)
            | ("ThenBy", 1)
            | ("ThenByDescending", 1)
            | ("GroupBy", 1)
            | ("Aggregate", 1 | 2)
            | ("ToDictionary", 1 | 2)
            | ("Zip", 2)
            | ("Sum", 1)
            | ("Max", 1)
            | ("Min", 1)
            | ("Average", 1)
    )
}

/// `Func<T, bool>`.
fn pred_of(elem: &Ty) -> Ty {
    Ty::Inst(
        Box::new(Ty::Ref("System".into(), "Func`2".into())),
        vec![elem.clone(), Ty::Bool],
    )
}

/// The signature of a type's `Invoke`, where it is a delegate.
///
/// This is what makes a lambda bindable: `x => x + 1` says nothing about what
/// `x` is, and the only place that answer exists is the delegate the lambda
/// is being converted to.
fn invoke_shape(t: &Ty, types: &[TypeSym], methods: &[MethodSym]) -> Option<(Ty, Vec<Ty>)> {
    let targs = t.type_args().to_vec();
    match t.definition() {
        Ty::Def(i) => {
            let ts = types.get(*i)?;
            if ts.kind != TypeKind::Delegate {
                return None;
            }
            let m = ts
                .methods
                .iter()
                .copied()
                .find(|m| methods[*m].name == "Invoke")?;
            let ms = &methods[m];
            Some((
                subst(&ms.ret, &targs, &[]),
                ms.params.iter().map(|p| subst(&p.1, &targs, &[])).collect(),
            ))
        }
        Ty::Ref(_, name) => {
            let n = arity_of(name);
            let nargs = if name.starts_with("Func`") { n - 1 } else { n };
            let (_, ret, ps) = generic_member(name, "Invoke", nargs)?;
            Some((
                subst(&ret, &targs, &[]),
                ps.iter().map(|p| subst(p, &targs, &[])).collect(),
            ))
        }
        _ => None,
    }
}

/// Members of `Task` whose types cannot be written in the const table above,
/// because `Ty::Ref` holds owned strings.
fn task_member(tn: &str, member: &str, nargs: usize) -> Option<(bool, Ty, Vec<Ty>)> {
    let task = || Ty::Ref("System.Threading.Tasks".into(), "Task".into());
    match (tn, member, nargs) {
        ("Task", "Delay", 1) => Some((true, task(), vec![Ty::Int])),
        ("Task", "get_CompletedTask", 0) => Some((true, task(), Vec::new())),
        // `Task.Yield()` does NOT return a task. It returns a
        // `YieldAwaitable`, a struct with its own awaiter, which is why
        // awaiting one needs the awaiter worked out from the awaited type
        // rather than assumed to be `TaskAwaiter`.
        ("Task", "Yield", 0) => Some((
            true,
            Ty::Ref(
                "System.Runtime.CompilerServices".into(),
                "YieldAwaitable".into(),
            ),
            Vec::new(),
        )),
        ("Task", "GetAwaiter", 0) => Some((
            false,
            Ty::Ref("System.Runtime.CompilerServices".into(), "TaskAwaiter".into()),
            Vec::new(),
        )),
        _ => None,
    }
}

/// Which namespace a referenced NON-generic type lives in.
///
/// Without this a bare `Action` resolved to a type with no namespace at all,
/// and the runtime asked for a type called `Action` in the global namespace -
/// which is a load failure at the first use rather than a compile error.
fn plain_home(name: &str) -> Option<&'static str> {
    Some(match name {
        "Action" | "Object" | "String" | "Console" | "Math" | "IDisposable"
        | "MulticastDelegate" | "Delegate" | "DateTime" | "TimeSpan" | "Guid"
        | "Random" | "Convert" | "Environment" | "StringComparer" => "System",
        n if n.ends_with("Exception") => "System",
        "IEnumerator" | "IEnumerable" | "ICollection" => "System.Collections",
        "Task" | "TaskCompletionSource" => "System.Threading.Tasks",
        "AsyncTaskMethodBuilder" | "TaskAwaiter" | "IAsyncStateMachine" => {
            "System.Runtime.CompilerServices"
        }
        "StringBuilder" => "System.Text",
        "Monitor" | "Thread" => "System.Threading",
        _ => return None,
    })
}

/// Which namespace a referenced generic type lives in.
fn generic_home(name: &str) -> &'static str {
    match name {
        "List`1" | "Dictionary`2" | "HashSet`1" | "Queue`1" | "Stack`1"
        | "SortedDictionary`2" | "IEnumerable`1" | "IEnumerator`1" | "IList`1"
        | "ICollection`1" | "IReadOnlyList`1" | "IReadOnlyCollection`1"
        | "KeyValuePair`2" | "IDictionary`2" | "IComparer`1" | "IEqualityComparer`1"
        | "LinkedList`1" => "System.Collections.Generic",
        "Task`1" | "ValueTask`1" => "System.Threading.Tasks",
        "AsyncTaskMethodBuilder`1" | "TaskAwaiter`1" => "System.Runtime.CompilerServices",
        _ => "System",
    }
}

/// A member of a referenced generic type, in the definition's parameters.
///
/// `Func` and `Action` are not in the table: their arity is unbounded, so
/// `Invoke` is derived from the name rather than listed sixteen times.
fn generic_member(def: &str, member: &str, nargs: usize) -> Option<(bool, Ty, Vec<Ty>)> {
    let n = arity_of(def);
    // `System.Action` with no arguments is not generic, so it has no
    // backtick and arity_of says 0 for it as it does for everything else.
    if def == "Action" && member == "Invoke" && nargs == 0 {
        return Some((false, Ty::Void, Vec::new()));
    }
    if def.starts_with("Func`") && member == "Invoke" && nargs + 1 == n {
        return Some((false, Ty::Var(n - 1), (0..n - 1).map(Ty::Var).collect()));
    }
    if def.starts_with("Action`") && member == "Invoke" && nargs == n {
        return Some((false, Ty::Void, (0..n).map(Ty::Var).collect()));
    }
    if def.starts_with("Predicate`") && member == "Invoke" && nargs == 1 {
        return Some((false, Ty::Bool, vec![Ty::Var(0)]));
    }
    if def.starts_with("Comparison`") && member == "Invoke" && nargs == 2 {
        return Some((false, Ty::Int, vec![Ty::Var(0), Ty::Var(0)]));
    }
    PROVIDED_GENERIC
        .iter()
        .find(|(d, m, _, _, ps)| *d == def && *m == member && ps.len() == nargs)
        .map(|(_, _, st, ret, ps)| (*st, ret.clone(), ps.to_vec()))
}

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
    pub type_params: Vec<String>,
    pub owner: usize,
    pub static_: bool,
    pub ret: Ty,
    pub params: Vec<(String, Ty)>,
    /// `None` for abstract and interface members.
    pub body: Option<Vec<Stmt>>,
    /// The element type, where this method is an iterator: it has a `yield`
    /// in it and its body becomes a state machine.
    pub iterator: Option<Ty>,
    /// The state machine this method's body walks, where it is a `MoveNext`.
    pub move_next: Option<usize>,
    /// Marked `async`: its body becomes a state machine driven by a task
    /// builder.
    pub is_async: bool,
    /// The async state machine this method's body walks.
    pub async_of: Option<usize>,
    /// A body built as BOUND statements rather than parsed, so `bind_all`
    /// leaves it alone.
    pub generated: bool,
    /// A body the RUNTIME provides: a delegate's `.ctor` and `Invoke`. It has
    /// no IL and is not abstract, and those are different things in metadata.
    pub runtime: bool,
    /// Whether the method has a vtable slot at all.
    pub virtual_: bool,
    /// Whether it INTRODUCES that slot rather than reusing a base's.
    ///
    /// This is the whole of what `override` means in metadata, and getting
    /// it wrong is a wrong answer rather than a refusal: an override written
    /// `newslot` gets a slot of its own, so a call through a variable of the
    /// base type reaches the base's body and the program quietly does the
    /// older thing.
    pub newslot: bool,
    /// Whether nothing may override it in turn.
    pub final_: bool,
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
    /// The name metadata uses, with its arity: `Box`1`.
    pub name: String,
    pub type_params: Vec<String>,
    /// The interfaces this type implements, for the InterfaceImpl rows the
    /// runtime checks at type load. Dropping them meant a type that said it
    /// implemented something and did not.
    pub interfaces: Vec<Ty>,
    /// What this type derives from, where the source says so.
    ///
    /// `None` means the default: `System.Object` for a class, `ValueType`
    /// for a struct, nothing for an interface. A base list in the source is
    /// ONE list of names and only a lookup tells a class from an interface,
    /// so the split happens here and not in the parser.
    pub base: Option<Ty>,
    /// For a generated type - a display class or a state machine - the type
    /// its code was written in. A STATIC method of that type is reachable
    /// from here, and the captured `this` cannot say so because a static
    /// method has none.
    pub outer: Option<usize>,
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
    /// SOME EXPRESSIONS RUN FOR THEIR EFFECT, THEN ONE FOR ITS VALUE.
    ///
    /// The shape an object or collection initialiser needs and the one thing
    /// missing for it: `new List<int> { 3, 4 }` is a `new`, two `Add` calls
    /// and then the object, which is three statements and a value where the
    /// grammar has an expression. csc lowers it exactly this way, through a
    /// temporary nobody can name.
    ///
    /// Without it the binder had nowhere to put the `Add` calls, so it
    /// dropped the braces: the list was built empty, `l[0]` threw
    /// ArgumentOutOfRangeException, and the compiler had said yes. That was
    /// half of G-53.
    ///
    /// `before` is STATEMENTS AND NOT EXPRESSIONS, which is the difference
    /// between a valid program and an `InvalidProgramException`. Whether an
    /// expression leaves a value on the CIL stack is not its type's business
    /// - an assignment's type is what was assigned and it leaves nothing -
    /// and `BStmt::Expr` against `BStmt::Pop` is where this compiler already
    /// records the answer. Deciding it here from `ty()` emitted a `pop`
    /// after an assignment that had pushed nothing, and the runtime refused
    /// the method.
    Seq { before: Vec<BStmt>, value: Box<BExpr>, ty: Ty },
    Binary { op: String, l: Box<BExpr>, r: Box<BExpr>, ty: Ty },
    Unary { op: String, of: Box<BExpr>, ty: Ty },
    Assign { target: Box<BExpr>, value: Box<BExpr>, ty: Ty },
    /// A conversion the emitter turns into `conv.*` or `box`.
    Convert { of: Box<BExpr>, from: Ty, to: Ty },
    Ternary { cond: Box<BExpr>, then: Box<BExpr>, other: Box<BExpr>, ty: Ty },
    NewArray { of: Ty, size: Box<BExpr>, items: Vec<BExpr> },
    Index { of: Box<BExpr>, at: Box<BExpr>, ty: Ty },
    This(Ty),
    /// `new T(..)` where T is a referenced type: a `newobj` of a MemberRef.
    NewRef {
        namespace: String,
        type_name: String,
        args: Vec<BExpr>,
        param_tys: Vec<Ty>,
        ty: Ty,
    },
    /// `x is T`, with the slot `x is T name` binds into.
    TypeTest { of: Box<BExpr>, ty: Ty, slot: Option<u16> },
    /// `x as T`: `isinst`, whose value is the reference or null.
    TypeAs { of: Box<BExpr>, ty: Ty },
    /// The ADDRESS of a local, a parameter or a field. An async builder's
    /// methods take the state machine by reference, so there is no way to
    /// call one without this.
    AddrOf(Box<BExpr>),
    /// `default(T)`: zero, null, or an all-zero struct.
    Default(Ty),
    /// A delegate made from a method: `ldftn` and the delegate's own
    /// constructor. A lambda is one of these too, once it has been lifted
    /// into a method of its own.
    MakeDelegate {
        delegate: Ty,
        method: usize,
        this: Option<Box<BExpr>>,
    },
    /// A call that needs a TypeSpec parent, a MethodSpec, or both: a member
    /// of a constructed generic type, or a generic method.
    ///
    /// It carries the signature TWICE on purpose. `def_ret` and `def_params`
    /// are the declaration's, in its own `!0`s, because that is what the
    /// MemberRef blob must say; `ty` is what the call actually produces after
    /// substitution, because that is what the rest of the binder needs.
    CallInst {
        /// The receiver's type: a `Ty::Inst`, or the plain owner of a generic
        /// method.
        owner: Ty,
        member: String,
        static_: bool,
        is_ctor: bool,
        this: Option<Box<BExpr>>,
        args: Vec<BExpr>,
        def_ret: Ty,
        def_params: Vec<Ty>,
        /// The method's own type arguments, which make a MethodSpec.
        targs: Vec<Ty>,
        /// The declared method, where it is one of this compilation's.
        def_method: Option<usize>,
        ty: Ty,
    },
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
            | BExpr::Seq { ty, .. }
            | BExpr::Binary { ty, .. }
            | BExpr::Unary { ty, .. }
            | BExpr::Assign { ty, .. }
            | BExpr::Ternary { ty, .. }
            | BExpr::Index { ty, .. }
            | BExpr::NewRef { ty, .. }
            | BExpr::TypeAs { ty, .. }
            | BExpr::CallInst { ty, .. }
            | BExpr::This(ty) => ty.clone(),
            BExpr::MakeDelegate { delegate, .. } => delegate.clone(),
            BExpr::AddrOf(of) => Ty::ByRef(Box::new(of.ty())),
            BExpr::Default(t) => t.clone(),
            BExpr::TypeTest { .. } => Ty::Bool,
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
    /// A loop whose step runs at the bottom of the body, where `continue`
    /// must reach it.
    ///
    /// `for` used to be lowered to a `While` with its step appended to the
    /// body, and the module said in a comment that a `continue` inside it was
    /// a known wrong answer. It skipped the step and spun forever. A loop
    /// shape the emitter knows about is the fix; rearranging around the bug
    /// was not.
    For { cond: BExpr, step: Vec<BStmt>, body: Vec<BStmt> },
    Block(Vec<BStmt>),
    /// A region `break` leaves and `continue` does not: a `switch`.
    Breakable(Vec<BStmt>),
    Break,
    Continue,
    Pop(BExpr),
    /// `throw e`, or `throw;` inside a catch, which is `rethrow`.
    Throw(Option<BExpr>),
    /// A place a `Goto` or a `JumpTable` can land. Needed because a state
    /// machine resumes in the MIDDLE of the body it was made from, and no
    /// structured statement can express that.
    Label(usize),
    Goto(usize),
    /// Jump OUT of a protected region. A `br` across one is invalid IL and a
    /// `ret` inside one is too, so an async method's suspension - which
    /// happens inside the try that catches its exceptions - has to be this.
    Leave(usize),
    /// IL's `switch`: branch to `targets[on]`, or fall through when `on` is
    /// out of range. That fall-through is the default case.
    JumpTable { on: BExpr, targets: Vec<usize> },
    /// `yield return e` and `yield break`, before the state machine is
    /// woven. Neither survives into a method body.
    YieldReturn(BExpr),
    YieldBreak,
    /// A protected region. Either the catches or the finally is empty when
    /// the emitter sees it; both together are two nested regions, which is
    /// what the format can express.
    Try { body: Vec<BStmt>, catches: Vec<BCatch>, finally_: Vec<BStmt> },
}

/// One `catch`, with the slot its variable lives in where it names one.
#[derive(Clone, Debug)]
pub struct BCatch {
    pub ty: Ty,
    pub slot: Option<u16>,
    /// `catch (E e) when (cond)`. It becomes a FILTER clause, which the
    /// runtime runs before it unwinds - so a clause that says no leaves the
    /// exception to someone else. Dropping it caught what the source said
    /// not to catch.
    pub filter: Option<BExpr>,
    pub body: Vec<BStmt>,
}

#[derive(Clone)]
pub struct BoundMethod {
    pub method: usize,
    pub locals: Vec<Ty>,
    pub body: Vec<BStmt>,
}

// -------------------------------------------------------------- the binder --

pub struct Binder {
    /// The generated entry point that drives an `async Main`.
    pub async_entry: Option<usize>,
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
    /// The method whose body is being bound.
    ///
    /// `return` used to find its wanted type by searching for the first method
    /// of the enclosing type with a matching `static`, which is the right
    /// answer only where the type has one such method. Two statics with
    /// different return types coerced to the wrong one.
    current_method: usize,
    /// How many names this binder has invented, so two temporaries in one
    /// method never collide.
    temps: usize,
    /// The enclosing type's type parameters, by position. A name in here
    /// resolves to `!n`.
    type_scope: Vec<String>,
    /// The enclosing method's, which resolve to `!!n`.
    method_scope: Vec<String>,
    /// Names a lambda in the method being bound refers to.
    ///
    /// Collected before the body is bound, because a local has to be put in
    /// the display class AT ITS DECLARATION and whether a later lambda reads
    /// it is not known by then.
    candidates: BTreeSet<String>,
    /// Captured name to its display class field, one map per open scope.
    captured: Vec<BTreeMap<String, usize>>,
    /// The display class of each open scope, where that scope declares
    /// anything a lambda reads.
    ///
    /// ONE PER SCOPE, not one per method. A method-wide display class shares
    /// a loop body's variable across every iteration, so three lambdas made
    /// in three turns of a loop all saw the last value. The language says
    /// each turn has its own, and a wrong answer is worse than a missing
    /// feature - so each scope gets its own instance, holding a reference to
    /// the one outside it.
    scope_disp: Vec<Option<Disp>>,
    /// Inside a lifted method: the display class `this` points at.
    in_display: Option<usize>,
    /// Statements that must run before the body: the outer display class's
    /// creation, and a store per captured parameter.
    prologue: Vec<BStmt>,
    /// How many lambdas have been lifted, for the names csc also uses.
    lifted: usize,
    /// How many labels have been handed out in the method being bound.
    labels: usize,
    /// Bodies built as bound statements: a state machine's members.
    prebound: Vec<BoundMethod>,
    /// While binding a `MoveNext`: where the state and the current value
    /// live, and the resume label of each yield in order.
    iter: Option<IterCtx>,
    /// While binding an async `MoveNext`: the state machine and its builder.
    async_ctx: Option<AsyncCtx>,
    /// The resume labels the awaits in this body have asked for, in order.
    async_resume: Vec<usize>,
    /// Statements an expression being bound needs run BEFORE it: an `await`
    /// is four statements and a value, and only the value fits where the
    /// expression was.
    pending_stmts: Vec<BStmt>,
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
            current_method: 0,
            temps: 0,
            type_scope: Vec::new(),
            method_scope: Vec::new(),
            candidates: BTreeSet::new(),
            captured: Vec::new(),
            scope_disp: Vec::new(),
            in_display: None,
            prologue: Vec::new(),
            lifted: 0,
            labels: 0,
            prebound: Vec::new(),
            iter: None,
            async_ctx: None,
            async_resume: Vec::new(),
            pending_stmts: Vec::new(),
            errors: Vec::new(),
            async_entry: None,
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
        // TWO PASSES OVER THE TYPES, AND THE SECOND IS WHAT MAKES A NAME
        // MEAN ANYTHING.
        //
        // `resolve` finds a declared type by searching `self.types`, so a
        // member - or a base list - naming a type declared LATER in the file
        // searched a table that did not hold it yet and got back a guessed
        // reference into whatever namespace `plain_home` suggested. A base
        // list hits that every time the interface is written after the class
        // implementing it, which is the ordinary way round. So the first
        // pass pushes every type's NAME, nested ones included, and the
        // second fills in the members once every name resolves.
        let mut order: Vec<(usize, String, TypeDecl)> = Vec::new();
        for t in &unit.types {
            self.declare_shell(&ns, t, &mut order);
        }
        for (idx, tns, t) in order {
            self.declare_members(idx, &tns, &t);
        }
        self.mark_implementations();
        self.wrap_async_entry();
    }

    /// A `static async Task Main` is not an entry point the runtime accepts.
    ///
    /// The CLI requires the entry point to return `void`, `int` or `uint`.
    /// `Task` is none of those, so the image loads and then dies at startup
    /// with `MethodAccessException: Entry point must have a return type of
    /// void, int or unsigned int` - which names the rule and not the method,
    /// and is the kind of failure that looks like a bad image rather than a
    /// language feature. csc does not relax the rule: it writes a SECOND
    /// method, which IS the entry point, and that method calls the async one
    /// and blocks on its awaiter. So does this.
    fn wrap_async_entry(&mut self) {
        let Some(main) = self
            .methods
            .iter()
            .position(|m| m.name == "Main" && m.static_ && m.is_async)
        else {
            return;
        };
        let owner = self.methods[main].owner;
        let aty = self.methods[main].ret.clone();
        let cs = "System.Runtime.CompilerServices";
        let inner = aty.type_args().first().cloned();
        let generic = matches!(aty.definition(), Ty::Ref(_, n) if n.starts_with("Task`"));
        let (awaiter_ty, result) = if generic {
            (
                Ty::Inst(
                    Box::new(Ty::Ref(cs.into(), "TaskAwaiter`1".into())),
                    vec![inner.clone().unwrap_or(Ty::Object)],
                ),
                inner.clone().unwrap_or(Ty::Object),
            )
        } else {
            (Ty::Ref(cs.into(), "TaskAwaiter".into()), Ty::Void)
        };
        // An entry point returning anything but void or int is the same
        // refusal one layer along, so say so here instead.
        if result != Ty::Void && result != Ty::Int {
            self.err(format!(
                "async Main returning Task<{}>: an entry point may return void or int",
                self.show(&result)
            ));
            return;
        }
        let call_main = BExpr::CallDef {
            method: main,
            this: None,
            args: Vec::new(),
            ty: aty.clone(),
        };
        let get_awaiter = if generic {
            BExpr::CallInst {
                owner: aty.clone(),
                member: "GetAwaiter".into(),
                static_: false,
                is_ctor: false,
                this: Some(Box::new(call_main)),
                args: Vec::new(),
                def_ret: Ty::Inst(
                    Box::new(Ty::Ref(cs.into(), "TaskAwaiter`1".into())),
                    vec![Ty::Var(0)],
                ),
                def_params: Vec::new(),
                targs: Vec::new(),
                def_method: None,
                ty: awaiter_ty.clone(),
            }
        } else {
            BExpr::CallRef {
                namespace: "System.Threading.Tasks".into(),
                type_name: "Task".into(),
                member: "GetAwaiter".into(),
                static_: false,
                this: Some(Box::new(call_main)),
                args: Vec::new(),
                param_tys: Vec::new(),
                ty: awaiter_ty.clone(),
            }
        };
        // The awaiter is a struct and `GetResult` is an instance method on
        // it, so it needs an address - which needs a local.
        let slot = BExpr::Local { slot: 0, ty: awaiter_ty.clone() };
        let get_result = if generic {
            BExpr::CallInst {
                owner: awaiter_ty.clone(),
                member: "GetResult".into(),
                static_: false,
                is_ctor: false,
                this: Some(Box::new(BExpr::AddrOf(Box::new(slot.clone())))),
                args: Vec::new(),
                def_ret: Ty::Var(0),
                def_params: Vec::new(),
                targs: Vec::new(),
                def_method: None,
                ty: result.clone(),
            }
        } else {
            BExpr::CallRef {
                namespace: cs.into(),
                type_name: "TaskAwaiter".into(),
                member: "GetResult".into(),
                static_: false,
                this: Some(Box::new(BExpr::AddrOf(Box::new(slot.clone())))),
                args: Vec::new(),
                param_tys: Vec::new(),
                ty: Ty::Void,
            }
        };
        let mi = self.methods.len();
        self.methods.push(MethodSym {
            name: "<Main>".into(),
            type_params: Vec::new(),
            owner,
            static_: true,
            ret: result.clone(),
            params: Vec::new(),
            body: Some(Vec::new()),
            iterator: None,
            move_next: None,
            is_async: false,
            async_of: None,
            generated: true,
            runtime: false,
            virtual_: false,
            newslot: false,
            final_: false,
            is_ctor: false,
            token: 0,
        });
        self.types[owner].methods.push(mi);
        let mut body = vec![BStmt::Expr(BExpr::Assign {
            target: Box::new(slot),
            value: Box::new(get_awaiter),
            ty: awaiter_ty.clone(),
        })];
        if result == Ty::Void {
            // `Expr` and not `Pop`: `GetResult` on a non-generic awaiter
            // returns void, so there is nothing on the stack to drop.
            body.push(BStmt::Expr(get_result));
            body.push(BStmt::Return(None));
        } else {
            body.push(BStmt::Return(Some(get_result)));
        }
        self.prebound.push(BoundMethod {
            method: mi,
            locals: vec![awaiter_ty],
            body,
        });
        self.async_entry = Some(mi);
    }

    /// A method that implements an interface member has to SAY it does.
    ///
    /// The runtime matches an interface slot against a method only when that
    /// method is `virtual newslot final`; an ordinary `public int V()` is
    /// none of those, so a class could carry the InterfaceImpl row, carry a
    /// method of exactly the right name and signature, and still fail to
    /// load. Written here rather than at each declaration because it is not a
    /// property of the method: it depends on what the type's base list says,
    /// and that is only complete once every type is declared.
    fn mark_implementations(&mut self) {
        for ti in 0..self.types.len() {
            if self.types[ti].kind == TypeKind::Interface {
                continue;
            }
            // Every interface member in reach, by name and parameter count.
            let mut wanted: Vec<(String, usize)> = Vec::new();
            for up in self.supers(&Ty::Def(ti)) {
                let Ty::Def(j) = up.definition() else { continue };
                if self.types[*j].kind != TypeKind::Interface {
                    continue;
                }
                for m in &self.types[*j].methods {
                    let ms = &self.methods[*m];
                    wanted.push((ms.name.clone(), ms.params.len()));
                }
            }
            if wanted.is_empty() {
                continue;
            }
            for t in self.def_scope(ti) {
                for m in self.types[t].methods.clone() {
                    let ms = &self.methods[m];
                    if ms.static_ || ms.is_ctor {
                        continue;
                    }
                    if wanted.contains(&(ms.name.clone(), ms.params.len())) && !ms.virtual_ {
                        // A plain method that happens to satisfy an interface
                        // gets a slot of its own and is sealed in it. One
                        // already declared `virtual`, `override` or
                        // `abstract` keeps the slot arrangement its own
                        // modifiers gave it.
                        self.methods[m].virtual_ = true;
                        self.methods[m].newslot = true;
                        self.methods[m].final_ = true;
                    }
                }
            }
        }
    }

    /// A type's name and nothing else, so the second pass can resolve it.
    fn declare_shell(
        &mut self,
        ns: &str,
        t: &TypeDecl,
        order: &mut Vec<(usize, String, TypeDecl)>,
    ) {
        let idx = self.types.len();
        // A generic type's name carries its arity, because that is its
        // identity: `Box<T>` and `Box<T,U>` are two types with one source
        // name, and metadata tells them apart by the backtick alone.
        let name = if t.type_params.is_empty() {
            t.name.clone()
        } else {
            format!("{}`{}", t.name, t.type_params.len())
        };
        self.types.push(TypeSym {
            namespace: ns.to_string(),
            name,
            type_params: t.type_params.clone(),
            interfaces: Vec::new(),
            base: None,
            outer: None,
            kind: t.kind.clone(),
            methods: Vec::new(),
            fields: Vec::new(),
            token: 0,
        });
        order.push((idx, ns.to_string(), t.clone()));
        let inner_ns = if ns.is_empty() {
            t.name.clone()
        } else {
            format!("{ns}.{}", t.name)
        };
        for m in &t.members {
            if let Member::Type(nested) = m {
                self.declare_shell(&inner_ns, nested, order);
            }
        }
    }

    fn declare_members(&mut self, idx: usize, _ns: &str, t: &TypeDecl) {
        // Every member's type is resolved below, so the parameters have to be
        // in scope for all of it.
        let outer = std::mem::replace(&mut self.type_scope, t.type_params.clone());
        // ---- the base list, split ----
        //
        // The source writes one comma-separated list and C# does not mark
        // which entry is the base class; the rule is that a class may name at
        // most one and it must come first. Only a LOOKUP tells the two apart,
        // which is why the parser left them undistinguished and this is the
        // first place that can do it.
        for b in &t.bases {
            let bt = self.resolve(b);
            let is_iface = match &bt {
                Ty::Def(i) => self.types[*i].kind == TypeKind::Interface,
                Ty::Inst(d, _) => match &**d {
                    Ty::Def(i) => self.types[*i].kind == TypeKind::Interface,
                    Ty::Ref(_, n) => n.starts_with('I'),
                    _ => false,
                },
                Ty::Ref(_, n) => n.starts_with('I'),
                _ => false,
            };
            if is_iface {
                self.types[idx].interfaces.push(bt);
            } else if self.types[idx].base.is_some() {
                self.err(format!(
                    "{}: a class may name only one base class",
                    t.name
                ));
            } else if t.kind == TypeKind::Interface {
                // An interface's base list is all interfaces by definition,
                // so anything here that did not look like one is a name this
                // compiler got wrong rather than a base class.
                self.types[idx].interfaces.push(bt);
            } else {
                self.types[idx].base = Some(bt);
            }
        }
        // A delegate has exactly two methods and the runtime writes both.
        if t.kind == TypeKind::Delegate {
            let (ret, params) = t
                .delegate_sig
                .clone()
                .unwrap_or((TypeRef::Void, Vec::new()));
            let r = self.resolve(&ret);
            let ps: Vec<(String, Ty)> = params
                .iter()
                .map(|p| (p.name.clone(), self.resolve(&p.ty)))
                .collect();
            for (name, ret, ps, is_ctor) in [
                (
                    ".ctor".to_string(),
                    Ty::Void,
                    vec![
                        ("object".to_string(), Ty::Object),
                        ("method".to_string(), Ty::IntPtr),
                    ],
                    true,
                ),
                ("Invoke".to_string(), r, ps, false),
            ] {
                let mi = self.methods.len();
                self.methods.push(MethodSym {
                    name,
                    type_params: Vec::new(),
                    owner: idx,
                    static_: false,
                    ret,
                    params: ps,
                    body: None,
                    runtime: true,
                    iterator: None,
                    move_next: None,
                    is_async: false,
                    async_of: None,
                    generated: false,
                    virtual_: false,
                    newslot: false,
                    final_: false,
                    is_ctor,
                    token: 0,
                });
                self.types[idx].methods.push(mi);
            }
            self.type_scope = outer;
            return;
        }
        // An enum's members are static literal fields of the enum's type.
        if t.kind == TypeKind::Enum {
            self.type_scope = outer;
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
                    let outer_m =
                        std::mem::replace(&mut self.method_scope, type_params.clone());

                    let r = self.resolve(ret);
                    let ps = params
                        .iter()
                        .map(|p| (p.name.clone(), self.resolve(&p.ty)))
                        .collect();
                    // A `yield` anywhere in the body makes this an
                    // iterator, and nothing in the signature says so.
                    let it = match body {
                        Some(b) if yields(b) => match iterator_elem(&r) {
                            Some(e) => Some(e),
                            None => {
                                self.err(format!(
                                    "{}.{name}: a method with yield must return \
                                     IEnumerable<T>, IEnumerator<T>, IEnumerable or \
                                     IEnumerator",
                                    t.name
                                ));
                                None
                            }
                        },
                        _ => None,
                    };
                    let mi = self.methods.len();
                    // `virtual`, `override` and `abstract` WERE PARSED AND
                    // DROPPED, and the cost of that was not a refusal: a
                    // class overriding a base method got an ordinary
                    // non-virtual one, so `B b = new D(); b.V()` ran B's
                    // body and printed the older answer. `override` is the
                    // one that must NOT be newslot - reusing the base's slot
                    // is the whole of what it means.
                    let is_virt = mods.virtual_ || mods.override_ || mods.abstract_;
                    self.methods.push(MethodSym {
                        name: name.clone(),
                        type_params: type_params.clone(),
                        owner: idx,
                        runtime: false,
                        iterator: it,
                        move_next: None,
                        is_async: mods.async_,
                        async_of: None,
                        generated: false,
                        virtual_: is_virt,
                        newslot: is_virt && !mods.override_,
                        final_: false,
                        static_: mods.static_,
                        ret: r,
                        params: ps,
                        body: body.clone(),
                        is_ctor: false,
                        token: 0,
                    });
                    self.types[idx].methods.push(mi);
                    self.method_scope = outer_m;
                }
                Member::Ctor { mods, params, body, .. } => {
                    let ps = params
                        .iter()
                        .map(|p| (p.name.clone(), self.resolve(&p.ty)))
                        .collect();
                    let mi = self.methods.len();
                    self.methods.push(MethodSym {
                        name: ".ctor".to_string(),
                        type_params: Vec::new(),
                        owner: idx,
                        runtime: false,
                        iterator: None,
                        move_next: None,
                        is_async: false,
                        async_of: None,
                        generated: false,
                        virtual_: false,
                        newslot: false,
                        final_: false,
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
                            type_params: Vec::new(),
                            owner: idx,
                            runtime: false,
                            iterator: None,
                            move_next: None,
                            is_async: false,
                            async_of: None,
                            generated: false,
                            virtual_: false,
                            newslot: false,
                            final_: false,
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
                            type_params: Vec::new(),
                            owner: idx,
                            runtime: false,
                            iterator: None,
                            move_next: None,
                            is_async: false,
                            async_of: None,
                            generated: false,
                            virtual_: false,
                            newslot: false,
                            final_: false,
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
                // A nested type was declared by the shell pass; its members
                // come round in the same list this loop is inside.
                Member::Type(_) => {}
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
                type_params: Vec::new(),
                owner: idx,
                runtime: false,
                iterator: None,
                move_next: None,
                is_async: false,
                async_of: None,
                generated: false,
                virtual_: false,
                newslot: false,
                final_: false,
                static_: false,
                ret: Ty::Void,
                params: Vec::new(),
                body: Some(Vec::new()),
                is_ctor: true,
                token: 0,
            });
            self.types[idx].methods.push(mi);
        }

        // ---- field initialisers ----
        //
        // `List<T> items = new List<T>();` is not a declaration with a value:
        // it is an assignment that runs in the constructor. They were parsed
        // and then dropped, so every such field stayed null and the first use
        // threw.
        let mut instance_init = Vec::new();
        let mut static_init = Vec::new();
        for f in self.types[idx].fields.clone() {
            let Some(init) = self.fields[f].init.clone() else {
                continue;
            };
            let name = self.fields[f].name.clone();
            let st = Stmt::Expr(Expr::Assign {
                op: "=".to_string(),
                target: Box::new(Expr::Name(name)),
                value: Box::new(init),
            });
            if self.fields[f].static_ {
                static_init.push(st);
            } else {
                instance_init.push(st);
            }
        }
        if !instance_init.is_empty() {
            // Before the constructor's own statements, which is the order the
            // language specifies.
            for m in self.types[idx].methods.clone() {
                if self.methods[m].is_ctor && !self.methods[m].static_ {
                    let mut body = instance_init.clone();
                    body.extend(self.methods[m].body.clone().unwrap_or_default());
                    self.methods[m].body = Some(body);
                }
            }
        }
        if !static_init.is_empty() {
            // A static field's initialiser runs in the type initialiser,
            // which the runtime calls before the first use of the type.
            let mi = self.methods.len();
            self.methods.push(MethodSym {
                name: ".cctor".to_string(),
                type_params: Vec::new(),
                owner: idx,
                runtime: false,
                iterator: None,
                move_next: None,
                is_async: false,
                async_of: None,
                generated: false,
                virtual_: false,
                newslot: false,
                final_: false,
                static_: true,
                ret: Ty::Void,
                params: Vec::new(),
                body: Some(static_init),
                is_ctor: true,
                token: 0,
            });
            self.types[idx].methods.push(mi);
        }
        self.type_scope = outer;
    }

    /// A syntax type to a bound one.
    pub fn resolve(&mut self, t: &TypeRef) -> Ty {
        match t {
            TypeRef::Void => Ty::Void,
            TypeRef::Inferred => Ty::Object,
            TypeRef::Array { of, .. } => Ty::Array(Box::new(self.resolve(of))),
            TypeRef::Nullable(of) | TypeRef::Pointer(of) => self.resolve(of),
            TypeRef::Named { path, args } => {
                let last = path.last().cloned().unwrap_or_default();
                if !args.is_empty() {
                    // Arguments first: `List<T>` inside `Box<T>` needs the
                    // enclosing parameter resolved before the instantiation
                    // can be built.
                    let bound: Vec<Ty> = args.iter().map(|a| self.resolve(a)).collect();
                    let mangled = format!("{last}`{}", bound.len());
                    if path.len() == 1 {
                        if let Some(i) = self.types.iter().position(|ty| ty.name == mangled) {
                            return Ty::Inst(Box::new(Ty::Def(i)), bound);
                        }
                    }
                    let ns = if path.len() > 1 {
                        path[..path.len() - 1].join(".")
                    } else {
                        generic_home(&mangled).to_string()
                    };
                    return Ty::Inst(Box::new(Ty::Ref(ns, mangled)), bound);
                }
                if path.len() == 1 {
                    // A type parameter shadows everything: inside `Box<T>` the
                    // name `T` is the parameter even where a type called `T`
                    // exists.
                    if let Some(i) = self.method_scope.iter().position(|p| *p == last) {
                        return Ty::MVar(i);
                    }
                    if let Some(i) = self.type_scope.iter().position(|p| *p == last) {
                        return Ty::Var(i);
                    }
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
                    if let Some(ns) = plain_home(&last) {
                        return Ty::Ref(ns.to_string(), last);
                    }
                    self.err(format!(
                        "{last} is not a type this compiler knows - it is not declared here                          and not in the provided table"
                    ));
                    return Ty::Ref(String::new(), last);
                }
                let ns = path[..path.len() - 1].join(".");
                Ty::Ref(ns, last)
            }
        }
    }

    // ------------------------------------------------- the declared chain --

    /// Every type a value of `t` may be USED as: the base classes it derives
    /// from and every interface in reach, nearest first.
    ///
    /// `Ty::assignable_to` cannot answer this, and that is not an oversight:
    /// it is a method on the type and the answer lives in the type TABLE. A
    /// base list that nothing reads is a class that says it implements an
    /// interface and does not, so this walk is what makes `I i = new C();`
    /// mean anything. The type arguments of an instantiation are substituted
    /// on the way, because `Box<int>` implements `IThing<int>` and the base
    /// list records `IThing<!0>`.
    pub fn supers(&self, t: &Ty) -> Vec<Ty> {
        let mut out: Vec<Ty> = Vec::new();
        let start = match t {
            Ty::Def(i) => (*i, Vec::new()),
            Ty::Inst(d, a) => match &**d {
                Ty::Def(i) => (*i, a.clone()),
                _ => return out,
            },
            _ => return out,
        };
        let mut queue = vec![start];
        let mut seen: Vec<usize> = Vec::new();
        while let Some((cur, args)) = queue.pop() {
            if seen.contains(&cur) {
                continue;
            }
            seen.push(cur);
            let ups: Vec<Ty> = self.types[cur]
                .interfaces
                .iter()
                .chain(self.types[cur].base.iter())
                .cloned()
                .collect();
            for u in ups {
                let up = subst(&u, &args, &[]);
                if !out.contains(&up) {
                    out.push(up.clone());
                }
                if let Ty::Def(j) = up.definition() {
                    queue.push((*j, up.type_args().to_vec()));
                }
            }
        }
        out
    }

    /// The declared types a member lookup on `ti` searches: itself, then what
    /// it derives from, then the interfaces it implements.
    fn def_scope(&self, ti: usize) -> Vec<usize> {
        let mut out = vec![ti];
        for up in self.supers(&Ty::Def(ti)) {
            if let Ty::Def(j) = up.definition() {
                if !out.contains(j) {
                    out.push(*j);
                }
            }
        }
        out
    }

    /// A field of a declared type or of anything it derives from.
    fn field_in(&self, ti: usize, name: &str) -> Option<usize> {
        self.def_scope(ti).into_iter().find_map(|t| {
            self.types[t]
                .fields
                .iter()
                .copied()
                .find(|f| self.fields[*f].name == name)
        })
    }

    /// Every method of that name reachable from a declared type, its own
    /// first - so an override is picked before the member it overrides.
    fn methods_in(&self, ti: usize, name: &str) -> Vec<usize> {
        let mut out = Vec::new();
        for t in self.def_scope(ti) {
            for m in &self.types[t].methods {
                if self.methods[*m].name == name {
                    out.push(*m);
                }
            }
        }
        out
    }

    /// Whether a value of `from` can be used where `to` is wanted, knowing
    /// the declared types as well as the built-in conversions.
    pub fn can_assign(&self, from: &Ty, to: &Ty) -> bool {
        from.assignable_to(to)
            || self.supers(from).iter().any(|s| s == to)
            || seq_supers(from).iter().any(|s| s == to)
    }

    /// A type's name as a person reads it. `Ty::name` prints a declared type
    /// as `#3`, because a type does not know the table it is a row of, and a
    /// message naming a type by its index tells the reader nothing.
    pub fn show(&self, t: &Ty) -> String {
        match t {
            Ty::Def(i) => unmangle(&self.types[*i].name).to_string(),
            Ty::Array(of) => format!("{}[]", self.show(of)),
            Ty::ByRef(of) => format!("ref {}", self.show(of)),
            Ty::Inst(d, a) => {
                let inner: Vec<String> = a.iter().map(|x| self.show(x)).collect();
                format!("{}<{}>", self.show(d), inner.join(","))
            }
            other => other.name(),
        }
    }

    // --------------------------------------------------------- the bodies --

    pub fn bind_all(&mut self) -> Vec<BoundMethod> {
        let mut out = Vec::new();
        // A `while` rather than a `for`: binding a body can ADD methods -
        // every lambda becomes one - and a range would have been fixed at the
        // length the loop started with.
        let mut i = 0;
        while i < self.methods.len() {
            if self.methods[i].generated {
                // Its body was built as bound statements already.
                if let Some(bm) = self.prebound.iter().find(|b| b.method == i).cloned() {
                    out.push(bm);
                }
                i += 1;
                continue;
            }
            let Some(body) = self.methods[i].body.clone() else {
                i += 1;
                continue;
            };
            if self.methods[i].is_async {
                self.current_type = self.methods[i].owner;
                self.current_static = self.methods[i].static_;
                self.current_method = i;
                self.type_scope = self.types[self.methods[i].owner].type_params.clone();
                self.locals.clear();
                let bm = self.bind_async(i);
                out.push(bm);
                i += 1;
                continue;
            }
            if let Some(elem) = self.methods[i].iterator.clone() {
                self.current_type = self.methods[i].owner;
                self.current_static = self.methods[i].static_;
                self.current_method = i;
                self.type_scope = self.types[self.methods[i].owner].type_params.clone();
                self.locals.clear();
                let bm = self.bind_iterator(i, elem);
                out.push(bm);
                i += 1;
                continue;
            }
            self.current_type = self.methods[i].owner;
            self.current_static = self.methods[i].static_;
            self.current_method = i;
            self.type_scope = self.types[self.methods[i].owner].type_params.clone();
            self.method_scope = self.methods[i].type_params.clone();
            self.locals.clear();
            self.scope.clear();
            self.captured.clear();
            self.scope_disp.clear();
            self.push_scope();
            self.params.clear();
            let base = if self.methods[i].static_ { 0u16 } else { 1 };
            for (n, (name, ty)) in self.methods[i].params.clone().iter().enumerate() {
                self.params.insert(name.clone(), (base + n as u16, ty.clone()));
            }
            self.candidates = free_names(&body);
            self.labels = 0;
            self.iter = None;
            self.async_ctx = None;
            self.async_resume.clear();
            self.pending_stmts.clear();
            self.prologue.clear();
            // A lifted method's `this` IS a display class, which is how it
            // reaches what the lambda read. This has to be decided BEFORE
            // the state machine blocks below, which set it themselves - it
            // used to run after them and put it back to None, so a state
            // machine could not see the type its own code came from.
            self.in_display = if self.types[self.methods[i].owner]
                .name
                .starts_with(DISPLAY)
            {
                Some(self.methods[i].owner)
            } else {
                None
            };
            if let Some(sm) = self.methods[i].async_of {
                let inst = self.disp_ty(sm);
                let f_state = self.types[sm].fields[0];
                let f_builder = self.types[sm].fields[1];
                let builder_ty = self.fields[f_builder].ty.clone();
                let result = builder_ty.type_args().first().cloned().unwrap_or(Ty::Void);
                let at = BExpr::This(inst.clone());
                self.scope_disp[0] = Some(Disp {
                    ty: sm,
                    at: at.clone(),
                    inst,
                    parent: None,
                    made: false,
                });
                for f in self.types[sm].fields.clone() {
                    let name = self.fields[f].name.clone();
                    self.captured[0].insert(name, f);
                }
                self.in_display = Some(sm);
                self.candidates = declared_names(&body);
                let result_slot = if result == Ty::Void {
                    None
                } else {
                    Some(self.declare_local("<>s__result", result.clone()))
                };
                let done_label = self.label();
                let ret_label = self.label();
                self.async_ctx = Some(AsyncCtx {
                    sm,
                    this: at.clone(),
                    state: BExpr::Field {
                        of: Some(Box::new(at.clone())),
                        field: f_state,
                        ty: Ty::Int,
                    },
                    builder: BExpr::Field {
                        of: Some(Box::new(at)),
                        field: f_builder,
                        ty: builder_ty.clone(),
                    },
                    builder_ty,
                    result,
                    result_slot,
                    done_label,
                    ret_label,
                });
            }
            // A `MoveNext` is bound with its state machine standing in for a
            // display class: every local the body declares becomes a field
            // of it, because a stack slot does not survive the return a
            // `yield` performs.
            if let Some(sm) = self.methods[i].move_next {
                let inst = self.disp_ty(sm);
                let f_state = self.types[sm].fields[0];
                let f_current = self.types[sm].fields[1];
                let elem = self.fields[f_current].ty.clone();
                let at = BExpr::This(inst.clone());
                self.scope_disp[0] = Some(Disp {
                    ty: sm,
                    at: at.clone(),
                    inst,
                    parent: None,
                    made: false,
                });
                for f in self.types[sm].fields.clone() {
                    let name = self.fields[f].name.clone();
                    self.captured[0].insert(name, f);
                }
                self.in_display = Some(sm);
                self.candidates = declared_names(&body);
                self.iter = Some(IterCtx {
                    state: BExpr::Field {
                        of: Some(Box::new(at.clone())),
                        field: f_state,
                        ty: Ty::Int,
                    },
                    current: BExpr::Field {
                        of: Some(Box::new(at)),
                        field: f_current,
                        ty: elem.clone(),
                    },
                    elem,
                });
            }
            // An instance method with a lambda in it captures `this`
            // whatever the lambda looks like: an unqualified field read
            // inside it is `this.field`, and the lifted method's `this` is
            // the display class, not the object.
            if !self.methods[i].static_ && self.in_display.is_none() && has_lambda(&body) {
                self.capture_this();
            }
            // A parameter a lambda reads has to be copied into the display
            // class too: a lifted method cannot reach another method's
            // arguments.
            for (name, ty) in self.methods[i].params.clone() {
                if self.candidates.contains(&name) {
                    let slot = self.params[&name].0;
                    self.capture_param(&name, slot, ty);
                }
            }
            let mut stmts = Vec::new();
            for st in &body {
                stmts.extend(self.stmt(st));
            }
            let made = self.pop_scope();
            let mut all = made;
            all.extend(std::mem::take(&mut self.prologue));
            all.extend(stmts);
            if let Some(ctx) = self.iter.clone() {
                all = self.weave(all, &ctx);
            }
            if let Some(ctx) = self.async_ctx.clone() {
                all = self.weave_async(all, &ctx);
            }
            out.push(BoundMethod {
                method: i,
                locals: self.locals.clone(),
                body: all,
            });
            i += 1;
        }
        out
    }

    /// The display class for the method being bound, created on first need.
    ///
    /// One per method rather than one per scope. That is right for a `for`
    /// loop, whose variable the language shares across iterations, and wrong
    /// for a `foreach`, whose variable is a fresh one each time - a limit
    /// stated here because it is a wrong answer and not a missing feature.
    fn ensure_display(&mut self) -> Disp {
        if let Some(Some(d)) = self.scope_disp.last() {
            return d.clone();
        }
        let enclosing = self.scope_disp.iter().rev().flatten().next().cloned();
        let owner = self.current_type;
        let params = self.types[owner].type_params.clone();
        let idx = self.types.len();
        self.types.push(TypeSym {
            namespace: self.types[owner].namespace.clone(),
            name: format!("{DISPLAY}{idx}"),
            type_params: params.clone(),
            interfaces: Vec::new(),
            base: None,
            outer: Some(owner),
            kind: TypeKind::Class,
            methods: Vec::new(),
            fields: Vec::new(),
            token: 0,
        });
        let mi = self.methods.len();
        self.methods.push(MethodSym {
            name: ".ctor".to_string(),
            type_params: Vec::new(),
            owner: idx,
            static_: false,
            ret: Ty::Void,
            params: Vec::new(),
            body: Some(Vec::new()),
            runtime: false,
            iterator: None,
            move_next: None,
            is_async: false,
            async_of: None,
            generated: false,
            virtual_: false,
            newslot: false,
            final_: false,
            is_ctor: true,
            token: 0,
        });
        self.types[idx].methods.push(mi);
        let inst = if params.is_empty() {
            Ty::Def(idx)
        } else {
            Ty::Inst(
                Box::new(Ty::Def(idx)),
                (0..params.len()).map(Ty::Var).collect(),
            )
        };
        let slot = self.locals.len() as u16;
        self.locals.push(inst.clone());
        let at = BExpr::Local { slot, ty: inst.clone() };
        // A link to the scope outside, where there is one.
        let parent = enclosing.map(|outer| {
            let f = self.fields.len();
            self.fields.push(FieldSym {
                name: PARENT.to_string(),
                owner: idx,
                static_: false,
                ty: outer.inst.clone(),
                token: 0,
                init: None,
            });
            self.types[idx].fields.push(f);
            f
        });
        let d = Disp { ty: idx, at, inst, parent, made: true };
        *self
            .scope_disp
            .last_mut()
            .expect("a scope is open while binding") = Some(d.clone());
        d
    }

    /// A field of the current scope's display class, for one captured name.
    fn capture_field(&mut self, name: &str, ty: Ty) -> usize {
        let d = self.ensure_display();
        let f = self.fields.len();
        self.fields.push(FieldSym {
            name: name.to_string(),
            owner: d.ty,
            static_: false,
            ty,
            token: 0,
            init: None,
        });
        self.types[d.ty].fields.push(f);
        self.captured
            .last_mut()
            .expect("a scope is open while binding")
            .insert(name.to_string(), f);
        f
    }

    /// The current scope's display class instance.
    fn display_ref(&mut self) -> BExpr {
        self.ensure_display().at
    }

    /// Put the enclosing `this` in the display class, and store it there.
    fn capture_this(&mut self) {
        let ty = self.self_ty();
        let f = self.capture_field(OUTER_THIS, ty);
        let value = BExpr::This(self.self_ty());
        let of = self.display_ref();
        let fty = self.fields[f].ty.clone();
        self.prologue.push(BStmt::Expr(BExpr::Assign {
            target: Box::new(BExpr::Field {
                of: Some(Box::new(of)),
                field: f,
                ty: fty.clone(),
            }),
            value: Box::new(value),
            ty: fty,
        }));
    }

    /// Put a parameter in the display class: a lambda cannot read an
    /// argument slot of a method it is not in.
    fn capture_param(&mut self, name: &str, slot: u16, ty: Ty) {
        let f = self.capture_field(name, ty.clone());
        let of = self.display_ref();
        self.prologue.push(BStmt::Expr(BExpr::Assign {
            target: Box::new(BExpr::Field {
                of: Some(Box::new(of)),
                field: f,
                ty: ty.clone(),
            }),
            value: Box::new(BExpr::Param { slot, ty: ty.clone() }),
            ty,
        }));
    }

    /// A name reached from a LIFTED method, by walking out through the
    /// display classes until one of them has it.
    fn in_chain(&self, name: &str) -> Option<BExpr> {
        let mut cur = self.in_display?;
        let mut at = BExpr::This(self.disp_ty(cur));
        loop {
            if let Some(f) = self.types[cur]
                .fields
                .iter()
                .copied()
                .find(|f| self.fields[*f].name == name)
            {
                let ty = self.fields[f].ty.clone();
                return Some(BExpr::Field { of: Some(Box::new(at)), field: f, ty });
            }
            let p = self.types[cur]
                .fields
                .iter()
                .copied()
                .find(|f| self.fields[*f].name == PARENT)?;
            let pty = self.fields[p].ty.clone();
            at = BExpr::Field { of: Some(Box::new(at)), field: p, ty: pty.clone() };
            let Ty::Def(next) = pty.definition() else { return None };
            cur = *next;
        }
    }

    /// A display class as its own instance type.
    fn disp_ty(&self, i: usize) -> Ty {
        let n = self.types[i].type_params.len();
        if n == 0 {
            Ty::Def(i)
        } else {
            Ty::Inst(Box::new(Ty::Def(i)), (0..n).map(Ty::Var).collect())
        }
    }

    /// Where a newly declared name lives: a slot, or a display class field
    /// where a lambda reads it.
    fn declare_target(&mut self, name: &str, ty: Ty) -> BExpr {
        if self.candidates.contains(name) {
            let f = self.capture_field(name, ty.clone());
            let of = self.display_ref();
            return BExpr::Field { of: Some(Box::new(of)), field: f, ty };
        }
        let slot = self.declare_local(name, ty.clone());
        BExpr::Local { slot, ty }
    }

    fn block(&mut self, b: &[Stmt]) -> Vec<BStmt> {
        self.push_scope();
        let mut out = Vec::new();
        for s in b {
            out.extend(self.stmt(s));
        }
        // The display class's creation goes at the TOP of the block it
        // belongs to, which is what makes a loop body get a fresh one each
        // time round.
        let mut made = self.pop_scope();
        made.extend(out);
        made
    }

    fn push_scope(&mut self) {
        self.scope.push(BTreeMap::new());
        self.captured.push(BTreeMap::new());
        self.scope_disp.push(None);
    }

    /// Close a scope and hand back the statements that create its display
    /// class, where it has one.
    fn pop_scope(&mut self) -> Vec<BStmt> {
        self.scope.pop();
        self.captured.pop();
        let Some(Some(d)) = self.scope_disp.pop() else {
            return Vec::new();
        };
        if !d.made {
            return Vec::new();
        }
        let BExpr::Local { slot, .. } = d.at else {
            return Vec::new();
        };
        let make = if self.types[d.ty].type_params.is_empty() {
            let ctor = self.types[d.ty]
                .methods
                .iter()
                .copied()
                .find(|m| self.methods[*m].is_ctor)
                .expect("a display class gets a constructor when it is made");
            BExpr::New { method: ctor, args: Vec::new(), ty: d.inst.clone() }
        } else {
            let ctor = self.types[d.ty]
                .methods
                .iter()
                .copied()
                .find(|m| self.methods[*m].is_ctor)
                .expect("a display class gets a constructor when it is made");
            BExpr::CallInst {
                owner: d.inst.clone(),
                member: ".ctor".into(),
                static_: false,
                is_ctor: true,
                this: None,
                args: Vec::new(),
                def_ret: Ty::Void,
                def_params: Vec::new(),
                targs: Vec::new(),
                def_method: Some(ctor),
                ty: d.inst.clone(),
            }
        };
        let mut out = vec![BStmt::Store { slot, value: make }];
        if let Some(pf) = d.parent {
            // `inner.parent = outer`, so a lambda written here can still see
            // what the scope outside it captured.
            let pty = self.fields[pf].ty.clone();
            let outer = self
                .scope_disp
                .iter()
                .rev()
                .flatten()
                .next()
                .cloned()
                .expect("the parent field was made because there was one");
            out.push(BStmt::Expr(BExpr::Assign {
                target: Box::new(BExpr::Field {
                    of: Some(Box::new(BExpr::Local { slot, ty: d.inst.clone() })),
                    field: pf,
                    ty: pty.clone(),
                }),
                value: Box::new(outer.at),
                ty: pty,
            }));
        }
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
        let outer = std::mem::take(&mut self.pending_stmts);
        let mut body = self.stmt_inner(s);
        let mut out = std::mem::replace(&mut self.pending_stmts, outer);
        out.append(&mut body);
        out
    }

    fn stmt_inner(&mut self, s: &Stmt) -> Vec<BStmt> {
        match s {
            Stmt::Empty => Vec::new(),
            Stmt::Block(b) => vec![BStmt::Block(self.block(b))],
            // No scope and no block: the declarators belong to the statement
            // list they were written in.
            Stmt::Decls(b) => b.iter().flat_map(|d| self.stmt(d)).collect(),
            Stmt::Local { ty, name, init } => {
                // The written type comes first where there is one, because a
                // lambda initialiser needs it to know its own parameters.
                let declared = match ty {
                    TypeRef::Inferred => None,
                    t => Some(self.resolve(t)),
                };
                let bound_init = init
                    .as_ref()
                    .map(|e| self.expr_at(e, declared.as_ref()));
                let lty = match (&declared, &bound_init) {
                    (Some(t), _) => t.clone(),
                    (None, Some(e)) => e.ty(),
                    (None, None) => {
                        self.err(format!("{name}: var needs an initialiser"));
                        Ty::Object
                    }
                };
                let target = self.declare_target(name, lty.clone());
                match bound_init {
                    Some(e) => {
                        let v = self.coerce(e, &lty);
                        vec![self.store(target, v)]
                    }
                    None => Vec::new(),
                }
            }
            Stmt::Expr(e) => {
                let b = self.expr(e);
                vec![self.discard(b)]
            }
            Stmt::Return(e) => {
                // Inside an async `MoveNext` a `return` is not a return: the
                // value goes to the builder afterwards, and the body leaves
                // the try first.
                if let Some(ctx) = self.async_ctx.clone() {
                    let mut out = Vec::new();
                    if let (Some(x), Some(slot)) = (e, ctx.result_slot) {
                        let b = self.expr_at(x, Some(&ctx.result));
                        let v = self.coerce(b, &ctx.result);
                        out.push(BStmt::Store { slot, value: v });
                    } else if let Some(x) = e {
                        let b = self.expr(x);
                        out.push(self.discard(b));
                    }
                    out.push(BStmt::Leave(ctx.done_label));
                    return out;
                }
                let want = self.methods_ret();
                let v = e.as_ref().map(|x| {
                    let b = self.expr_at(x, Some(&want));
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
                // The step is handed to the emitter as the loop's step rather
                // than appended to the body, so `continue` reaches it.
                self.push_scope();
                let mut out = Vec::new();
                for i in init {
                    out.extend(self.stmt(i));
                }
                let c = cond
                    .as_ref()
                    .map(|x| self.expr(x))
                    .unwrap_or(BExpr::Bool(true));
                let b = self.stmt(body);
                let mut st = Vec::new();
                for s in step {
                    let e = self.expr(s);
                    st.push(self.discard(e));
                }
                out.push(BStmt::For { cond: c, step: st, body: b });
                let _ = self.pop_scope();
                out
            }
            Stmt::Break => vec![BStmt::Break],
            Stmt::Continue => vec![BStmt::Continue],
            Stmt::ForEach { ty, name, over, body } => self.foreach(ty, name, over, body),
            Stmt::Throw(e) => {
                // `throw;` with no operand is `rethrow`, which is legal only
                // inside a catch - the runtime enforces that, not this.
                // No coercion: `throw` wants the value as written, and a
                // derived exception IS the thing to throw. Coercing it to
                // `Exception` asked `assignable_to` a question it could only
                // answer for identical types.
                let v = e.as_ref().map(|x| self.expr(x));
                vec![BStmt::Throw(v)]
            }
            Stmt::Try { body, catches, finally } => {
                let b = self.block(body);
                let mut cs = Vec::new();
                for cat in catches {
                    self.push_scope();
                    let cty = match &cat.ty {
                        Some(t) => self.resolve(t),
                        // `catch { }` catches System.Exception, which is what
                        // the runtime's own rethrow-everything clause means in
                        // a language with no non-Exception throwables.
                        None => Ty::Ref("System".into(), "Exception".into()),
                    };
                    let slot = cat
                        .name
                        .as_ref()
                        .map(|n| self.declare_local(n, cty.clone()));
                    let filter = cat.filter.as_ref().map(|f| self.expr(f));
                    let mut cb = Vec::new();
                    for st in &cat.body {
                        cb.extend(self.stmt(st));
                    }
                    let _ = self.pop_scope();
                    cs.push(BCatch { ty: cty, slot, filter, body: cb });
                }
                let f = finally.as_ref().map(|f| self.block(f)).unwrap_or_default();
                if cs.is_empty() && f.is_empty() {
                    self.err("a try with neither a catch nor a finally".into());
                    return b;
                }
                vec![BStmt::Try { body: b, catches: cs, finally_: f }]
            }
            Stmt::Using { ty, name, init, body } => {
                // `using (T x = e) s` is `T x = e; try { s } finally {
                // if (x != null) x.Dispose(); }`. The null test is what the
                // standard requires and what makes `using (null)` legal.
                self.push_scope();
                let mut out = self.stmt(&Stmt::Local {
                    ty: ty.clone(),
                    name: name.clone(),
                    init: Some(init.clone()),
                });
                let held = match self.lookup(name) {
                    Some(h) => h,
                    None => {
                        let _ = self.pop_scope();
                        self.err(format!("using: {name} did not bind"));
                        return out;
                    }
                };
                let b = self.stmt(body);
                let fin = match self.dispose_of(&held) {
                    Some(call) => {
                        let not_null = BExpr::Binary {
                            op: "!=".into(),
                            l: Box::new(held.clone()),
                            r: Box::new(BExpr::Null),
                            ty: Ty::Bool,
                        };
                        vec![BStmt::If {
                            cond: not_null,
                            then: vec![BStmt::Expr(call)],
                            other: Vec::new(),
                        }]
                    }
                    None => {
                        self.err(format!(
                            "using: {} has no Dispose() this compiler can call",
                            held.ty().name()
                        ));
                        Vec::new()
                    }
                };
                let _ = self.pop_scope();
                out.push(BStmt::Try { body: b, catches: Vec::new(), finally_: fin });
                out
            }
            Stmt::Lock { on, body } => {
                // `lock (o) s` is `var t = o; Monitor.Enter(t); try { s }
                // finally { Monitor.Exit(t); }`. The temporary matters: the
                // lock must be released on the object it was taken on, even
                // where the expression would evaluate to something else the
                // second time.
                let o = self.expr(on);
                let o = self.coerce(o, &Ty::Object);
                self.push_scope();
                let slot = self.temp("lock", Ty::Object);
                let held = BExpr::Local { slot, ty: Ty::Object };
                let monitor = |member: &str, arg: BExpr| BExpr::CallRef {
                    namespace: "System.Threading".into(),
                    type_name: "Monitor".into(),
                    member: member.into(),
                    static_: true,
                    this: None,
                    args: vec![arg],
                    param_tys: vec![Ty::Object],
                    ty: Ty::Void,
                };
                let b = self.stmt(body);
                let _ = self.pop_scope();
                vec![
                    BStmt::Store { slot, value: o },
                    BStmt::Expr(monitor("Enter", held.clone())),
                    BStmt::Try {
                        body: b,
                        catches: Vec::new(),
                        finally_: vec![BStmt::Expr(monitor("Exit", held))],
                    },
                ]
            }
            Stmt::Switch { on, sections } => self.switch(on, sections),
            Stmt::Yield(e) => {
                let Some(ctx) = self.iter.clone() else {
                    self.err(
                        "yield is only allowed in a method that returns a sequence".into(),
                    );
                    return Vec::new();
                };
                match e {
                    Some(x) => {
                        let b = self.expr_at(x, Some(&ctx.elem));
                        let v = self.coerce(b, &ctx.elem);
                        vec![BStmt::YieldReturn(v)]
                    }
                    None => vec![BStmt::YieldBreak],
                }
            }
        }
    }

    /// `foreach` over an array or a string.
    ///
    /// Lowered to an indexed loop, which is what csc does for exactly these
    /// two and is the only form available without an enumerator. Anything
    /// else needs `IEnumerable<T>.GetEnumerator`, so it needs generics and
    /// interface dispatch, and it is refused by name until those exist.
    fn foreach(&mut self, ty: &TypeRef, name: &str, over: &Expr, body: &Stmt) -> Vec<BStmt> {
        let coll = self.expr(over);
        let cty = coll.ty();
        self.push_scope();
        let cslot = self.temp("coll", cty.clone());
        let held = BExpr::Local { slot: cslot, ty: cty.clone() };
        let islot = self.temp("index", Ty::Int);
        let idx = BExpr::Local { slot: islot, ty: Ty::Int };
        let (elem, len, item) = match &cty {
            Ty::Array(of) => (
                (**of).clone(),
                BExpr::Unary {
                    op: "ldlen".into(),
                    of: Box::new(held.clone()),
                    ty: Ty::Int,
                },
                BExpr::Index {
                    of: Box::new(held.clone()),
                    at: Box::new(idx.clone()),
                    ty: (**of).clone(),
                },
            ),
            Ty::String => (
                Ty::Char,
                BExpr::CallRef {
                    namespace: "System".into(),
                    type_name: "String".into(),
                    member: "get_Length".into(),
                    static_: false,
                    this: Some(Box::new(held.clone())),
                    args: Vec::new(),
                    param_tys: Vec::new(),
                    ty: Ty::Int,
                },
                BExpr::CallRef {
                    namespace: "System".into(),
                    type_name: "String".into(),
                    member: "get_Chars".into(),
                    static_: false,
                    this: Some(Box::new(held.clone())),
                    args: vec![idx.clone()],
                    param_tys: vec![Ty::Int],
                    ty: Ty::Char,
                },
            ),
            Ty::Inst(..) => {
                let _ = self.pop_scope();
                return self.foreach_enumerator(ty, name, coll, body);
            }
            other => {
                let _ = self.pop_scope();
                self.err(format!(
                    "foreach over {}: an array, a string, or a sequence this \
                     compiler knows the element type of",
                    other.name()
                ));
                return Vec::new();
            }
        };
        let want = match ty {
            TypeRef::Inferred => elem.clone(),
            t => self.resolve(t),
        };
        let vslot = self.declare_local(name, want.clone());
        let item = self.coerce(item, &want);
        let mut inner = vec![BStmt::Store { slot: vslot, value: item }];
        inner.extend(self.stmt(body));
        let _ = self.pop_scope();
        vec![
            BStmt::Store { slot: cslot, value: coll },
            BStmt::Store { slot: islot, value: BExpr::Int(0) },
            BStmt::For {
                cond: BExpr::Binary {
                    op: "<".into(),
                    l: Box::new(idx.clone()),
                    r: Box::new(len),
                    ty: Ty::Bool,
                },
                step: vec![BStmt::Expr(BExpr::Assign {
                    target: Box::new(idx.clone()),
                    value: Box::new(BExpr::Binary {
                        op: "+".into(),
                        l: Box::new(idx),
                        r: Box::new(BExpr::Int(1)),
                        ty: Ty::Int,
                    }),
                    ty: Ty::Int,
                })],
                body: inner,
            },
        ]
    }

    /// `foreach` over a sequence, through `IEnumerable<T>`.
    ///
    /// The enumerator is reached through the INTERFACE rather than through
    /// the concrete type's own `GetEnumerator`, which for `List<T>` returns a
    /// struct. Going through the interface costs a boxed enumerator and buys
    /// one lowering for every sequence instead of one per collection.
    fn foreach_enumerator(
        &mut self,
        ty: &TypeRef,
        name: &str,
        coll: BExpr,
        body: &Stmt,
    ) -> Vec<BStmt> {
        let cty = coll.ty();
        let Some(elem) = element_of(&cty) else {
            self.err(format!(
                "foreach over {}: this compiler does not know what it yields",
                cty.name()
            ));
            return Vec::new();
        };
        let seq = Ty::Inst(
            Box::new(Ty::Ref(
                "System.Collections.Generic".into(),
                "IEnumerable`1".into(),
            )),
            vec![elem.clone()],
        );
        let enum_ty = Ty::Inst(
            Box::new(Ty::Ref(
                "System.Collections.Generic".into(),
                "IEnumerator`1".into(),
            )),
            vec![elem.clone()],
        );
        self.push_scope();
        let eslot = self.temp("iter", enum_ty.clone());
        let iter = BExpr::Local { slot: eslot, ty: enum_ty.clone() };
        let get = BExpr::CallInst {
            owner: seq.clone(),
            member: "GetEnumerator".into(),
            static_: false,
            is_ctor: false,
            this: Some(Box::new(BExpr::Convert {
                of: Box::new(coll),
                from: cty,
                to: seq,
            })),
            args: Vec::new(),
            // In the definition's own parameter: `IEnumerator<!0>`.
            def_ret: Ty::Inst(
                Box::new(Ty::Ref(
                    "System.Collections.Generic".into(),
                    "IEnumerator`1".into(),
                )),
                vec![Ty::Var(0)],
            ),
            def_params: Vec::new(),
            targs: Vec::new(),
            def_method: None,
            ty: enum_ty.clone(),
        };
        // `MoveNext` is declared on the NON-generic interface, which
        // `IEnumerator<T>` derives from, so it is an ordinary MemberRef.
        let move_next = BExpr::CallRef {
            namespace: "System.Collections".into(),
            type_name: "IEnumerator".into(),
            member: "MoveNext".into(),
            static_: false,
            this: Some(Box::new(iter.clone())),
            args: Vec::new(),
            param_tys: Vec::new(),
            ty: Ty::Bool,
        };
        let current = BExpr::CallInst {
            owner: enum_ty.clone(),
            member: "get_Current".into(),
            static_: false,
            is_ctor: false,
            this: Some(Box::new(iter.clone())),
            args: Vec::new(),
            def_ret: Ty::Var(0),
            def_params: Vec::new(),
            targs: Vec::new(),
            def_method: None,
            ty: elem.clone(),
        };
        let want = match ty {
            TypeRef::Inferred => elem.clone(),
            t => self.resolve(t),
        };
        let vslot = self.declare_local(name, want.clone());
        let item = self.coerce(current, &want);
        let mut inner = vec![BStmt::Store { slot: vslot, value: item }];
        inner.extend(self.stmt(body));
        let dispose = BExpr::CallRef {
            namespace: "System".into(),
            type_name: "IDisposable".into(),
            member: "Dispose".into(),
            static_: false,
            this: Some(Box::new(BExpr::Convert {
                of: Box::new(iter.clone()),
                from: enum_ty,
                to: Ty::Ref("System".into(), "IDisposable".into()),
            })),
            args: Vec::new(),
            param_tys: Vec::new(),
            ty: Ty::Void,
        };
        let _ = self.pop_scope();
        vec![
            BStmt::Store { slot: eslot, value: get },
            BStmt::Try {
                body: vec![BStmt::While { cond: move_next, body: inner }],
                catches: Vec::new(),
                finally_: vec![BStmt::If {
                    cond: BExpr::Binary {
                        op: "!=".into(),
                        l: Box::new(iter),
                        r: Box::new(BExpr::Null),
                        ty: Ty::Bool,
                    },
                    then: vec![BStmt::Expr(dispose)],
                    other: Vec::new(),
                }],
            },
        ]
    }

    /// `switch` as a chain of comparisons against one temporary.
    ///
    /// Not a jump table. A table is an optimisation that needs the labels to
    /// be dense integers; a chain is correct for every label type the
    /// language allows, strings included, and `switch` on a string is the
    /// common case in the code this compiler is pointed at.
    ///
    /// Each section's body is a `break`-able region, not a loop: a `continue`
    /// inside a switch belongs to the enclosing loop, and a `break` to the
    /// switch.
    fn switch(&mut self, on: &Expr, sections: &[SwitchSection]) -> Vec<BStmt> {
        let v = self.expr(on);
        let ty = v.ty();
        self.push_scope();
        let slot = self.temp("switch", ty.clone());
        let held = BExpr::Local { slot, ty: ty.clone() };
        let mut cases: Vec<(Vec<BExpr>, Vec<BStmt>)> = Vec::new();
        let mut default_body: Vec<BStmt> = Vec::new();
        for sec in sections {
            let body = self.block(&sec.body);
            let mut labels = Vec::new();
            let mut is_default = false;
            for l in &sec.labels {
                match l {
                    Some(e) => {
                        let b = self.expr(e);
                        let b = self.coerce(b, &ty);
                        labels.push(b);
                    }
                    None => is_default = true,
                }
            }
            if is_default {
                default_body = body.clone();
            }
            if !labels.is_empty() {
                cases.push((labels, body));
            }
        }
        // Built back to front, so the first section is the outermost test.
        let mut chain = default_body;
        for (labels, body) in cases.into_iter().rev() {
            let mut cond: Option<BExpr> = None;
            for l in labels {
                let eq = self.equals(held.clone(), l);
                cond = Some(match cond {
                    None => eq,
                    Some(prev) => BExpr::Binary {
                        op: "||".into(),
                        l: Box::new(prev),
                        r: Box::new(eq),
                        ty: Ty::Bool,
                    },
                });
            }
            chain = vec![BStmt::If {
                cond: cond.unwrap_or(BExpr::Bool(false)),
                then: body,
                other: chain,
            }];
        }
        let _ = self.pop_scope();
        vec![
            BStmt::Store { slot, value: v },
            BStmt::Breakable(chain),
        ]
    }

    /// `a == b`, as a call where the operands are strings and an instruction
    /// otherwise.
    fn equals(&mut self, l: BExpr, r: BExpr) -> BExpr {
        if l.ty() == Ty::String || r.ty() == Ty::String {
            return BExpr::CallRef {
                namespace: "System".into(),
                type_name: "String".into(),
                member: "op_Equality".into(),
                static_: true,
                this: None,
                args: vec![l, r],
                param_tys: vec![Ty::String, Ty::String],
                ty: Ty::Bool,
            };
        }
        BExpr::Binary { op: "==".into(), l: Box::new(l), r: Box::new(r), ty: Ty::Bool }
    }

    /// The `Dispose()` call `using` needs, or nothing where the type has none.
    fn dispose_of(&mut self, held: &BExpr) -> Option<BExpr> {
        match held.ty() {
            Ty::Def(ti) => {
                let m = self.types[ti]
                    .methods
                    .iter()
                    .copied()
                    .find(|m| self.methods[*m].name == "Dispose" && self.methods[*m].params.is_empty())?;
                Some(BExpr::CallDef {
                    method: m,
                    this: Some(Box::new(held.clone())),
                    args: Vec::new(),
                    ty: Ty::Void,
                })
            }
            Ty::Ref(..) | Ty::Object => Some(BExpr::CallRef {
                namespace: "System".into(),
                type_name: "IDisposable".into(),
                member: "Dispose".into(),
                static_: false,
                // A cast to the interface, because the verifier checks the
                // static type of a callvirt's receiver.
                this: Some(Box::new(BExpr::Convert {
                    of: Box::new(held.clone()),
                    from: held.ty(),
                    to: Ty::Ref("System".into(), "IDisposable".into()),
                })),
                args: Vec::new(),
                param_tys: Vec::new(),
                ty: Ty::Void,
            }),
            _ => None,
        }
    }

    /// A member of a constructed generic type, bound at its instantiation.
    ///
    /// The returned call carries the DECLARED signature as well as the
    /// substituted one. Both are needed and for different readers: the
    /// MemberRef blob must say `void Add(!0)` while the binder must know the
    /// argument has to be an `int`.
    fn inst_member(
        &mut self,
        owner: &Ty,
        this: Option<BExpr>,
        member: &str,
        args: Vec<BExpr>,
    ) -> Option<BExpr> {
        let targs = owner.type_args().to_vec();
        let (static_, def_ret, def_params) = match owner.definition() {
            Ty::Def(ti) => {
                let ti = *ti;
                let m = *self.types[ti].methods.iter().find(|m| {
                    self.methods[**m].name == member && self.methods[**m].params.len() == args.len()
                })?;
                let ms = self.methods[m].clone();
                let ps: Vec<Ty> = ms.params.iter().map(|p| p.1.clone()).collect();
                let want: Vec<Ty> = ps.iter().map(|p| subst(p, &targs, &[])).collect();
                let args = args
                    .into_iter()
                    .zip(want)
                    .map(|(a, w)| self.coerce(a, &w))
                    .collect();
                let ty = if ms.is_ctor {
                    owner.clone()
                } else {
                    subst(&ms.ret, &targs, &[])
                };
                return Some(BExpr::CallInst {
                    owner: owner.clone(),
                    member: member.to_string(),
                    static_: ms.static_,
                    is_ctor: ms.is_ctor,
                    this: this.map(Box::new),
                    args,
                    def_ret: ms.ret.clone(),
                    def_params: ps,
                    targs: Vec::new(),
                    def_method: Some(m),
                    ty,
                });
            }
            Ty::Ref(_, name) => generic_member(name, member, args.len())?,
            _ => return None,
        };
        let want: Vec<Ty> = def_params.iter().map(|p| subst(p, &targs, &[])).collect();
        let args: Vec<BExpr> = args
            .into_iter()
            .zip(want)
            .map(|(a, w)| self.coerce(a, &w))
            .collect();
        let ty = if member == ".ctor" {
            owner.clone()
        } else {
            subst(&def_ret, &targs, &[])
        };
        Some(BExpr::CallInst {
            owner: owner.clone(),
            member: member.to_string(),
            static_,
            is_ctor: member == ".ctor",
            this: this.map(Box::new),
            args,
            def_ret,
            def_params,
            targs: Vec::new(),
            def_method: None,
            ty,
        })
    }

    /// The type arguments a generic method's call implies.
    ///
    /// Unification of the declared parameters against the argument types, one
    /// position at a time, first match wins. Not the standard's inference,
    /// which infers from return types and lambda bodies too - but enough that
    /// `Id(3)` does not have to be written `Id<int>(3)`.
    fn infer(&mut self, m: usize, args: &[BExpr]) -> Vec<Ty> {
        let n = self.methods[m].type_params.len();
        let mut found: Vec<Option<Ty>> = vec![None; n];
        let ps: Vec<Ty> = self.methods[m].params.iter().map(|p| p.1.clone()).collect();
        for (p, a) in ps.iter().zip(args) {
            unify(p, &a.ty(), &mut found);
        }
        found
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                f.unwrap_or_else(|| {
                    self.err(format!(
                        "{}: the type of !!{i} cannot be worked out from the arguments",
                        self.methods[m].name
                    ));
                    Ty::Object
                })
            })
            .collect()
    }

    /// A call of a generic method declared in this compilation.
    fn call_generic(&mut self, m: usize, this: Option<BExpr>, args: Vec<BExpr>) -> BExpr {
        let targs = self.infer(m, &args);
        let owner_ty = self.types[self.methods[m].owner].type_params.len();
        let owner = if owner_ty == 0 {
            Ty::Def(self.methods[m].owner)
        } else {
            // A generic method of a generic type is called at the enclosing
            // type's own parameters, which is the only instantiation reachable
            // from inside it.
            Ty::Inst(
                Box::new(Ty::Def(self.methods[m].owner)),
                (0..owner_ty).map(Ty::Var).collect(),
            )
        };
        let def_params: Vec<Ty> = self.methods[m].params.iter().map(|p| p.1.clone()).collect();
        let def_ret = self.methods[m].ret.clone();
        let outer = owner.type_args().to_vec();
        let want: Vec<Ty> = def_params.iter().map(|p| subst(p, &outer, &targs)).collect();
        let args = args
            .into_iter()
            .zip(want)
            .map(|(a, w)| self.coerce(a, &w))
            .collect();
        let ty = subst(&def_ret, &outer, &targs);
        let static_ = self.methods[m].static_;
        BExpr::CallInst {
            owner,
            member: self.methods[m].name.clone(),
            static_,
            is_ctor: false,
            this: this.map(Box::new),
            args,
            def_ret,
            def_params,
            targs,
            def_method: Some(m),
            ty,
        }
    }

    /// The type `this` has: the enclosing type, instantiated at its own
    /// parameters where it is generic.
    fn self_ty(&self) -> Ty {
        let n = self.types[self.current_type].type_params.len();
        if n == 0 {
            return Ty::Def(self.current_type);
        }
        Ty::Inst(
            Box::new(Ty::Def(self.current_type)),
            (0..n).map(Ty::Var).collect(),
        )
    }

    // --------------------------------------------------------------- async --

    /// Turn an `async` method into a state machine driven by a task builder.
    ///
    /// The shape is not a choice: the builder owns the task, so the method
    /// must hand it a state machine, start it, and return the builder's task
    /// while the work is still unfinished. Every `await` inside becomes a
    /// return, and every local a field, for the same reason an iterator's
    /// does.
    fn bind_async(&mut self, mi: usize) -> BoundMethod {
        let cs = "System.Runtime.CompilerServices";
        let tasks = "System.Threading.Tasks";
        let ret = self.methods[mi].ret.clone();
        let owner = self.methods[mi].owner;
        let params = self.methods[mi].params.clone();
        let was_static = self.methods[mi].static_;
        let body = self.methods[mi].body.clone().unwrap_or_default();

        // What the task carries, and which builder owns it.
        let result = match (&ret, ret.definition()) {
            (Ty::Inst(_, args), Ty::Ref(_, n)) if n == "Task`1" => {
                args.first().cloned().unwrap_or(Ty::Object)
            }
            _ => Ty::Void,
        };
        let generic = result != Ty::Void;
        let builder_ty = if generic {
            Ty::Inst(
                Box::new(Ty::Ref(cs.into(), "AsyncTaskMethodBuilder`1".into())),
                vec![result.clone()],
            )
        } else {
            Ty::Ref(cs.into(), "AsyncTaskMethodBuilder".into())
        };
        if !matches!(&ret, Ty::Void)
            && !matches!(ret.definition(), Ty::Ref(_, n) if n == "Task" || n == "Task`1")
        {
            self.err(format!(
                "{}: an async method must return void, Task or Task<T>",
                self.methods[mi].name
            ));
        }

        // ---- the state machine type ----
        let sm = self.types.len();
        let tparams = self.types[owner].type_params.clone();
        self.types.push(TypeSym {
            namespace: self.types[owner].namespace.clone(),
            name: format!("<{}>d__{sm}", self.methods[mi].name),
            type_params: tparams.clone(),
            outer: Some(owner),
            interfaces: vec![Ty::Ref(cs.into(), "IAsyncStateMachine".into())],
            base: None,
            kind: TypeKind::Class,
            methods: Vec::new(),
            fields: Vec::new(),
            token: 0,
        });
        let inst = if tparams.is_empty() {
            Ty::Def(sm)
        } else {
            Ty::Inst(Box::new(Ty::Def(sm)), (0..tparams.len()).map(Ty::Var).collect())
        };

        let f_state = self.sm_field(sm, "<>1__state", Ty::Int);
        let f_builder = self.sm_field(sm, "<>t__builder", builder_ty.clone());
        let f_params: Vec<usize> = params
            .iter()
            .map(|(n, t)| self.sm_field(sm, n, t.clone()))
            .collect();
        let f_this = if was_static {
            None
        } else {
            let t = self.self_ty();
            Some(self.sm_field(sm, OUTER_THIS, t))
        };

        // ---- the constructor ----
        let ctor = self.add_sm_method(sm, ".ctor", Ty::Void, Vec::new(), false, true);
        self.prebound.push(BoundMethod {
            method: ctor,
            locals: Vec::new(),
            body: Vec::new(),
        });

        // ---- MoveNext ----
        let move_next = self.add_sm_method(sm, "MoveNext", Ty::Void, Vec::new(), true, false);
        self.methods[move_next].body = Some(body);
        self.methods[move_next].async_of = Some(sm);
        self.methods[move_next].generated = false;

        // ---- SetStateMachine, which a class state machine needs nothing
        //      from: the builder only uses it to box a struct one.
        let ssm = self.add_sm_method(
            sm,
            "SetStateMachine",
            Ty::Void,
            vec![(
                "stateMachine".to_string(),
                Ty::Ref(cs.into(), "IAsyncStateMachine".into()),
            )],
            true,
            false,
        );
        self.prebound.push(BoundMethod {
            method: ssm,
            locals: Vec::new(),
            body: vec![BStmt::Return(None)],
        });

        // ---- the original method ----
        let held = BExpr::Local { slot: 0, ty: inst.clone() };
        let bfield = BExpr::Field {
            of: Some(Box::new(held.clone())),
            field: f_builder,
            ty: builder_ty.clone(),
        };
        let make = self.new_of(sm, ctor, &inst);
        let mut out = vec![BStmt::Store { slot: 0, value: make }];
        // `builder = AsyncTaskMethodBuilder<T>.Create()`
        let create = BExpr::CallInst {
            owner: builder_ty.clone(),
            member: "Create".into(),
            static_: true,
            is_ctor: false,
            this: None,
            args: Vec::new(),
            def_ret: if generic {
                Ty::Inst(
                    Box::new(Ty::Ref(cs.into(), "AsyncTaskMethodBuilder`1".into())),
                    vec![Ty::Var(0)],
                )
            } else {
                builder_ty.clone()
            },
            def_params: Vec::new(),
            targs: Vec::new(),
            def_method: None,
            ty: builder_ty.clone(),
        };
        out.push(BStmt::Expr(BExpr::Assign {
            target: Box::new(bfield.clone()),
            value: Box::new(create),
            ty: builder_ty.clone(),
        }));
        let base = if was_static { 0u16 } else { 1 };
        for (i, (_, ty)) in params.iter().enumerate() {
            out.push(BStmt::Expr(BExpr::Assign {
                target: Box::new(BExpr::Field {
                    of: Some(Box::new(held.clone())),
                    field: f_params[i],
                    ty: ty.clone(),
                }),
                value: Box::new(BExpr::Param { slot: base + i as u16, ty: ty.clone() }),
                ty: ty.clone(),
            }));
        }
        if let Some(ft) = f_this {
            let oty = self.fields[ft].ty.clone();
            out.push(BStmt::Expr(BExpr::Assign {
                target: Box::new(BExpr::Field {
                    of: Some(Box::new(held.clone())),
                    field: ft,
                    ty: oty.clone(),
                }),
                value: Box::new(BExpr::This(oty.clone())),
                ty: oty,
            }));
        }
        out.push(BStmt::Expr(BExpr::Assign {
            target: Box::new(BExpr::Field {
                of: Some(Box::new(held.clone())),
                field: f_state,
                ty: Ty::Int,
            }),
            value: Box::new(BExpr::Int(-1)),
            ty: Ty::Int,
        }));
        // `builder.Start<S>(ref s)`
        out.push(BStmt::Expr(BExpr::CallInst {
            owner: builder_ty.clone(),
            member: "Start".into(),
            static_: false,
            is_ctor: false,
            this: Some(Box::new(BExpr::AddrOf(Box::new(bfield.clone())))),
            args: vec![BExpr::AddrOf(Box::new(held.clone()))],
            def_ret: Ty::Void,
            def_params: vec![Ty::ByRef(Box::new(Ty::MVar(0)))],
            targs: vec![inst.clone()],
            def_method: None,
            ty: Ty::Void,
        }));
        if ret != Ty::Void {
            out.push(BStmt::Return(Some(BExpr::CallInst {
                owner: builder_ty.clone(),
                member: "get_Task".into(),
                static_: false,
                is_ctor: false,
                this: Some(Box::new(BExpr::AddrOf(Box::new(bfield)))),
                args: Vec::new(),
                def_ret: if generic {
                    Ty::Inst(
                        Box::new(Ty::Ref(tasks.into(), "Task`1".into())),
                        vec![Ty::Var(0)],
                    )
                } else {
                    Ty::Ref(tasks.into(), "Task".into())
                },
                def_params: Vec::new(),
                targs: Vec::new(),
                def_method: None,
                ty: ret.clone(),
            })));
        } else {
            out.push(BStmt::Return(None));
        }
        BoundMethod { method: mi, locals: vec![inst], body: out }
    }

    /// Put the woven body inside the try the builder's contract needs.
    fn weave_async(&mut self, body: Vec<BStmt>, ctx: &AsyncCtx) -> Vec<BStmt> {
        let cs = "System.Runtime.CompilerServices";
        let _ = cs;
        let top = self.label();
        let set = |v: i64| {
            BStmt::Expr(BExpr::Assign {
                target: Box::new(ctx.state.clone()),
                value: Box::new(BExpr::Int(v)),
                ty: Ty::Int,
            })
        };
        // State 0 is the FIRST await's resume point, not the top of the
        // body: the top is reached by falling through, which is what state
        // -1 does. Putting `top` at index 0 sent every resumption back to
        // the beginning, so the method ran its first half for ever and never
        // completed its task.
        let inner_targets = self.async_resume.clone();
        let mut inner = vec![BStmt::JumpTable {
            on: ctx.state.clone(),
            targets: inner_targets,
        }];
        inner.push(BStmt::Goto(top));
        inner.push(BStmt::Label(top));
        inner.extend(body);

        // The exception path. It must set the state before telling the
        // builder, or a reentrant continuation would run the body again.
        // A slot, not a scoped name: the weave runs after the body's scope
        // has closed, and nothing in the source can refer to this.
        let exc = self.locals.len() as u16;
        self.locals
            .push(Ty::Ref("System".into(), "Exception".into()));
        let set_ex = BExpr::CallInst {
            owner: ctx.builder_ty.clone(),
            member: "SetException".into(),
            static_: false,
            is_ctor: false,
            this: Some(Box::new(BExpr::AddrOf(Box::new(ctx.builder.clone())))),
            args: vec![BExpr::Local {
                slot: exc,
                ty: Ty::Ref("System".into(), "Exception".into()),
            }],
            def_ret: Ty::Void,
            def_params: vec![Ty::Ref("System".into(), "Exception".into())],
            targs: Vec::new(),
            def_method: None,
            ty: Ty::Void,
        };
        let catch = BCatch {
            ty: Ty::Ref("System".into(), "Exception".into()),
            slot: Some(exc),
            filter: None,
            body: vec![
                set(-2),
                BStmt::Expr(set_ex),
                BStmt::Leave(ctx.ret_label),
            ],
        };

        let mut args = Vec::new();
        let mut def_params = Vec::new();
        if let Some(slot) = ctx.result_slot {
            args.push(BExpr::Local { slot, ty: ctx.result.clone() });
            def_params.push(Ty::Var(0));
        }
        let set_result = BExpr::CallInst {
            owner: ctx.builder_ty.clone(),
            member: "SetResult".into(),
            static_: false,
            is_ctor: false,
            this: Some(Box::new(BExpr::AddrOf(Box::new(ctx.builder.clone())))),
            args,
            def_ret: Ty::Void,
            def_params,
            targs: Vec::new(),
            def_method: None,
            ty: Ty::Void,
        };
        vec![
            BStmt::Try {
                body: inner,
                catches: vec![catch],
                finally_: Vec::new(),
            },
            BStmt::Label(ctx.done_label),
            set(-2),
            BStmt::Expr(set_result),
            BStmt::Label(ctx.ret_label),
            BStmt::Return(None),
        ]
    }



    /// One `await`, as the four things it actually is.
    ///
    /// Get an awaiter; if it has not finished, remember where we are, hand
    /// the awaiter the state machine and RETURN; when it calls back, pick the
    /// awaiter up again and carry on; then take the result. The return in the
    /// middle is why every local has to be a field.
    fn weave_await(&mut self, awaited: BExpr, ctx: &AsyncCtx) -> BExpr {
        let aty = awaited.ty();
        let cs = "System.Runtime.CompilerServices";
        let inner = aty.type_args().first().cloned();
        let generic = matches!(aty.definition(), Ty::Ref(_, n) if n.starts_with("Task`"));
        // THE AWAITER COMES FROM THE AWAITED TYPE, and it was assumed to be
        // `TaskAwaiter` for everything that was not a `Task<T>`. That is true
        // of a `Task` and of nothing else: `Task.Yield()` hands back a
        // `YieldAwaitable`, whose awaiter is a nested struct of its own, so
        // the assumption would have called `TaskAwaiter::GetResult` on it.
        let awaiter_ty = if generic {
            Ty::Inst(
                Box::new(Ty::Ref(cs.into(), "TaskAwaiter`1".into())),
                vec![inner.clone().unwrap_or(Ty::Object)],
            )
        } else {
            match &aty {
                Ty::Ref(_, n) if n == "YieldAwaitable" => {
                    Ty::Ref(cs.into(), "YieldAwaitable/YieldAwaiter".into())
                }
                _ => Ty::Ref(cs.into(), "TaskAwaiter".into()),
            }
        };
        let result = if generic {
            inner.clone().unwrap_or(Ty::Object)
        } else {
            Ty::Void
        };
        // Where `GetAwaiter` is declared, and where the awaiter's own members
        // are: both follow from the two types rather than being written down.
        let (await_ns, await_tn) = match &aty {
            Ty::Ref(ns, n) => (ns.clone(), n.clone()),
            _ => ("System.Threading.Tasks".to_string(), "Task".to_string()),
        };
        let (aw_ns, aw_tn) = match &awaiter_ty {
            Ty::Ref(ns, n) => (ns.clone(), n.clone()),
            _ => (cs.to_string(), "TaskAwaiter".to_string()),
        };

        // `e.GetAwaiter()`
        let get_awaiter = if generic {
            BExpr::CallInst {
                owner: aty.clone(),
                member: "GetAwaiter".into(),
                static_: false,
                is_ctor: false,
                this: Some(Box::new(awaited)),
                args: Vec::new(),
                def_ret: Ty::Inst(
                    Box::new(Ty::Ref(cs.into(), "TaskAwaiter`1".into())),
                    vec![Ty::Var(0)],
                ),
                def_params: Vec::new(),
                targs: Vec::new(),
                def_method: None,
                ty: awaiter_ty.clone(),
            }
        } else {
            BExpr::CallRef {
                namespace: await_ns,
                type_name: await_tn,
                member: "GetAwaiter".into(),
                static_: false,
                this: Some(Box::new(awaited)),
                args: Vec::new(),
                param_tys: Vec::new(),
                ty: awaiter_ty.clone(),
            }
        };

        // The awaiter lives in a field, because it has to survive the return.
        let slot_field = self.sm_field(ctx.sm, &format!("<>u__{}", self.async_resume.len() + 1), awaiter_ty.clone());
        let awaiter = BExpr::Field {
            of: Some(Box::new(ctx.this.clone())),
            field: slot_field,
            ty: awaiter_ty.clone(),
        };

        let back = self.label();
        let k = self.async_resume.len() as i64;
        self.async_resume.push(back);

        let member = |me: &mut Self, owner: &Ty, name: &str, def_ret: Ty, ty: Ty| BExpr::CallInst {
            owner: owner.clone(),
            member: name.into(),
            static_: false,
            is_ctor: false,
            this: Some(Box::new(BExpr::AddrOf(Box::new(awaiter.clone())))),
            args: Vec::new(),
            def_ret,
            def_params: Vec::new(),
            targs: Vec::new(),
            def_method: None,
            ty,
        };
        let is_completed = if generic {
            member(self, &awaiter_ty, "get_IsCompleted", Ty::Bool, Ty::Bool)
        } else {
            BExpr::CallRef {
                namespace: aw_ns.clone(),
                type_name: aw_tn.clone(),
                member: "get_IsCompleted".into(),
                static_: false,
                this: Some(Box::new(BExpr::AddrOf(Box::new(awaiter.clone())))),
                args: Vec::new(),
                param_tys: Vec::new(),
                ty: Ty::Bool,
            }
        };

        // `builder.AwaitUnsafeOnCompleted<TAwaiter, TStateMachine>(ref a, ref this)`
        let sm_ty = self.disp_ty(ctx.sm);
        let hook = BExpr::CallInst {
            owner: ctx.builder_ty.clone(),
            member: "AwaitUnsafeOnCompleted".into(),
            static_: false,
            is_ctor: false,
            this: Some(Box::new(BExpr::AddrOf(Box::new(ctx.builder.clone())))),
            args: vec![
                BExpr::AddrOf(Box::new(awaiter.clone())),
                BExpr::AddrOf(Box::new(ctx.this.clone())),
            ],
            def_ret: Ty::Void,
            def_params: vec![
                Ty::ByRef(Box::new(Ty::MVar(0))),
                Ty::ByRef(Box::new(Ty::MVar(1))),
            ],
            targs: vec![awaiter_ty.clone(), sm_ty],
            def_method: None,
            ty: Ty::Void,
        };

        let set_state = |v: i64, st: &BExpr| {
            BStmt::Expr(BExpr::Assign {
                target: Box::new(st.clone()),
                value: Box::new(BExpr::Int(v)),
                ty: Ty::Int,
            })
        };
        // The statements go in front of the expression this returns, which is
        // what `pending` is for.
        self.pending_stmts.push(BStmt::Expr(BExpr::Assign {
            target: Box::new(awaiter.clone()),
            value: Box::new(get_awaiter),
            ty: awaiter_ty.clone(),
        }));
        self.pending_stmts.push(BStmt::If {
            cond: BExpr::Unary {
                op: "!".into(),
                of: Box::new(is_completed),
                ty: Ty::Bool,
            },
            then: vec![
                set_state(k, &ctx.state),
                BStmt::Expr(hook),
                BStmt::Leave(ctx.ret_label),
            ],
            other: Vec::new(),
        });
        self.pending_stmts.push(BStmt::Label(back));
        self.pending_stmts.push(set_state(-1, &ctx.state));

        // `awaiter.GetResult()`
        if generic {
            member(self, &awaiter_ty, "GetResult", Ty::Var(0), result)
        } else {
            BExpr::CallRef {
                namespace: aw_ns,
                type_name: aw_tn,
                member: "GetResult".into(),
                static_: false,
                this: Some(Box::new(BExpr::AddrOf(Box::new(awaiter)))),
                args: Vec::new(),
                param_tys: Vec::new(),
                ty: Ty::Void,
            }
        }
    }

    /// A field of a state machine, created once per name.
    fn sm_field(&mut self, sm: usize, name: &str, ty: Ty) -> usize {
        if let Some(f) = self.types[sm]
            .fields
            .iter()
            .copied()
            .find(|f| self.fields[*f].name == name)
        {
            return f;
        }
        let f = self.fields.len();
        self.fields.push(FieldSym {
            name: name.to_string(),
            owner: sm,
            static_: false,
            ty,
            token: 0,
            init: None,
        });
        self.types[sm].fields.push(f);
        f
    }

    // ----------------------------------------------------------- iterators --

    /// Turn an iterator method into a state machine class, and replace its
    /// body with one that hands out an instance.
    ///
    /// A `yield` is a RESUMPTION point: the method returns and later carries
    /// on at the next statement with every local still in place. Nothing in
    /// a statement tree expresses that, which is why the body becomes a
    /// `MoveNext` with a jump table at the top and every local moved into a
    /// field - a field survives a return and a stack slot does not.
    fn bind_iterator(&mut self, mi: usize, elem: Ty) -> BoundMethod {
        let ret = self.methods[mi].ret.clone();
        let owner = self.methods[mi].owner;
        let is_enumerable = matches!(
            ret.definition(),
            Ty::Ref(_, n) if n.starts_with("IEnumerable")
        );
        let params = self.methods[mi].params.clone();
        let was_static = self.methods[mi].static_;
        let body = self.methods[mi].body.clone().unwrap_or_default();

        let g = "System.Collections.Generic";
        let ienum_t = Ty::Inst(
            Box::new(Ty::Ref(g.into(), "IEnumerator`1".into())),
            vec![elem.clone()],
        );
        let ienumerable_t = Ty::Inst(
            Box::new(Ty::Ref(g.into(), "IEnumerable`1".into())),
            vec![elem.clone()],
        );
        let ienum = Ty::Ref("System.Collections".into(), "IEnumerator".into());
        let ienumerable = Ty::Ref("System.Collections".into(), "IEnumerable".into());
        let idisp = Ty::Ref("System".into(), "IDisposable".into());

        // ---- the state machine type ----
        let sm = self.types.len();
        let tparams = self.types[owner].type_params.clone();
        self.types.push(TypeSym {
            namespace: self.types[owner].namespace.clone(),
            name: format!("<{}>d__{sm}", self.methods[mi].name),
            type_params: tparams.clone(),
            outer: Some(owner),
            interfaces: vec![
                ienum_t.clone(),
                ienum.clone(),
                idisp.clone(),
                ienumerable_t.clone(),
                ienumerable.clone(),
            ],
            base: None,
            kind: TypeKind::Class,
            methods: Vec::new(),
            fields: Vec::new(),
            token: 0,
        });
        let inst = if tparams.is_empty() {
            Ty::Def(sm)
        } else {
            Ty::Inst(Box::new(Ty::Def(sm)), (0..tparams.len()).map(Ty::Var).collect())
        };

        let mut field = |me: &mut Self, name: &str, ty: Ty| -> usize {
            let f = me.fields.len();
            me.fields.push(FieldSym {
                name: name.to_string(),
                owner: sm,
                static_: false,
                ty,
                token: 0,
                init: None,
            });
            me.types[sm].fields.push(f);
            f
        };
        let f_state = field(self, "<>1__state", Ty::Int);
        let f_current = field(self, "<>2__current", elem.clone());
        let f_params: Vec<usize> = params
            .iter()
            .map(|(n, t)| field(self, n, t.clone()))
            .collect();
        let f_this = if was_static {
            None
        } else {
            Some(field(self, OUTER_THIS, self.self_ty()))
        };

        let this_sm = BExpr::This(inst.clone());
        let fld = |f: usize, ty: Ty| BExpr::Field {
            of: Some(Box::new(this_sm.clone())),
            field: f,
            ty,
        };
        let state = fld(f_state, Ty::Int);
        let current = fld(f_current, elem.clone());

        // ---- the constructor ----
        let ctor = self.add_sm_method(sm, ".ctor", Ty::Void, Vec::new(), false, true);
        self.prebound.push(BoundMethod {
            method: ctor,
            locals: Vec::new(),
            body: Vec::new(),
        });

        // ---- MoveNext, whose body is the original one, woven ----
        let move_next = self.add_sm_method(sm, "MoveNext", Ty::Bool, Vec::new(), true, false);
        self.methods[move_next].body = Some(body);
        self.methods[move_next].move_next = Some(sm);
        self.methods[move_next].generated = false;

        // ---- get_Current, twice: the interface wants both ----
        //
        // Two methods with ONE name and different return types. C# cannot
        // write that and IL can, and the runtime matches an interface member
        // by name AND signature - so both are implicit implementations and
        // neither needs a MethodImpl row.
        let cur_t = self.add_sm_method(sm, "get_Current", elem.clone(), Vec::new(), true, false);
        self.prebound.push(BoundMethod {
            method: cur_t,
            locals: Vec::new(),
            body: vec![BStmt::Return(Some(current.clone()))],
        });
        let cur_o = self.add_sm_method(sm, "get_Current", Ty::Object, Vec::new(), true, false);
        self.prebound.push(BoundMethod {
            method: cur_o,
            locals: Vec::new(),
            body: vec![BStmt::Return(Some(BExpr::Convert {
                of: Box::new(current.clone()),
                from: elem.clone(),
                to: Ty::Object,
            }))],
        });

        // ---- Dispose and Reset ----
        let dispose = self.add_sm_method(sm, "Dispose", Ty::Void, Vec::new(), true, false);
        self.prebound.push(BoundMethod {
            method: dispose,
            locals: Vec::new(),
            body: vec![
                BStmt::Expr(BExpr::Assign {
                    target: Box::new(state.clone()),
                    value: Box::new(BExpr::Int(-1)),
                    ty: Ty::Int,
                }),
                BStmt::Return(None),
            ],
        });
        let reset = self.add_sm_method(sm, "Reset", Ty::Void, Vec::new(), true, false);
        self.prebound.push(BoundMethod {
            method: reset,
            locals: Vec::new(),
            body: vec![BStmt::Throw(Some(BExpr::NewRef {
                namespace: "System".into(),
                type_name: "NotSupportedException".into(),
                args: Vec::new(),
                param_tys: Vec::new(),
                ty: Ty::Ref("System".into(), "NotSupportedException".into()),
            }))],
        });

        // ---- GetEnumerator, also twice ----
        //
        // The first call hands back the instance the method returned; a
        // second iteration gets a fresh one with the arguments copied, which
        // is what makes `foreach` over the same sequence twice work.
        for (name, as_ty) in [
            ("GetEnumerator", ienum_t.clone()),
            ("GetEnumerator", ienum.clone()),
        ] {
            let m = self.add_sm_method(sm, name, as_ty.clone(), Vec::new(), true, false);
            let fresh = self.locals_for_fresh(sm, ctor, &inst, f_state, &f_params, f_this);
            let mut stmts = vec![BStmt::If {
                cond: BExpr::Binary {
                    op: "==".into(),
                    l: Box::new(state.clone()),
                    r: Box::new(BExpr::Int(-2)),
                    ty: Ty::Bool,
                },
                then: vec![
                    BStmt::Expr(BExpr::Assign {
                        target: Box::new(state.clone()),
                        value: Box::new(BExpr::Int(0)),
                        ty: Ty::Int,
                    }),
                    BStmt::Return(Some(BExpr::Convert {
                        of: Box::new(this_sm.clone()),
                        from: inst.clone(),
                        to: as_ty.clone(),
                    })),
                ],
                other: Vec::new(),
            }];
            stmts.extend(fresh.1);
            stmts.push(BStmt::Return(Some(BExpr::Convert {
                of: Box::new(BExpr::Local { slot: 0, ty: inst.clone() }),
                from: inst.clone(),
                to: as_ty,
            })));
            self.prebound.push(BoundMethod {
                method: m,
                locals: fresh.0,
                body: stmts,
            });
        }

        // ---- the original method: make one and hand it out ----
        let start = if is_enumerable { -2 } else { 0 };
        let mut locals = vec![inst.clone()];
        let held = BExpr::Local { slot: 0, ty: inst.clone() };
        let make = self.new_of(sm, ctor, &inst);
        let mut out = vec![BStmt::Store { slot: 0, value: make }];
        out.push(BStmt::Expr(BExpr::Assign {
            target: Box::new(BExpr::Field {
                of: Some(Box::new(held.clone())),
                field: f_state,
                ty: Ty::Int,
            }),
            value: Box::new(BExpr::Int(start)),
            ty: Ty::Int,
        }));
        let base = if was_static { 0u16 } else { 1 };
        for (i, (_, ty)) in params.iter().enumerate() {
            out.push(BStmt::Expr(BExpr::Assign {
                target: Box::new(BExpr::Field {
                    of: Some(Box::new(held.clone())),
                    field: f_params[i],
                    ty: ty.clone(),
                }),
                value: Box::new(BExpr::Param { slot: base + i as u16, ty: ty.clone() }),
                ty: ty.clone(),
            }));
        }
        if let Some(ft) = f_this {
            let oty = self.fields[ft].ty.clone();
            out.push(BStmt::Expr(BExpr::Assign {
                target: Box::new(BExpr::Field {
                    of: Some(Box::new(held.clone())),
                    field: ft,
                    ty: oty.clone(),
                }),
                value: Box::new(BExpr::This(oty.clone())),
                ty: oty,
            }));
        }
        out.push(BStmt::Return(Some(BExpr::Convert {
            of: Box::new(held),
            from: inst.clone(),
            to: ret,
        })));
        locals.truncate(1);
        BoundMethod { method: mi, locals, body: out }
    }

    /// One member of a state machine class.
    fn add_sm_method(
        &mut self,
        sm: usize,
        name: &str,
        ret: Ty,
        params: Vec<(String, Ty)>,
        virtual_: bool,
        is_ctor: bool,
    ) -> usize {
        let mi = self.methods.len();
        self.methods.push(MethodSym {
            name: name.to_string(),
            type_params: Vec::new(),
            owner: sm,
            static_: false,
            ret,
            params,
            body: Some(Vec::new()),
            iterator: None,
            move_next: None,
            is_async: false,
            async_of: None,
            generated: true,
            runtime: false,
            virtual_,
            newslot: virtual_,
            final_: virtual_,
            is_ctor,
            token: 0,
        });
        self.types[sm].methods.push(mi);
        mi
    }

    fn new_of(&mut self, sm: usize, ctor: usize, inst: &Ty) -> BExpr {
        if self.types[sm].type_params.is_empty() {
            BExpr::New { method: ctor, args: Vec::new(), ty: inst.clone() }
        } else {
            BExpr::CallInst {
                owner: inst.clone(),
                member: ".ctor".into(),
                static_: false,
                is_ctor: true,
                this: None,
                args: Vec::new(),
                def_ret: Ty::Void,
                def_params: Vec::new(),
                targs: Vec::new(),
                def_method: Some(ctor),
                ty: inst.clone(),
            }
        }
    }

    /// The statements a second iteration needs: a new instance with the
    /// arguments copied over.
    fn locals_for_fresh(
        &mut self,
        sm: usize,
        ctor: usize,
        inst: &Ty,
        f_state: usize,
        f_params: &[usize],
        f_this: Option<usize>,
    ) -> (Vec<Ty>, Vec<BStmt>) {
        let held = BExpr::Local { slot: 0, ty: inst.clone() };
        let old = BExpr::This(inst.clone());
        let make = self.new_of(sm, ctor, inst);
        let mut out = vec![
            BStmt::Store { slot: 0, value: make },
            BStmt::Expr(BExpr::Assign {
                target: Box::new(BExpr::Field {
                    of: Some(Box::new(held.clone())),
                    field: f_state,
                    ty: Ty::Int,
                }),
                value: Box::new(BExpr::Int(0)),
                ty: Ty::Int,
            }),
        ];
        for f in f_params.iter().chain(f_this.iter()) {
            let ty = self.fields[*f].ty.clone();
            out.push(BStmt::Expr(BExpr::Assign {
                target: Box::new(BExpr::Field {
                    of: Some(Box::new(held.clone())),
                    field: *f,
                    ty: ty.clone(),
                }),
                value: Box::new(BExpr::Field {
                    of: Some(Box::new(old.clone())),
                    field: *f,
                    ty: ty.clone(),
                }),
                ty,
            }));
        }
        (vec![inst.clone()], out)
    }

    /// Replace every `yield` with "save, return, and a place to come back
    /// to", and put the jump table that comes back in front of the body.
    fn weave(&mut self, body: Vec<BStmt>, ctx: &IterCtx) -> Vec<BStmt> {
        let mut resume = Vec::new();
        let woven = self.weave_in(body, ctx, &mut resume);
        let top = self.label();
        let set = |v: i64| {
            BStmt::Expr(BExpr::Assign {
                target: Box::new(ctx.state.clone()),
                value: Box::new(BExpr::Int(v)),
                ty: Ty::Int,
            })
        };
        let mut targets = vec![top];
        targets.extend(resume);
        let mut out = vec![BStmt::JumpTable { on: ctx.state.clone(), targets }];
        // A state the table does not cover falls through to here, which is
        // every finished or running machine.
        out.push(BStmt::Return(Some(BExpr::Bool(false))));
        out.push(BStmt::Label(top));
        out.push(set(-1));
        out.extend(woven);
        out.push(set(-1));
        out.push(BStmt::Return(Some(BExpr::Bool(false))));
        out
    }

    fn weave_in(
        &mut self,
        body: Vec<BStmt>,
        ctx: &IterCtx,
        resume: &mut Vec<usize>,
    ) -> Vec<BStmt> {
        let set = |v: i64| {
            BStmt::Expr(BExpr::Assign {
                target: Box::new(ctx.state.clone()),
                value: Box::new(BExpr::Int(v)),
                ty: Ty::Int,
            })
        };
        let mut out = Vec::new();
        for st in body {
            match st {
                BStmt::YieldReturn(e) => {
                    let back = self.label();
                    let k = resume.len() as i64 + 1;
                    resume.push(back);
                    out.push(BStmt::Expr(BExpr::Assign {
                        target: Box::new(ctx.current.clone()),
                        value: Box::new(e),
                        ty: ctx.elem.clone(),
                    }));
                    out.push(set(k));
                    out.push(BStmt::Return(Some(BExpr::Bool(true))));
                    out.push(BStmt::Label(back));
                    out.push(set(-1));
                }
                BStmt::YieldBreak => {
                    out.push(set(-1));
                    out.push(BStmt::Return(Some(BExpr::Bool(false))));
                }
                BStmt::Block(v) => out.push(BStmt::Block(self.weave_in(v, ctx, resume))),
                BStmt::Breakable(v) => {
                    out.push(BStmt::Breakable(self.weave_in(v, ctx, resume)))
                }
                BStmt::If { cond, then, other } => out.push(BStmt::If {
                    cond,
                    then: self.weave_in(then, ctx, resume),
                    other: self.weave_in(other, ctx, resume),
                }),
                BStmt::While { cond, body } => out.push(BStmt::While {
                    cond,
                    body: self.weave_in(body, ctx, resume),
                }),
                BStmt::For { cond, step, body } => out.push(BStmt::For {
                    cond,
                    step: self.weave_in(step, ctx, resume),
                    body: self.weave_in(body, ctx, resume),
                }),
                BStmt::Try { body, catches, finally_ } => {
                    // A `yield` inside a protected region would need a branch
                    // INTO the try, which IL forbids outright. Refused by
                    // name rather than emitted as something that cannot run.
                    if has_yield(&body)
                        || catches.iter().any(|c| has_yield(&c.body))
                        || has_yield(&finally_)
                    {
                        self.err(
                            "yield inside try, using, lock or foreach: a state machine \
                             cannot resume into a protected region"
                                .into(),
                        );
                    }
                    out.push(BStmt::Try { body, catches, finally_ });
                }
                other => out.push(other),
            }
        }
        out
    }

    fn methods_ret(&self) -> Ty {
        self.methods[self.current_method].ret.clone()
    }

    /// Put a value in a target, which is a slot or a display class field.
    fn store(&mut self, target: BExpr, value: BExpr) -> BStmt {
        match target {
            BExpr::Local { slot, .. } => BStmt::Store { slot, value },
            other => {
                let ty = other.ty();
                BStmt::Expr(BExpr::Assign {
                    target: Box::new(other),
                    value: Box::new(value),
                    ty,
                })
            }
        }
    }

    /// An expression evaluated for its effect.
    ///
    /// A value left on the stack makes the method invalid, and so does a
    /// `pop` with nothing under it. An assignment to a local or a field is
    /// the second case: it stores and leaves nothing. The statement arm knew
    /// this and the `for` step did not, which is why it is one function now -
    /// `for (..; i = i + 1)` emitted a `pop` on an empty stack and every such
    /// loop was an invalid program.
    fn discard(&mut self, e: BExpr) -> BStmt {
        match (&e, e.ty()) {
            (BExpr::Assign { .. }, _) => BStmt::Expr(e),
            (_, Ty::Void) => BStmt::Expr(e),
            _ => BStmt::Pop(e),
        }
    }

    fn label(&mut self) -> usize {
        self.labels += 1;
        self.labels
    }

    /// The braces after a `new`: an object initialiser or a collection one.
    ///
    /// `new List<int> { 3, 4 }` is `t = new List<int>(); t.Add(3); t.Add(4);
    /// t`, and `new P { A = 3 }` is `t = new P(); t.A = 3; t` - one lowering
    /// with two spellings, told apart by whether the item is an assignment.
    /// Both go through a temporary nobody can name, because the object has to
    /// be named three times and the source names it none.
    ///
    /// DROPPING THE BRACES WAS G-53. The binder read them, had nowhere to put
    /// the calls, and bound the `new` alone: `new List<int> { 3, 4 }` built an
    /// empty list, `l[0]` threw ArgumentOutOfRangeException at run time, and
    /// the compiler had accepted the program. A refusal would have cost a
    /// workaround; this cost a wrong answer that ran.
    ///
    /// A nested initialiser - `new D { { 1, 2 } }`, a dictionary - arrives
    /// FLATTENED by the parser, which says it reads them pairwise. Nothing
    /// here does, so such a list becomes single-argument `Add` calls and
    /// fails to find a method rather than guessing: a dictionary literal is
    /// its own piece of work and this says so instead of half-doing it.
    fn with_initialisers(&mut self, made: BExpr, init: &[Expr]) -> BExpr {
        let ty = made.ty();
        let slot = self.temp("init", ty.clone());
        let place = BExpr::Local { slot, ty: ty.clone() };
        let mut before = vec![BStmt::Store { slot, value: made }];
        for item in init {
            match item {
                // AN OBJECT INITIALISER: `A = 3` sets a member of the object
                // just made, so the target is bound against it rather than
                // looked up as a name in this scope - `A` means `t.A` here
                // and nothing else.
                Expr::Assign { op, target, value } if op == "=" => {
                    let name = match &**target {
                        Expr::Name(n) => n.clone(),
                        other => {
                            let _ = other;
                            self.err(
                                "an object initialiser sets a member by name".into(),
                            );
                            continue;
                        }
                    };
                    let v = self.expr(value);
                    match self.member_of(&place, &name, v) {
                        // An assignment leaves nothing on the stack.
                        Some(st) => before.push(BStmt::Expr(st)),
                        None => self.err(format!(
                            "{} has no member `{name}` to initialise",
                            ty.name()
                        )),
                    }
                }
                // A COLLECTION INITIALISER: every other item is an element,
                // and an element is an `Add` call. That is the language's own
                // rule - the braces mean `Add` whatever the type is - so a
                // type without one is refused by name here.
                other => {
                    let v = self.expr(other);
                    match self.add_call(&place, v) {
                        // `List<T>.Add` returns void and `HashSet<T>.Add`
                        // returns bool, so which of the two this is has to be
                        // asked rather than assumed.
                        Some(call) => {
                            let leaves = call.ty() != Ty::Void;
                            before.push(if leaves {
                                BStmt::Pop(call)
                            } else {
                                BStmt::Expr(call)
                            });
                        }
                        None => self.err(format!(
                            "{} has no `Add` method taking one argument, so it cannot be built from a collection initialiser",
                            ty.name()
                        )),
                    }
                }
            }
        }
        BExpr::Seq { before, value: Box::new(place), ty }
    }

    /// `t.Add(v)`, on whatever kind of type `t` is.
    fn add_call(&mut self, place: &BExpr, v: BExpr) -> Option<BExpr> {
        let ty = place.ty();
        match &ty {
            Ty::Inst(..) => self.inst_member(&ty, Some(place.clone()), "Add", vec![v]),
            Ty::Def(i) => {
                let m = *self.types[*i]
                    .methods
                    .iter()
                    .find(|m| self.methods[**m].name == "Add" && self.methods[**m].params.len() == 1)?;
                let want = self.methods[m].params[0].1.clone();
                let arg = self.coerce(v, &want);
                let ret = self.methods[m].ret.clone();
                Some(BExpr::CallDef {
                    method: m,
                    this: Some(Box::new(place.clone())),
                    args: vec![arg],
                    ty: ret,
                })
            }
            _ => None,
        }
    }

    /// `t.Name = v`, for an object initialiser.
    fn member_of(&mut self, place: &BExpr, name: &str, v: BExpr) -> Option<BExpr> {
        let ty = place.ty();
        let Ty::Def(i) = &ty else { return None };
        let f = *self.types[*i].fields.iter().find(|f| self.fields[**f].name == name)?;
        let fty = self.fields[f].ty.clone();
        let value = self.coerce(v, &fty);
        Some(BExpr::Assign {
            target: Box::new(BExpr::Field {
                of: Some(Box::new(place.clone())),
                field: f,
                ty: fty.clone(),
            }),
            value: Box::new(value),
            ty: fty,
        })
    }

    /// Bind a `new T(args)`, without its initialiser braces.
    ///
    /// Lifted out of the expression match so that `with_initialisers` has
    /// something to wrap: every `return` in here used to return from the
    /// whole of `expr`, which is why the braces had nowhere to go.
    fn new_object(&mut self, ty: &TypeRef, args: &[Arg]) -> BExpr {
            let t = self.resolve(ty);
            let bound: Vec<BExpr> = args.iter().map(|a| self.expr(&a.value)).collect();
            if let Ty::Inst(..) = &t {
                match self.inst_member(&t, None, ".ctor", bound.clone()) {
                    Some(c) => return c,
                    None => {
                        self.err(format!(
                            "new {}: no constructor takes {} argument{}",
                            t.name(),
                            bound.len(),
                            if bound.len() == 1 { "" } else { "s" }
                        ));
                        return BExpr::Null;
                    }
                }
            }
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
            } else if let Ty::Object = &t {
                if bound.is_empty() {
                    return BExpr::NewRef {
                        namespace: "System".into(),
                        type_name: "Object".into(),
                        args: Vec::new(),
                        param_tys: Vec::new(),
                        ty: Ty::Object,
                    };
                }
                self.err("new object takes no arguments".into());
            } else if let Ty::Ref(ns, tn) = &t {
                let row = PROVIDED.iter().find(|(n, t2, m, _, _, ps)| {
                    *n == ns && *t2 == tn && *m == ".ctor" && ps.len() == bound.len()
                });
                match row {
                    Some(row) => {
                        let want = row.5.to_vec();
                        let args = bound
                            .into_iter()
                            .zip(want.clone())
                            .map(|(a, w)| self.coerce(a, &w))
                            .collect();
                        return BExpr::NewRef {
                            namespace: ns.clone(),
                            type_name: tn.clone(),
                            args,
                            param_tys: want,
                            ty: t.clone(),
                        };
                    }
                    None => self.err(format!(
                        "new {}: no constructor taking {} argument{} is in the provided table",
                        t.name(),
                        bound.len(),
                        if bound.len() == 1 { "" } else { "s" }
                    )),
                }
            } else {
                self.err(format!("new {} is not a type this compiler constructs", t.name()));
            }
            BExpr::Null
    }

    /// `xs.Sum()` as what it actually is: `Enumerable.Sum(xs)`.
    ///
    /// An extension method is not a member of its receiver. It is a STATIC
    /// method of another type, brought into scope by a `using`, called with
    /// the receiver as its first argument - so this builds an ordinary static
    /// call and there is no new instruction, no new call shape and nothing in
    /// the emitter to change. `using System.Linq;` has to be there: without
    /// it the name is not in scope and C# says so, and accepting it anyway
    /// would compile a program csc refuses.
    fn linq_call(&mut self, recv: &BExpr, name: &str, extra: Vec<BExpr>) -> Option<BExpr> {
        if !self.opens.iter().any(|o| o == LINQ_NS) {
            return None;
        }
        let rty = recv.ty();
        let elem = sequence_elem(&rty)?;
        let Some((targs, def_ret, def_params)) = linq_method(name, &elem, extra.len()) else {
            if linq_selector(name, extra.len()) {
                self.err(format!(
                    "Enumerable.{name} takes a selector, and inferring its result type from \
                     the lambda's body is not implemented: write the loop, or use a form \
                     that takes a predicate"
                ));
            }
            return None;
        };
        // The receiver goes to the first parameter, which is the one the
        // `this` modifier is on, and a sequence of the right element type
        // reaches it without a conversion of its own.
        let want: Vec<Ty> = def_params.iter().map(|p| subst(p, &[], &targs)).collect();
        let mut args = vec![self.coerce(recv.clone(), &want[0])];
        for (a, w) in extra.into_iter().zip(want.iter().skip(1)) {
            let c = self.coerce(a, w);
            args.push(c);
        }
        let ty = subst(&def_ret, &[], &targs);
        Some(BExpr::CallInst {
            owner: Ty::Ref(LINQ_NS.into(), LINQ_TY.into()),
            member: name.to_string(),
            static_: true,
            is_ctor: false,
            this: None,
            args,
            def_ret,
            def_params,
            targs,
            def_method: None,
            ty,
        })
    }

    /// Whether the name would have been a LINQ method had the namespace been
    /// open, which is the whole of what the reader needs to know.
    fn linq_needs_using(&self, recv: &Ty, name: &str, extra: usize) -> Option<String> {
        if self.opens.iter().any(|o| o == LINQ_NS) {
            return None;
        }
        let elem = sequence_elem(recv)?;
        linq_method(name, &elem, extra)?;
        Some(format!(
            "{}.{name}: `Enumerable.{name}` is an extension method, and `using System.Linq;` is not in this file",
            self.show(recv)
        ))
    }

    /// The written arguments a LINQ method wants, so a lambda among them has
    /// a delegate type before it is bound.
    fn linq_wanted(&mut self, recv: &Ty, name: &str, argc: usize) -> Option<Vec<Ty>> {
        if !self.opens.iter().any(|o| o == LINQ_NS) {
            return None;
        }
        let elem = sequence_elem(recv)?;
        let (targs, _, def_params) = linq_method(name, &elem, argc)?;
        Some(
            def_params
                .iter()
                .skip(1)
                .map(|p| subst(p, &[], &targs))
                .collect(),
        )
    }

    /// A local nothing in the source can name, for a lowering that needs one.
    fn temp(&mut self, what: &str, ty: Ty) -> u16 {
        self.temps += 1;
        let name = format!("<{what}>{}", self.temps);
        self.declare_local(&name, ty)
    }

    /// Insert a conversion where one is needed, or complain where none works.
    fn coerce(&mut self, e: BExpr, to: &Ty) -> BExpr {
        let from = e.ty();
        if &from == to || *to == Ty::Void {
            return e;
        }
        if self.can_assign(&from, to) {
            return BExpr::Convert { of: Box::new(e), from, to: to.clone() };
        }
        self.err(format!("cannot convert {} to {}", self.show(&from), self.show(to)));
        e
    }

    fn lookup(&self, name: &str) -> Option<BExpr> {
        // Innermost scope outwards, and at each level a captured name and a
        // slot are equally near - so they are checked together.
        for d in (0..self.scope.len()).rev() {
            if let Some((slot, ty)) = self.scope[d].get(name) {
                return Some(BExpr::Local { slot: *slot, ty: ty.clone() });
            }
            if let Some(f) = self.captured.get(d).and_then(|c| c.get(name)).copied() {
                let disp = self.scope_disp[d]
                    .clone()
                    .expect("a capture made the display class");
                let ty = self.fields[f].ty.clone();
                return Some(BExpr::Field {
                    of: Some(Box::new(disp.at)),
                    field: f,
                    ty,
                });
            }
        }
        if let Some((slot, ty)) = self.params.get(name) {
            return Some(BExpr::Param { slot: *slot, ty: ty.clone() });
        }
        // A name captured into one of the open scopes' display classes, or,
        // inside a lifted method, one reached by walking out through them.
        if let Some(e) = self.in_chain(name) {
            return Some(e);
        }
        // A field of the enclosing type OR OF A TYPE IT DERIVES FROM. An
        // inherited field is reached by its bare name inside a derived
        // method, and searching only the method's own type reported it as
        // undeclared.
        if let Some(f) = self.field_in(self.current_type, name) {
            let fs = &self.fields[f];
            let of = if fs.static_ {
                None
            } else {
                Some(Box::new(BExpr::This(Ty::Def(self.current_type))))
            };
            return Some(BExpr::Field { of, field: f, ty: fs.ty.clone() });
        }
        // A property of the enclosing type, written without `this.`. Its
        // backing field is named `<P>k__BackingField`, so a search for the
        // field alone never found it and the name read as undeclared.
        let getter = format!("get_{name}");
        for m in &self.methods_in(self.current_type, &getter) {
            if self.methods[*m].params.is_empty() {
                let ms = &self.methods[*m];
                let this = if ms.static_ {
                    None
                } else {
                    Some(Box::new(BExpr::This(Ty::Def(self.current_type))))
                };
                return Some(BExpr::CallDef {
                    method: *m,
                    this,
                    args: Vec::new(),
                    ty: ms.ret.clone(),
                });
            }
        }
        // Inside a LIFTED method the enclosing type is somewhere else
        // entirely: the method belongs to the display class, and `n` in
        // `x => x + n` is a field of the class the lambda was written in,
        // reached through the captured `this`.
        if let Some((oi, targs)) = self.outer_type() {
            for f in &self.types[oi].fields {
                if self.fields[*f].name == name {
                    let fs = &self.fields[*f];
                    let ty = subst(&fs.ty, &targs, &[]);
                    let of = if fs.static_ {
                        None
                    } else {
                        Some(Box::new(self.this_expr()))
                    };
                    return Some(BExpr::Field { of, field: *f, ty });
                }
            }
            for m in &self.types[oi].methods {
                if self.methods[*m].name == getter && self.methods[*m].params.is_empty() {
                    let ms = &self.methods[*m];
                    let this = if ms.static_ {
                        None
                    } else {
                        Some(Box::new(self.this_expr()))
                    };
                    return Some(BExpr::CallDef {
                        method: *m,
                        this,
                        args: Vec::new(),
                        ty: subst(&ms.ret, &targs, &[]),
                    });
                }
            }
        }
        None
    }

    /// The type a lifted method's lambda was written in, with that type's
    /// own arguments - or nothing, when this is an ordinary method.
    fn outer_type(&self) -> Option<(usize, Vec<Ty>)> {
        if let Some(e) = self.in_chain(OUTER_THIS) {
            let outer = e.ty();
            if let Ty::Def(oi) = outer.definition() {
                return Some((*oi, outer.type_args().to_vec()));
            }
        }
        // A static method's lambda or state machine captured no `this`, and
        // its own type's statics are still in scope.
        let d = self.in_display?;
        let oi = self.types[d].outer?;
        let n = self.types[oi].type_params.len();
        Some((oi, (0..n).map(Ty::Var).collect()))
    }

    /// The setter a property assignment needs, where the target is one.
    ///
    /// Without this an auto-property on the left of `=` bound to its GETTER
    /// and the emitter popped the value: `r.Name = "x"` compiled, ran, and
    /// did nothing.
    fn property_setter(&mut self, target: &Expr) -> Option<(usize, Option<BExpr>)> {
        match target {
            Expr::Name(n) => {
                if self.lookup_field_or_local(n) {
                    return None;
                }
                let set = format!("set_{n}");
                let m = *self.types[self.current_type]
                    .methods
                    .iter()
                    .find(|m| self.methods[**m].name == set && self.methods[**m].params.len() == 1)?;
                let this = if self.methods[m].static_ {
                    None
                } else {
                    Some(BExpr::This(Ty::Def(self.current_type)))
                };
                Some((m, this))
            }
            Expr::Member { of, name } => {
                // `T.P = v` on a declared type, and `x.P = v` on a value.
                let set = format!("set_{name}");
                if let Expr::Name(qual) = &**of {
                    if self.lookup(qual).is_none() {
                        if let Some(ti) = self.types.iter().position(|t| &t.name == qual) {
                            let m = *self.types[ti].methods.iter().find(|m| {
                                self.methods[**m].name == set && self.methods[**m].params.len() == 1
                            })?;
                            return Some((m, None));
                        }
                        return None;
                    }
                }
                let base = self.expr(of);
                let Ty::Def(ti) = base.ty() else { return None };
                let m = *self.types[ti]
                    .methods
                    .iter()
                    .find(|m| self.methods[**m].name == set && self.methods[**m].params.len() == 1)?;
                Some((m, Some(base)))
            }
            _ => None,
        }
    }

    /// Whether a bare name is a local, a parameter or a field - the things a
    /// property lookup must not shadow.
    fn lookup_field_or_local(&self, name: &str) -> bool {
        if self.scope.iter().any(|s| s.contains_key(name)) || self.params.contains_key(name) {
            return true;
        }
        self.field_in(self.current_type, name).is_some()
    }

    /// Bind an expression where the type it must produce is known.
    ///
    /// Two things in C# have no type of their own and take one from their
    /// context: a lambda and a method group. `x => x + 1` says nothing about
    /// what `x` is, and `Add` alone is not a value. Everything else ignores
    /// the target.
    fn expr_at(&mut self, e: &Expr, want: Option<&Ty>) -> BExpr {
        let Some(w) = want else { return self.expr(e) };
        if invoke_shape(w, &self.types, &self.methods).is_some() {
            match e {
                Expr::Lambda { params, body } => {
                    let w = w.clone();
                    return self.lift_lambda(params, body, &w);
                }
                Expr::Name(_) | Expr::Member { .. } => {
                    let w = w.clone();
                    if let Some(d) = self.method_group(e, &w) {
                        return d;
                    }
                }
                _ => {}
            }
        }
        self.expr(e)
    }

    /// A method named where a delegate is wanted: `Func<int,int> f = Twice;`
    fn method_group(&mut self, e: &Expr, want: &Ty) -> Option<BExpr> {
        let (_, ptys) = invoke_shape(want, &self.types, &self.methods)?;
        let (owner, name, qualified) = match e {
            Expr::Name(n) => (self.current_type, n.clone(), false),
            Expr::Member { of, name } => {
                let Expr::Name(qual) = &**of else { return None };
                if self.lookup(qual).is_some() {
                    return None;
                }
                let ti = self.types.iter().position(|t| &t.name == qual)?;
                (ti, name.clone(), true)
            }
            _ => return None,
        };
        let m = *self.types[owner].methods.iter().find(|m| {
            self.methods[**m].name == name
                && self.methods[**m].params.len() == ptys.len()
                && self.methods[**m]
                    .params
                    .iter()
                    .zip(&ptys)
                    .all(|((_, p), w)| p == w)
        })?;
        let this = if self.methods[m].static_ {
            None
        } else if qualified {
            return None;
        } else {
            Some(Box::new(self.this_expr()))
        };
        Some(BExpr::MakeDelegate { delegate: want.clone(), method: m, this })
    }

    /// Lift a lambda into a method and make a delegate out of it.
    fn lift_lambda(&mut self, params: &[Param], body: &LambdaBody, want: &Ty) -> BExpr {
        let Some((ret, ptys)) = invoke_shape(want, &self.types, &self.methods) else {
            self.err(format!("{} is not a delegate", want.name()));
            return BExpr::Null;
        };
        if params.len() != ptys.len() {
            self.err(format!(
                "the lambda takes {} parameter{} and {} takes {}",
                params.len(),
                if params.len() == 1 { "" } else { "s" },
                want.name(),
                ptys.len()
            ));
            return BExpr::Null;
        }
        // A parameter may be written with its type; where it is not, the
        // delegate supplies it.
        let ps: Vec<(String, Ty)> = params
            .iter()
            .zip(&ptys)
            .map(|(p, w)| {
                let ty = match &p.ty {
                    TypeRef::Inferred => w.clone(),
                    t => self.resolve(t),
                };
                (p.name.clone(), ty)
            })
            .collect();
        let stmts = match body {
            LambdaBody::Block(b) => b.clone(),
            LambdaBody::Expr(e) => {
                if ret == Ty::Void {
                    vec![Stmt::Expr((**e).clone())]
                } else {
                    vec![Stmt::Return(Some((**e).clone()))]
                }
            }
        };
        // Where the method lives. A lambda that reads nothing from around it
        // is static on the enclosing type; one that does is an instance
        // method of the display class, which is the thing that holds what it
        // read.
        let reads_outside = free_names(&stmts)
            .union(&stmts.iter().fold(BTreeSet::new(), |mut a, st| {
                walk_stmt(st, &mut |e| {
                    if let Expr::Name(n) = e {
                        a.insert(n.clone());
                    }
                });
                a
            }))
            .any(|n| {
                !ps.iter().any(|(p, _)| p == n)
                    && (self.captured.iter().any(|c| c.contains_key(n))
                        || self.params.contains_key(n)
                        || self.scope.iter().any(|sc| sc.contains_key(n))
                        || self.in_chain(n).is_some())
            });
        let uses_this = stmts.iter().any(|st| {
            let mut found = false;
            walk_stmt(st, &mut |e| {
                if matches!(e, Expr::This) {
                    found = true;
                }
            });
            found
        });
        let n = self.lifted;
        self.lifted += 1;
        // In an INSTANCE method the lambda goes on the display class even
        // when it reads no local: an unqualified `n` in its body is
        // `this.n`, and a static lifted method has no `this` to read it
        // from. That produced a method the runtime refused outright.
        let needs_this = reads_outside || uses_this || !self.current_static;
        let (owner, this): (usize, Option<BExpr>) = if needs_this {
            let d = self.display_ref();
            let disp = self.ensure_display();
            (disp.ty, Some(d))
        } else if let Some(inner) = self.in_display {
            // A lambda inside a lambda that reads nothing from around it
            // still belongs where it was written.
            (inner, Some(BExpr::This(self.disp_ty(inner))))
        } else {
            (self.current_type, None)
        };
        let mi = self.methods.len();
        self.methods.push(MethodSym {
            name: format!("<{}>b__{n}", self.methods[self.current_method].name),
            type_params: Vec::new(),
            owner,
            static_: this.is_none(),
            ret,
            params: ps,
            body: Some(stmts),
            runtime: false,
            iterator: None,
            move_next: None,
            is_async: false,
            async_of: None,
            generated: false,
            virtual_: false,
            newslot: false,
            final_: false,
            is_ctor: false,
            token: 0,
        });
        self.types[owner].methods.push(mi);
        BExpr::MakeDelegate {
            delegate: want.clone(),
            method: mi,
            this: this.map(Box::new),
        }
    }

    /// Calling a delegate VALUE: `t(5)` rather than `t.Invoke(5)`.
    fn invoke_call(&mut self, recv: BExpr, args: Vec<BExpr>) -> Option<BExpr> {
        let ty = recv.ty();
        let (ret, ptys) = invoke_shape(&ty, &self.types, &self.methods)?;
        if ptys.len() != args.len() {
            return None;
        }
        if let Ty::Inst(..) = &ty {
            return self.inst_member(&ty, Some(recv), "Invoke", args);
        }
        // A referenced delegate with no type parameters: `System.Action`.
        if let Ty::Ref(ns, tn) = &ty {
            let (ns, tn) = (ns.clone(), tn.clone());
            let args = args
                .into_iter()
                .zip(ptys.clone())
                .map(|(a, w)| self.coerce(a, &w))
                .collect();
            return Some(BExpr::CallRef {
                namespace: ns,
                type_name: tn,
                member: "Invoke".into(),
                static_: false,
                this: Some(Box::new(recv)),
                args,
                param_tys: ptys,
                ty: ret,
            });
        }
        let Ty::Def(ti) = ty.definition() else { return None };
        let ti = *ti;
        let m = *self.types[ti]
            .methods
            .iter()
            .find(|m| self.methods[**m].name == "Invoke")?;
        let args = args
            .into_iter()
            .zip(ptys)
            .map(|(a, w)| self.coerce(a, &w))
            .collect();
        let ret = self.methods[m].ret.clone();
        Some(BExpr::CallDef {
            method: m,
            this: Some(Box::new(recv)),
            args,
            ty: ret,
        })
    }

    /// `this`, which inside a lifted method is a field of the display class
    /// rather than the first argument.
    fn this_expr(&self) -> BExpr {
        match self.in_chain(OUTER_THIS) {
            Some(e) => e,
            None => BExpr::This(self.self_ty()),
        }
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
            Expr::This => self.this_expr(),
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
                // `d[k] = v` on a constructed type is `set_Item`, not a store.
                if let Expr::Index { of, args: ix } = &**target {
                    let b = self.expr(of);
                    if let Ty::Inst(..) = b.ty() {
                        let owner = b.ty();
                        let at = ix.first().map(|a| self.expr(a)).unwrap_or(BExpr::Int(0));
                        let v = self.expr(value);
                        match self.inst_member(&owner, Some(b), "set_Item", vec![at, v]) {
                            Some(c) => return c,
                            None => {
                                self.err(format!("{} has no settable indexer", owner.name()));
                                return BExpr::Null;
                            }
                        }
                    }
                }
                // A property of a CONSTRUCTED type. Without this the target
                // bound to its getter and the emitter popped the value, so
                // `p.Key = "age"` compiled, ran, and left Key unset.
                if let Expr::Member { of, name } = &**target {
                    let base = self.expr(of);
                    if let Ty::Inst(..) = base.ty() {
                        let owner = base.ty();
                        // A FIELD FIRST, BECAUSE A FIELD IS NOT A PROPERTY.
                        // `b.V = 7` on a `Box<int>` is a store; this path
                        // went straight to `set_V`, found none, and reported
                        // a missing setter for something that never had one.
                        if let Ty::Def(ti) = owner.definition() {
                            if let Some(f) = self.field_in(*ti, name) {
                                let fty = subst(&self.fields[f].ty, owner.type_args(), &[]);
                                let place = BExpr::Field {
                                    of: Some(Box::new(base)),
                                    field: f,
                                    ty: fty.clone(),
                                };
                                let v = if op == "=" {
                                    let b = self.expr(value);
                                    self.coerce(b, &fty)
                                } else {
                                    let rhs = self.expr(value);
                                    BExpr::Binary {
                                        op: op.trim_end_matches('=').to_string(),
                                        l: Box::new(place.clone()),
                                        r: Box::new(rhs),
                                        ty: fty.clone(),
                                    }
                                };
                                return BExpr::Assign {
                                    target: Box::new(place),
                                    value: Box::new(v),
                                    ty: fty,
                                };
                            }
                        }
                        let v = if op == "=" {
                            self.expr(value)
                        } else {
                            let read = self.expr(target);
                            let rhs = self.expr(value);
                            let ty = read.ty();
                            BExpr::Binary {
                                op: op.trim_end_matches('=').to_string(),
                                l: Box::new(read),
                                r: Box::new(rhs),
                                ty,
                            }
                        };
                        let set = format!("set_{name}");
                        match self.inst_member(&owner, Some(base), &set, vec![v]) {
                            Some(c) => return c,
                            None => {
                                let shown = self.show(&owner);
                                self.err(format!(
                                    "{shown}.{name} cannot be assigned: no setter"
                                ));
                                return BExpr::Null;
                            }
                        }
                    }
                }
                if let Some((setter, this)) = self.property_setter(target) {
                    let want = self.methods[setter].params[0].1.clone();
                    let v = if op == "=" {
                        let b = self.expr(value);
                        self.coerce(b, &want)
                    } else {
                        // `P += v` is `P = P + v`, which reads through the
                        // getter before it writes through the setter.
                        let read = self.expr(target);
                        let rhs = self.expr(value);
                        let combined = BExpr::Binary {
                            op: op.trim_end_matches('=').to_string(),
                            l: Box::new(read),
                            r: Box::new(rhs),
                            ty: want.clone(),
                        };
                        self.coerce(combined, &want)
                    };
                    return BExpr::CallDef {
                        method: setter,
                        this: this.map(Box::new),
                        args: vec![v],
                        ty: Ty::Void,
                    };
                }
                let t = self.expr(target);
                let ty = t.ty();
                let v = self.expr_at(value, Some(&ty));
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
            Expr::New { ty, args, init } => {
                let made = self.new_object(ty, args);
                // AND THE BRACES, WHICH USED TO BE DROPPED. An object or
                // collection initialiser is part of the expression, not
                // decoration on it: see `with_initialisers`, and G-53.
                if init.is_empty() {
                    made
                } else {
                    self.with_initialisers(made, init)
                }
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
                if let Ty::Inst(..) = b.ty() {
                    let owner = b.ty();
                    if let Some(c) = self.inst_member(&owner, Some(b.clone()), "get_Item", vec![at.clone()]) {
                        return c;
                    }
                    self.err(format!("{} has no indexer this compiler knows", owner.name()));
                    return BExpr::Null;
                }
                if b.ty() == Ty::String {
                    // `s[i]` is a call: a string is not an array.
                    return BExpr::CallRef {
                        namespace: "System".into(),
                        type_name: "String".into(),
                        member: "get_Chars".into(),
                        static_: false,
                        this: Some(Box::new(b)),
                        args: vec![at],
                        param_tys: vec![Ty::Int],
                        ty: Ty::Char,
                    };
                }
                let ty = match b.ty() {
                    Ty::Array(inner) => *inner,
                    other => {
                        self.err(format!("{} is not indexable", other.name()));
                        Ty::Object
                    }
                };
                BExpr::Index { of: Box::new(b), at: Box::new(at), ty }
            }
            Expr::Is { of, ty, bind } => {
                let b = self.expr(of);
                let t = self.resolve(ty);
                let slot = bind.as_ref().map(|n| self.declare_local(n, t.clone()));
                BExpr::TypeTest { of: Box::new(b), ty: t, slot }
            }
            Expr::As { of, ty } => {
                let b = self.expr(of);
                let t = self.resolve(ty);
                BExpr::TypeAs { of: Box::new(b), ty: t }
            }
            Expr::Await(inner) => {
                let Some(ctx) = self.async_ctx.clone() else {
                    self.err(
                        "await is only allowed in a method marked async".into(),
                    );
                    return BExpr::Null;
                };
                let awaited = self.expr(inner);
                self.weave_await(awaited, &ctx)
            }
            Expr::Lambda { .. } => {
                // A lambda has no type of its own, so there is nothing to
                // bind it to here. Said plainly rather than guessed at.
                self.err(
                    "a lambda needs a delegate type from its context, and there is none here"
                        .into(),
                );
                BExpr::Null
            }
            Expr::TypeOf(_) | Expr::Default(_) | Expr::Base | Expr::Conditional { .. } => {
                self.err("typeof, default, base and ?. are not emitted".into());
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
        // Reference equality is the wrong answer for strings; `==` on them is
        // `String.op_Equality`. A literal compared with a literal happens to
        // work with `ceq` because the runtime interns them, which is exactly
        // the shape of bug that passes every small test.
        if (op == "==" || op == "!=") && (lt == Ty::String || rt == Ty::String) {
            let eq = self.equals(lb, rb);
            if op == "==" {
                return eq;
            }
            return BExpr::Unary { op: "!".into(), of: Box::new(eq), ty: Ty::Bool };
        }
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
        // A STATIC PROPERTY OF A REFERENCED TYPE, read rather than called.
        //
        // `Task.CompletedTask` is a property, so nothing in the call path
        // ever sees it, and binding `Task` as a value reported it as an
        // undeclared local - a message about the type's name when the thing
        // missing was the member.
        if let Expr::Name(qual) = &**of {
            if self.lookup(qual).is_none() && !self.types.iter().any(|t| &t.name == qual) {
                let getter = format!("get_{name}");
                if let Some(c) = self.pick_ref(qual, &getter, &[]) {
                    return c;
                }
            }
        }
        let base = self.expr(of);
        if let Ty::Inst(..) = base.ty() {
            let owner = base.ty();
            // A field of a constructed type, then its property.
            if let Ty::Def(ti) = owner.definition() {
                let ti = *ti;
                if let Some(f) = self.field_in(ti, name) {
                    let ty = subst(&self.fields[f].ty, owner.type_args(), &[]);
                    return BExpr::Field { of: Some(Box::new(base)), field: f, ty };
                }
                if let Some(m) = self
                    .methods_in(ti, &format!("get_{name}"))
                    .into_iter()
                    .next()
                {
                    let ty = subst(&self.methods[m].ret, owner.type_args(), &[]);
                    return BExpr::CallDef {
                        method: m,
                        this: Some(Box::new(base)),
                        args: Vec::new(),
                        ty,
                    };
                }
            }
            if let Some(c) =
                self.inst_member(&owner, Some(base.clone()), &format!("get_{name}"), Vec::new())
            {
                return c;
            }
        }
        if let Ty::Def(ti) = base.ty() {
            if let Some(f) = self.field_in(ti, name) {
                let ty = self.fields[f].ty.clone();
                return BExpr::Field { of: Some(Box::new(base)), field: f, ty };
            }
            if let Some(m) = self
                .methods_in(ti, &format!("get_{name}"))
                .into_iter()
                .next()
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
        if let Ty::Ref(ns, tn) = base.ty() {
            let getter = format!("get_{name}");
            // Up the chain: `Message` is declared on Exception, not on the
            // derived type that was caught.
            for (cns, ctn) in ref_chain(&ns, &tn) {
                if let Some(row) = PROVIDED.iter().find(|(n, t, m, st, _, ps)| {
                    **n == cns && **t == ctn && *m == getter && !*st && ps.is_empty()
                }) {
                    return BExpr::CallRef {
                        namespace: cns,
                        type_name: ctn,
                        member: getter,
                        static_: false,
                        this: Some(Box::new(base)),
                        args: Vec::new(),
                        param_tys: Vec::new(),
                        ty: row.4.clone(),
                    };
                }
            }
        }
        if base.ty() == Ty::String && name == "Length" {
            return BExpr::CallRef {
                namespace: "System".into(),
                type_name: "String".into(),
                member: "get_Length".into(),
                static_: false,
                this: Some(Box::new(base)),
                args: Vec::new(),
                param_tys: Vec::new(),
                ty: Ty::Int,
            };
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
        let shown = self.show(&base.ty());
        self.err(format!("{shown}.{name} is not a member this compiler knows"));
        BExpr::Null
    }

    fn call(&mut self, callee: &Expr, args: &[Arg]) -> BExpr {
        // A lambda argument cannot be bound until the parameter it goes to
        // is known, and that is the callee's business. So the callee's
        // signature is worked out FIRST, used as the target for any lambda,
        // and the ordinary dispatch runs afterwards on fully bound
        // arguments.
        let has_lambda = args
            .iter()
            .any(|a| matches!(a.value, Expr::Lambda { .. }));
        let want = if has_lambda {
            self.wanted_params(callee, args.len())
        } else {
            None
        };
        // A LINQ SELECTOR IS REFUSED BY NAME HERE AND NOT FURTHER ON.
        //
        // Nothing can give the lambda a delegate type, so binding it reports
        // that it has no context - which is true and tells the reader
        // nothing about which method it was writing. Said here, before the
        // argument is bound, because this is the last place that still knows
        // the method's name.
        if has_lambda && want.is_none() {
            if let Expr::Member { of, name } = callee {
                if linq_selector(name, args.len()) {
                    let probe = self.errors.len();
                    let rty = self.expr(of).ty();
                    self.errors.truncate(probe);
                    if sequence_elem(&rty).is_some() {
                        self.err(format!(
                            "Enumerable.{name} takes a selector, and inferring its result type from the lambda's body is not implemented: write the loop, or use a form that takes a predicate"
                        ));
                        return BExpr::Null;
                    }
                }
            }
        }
        let bound: Vec<BExpr> = args
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let w = want.as_ref().and_then(|w| w.get(i));
                self.expr_at(&a.value, w)
            })
            .collect();
        if has_lambda && want.is_none() {
            self.err(
                "a lambda argument needs a callee whose parameter types this compiler \
                 can work out before binding it"
                    .into(),
            );
        }
        self.dispatch(callee, bound)
    }

    /// The parameter types of the method a call names, worked out without
    /// binding the arguments.
    ///
    /// A probe: it binds the receiver to learn its type and then throws away
    /// anything that said, because the real dispatch will do it again.
    fn wanted_params(&mut self, callee: &Expr, argc: usize) -> Option<Vec<Ty>> {
        let errors = self.errors.len();
        let out = self.wanted_params_inner(callee, argc);
        self.errors.truncate(errors);
        out
    }

    fn wanted_params_inner(&mut self, callee: &Expr, argc: usize) -> Option<Vec<Ty>> {
        let declared = |me: &Self, owner: usize, name: &str, targs: &[Ty]| -> Option<Vec<Ty>> {
            let cands = me.candidates_named(owner, name, argc);
            if cands.len() != 1 {
                return None;
            }
            Some(
                me.methods[cands[0]]
                    .params
                    .iter()
                    .map(|p| subst(&p.1, targs, &[]))
                    .collect(),
            )
        };
        match callee {
            Expr::Name(name) => {
                if let Some(recv) = self.lookup(name) {
                    if let Some((_, ps)) = invoke_shape(&recv.ty(), &self.types, &self.methods) {
                        if ps.len() == argc {
                            return Some(ps);
                        }
                    }
                }
                if let Some(ps) = declared(self, self.current_type, name, &[]) {
                    return Some(ps);
                }
                let (oi, targs) = self.outer_type()?;
                declared(self, oi, name, &targs)
            }
            Expr::Member { of, name } => {
                if let Expr::Name(qual) = &**of {
                    if self.lookup(qual).is_none() {
                        let ti = self.types.iter().position(|t| &t.name == qual)?;
                        return declared(self, ti, name, &[]);
                    }
                }
                let base = self.expr(of);
                let ty = base.ty();
                let targs = ty.type_args().to_vec();
                let own = match ty.definition() {
                    Ty::Def(ti) => declared(self, *ti, name, &targs),
                    Ty::Ref(_, dn) => generic_member(dn, name, argc)
                        .map(|(_, _, ps)| ps.iter().map(|p| subst(p, &targs, &[])).collect()),
                    _ => None,
                };
                // An extension method is not a member, so nothing above
                // finds it - and a lambda argument needs its delegate type
                // from here or it has nowhere to get one.
                own.or_else(|| self.linq_wanted(&ty, name, argc))
            }
            _ => None,
        }
    }

    fn dispatch(&mut self, callee: &Expr, bound: Vec<BExpr>) -> BExpr {
        match callee {
            // `f(..)` — a method of the enclosing type.
            Expr::Name(name) => {
                // Or a delegate held in a local, a parameter or a field,
                // which is called by naming it: `t(5)` is `t.Invoke(5)`.
                if let Some(recv) = self.lookup(name) {
                    if let Some(c) = self.invoke_call(recv, bound.clone()) {
                        return c;
                    }
                }
                let cands = self.methods_in(self.current_type, name);
                if let Some(m) = self.pick(&cands, &bound) {
                    if !self.methods[m].type_params.is_empty() {
                        let this = if self.methods[m].static_ {
                            None
                        } else {
                            Some(BExpr::This(self.self_ty()))
                        };
                        return self.call_generic(m, this, bound);
                    }
                    let want: Vec<Ty> = self.methods[m].params.iter().map(|p| p.1.clone()).collect();
                    let this = if self.methods[m].static_ {
                        None
                    } else {
                        Some(Box::new(BExpr::This(self.self_ty())))
                    };
                    let args = bound
                        .into_iter()
                        .zip(want)
                        .map(|(a, w)| self.coerce(a, &w))
                        .collect();
                    let ty = self.methods[m].ret.clone();
                    return BExpr::CallDef { method: m, this, args, ty };
                }
                if let Some((oi, targs)) = self.outer_type() {
                    let outer: Vec<usize> = self.types[oi]
                        .methods
                        .iter()
                        .copied()
                        .filter(|m| self.methods[*m].name == *name)
                        .collect();
                    if let Some(m) = self.pick(&outer, &bound) {
                        let want: Vec<Ty> = self.methods[m]
                            .params
                            .iter()
                            .map(|p| subst(&p.1, &targs, &[]))
                            .collect();
                        let this = if self.methods[m].static_ {
                            None
                        } else {
                            Some(Box::new(self.this_expr()))
                        };
                        let args = bound
                            .into_iter()
                            .zip(want)
                            .map(|(a, w)| self.coerce(a, &w))
                            .collect();
                        let ty = subst(&self.methods[m].ret, &targs, &[]);
                        return BExpr::CallDef { method: m, this, args, ty };
                    }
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
                            let cands = self.methods_in(ti, name);
                            if let Some(m) = self.pick(&cands, &bound) {
                                if !self.methods[m].type_params.is_empty() {
                                    return self.call_generic(m, None, bound);
                                }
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
                if let Ty::Inst(..) = &bty {
                    if let Some(c) =
                        self.inst_member(&bty, Some(base.clone()), name, bound.clone())
                    {
                        return c;
                    }
                    if let Some(c) = self.linq_call(&base, name, bound.clone()) {
                        return c;
                    }
                    if let Some(e) = self.linq_needs_using(&bty, name, bound.len()) {
                        self.err(e);
                        return BExpr::Null;
                    }
                    let shown = self.show(&bty);
                    self.err(format!("{shown}.{name} is not a member this compiler knows"));
                    return BExpr::Null;
                }
                if let Ty::Def(ti) = bty {
                    let cands = self.methods_in(ti, name);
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
                let chain = match (&bty, boxed_name(&bty)) {
                    (Ty::Ref(ns, tn), _) => ref_chain(ns, tn),
                    (_, Some((ns, tn))) => ref_chain(ns, tn),
                    _ => Vec::new(),
                };
                for (ns, tn) in chain {
                    if let Some(p) = PROVIDED.iter().find(|(n, t, m, st, _, ps)| {
                        **n == ns && **t == tn && *m == name && !*st && ps.len() == bound.len()
                    }) {
                        return BExpr::CallRef {
                            namespace: ns,
                            type_name: tn,
                            member: name.clone(),
                            static_: false,
                            this: Some(Box::new(base)),
                            args: bound,
                            param_tys: p.5.to_vec(),
                            ty: p.4.clone(),
                        };
                    }
                }
                if let Some(c) = self.linq_call(&base, name, bound.clone()) {
                    return c;
                }
                if let Some(e) = self.linq_needs_using(&bty, name, bound.len()) {
                    self.err(e);
                    return BExpr::Null;
                }
                // A delegate held in a field or a property, invoked by
                // naming it: `this.handler(x)`.
                if invoke_shape(&bty, &self.types, &self.methods).is_some() {
                    if let Some(c) = self.invoke_call(base, bound) {
                        return c;
                    }
                }
                let field = self.member_value(&Expr::Member {
                    of: Box::new((**of).clone()),
                    name: name.clone(),
                });
                if invoke_shape(&field.ty(), &self.types, &self.methods).is_some() {
                    if let Some(c) = self.invoke_call(field, Vec::new()) {
                        return c;
                    }
                }
                self.err(format!(
                    "{}.{name}: not a method this compiler knows",
                    bty.name()
                ));
                BExpr::Null
            }
            other => {
                // Any expression whose value is a delegate: `fs[0]()`,
                // `Make()()`. The callee is bound and then invoked.
                let recv = self.expr(other);
                if let Some(c) = self.invoke_call(recv, bound) {
                    return c;
                }
                self.err("only a method or a delegate can be called".into());
                BExpr::Null
            }
        }
    }

    fn candidates_named(&self, owner: usize, name: &str, arity: usize) -> Vec<usize> {
        self.types[owner]
            .methods
            .iter()
            .copied()
            .filter(|m| self.methods[*m].name == name && self.methods[*m].params.len() == arity)
            .collect()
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
        // A generic method's parameters are open, so there is nothing to
        // compare them against until inference has run. Arity decides, and
        // `infer` reports a parameter it cannot work out.
        if let Some(m) = right_arity
            .iter()
            .find(|m| !self.methods[**m].type_params.is_empty())
        {
            return Some(*m);
        }
        for m in &right_arity {
            let ps = &self.methods[*m].params;
            if ps.iter().zip(args).all(|((_, p), a)| *p == a.ty()) {
                return Some(*m);
            }
        }
        for m in &right_arity {
            let ps = self.methods[*m].params.clone();
            if ps.iter().zip(args).all(|((_, p), a)| self.can_assign(&a.ty(), p)) {
                return Some(*m);
            }
        }
        None
    }

    /// The same selection against the referenced table.
    fn pick_ref(&mut self, qual: &str, name: &str, args: &[BExpr]) -> Option<BExpr> {
        // `Task.FromResult<T>(v)` is a GENERIC static method, and the table
        // above has no column for a method's own type arguments - every row
        // in it is either non-generic or a member of a generic TYPE. So it
        // is built here, where the argument that decides `T` is in hand.
        if qual == "Task" && name == "FromResult" && args.len() == 1 {
            let t = args[0].ty();
            let tasks = "System.Threading.Tasks";
            let closed = Ty::Inst(
                Box::new(Ty::Ref(tasks.into(), "Task`1".into())),
                vec![t.clone()],
            );
            return Some(BExpr::CallInst {
                owner: Ty::Ref(tasks.into(), "Task".into()),
                member: "FromResult".into(),
                static_: true,
                is_ctor: false,
                this: None,
                args: args.to_vec(),
                def_ret: Ty::Inst(
                    Box::new(Ty::Ref(tasks.into(), "Task`1".into())),
                    vec![Ty::MVar(0)],
                ),
                def_params: vec![Ty::MVar(0)],
                targs: vec![t],
                def_method: None,
                ty: closed,
            });
        }
        if let Some((st, ret, ps)) = task_member(qual, name, args.len()) {
            if st {
                let args = args
                    .iter()
                    .cloned()
                    .zip(ps.clone())
                    .map(|(a, w)| self.coerce(a, &w))
                    .collect();
                return Some(BExpr::CallRef {
                    namespace: "System.Threading.Tasks".into(),
                    type_name: "Task".into(),
                    member: name.to_string(),
                    static_: true,
                    this: None,
                    args,
                    param_tys: ps,
                    ty: ret,
                });
            }
        }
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
            if best.is_none() && ps.iter().zip(args).all(|(p, a)| self.can_assign(&a.ty(), p)) {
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
        // The wrapper, where `Main` is async: it is the method the runtime
        // can actually start at.
        self.async_entry.or_else(|| {
            self.methods
                .iter()
                .position(|m| m.name == "Main" && m.static_)
        })
    }
}

/// Match a declared parameter against an argument's type, filling in `!!n`.
fn unify(param: &Ty, arg: &Ty, found: &mut [Option<Ty>]) {
    match (param, arg) {
        (Ty::MVar(i), a) => {
            if found.get(*i).map(|f| f.is_none()).unwrap_or(false) {
                found[*i] = Some(a.clone());
            }
        }
        (Ty::Array(p), Ty::Array(a)) => unify(p, a, found),
        (Ty::Inst(pd, pa), Ty::Inst(ad, aa)) if pd == ad && pa.len() == aa.len() => {
            for (p, a) in pa.iter().zip(aa) {
                unify(p, a, found);
            }
        }
        _ => {}
    }
}

/// Every name a body DECLARES as a local.
///
/// An iterator's locals all become fields, not just the ones a lambda reads:
/// a `yield` returns, and a slot does not survive that.
fn declared_names(body: &[Stmt]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for st in body {
        walk_stmt_all(st, &mut |s| match s {
            Stmt::Local { name, .. } | Stmt::ForEach { name, .. } | Stmt::Using { name, .. } => {
                out.insert(name.clone());
            }
            _ => {}
        });
    }
    out
}

/// Whether a bound body has a `yield` left in it.
fn has_yield(body: &[BStmt]) -> bool {
    body.iter().any(|s| match s {
        BStmt::YieldReturn(_) | BStmt::YieldBreak => true,
        BStmt::Block(v) | BStmt::Breakable(v) => has_yield(v),
        BStmt::If { then, other, .. } => has_yield(then) || has_yield(other),
        BStmt::While { body, .. } => has_yield(body),
        BStmt::For { step, body, .. } => has_yield(step) || has_yield(body),
        BStmt::Try { body, catches, finally_ } => {
            has_yield(body)
                || catches.iter().any(|c| has_yield(&c.body))
                || has_yield(finally_)
        }
        _ => false,
    })
}

/// Whether a parsed body has a `yield` in it, which is what makes a method an
/// iterator - its signature says nothing about it.
fn yields(body: &[Stmt]) -> bool {
    let mut found = false;
    for st in body {
        walk_stmt_all(st, &mut |s| {
            if matches!(s, Stmt::Yield(_)) {
                found = true;
            }
        });
    }
    found
}

/// Whether a body has a lambda in it anywhere.
fn has_lambda(body: &[Stmt]) -> bool {
    let mut found = false;
    for s in body {
        walk_stmt(s, &mut |e| {
            if matches!(e, Expr::Lambda { .. }) {
                found = true;
            }
        });
    }
    found
}

/// Every name a lambda in this body refers to, minus the lambdas' own
/// parameters.
///
/// Deliberately a NAME set rather than a resolved one: which of these turn
/// out to be enclosing locals is not known until the body is bound, and the
/// decision has to be made at each declaration.
fn free_names(body: &[Stmt]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for s in body {
        walk_stmt(s, &mut |e| {
            if let Expr::Lambda { params, body } = e {
                let mine: BTreeSet<String> = params.iter().map(|p| p.name.clone()).collect();
                let mut seen = BTreeSet::new();
                match body {
                    LambdaBody::Expr(x) => walk_expr(x, &mut |n| {
                        if let Expr::Name(id) = n {
                            seen.insert(id.clone());
                        }
                    }),
                    LambdaBody::Block(b) => {
                        for st in b {
                            walk_stmt(st, &mut |n| {
                                if let Expr::Name(id) = n {
                                    seen.insert(id.clone());
                                }
                            });
                        }
                    }
                }
                for n in seen {
                    if !mine.contains(&n) {
                        out.insert(n);
                    }
                }
            }
        });
    }
    out
}

/// Every statement inside a statement, itself included.
fn walk_stmt_all(s: &Stmt, f: &mut impl FnMut(&Stmt)) {
    f(s);
    match s {
        Stmt::If { then, other, .. } => {
            walk_stmt_all(then, f);
            if let Some(o) = other {
                walk_stmt_all(o, f);
            }
        }
        Stmt::While { body, .. }
        | Stmt::DoWhile { body, .. }
        | Stmt::ForEach { body, .. }
        | Stmt::Using { body, .. }
        | Stmt::Lock { body, .. } => walk_stmt_all(body, f),
        Stmt::For { init, body, .. } => {
            for i in init {
                walk_stmt_all(i, f);
            }
            walk_stmt_all(body, f);
        }
        Stmt::Block(b) | Stmt::Decls(b) => {
            for st in b {
                walk_stmt_all(st, f);
            }
        }
        Stmt::Try { body, catches, finally } => {
            for st in body {
                walk_stmt_all(st, f);
            }
            for c in catches {
                for st in &c.body {
                    walk_stmt_all(st, f);
                }
            }
            if let Some(fin) = finally {
                for st in fin {
                    walk_stmt_all(st, f);
                }
            }
        }
        Stmt::Switch { sections, .. } => {
            for sec in sections {
                for st in &sec.body {
                    walk_stmt_all(st, f);
                }
            }
        }
        _ => {}
    }
}

/// What a sequence type yields, for the return type of an iterator.
fn iterator_elem(ret: &Ty) -> Option<Ty> {
    match ret {
        Ty::Inst(def, args) => match &**def {
            Ty::Ref(_, n) if n.starts_with("IEnumerable`") || n.starts_with("IEnumerator`") => {
                args.first().cloned()
            }
            _ => None,
        },
        Ty::Ref(_, n) if n == "IEnumerable" || n == "IEnumerator" => Some(Ty::Object),
        _ => None,
    }
}

/// Every expression in a statement, including the ones inside lambdas.
fn walk_stmt(s: &Stmt, f: &mut impl FnMut(&Expr)) {
    match s {
        Stmt::Local { init, .. } => {
            if let Some(e) = init {
                walk_expr(e, f);
            }
        }
        Stmt::Expr(e) | Stmt::Lock { on: e, .. } | Stmt::Switch { on: e, .. } => walk_expr(e, f),
        Stmt::Return(e) | Stmt::Throw(e) | Stmt::Yield(e) => {
            if let Some(e) = e {
                walk_expr(e, f);
            }
        }
        Stmt::If { cond, then, other } => {
            walk_expr(cond, f);
            walk_stmt(then, f);
            if let Some(o) = other {
                walk_stmt(o, f);
            }
        }
        Stmt::While { cond, body } | Stmt::DoWhile { cond, body } => {
            walk_expr(cond, f);
            walk_stmt(body, f);
        }
        Stmt::For { init, cond, step, body } => {
            for i in init {
                walk_stmt(i, f);
            }
            if let Some(c) = cond {
                walk_expr(c, f);
            }
            for st in step {
                walk_expr(st, f);
            }
            walk_stmt(body, f);
        }
        Stmt::ForEach { over, body, .. } => {
            walk_expr(over, f);
            walk_stmt(body, f);
        }
        Stmt::Using { init, body, .. } => {
            walk_expr(init, f);
            walk_stmt(body, f);
        }
        Stmt::Block(b) | Stmt::Decls(b) => {
            for st in b {
                walk_stmt(st, f);
            }
        }
        Stmt::Try { body, catches, finally } => {
            for st in body {
                walk_stmt(st, f);
            }
            for c in catches {
                for st in &c.body {
                    walk_stmt(st, f);
                }
            }
            if let Some(fin) = finally {
                for st in fin {
                    walk_stmt(st, f);
                }
            }
        }
        Stmt::Break | Stmt::Continue | Stmt::Empty => {}
    }
    // A switch's sections hold statements the arm above does not reach.
    if let Stmt::Switch { sections, .. } = s {
        for sec in sections {
            for l in sec.labels.iter().flatten() {
                walk_expr(l, f);
            }
            for st in &sec.body {
                walk_stmt(st, f);
            }
        }
    }
    if let Stmt::Lock { body, .. } = s {
        walk_stmt(body, f);
    }
}

fn walk_expr(e: &Expr, f: &mut impl FnMut(&Expr)) {
    f(e);
    match e {
        Expr::Member { of, .. }
        | Expr::Unary { of, .. }
        | Expr::PostIncr { of, .. }
        | Expr::Cast { of, .. }
        | Expr::Is { of, .. }
        | Expr::Await(of)
        | Expr::As { of, .. } => walk_expr(of, f),
        Expr::Call { callee, args } => {
            walk_expr(callee, f);
            for a in args {
                walk_expr(&a.value, f);
            }
        }
        Expr::Index { of, args } => {
            walk_expr(of, f);
            for a in args {
                walk_expr(a, f);
            }
        }
        Expr::New { args, init, .. } => {
            for a in args {
                walk_expr(&a.value, f);
            }
            for i in init {
                walk_expr(i, f);
            }
        }
        Expr::NewArray { sizes, items, .. } => {
            for x in sizes.iter().chain(items) {
                walk_expr(x, f);
            }
        }
        Expr::Binary { l, r, .. } => {
            walk_expr(l, f);
            walk_expr(r, f);
        }
        Expr::Assign { target, value, .. } => {
            walk_expr(target, f);
            walk_expr(value, f);
        }
        Expr::Ternary { cond, then, other } => {
            walk_expr(cond, f);
            walk_expr(then, f);
            walk_expr(other, f);
        }
        Expr::Conditional { of, then } => {
            walk_expr(of, f);
            walk_expr(then, f);
        }
        Expr::Interp { holes, .. } => {
            for h in holes {
                walk_expr(h, f);
            }
        }
        Expr::Lambda { body, .. } => match body {
            LambdaBody::Expr(x) => walk_expr(x, f),
            LambdaBody::Block(b) => {
                for st in b {
                    walk_stmt(st, f);
                }
            }
        },
        Expr::Lit(_)
        | Expr::Name(_)
        | Expr::TypeOf(_)
        | Expr::Default(_)
        | Expr::This
        | Expr::Base => {}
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
    fn a_try_with_a_catch_and_a_finally_is_two_nested_regions() {
        let (b, ms) = bind(
            "using System; class P { static int n; static void Main() \
             { try { } catch (Exception) { } finally { n = 1; } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        // The binder hands both to the emitter; the nesting is the emitter's.
        let BStmt::Try { catches, finally_, .. } = &ms[0].body[0] else {
            panic!("a try, got {:?}", ms[0].body[0])
        };
        assert_eq!(catches.len(), 1);
        assert!(!finally_.is_empty(), "the finally survives binding");
    }

    #[test]
    fn a_catch_without_a_type_catches_exception() {
        let (b, ms) = bind("class P { static void Main() { try { } catch { } } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let BStmt::Try { catches, .. } = &ms[0].body[0] else { panic!("a try") };
        assert_eq!(catches[0].ty, Ty::Ref("System".into(), "Exception".into()));
    }

    #[test]
    fn a_derived_exception_is_assignable_to_its_base() {
        let d = Ty::Ref("System".into(), "ArgumentNullException".into());
        let base = Ty::Ref("System".into(), "Exception".into());
        assert!(d.assignable_to(&base), "up two levels");
        assert!(!base.assignable_to(&d), "and not back down");
    }

    #[test]
    fn using_becomes_a_try_with_a_null_checked_dispose() {
        let (b, ms) = bind(
            "class R { public void Dispose() { } } \
             class P { static void Main() { using (R r = new R()) { } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let last = ms.iter().find(|m| b.methods[m.method].name == "Main").unwrap();
        let BStmt::Try { finally_, catches, .. } = last.body.last().unwrap() else {
            panic!("a try, got {:?}", last.body.last())
        };
        assert!(catches.is_empty(), "using is a finally, not a catch");
        assert!(matches!(finally_[0], BStmt::If { .. }), "the null test");
    }

    #[test]
    fn lock_takes_a_temporary_so_it_releases_what_it_took() {
        let (b, ms) = bind(
            "class P { static object G() { return null; } \
             static void Main() { lock (G()) { } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let main = ms.iter().find(|m| b.methods[m.method].name == "Main").unwrap();
        // Store the object, Enter it, try/finally Exit the same slot.
        assert!(matches!(main.body[0], BStmt::Store { .. }), "a temporary");
        assert_eq!(main.body.len(), 3);
    }

    #[test]
    fn switch_is_a_chain_and_its_break_is_not_a_loops() {
        let (b, ms) = bind(
            "class P { static int F(int n) { switch (n) { case 1: return 1; default: return 0; } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        assert!(matches!(ms[0].body[1], BStmt::Breakable(_)), "a break target of its own");
    }

    #[test]
    fn a_string_switch_compares_by_value_not_by_reference() {
        let (b, ms) = bind(
            "class P { static int F(string s) \
             { switch (s) { case \"x\": return 1; } return 0; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let BStmt::Breakable(chain) = &ms[0].body[1] else { panic!("breakable") };
        let BStmt::If { cond, .. } = &chain[0] else { panic!("an if") };
        assert!(
            matches!(cond, BExpr::CallRef { member, .. } if member == "op_Equality"),
            "a call, not ceq: {cond:?}"
        );
    }

    #[test]
    fn foreach_over_an_array_is_an_indexed_loop() {
        let (b, ms) = bind(
            "class P { static int F(int[] xs) { int t = 0; foreach (int x in xs) { t = t + x; } return t; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        assert!(
            ms[0].body.iter().any(|s| matches!(s, BStmt::For { .. })),
            "a loop with a step, so continue reaches it"
        );
    }

    #[test]
    fn foreach_over_something_without_an_enumerator_is_refused_by_name() {
        let (b, _) = bind(
            "class Q { } class P { static void F(Q q) { foreach (int x in q) { } } }",
        );
        assert!(
            b.errors.iter().any(|e| e.contains("foreach over")),
            "{:?}",
            b.errors
        );
    }

    #[test]
    fn a_for_steps_assignment_is_not_popped() {
        // A `pop` with nothing under it is an invalid method, and that is what
        // the old lowering emitted for every `for` whose step was `i = i + 1`.
        let (b, ms) = bind(
            "class P { static void Main() { for (int i = 0; i < 3; i = i + 1) { } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let BStmt::For { step, .. } = ms[0].body.last().unwrap() else { panic!("a for") };
        assert!(matches!(step[0], BStmt::Expr(_)), "not a Pop: {:?}", step[0]);
    }

    #[test]
    fn a_return_coerces_to_its_own_methods_type_not_the_first_one() {
        // Two statics, different return types. Finding the method by
        // `owner + static` returned whichever came first.
        let (b, _) = bind(
            "class P { static string S() { return \"x\"; } static int N() { return 1; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
    }

    #[test]
    fn a_property_on_the_left_of_an_assignment_calls_its_setter() {
        let (b, ms) = bind(
            "class P { public int N { get; set; } \
             void Set() { N = 3; } static void Main() { } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let set = ms.iter().find(|m| b.methods[m.method].name == "Set").unwrap();
        assert!(
            matches!(&set.body[0], BStmt::Expr(BExpr::CallDef { method, .. })
                if b.methods[*method].name == "set_N"),
            "the setter, not the getter with the value thrown away: {:?}",
            set.body[0]
        );
    }

    #[test]
    fn a_bare_property_name_reads_through_its_getter() {
        let (b, ms) = bind(
            "class P { public int N { get; set; } int Twice() { return N + N; } static void Main() { } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let t = ms.iter().find(|m| b.methods[m.method].name == "Twice").unwrap();
        let BStmt::Return(Some(BExpr::Binary { l, .. })) = &t.body[0] else {
            panic!("a return of a sum, got {:?}", t.body[0])
        };
        assert!(matches!(**l, BExpr::CallDef { .. }), "a getter call");
    }

    #[test]
    fn is_and_as_bind_rather_than_refuse() {
        let (b, _) = bind(
            "using System; class P { static void F(object o) { \
             if (o is Exception e) { Console.WriteLine(e.Message); } \
             Exception x = o as Exception; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
    }

    #[test]
    fn new_on_a_referenced_type_resolves_its_constructor() {
        let (b, ms) = bind(
            "using System; class P { static void Main() { throw new ArgumentException(\"bad\"); } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let BStmt::Throw(Some(BExpr::NewRef { type_name, .. })) = &ms[0].body[0] else {
            panic!("a throw of a newobj, got {:?}", ms[0].body[0])
        };
        assert_eq!(type_name, "ArgumentException");
    }

    #[test]
    fn a_string_is_indexable_through_a_call() {
        let (b, ms) = bind(
            "class P { static char F(string s) { return s[0]; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let BStmt::Return(Some(BExpr::CallRef { member, .. })) = &ms[0].body[0] else {
            panic!("a call, got {:?}", ms[0].body[0])
        };
        assert_eq!(member, "get_Chars");
    }

    #[test]
    fn a_delegate_declaration_becomes_two_runtime_methods() {
        let (b, _) = bind("delegate int Op(int a, int b);");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        assert_eq!(b.types[0].kind, TypeKind::Delegate);
        let names: Vec<&str> = b.methods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec![".ctor", "Invoke"]);
        // A body the runtime writes is not an absent body, and metadata
        // tells them apart.
        assert!(b.methods.iter().all(|m| m.runtime && m.body.is_none()));
        let invoke = b.methods.iter().find(|m| m.name == "Invoke").unwrap();
        assert_eq!(invoke.ret, Ty::Int);
        assert_eq!(invoke.params.len(), 2);
    }

    #[test]
    fn a_generic_delegate_is_read_from_its_name() {
        let func = Ty::Inst(
            Box::new(Ty::Ref("System".into(), "Func`2".into())),
            vec![Ty::Int, Ty::String],
        );
        let (ret, ps) = invoke_shape(&func, &[], &[]).unwrap();
        // The LAST argument of a Func is what it returns.
        assert_eq!(ret, Ty::String);
        assert_eq!(ps, vec![Ty::Int]);
        let action = Ty::Inst(
            Box::new(Ty::Ref("System".into(), "Action`1".into())),
            vec![Ty::Int],
        );
        let (ret, ps) = invoke_shape(&action, &[], &[]).unwrap();
        assert_eq!(ret, Ty::Void);
        assert_eq!(ps, vec![Ty::Int]);
    }

    #[test]
    fn a_method_group_becomes_a_delegate() {
        let (b, ms) = bind(
            "using System; class P { static int Twice(int n) { return n * 2; } \
             static void Main() { Func<int, int> f = Twice; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let main = ms.iter().find(|m| b.methods[m.method].name == "Main").unwrap();
        let BStmt::Store { value, .. } = &main.body[0] else { panic!("a store") };
        assert!(matches!(value, BExpr::MakeDelegate { .. }), "got {value:?}");
    }

    #[test]
    fn a_lambda_takes_its_parameter_types_from_the_delegate() {
        let (b, _) = bind(
            "using System; class P { static void Main() { Func<int, int> f = x => x * x; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let lifted = b.methods.iter().find(|m| m.name.contains("b__")).unwrap();
        // `x` is an int because `Func<int,int>` says so; nothing in the
        // lambda itself does.
        assert_eq!(lifted.params[0].1, Ty::Int);
        assert_eq!(lifted.ret, Ty::Int);
    }

    #[test]
    fn a_lambda_that_captures_nothing_is_a_static_method() {
        let (b, _) = bind(
            "using System; class P { static void Main() { Func<int, int> f = x => x * x; } }",
        );
        let lifted = b.methods.iter().find(|m| m.name.contains("b__")).unwrap();
        assert!(lifted.static_, "no display class is needed for this one");
        assert!(
            !b.types.iter().any(|t| t.name.contains("DisplayClass")),
            "and none was made"
        );
    }

    #[test]
    fn a_captured_local_lives_in_a_display_class_and_is_shared() {
        let (b, ms) = bind(
            "using System; class P { static void Main() { int bump = 10; \
             Func<int, int> f = x => x + bump; bump = 100; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let d = b
            .types
            .iter()
            .position(|t| t.name.contains("DisplayClass"))
            .expect("a display class");
        // The captured local is a FIELD, not a slot: that is what makes the
        // later `bump = 100` visible to the lambda.
        assert!(b.fields.iter().any(|f| f.owner == d && f.name == "bump"));
        let lifted = b.methods.iter().find(|m| m.name.contains("b__")).unwrap();
        assert_eq!(lifted.owner, d, "the lambda is a method OF the display class");
        assert!(!lifted.static_);
        let main = ms.iter().find(|m| b.methods[m.method].name == "Main").unwrap();
        // The display class is created before anything else in the body.
        assert!(matches!(main.body[0], BStmt::Store { .. }));
    }

    #[test]
    fn an_instance_method_with_a_lambda_captures_this() {
        let (b, _) = bind(
            "using System; class P { int n; void Go() { Func<int, int> f = x => x + n; } \
             static void Main() { } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let d = b
            .types
            .iter()
            .position(|t| t.name.contains("DisplayClass"))
            .expect("a display class");
        assert!(
            b.fields.iter().any(|f| f.owner == d && f.name == "<>4__this"),
            "an unqualified field read inside a lambda is `this.field`"
        );
    }

    #[test]
    fn a_delegate_is_called_by_naming_it() {
        let (b, ms) = bind(
            "using System; class P { static void Main() { Func<int, int> f = x => x; \
             int n = f(3); } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let main = ms.iter().find(|m| b.methods[m.method].name == "Main").unwrap();
        assert!(
            main.body.iter().any(|st| matches!(
                st,
                BStmt::Store { value: BExpr::CallInst { member, .. }, .. } if member == "Invoke"
            )),
            "`f(3)` is `f.Invoke(3)`: {:?}",
            main.body
        );
    }

    #[test]
    fn a_lambda_argument_is_bound_against_the_parameter_it_goes_to() {
        let (b, _) = bind(
            "using System; class P { static int Apply(Func<int, int> f, int n) { return f(n); } \
             static void Main() { Apply(x => x - 1, 9); } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let lifted = b.methods.iter().find(|m| m.name.contains("b__")).unwrap();
        assert_eq!(lifted.params[0].1, Ty::Int);
    }

    #[test]
    fn a_lambda_with_no_target_type_is_refused_rather_than_guessed() {
        let (b, _) = bind("class P { static void Main() { var f = x => x; } }");
        assert!(
            b.errors.iter().any(|e| e.contains("needs a delegate type")),
            "{:?}",
            b.errors
        );
    }

    #[test]
    fn a_lambda_of_the_wrong_arity_is_reported() {
        let (b, _) = bind(
            "using System; class P { static void Main() { Func<int, int> f = (a, b) => a; } }",
        );
        assert!(
            b.errors.iter().any(|e| e.contains("takes 2 parameters")),
            "{:?}",
            b.errors
        );
    }

    #[test]
    fn a_name_that_is_no_type_at_all_is_reported_rather_than_left_blank() {
        // It used to resolve to a type with an EMPTY namespace, which is a
        // runtime load failure at the first use instead of a compile error.
        let (b, _) = bind("class P { static void Main() { Nonesuch x = null; } }");
        assert!(
            b.errors.iter().any(|e| e.contains("not a type this compiler knows")),
            "{:?}",
            b.errors
        );
    }

    #[test]
    fn each_turn_of_a_loop_captures_its_own_variable() {
        let (b, _) = bind(
            "using System; using System.Collections.Generic;              class P { static void Main() { List<Func<int>> fs = new List<Func<int>>();              int bump = 5; int i = 0;              while (i < 3) { int k = i; fs.Add(() => k + bump); i = i + 1; } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let displays: Vec<usize> = b
            .types
            .iter()
            .enumerate()
            .filter(|(_, t)| t.name.starts_with(DISPLAY))
            .map(|(i, _)| i)
            .collect();
        // Two: one for the method's scope and one for the loop body's, and
        // the inner one links to the outer. A single display class for the
        // method made all three lambdas read the last `k`.
        assert_eq!(displays.len(), 2, "one per scope that captures");
        let inner = *displays.last().unwrap();
        assert!(
            b.fields.iter().any(|f| f.owner == inner && f.name == PARENT),
            "the inner one points at the outer one"
        );
        assert!(b.fields.iter().any(|f| f.owner == inner && f.name == "k"));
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
    fn a_generic_type_is_named_with_its_arity() {
        let (b, _) = bind("class Box<T> { T v; } class Box<T, U> { T a; U b; }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        // Two types, one source name. Metadata tells them apart by the
        // backtick and nothing else.
        assert_eq!(b.types[0].name, "Box`1");
        assert_eq!(b.types[1].name, "Box`2");
    }

    #[test]
    fn a_type_parameter_resolves_to_a_var_and_shadows_a_type() {
        let (b, _) = bind("class T { } class Box<T> { T held; }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let f = b.fields.iter().find(|f| f.name == "held").unwrap();
        assert_eq!(f.ty, Ty::Var(0), "the parameter, not the class called T");
    }

    #[test]
    fn a_method_parameter_is_an_mvar_and_wins_over_the_types() {
        let (b, _) = bind("class Box<T> { T Pick<T>(T x) { return x; } }");
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let m = b.methods.iter().find(|m| m.name == "Pick").unwrap();
        assert_eq!(m.ret, Ty::MVar(0), "the method's own parameter is nearer");
    }

    #[test]
    fn a_constructed_type_substitutes_its_arguments() {
        let (b, ms) = bind(
            "using System.Collections.Generic; \
             class P { static int F() { List<int> xs = new List<int>(); \
             xs.Add(1); return xs.Count; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let add = ms[0]
            .body
            .iter()
            .find_map(|st| match st {
                BStmt::Expr(BExpr::CallInst { member, def_params, args, .. })
                | BStmt::Pop(BExpr::CallInst { member, def_params, args, .. })
                    if member == "Add" =>
                {
                    Some((def_params.clone(), args.clone()))
                }
                _ => None,
            })
            .expect("the Add call");
        // The signature stays open and the argument is closed. Writing the
        // substituted signature instead names a member the runtime has not
        // got.
        assert_eq!(add.0, vec![Ty::Var(0)], "the DECLARED parameter");
        assert_eq!(add.1[0].ty(), Ty::Int, "the ARGUMENT, substituted");
    }

    #[test]
    fn two_instantiations_of_one_definition_are_different_types() {
        let list = |t: Ty| {
            Ty::Inst(
                Box::new(Ty::Ref("System.Collections.Generic".into(), "List`1".into())),
                vec![t],
            )
        };
        assert!(list(Ty::Int).assignable_to(&list(Ty::Int)));
        assert!(
            !list(Ty::String).assignable_to(&list(Ty::Object)),
            "no variance: that is the language's rule, not a shortcut"
        );
    }

    #[test]
    fn a_generic_methods_arguments_are_inferred_from_its_arguments() {
        let (b, ms) = bind(
            "class P { static T Echo<T>(T x) { return x; } \
             static void Main() { Echo(3); Echo(\"s\"); } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let main = ms.iter().find(|m| b.methods[m.method].name == "Main").unwrap();
        let targs: Vec<Ty> = main
            .body
            .iter()
            .filter_map(|st| match st {
                BStmt::Pop(BExpr::CallInst { targs, .. })
                | BStmt::Expr(BExpr::CallInst { targs, .. }) => targs.first().cloned(),
                _ => None,
            })
            .collect();
        assert_eq!(targs, vec![Ty::Int, Ty::String]);
    }

    #[test]
    fn an_uninferable_parameter_is_reported_rather_than_guessed() {
        let (b, _) = bind(
            "class P { static T Make<T>() { return default(T); } \
             static void Main() { Make(); } }",
        );
        assert!(
            b.errors.iter().any(|e| e.contains("cannot be worked out")),
            "{:?}",
            b.errors
        );
    }

    #[test]
    fn a_constructors_value_is_the_object_not_void() {
        let (b, ms) = bind(
            "class Box<T> { public Box(T v) { } } \
             class P { static void Main() { Box<int> b = new Box<int>(1); } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let main = ms.iter().find(|m| b.methods[m.method].name == "Main").unwrap();
        let BStmt::Store { value, .. } = &main.body[0] else { panic!("a store") };
        assert!(matches!(value.ty(), Ty::Inst(..)), "got {:?}", value.ty());
    }

    #[test]
    fn a_property_of_a_constructed_type_is_assignable() {
        let (b, ms) = bind(
            "class Pair<K, V> { public K Key { get; set; } } \
             class P { static void Main() { Pair<string, int> p = new Pair<string, int>(); \
             p.Key = \"a\"; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let main = ms.iter().find(|m| b.methods[m.method].name == "Main").unwrap();
        assert!(
            main.body.iter().any(|st| matches!(
                st,
                BStmt::Expr(BExpr::CallInst { member, .. }) if member == "set_Key"
            )),
            "the setter, not a popped getter: {:?}",
            main.body
        );
    }

    #[test]
    fn foreach_over_a_list_goes_through_the_enumerator() {
        let (b, ms) = bind(
            "using System.Collections.Generic; \
             class P { static void F(List<int> xs) { foreach (int x in xs) { } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        assert!(
            ms[0].body.iter().any(|st| matches!(st, BStmt::Try { .. })),
            "the enumerator is disposed, so it is a try/finally"
        );
    }

    #[test]
    fn foreach_over_a_dictionary_yields_key_value_pairs() {
        let (b, _) = bind(
            "using System.Collections.Generic; \
             class P { static void F(Dictionary<string, int> d) { \
             foreach (KeyValuePair<string, int> kv in d) { } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
    }

    #[test]
    fn a_sequence_this_compiler_cannot_read_is_refused_by_name() {
        let (b, _) = bind(
            "using System.Collections.Generic; \
             class P { static void F(Comparer<int> c) { foreach (int x in c) { } } }",
        );
        assert!(
            b.errors.iter().any(|e| e.contains("does not know what it yields")),
            "{:?}",
            b.errors
        );
    }


    #[test]
    fn an_async_method_becomes_a_builder_and_a_state_machine() {
        let (b, ms) = bind(
            "using System.Threading.Tasks; \
             class P { static async Task<int> F() { await Task.Delay(1); return 3; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let sm = b
            .types
            .iter()
            .position(|t| t.name.contains("d__"))
            .expect("a state machine");
        // It must SAY it implements the interface, or the builder cannot
        // drive it: the runtime checks InterfaceImpl at type load.
        assert!(b.types[sm]
            .interfaces
            .iter()
            .any(|i| matches!(i, Ty::Ref(_, n) if n == "IAsyncStateMachine")));
        assert_eq!(b.fields[b.types[sm].fields[0]].name, "<>1__state");
        assert_eq!(b.fields[b.types[sm].fields[1]].name, "<>t__builder");
        // The method itself no longer holds the body: it makes one of these
        // and hands back the builder's task.
        let f = ms.iter().find(|m| b.methods[m.method].name == "F").unwrap();
        assert!(matches!(f.body[0], BStmt::Store { .. }));
        assert!(matches!(f.body.last(), Some(BStmt::Return(Some(_)))));
    }

    #[test]
    fn each_await_gets_its_own_awaiter_field_and_resume_point() {
        let (b, _) = bind(
            "using System.Threading.Tasks; \
             class P { static async Task F() { await Task.Delay(1); await Task.Delay(2); } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let sm = b.types.iter().position(|t| t.name.contains("d__")).unwrap();
        let awaiters = b
            .fields
            .iter()
            .filter(|f| f.owner == sm && f.name.starts_with("<>u__"))
            .count();
        assert_eq!(awaiters, 2, "an awaiter has to survive the return");
    }

    #[test]
    fn an_awaits_locals_live_in_fields_not_slots() {
        let (b, _) = bind(
            "using System.Threading.Tasks; \
             class P { static async Task<int> F() { int n = 1; await Task.Delay(1); \
             return n; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let sm = b.types.iter().position(|t| t.name.contains("d__")).unwrap();
        assert!(
            b.fields.iter().any(|f| f.owner == sm && f.name == "n"),
            "a stack slot does not survive the return an await performs"
        );
    }

    #[test]
    fn an_async_method_must_return_void_task_or_task_of_t() {
        let (b, _) = bind("class P { static async int F() { return 1; } }");
        assert!(
            b.errors.iter().any(|e| e.contains("must return void, Task")),
            "{:?}",
            b.errors
        );
    }

    #[test]
    fn await_outside_an_async_method_is_refused() {
        let (b, _) = bind(
            "using System.Threading.Tasks; \
             class P { static void F() { await Task.Delay(1); } }",
        );
        assert!(
            b.errors.iter().any(|e| e.contains("only allowed in a method marked async")),
            "{:?}",
            b.errors
        );
    }

    #[test]
    fn an_iterator_becomes_a_sequence_of_its_own() {
        let (b, ms) = bind(
            "using System.Collections.Generic; \
             class P { static IEnumerable<int> F() { yield return 1; yield return 2; } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let sm = b
            .types
            .iter()
            .position(|t| t.name.contains("d__"))
            .expect("a state machine");
        // Two methods named GetEnumerator and two named get_Current, with
        // different return types. C# cannot write that; IL can, and it is
        // what makes both interfaces satisfied without a MethodImpl row.
        let gets = b
            .methods
            .iter()
            .filter(|m| m.owner == sm && m.name == "GetEnumerator")
            .count();
        assert_eq!(gets, 2);
        let curs = b
            .methods
            .iter()
            .filter(|m| m.owner == sm && m.name == "get_Current")
            .count();
        assert_eq!(curs, 2);
        assert!(b.methods.iter().any(|m| m.owner == sm && m.name == "MoveNext"));
        // Only a method that is virtual implements an interface member.
        assert!(b
            .methods
            .iter()
            .filter(|m| m.owner == sm && m.name == "MoveNext")
            .all(|m| m.virtual_));
        let f = ms.iter().find(|m| b.methods[m.method].name == "F").unwrap();
        assert!(matches!(f.body[0], BStmt::Store { .. }));
    }

    #[test]
    fn an_iterators_locals_live_in_fields_too() {
        let (b, _) = bind(
            "using System.Collections.Generic; \
             class P { static IEnumerable<int> F(int n) { int i = 0; \
             while (i < n) { yield return i; i = i + 1; } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let sm = b.types.iter().position(|t| t.name.contains("d__")).unwrap();
        assert!(b.fields.iter().any(|f| f.owner == sm && f.name == "i"));
        assert!(b.fields.iter().any(|f| f.owner == sm && f.name == "n"));
    }

    #[test]
    fn a_yield_in_a_method_that_returns_nothing_sequence_like_is_refused() {
        let (b, _) = bind("class P { static int F() { yield return 1; } }");
        assert!(
            b.errors.iter().any(|e| e.contains("must return")),
            "{:?}",
            b.errors
        );
    }

    #[test]
    fn a_yield_inside_a_try_is_refused_rather_than_emitted() {
        // Resuming would be a branch INTO a protected region, which IL does
        // not allow at all.
        let (b, _) = bind(
            "using System; using System.Collections.Generic; \
             class P { static IEnumerable<int> F() { try { yield return 1; } \
             finally { Console.WriteLine(1); } } }",
        );
        assert!(
            b.errors.iter().any(|e| e.contains("cannot resume into a protected region")),
            "{:?}",
            b.errors
        );
    }

    #[test]
    fn a_catch_filter_is_kept_rather_than_widening_the_catch() {
        let (b, ms) = bind(
            "using System; class P { static void F() { try { } \
             catch (Exception e) when (e.Message == \"x\") { } } }",
        );
        assert!(b.errors.is_empty(), "{:?}", b.errors);
        let BStmt::Try { catches, .. } = &ms[0].body[0] else { panic!("a try") };
        assert!(
            catches[0].filter.is_some(),
            "dropping it catches what the source said not to catch"
        );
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
