//! DWARF debug information for the objects this compiler writes.
//!
//! G-36 of the register: `-g` was accepted and ignored, so an object this
//! compiler produced carried no `.debug_info` at all and a debugger had
//! nothing to read - no line for a crash, no name for a local, no type for
//! anything. The flag sat in the "accepted so the driver can stand in for
//! `cc`" list beside `-O` and `-W`, which is honest about doing nothing and
//! is still a compiler whose output cannot be debugged.
//!
//! ## What this writes, and what writes the rest
//!
//! Debug information is split across sections, and the two halves are
//! produced by two different programs:
//!
//! - `.debug_line`, the map from an address to a file and a line, is built by
//!   the ASSEMBLER from `.file` and `.loc` directives. That is not laziness:
//!   `.loc` names a line at a point in the instruction stream, and only the
//!   assembler knows the byte offset that point lands at once instruction
//!   lengths are settled. A compiler that wrote the line program itself would
//!   be writing addresses the assembler has not chosen yet.
//! - `.debug_info`, `.debug_abbrev` and `.debug_str` - the tree of DIEs that
//!   describes the compilation unit, its functions, its variables and their
//!   types - are written HERE, as assembler data directives, because nothing
//!   in the assembler knows a C program's types.
//!
//! So this module builds the second half and [`crate::cc::x86`] emits the
//! directives that produce the first.
//!
//! ## DWARF 4 AND NOT 5, DELIBERATELY
//!
//! gcc 13 writes version 5 and this writes version 4, and the reason is the
//! line table we do not write. Version 5 changed the file table's shape and
//! moved file names into a `.debug_line_str` section, and `.file 0 "dir"
//! "name"` - the directive that declares it - is understood by some
//! assemblers, by others only behind a flag, and by older ones not at all. A
//! unit whose `.debug_info` says 5 and whose `.debug_line` came out as 4 is
//! not a mismatch a reader can be relied on to forgive. Version 4 is
//! understood by every `as` and every `gdb` that has shipped this decade, its
//! file table is the one plain `.file N "name"` writes, and `DW_AT_high_pc`
//! as a LENGTH rather than an address - the one thing from 4 this needs - is
//! already there.
//!
//! ## Why the DIEs are built and then emitted, rather than printed
//!
//! `DW_AT_type` is `DW_FORM_ref4`: four bytes holding the BYTE OFFSET of
//! another DIE from the start of this unit's contribution. An emitter that
//! printed DIEs as it walked would have to know, as it printed the first one,
//! where the twentieth will land - so the tree is built as values first, every
//! DIE's size computed from its form, and the directives written in a second
//! pass once every offset is known. gcc does the same thing: its assembly has
//! `.long 0x58` where a type is referenced, a number it could only have after
//! laying the unit out.

use super::ast::{IntKind, TyKind, TypeId, Types};
use std::collections::HashMap;
use std::fmt::Write as _;

// --- DWARF constants, named rather than written inline: a wrong one produces
// --- a section that READS and describes something else.
const TAG_ARRAY_TYPE: u32 = 0x01;
const TAG_ENUMERATION_TYPE: u32 = 0x04;
const TAG_FORMAL_PARAMETER: u32 = 0x05;
const TAG_MEMBER: u32 = 0x0d;
const TAG_POINTER_TYPE: u32 = 0x0f;
const TAG_COMPILE_UNIT: u32 = 0x11;
const TAG_STRUCTURE_TYPE: u32 = 0x13;
const TAG_SUBROUTINE_TYPE: u32 = 0x15;
const TAG_UNION_TYPE: u32 = 0x17;
const TAG_SUBRANGE_TYPE: u32 = 0x21;
const TAG_BASE_TYPE: u32 = 0x24;
const TAG_ENUMERATOR: u32 = 0x28;
const TAG_SUBPROGRAM: u32 = 0x2e;
const TAG_VARIABLE: u32 = 0x34;

const AT_LOCATION: u32 = 0x02;
const AT_NAME: u32 = 0x03;
const AT_BYTE_SIZE: u32 = 0x0b;
const AT_STMT_LIST: u32 = 0x10;
const AT_LOW_PC: u32 = 0x11;
const AT_HIGH_PC: u32 = 0x12;
const AT_LANGUAGE: u32 = 0x13;
const AT_COMP_DIR: u32 = 0x1b;
const AT_CONST_VALUE: u32 = 0x1c;
const AT_PRODUCER: u32 = 0x25;
const AT_UPPER_BOUND: u32 = 0x2f;
const AT_DATA_MEMBER_LOCATION: u32 = 0x38;
const AT_DECL_FILE: u32 = 0x3a;
const AT_DECL_LINE: u32 = 0x3b;
const AT_DECLARATION: u32 = 0x3c;
const AT_ENCODING: u32 = 0x3e;
const AT_EXTERNAL: u32 = 0x3f;
const AT_FRAME_BASE: u32 = 0x40;
const AT_TYPE: u32 = 0x49;

const FORM_ADDR: u32 = 0x01;
const FORM_DATA8: u32 = 0x07;
const FORM_DATA1: u32 = 0x0b;
const FORM_SDATA: u32 = 0x0d;
const FORM_STRP: u32 = 0x0e;
const FORM_UDATA: u32 = 0x0f;
const FORM_REF4: u32 = 0x13;
const FORM_SEC_OFFSET: u32 = 0x17;
const FORM_EXPRLOC: u32 = 0x18;
const FORM_FLAG_PRESENT: u32 = 0x19;

const ATE_BOOLEAN: u8 = 0x02;
const ATE_FLOAT: u8 = 0x04;
const ATE_SIGNED: u8 = 0x05;
const ATE_SIGNED_CHAR: u8 = 0x06;
const ATE_UNSIGNED: u8 = 0x07;
const ATE_UNSIGNED_CHAR: u8 = 0x08;

/// `DW_LANG_C99`.
///
/// C11 (0x1d) would be the truer answer for a compiler that reads `_Generic`
/// and `_Alignas`, and it is not what is written here: a reader older than
/// DWARF 5 does not know that code and falls back to "not C", which loses
/// array ordering and the index base. C99 is understood everywhere and differs
/// from C11 in nothing a debugger does.
const LANG_C99: u8 = 0x0c;

/// `DW_OP_call_frame_cfa`, the frame base every function here declares.
///
/// The alternative is `DW_OP_breg6 0` - "the frame base is %rbp" - and the CFA
/// is the better answer for one reason: it does not move. %rbp is not a frame
/// pointer for the first two instructions of a function or for the last one,
/// so a variable described against it is described wrongly at exactly the
/// moment a debugger is most likely to be looking, which is a breakpoint on
/// entry. The CFA is defined by the `.cfi_` directives this compiler already
/// emits in EVERY function - see `x86::function` for why - and it is the same
/// address throughout.
const OP_CALL_FRAME_CFA: u8 = 0x9c;

/// `DW_OP_fbreg`, a signed offset from the frame base.
const OP_FBREG: u8 = 0x91;

/// `DW_OP_reg0`. A variable that LIVES IN A REGISTER rather than in the frame
/// is described by `DW_OP_reg0 + n`, and n is the register's DWARF number -
/// which is not its encoding number: rax 0, rdx 1, rcx 2, rbx 3, rsi 4, rdi 5,
/// rbp 6, rsp 7, then r8 through r15 as 8 through 15. The two orders differ
/// for the first eight and agree for the rest, which is the sort of table that
/// has to be taken from the ABI document rather than guessed from `rex`.
///
/// THIS EXISTS BECAUSE `x86::promote` PUTS LOCALS IN REGISTERS. Before it,
/// every local had a frame slot and `DW_OP_fbreg` described all of them; a
/// promoted local has no slot at all, so describing it with an offset would
/// send a debugger to read whatever else that part of the frame holds and
/// print it under this variable's name. See `Var::reg`.
const OP_REG0: u8 = 0x50;

/// The distance from this compiler's frame pointer to the CFA.
///
/// The prologue is `push %rbp; mov %rsp, %rbp` every time, so throughout the
/// body %rbp is sixteen bytes below the CFA: the call pushed a return address
/// and the prologue pushed the old %rbp. A local this compiler places at
/// `-4(%rbp)` is therefore at `DW_OP_fbreg -20`, which is the number gcc
/// writes for the same slot - taken from the control rather than reasoned out
/// alone, because an off-by-sixteen here prints a neighbouring variable's
/// value under this one's name and reads like a miscompile.
const CFA_FROM_RBP: i64 = 16;

/// One attribute value, in the form its abbreviation declares.
#[derive(Clone, Debug)]
enum Val {
    /// `DW_FORM_data1`.
    U8(u8),
    /// `DW_FORM_udata`.
    Uleb(u64),
    /// `DW_FORM_sdata`.
    Sleb(i64),
    /// `DW_FORM_strp`: four bytes, emitted as a reference to a label in
    /// `.debug_str` so the assembler places the string.
    Str(usize),
    /// `DW_FORM_sec_offset` naming the start of `.debug_line`, which the
    /// assembler produces and whose offset is therefore a label.
    LineTable,
    /// `DW_FORM_addr`: eight bytes holding a text label, which needs a
    /// relocation and so cannot be a number here.
    Addr(String),
    /// `DW_FORM_data8` holding `end - start`, which is `DW_AT_high_pc` as a
    /// length. Two labels rather than one, because the assembler computes the
    /// difference and this knows neither address.
    Len(String, String),
    /// `DW_FORM_ref4` to the DIE describing a type.
    TypeRef(TypeId),
    /// `DW_FORM_exprloc`: a length, then the bytes of a DWARF expression.
    Expr(Vec<u8>),
    /// `DW_FORM_flag_present`, which occupies NO bytes in the DIE - its
    /// presence in the abbreviation is the value.
    Present,
}

impl Val {
    /// How many bytes this value occupies in `.debug_info`.
    fn size(&self) -> u64 {
        match self {
            Val::U8(_) => 1,
            Val::Uleb(v) => uleb_len(*v),
            Val::Sleb(v) => sleb_len(*v),
            Val::Str(_) | Val::LineTable | Val::TypeRef(_) => 4,
            Val::Addr(_) | Val::Len(..) => 8,
            Val::Expr(b) => uleb_len(b.len() as u64) + b.len() as u64,
            Val::Present => 0,
        }
    }

    /// The form this value is written in, so a DIE built here and the
    /// abbreviation it names cannot disagree about shape. Checked rather than
    /// assumed: see `a_die_matches_the_abbreviation_it_names`.
    fn form(&self) -> u32 {
        match self {
            Val::U8(_) => FORM_DATA1,
            Val::Uleb(_) => FORM_UDATA,
            Val::Sleb(_) => FORM_SDATA,
            Val::Str(_) => FORM_STRP,
            Val::LineTable => FORM_SEC_OFFSET,
            Val::Addr(_) => FORM_ADDR,
            Val::Len(..) => FORM_DATA8,
            Val::TypeRef(_) => FORM_REF4,
            Val::Expr(_) => FORM_EXPRLOC,
            Val::Present => FORM_FLAG_PRESENT,
        }
    }
}

fn uleb_len(mut v: u64) -> u64 {
    let mut n = 1;
    while v >= 0x80 {
        v >>= 7;
        n += 1;
    }
    n
}

/// The length of a signed LEB, counted by running the encoder's own loop.
///
/// A signed LEB stops when what is left of the value and the sign bit of the
/// last byte written agree, which is why -1 is one byte and 64 is two. Any
/// shorter rule - bits divided by seven - gets both of those wrong, and a
/// wrong length here moves every DIE after it.
fn sleb_len(v: i64) -> u64 {
    let mut v = v;
    let mut n = 0;
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        n += 1;
        if (v == 0 && byte & 0x40 == 0) || (v == -1 && byte & 0x40 != 0) {
            return n;
        }
    }
}

/// One DIE, or the zero byte that ends a list of children.
#[derive(Clone, Debug)]
enum Node {
    Die { abbrev: u32, vals: Vec<Val> },
    End,
}

impl Node {
    fn size(&self) -> u64 {
        match self {
            Node::Die { abbrev, vals } => {
                uleb_len(*abbrev as u64) + vals.iter().map(|v| v.size()).sum::<u64>()
            }
            Node::End => 1,
        }
    }
}

/// An abbreviation: the shape every DIE naming its code must have.
struct Abbrev {
    code: u32,
    tag: u32,
    children: bool,
    attrs: &'static [(u32, u32)],
}

/// THE WHOLE ABBREVIATION TABLE, in one place, as data.
///
/// Every DIE this module builds names one of these codes, and the test below
/// walks both: a DIE whose values are not the forms its abbreviation declares
/// produces a section that READS - `readelf` prints it without complaint - and
/// describes something else. That is the failure this table exists to make
/// impossible, and the reason it is data rather than a function that prints
/// directives.
const ABBREVS: &[Abbrev] = &[
    Abbrev {
        code: 1,
        tag: TAG_COMPILE_UNIT,
        children: true,
        attrs: &[
            (AT_PRODUCER, FORM_STRP),
            (AT_LANGUAGE, FORM_DATA1),
            (AT_NAME, FORM_STRP),
            (AT_COMP_DIR, FORM_STRP),
            (AT_LOW_PC, FORM_ADDR),
            (AT_HIGH_PC, FORM_DATA8),
            (AT_STMT_LIST, FORM_SEC_OFFSET),
        ],
    },
    // THE SAME UNIT WITHOUT A SPAN. See `Unit::span`.
    Abbrev {
        code: 2,
        tag: TAG_COMPILE_UNIT,
        children: true,
        attrs: &[
            (AT_PRODUCER, FORM_STRP),
            (AT_LANGUAGE, FORM_DATA1),
            (AT_NAME, FORM_STRP),
            (AT_COMP_DIR, FORM_STRP),
            (AT_STMT_LIST, FORM_SEC_OFFSET),
        ],
    },
    Abbrev {
        code: 3,
        tag: TAG_BASE_TYPE,
        children: false,
        attrs: &[
            (AT_BYTE_SIZE, FORM_DATA1),
            (AT_ENCODING, FORM_DATA1),
            (AT_NAME, FORM_STRP),
        ],
    },
    Abbrev {
        code: 4,
        tag: TAG_POINTER_TYPE,
        children: false,
        attrs: &[(AT_BYTE_SIZE, FORM_DATA1), (AT_TYPE, FORM_REF4)],
    },
    // A POINTER TO VOID, WHICH HAS NO `DW_AT_type` AT ALL. That absence is how
    // DWARF spells `void`: there is no base type for it, so a pointer with no
    // target type IS `void *`, and a `DW_AT_type` naming some stand-in would
    // be a pointer to the stand-in.
    Abbrev {
        code: 5,
        tag: TAG_POINTER_TYPE,
        children: false,
        attrs: &[(AT_BYTE_SIZE, FORM_DATA1)],
    },
    Abbrev {
        code: 6,
        tag: TAG_SUBPROGRAM,
        children: true,
        attrs: &[
            (AT_EXTERNAL, FORM_FLAG_PRESENT),
            (AT_NAME, FORM_STRP),
            (AT_DECL_FILE, FORM_DATA1),
            (AT_DECL_LINE, FORM_UDATA),
            (AT_TYPE, FORM_REF4),
            (AT_LOW_PC, FORM_ADDR),
            (AT_HIGH_PC, FORM_DATA8),
            (AT_FRAME_BASE, FORM_EXPRLOC),
        ],
    },
    // A FUNCTION RETURNING `void`, for the reason the pointer above has a
    // second shape.
    Abbrev {
        code: 7,
        tag: TAG_SUBPROGRAM,
        children: true,
        attrs: &[
            (AT_EXTERNAL, FORM_FLAG_PRESENT),
            (AT_NAME, FORM_STRP),
            (AT_DECL_FILE, FORM_DATA1),
            (AT_DECL_LINE, FORM_UDATA),
            (AT_LOW_PC, FORM_ADDR),
            (AT_HIGH_PC, FORM_DATA8),
            (AT_FRAME_BASE, FORM_EXPRLOC),
        ],
    },
    Abbrev {
        code: 8,
        tag: TAG_FORMAL_PARAMETER,
        children: false,
        attrs: &[
            (AT_NAME, FORM_STRP),
            (AT_DECL_FILE, FORM_DATA1),
            (AT_DECL_LINE, FORM_UDATA),
            (AT_TYPE, FORM_REF4),
            (AT_LOCATION, FORM_EXPRLOC),
        ],
    },
    Abbrev {
        code: 9,
        tag: TAG_VARIABLE,
        children: false,
        attrs: &[
            (AT_NAME, FORM_STRP),
            (AT_DECL_FILE, FORM_DATA1),
            (AT_DECL_LINE, FORM_UDATA),
            (AT_TYPE, FORM_REF4),
            (AT_LOCATION, FORM_EXPRLOC),
        ],
    },
    Abbrev {
        code: 10,
        tag: TAG_ARRAY_TYPE,
        children: true,
        attrs: &[(AT_TYPE, FORM_REF4)],
    },
    // THE SUBRANGE CARRIES NO `DW_AT_type`, which DWARF 4 section 5.11 makes
    // optional and which a reader then takes to be an unsigned integer the
    // width of an address. The attribute would need a `TypeId` for `unsigned
    // long`, and this compiler's type store mints one through `&mut Types` -
    // a mutable borrow the code generator has not got and should not take, to
    // say something every reader already assumes.
    Abbrev {
        code: 11,
        tag: TAG_SUBRANGE_TYPE,
        children: false,
        attrs: &[(AT_UPPER_BOUND, FORM_UDATA)],
    },
    // AN ARRAY WHOSE LENGTH THIS UNIT DOES NOT KNOW - `int a[]` as a parameter
    // or an `extern` - which is a subrange with NO BOUND rather than one with
    // a bound of zero. A zero says the array has one element, and a debugger
    // asked to print it prints one.
    Abbrev {
        code: 12,
        tag: TAG_SUBRANGE_TYPE,
        children: false,
        attrs: &[],
    },
    Abbrev {
        code: 13,
        tag: TAG_STRUCTURE_TYPE,
        children: true,
        attrs: &[(AT_NAME, FORM_STRP), (AT_BYTE_SIZE, FORM_UDATA)],
    },
    Abbrev {
        code: 14,
        tag: TAG_UNION_TYPE,
        children: true,
        attrs: &[(AT_NAME, FORM_STRP), (AT_BYTE_SIZE, FORM_UDATA)],
    },
    Abbrev {
        code: 15,
        tag: TAG_MEMBER,
        children: false,
        attrs: &[
            (AT_NAME, FORM_STRP),
            (AT_TYPE, FORM_REF4),
            (AT_DATA_MEMBER_LOCATION, FORM_UDATA),
        ],
    },
    // AN ENUMERATION WITH NO `DW_AT_type` EITHER, for the reason the subrange
    // has none: DWARF 4 makes it optional, this compiler stores every
    // enumeration in an `int`, and `DW_AT_byte_size` says so.
    Abbrev {
        code: 16,
        tag: TAG_ENUMERATION_TYPE,
        children: true,
        attrs: &[(AT_NAME, FORM_STRP), (AT_BYTE_SIZE, FORM_DATA1)],
    },
    Abbrev {
        code: 17,
        tag: TAG_ENUMERATOR,
        children: false,
        attrs: &[(AT_NAME, FORM_STRP), (AT_CONST_VALUE, FORM_SDATA)],
    },
    Abbrev {
        code: 18,
        tag: TAG_SUBROUTINE_TYPE,
        children: false,
        attrs: &[(AT_TYPE, FORM_REF4)],
    },
    Abbrev {
        code: 19,
        tag: TAG_SUBROUTINE_TYPE,
        children: false,
        attrs: &[],
    },
    // AN INCOMPLETE STRUCT OR UNION: declared and never defined in this unit,
    // which C allows for a type only ever used behind a pointer.
    // `DW_AT_declaration` is how a reader is told that the absent members are
    // unknown rather than none.
    Abbrev {
        code: 20,
        tag: TAG_STRUCTURE_TYPE,
        children: false,
        attrs: &[(AT_NAME, FORM_STRP), (AT_DECLARATION, FORM_FLAG_PRESENT)],
    },
    Abbrev {
        code: 21,
        tag: TAG_UNION_TYPE,
        children: false,
        attrs: &[(AT_NAME, FORM_STRP), (AT_DECLARATION, FORM_FLAG_PRESENT)],
    },
];

fn abbrev(code: u32) -> &'static Abbrev {
    ABBREVS
        .iter()
        .find(|a| a.code == code)
        .expect("every DIE names a code in the table")
}

/// A function, as the unit needs it described.
pub struct Sub {
    /// The assembler symbol, which is the name a debugger shows.
    pub name: String,
    /// What it returns, for `DW_AT_type`.
    pub ret: TypeId,
    /// The file's index in the line table, and the line it was declared on.
    pub file: u32,
    pub line: u32,
    /// The labels the emitter placed round the body.
    pub begin: String,
    pub end: String,
    /// Its parameters and locals, in declaration order.
    pub vars: Vec<Var>,
    /// HOW FAR THE CFA IS ABOVE %rbp IN THIS FUNCTION.
    ///
    /// [`CFA_FROM_RBP`] in a function that promotes nothing, which is what
    /// that constant is written for. `x86::promote` pushes the registers it
    /// gives locals before `push %rbp`, with eight bytes of pad when there
    /// is an odd number of them, and every `DW_OP_fbreg` offset in the
    /// function moves by the total - so this is not a distance the debug
    /// writer can assume.
    pub cfa_from_rbp: i64,
}

/// A parameter or a local.
pub struct Var {
    pub name: String,
    pub ty: TypeId,
    pub is_param: bool,
    pub file: u32,
    pub line: u32,
    /// The frame offset this compiler gave it, which is from %rbp and is
    /// turned into a CFA-relative one here. See [`CFA_FROM_RBP`].
    ///
    /// Meaningless when `reg` is `Some`: a promoted local has no frame slot.
    pub offset: i64,
    /// THE DWARF NUMBER OF THE REGISTER IT LIVES IN, when it lives in one.
    ///
    /// `x86::promote` gives a local whose address is never taken one of the
    /// five callee-saved registers for the whole function, and then there is
    /// no frame slot to point at. `None` is the ordinary case, a slot.
    pub reg: Option<u8>,
}

/// One compilation unit's debug information.
pub struct Unit {
    /// `.debug_str`, as a list of distinct strings.
    strings: Vec<String>,
    str_at: HashMap<String, usize>,
    /// The DIEs that describe types, and which type each is for.
    ///
    /// KEPT APART FROM THE SUBPROGRAMS because a type met halfway through a
    /// function's children cannot be put there: a DIE's children are the
    /// nodes that follow it, so appending a struct's DIE while inside a
    /// function would make the struct a child of the function.
    type_nodes: Vec<Node>,
    type_at: HashMap<TypeId, usize>,
    /// The DIEs that describe functions and their variables.
    sub_nodes: Vec<Node>,
    producer: String,
    name: String,
    comp_dir: String,
    /// The labels bounding all the code in this unit, when it is one stretch.
    span: Option<(String, String)>,
}

impl Unit {
    pub fn new(name: &str, comp_dir: &str, producer: &str) -> Unit {
        Unit {
            strings: Vec::new(),
            str_at: HashMap::new(),
            type_nodes: Vec::new(),
            type_at: HashMap::new(),
            sub_nodes: Vec::new(),
            producer: producer.to_string(),
            name: name.to_string(),
            comp_dir: comp_dir.to_string(),
            span: None,
        }
    }

    /// THE LABELS ROUND ALL THE CODE, when there is one stretch of it.
    ///
    /// `DW_AT_low_pc` and `DW_AT_high_pc` on the unit say "this unit's code is
    /// this one range", and a unit with a `comdat` function in a section of
    /// its own HAS NO SUCH RANGE: the correct answer there is `DW_AT_ranges`,
    /// a list, which DWARF 4 keeps in a `.debug_ranges` section this does not
    /// write. So the pair is emitted when it is true and LEFT OUT when it is
    /// not, rather than written as the span of the ordinary text and quietly
    /// wrong about where the rest lives. A unit with no range is legal, and a
    /// reader falls back to the subprogram DIEs, each of which carries its own
    /// pair.
    pub fn span(&mut self, begin: &str, end: &str) {
        self.span = Some((begin.to_string(), end.to_string()));
    }

    /// Whether anything has been described, so a unit with nothing in it can
    /// be left out altogether rather than emitted as a header.
    pub fn is_empty(&self) -> bool {
        self.sub_nodes.is_empty()
    }

    fn string(&mut self, s: &str) -> usize {
        if let Some(i) = self.str_at.get(s) {
            return *i;
        }
        let i = self.strings.len();
        self.strings.push(s.to_string());
        self.str_at.insert(s.to_string(), i);
        i
    }

    /// Describe a function and everything it declares.
    pub fn function(&mut self, t: &Types, s: &Sub) {
        let name = Val::Str(self.string(&s.name));
        let void = matches!(t.kind(s.ret), TyKind::Void);
        if !void {
            self.ty(t, s.ret);
        }
        let mut vals = vec![
            Val::Present,
            name,
            Val::U8(s.file.min(255) as u8),
            Val::Uleb(s.line as u64),
        ];
        if !void {
            vals.push(Val::TypeRef(s.ret));
        }
        vals.push(Val::Addr(s.begin.clone()));
        vals.push(Val::Len(s.end.clone(), s.begin.clone()));
        vals.push(Val::Expr(vec![OP_CALL_FRAME_CFA]));
        self.sub_nodes.push(Node::Die {
            abbrev: if void { 7 } else { 6 },
            vals,
        });
        for v in &s.vars {
            self.variable(t, v, s.cfa_from_rbp);
        }
        self.sub_nodes.push(Node::End);
    }

    fn variable(&mut self, t: &Types, v: &Var, cfa_from_rbp: i64) {
        if matches!(t.kind(v.ty), TyKind::Void) {
            // A LOCAL OF TYPE `void` CANNOT BE DECLARED IN C, so this is a
            // slot the compiler made for itself. Describing it would need a
            // `DW_AT_type` there is no DIE for.
            return;
        }
        self.ty(t, v.ty);
        let name = Val::Str(self.string(&v.name));
        let expr = match v.reg {
            // IN A REGISTER, so there is no offset to write. One byte, and
            // the debugger reads the register rather than memory.
            Some(n) => vec![OP_REG0 + n],
            None => {
                let mut expr = vec![OP_FBREG];
                sleb(&mut expr, v.offset - cfa_from_rbp);
                expr
            }
        };
        self.sub_nodes.push(Node::Die {
            abbrev: if v.is_param { 8 } else { 9 },
            vals: vec![
                name,
                Val::U8(v.file.min(255) as u8),
                Val::Uleb(v.line as u64),
                Val::TypeRef(v.ty),
                Val::Expr(expr),
            ],
        });
    }

    /// Make sure a DIE exists for this type and for everything it is built
    /// from.
    ///
    /// THE SLOT IS RESERVED BEFORE THE DIE IS BUILT, which is not fussiness:
    /// `struct node { struct node *next; }` - the shape half of C is made of
    /// - would otherwise ask for its own DIE while building it and recurse
    /// until the stack ended.
    fn ty(&mut self, t: &Types, id: TypeId) {
        if self.type_at.contains_key(&id) {
            return;
        }
        if matches!(t.kind(id), TyKind::Void) {
            // VOID HAS NO DIE. DWARF says so by omission, and every caller
            // here checks for it before asking for a reference.
            return;
        }
        let at = self.type_nodes.len();
        self.type_at.insert(id, at);
        self.type_nodes.push(Node::End);
        let (die, kids) = self.build(t, id);
        self.type_nodes[at] = die;
        self.type_nodes.extend(kids);
    }

    /// The DIE for one type, and the children that follow it.
    fn build(&mut self, t: &Types, id: TypeId) -> (Node, Vec<Node>) {
        match t.kind(id).clone() {
            TyKind::Void => unreachable!("`ty` returns before this"),
            TyKind::Int(k, signed) => {
                let (bytes, name, enc) = int_shape(k, signed);
                let s = Val::Str(self.string(name));
                (
                    Node::Die {
                        abbrev: 3,
                        vals: vec![Val::U8(bytes), Val::U8(enc), s],
                    },
                    Vec::new(),
                )
            }
            TyKind::Float(bytes) => {
                let name = if bytes == 4 { "float" } else { "double" };
                let s = Val::Str(self.string(name));
                (
                    Node::Die {
                        abbrev: 3,
                        vals: vec![Val::U8(bytes as u8), Val::U8(ATE_FLOAT), s],
                    },
                    Vec::new(),
                )
            }
            TyKind::Ptr(to) => {
                if matches!(t.kind(to), TyKind::Void) {
                    return (
                        Node::Die {
                            abbrev: 5,
                            vals: vec![Val::U8(8)],
                        },
                        Vec::new(),
                    );
                }
                self.ty(t, to);
                (
                    Node::Die {
                        abbrev: 4,
                        vals: vec![Val::U8(8), Val::TypeRef(to)],
                    },
                    Vec::new(),
                )
            }
            TyKind::Array(of, n) => {
                self.ty(t, of);
                let sub = match n {
                    Some(count) if count > 0 => Node::Die {
                        abbrev: 11,
                        // UPPER BOUND AND NOT COUNT: DWARF's subrange names
                        // the LAST VALID INDEX, so an array of ten has an
                        // upper bound of nine. The count here makes every
                        // array one element too long, and a debugger printing
                        // it reads a neighbour's bytes as the last element.
                        vals: vec![Val::Uleb(count - 1)],
                    },
                    // A ZERO-LENGTH ARRAY - `char buf[0]`, the trailing-member
                    // idiom - has no last valid index, so it takes the same
                    // shape as one whose length is unknown.
                    _ => Node::Die {
                        abbrev: 12,
                        vals: Vec::new(),
                    },
                };
                (
                    Node::Die {
                        abbrev: 10,
                        vals: vec![Val::TypeRef(of)],
                    },
                    vec![sub, Node::End],
                )
            }
            TyKind::Func(f) => {
                if matches!(t.kind(f.ret), TyKind::Void) {
                    return (
                        Node::Die {
                            abbrev: 19,
                            vals: Vec::new(),
                        },
                        Vec::new(),
                    );
                }
                self.ty(t, f.ret);
                (
                    Node::Die {
                        abbrev: 18,
                        vals: vec![Val::TypeRef(f.ret)],
                    },
                    Vec::new(),
                )
            }
            TyKind::Record(r) => {
                let rec = &t.records[r];
                let label = rec
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("<anonymous {r}>"));
                let is_union = rec.is_union;
                let complete = rec.complete;
                let size = rec.size;
                let fields: Vec<(String, TypeId, u64, bool)> = rec
                    .fields
                    .iter()
                    .map(|f| (f.name.clone(), f.ty, f.offset, f.bit_width.is_some()))
                    .collect();
                let nm = Val::Str(self.string(&label));
                if !complete {
                    return (
                        Node::Die {
                            abbrev: if is_union { 21 } else { 20 },
                            vals: vec![nm, Val::Present],
                        },
                        Vec::new(),
                    );
                }
                let mut kids = Vec::new();
                for (name, fty, offset, is_bitfield) in fields {
                    // A BIT-FIELD IS LEFT OUT rather than described as a whole
                    // member at its storage unit's offset. DWARF has
                    // `DW_AT_bit_size` and `DW_AT_data_bit_offset` for one and
                    // this does not write them; a member described without
                    // them would show its neighbours' bits as part of its own
                    // value, which is a wrong answer where an absence is a
                    // gap. G-30 closed the bit-field itself; this is its
                    // debug information and is named in G-36's own entry.
                    if is_bitfield {
                        continue;
                    }
                    if matches!(t.kind(fty), TyKind::Void) {
                        continue;
                    }
                    self.ty(t, fty);
                    let fname = Val::Str(self.string(&name));
                    kids.push(Node::Die {
                        abbrev: 15,
                        vals: vec![fname, Val::TypeRef(fty), Val::Uleb(offset)],
                    });
                }
                kids.push(Node::End);
                (
                    Node::Die {
                        abbrev: if is_union { 14 } else { 13 },
                        vals: vec![nm, Val::Uleb(size)],
                    },
                    kids,
                )
            }
            TyKind::Enum(e) => {
                let def = &t.enums[e];
                let label = def
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("<anonymous enum {e}>"));
                let members: Vec<(String, i64)> =
                    def.values.iter().map(|(n, v)| (n.clone(), *v)).collect();
                let nm = Val::Str(self.string(&label));
                let mut kids = Vec::new();
                for (name, v) in members {
                    let mn = Val::Str(self.string(&name));
                    kids.push(Node::Die {
                        abbrev: 17,
                        vals: vec![mn, Val::Sleb(v)],
                    });
                }
                kids.push(Node::End);
                (
                    Node::Die {
                        abbrev: 16,
                        vals: vec![nm, Val::U8(4)],
                    },
                    kids,
                )
            }
        }
    }

    /// Every DIE of this unit, in the order they are emitted.
    fn nodes(&self) -> Vec<Node> {
        let mut root = vec![
            Val::Str(self.str_at[&self.producer]),
            Val::U8(LANG_C99),
            Val::Str(self.str_at[&self.name]),
            Val::Str(self.str_at[&self.comp_dir]),
        ];
        let code = match &self.span {
            Some((b, e)) => {
                root.push(Val::Addr(b.clone()));
                root.push(Val::Len(e.clone(), b.clone()));
                1
            }
            None => 2,
        };
        root.push(Val::LineTable);
        let mut out = vec![Node::Die {
            abbrev: code,
            vals: root,
        }];
        out.extend(self.sub_nodes.iter().cloned());
        out.extend(self.type_nodes.iter().cloned());
        out.push(Node::End);
        out
    }

    /// The byte offset of each type's DIE from the start of this unit.
    ///
    /// THE HEADER IS ELEVEN BYTES in DWARF 4 - a four-byte length, a two-byte
    /// version, a four-byte abbreviation offset and one byte of address size -
    /// so the first DIE is at eleven and not at zero. A reference computed
    /// from zero points into the header of the unit it belongs to, which
    /// `readelf` prints as a DIE with an abbreviation code the table has not
    /// got.
    fn offsets(&self, nodes: &[Node]) -> HashMap<TypeId, u64> {
        const HEADER: u64 = 11;
        let mut at = HEADER;
        let mut per_node = Vec::with_capacity(nodes.len());
        for n in nodes {
            per_node.push(at);
            at += n.size();
        }
        // The type DIEs follow the root DIE and every subprogram node.
        let base = 1 + self.sub_nodes.len();
        let mut out = HashMap::new();
        for (id, i) in &self.type_at {
            out.insert(*id, per_node[base + *i]);
        }
        out
    }

    /// The assembler directives for this unit's debug sections.
    pub fn render(&mut self) -> String {
        // The strings the root DIE names have to exist before it is built.
        let producer = self.producer.clone();
        let name = self.name.clone();
        let dir = self.comp_dir.clone();
        self.string(&producer);
        self.string(&name);
        self.string(&dir);

        let nodes = self.nodes();
        let offsets = self.offsets(&nodes);
        let mut out = String::new();

        out.push_str("  .section .debug_info,\"\",@progbits\n");
        out.push_str(".Ldebug_info0:\n");
        // THE LENGTH AS A LABEL DIFFERENCE rather than a number. The sizes are
        // computed above for the references; the assembler computing this one
        // means the two cannot disagree about where the unit ends - and if
        // they did, a reader would stop inside the last DIE.
        out.push_str("  .long .Ldebug_info_end0-.Ldebug_info_begin0\n");
        out.push_str(".Ldebug_info_begin0:\n");
        out.push_str("  .value 4\n");
        out.push_str("  .long .Ldebug_abbrev0\n");
        out.push_str("  .byte 8\n");
        for n in &nodes {
            match n {
                Node::End => out.push_str("  .byte 0\n"),
                Node::Die { abbrev, vals } => {
                    let _ = writeln!(out, "  .uleb128 {abbrev}");
                    for v in vals {
                        match v {
                            Val::U8(b) => {
                                let _ = writeln!(out, "  .byte {b}");
                            }
                            Val::Uleb(v) => {
                                let _ = writeln!(out, "  .uleb128 {v}");
                            }
                            Val::Sleb(v) => {
                                let _ = writeln!(out, "  .sleb128 {v}");
                            }
                            Val::Str(i) => {
                                let _ = writeln!(out, "  .long .LDWS{i}");
                            }
                            Val::LineTable => out.push_str("  .long .Ldebug_line0\n"),
                            Val::Addr(l) => {
                                let _ = writeln!(out, "  .quad {l}");
                            }
                            Val::Len(a, b) => {
                                let _ = writeln!(out, "  .quad {a}-{b}");
                            }
                            Val::TypeRef(id) => {
                                let at = offsets
                                    .get(id)
                                    .copied()
                                    .expect("every referenced type has a DIE");
                                let _ = writeln!(out, "  .long {at}");
                            }
                            Val::Expr(b) => {
                                let _ = writeln!(out, "  .uleb128 {}", b.len());
                                for byte in b {
                                    let _ = writeln!(out, "  .byte {byte}");
                                }
                            }
                            Val::Present => {}
                        }
                    }
                }
            }
        }
        out.push_str(".Ldebug_info_end0:\n");

        // THE ABBREVIATION TABLE, WHOLE, whether or not every code is used. A
        // reader looks a code up when it meets one, so an unused entry costs
        // bytes and nothing else - and a table built from the codes that
        // happened to be used is a table whose shape changes with the program,
        // which is a second thing that can be wrong.
        out.push_str("  .section .debug_abbrev,\"\",@progbits\n");
        out.push_str(".Ldebug_abbrev0:\n");
        for a in ABBREVS {
            let _ = writeln!(out, "  .uleb128 {}", a.code);
            let _ = writeln!(out, "  .uleb128 {}", a.tag);
            let _ = writeln!(out, "  .byte {}", u8::from(a.children));
            for (at, form) in a.attrs {
                let _ = writeln!(out, "  .uleb128 {at}");
                let _ = writeln!(out, "  .uleb128 {form}");
            }
            out.push_str("  .uleb128 0\n  .uleb128 0\n");
        }
        out.push_str("  .byte 0\n");

        // `.Ldebug_line0` IS A LABEL IN A SECTION LEFT EMPTY HERE. The
        // assembler fills `.debug_line` from the `.loc` directives in the
        // text; this declares the section so the label exists and the unit's
        // `DW_AT_stmt_list` has something to point at.
        out.push_str("  .section .debug_line,\"\",@progbits\n");
        out.push_str(".Ldebug_line0:\n");

        out.push_str("  .section .debug_str,\"MS\",@progbits,1\n");
        for (i, s) in self.strings.iter().enumerate() {
            let _ = writeln!(out, ".LDWS{i}:");
            let _ = writeln!(out, "  .string \"{}\"", escape(s));
        }
        out
    }
}

/// How a C integer type is described: its size, the name a debugger shows and
/// its DWARF encoding.
///
/// `char` IS ITS OWN ENCODING and not a one-byte integer. DWARF has
/// `DW_ATE_signed_char` and `DW_ATE_unsigned_char` so a debugger prints `'a'`
/// where the program wrote a character and `97` where it wrote a number, which
/// is the whole difference between the two in a debugger session; `_Bool`
/// likewise has `DW_ATE_boolean` so it prints `true` rather than `1`.
fn int_shape(k: IntKind, signed: bool) -> (u8, &'static str, u8) {
    match (k, signed) {
        (IntKind::Bool, _) => (1, "_Bool", ATE_BOOLEAN),
        (IntKind::Char, true) => (1, "char", ATE_SIGNED_CHAR),
        (IntKind::Char, false) => (1, "unsigned char", ATE_UNSIGNED_CHAR),
        (IntKind::Short, true) => (2, "short int", ATE_SIGNED),
        (IntKind::Short, false) => (2, "short unsigned int", ATE_UNSIGNED),
        (IntKind::Int, true) => (4, "int", ATE_SIGNED),
        (IntKind::Int, false) => (4, "unsigned int", ATE_UNSIGNED),
        (IntKind::Long, true) => (8, "long int", ATE_SIGNED),
        (IntKind::Long, false) => (8, "long unsigned int", ATE_UNSIGNED),
        (IntKind::LongLong, true) => (8, "long long int", ATE_SIGNED),
        (IntKind::LongLong, false) => (8, "long long unsigned int", ATE_UNSIGNED),
    }
}

fn sleb(out: &mut Vec<u8>, v: i64) {
    let mut v = v;
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && byte & 0x40 == 0) || (v == -1 && byte & 0x40 != 0);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            return;
        }
    }
}

/// A string as the assembler's `.string` directive takes it.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cc::ast::{Field, FuncTy, Record, Types};

    /// EVERY DIE'S VALUES ARE THE FORMS ITS ABBREVIATION DECLARES.
    ///
    /// This is the one error in a DWARF writer that produces a section which
    /// reads: a reader takes the abbreviation's word for the shape, so a DIE
    /// built with a `data1` where the table says `udata` is parsed as a
    /// `udata` and every byte after it in that DIE is read as the wrong
    /// attribute. `readelf` prints the result without complaint and the values
    /// are nonsense. So the two are walked together here rather than trusted
    /// to stay in step.
    #[test]
    fn a_die_matches_the_abbreviation_it_names() {
        let mut t = Types::new();
        let i = t.int_t();
        let c = t.char_t();
        let pc = t.ptr(c);
        let arr = t.array(i, Some(10));
        let open = t.array(i, None);
        let r = t.new_record(Some("point".into()), false);
        {
            let rec = &mut t.records[r];
            rec.fields = vec![
                Field {
                    name: "x".into(),
                    ty: i,
                    offset: 0,
                    bit_width: None,
                    bit_offset: 0,
                    align: None,
                },
                Field {
                    name: "y".into(),
                    ty: i,
                    offset: 4,
                    bit_width: None,
                    bit_offset: 0,
                    align: None,
                },
            ];
            rec.size = 8;
            rec.align = 4;
            rec.complete = true;
        }
        let rec_ty = t.add(TyKind::Record(r));
        let fty = t.add(TyKind::Func(FuncTy {
            ret: i,
            params: Vec::new(),
            variadic: false,
            has_proto: true,
        }));
        let pf = t.ptr(fty);

        let mut u = Unit::new("t.c", "/w", "librarian");
        u.span(".Ltext0", ".Letext0");
        u.function(
            &t,
            &Sub {
                name: "f".into(),
                ret: i,
                file: 1,
                line: 3,
                begin: ".LFB0".into(),
                end: ".LFE0".into(),
                vars: vec![
                    Var {
                        name: "p".into(),
                        ty: pc,
                        is_param: true,
                        file: 1,
                        line: 3,
                        offset: -8,
                        reg: None,
                    },
                    Var {
                        name: "n".into(),
                        ty: i,
                        is_param: false,
                        file: 1,
                        line: 4,
                        offset: -12,
                        reg: None,
                    },
                    Var {
                        name: "a".into(),
                        ty: arr,
                        is_param: false,
                        file: 1,
                        line: 5,
                        offset: -56,
                        reg: None,
                    },
                    Var {
                        name: "o".into(),
                        ty: open,
                        is_param: false,
                        file: 1,
                        line: 6,
                        offset: -64,
                        reg: None,
                    },
                    Var {
                        name: "s".into(),
                        ty: rec_ty,
                        is_param: false,
                        file: 1,
                        line: 7,
                        offset: -72,
                        reg: None,
                    },
                    Var {
                        name: "g".into(),
                        ty: pf,
                        is_param: false,
                        file: 1,
                        line: 8,
                        offset: -80,
                        reg: None,
                    },
                ],
                cfa_from_rbp: CFA_FROM_RBP,
            },
        );
        u.function(
            &t,
            &Sub {
                name: "v".into(),
                ret: crate::cc::ast::VOID,
                file: 1,
                line: 10,
                begin: ".LFB1".into(),
                end: ".LFE1".into(),
                vars: Vec::new(),
                cfa_from_rbp: CFA_FROM_RBP,
            },
        );
        u.string("librarian");
        u.string("t.c");
        u.string("/w");

        let nodes = u.nodes();
        let mut dies = 0;
        for n in &nodes {
            let Node::Die { abbrev: code, vals } = n else {
                continue;
            };
            dies += 1;
            let a = abbrev(*code);
            assert_eq!(
                vals.len(),
                a.attrs.len(),
                "abbreviation {} declares {} attribute(s) and the DIE has {}",
                a.code,
                a.attrs.len(),
                vals.len()
            );
            for (v, (at, form)) in vals.iter().zip(a.attrs) {
                assert_eq!(
                    v.form(),
                    *form,
                    "abbreviation {}, attribute {at:#x}: the table says form {form:#x} and the DIE holds {:#x}",
                    a.code,
                    v.form()
                );
            }
        }
        assert!(dies > 10, "the fixture only produced {dies} DIEs");

        // AND EVERY `ref4` POINTS AT A DIE. An offset into the middle of one
        // reads as whatever byte is there, which is the other half of the same
        // failure.
        let offsets = u.offsets(&nodes);
        let mut starts = Vec::new();
        let mut at = 11u64;
        for n in &nodes {
            starts.push(at);
            at += n.size();
        }
        for (_, off) in &offsets {
            assert!(
                starts.contains(off),
                "a type reference points at {off}, which is not the start of a DIE"
            );
        }
    }

    /// THE LENGTHS ARE THE ENCODER'S OWN, which is what makes every offset
    /// right. `sleb_len` is counted by running the encoding loop; this checks
    /// it against the bytes that loop actually writes, for the values where a
    /// bits-divided-by-seven rule gets it wrong.
    #[test]
    fn a_signed_lebs_length_is_the_length_it_encodes_to() {
        for v in [
            0i64,
            1,
            -1,
            63,
            64,
            -64,
            -65,
            127,
            -128,
            8191,
            -8192,
            -20,
            i64::MIN,
            i64::MAX,
        ] {
            let mut b = Vec::new();
            sleb(&mut b, v);
            assert_eq!(b.len() as u64, sleb_len(v), "{v}");
        }
        // The one a reader has to be able to check by hand: -20 is the offset
        // of the first local in a frame with one `int` in it.
        let mut b = Vec::new();
        sleb(&mut b, -20);
        assert_eq!(b, vec![0x6c]);
    }

    /// AN ARRAY OF TEN HAS AN UPPER BOUND OF NINE.
    ///
    /// Its own test because the two numbers are both plausible, the section
    /// reads either way, and the only visible difference is a debugger
    /// printing eleven elements for an array of ten - the eleventh being
    /// whatever lies after it in the frame.
    #[test]
    fn an_arrays_bound_is_its_last_index_and_not_its_length() {
        let mut t = Types::new();
        let i = t.int_t();
        let ten = t.array(i, Some(10));
        let mut u = Unit::new("t.c", "/w", "librarian");
        u.ty(&t, ten);
        let bound = u
            .type_nodes
            .iter()
            .find_map(|n| match n {
                Node::Die { abbrev: 11, vals } => Some(vals.clone()),
                _ => None,
            })
            .expect("a bounded subrange");
        assert!(matches!(bound.as_slice(), [Val::Uleb(9)]), "{bound:?}");
    }

    /// A STRUCT THAT POINTS AT ITSELF TERMINATES.
    ///
    /// `struct node { struct node *next; }` is the shape half of C is built
    /// from, and the obvious recursive walk asks for the struct's DIE while
    /// building the struct's DIE.
    #[test]
    fn a_self_referential_struct_does_not_recurse_forever() {
        let mut t = Types::new();
        let r = t.new_record(Some("node".into()), false);
        let rec_ty = t.add(TyKind::Record(r));
        let p = t.ptr(rec_ty);
        {
            let rec = &mut t.records[r];
            rec.fields = vec![Field {
                name: "next".into(),
                ty: p,
                offset: 0,
                bit_width: None,
                bit_offset: 0,
                align: None,
            }];
            rec.size = 8;
            rec.align = 8;
            rec.complete = true;
        }
        let mut u = Unit::new("t.c", "/w", "librarian");
        u.ty(&t, rec_ty);
        assert!(u.type_at.contains_key(&rec_ty));
        assert!(u.type_at.contains_key(&p));
        // AND THE PLACEHOLDER IS GONE. The slot is reserved with an `End` and
        // overwritten; one left behind would be a stray zero byte in the
        // middle of the unit, which ends a child list early.
        let at = u.type_at[&rec_ty];
        assert!(
            matches!(u.type_nodes[at], Node::Die { .. }),
            "placeholder left"
        );
    }

    /// A UNIT NAMES THE SECTIONS AND THE ABBREVIATION TABLE IS WHOLE.
    #[test]
    fn the_rendered_unit_has_the_four_sections() {
        let mut t = Types::new();
        let i = t.int_t();
        let mut u = Unit::new("t.c", "/w", "librarian 1");
        u.span(".Ltext0", ".Letext0");
        u.function(
            &t,
            &Sub {
                name: "main".into(),
                ret: i,
                file: 1,
                line: 2,
                begin: ".LFB0".into(),
                end: ".LFE0".into(),
                vars: Vec::new(),
                cfa_from_rbp: CFA_FROM_RBP,
            },
        );
        let text = u.render();
        for s in [".debug_info", ".debug_abbrev", ".debug_line", ".debug_str"] {
            assert!(text.contains(s), "{s} missing from:\n{text}");
        }
        assert!(text.contains("  .value 4\n"), "the version is not 4");
        assert!(
            text.contains(".quad .LFE0-.LFB0"),
            "high_pc is not a length"
        );
        // Every abbreviation code reaches the table.
        for a in ABBREVS {
            assert!(
                text.contains(&format!("  .uleb128 {}\n  .uleb128 {}\n", a.code, a.tag)),
                "abbreviation {} is not in the rendered table",
                a.code
            );
        }
    }

    /// Keeps `Record` named in this file's imports honest.
    #[test]
    fn a_record_is_what_the_type_store_calls_it() {
        let _: Option<Record> = None;
    }
}
