//! Types and the syntax tree.
//!
//! TYPES LIVE IN AN ARENA AND ARE REFERRED TO BY `TypeId`, not by `Box`. C has
//! self-referential types -
//!
//!     struct node { struct node *next; };
//!
//! - so a tree of owned boxes cannot represent them without reference counting
//! and interior mutability. An arena makes the cycle an ordinary integer, makes
//! a type cheap to copy, and makes structural comparison a matter of walking
//! two ids rather than two graphs.
//!
//! SIZES ARE THE x86-64 System V ones, because that is the only target. They
//! are written down here rather than computed from the host, so that a cross
//! compile cannot silently inherit the wrong ones - and because a size that
//! depends on the machine running the compiler is exactly the kind of ambient
//! fact `identity.rs` exists to refuse.

use std::collections::HashMap;

use super::lex::Loc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct TypeId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IntKind {
    Bool,
    Char,
    Short,
    Int,
    Long,
    LongLong,
}

impl IntKind {
    pub fn bytes(self) -> u64 {
        match self {
            IntKind::Bool | IntKind::Char => 1,
            IntKind::Short => 2,
            IntKind::Int => 4,
            IntKind::Long | IntKind::LongLong => 8,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: Option<String>,
    pub ty: TypeId,
}

#[derive(Clone, Debug)]
pub struct FuncTy {
    pub ret: TypeId,
    pub params: Vec<Param>,
    pub variadic: bool,
    /// `f()` in C is a function with an unspecified parameter list, which is
    /// not the same as `f(void)`. Keeping the difference matters because an old
    /// declaration without a prototype must not make a later call an error.
    pub has_proto: bool,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub ty: TypeId,
    pub offset: u64,
    /// `int x : 3` - width in bits, and the bit offset within the storage unit.
    pub bit_width: Option<u32>,
    pub bit_offset: u32,
}

#[derive(Clone, Debug)]
pub struct Record {
    pub name: Option<String>,
    pub is_union: bool,
    pub fields: Vec<Field>,
    pub size: u64,
    pub align: u64,
    /// False until the body is seen. `struct s;` then `struct s { ... };` is
    /// one type that becomes complete, and a pointer to it is legal in between.
    pub complete: bool,
}

#[derive(Clone, Debug)]
pub struct EnumDef {
    pub name: Option<String>,
    pub values: Vec<(String, i64)>,
    pub complete: bool,
}

#[derive(Clone, Debug)]
pub enum TyKind {
    Void,
    Int(IntKind, bool),
    /// 4 or 8 bytes: `float` and `double`. `long double` is mapped to `double`,
    /// which is a deliberate narrowing recorded here rather than pretended
    /// away: x86-64's 80-bit format needs its own code path and nothing in
    /// this project's fixtures uses it.
    Float(u64),
    Ptr(TypeId),
    /// `None` is an incomplete array - `int a[]` as a parameter or an extern.
    Array(TypeId, Option<u64>),
    Func(FuncTy),
    Record(usize),
    Enum(usize),
}

pub struct Types {
    kinds: Vec<TyKind>,
    pub records: Vec<Record>,
    pub enums: Vec<EnumDef>,
    /// Interning for the types with no payload, so `int` is one id everywhere
    /// and `ty == ty` is a useful question.
    simple: HashMap<String, TypeId>,
    ptrs: HashMap<TypeId, TypeId>,
}

pub const VOID: TypeId = TypeId(0);

impl Types {
    pub fn new() -> Types {
        let mut t = Types {
            kinds: vec![TyKind::Void],
            records: Vec::new(),
            enums: Vec::new(),
            simple: HashMap::new(),
            ptrs: HashMap::new(),
        };
        t.simple.insert("void".into(), VOID);
        t
    }

    pub fn kind(&self, id: TypeId) -> &TyKind {
        &self.kinds[id.0 as usize]
    }

    pub fn add(&mut self, k: TyKind) -> TypeId {
        self.kinds.push(k);
        TypeId((self.kinds.len() - 1) as u32)
    }

    pub fn int(&mut self, k: IntKind, signed: bool) -> TypeId {
        let key = format!("i{:?}{}", k, signed);
        if let Some(id) = self.simple.get(&key) {
            return *id;
        }
        let id = self.add(TyKind::Int(k, signed));
        self.simple.insert(key, id);
        id
    }

    pub fn float(&mut self, bytes: u64) -> TypeId {
        let key = format!("f{bytes}");
        if let Some(id) = self.simple.get(&key) {
            return *id;
        }
        let id = self.add(TyKind::Float(bytes));
        self.simple.insert(key, id);
        id
    }

    pub fn ptr(&mut self, to: TypeId) -> TypeId {
        if let Some(id) = self.ptrs.get(&to) {
            return *id;
        }
        let id = self.add(TyKind::Ptr(to));
        self.ptrs.insert(to, id);
        id
    }

    pub fn array(&mut self, of: TypeId, n: Option<u64>) -> TypeId {
        self.add(TyKind::Array(of, n))
    }

    pub fn int_t(&mut self) -> TypeId {
        self.int(IntKind::Int, true)
    }

    pub fn char_t(&mut self) -> TypeId {
        // Plain `char` is signed on x86-64 System V.
        self.int(IntKind::Char, true)
    }

    pub fn long_t(&mut self) -> TypeId {
        self.int(IntKind::Long, true)
    }

    pub fn new_record(&mut self, name: Option<String>, is_union: bool) -> usize {
        self.records.push(Record {
            name,
            is_union,
            fields: Vec::new(),
            size: 0,
            align: 1,
            complete: false,
        });
        self.records.len() - 1
    }

    pub fn new_enum(&mut self, name: Option<String>) -> usize {
        self.enums.push(EnumDef { name, values: Vec::new(), complete: false });
        self.enums.len() - 1
    }

    // ------------------------------------------------------------ properties

    pub fn size_of(&self, id: TypeId) -> u64 {
        match self.kind(id) {
            TyKind::Void => 1, // GNU: sizeof(void) is 1, and `void *p + 1` wants it
            TyKind::Int(k, _) => k.bytes(),
            TyKind::Float(b) => *b,
            TyKind::Ptr(_) => 8,
            TyKind::Array(of, Some(n)) => self.size_of(*of) * n,
            TyKind::Array(_, None) => 0,
            TyKind::Func(_) => 1,
            TyKind::Record(r) => self.records[*r].size,
            TyKind::Enum(_) => 4,
        }
    }

    pub fn align_of(&self, id: TypeId) -> u64 {
        match self.kind(id) {
            TyKind::Array(of, _) => self.align_of(*of),
            TyKind::Record(r) => self.records[*r].align,
            _ => self.size_of(id).clamp(1, 8),
        }
    }

    pub fn is_integer(&self, id: TypeId) -> bool {
        matches!(self.kind(id), TyKind::Int(..) | TyKind::Enum(_))
    }

    pub fn is_float(&self, id: TypeId) -> bool {
        matches!(self.kind(id), TyKind::Float(_))
    }

    pub fn is_arithmetic(&self, id: TypeId) -> bool {
        self.is_integer(id) || self.is_float(id)
    }

    pub fn is_signed(&self, id: TypeId) -> bool {
        match self.kind(id) {
            TyKind::Int(_, s) => *s,
            TyKind::Enum(_) => true,
            _ => false,
        }
    }

    pub fn is_ptr(&self, id: TypeId) -> bool {
        matches!(self.kind(id), TyKind::Ptr(_))
    }

    pub fn is_void(&self, id: TypeId) -> bool {
        matches!(self.kind(id), TyKind::Void)
    }

    /// What a pointer or array points at.
    pub fn target(&self, id: TypeId) -> Option<TypeId> {
        match self.kind(id) {
            TyKind::Ptr(t) | TyKind::Array(t, _) => Some(*t),
            _ => None,
        }
    }

    pub fn as_func(&self, id: TypeId) -> Option<&FuncTy> {
        match self.kind(id) {
            TyKind::Func(f) => Some(f),
            _ => None,
        }
    }

    /// An array decays to a pointer to its first element in almost every
    /// context, and a function to a pointer to itself. Getting this wrong makes
    /// `a[i]` on a parameter either not compile or compile to the wrong
    /// address arithmetic.
    pub fn decay(&mut self, id: TypeId) -> TypeId {
        match *self.kind(id) {
            TyKind::Array(of, _) => self.ptr(of),
            TyKind::Func(_) => self.ptr(id),
            _ => id,
        }
    }

    pub fn name_of(&self, id: TypeId) -> String {
        match self.kind(id) {
            TyKind::Void => "void".into(),
            TyKind::Int(k, s) => {
                let base = match k {
                    IntKind::Bool => return "_Bool".into(),
                    IntKind::Char => "char",
                    IntKind::Short => "short",
                    IntKind::Int => "int",
                    IntKind::Long => "long",
                    IntKind::LongLong => "long long",
                };
                if *s {
                    base.into()
                } else {
                    format!("unsigned {base}")
                }
            }
            TyKind::Float(4) => "float".into(),
            TyKind::Float(_) => "double".into(),
            TyKind::Ptr(t) => format!("{} *", self.name_of(*t)),
            TyKind::Array(t, Some(n)) => format!("{}[{}]", self.name_of(*t), n),
            TyKind::Array(t, None) => format!("{}[]", self.name_of(*t)),
            TyKind::Func(f) => format!("{} ()", self.name_of(f.ret)),
            TyKind::Record(r) => {
                let rec = &self.records[*r];
                let what = if rec.is_union { "union" } else { "struct" };
                match &rec.name {
                    Some(n) => format!("{what} {n}"),
                    None => format!("anonymous {what}"),
                }
            }
            TyKind::Enum(e) => match &self.enums[*e].name {
                Some(n) => format!("enum {n}"),
                None => "anonymous enum".into(),
            },
        }
    }
}

impl Default for Types {
    fn default() -> Self {
        Types::new()
    }
}

// ----------------------------------------------------------------- the tree

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    And,
    Or,
    Xor,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    LogAnd,
    LogOr,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    /// The bytes of a string literal, NUL included.
    Str(Vec<u8>),
    /// A local, by index into the function's locals.
    Local(usize),
    /// A global or function, by name.
    Global(String),
    Unary(UnOp, Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Assign(Box<Expr>, Box<Expr>),
    /// `a, b`
    Comma(Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    /// `*p`
    Deref(Box<Expr>),
    /// `&x`
    Addr(Box<Expr>),
    /// Field access on a value, by field index. `p->x` is parsed as
    /// `(*p).x` and so needs no node of its own.
    Member(Box<Expr>, usize),
    Cast(Box<Expr>),
    /// `x++` and `x--`, which need the old value. `++x` becomes `x += 1`.
    PostIncDec(Box<Expr>, i64),
    /// An lvalue read. Inserted by sema wherever a value is wanted from a
    /// place, so codegen never has to guess which it is looking at.
    Load(Box<Expr>),
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: TypeId,
    pub loc: Loc,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Expr(Expr),
    Return(Option<Expr>),
    Block(Vec<Stmt>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    Switch(Expr, Box<Stmt>, Vec<(i64, usize)>, Option<usize>),
    Case(usize, Box<Stmt>),
    Default(usize, Box<Stmt>),
    Break,
    Continue,
    Goto(String),
    Label(String, Box<Stmt>),
    /// A declaration with an initialiser becomes assignments.
    Nothing,
}

#[derive(Clone, Debug)]
pub struct Local {
    pub name: String,
    pub ty: TypeId,
    /// Offset from the frame pointer, filled in by codegen.
    pub offset: i64,
    pub is_param: bool,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub ty: TypeId,
    pub locals: Vec<Local>,
    pub params: usize,
    pub body: Vec<Stmt>,
    pub is_static: bool,
    pub stack_size: u64,
    pub loc: Loc,
}

#[derive(Clone, Debug)]
pub enum Init {
    None,
    /// Scalar bytes, already laid out.
    Bytes(Vec<u8>),
    /// A pointer to a label plus an addend, for `char *p = "x";` and
    /// `int *q = &arr[2];`.
    Addr(String, i64),
    /// Per-offset initialisers for an aggregate.
    Parts(Vec<(u64, Init)>),
}

#[derive(Clone, Debug)]
pub struct Global {
    pub name: String,
    pub ty: TypeId,
    pub init: Init,
    pub is_static: bool,
    /// Declared but not defined here.
    pub is_extern: bool,
    pub loc: Loc,
}

#[derive(Default)]
pub struct Unit {
    pub functions: Vec<Function>,
    pub globals: Vec<Global>,
    /// String literals, by the label they will be emitted under.
    pub strings: Vec<(String, Vec<u8>)>,
}
