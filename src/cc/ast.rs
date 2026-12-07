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
    /// WHAT AN `__attribute__` ON THIS MEMBER DID TO ITS ALIGNMENT: `Some(n)`
    /// from `aligned(n)`, `Some(1)` from a `packed` written on the member
    /// alone, `None` when the member takes its type's own alignment.
    ///
    /// A member-level attribute is not a rarity to leave for later: gcc's own
    /// `stddef.h` builds `max_align_t` out of two of them, and dropping one
    /// changes a layout without saying so - the same silent class of defect
    /// as the struct-level `packed` that cost libuv every epoll event.
    pub align: Option<u64>,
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
    /// Which records are complex numbers, and of what part. A complex type IS
    /// a record here - see `complex` - so this is the only thing that tells
    /// `_Complex double` from a struct of two doubles somebody wrote out, and
    /// the difference matters for exactly one thing: `+` means something on
    /// one of them.
    complexes: HashMap<TypeId, TypeId>,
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
            complexes: HashMap::new(),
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

    /// `T _Complex` - C11 6.2.5p11, as ONE RECORD OF TWO PARTS.
    ///
    /// AND THAT IS THE REPRESENTATION RATHER THAN A STAND-IN FOR IT. The
    /// x86-64 psABI says a `_Complex float`, `_Complex double` or
    /// `_Complex long double` is classified exactly as a struct of two of its
    /// part type, and glibc's `creal` and `cimag` are compiled against that
    /// rule. So building it as a record is not a shortcut around the ABI: it
    /// IS the ABI, and every piece of machinery this compiler already has for
    /// records - size, alignment, classification, passing, returning,
    /// assignment, member access - is right for a complex number without one
    /// new line.
    ///
    /// What is NOT free is the arithmetic: `a + b` on two records means
    /// nothing, so `make_binary` lowers every complex operator into
    /// operations on the parts. That is where complex support actually lives.
    ///
    /// Interned on the part type, so `_Complex double` is one id everywhere
    /// and `compatible` answers by identity like every other type here.
    pub fn complex(&mut self, part: TypeId) -> TypeId {
        let key = format!("cx{}", part.0);
        if let Some(id) = self.simple.get(&key) {
            return *id;
        }
        let size = self.size_of(part);
        let align = self.align_of(part);
        let r = self.new_record(Some(format!("_Complex {}", self.name_of(part))), false);
        self.records[r].fields = vec![
            Field {
                // THE NAMES ARE WHAT GCC CALLS THEM, so `__real__ z` and
                // `__imag__ z` have something to resolve to and a diagnostic
                // about one reads the way the program is written.
                name: "__real".into(),
                ty: part,
                offset: 0,
                bit_width: None,
                bit_offset: 0,
                align: None,
            },
            Field {
                name: "__imag".into(),
                ty: part,
                offset: size,
                bit_width: None,
                bit_offset: 0,
                align: None,
            },
        ];
        self.records[r].size = size * 2;
        self.records[r].align = align;
        self.records[r].complete = true;
        let id = self.add(TyKind::Record(r));
        self.simple.insert(key, id);
        self.complexes.insert(id, part);
        id
    }

    /// The part type, if this is a complex type. `None` for everything else,
    /// which is what lets every arithmetic site ask cheaply.
    pub fn complex_part(&self, id: TypeId) -> Option<TypeId> {
        self.complexes.get(&id).copied()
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

    /// A type as the KEY must see it, which is not the same as how a
    /// diagnostic should print it. `name_of` renders a function type as
    /// `int ()` - fine to read, useless as a key, because changing a
    /// parameter would not change the text. A record is named rather than
    /// expanded here: its own row carries its layout, and the use-set closure
    /// is what brings that row in.
    /// Whether two types are COMPATIBLE in C's sense (C11 6.2.7), which is
    /// what decides whether a second declaration of a name agrees with the
    /// first.
    ///
    /// THIS IS NOT EQUALITY, and the difference is the whole difficulty.
    /// `int f()` and `int f(int)` are compatible, because a declaration
    /// without a prototype says nothing about the parameters. `int a[]` and
    /// `int a[10]` are compatible, because the first is an incomplete type the
    /// second completes. `void f(int a[10])` and `void f(int *a)` are the same
    /// declaration, because a parameter of array type IS a pointer.
    ///
    /// Where the answer is unclear this errs towards COMPATIBLE. A false
    /// conflict rejects a correct program, which is worse than the gap this
    /// closes: the gap only means a wrong program is accepted, and that was
    /// already the state of things.
    pub fn compatible(&self, a: TypeId, b: TypeId) -> bool {
        if a == b {
            return true;
        }
        match (self.kind(a), self.kind(b)) {
            (TyKind::Void, TyKind::Void) => true,
            (TyKind::Int(k1, s1), TyKind::Int(k2, s2)) => k1 == k2 && s1 == s2,
            (TyKind::Float(n), TyKind::Float(m)) => n == m,
            (TyKind::Ptr(x), TyKind::Ptr(y)) => self.compatible(*x, *y),
            (TyKind::Array(x, n), TyKind::Array(y, m)) => {
                self.compatible(*x, *y)
                    && match (n, m) {
                        (Some(i), Some(j)) => i == j,
                        // One of them is incomplete, which the other completes.
                        _ => true,
                    }
            }
            (TyKind::Func(f), TyKind::Func(g)) => {
                if !self.compatible(f.ret, g.ret) {
                    return false;
                }
                // A declaration with no prototype agrees with any parameter
                // list. C11 6.7.6.3p15.
                if !f.has_proto || !g.has_proto {
                    return true;
                }
                f.variadic == g.variadic
                    && f.params.len() == g.params.len()
                    && f.params
                        .iter()
                        .zip(g.params.iter())
                        .all(|(p, q)| self.compatible_param(p.ty, q.ty))
            }
            (TyKind::Record(x), TyKind::Record(y)) => x == y,
            (TyKind::Enum(x), TyKind::Enum(y)) => x == y,
            // An enum's compatible integer type is implementation-defined, so
            // `enum e` against `int` is a disagreement no program should be
            // rejected over.
            (TyKind::Enum(_), TyKind::Int(IntKind::Int, _)) => true,
            (TyKind::Int(IntKind::Int, _), TyKind::Enum(_)) => true,
            _ => false,
        }
    }

    /// Compatibility for a PARAMETER, where an array is a pointer to its
    /// element and a function is a pointer to itself - C11 6.7.6.3p7 and p8.
    /// Comparing those literally would make `void f(int a[10])` conflict with
    /// `void f(int *a)`, which is the same declaration written twice.
    fn compatible_param(&self, a: TypeId, b: TypeId) -> bool {
        let under = |id: TypeId| -> Option<TypeId> {
            match self.kind(id) {
                TyKind::Array(t, _) => Some(*t),
                TyKind::Ptr(t) => Some(*t),
                _ => None,
            }
        };
        match (self.kind(a), self.kind(b)) {
            (TyKind::Array(..) | TyKind::Ptr(_), TyKind::Array(..) | TyKind::Ptr(_)) => {
                match (under(a), under(b)) {
                    (Some(x), Some(y)) => self.compatible(x, y),
                    _ => false,
                }
            }
            _ => self.compatible(a, b),
        }
    }

    pub fn render_for_key(&self, id: TypeId) -> String {
        self.render_for_key_at(id, 0)
    }

    fn render_for_key_at(&self, id: TypeId, depth: usize) -> String {
        // AN ANONYMOUS AGGREGATE HAS NO ROW OF ITS OWN, so it has to be
        // expanded here. A named type is referred to by name and reached
        // through the use-set closure, which brings in its own row - but
        // nothing can cite `anonymous union`, so a change inside one would
        // have been invisible to every key.
        //
        // The outer struct's size and offsets catch a change that moves
        // anything. They do NOT catch a field inside the anonymous member
        // changing from `int` to `unsigned int`, which changes which compare
        // instruction a dependent unit emits, or being renamed, which breaks
        // one outright. Both are silent misses, and a silent miss is the one
        // outcome this project treats as fatal.
        if depth < 8 {
            match self.kind(id) {
                TyKind::Record(r) if self.records[*r].name.is_none() => {
                    return self.render_layout_at(id, depth + 1)
                }
                TyKind::Enum(e) if self.enums[*e].name.is_none() => {
                    return self.render_layout_at(id, depth + 1)
                }
                _ => {}
            }
        }
        match self.kind(id) {
            TyKind::Ptr(t) => format!("{}*", self.render_for_key_at(*t, depth + 1)),
            TyKind::Array(t, Some(n)) => {
                format!("{}[{}]", self.render_for_key_at(*t, depth + 1), n)
            }
            TyKind::Array(t, None) => format!("{}[]", self.render_for_key_at(*t, depth + 1)),
            TyKind::Func(f) => {
                let mut s = String::new();
                s.push_str(&self.render_for_key_at(f.ret, depth + 1));
                s.push('(');
                for (i, p) in f.params.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    s.push_str(&self.render_for_key_at(p.ty, depth + 1));
                }
                if f.variadic {
                    if !f.params.is_empty() {
                        s.push(',');
                    }
                    s.push_str("...");
                }
                if !f.has_proto {
                    // `int f()` and `int f(void)` are different declarations,
                    // and a unit compiled against one of them is not compiled
                    // against the other.
                    s.push('?');
                }
                s.push(')');
                s
            }
            _ => self.name_of(id),
        }
    }

    /// Everything about a declared TYPE that a dependent unit's object bytes
    /// can depend on: for a record, every field with its offset, width and
    /// bit position, and the size and alignment the layout came to; for an
    /// enum, every constant and its value.
    ///
    /// The offsets are in the render on purpose. Two structs with the same
    /// field names and types but different packing are different types to
    /// every program that uses them, and a key that cannot tell them apart
    /// would hand back a stale object.
    pub fn render_layout(&self, id: TypeId) -> String {
        self.render_layout_at(id, 0)
    }

    fn render_layout_at(&self, id: TypeId, depth: usize) -> String {
        if depth >= 8 {
            // A nesting this deep is either generated code or a cycle. Saying
            // so is better than recursing: a key that cannot be computed is a
            // rebuild, and a stack overflow is a compiler that died.
            return format!("{}(nested beyond 8)", self.name_of(id));
        }
        match self.kind(id) {
            TyKind::Record(r) => {
                let rec = &self.records[*r];
                let what = if rec.is_union { "union" } else { "struct" };
                let mut s = format!("{what} {}{{", rec.name.as_deref().unwrap_or(""));
                for (i, f) in rec.fields.iter().enumerate() {
                    if i > 0 {
                        s.push(';');
                    }
                    s.push_str(&f.name);
                    s.push(':');
                    s.push_str(&self.render_for_key_at(f.ty, depth + 1));
                    s.push('@');
                    s.push_str(&f.offset.to_string());
                    if let Some(w) = f.bit_width {
                        s.push_str(&format!(":{}+{}", w, f.bit_offset));
                    }
                }
                s.push_str(&format!("}}size={},align={}", rec.size, rec.align));
                if !rec.complete {
                    s.push_str(",incomplete");
                }
                s
            }
            TyKind::Enum(e) => {
                let en = &self.enums[*e];
                let mut s = format!("enum {}{{", en.name.as_deref().unwrap_or(""));
                for (i, (n, v)) in en.values.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    s.push_str(&format!("{n}={v}"));
                }
                s.push('}');
                s
            }
            _ => self.render_for_key_at(id, depth),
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

/// The atomic read-modify-write operations, which are single instructions or
/// short loops rather than anything a C expression can be lowered to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtomicOp {
    /// `xchg`, which is atomic on x86 without a `lock` prefix and is also a
    /// full barrier - so it is what a sequentially consistent STORE lowers to,
    /// not a plain `mov`.
    Xchg,
    Add,
    Sub,
    And,
    Or,
    Xor,
    /// `lock cmpxchg`. The value is the desired one, the third operand the
    /// expected one, and the result is whether the exchange happened.
    CompareExchange,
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
    /// A GNU statement expression, `({ ... })`: the statements first, then the
    /// value of the last one. glibc writes `CPU_SET` with one, so this is not
    /// an extension that can be left out and still read a real header.
    StmtExpr(Vec<Stmt>, Box<Expr>),
    /// `va_start(ap, last)`. The operand is the ADDRESS of the `va_list`, and
    /// the rest comes from the function being generated: how many named
    /// parameters it has of each kind, and where its register save area is.
    VaStart(Box<Expr>),
    /// `va_arg(ap, T)`. The operand is the address of the `va_list`; `Expr.ty`
    /// is T, so the node carries no type of its own.
    VaArg(Box<Expr>),
    /// An atomic read-modify-write: the object's address, the value, and for a
    /// compare-exchange the address of the expected value. The width comes from
    /// the pointer's target type.
    Atomic(AtomicOp, Box<Expr>, Box<Expr>, Option<Box<Expr>>),
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: TypeId,
    pub loc: Loc,
}

/// One operand of an inline assembly statement.
#[derive(Clone, Debug)]
pub struct AsmOperand {
    /// `[name]`, for `%[name]` in the template.
    pub name: Option<String>,
    /// The constraint string, as written: `"=r"`, `"r"`, `"m"`, `"a"`, `"0"`.
    pub constraint: String,
    pub expr: Expr,
}

/// `__asm__ volatile ("rep; nop" ::: "memory")`, and the operand forms.
#[derive(Clone, Debug)]
pub struct Asm {
    /// The template, with the string literals concatenated and their escapes
    /// interpreted. `%0`, `%[name]` and `%%` are substituted at emission.
    pub template: String,
    pub outputs: Vec<AsmOperand>,
    pub inputs: Vec<AsmOperand>,
    /// Registers and `"memory"`/`"cc"` the statement says it destroys. A
    /// clobbered register is kept out of the pool the operands are allocated
    /// from, which is the whole reason to parse them.
    pub clobbers: Vec<String>,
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
    /// `break`, `continue` and `goto`, each with the line it was written on.
    ///
    /// THE LOCATION IS HERE BECAUSE THESE THREE ARE THE ONLY STATEMENTS THAT
    /// HAVE NO EXPRESSION. Everywhere else a statement's line is the line of
    /// the expression inside it, which is where `x86::stmt_loc` gets it from -
    /// and a `break;` with no line of its own puts a debugger's breakpoint on
    /// the line BEFORE it, because the last `.loc` emitted is the one that
    /// covers the jump's bytes. That is the off-by-one-statement G-45 found
    /// in the JVM line table, in the other back end.
    Break(Loc),
    Continue(Loc),
    Goto(String, Loc),
    Label(String, Box<Stmt>),
    /// Inline assembly. The template is emitted into the output with its
    /// operands substituted; see `x86::asm`.
    Asm(Box<Asm>),
    /// Fill a local with zero bytes, by index. A partial initialiser -
    /// `struct p a = { 7 };` - zero-fills every member it did not mention,
    /// and so does `int a[100] = { 1 };`. Writing those zeros as individual
    /// assignments would be one statement per byte, so this is a statement of
    /// its own that lowers to a block fill.
    Zero(usize),
    /// `try { ... } catch (T x) { ... }`. See `x86::try_stmt`.
    Try(Box<Try>),
    /// `throw e`, or a bare `throw`. See `x86::throw_stmt`.
    Throw(Box<Throw>),
    /// TAKE THIS LOCAL'S STORAGE OFF THE STACK, by the index of the local.
    ///
    /// The byte count is already in the local that `Local::vla_size` names,
    /// assigned by an ordinary statement before this one, so this carries no
    /// expression: it rounds that count up to sixteen, moves the stack pointer
    /// down by it and writes the result into the array's own slot. Sixteen
    /// because the ABI needs the stack pointer 16-aligned at every call, and
    /// moving it by a multiple of sixteen keeps the alignment the prologue
    /// established rather than hoping about it.
    Alloca(usize),
    /// A declaration with an initialiser becomes assignments.
    Nothing,
}

/// A class's `type_info` object, which the unwinder compares by address.
///
/// EVERY UNIT THAT NEEDS ONE DEFINES IT, weakly and in a group of its own, and
/// the linker keeps a single copy - the same mechanism an inline function
/// uses. Were it emitted in one unit only, a `catch` in another would compare
/// against a different address and never match.
#[derive(Clone, Debug)]
pub struct TypeInfo {
    /// `_ZTI1E`.
    pub symbol: String,
    /// The mangled type name the object points at, `1E`, emitted as `_ZTS1E`.
    pub mangled: String,
    /// The base class's typeinfo symbol, for a class with one base. A class
    /// with none is a `__class_type_info`; a class with one at offset zero is
    /// a `__si_class_type_info`, and that is the only other shape this
    /// compiler's single inheritance can produce.
    pub base: Option<String>,
}

/// A `try` block and its handlers.
///
/// THIS IS A NODE RATHER THAN A LOWERING INTO CALLS, which every other C++
/// construct in this compiler is. A handler is not reached by a jump: the
/// unwinder finds it by reading a TABLE that says which instruction ranges
/// are protected and where their landing pad is, and only the code generator
/// knows those addresses. See `x86::try_stmt`.
#[derive(Clone, Debug)]
pub struct Try {
    pub body: Vec<Stmt>,
    pub catches: Vec<Catch>,
    pub loc: Loc,
}

#[derive(Clone, Debug)]
pub struct Catch {
    /// The typeinfo symbol this handler names, or `None` for `catch (...)`.
    pub info: Option<String>,
    /// The local the caught object is copied into, if the handler named one.
    pub slot: Option<usize>,
    /// How many bytes to copy into that local.
    pub size: u64,
    /// The handler catches by REFERENCE, so its local receives the address
    /// `__cxa_begin_catch` hands back rather than a copy of the object. A
    /// handler for a POINTER is not this: there the object thrown IS a
    /// pointer, and copying its eight bytes is right.
    pub by_ref: bool,
    pub body: Vec<Stmt>,
}

/// `throw e`, or a bare `throw` re-throwing the exception being handled.
#[derive(Clone, Debug)]
pub struct Throw {
    /// The value, already converted to the thrown type. `None` is a re-throw.
    pub value: Option<Expr>,
    pub size: u64,
    pub ty: TypeId,
    /// The typeinfo symbol for the thrown type, which the unwinder matches
    /// against each handler's.
    pub info: String,
    pub loc: Loc,
}

#[derive(Clone, Debug)]
pub struct Local {
    pub name: String,
    pub ty: TypeId,
    /// DECLARED `volatile`, so every read and every write has to happen.
    ///
    /// Carried here from 2026-12-06. Before that `cc::parse` dropped the
    /// qualifier with `const` and `restrict`, and the two places that would
    /// have asked - the register promoter and the peephole's store-to-load
    /// rule - could not tell a volatile local from an ordinary one. See the
    /// note on `Specs::is_volatile`.
    pub is_volatile: bool,
    /// WHETHER ANYTHING EVER READ OR WROTE THIS NAME.
    ///
    /// G-37: `-Wall -Wextra` over a declared-and-never-used local produced
    /// nothing where the control gives a warning. Set where a name RESOLVES to
    /// this local, which is every read and every assignment's left side -
    /// deliberately both, because a local only ever assigned to is a local
    /// nobody uses and gcc does not warn about it, so warning there would be a
    /// warning the control does not give.
    pub used: bool,
    /// Offset from the frame pointer, filled in by codegen.
    pub offset: i64,
    pub is_param: bool,
    /// THE LOCAL THAT HOLDS THIS ARRAY'S SIZE IN BYTES, for a
    /// variable-length array, and `None` for everything else.
    ///
    /// A VLA's frame slot holds a POINTER rather than the array: its storage
    /// is taken off the stack when the declaration is reached, so the slot is
    /// eight bytes whatever the type says and every use of the name loads it.
    /// `Some` is therefore the one test codegen needs to tell the two apart.
    ///
    /// The byte count is a local rather than a re-evaluation of the bound,
    /// because the bound is an arbitrary expression - `char p[n++]` is legal C
    /// - and because `sizeof p` has to answer the size this array actually
    /// got. That makes `sizeof` of a VLA an expression, which is exactly what
    /// C99 says it is.
    pub vla_size: Option<usize>,
    /// THE ALIGNMENT THE PROGRAM ASKED FOR, when it asked.
    ///
    /// `_Alignas(16) int n;` is C11 6.7.5, and it is a request a frame slot
    /// has to honour rather than a diagnostic: a program that writes it is
    /// usually about to hand the address to something that requires it - an
    /// SSE load, a DMA descriptor, a cache line it does not want shared. A
    /// compiler that reads the keyword and lays the object out at its natural
    /// alignment anyway has accepted the program and broken it, which is worse
    /// than refusing the keyword.
    ///
    /// `None` is the ordinary case: the type's own alignment. A value here is
    /// a FLOOR and never a ceiling - `_Alignas(1) double d;` cannot make a
    /// double byte-aligned, so codegen takes the larger of the two.
    pub align: Option<u64>,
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
    /// Every identifier this function's body writes, and whether it was
    /// defined in a header rather than in the unit.
    ///
    /// Both exist for one reason: to decide whether this definition has to be
    /// EMITTED. A `static` function nothing refers to is dead, and a header
    /// full of `static inline` helpers hands every unit dozens of them.
    pub mentions: Vec<String>,
    pub from_header: bool,
    /// OTHER NAMES FOR THE SAME CODE, emitted as assembler aliases.
    ///
    /// The Itanium ABI gives a constructor two names - `C1` for a complete
    /// object and `C2` for a base subobject - and a destructor three. Without
    /// virtual bases they are the same code, and every compiler emits one
    /// body with the others aliased to it. A separately compiled DERIVED
    /// constructor calls the base's `C2`, so a library that defines only `C1`
    /// cannot be linked against one.
    pub aliases: Vec<String>,
    /// EMIT THIS DEFINITION AS A WEAK COMDAT GROUP of its own.
    ///
    /// C++ requires an inline function, a member defined inside its class and
    /// a template instantiation to be emitted by EVERY unit that uses one,
    /// and then for the linker to keep a single copy. The mechanism is a
    /// section group: `.section .text.NAME,"axG",@progbits,NAME,comdat` with
    /// a `.weak` symbol. Emitting them as ordinary strong globals - which is
    /// what this compiler did - means two units that both use one cannot be
    /// linked together: `multiple definition of ...`. The C front end never
    /// sets this; C has no such entities.
    pub is_comdat: bool,
    /// WHERE EACH LOCAL AN AUTHOR WROTE WAS DECLARED, by index into
    /// `locals`.
    ///
    /// `locals` holds three different kinds of thing - the parameters, the
    /// variables the program declared, and the temporaries this compiler
    /// makes for itself (`.Lcl3`, `.Lrv7`, a bound operand) - and only the
    /// middle kind has a line in the file. This list is what tells them
    /// apart BY PROVENANCE: an entry here means the parser read a declaration
    /// and nothing else puts one in, so no reader has to filter on a leading
    /// dot, which would be a rule about spelling rather than about where a
    /// name came from. `parse::warn_unused_locals` has used it for exactly
    /// that since G-37; G-36 needed it to survive past the end of the body,
    /// because `DW_AT_decl_line` on a variable is this and there is nowhere
    /// else to get it.
    pub declared_at: Vec<(Loc, usize)>,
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
    /// A weak comdat group - see `Function::is_comdat`. A vtable is the
    /// object this matters for.
    pub is_comdat: bool,
    /// `_Alignas` on an object with static storage. `Local::align` says why
    /// it is a floor and not a ceiling; here it becomes the `.align` directive
    /// in front of the label.
    pub align: Option<u64>,
}

/// One row of the PUBLISHED SURFACE: a declaration, every name a unit could
/// cite it by, and a canonical rendering of everything about it that can change
/// a dependent unit's object bytes.
///
/// The rendering carries NO FILE PATH AND NO LINE NUMBER. That is not a
/// stylistic choice: a key that moves when a declaration moves rebuilds the
/// world for a comment, and this repository has found that same defect four
/// times - in 017 twice, in 026, and again in 031's second gate, where 43 of
/// 44 units disagreed because one renderer leaked `(unnamed at uv.h:874:1)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// A type's full layout: a tagged struct or union, an enum, or a typedef.
    Layout,
    /// A function or an object, with its storage class.
    Object,
}

#[derive(Clone, Debug)]
pub struct DeclRow {
    /// Every name a unit could write to reach this declaration. Empty is a
    /// REFUSAL rather than an omission - a declaration nobody can cite is one
    /// nobody can be excluded from - so those are counted instead.
    pub names: Vec<String>,
    /// What to render, rendered at the END of the parse rather than here.
    ///
    /// THE TYPE IS KEPT, NOT ITS TEXT. `typedef struct uv_timer_s uv_timer_t;`
    /// comes before `struct uv_timer_s { ... }` in uv.h, so a row rendered when
    /// the typedef was parsed said `size=0,incomplete` for the rest of the run.
    /// The closure still caught a layout change through the tag's own row, so
    /// the key was not wrong - but a row that describes the type as it was
    /// halfway through the file is a trap waiting for the next person, and
    /// there is nothing to gain by rendering early.
    pub ty: TypeId,
    pub kind: RowKind,
    /// `static ` or `extern ` or nothing, for an object or function.
    pub storage: &'static str,
    /// Whether the declaration introduced a typedef name, which is part of what
    /// a dependent unit sees.
    pub is_typedef: bool,
    /// Declared in the unit being compiled rather than in a header.
    pub is_unit: bool,
    /// The digest of this definition's body tokens, when it has a body.
    ///
    /// A DEFINITION IN A HEADER CARRIES ITS BODY INTO EVERY UNIT THAT INCLUDES
    /// IT. `src/queue.h` is ten `static inline` functions, and
    /// [038](../../experiments/038-wiring-the-own-parse-key/RESULT.md) measured
    /// what leaving this out costs: editing one of those bodies moved ten
    /// objects and not one key, because a rendering of storage class and type
    /// is identical whatever the body says. Four units were served from the
    /// shelf with objects built against code that no longer existed.
    ///
    /// The TOKENS and not the text: a comment inside a body is not a token, so
    /// it does not move this, and neither does reindenting. A changed constant
    /// does.
    pub body: Option<String>,
    /// Every identifier this definition's body writes.
    ///
    /// Used to CLOSE the use set and never rendered into the key. A unit that
    /// calls `uv__queue_head`, whose body calls `uv__queue_empty`, depends on
    /// `uv__queue_empty` - and the digest above cannot carry that, because a
    /// hex digest contains no identifiers. With the digest alone, M8 moved 40
    /// objects and 11 keys.
    pub body_mentions: Vec<String>,
    /// A RENDERING SUPPLIED BY THE FRONT END, used instead of rendering `ty`.
    ///
    /// The C front end leaves this `None` and the type is rendered, which is
    /// the finer answer: two declarations of the same type render identically
    /// however they were spelled.
    ///
    /// The C++ front end cannot do that, because this tree is the C one. It
    /// has no `const`, no `T&` and no notion of a class, so `void f(const T&)`
    /// and `void f(T*)` would render the same - two overloads, two symbols,
    /// one key, and a missed change. A C++ row therefore carries a digest of
    /// its own declaration's TOKENS, which says everything the spelling says.
    pub rendered: Option<String>,
}

#[derive(Default)]
pub struct Unit {
    pub functions: Vec<Function>,
    pub globals: Vec<Global>,
    /// The typeinfo objects this unit has to define, because a `throw` or a
    /// `catch` here names a class and the unwinder compares typeinfo
    /// ADDRESSES. See `x86::typeinfo`.
    pub typeinfos: Vec<TypeInfo>,
    /// String literals, by the label they will be emitted under.
    pub strings: Vec<(String, Vec<u8>)>,
    /// The published surface, in the order the declarations were first seen.
    /// Filled by the parser as it goes, from the SAME parse that produces the
    /// code - which is the whole reason this compiler exists.
    pub decls: Vec<DeclRow>,
    /// Declarations with no citable name.
    pub anon: usize,
    /// File-scope `__asm__ ("...")`, in the order written. It takes no
    /// operands - there is nothing at file scope for them to refer to - so
    /// there is nothing to substitute and the template is emitted as it
    /// stands.
    pub file_asm: Vec<String>,
    /// EVERY IDENTIFIER THE UNIT ITSELF WRITES, from its own tokens.
    ///
    /// The use set cannot be seeded from the unit's declarations alone. A unit
    /// that calls `uv_timer_init` names it nowhere except in the body of a
    /// function - there is no declaration of the unit's own that mentions it -
    /// so seeding from declarations missed every function a unit CALLS. The
    /// prototype could change its return type and the key would not move,
    /// which is the one failure that must not happen.
    ///
    /// Taking it from the token stream is both simpler and strictly safer: an
    /// identifier that appears for any reason counts as mentioned, so the seed
    /// can only be too large.
    pub mentions: Vec<String>,
    /// SYMBOLS TO CALL BEFORE `main`, in the order they are to run.
    ///
    /// Each one is emitted as a pointer in `.init_array`, which the linker
    /// gathers from every object into one table and the C runtime walks before
    /// it calls `main`. `crate::elf` has grouped those sections from input
    /// objects all along; nothing in this tree produced one.
    ///
    /// C has no need of it. C++ does: a namespace-scope object with a
    /// constructor has to be built before anything can use it, and this is the
    /// only place that can happen. Without it, `S g;` at file scope left the
    /// object as zeroes - which was G-52, and the worst kind of wrong, because
    /// zero is a plausible value and the program ran.
    pub init_array: Vec<String>,
}
