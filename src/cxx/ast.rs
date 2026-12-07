//! The C++ syntax tree.
//!
//! UNTYPED, unlike the C parser's. C can be parsed without a second pass only
//! because its grammar needs the symbol table anyway; C++ needs the table and
//! then needs to come back, because a member function's body may name a
//! member declared below it:
//!
//!     struct C { int f() { return n; } int n; };
//!
//! `n` is in scope throughout the class, so a body cannot be typed when it is
//! read. Every body is therefore kept as syntax and bound after the whole
//! class is known - which is also exactly what a template needs, so the same
//! mechanism serves both.
//!
//! TYPES ARE SYNTAX HERE TOO. `List<T>::iterator` is a path with an argument
//! until something resolves it, for the same reason.

use crate::cc::lex::Loc;

use super::ty::Ty;

/// A type as written, before anything resolves it.
#[derive(Clone, Debug)]
pub enum TypeExpr {
    /// `unsigned long`, `int`, `bool` - a built-in spelled out.
    Builtin(Ty),
    /// `A::B<int>::C` - a qualified name with template arguments at any step.
    Path(Vec<PathStep>),
    Ptr(Box<TypeExpr>),
    Ref(Box<TypeExpr>),
    RvalueRef(Box<TypeExpr>),
    Array(Box<TypeExpr>, Option<Box<Expr>>),
    Const(Box<TypeExpr>),
    Volatile(Box<TypeExpr>),
    /// `auto`, which takes its type from the initialiser.
    Auto,
    /// `decltype(e)`.
    DeclType(Box<Expr>),
    Func { ret: Box<TypeExpr>, params: Vec<TypeExpr>, variadic: bool },
    /// A NON-TYPE TEMPLATE ARGUMENT - `MemPoolT< sizeof(XMLElement) >` - which
    /// shares the argument list with real types and so shares this enum with
    /// them. Lowering folds it to a constant; it appears nowhere else.
    Value(Box<Expr>),
}

/// ONE TEMPLATE PARAMETER, AS WRITTEN, with the declared type of a non-type
/// one kept.
///
/// `template <class T, int N>` is two of these: `T` with no type, and `N`
/// with `int`. The type was READ AND DROPPED here for a long time, and that
/// one discarded word is what made every function template's mangled name
/// diverge from every other compiler's. Two things need it:
///
///   - the ABI writes a non-type argument as `L <type> <value> E`, so `10`
///     is `Li10E` for an `int` parameter and `Lm10E` for an `unsigned long`
///     one. With the type gone, the sign was all that was left to guess
///     from, and the guess was `m` for everything non-negative.
///   - the parameter has to be told apart from a TYPE parameter when the
///     signature is mangled, because a type parameter is written `T_` and a
///     non-type one, in an argument list, `X T0_ E`.
#[derive(Clone, Debug)]
pub struct TParam {
    pub name: String,
    /// `None` for `class T` / `typename T`; the written type for `int N`.
    pub ty: Option<TypeExpr>,
}

#[derive(Clone, Debug)]
pub struct PathStep {
    pub name: String,
    pub args: Vec<TypeExpr>,
    /// Whether the step was written with `<>` at all, which tells
    /// `List<int>` from a class called `List`.
    pub had_args: bool,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(i64),
    /// AN INTEGER LITERAL WHOSE SUFFIX NAMES ITS TYPE: `0UL`, `1LL`, `7L`.
    ///
    /// The suffix is not decoration. `all == ~0UL` compares a 64-bit value
    /// against `~0`, and reading `0UL` as a 32-bit `unsigned` made the
    /// comparison false - the kind of wrong answer that no error reports.
    IntSuffixed(i64, Ty),
    /// The literal's own text kept, so a `u`, `L` or `LL` suffix can pick the
    /// type without re-lexing.
    UInt(u64),
    Float(f64, bool),
    Str(Vec<u8>),
    Char(char),
    Bool(bool),
    NullPtr,
    /// A name, possibly qualified: `x`, `C::k`, `std::cout`.
    Name(Vec<PathStep>),
    This,
    Paren(Box<Expr>),
    Unary(String, Box<Expr>),
    PostIncDec(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Assign(String, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Comma(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    /// `a.b` and `a->b`, which differ only in whether the base is a pointer.
    Member { of: Box<Expr>, arrow: bool, name: String, args: Vec<TypeExpr>, had_args: bool },
    /// `(T)e`, `static_cast<T>(e)`, `T(e)` - all of them a conversion.
    Cast(TypeExpr, Box<Expr>),
    /// `reinterpret_cast` and `const_cast`, which do nothing to the bytes.
    Reinterpret(TypeExpr, Box<Expr>),
    SizeofType(TypeExpr),
    SizeofExpr(Box<Expr>),
    /// `new T(args)` and `new T[n]`.
    New {
        ty: TypeExpr,
        args: Vec<Expr>,
        count: Option<Box<Expr>>,
        /// `new (p) T(args)` - A PLACEMENT NEW, whose single argument is the
        /// address the object is built at. It allocates nothing: the
        /// standard's `operator new(size_t, void*)` returns its second
        /// argument and is declared inline in `<new>`, so there is no symbol
        /// to call and the lowering IS the pointer.
        place: Option<Box<Expr>>,
    },
    Delete { of: Box<Expr>, array: bool },
    /// `T{...}` and `{...}` as an initialiser.
    Braced(Vec<Expr>),
    /// `throw e`, or a bare `throw` inside a catch.
    Throw(Option<Box<Expr>>),
    /// `[captures](params) mutable -> R { body }`.
    ///
    /// BOXED because it carries a whole function. An `ExprKind` is cloned
    /// everywhere - every template instantiation copies the syntax it
    /// substitutes into - and putting a parameter list, a return type and a
    /// statement list inline would make the enum as large as its largest
    /// member for every expression in the tree.
    Lambda(Box<Lambda>),
}

/// WHAT ONE CAPTURE NAMES AND HOW IT IS HELD.
///
/// A by-copy capture becomes a data member of the closure's own type; a
/// by-reference capture becomes a member of reference type, which this
/// compiler already stores as a pointer and reads through - see
/// `exprs::field_place`. That is why a lambda needs no new kind of storage:
/// the closure is a class, and a class is a thing this compiler has.
#[derive(Clone, Debug)]
pub struct Capture {
    pub name: String,
    pub by_ref: bool,
    /// `[this]`, which captures the enclosing object rather than a variable.
    pub is_this: bool,
    pub loc: Loc,
}

/// THE DEFAULT THE INTRODUCER OPENED WITH: `[=]` or `[&]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptureDefault {
    Copy,
    Ref,
}

#[derive(Clone, Debug)]
pub struct Lambda {
    /// The captures written by name, in the order written.
    pub captures: Vec<Capture>,
    /// `=` or `&` at the head of the introducer, which captures whatever the
    /// body names and the enclosing function owns.
    pub default: Option<CaptureDefault>,
    pub params: Vec<Param>,
    pub variadic: bool,
    /// The trailing `-> R`. `None` means the type is deduced from the body's
    /// first `return`.
    pub ret: Option<TypeExpr>,
    pub body: Vec<Stmt>,
    /// `mutable`, which drops the `const` from the closure's `operator()` so
    /// a by-copy capture can be written.
    pub mutable: bool,
    pub loc: Loc,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub loc: Loc,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Expr(Expr),
    /// One declarator of a declaration statement. `int a = 1, b = 2;` is two.
    Local {
        ty: TypeExpr,
        name: String,
        /// `= e`, or `(a, b)` for a constructor call, or `{a, b}`.
        init: Option<Init>,
        is_static: bool,
    },
    Return(Option<Expr>),
    If { cond: Box<Stmt>, then: Box<Stmt>, other: Option<Box<Stmt>> },
    While { cond: Box<Stmt>, body: Box<Stmt> },
    DoWhile { body: Box<Stmt>, cond: Expr },
    For {
        init: Option<Box<Stmt>>,
        cond: Option<Expr>,
        step: Option<Expr>,
        body: Box<Stmt>,
    },
    /// `for (T x : e)`, which lowers to the iterator pattern or an index loop.
    RangeFor { ty: TypeExpr, name: String, over: Expr, body: Box<Stmt> },
    Switch { on: Expr, body: Box<Stmt> },
    Case(Option<Expr>, Box<Stmt>),
    Block(Vec<Stmt>),
    /// ONE DECLARATION STATEMENT WITH SEVERAL DECLARATORS: `int p = 10, q =
    /// 20;`. A LIST, AND NOT A SCOPE.
    ///
    /// It was a `Block`, and a block is a scope - so every name a
    /// multi-declarator declaration introduced died at the semicolon that
    /// ended it. `int p = 10, q = 20;` followed by a use of `p` reported `p`
    /// as undeclared, two lines from a declaration that was plainly there,
    /// and the one-declarator form of the same line worked. Destructors were
    /// the worse half: `Tracked a, b;` ran both at the semicolon, so the
    /// objects were dead for the whole function that went on to use them, and
    /// nothing said so.
    Decls(Vec<Stmt>),
    Break,
    Continue,
    Goto(String),
    Label(String, Box<Stmt>),
    Try { body: Vec<Stmt>, catches: Vec<Catch> },
    Empty,
    /// A MEMBER FUNCTION BODY NOT YET PARSED, as a half-open token range.
    ///
    /// A member function's body is parsed in the COMPLETE-CLASS CONTEXT: it
    /// sees every member of its class, including the ones written after it.
    /// `MemPoolT::Alloc` uses a nested `union Item` declared eighty lines
    /// below it, which is ordinary C++ and which a parser that reads bodies
    /// where it finds them cannot resolve. So the tokens are set aside here
    /// and parsed when the closing brace of the class is reached, with the
    /// class's scope still open. A `Deferred` that survives into lowering is
    /// a bug in the parser, and lowering says so rather than ignoring it.
    Deferred(usize, usize),
}

/// How a declaration initialises what it declares.
#[derive(Clone, Debug)]
pub enum Init {
    /// `= e`
    Eq(Expr),
    /// `(a, b)` - a constructor's arguments.
    Paren(Vec<Expr>),
    /// `{a, b}`
    Brace(Vec<Expr>),
}

#[derive(Clone, Debug)]
pub struct Catch {
    /// `catch (...)` has no type.
    pub ty: Option<TypeExpr>,
    pub name: Option<String>,
    pub body: Vec<Stmt>,
}

/// One member of a class, as written.
#[derive(Clone, Debug)]
pub enum Member {
    Field { ty: TypeExpr, name: String, init: Option<Init>, is_static: bool },
    Method(FnDecl),
    /// A nested type.
    Class(ClassDecl),
    Enum(EnumDecl),
    /// `typedef` and `using X = Y;`
    Alias { name: String, ty: TypeExpr },
    /// `public:`, `private:` or `protected:`, carrying WHICH.
    ///
    /// It used to carry nothing, on the grounds that access control changes
    /// nothing this compiler emits. That is true of what it ACCEPTS - this
    /// compiler does not enforce access - and false of LAYOUT: a class with a
    /// private or protected non-static data member is not a POD for the
    /// purpose of layout, and a non-POD base's tail padding is reusable by
    /// the class that derives from it. So the keyword decides a size, and
    /// dropping it made every such size differ from every other compiler's.
    Access(Access),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Public,
    Protected,
    Private,
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    /// IMPLICITLY OR EXPLICITLY INLINE: defined inside its class, declared
    /// `inline`, or a template. Such a definition is emitted by every unit
    /// that uses it and merged by the linker - see `cc::ast::Function::is_comdat`.
    pub inline: bool,
    pub name: String,
    pub ret: TypeExpr,
    pub params: Vec<Param>,
    pub variadic: bool,
    pub body: Option<Vec<Stmt>>,
    pub is_static: bool,
    pub is_virtual: bool,
    pub is_ctor: bool,
    pub is_dtor: bool,
    pub konst: bool,
    pub is_override: bool,
    pub is_pure: bool,
    pub extern_c: bool,
    pub tparams: Vec<TParam>,
    /// A constructor's member initialiser list: `: a(1), b(2)`.
    pub inits: Vec<(String, Vec<Expr>)>,
    /// The class this definition belongs to, written out of line as
    /// `void C::f() { }`.
    pub qualifier: Vec<String>,
    /// THE SYMBOL AN `__asm__` LABEL GAVE THIS DECLARATION.
    ///
    /// `extern int fscanf (...) __asm__ ("" "__isoc99_fscanf");` declares
    /// `fscanf` and says the object file must name `__isoc99_fscanf`. It is
    /// glibc's redirection mechanism, and `stdio.h` uses it for most of the
    /// scanf family. Skipping the label would compile and link - the two
    /// symbols usually resolve to each other - and would call the wrong
    /// function wherever they do not.
    pub asm_label: Option<String>,
    pub loc: Loc,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub ty: TypeExpr,
    pub name: Option<String>,
    pub default: Option<Expr>,
}

#[derive(Clone, Debug)]
pub struct ClassDecl {
    pub name: String,
    pub is_union: bool,
    /// Written `class` rather than `struct`, which is the DEFAULT ACCESS of
    /// its members and so, through the POD rule, part of its layout.
    pub is_class: bool,
    pub bases: Vec<TypeExpr>,
    pub members: Vec<Member>,
    pub tparams: Vec<TParam>,
    /// A forward declaration, `class C;`, with no body.
    pub forward: bool,
    /// The arguments of an EXPLICIT SPECIALISATION: `template<> struct
    /// __byte_operand<bool> { ... }` carries `[bool]` here. `None` is the
    /// ordinary case, a primary template or a plain class.
    pub spec: Option<Vec<TypeExpr>>,
    pub loc: Loc,
}

#[derive(Clone, Debug)]
pub struct EnumDecl {
    pub name: String,
    pub values: Vec<(String, Option<Expr>)>,
    pub loc: Loc,
}

/// One top-level item.
#[derive(Clone, Debug)]
pub enum Item {
    Class(ClassDecl),
    Enum(EnumDecl),
    Function(FnDecl),
    Var {
        ty: TypeExpr,
        name: String,
        init: Option<Init>,
        is_static: bool,
        is_extern: bool,
        /// The `C::` a qualified declarator carried: `const char*
        /// XMLUtil::writeBoolTrue = "true";` is the DEFINITION of a static
        /// data member declared inside the class, not a new object.
        qualifier: Vec<String>,
        /// An INLINE VARIABLE - C++17's `inline constexpr int x = 1;` - which
        /// every unit that includes the header defines and the linker merges.
        /// tinyxml2 writes four.
        inline: bool,
    },
    Alias { name: String, ty: TypeExpr },
    Namespace { name: String, items: Vec<Item> },
    /// `using namespace std;` and `using std::cout;`
    Using { path: Vec<String>, whole_namespace: bool },
}

/// ONE DECLARATION OF THE PUBLISHED SURFACE, as the parser saw it.
///
/// The C parser publishes a row carrying a resolved type, because its tree is
/// typed as it goes. This one cannot. `List<T>::iterator` is a path until
/// something resolves it, a template is not resolved at all until it is
/// instantiated, and the tree everything lowers to is the C one, which has no
/// `const`, no `T&` and no notion of a class. A row rendered through it would
/// make `void f(const T&)` and `void f(T*)` identical: two overloads, two
/// symbols, one key, and a change that reaches a dependent without moving
/// anything.
///
/// So a C++ row is keyed on the declaration's TOKENS. That is coarser than a
/// rendering of a type - renaming a parameter moves the key where it need not,
/// which costs a rebuild nobody needed - and it is sound, which comes first. A
/// changed field, base, default argument, inline body or template all move it.
/// Comments and indentation are not tokens, so they move nothing.
#[derive(Clone, Debug)]
pub struct SurfaceRow {
    /// Every name a unit could write to reach this declaration. Empty is a
    /// refusal rather than an omission, and those are counted instead.
    pub names: Vec<String>,
    /// The digest of this declaration's tokens. No file and no line: a
    /// declaration that moved down a header has not changed.
    pub digest: String,
    /// Declared in the file being compiled rather than in a header.
    pub is_unit: bool,
    /// Every identifier this declaration writes, which is what closes the use
    /// set: a class whose field is a `Node*` depends on `Node`.
    pub mentions: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Unit {
    pub items: Vec<Item>,
    /// The published surface, one row per declaration, in the order seen.
    /// Filled by the SAME parse that produces the tree.
    pub surface: Vec<SurfaceRow>,
    /// Declarations with no name a unit could cite, counted rather than
    /// recorded: nothing can cite them, so nothing can be excluded from them.
    pub anon: usize,
    /// Every identifier the file being compiled writes itself, which is the
    /// seed of the use set. Taken from the token stream for the reason the C
    /// parser takes it from there: a function a unit CALLS appears in no
    /// declaration of the unit's own.
    pub mentions: Vec<String>,
}
