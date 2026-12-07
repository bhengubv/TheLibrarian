//! The C# syntax tree.
//!
//! Deliberately close to the grammar rather than desugared: a `foreach` is a
//! `foreach`, not a `while` over an enumerator, because lowering is a separate
//! pass with its own module and a tree that has already been rewritten cannot
//! be re-read.
//!
//! Types are held as SYNTAX, not as resolved symbols. `List<int>` is a name
//! with an argument until the binder looks it up, for the reason
//! [`crate::cs::lex`] keeps numbers as text: resolution needs a scope, and the
//! parser has none.

#[derive(Clone, Debug, PartialEq)]
pub enum TypeRef {
    /// `int`, `string`, `List<int>`, `System.Collections.Generic.List<int>`.
    Named { path: Vec<String>, args: Vec<TypeRef> },
    Array { of: Box<TypeRef>, rank: usize },
    Nullable(Box<TypeRef>),
    Pointer(Box<TypeRef>),
    /// `var`: a type the binder infers from the initialiser.
    Inferred,
    Void,
}

impl TypeRef {
    pub fn simple(name: &str) -> TypeRef {
        TypeRef::Named {
            path: vec![name.to_string()],
            args: Vec::new(),
        }
    }
    pub fn name(&self) -> String {
        match self {
            TypeRef::Named { path, args } => {
                let base = path.join(".");
                if args.is_empty() {
                    base
                } else {
                    let inner: Vec<String> = args.iter().map(|a| a.name()).collect();
                    format!("{base}<{}>", inner.join(","))
                }
            }
            TypeRef::Array { of, rank } => format!("{}[{}]", of.name(), ",".repeat(rank - 1)),
            TypeRef::Nullable(t) => format!("{}?", t.name()),
            TypeRef::Pointer(t) => format!("{}*", t.name()),
            TypeRef::Inferred => "var".to_string(),
            TypeRef::Void => "void".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Lit {
    Int(String),
    Real(String),
    Str(String),
    Char(char),
    Bool(bool),
    Null,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Lit(Lit),
    /// A bare name. Could be a local, a parameter, a field, a type or a
    /// namespace — the binder decides.
    Name(String),
    /// `a.b`. Member access and qualified names are the same syntax.
    Member { of: Box<Expr>, name: String },
    Call { callee: Box<Expr>, args: Vec<Arg> },
    Index { of: Box<Expr>, args: Vec<Expr> },
    New { ty: TypeRef, args: Vec<Arg>, init: Vec<Expr> },
    /// `new[] { 1, 2 }` and `new int[3]`.
    NewArray { of: TypeRef, sizes: Vec<Expr>, items: Vec<Expr> },
    Unary { op: String, of: Box<Expr> },
    /// `x++` and `x--`, which differ from the prefix forms in their value.
    PostIncr { op: String, of: Box<Expr> },
    Binary { op: String, l: Box<Expr>, r: Box<Expr> },
    Assign { op: String, target: Box<Expr>, value: Box<Expr> },
    Ternary { cond: Box<Expr>, then: Box<Expr>, other: Box<Expr> },
    Cast { to: TypeRef, of: Box<Expr> },
    /// `x is T`, `x is T name`.
    Is { of: Box<Expr>, ty: TypeRef, bind: Option<String> },
    As { of: Box<Expr>, ty: TypeRef },
    TypeOf(TypeRef),
    Default(Option<TypeRef>),
    This,
    Base,
    Lambda { params: Vec<Param>, body: LambdaBody },
    /// `$"..."` after the parser has parsed each hole.
    Interp { parts: Vec<String>, holes: Vec<Expr> },
    /// `a?.b` and `a?[i]`: the whole chain is null-conditional.
    Conditional { of: Box<Expr>, then: Box<Expr> },
    /// `await e`, which is a resumption point and not an operator.
    Await(Box<Expr>),
}

#[derive(Clone, Debug)]
pub struct Arg {
    /// `f(name: 1)`.
    pub name: Option<String>,
    /// `ref`, `out`, `in`.
    pub modifier: Option<String>,
    pub value: Expr,
}

#[derive(Clone, Debug)]
pub enum LambdaBody {
    Expr(Box<Expr>),
    Block(Vec<Stmt>),
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Local { ty: TypeRef, name: String, init: Option<Expr> },
    Expr(Expr),
    Return(Option<Expr>),
    If { cond: Expr, then: Box<Stmt>, other: Option<Box<Stmt>> },
    While { cond: Expr, body: Box<Stmt> },
    DoWhile { body: Box<Stmt>, cond: Expr },
    For { init: Vec<Stmt>, cond: Option<Expr>, step: Vec<Expr>, body: Box<Stmt> },
    ForEach { ty: TypeRef, name: String, over: Expr, body: Box<Stmt> },
    Block(Vec<Stmt>),
    /// ONE DECLARATION STATEMENT WITH SEVERAL DECLARATORS. A LIST, AND NOT A
    /// SCOPE.
    ///
    /// `int p = 3, q = 4;` was returned as a `Block`, and a block is a
    /// scope: both locals were declared inside it and neither existed at the
    /// semicolon, so the next line read `p` as undeclared. The declarators
    /// have to stay in the scope the statement is written in.
    Decls(Vec<Stmt>),
    Break,
    Continue,
    Throw(Option<Expr>),
    Try { body: Vec<Stmt>, catches: Vec<Catch>, finally: Option<Vec<Stmt>> },
    Switch { on: Expr, sections: Vec<SwitchSection> },
    /// `using (var x = ...) { }` — held as syntax; lowering turns it into
    /// try/finally.
    Using { ty: TypeRef, name: String, init: Expr, body: Box<Stmt> },
    Lock { on: Expr, body: Box<Stmt> },
    /// `yield return e;`, or `yield break;` with nothing.
    Yield(Option<Expr>),
    Empty,
}

#[derive(Clone, Debug)]
pub struct Catch {
    pub ty: Option<TypeRef>,
    pub name: Option<String>,
    /// `catch (E e) when (cond)`. It decides whether this clause handles the
    /// exception at all, so dropping it makes the catch broader - which is a
    /// wrong answer, not a narrower one.
    pub filter: Option<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub struct SwitchSection {
    /// Empty means `default:`.
    pub labels: Vec<Option<Expr>>,
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub ty: TypeRef,
    pub name: String,
    pub modifier: Option<String>,
    pub default: Option<Expr>,
}

#[derive(Clone, Debug, Default)]
pub struct Modifiers {
    pub public: bool,
    pub private: bool,
    pub protected: bool,
    pub internal: bool,
    pub static_: bool,
    pub abstract_: bool,
    pub virtual_: bool,
    pub override_: bool,
    pub sealed: bool,
    pub readonly: bool,
    pub const_: bool,
    pub partial: bool,
    pub async_: bool,
    pub extern_: bool,
    pub unsafe_: bool,
}

impl Modifiers {
    pub fn set(&mut self, word: &str) -> bool {
        match word {
            "public" => self.public = true,
            "private" => self.private = true,
            "protected" => self.protected = true,
            "internal" => self.internal = true,
            "static" => self.static_ = true,
            "abstract" => self.abstract_ = true,
            "virtual" => self.virtual_ = true,
            "override" => self.override_ = true,
            "sealed" => self.sealed = true,
            "readonly" => self.readonly = true,
            "const" => self.const_ = true,
            "partial" => self.partial = true,
            "async" => self.async_ = true,
            "extern" => self.extern_ = true,
            "unsafe" => self.unsafe_ = true,
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Debug)]
pub enum Member {
    Field { mods: Modifiers, ty: TypeRef, name: String, init: Option<Expr> },
    Method {
        mods: Modifiers,
        ret: TypeRef,
        name: String,
        type_params: Vec<String>,
        params: Vec<Param>,
        /// `None` for abstract, interface and extern members.
        body: Option<Vec<Stmt>>,
    },
    Ctor { mods: Modifiers, params: Vec<Param>, body: Vec<Stmt>, chain: Option<(bool, Vec<Arg>)> },
    /// A property, with its accessors as written. Auto-properties have `None`
    /// bodies and the binder synthesises a backing field.
    Property {
        mods: Modifiers,
        ty: TypeRef,
        name: String,
        get: Option<Option<Vec<Stmt>>>,
        set: Option<Option<Vec<Stmt>>>,
        init: Option<Expr>,
    },
    /// A nested type.
    Type(TypeDecl),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeKind {
    Class,
    Struct,
    Interface,
    Enum,
    /// `delegate int F(int x);` - a class with two methods the RUNTIME
    /// implements, which is why it has no members of its own here.
    Delegate,
}

#[derive(Clone, Debug)]
pub struct TypeDecl {
    pub kind: TypeKind,
    pub mods: Modifiers,
    pub name: String,
    pub type_params: Vec<String>,
    /// Base class and interfaces, undistinguished: which is which needs the
    /// binder, because only a lookup tells a class from an interface.
    pub bases: Vec<TypeRef>,
    pub members: Vec<Member>,
    /// Enum members, in order, with their explicit values where given.
    pub enum_values: Vec<(String, Option<Expr>)>,
    /// A delegate's signature: what `Invoke` returns and takes.
    pub delegate_sig: Option<(TypeRef, Vec<Param>)>,
}

#[derive(Clone, Debug)]
pub struct Unit {
    pub usings: Vec<Using>,
    pub namespace: Vec<String>,
    pub types: Vec<TypeDecl>,
}

#[derive(Clone, Debug)]
pub struct Using {
    pub path: Vec<String>,
    /// `using X = A.B;`
    pub alias: Option<String>,
    pub static_: bool,
}
