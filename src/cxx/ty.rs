//! The C++ type system.
//!
//! SEPARATE FROM THE C ONE ON PURPOSE. `cc::ast::Types` is an arena of
//! layouts, and it is exactly right for what code generation needs to know:
//! how big a thing is, how it is aligned, where its members sit. It
//! deliberately drops the three facts C++ cannot drop -
//!
//!   - `const`, because in C++ it is part of the type: `f(int)` and
//!     `f(const int&)` are different functions, and the difference reaches
//!     the linker through the mangled name.
//!   - a REFERENCE, which is not a pointer in the language even though it is
//!     one in the object code.
//!   - a CLASS, which has bases, member functions and possibly a vtable.
//!
//! - so those live here, and a type is LOWERED to a `cc::ast::TypeId` when
//! code generation needs its layout. Nothing in this module knows a byte
//! count; `cc::ast::Types` answers every such question, which is why the
//! System V layout rules exist once in this project rather than twice.
//!
//! CV-QUALIFIERS ARE A WRAPPER RATHER THAN A FLAG. `const char *` is a
//! pointer to a const char and `char * const` is a const pointer to a char;
//! a boolean on a struct cannot tell those apart, and the mangling writes
//! them in opposite orders. `Const(Ptr(Char))` and `Ptr(Const(Char))` can.

use std::collections::BTreeMap;

use super::ast::Expr;

#[derive(Clone, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Ty {
    Void,
    Bool,
    /// Plain `char`, which is its own type in C++ - distinct from both
    /// `signed char` and `unsigned char`, and mangled differently.
    Char,
    SChar,
    UChar,
    Short,
    UShort,
    Int,
    UInt,
    Long,
    ULong,
    LongLong,
    ULongLong,
    Float,
    Double,
    /// `long double`, which IS A DISTINCT TYPE even though it is stored as a
    /// `double` here.
    ///
    /// The storage is the narrowing `cc::ast` already records - x86-64's
    /// 80-bit format needs its own code path. The TYPE cannot be collapsed
    /// with `double`, because `std::abs(double)` and `std::abs(long double)`
    /// are two overloads whose mangled names differ only in this: collapsing
    /// them made `bits/std_abs.h` emit `_ZN3std3absEd` twice, and the
    /// assembler refused the output.
    LongDouble,
    /// `decltype(nullptr)`, which is `std::nullptr_t` - A TYPE OF ITS OWN and
    /// not `void *`.
    ///
    /// `nullptr` used to be lowered as a `void *` zero, and that is wrong in
    /// the one direction the keyword exists for: `int *p = nullptr;` was
    /// refused as "cannot convert void* to int*", because a `void *` does NOT
    /// implicitly convert to another pointer in C++ - which is the difference
    /// from C and the reason `(int *)malloc(...)` has a cast in C++ code.
    ///
    /// Typing it `int` instead would compile that line and break two others:
    /// `int n = nullptr;` would be accepted, which C++ forbids, and an
    /// overload set of `f(int)` and `f(char *)` would pick the `int` where
    /// every other compiler picks the pointer. So it is its own type, which
    /// converts to any pointer and to `bool` and to nothing else.
    NullPtr,
    Ptr(Box<Ty>),
    /// `T&`. A pointer in the object code and not one in the language.
    Ref(Box<Ty>),
    /// `T&&`, which this compiler accepts and treats as `T&` for overload
    /// resolution: there is no move semantics here, so a program that depends
    /// on the difference gets a copy. Recorded rather than hidden.
    RvalueRef(Box<Ty>),
    Array(Box<Ty>, Option<u64>),
    Func(Box<FnTy>),
    /// A class, struct or union declared in this compilation.
    Class(usize),
    Enum(usize),
    Const(Box<Ty>),
    Volatile(Box<Ty>),
    /// `T` inside a template, by position. It never survives instantiation.
    Param(usize),
    /// A name a template body used that only an instantiation can resolve.
    Dependent(String),
    /// `__builtin_va_list`, which is `__va_list_tag[1]` on this ABI.
    ///
    /// It is a type the COMPILER provides, not the library: gcc's own
    /// `stdarg.h` uses the name unconditionally, so no variadic function can
    /// be compiled without it. The C compiler builds the real System V
    /// record and this lowers to the same one, because the day `va_arg`
    /// reads a field the offsets have to be right.
    VaList,
    /// A NON-TYPE TEMPLATE ARGUMENT: the value in `MemPoolT< sizeof(XMLElement) >`.
    ///
    /// It is not a type and it lives in the type enum because a template
    /// argument list holds types and values in the same positions. Standing
    /// it up as a type and hoping nobody read it as one was the previous
    /// arrangement - a numeric argument became `Dependent("16")` - and it
    /// meant the parameter could be named in a type position but never used
    /// as the VALUE it is, which is the only thing tinyxml2 does with it:
    /// `char itemData[ITEM_SIZE]` and `(4*1024)/ITEM_SIZE`.
    Value(i64),
}

#[derive(Clone, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct FnTy {
    pub ret: Ty,
    pub params: Vec<Ty>,
    pub variadic: bool,
}

impl Ty {
    /// The type without its top-level cv-qualifiers. Overload resolution asks
    /// this constantly, because `const int` and `int` are the same type for a
    /// by-value parameter and different ones behind a reference.
    pub fn bare(&self) -> &Ty {
        match self {
            Ty::Const(t) | Ty::Volatile(t) => t.bare(),
            other => other,
        }
    }

    pub fn is_const(&self) -> bool {
        match self {
            Ty::Const(_) => true,
            Ty::Volatile(t) => t.is_const(),
            _ => false,
        }
    }

    /// What a reference refers to, or the type itself.
    ///
    /// Every value in an expression goes through this: a reference is
    /// transparent in the language, so `r + 1` means `(*r) + 1` and the front
    /// end is where that becomes true.
    pub fn deref_ref(&self) -> &Ty {
        match self.bare() {
            Ty::Ref(t) | Ty::RvalueRef(t) => t,
            other => other,
        }
    }

    pub fn is_ref(&self) -> bool {
        matches!(self.bare(), Ty::Ref(_) | Ty::RvalueRef(_))
    }

    pub fn is_class(&self) -> bool {
        matches!(self.bare(), Ty::Class(_))
    }

    pub fn class_of(&self) -> Option<usize> {
        match self.deref_ref().bare() {
            Ty::Class(i) => Some(*i),
            _ => None,
        }
    }

    pub fn is_integer(&self) -> bool {
        matches!(
            self.bare(),
            Ty::Bool
                | Ty::Char
                | Ty::SChar
                | Ty::UChar
                | Ty::Short
                | Ty::UShort
                | Ty::Int
                | Ty::UInt
                | Ty::Long
                | Ty::ULong
                | Ty::LongLong
                | Ty::ULongLong
                | Ty::Enum(_)
        )
    }

    pub fn is_float(&self) -> bool {
        matches!(self.bare(), Ty::Float | Ty::Double | Ty::LongDouble)
    }

    pub fn is_arithmetic(&self) -> bool {
        self.is_integer() || self.is_float()
    }

    pub fn is_signed(&self) -> bool {
        matches!(
            self.bare(),
            Ty::Char | Ty::SChar | Ty::Short | Ty::Int | Ty::Long | Ty::LongLong | Ty::Enum(_)
        )
    }

    pub fn is_ptr(&self) -> bool {
        matches!(self.bare(), Ty::Ptr(_))
    }

    /// An integer or an enum - something whose value a constant expression
    /// can carry.
    pub fn is_integral(&self) -> bool {
        matches!(
            self.bare(),
            Ty::Bool
                | Ty::Char
                | Ty::SChar
                | Ty::UChar
                | Ty::Short
                | Ty::UShort
                | Ty::Int
                | Ty::UInt
                | Ty::Long
                | Ty::ULong
                | Ty::LongLong
                | Ty::ULongLong
                | Ty::Enum(_)
        )
    }

    /// What a pointer or an array addresses.
    pub fn target(&self) -> Option<&Ty> {
        match self.bare() {
            Ty::Ptr(t) | Ty::Array(t, _) => Some(t),
            _ => None,
        }
    }

    pub fn as_func(&self) -> Option<&FnTy> {
        match self.bare() {
            Ty::Func(f) => Some(f),
            Ty::Ptr(t) => t.as_func(),
            _ => None,
        }
    }

    /// An array decays to a pointer to its first element and a function to a
    /// pointer to itself, exactly as in C.
    pub fn decay(&self) -> Ty {
        match self.bare() {
            Ty::Array(of, _) => Ty::Ptr(of.clone()),
            Ty::Func(_) => Ty::Ptr(Box::new(self.bare().clone())),
            // A `va_list` IS `__va_list_tag[1]`, so it decays like the array
            // it is - which is why gcc's spelling is an array of one and not
            // a plain struct. A parameter of this type is a pointer, and
            // `va_start` wants that pointer.
            Ty::VaList => Ty::Ptr(Box::new(Ty::VaList)),
            _ => self.clone(),
        }
    }

    /// The integer rank, for the usual arithmetic conversions.
    fn rank(&self) -> u32 {
        match self.bare() {
            Ty::Bool => 1,
            Ty::Char | Ty::SChar | Ty::UChar => 2,
            Ty::Short | Ty::UShort => 3,
            Ty::Int | Ty::UInt | Ty::Enum(_) => 4,
            Ty::Long | Ty::ULong => 5,
            Ty::LongLong | Ty::ULongLong => 6,
            Ty::Float => 7,
            Ty::Double => 8,
            Ty::LongDouble => 9,
            _ => 0,
        }
    }

    /// Whether anything inside this type is still a template parameter.
    pub fn is_open(&self) -> bool {
        match self {
            Ty::Param(_) | Ty::Dependent(_) => true,
            Ty::Ptr(t)
            | Ty::Ref(t)
            | Ty::RvalueRef(t)
            | Ty::Array(t, _)
            | Ty::Const(t)
            | Ty::Volatile(t) => t.is_open(),
            Ty::Func(f) => f.ret.is_open() || f.params.iter().any(|p| p.is_open()),
            _ => false,
        }
    }

    /// Replace `Param(n)` with the argument it stands for.
    pub fn subst(&self, args: &[Ty]) -> Ty {
        match self {
            Ty::Param(i) => args.get(*i).cloned().unwrap_or_else(|| self.clone()),
            Ty::Ptr(t) => Ty::Ptr(Box::new(t.subst(args))),
            Ty::Ref(t) => Ty::Ref(Box::new(t.subst(args))),
            Ty::RvalueRef(t) => Ty::RvalueRef(Box::new(t.subst(args))),
            Ty::Array(t, n) => Ty::Array(Box::new(t.subst(args)), *n),
            Ty::Const(t) => Ty::Const(Box::new(t.subst(args))),
            Ty::Volatile(t) => Ty::Volatile(Box::new(t.subst(args))),
            Ty::Func(f) => Ty::Func(Box::new(FnTy {
                ret: f.ret.subst(args),
                params: f.params.iter().map(|p| p.subst(args)).collect(),
                variadic: f.variadic,
            })),
            other => other.clone(),
        }
    }
}

/// The usual arithmetic conversions, which C++ inherits unchanged from C.
pub fn usual(a: &Ty, b: &Ty) -> Ty {
    let (a, b) = (a.bare(), b.bare());
    if a.is_float() || b.is_float() {
        let r = a.rank().max(b.rank());
        return if r >= 9 {
            Ty::LongDouble
        } else if r >= 8 {
            Ty::Double
        } else {
            Ty::Float
        };
    }
    // Anything narrower than `int` promotes to `int` first.
    let pa = if a.rank() < 4 { Ty::Int } else { a.clone() };
    let pb = if b.rank() < 4 { Ty::Int } else { b.clone() };
    if pa == pb {
        return pa;
    }
    if pa.rank() != pb.rank() {
        return if pa.rank() > pb.rank() { pa } else { pb };
    }
    // Same rank: the unsigned one wins.
    if !pa.is_signed() {
        pa
    } else {
        pb
    }
}

/// HOW GOOD A CONVERSION IS, which is what overload resolution ranks.
///
/// Smaller is better, and `None` means there is no conversion at all. These
/// are the standard's categories collapsed to what this compiler can tell
/// apart: an exact match, then a qualification adjustment, then a promotion,
/// then an ordinary conversion, then a derived-to-base adjustment.
///
/// NOT the standard's full lattice. Where two candidates tie, the first
/// declared wins and that is recorded as a limit rather than presented as the
/// rule.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Rank {
    Exact,
    Qualify,
    Promote,
    Convert,
    ToBase,
}

pub struct Classes {
    pub list: Vec<Class>,
    pub enums: Vec<EnumDef>,
}

#[derive(Clone, Debug)]
pub struct Class {
    pub name: String,
    /// The namespaces and classes around it, outermost first. Mangling needs
    /// the whole path, and so does a diagnostic a person reads.
    pub scope: Vec<String>,
    /// Base classes, in declaration order. Single inheritance only - a second
    /// base is refused by name, because the second one's subobject is at a
    /// non-zero offset and every pointer conversion to it has to adjust.
    /// The class this one is nested INSIDE, where it is nested.
    ///
    /// `scope` is a list of NAMES, and a name is not enough when the
    /// enclosing class is a template instantiation: `MemPoolT<88>::Block` and
    /// `MemPoolT<40>::Block` have the same scope spelling and are different
    /// classes of different sizes. Mangling from the names alone gave both
    /// the same symbol, and the two `DynArray<Block*,10>` that follow from
    /// them collided - which the ASSEMBLER caught, as "already defined", and
    /// which would otherwise have been one class silently standing in for
    /// another.
    pub parent: Option<usize>,
    pub bases: Vec<usize>,
    /// THE RECORD FIELD INDEX OF EACH BASE SUBOBJECT, aligned with `bases`
    /// and filled in by `lower::layout_class`.
    ///
    /// It cannot be computed from `bases` alone: a vtable pointer may come
    /// first, and with several bases the index of the second one depends on
    /// how many came before it. Walking to a base by a GUESSED index is the
    /// mistake this field exists to make impossible - the guess was right for
    /// as long as there was one base.
    pub base_slots: Vec<usize>,
    pub fields: Vec<MemberVar>,
    /// Every member function, by index into the function table.
    pub methods: Vec<usize>,
    pub is_union: bool,
    pub complete: bool,
    /// The template arguments this class was instantiated with, if any.
    pub targs: Vec<Ty>,
    /// The PARAMETERS those arguments were given for, aligned with `targs`,
    /// so that a non-type argument can be written with its declared type -
    /// see `TParamTy`.
    pub tparams: Vec<TParamTy>,
    /// The name of the template it came from, for mangling.
    pub template: Option<String>,
    /// The functions in this class's PRIMARY vtable, in slot order. Empty
    /// when the class has no virtual function anywhere in its hierarchy.
    pub vslots: Vec<usize>,
    /// ONE GROUP PER POLYMORPHIC BASE AFTER THE PRIMARY ONE.
    ///
    /// A class with two polymorphic bases has two vtable pointers, because a
    /// caller holding a pointer to the second base has no way to reach the
    /// first one's: the two subobjects are at different offsets and the second
    /// pointer is what tells its holder where the object really begins. This
    /// is what makes multiple inheritance of interfaces work, and it is the
    /// piece that cannot be faked - a single table would be read through the
    /// wrong `this` by every call that came in through the second base.
    pub secondary: Vec<Secondary>,
    /// The record this class lowered to, once it has a layout.
    pub record: Option<crate::cc::ast::TypeId>,
    /// THE SAME RECORD, SIZED AS A BASE SUBOBJECT: its fields at the same
    /// offsets and its TAIL PADDING TAKEN OFF.
    ///
    /// The ABI lets a derived class put its own members in a non-POD base's
    /// tail padding, so `struct A { int n; virtual void f(); };` is sixteen
    /// bytes on its own - eight for the pointer, four for `n`, four of
    /// padding - and twelve as a base, with the derived class's first `int`
    /// at offset twelve. Giving the base subobject a type of exactly that
    /// size makes the ordinary layout rules produce the ordinary answer, AND
    /// makes a byte copy of the subobject copy twelve bytes rather than
    /// sixteen - which is the half that would otherwise overwrite the derived
    /// member every time a base was assigned.
    ///
    /// `None` for a POD class, whose tail padding is NOT reusable: C++03
    /// guaranteed that `memcpy` of a POD was the whole object, so the ABI
    /// keeps its full size as a base.
    pub as_base: Option<crate::cc::ast::TypeId>,
    /// A POD FOR THE PURPOSE OF LAYOUT - C++03's definition, which is what
    /// the ABI uses whatever the dialect: no base, no virtual function, no
    /// user-declared constructor, destructor or copy assignment, no private
    /// or protected non-static data member, and no non-static data member
    /// that is itself not one.
    pub pod_layout: bool,
}

/// A SECONDARY VTABLE GROUP: the table a non-primary base's subobject points
/// at, inside the derived class's own vtable object.
#[derive(Clone, Debug)]
pub struct Secondary {
    /// The base whose subobject holds the pointer to this group.
    pub base: usize,
    /// That subobject's offset in bytes. The group's offset-to-top is its
    /// negation, which is how `dynamic_cast` and a deleting destructor find
    /// the top of the object from a pointer into the middle of it.
    pub offset: u64,
    /// The function in each of the base's slots, as the derived class
    /// overrides them - the base's own where it does not.
    pub slots: Vec<usize>,
    /// Where this group's function pointers begin, in bytes from the start of
    /// the vtable object.
    pub at: u64,
}

#[derive(Clone, Debug)]
pub struct MemberVar {
    pub name: String,
    pub ty: Ty,
    /// DECLARED PRIVATE OR PROTECTED, which is not about what this compiler
    /// accepts - it enforces no access control - but about layout: a class
    /// with one is not a POD, and a non-POD base's tail padding is reusable.
    pub hidden: bool,
    /// Filled in by lowering: the field index in the lowered record, which is
    /// not the index here because a vtable pointer and a base subobject come
    /// first.
    pub slot: usize,
    /// THE DEFAULT MEMBER INITIALISER, `int a = 3;` written in the class body.
    ///
    /// It was parsed and thrown away here, which was G-49: the field existed,
    /// the `= 3` did not reach this struct, and `B b;` printed whatever was in
    /// the slot - 32764 on one run and 740348502 on another. Six shapes of it
    /// were measured and every one was silent, because nothing in the
    /// pipeline was ever asked for a value it did not have.
    ///
    /// It is the whole `Init` rather than an expression, so `int a = 3;`,
    /// `int a{3};` and `T a(x, y);` are one case: `crate::cxx::body` turns it
    /// into the same `(name, args)` pair a constructor's initialiser list
    /// produces, and the member is then built by the code that was already
    /// there.
    pub default_init: Option<crate::cxx::ast::Init>,
}

#[derive(Clone, Debug)]
pub struct EnumDef {
    pub name: String,
    pub scope: Vec<String>,
    pub values: Vec<(String, i64)>,
}

impl Class {
    /// The qualified name, as a person writes it.
    pub fn qualified(&self) -> String {
        let mut s = String::new();
        for p in &self.scope {
            s.push_str(p);
            s.push_str("::");
        }
        s.push_str(&self.name);
        if !self.targs.is_empty() {
            s.push('<');
            s.push_str(
                &self
                    .targs
                    .iter()
                    .map(name_of)
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            s.push('>');
        }
        s
    }
}

impl Classes {
    pub fn new() -> Classes {
        Classes { list: Vec::new(), enums: Vec::new() }
    }

    /// EVERY CLASS IN A HIERARCHY, the class itself first and then its bases,
    /// depth first and in the order they were written, with no repeats.
    ///
    /// DERIVED FIRST IS WHAT NAME LOOKUP NEEDS: a member declared in a
    /// derived class HIDES the base's, and the first hit in this order is the
    /// one that wins. Depth first, so `C : A, B` searches `A` and everything
    /// `A` derives from before it reaches `B` - which is the order the
    /// language specifies for an unqualified name, and the order that makes
    /// `C::f` hide `A::f` hide nothing of `B`'s.
    ///
    /// It used to follow `bases.first()` only, which was right for as long as
    /// a class could have one base and became silently wrong the day it could
    /// have two: a member of the SECOND base was not in the chain, so it was
    /// reported as not existing.
    pub fn chain(&self, i: usize) -> Vec<usize> {
        let mut out = Vec::new();
        self.walk(i, &mut out);
        out
    }

    fn walk(&self, i: usize, out: &mut Vec<usize>) {
        if out.contains(&i) {
            return;
        }
        out.push(i);
        for b in self.list[i].bases.clone() {
            self.walk(b, out);
        }
    }

    /// THE PRIMARY CHAIN: the class, its first base, its first base's first
    /// base, and so on.
    ///
    /// This is the ONE chain that shares an address with the class itself,
    /// and so the one the vtable pointer lives in: the ABI puts the primary
    /// base's subobject at offset zero and every other base after it. A
    /// second base's vptr is a DIFFERENT pointer at a non-zero offset.
    pub fn primary_chain(&self, i: usize) -> Vec<usize> {
        let mut out = vec![i];
        let mut at = i;
        while let Some(b) = self.list[at].bases.first().copied() {
            if out.contains(&b) {
                break;
            }
            out.push(b);
            at = b;
        }
        out
    }

    /// THE CLASSES TO STEP THROUGH to reach `to`'s subobject from an object of
    /// `from`, not counting `from` and ending with `to`.
    ///
    /// `None` when `to` is not a base of `from` at all. With one base per
    /// class this was a loop; with several it is a search, because `C : A, B`
    /// reaches `B` by a different route than `A` and the FIELD INDEX of each
    /// step differs even where the offset does not.
    pub fn base_path(&self, from: usize, to: usize) -> Option<Vec<usize>> {
        if from == to {
            return Some(Vec::new());
        }
        for b in self.list[from].bases.clone() {
            if let Some(mut rest) = self.base_path(b, to) {
                let mut out = vec![b];
                out.append(&mut rest);
                return Some(out);
            }
        }
        None
    }

    /// Whether `d` is `b` or derives from it.
    pub fn derives(&self, d: usize, b: usize) -> bool {
        self.chain(d).contains(&b)
    }

    /// Whether a class has a vtable of its own or inherits one.
    pub fn is_polymorphic(&self, i: usize) -> bool {
        !self.list[i].vslots.is_empty()
    }
}

impl Default for Classes {
    fn default() -> Self {
        Classes::new()
    }
}

/// A type as a person reads it, for a diagnostic.
pub fn name_of(t: &Ty) -> String {
    match t {
        Ty::Void => "void".into(),
        Ty::NullPtr => "std::nullptr_t".into(),
        Ty::Bool => "bool".into(),
        Ty::Char => "char".into(),
        Ty::SChar => "signed char".into(),
        Ty::UChar => "unsigned char".into(),
        Ty::Short => "short".into(),
        Ty::UShort => "unsigned short".into(),
        Ty::Int => "int".into(),
        Ty::UInt => "unsigned int".into(),
        Ty::Long => "long".into(),
        Ty::ULong => "unsigned long".into(),
        Ty::LongLong => "long long".into(),
        Ty::ULongLong => "unsigned long long".into(),
        Ty::Float => "float".into(),
        Ty::Double => "double".into(),
        Ty::LongDouble => "long double".into(),
        Ty::Ptr(t) => format!("{}*", name_of(t)),
        Ty::Ref(t) => format!("{}&", name_of(t)),
        Ty::RvalueRef(t) => format!("{}&&", name_of(t)),
        Ty::Array(t, Some(n)) => format!("{}[{n}]", name_of(t)),
        Ty::Array(t, None) => format!("{}[]", name_of(t)),
        Ty::Func(f) => format!(
            "{}({})",
            name_of(&f.ret),
            f.params.iter().map(name_of).collect::<Vec<_>>().join(", ")
        ),
        Ty::Class(i) => format!("class#{i}"),
        Ty::Enum(i) => format!("enum#{i}"),
        Ty::Const(t) => format!("const {}", name_of(t)),
        Ty::Volatile(t) => format!("volatile {}", name_of(t)),
        Ty::Param(i) => format!("!{i}"),
        Ty::Dependent(n) => n.clone(),
        Ty::Value(v) => format!("{v}"),
        Ty::VaList => "__builtin_va_list".into(),
    }
}

/// One declared function or member function.
#[derive(Clone, Debug)]
pub struct Func {
    /// The name as written: `set`, `operator+`, or the class's own name for a
    /// constructor.
    pub name: String,
    pub scope: Vec<String>,
    /// The class this is a member of.
    pub owner: Option<usize>,
    pub ret: Ty,
    pub params: Vec<(String, Ty)>,
    /// THE DEFAULT ARGUMENT of each parameter, aligned with `params` - so the
    /// `this` slot of a member function has `None` here like any other
    /// parameter without one.
    ///
    /// It is kept as SYNTAX rather than a value because a default is not
    /// always a constant: `int flags = 0` is, `const char* name = 0` is, and
    /// something that calls a function is not. It is bound at the CALL SITE,
    /// in the caller's scope - which differs from the language, where it is
    /// bound in the callee's. A default that names something only the callee
    /// can see therefore fails, loudly, at the call.
    pub defaults: Vec<Option<crate::cxx::ast::Expr>>,
    pub variadic: bool,
    pub is_static: bool,
    pub is_virtual: bool,
    pub is_ctor: bool,
    pub is_dtor: bool,
    /// A const member function: `this` is a pointer to const, and it is part
    /// of the mangled name.
    pub konst: bool,
    /// `extern "C"`, which means the name is NOT mangled.
    pub extern_c: bool,
    /// Emitted as a weak comdat group - see `cc::ast::Function::is_comdat`.
    pub inline: bool,
    pub body: Option<Vec<crate::cxx::ast::Stmt>>,
    /// The symbol the object file uses, filled in by `mangle`.
    pub symbol: String,
    /// Which vtable slot this overrides or occupies.
    pub vslot: Option<usize>,
    /// THE CLASS WHOSE TABLE `vslot` INDEXES, where it is not this function's
    /// own owner.
    ///
    /// An override of a SECONDARY base's virtual function keeps that base's
    /// slot number, because a call through a pointer to that base reads that
    /// base's table - and the derived class's primary table has no entry for
    /// it, which is what the ABI says and what lets a separately compiled
    /// caller agree. Without this the override was given a new slot at the
    /// end of the primary table, so a call through the derived type went to
    /// one slot and a call through the base to another.
    pub vbase: Option<usize>,
    /// The template parameters, where this is a template rather than a
    /// function. A template is never emitted; its instantiations are.
    pub tparams: Vec<TParamTy>,
    /// The arguments an instantiation was made with.
    pub targs: Vec<Ty>,
    /// THE SIGNATURE AS WRITTEN, kept for an instantiation's mangled name.
    ///
    /// `ret` and `params` hold what the arguments were substituted INTO, and
    /// that is what code generation needs. The ABI writes the name from the
    /// DECLARATION instead, with the template parameters still in it -
    /// `PT_`, not `PKc` - so the declaration has to survive instantiation.
    /// `None` for anything that is not a function template's instantiation.
    ///
    /// `pat_params` has NO `this`: it lines up with the parameters as the
    /// template wrote them, which is also what the ABI writes.
    pub pat_ret: Option<super::mangle::Pat>,
    pub pat_params: Option<Vec<super::mangle::Pat>>,
    /// A constructor's member initialiser list, kept because the body cannot
    /// be bound until the whole class is known.
    pub inits: Vec<(String, Vec<crate::cxx::ast::Expr>)>,
    pub loc: crate::cc::lex::Loc,
}

impl Func {
    /// The type of this function as a value, for a pointer to it.
    pub fn fn_ty(&self) -> Ty {
        Ty::Func(Box::new(FnTy {
            ret: self.ret.clone(),
            params: self.params.iter().map(|p| p.1.clone()).collect(),
            variadic: self.variadic,
        }))
    }

    pub fn qualified(&self) -> String {
        let mut s = String::new();
        for p in &self.scope {
            s.push_str(p);
            s.push_str("::");
        }
        s.push_str(&self.name);
        s
    }
}

/// A constant expression's value, for an array size or an enumerator.
pub fn fold(e: &Expr) -> Option<i64> {
    use super::ast::ExprKind as K;
    match &e.kind {
        K::Int(v) => Some(*v),
        K::IntSuffixed(v, _) => Some(*v),
        K::Bool(b) => Some(i64::from(*b)),
        K::Char(c) => Some(*c as i64),
        K::Cast(_, inner) | K::Paren(inner) => fold(inner),
        K::Unary(op, a) => apply_unary(op, fold(a)?),
        K::Binary(op, a, b) => apply_binary(op, fold(a)?, fold(b)?),
        K::Cond(c, a, b) => {
            if fold(c)? != 0 {
                fold(a)
            } else {
                fold(b)
            }
        }
        _ => None,
    }
}

/// THE ONE TABLE for what a constant unary operator means.
///
/// `fold` here and `Lower::const_eval` both need it. Two copies of an
/// operator table is two chances to disagree about `/` by zero or about
/// whether `>>` is arithmetic, and a constant that differs between the two
/// places a compiler folds it is a wrong program with no error.
pub fn apply_unary(op: &str, a: i64) -> Option<i64> {
    Some(match op {
        "-" => a.wrapping_neg(),
        "+" => a,
        "!" => i64::from(a == 0),
        "~" => !a,
        _ => return None,
    })
}

/// THE ONE TABLE for what a constant binary operator means. See `apply_unary`.
pub fn apply_binary(op: &str, x: i64, y: i64) -> Option<i64> {
    Some(match op {
        "+" => x.wrapping_add(y),
        "-" => x.wrapping_sub(y),
        "*" => x.wrapping_mul(y),
        "/" if y != 0 => x.wrapping_div(y),
        "%" if y != 0 => x.wrapping_rem(y),
        "<<" => x.wrapping_shl(y as u32),
        ">>" => x.wrapping_shr(y as u32),
        "&" => x & y,
        "|" => x | y,
        "^" => x ^ y,
        "<" => i64::from(x < y),
        "<=" => i64::from(x <= y),
        ">" => i64::from(x > y),
        ">=" => i64::from(x >= y),
        "==" => i64::from(x == y),
        "!=" => i64::from(x != y),
        "&&" => i64::from(x != 0 && y != 0),
        "||" => i64::from(x != 0 || y != 0),
        _ => return None,
    })
}

/// ONE TEMPLATE PARAMETER, RESOLVED: `ast::TParam` with its type looked up.
///
/// The type is what the ABI needs to write a non-type argument - `Li10E` for
/// an `int` parameter, `Lm10E` for an `unsigned long` one - and the presence
/// or absence of it is how a TYPE parameter is told from a non-type one when
/// a template's signature is mangled. See `ast::TParam` for what dropping it
/// cost.
#[derive(Clone, Debug)]
pub struct TParamTy {
    pub name: String,
    /// `None` for `class T`; the declared type for `int N`.
    pub ty: Option<Ty>,
}

/// The enumerators in scope, by name, so `Red` resolves without its enum.
pub type EnumScope = BTreeMap<String, (i64, usize)>;
