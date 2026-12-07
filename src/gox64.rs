//! Go-ABI amd64 code, for the object [`crate::gowrite`] writes.
//!
//! [`crate::x64`] already turns [`crate::lowering::RegisterProgram`] into
//! assembly for the platform's own convention, and that is not the
//! convention a Go object is written in. The difference is not a detail of
//! register choice:
//!
//! - **A Go function checks its own stack before it uses it.** Every call
//!   begins by comparing `SP` against `g.stackguard0` - `0x10(R14)`, because
//!   `R14` holds the current goroutine - and jumps to a tail that calls
//!   `runtime.morestack_noctxt` and starts again. A Go function that skipped
//!   it would run until a goroutine's 8 KiB stack ran out and then write
//!   past it.
//! - **There is no `printf`.** The front ends here lower printing to one
//!   `RegOp::Call` of the C library's `printf` with a format built from the
//!   argument types. The Go runtime has no such function: it has
//!   `printlock`, one `print...` per kind, and `printunlock`, which is what
//!   Go's own compiler emits for the `print` builtin. So the format string
//!   is WALKED here and becomes that sequence.
//! - **Arguments go in registers, in a fixed order, and `printstring` takes
//!   two.** ABIInternal passes integer arguments in `AX`, `BX`, `CX`, `DI`,
//!   `SI`, `R8`, `R9`, `R10`, `R11`. A Go string is a pointer and a length,
//!   so `runtime.printstring` is called with the address in `AX` and the
//!   length in `BX` - which is why only a string this compiler knows the
//!   text of can be printed through here, and why one that arrived at run
//!   time is refused by name.
//!
//! ## Every slot is a frame slot, and none of them holds a pointer
//!
//! The register form's virtual registers are eight-byte frame slots, which
//! is what [`crate::x64`] makes of them too. That decides the collector's
//! question for us: the only addresses this ever stores in a slot are
//! addresses of string constants in read-only data, so the frame's pointer
//! bitmap is all zeros and correct rather than all zeros and hopeful. A heap
//! pointer in a frame would need a real bitmap, and nothing here can make
//! one: this compiler has no way to allocate.

use crate::lowering::{Reg, RegOp, RegisterProgram};

/// What a relocation in the generated code points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A function in the Go runtime, by name.
    Runtime(String),
    /// One of [`Compiled::rodata`], by index.
    Rodata(usize),
}

/// One patch the object writer turns into a relocation.
#[derive(Clone, Debug)]
pub struct Patch {
    /// Where in the code the four bytes are.
    pub off: u32,
    /// One of [`crate::gowrite::rel`].
    pub kind: u16,
    /// What it points at.
    pub target: Target,
}

/// A compiled function.
#[derive(Clone, Debug)]
pub struct Compiled {
    /// The instructions.
    pub code: Vec<u8>,
    /// The patches to apply to them.
    pub patches: Vec<Patch>,
    /// Read-only data this function needs: a name and its bytes.
    pub rodata: Vec<(String, Vec<u8>)>,
    /// The frame, in bytes, the saved frame pointer NOT included.
    pub frame: u32,
    /// The stack-pointer delta program, as `(delta, up to this offset)`.
    pub sp: Vec<(i32, u32)>,
}

/// The largest frame the one-instruction stack check covers.
///
/// `runtime/stack.go`'s `StackSmall`. Above it the check has to subtract the
/// frame from `SP` before comparing, because a frame that big can step over
/// the guard page in one go.
const STACK_SMALL: u32 = 128;

/// The eight bytes of a slot, as a displacement from the frame pointer.
fn slot(reg: Reg) -> i32 {
    -8 * (reg as i32 + 1)
}

struct Out {
    code: Vec<u8>,
    patches: Vec<Patch>,
    rodata: Vec<(String, Vec<u8>)>,
}

impl Out {
    /// `MOVQ $value, slot`.
    fn store_imm(&mut self, reg: Reg, value: i32) {
        self.code.extend([0x48, 0xc7, 0x85]);
        self.code.extend(slot(reg).to_le_bytes());
        self.code.extend(value.to_le_bytes());
    }

    /// `MOVQ slot, RAX` and friends: `base` is the ModRM middle bits.
    fn load(&mut self, into: u8, reg: Reg) {
        self.code.extend([0x48, 0x8b, 0x85 | (into << 3)]);
        self.code.extend(slot(reg).to_le_bytes());
    }

    /// `MOVQ RAX, slot`.
    fn store(&mut self, from: u8, reg: Reg) {
        self.code.extend([0x48, 0x89, 0x85 | (from << 3)]);
        self.code.extend(slot(reg).to_le_bytes());
    }

    /// A two-operand arithmetic instruction with `RAX` and a slot.
    fn arith(&mut self, opcode: &[u8], reg: Reg) {
        self.code.extend(opcode);
        self.code.extend(slot(reg).to_le_bytes());
    }

    /// `LEAQ sym(IP), RAX`, with the patch that fills in the displacement.
    fn lea_rodata(&mut self, which: usize) {
        self.code.extend([0x48, 0x8d, 0x05]);
        self.patches.push(Patch {
            off: self.code.len() as u32,
            kind: crate::gowrite::rel::PCREL,
            target: Target::Rodata(which),
        });
        self.code.extend([0u8; 4]);
    }

    /// `MOVL $value, EAX` or `$value, EBX`.
    fn imm32(&mut self, opcode: u8, value: u32) {
        self.code.push(opcode);
        self.code.extend(value.to_le_bytes());
    }

    /// `CALL name`, with its patch.
    fn call(&mut self, name: &str) {
        self.code.push(0xe8);
        self.patches.push(Patch {
            off: self.code.len() as u32,
            kind: crate::gowrite::rel::CALL,
            target: Target::Runtime(name.to_string()),
        });
        self.code.extend([0u8; 4]);
    }

    /// A read-only data symbol for these bytes, reusing one that matches.
    fn constant(&mut self, package: &str, bytes: &[u8]) -> usize {
        if let Some(i) = self.rodata.iter().position(|(_, b)| b == bytes) {
            return i;
        }
        // THE NAME IS GO'S OWN SPELLING FOR A STRING CONSTANT, so a
        // disassembly of our object reads like a disassembly of theirs:
        // `go:string."librarian "`. A byte that would make the name
        // unreadable is spelled as an escape rather than put in raw.
        let mut shown = String::new();
        for &b in bytes {
            match b {
                b'\n' => shown.push_str("\\n"),
                b'\t' => shown.push_str("\\t"),
                b'"' => shown.push_str("\\\""),
                0x20..=0x7e => shown.push(b as char),
                _ => shown.push_str(&format!("\\x{b:02x}")),
            }
        }
        let name = format!("go:string.\"{shown}\"");
        // A name that is already taken by different bytes gets the package's
        // own prefix and a number, which is what a duplicate would otherwise
        // silently merge into.
        let name = if self.rodata.iter().any(|(n, _)| *n == name) {
            format!("{package}..stmp_{}", self.rodata.len())
        } else {
            name
        };
        self.rodata.push((name, bytes.to_vec()));
        self.rodata.len() - 1
    }
}

/// Compile the program's entry point for the Go ABI.
///
/// `package` names the package the symbols belong to, for the one case where
/// a string constant needs a name of its own.
pub fn compile(program: &RegisterProgram, package: &str) -> Result<Compiled, String> {
    if !program.functions.is_empty() {
        return Err(format!(
            "a Go archive of a program with {} function(s) beside the entry point. Each one \
is a text symbol with its own frame, stack check, pointer map and line table, and this \
writes those for the entry point only",
            program.functions.len()
        ));
    }
    let mut slots = 0u32;
    for op in &program.ops {
        for r in used(op) {
            slots = slots.max(r as u32 + 1);
        }
    }
    // Rounded to sixteen, which keeps the stack pointer where a call expects
    // it: the return address a CALL pushes is what makes it eight again.
    let frame = ((slots * 8) + 15) / 16 * 16;
    let mut o = Out {
        code: Vec::new(),
        patches: Vec::new(),
        rodata: Vec::new(),
    };

    // ---- the stack check
    if frame <= STACK_SMALL {
        // CMPQ SP, 0x10(R14)
        o.code.extend([0x49, 0x3b, 0x66, 0x10]);
    } else {
        // LEAQ -(frame - StackSmall)(SP), AX ; CMPQ AX, 0x10(R14)
        o.code.extend([0x48, 0x8d, 0x84, 0x24]);
        o.code
            .extend((-((frame - STACK_SMALL) as i32)).to_le_bytes());
        o.code.extend([0x49, 0x3b, 0x46, 0x10]);
    }
    // JBE <tail>, patched once the tail's offset is known.
    o.code.extend([0x0f, 0x86]);
    let jbe_at = o.code.len();
    o.code.extend([0u8; 4]);

    // ---- the prologue
    o.code.push(0x55); // PUSHQ BP
    let after_push = o.code.len() as u32;
    o.code.extend([0x48, 0x89, 0xe5]); // MOVQ SP, BP
    if frame > 0 {
        o.code.extend([0x48, 0x81, 0xec]); // SUBQ $frame, SP
        o.code.extend(frame.to_le_bytes());
    }
    let after_frame = o.code.len() as u32;

    body(program, package, &mut o)?;

    // ---- the epilogue
    let before_unwind = o.code.len() as u32;
    if frame > 0 {
        o.code.extend([0x48, 0x81, 0xc4]); // ADDQ $frame, SP
        o.code.extend(frame.to_le_bytes());
    }
    let at_pop = o.code.len() as u32;
    o.code.push(0x5d); // POPQ BP
    o.code.push(0xc3); // RET
    let after_ret = o.code.len() as u32;

    // ---- the stack-growth tail
    let tail = o.code.len();
    let rel = (tail - (jbe_at + 4)) as i32;
    o.code[jbe_at..jbe_at + 4].copy_from_slice(&rel.to_le_bytes());
    o.call("runtime.morestack_noctxt");
    // JMP <entry>, computed rather than relocated: the target is this same
    // symbol, so the displacement is known here and a relocation would be
    // asking the linker for a number we already have.
    o.code.push(0xe9);
    let rel = -((o.code.len() + 4) as i32);
    o.code.extend(rel.to_le_bytes());
    let size = o.code.len() as u32;

    // ---- the stack-pointer program, from the offsets above rather than from
    // a second description of the same prologue.
    let mut sp = vec![(0, after_push)];
    if frame > 0 {
        sp.push((8, after_frame));
        sp.push((frame as i32 + 8, before_unwind));
        sp.push((8, at_pop));
    } else {
        sp.push((8, at_pop));
    }
    sp.push((0, after_ret));
    // The tail runs with the stack as it was on entry.
    sp.push((0, size));
    let mut folded: Vec<(i32, u32)> = Vec::new();
    for (v, end) in sp {
        match folded.last_mut() {
            Some(last) if last.0 == v => last.1 = end,
            _ => folded.push((v, end)),
        }
    }

    Ok(Compiled {
        code: o.code,
        patches: o.patches,
        rodata: o.rodata,
        frame,
        sp: folded,
    })
}

/// Which virtual registers an operation touches.
fn used(op: &RegOp) -> Vec<Reg> {
    match op {
        RegOp::Int { dst, .. }
        | RegOp::Str { dst, .. }
        | RegOp::Float { dst, .. }
        | RegOp::ReadInt { dst }
        | RegOp::ReadStr { dst } => vec![*dst],
        RegOp::Move { dst, src } | RegOp::StrToInt { dst, src } => vec![*dst, *src],
        RegOp::IntToFloat { dst, src } | RegOp::FloatToInt { dst, src } => vec![*dst, *src],
        RegOp::Add { dst, a, b }
        | RegOp::Sub { dst, a, b }
        | RegOp::Mul { dst, a, b }
        | RegOp::Div { dst, a, b }
        | RegOp::AddF { dst, a, b }
        | RegOp::SubF { dst, a, b }
        | RegOp::MulF { dst, a, b }
        | RegOp::DivF { dst, a, b }
        | RegOp::EqInt { dst, a, b }
        | RegOp::EqStr { dst, a, b }
        | RegOp::Lt { dst, a, b }
        | RegOp::And { dst, a, b }
        | RegOp::Or { dst, a, b }
        | RegOp::Shl { dst, a, b } => vec![*dst, *a, *b],
        RegOp::Jump { .. } | RegOp::Label(_) => Vec::new(),
        RegOp::JumpIfZero { cond, .. } => vec![*cond],
        RegOp::Call { args, .. } => args.clone(),
        RegOp::CallHere { dst, args, .. } => {
            let mut v = vec![*dst];
            v.extend(args);
            v
        }
        RegOp::Array { dst, base, len } => vec![*dst, *base, base.saturating_add(*len as u8)],
        RegOp::Index { dst, base, .. } => vec![*dst, *base],
        RegOp::SetIndex { base, src, .. } => vec![*base, *src],
        RegOp::Return { .. } => Vec::new(),
        RegOp::ReturnValue { src } => vec![*src],
    }
}

/// The body, one operation at a time.
///
/// WHAT THIS REFUSES, AND WHY EACH ONE IS NAMED WHERE IT IS REFUSED. The
/// register form is the same form [`crate::x64`] encodes for the platform's
/// convention, and that encoder has the C library behind it: `scanf` to read,
/// `atoi` to convert, `printf` to format a double. A Go object has the Go
/// runtime behind it instead, and the runtime's print functions take a kind
/// each and its `scanf` does not exist. So the operations that need the C
/// library are refused here rather than approximated, and the message says
/// which one and what it would need.
fn body(program: &RegisterProgram, package: &str, o: &mut Out) -> Result<(), String> {
    // Which registers hold a string this compiler knows the text of. A `%s`
    // needs the LENGTH as well as the address, and the length of a string
    // that arrived at run time is not a thing this form carries.
    let mut texts: std::collections::BTreeMap<Reg, String> = std::collections::BTreeMap::new();
    // Where each LABEL is, so a jump can be patched. A jump in this form
    // names a label and not an instruction, which is what makes the two
    // passes necessary: a forward jump is written before its target exists.
    let mut labels: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    let mut jumps: Vec<(usize, u32)> = Vec::new();

    for op in &program.ops {
        match op {
            RegOp::Label(n) => {
                if labels.insert(*n, o.code.len() as u32).is_some() {
                    return Err(format!("label {n} is in the program twice"));
                }
            }
            RegOp::Int { dst, value } => {
                texts.remove(dst);
                o.store_imm(*dst, *value);
            }
            RegOp::Str { dst, text } => {
                let which = o.constant(package, text.as_bytes());
                o.lea_rodata(which);
                o.store(0, *dst);
                texts.insert(*dst, text.clone());
            }
            RegOp::Move { dst, src } => {
                match texts.get(src).cloned() {
                    Some(t) => {
                        texts.insert(*dst, t);
                    }
                    None => {
                        texts.remove(dst);
                    }
                }
                o.load(0, *src);
                o.store(0, *dst);
            }
            RegOp::Add { dst, a, b } => {
                texts.remove(dst);
                o.load(0, *a);
                o.arith(&[0x48, 0x03, 0x85], *b); // ADDQ slot, RAX
                o.store(0, *dst);
            }
            RegOp::Sub { dst, a, b } => {
                texts.remove(dst);
                o.load(0, *a);
                o.arith(&[0x48, 0x2b, 0x85], *b); // SUBQ slot, RAX
                o.store(0, *dst);
            }
            RegOp::Mul { dst, a, b } => {
                texts.remove(dst);
                o.load(0, *a);
                o.arith(&[0x48, 0x0f, 0xaf, 0x85], *b); // IMULQ slot, RAX
                o.store(0, *dst);
            }
            RegOp::Div { dst, a, b } => {
                texts.remove(dst);
                o.load(0, *a);
                o.code.extend([0x48, 0x99]); // CQO
                o.arith(&[0x48, 0xf7, 0xbd], *b); // IDIVQ slot
                o.store(0, *dst);
            }
            RegOp::And { dst, a, b } => {
                texts.remove(dst);
                o.load(0, *a);
                o.arith(&[0x48, 0x23, 0x85], *b); // ANDQ slot, RAX
                o.store(0, *dst);
            }
            RegOp::Or { dst, a, b } => {
                texts.remove(dst);
                o.load(0, *a);
                o.arith(&[0x48, 0x0b, 0x85], *b); // ORQ slot, RAX
                o.store(0, *dst);
            }
            RegOp::Shl { dst, a, b } => {
                texts.remove(dst);
                o.load(0, *a);
                o.load(1, *b); // MOVQ slot, RCX
                o.code.extend([0x48, 0xd3, 0xe0]); // SHLQ CL, RAX
                o.store(0, *dst);
            }
            RegOp::EqInt { dst, a, b } | RegOp::Lt { dst, a, b } => {
                texts.remove(dst);
                o.load(0, *a);
                o.arith(&[0x48, 0x3b, 0x85], *b); // CMPQ slot, RAX
                // SETE or SETL into AL, then widen: the form's comparisons
                // produce an integer, not a flag.
                let cc = if matches!(op, RegOp::EqInt { .. }) { 0x94 } else { 0x9c };
                o.code.extend([0x0f, cc, 0xc0]);
                o.code.extend([0x48, 0x0f, 0xb6, 0xc0]); // MOVZX AL, RAX
                o.store(0, *dst);
            }
            RegOp::Jump { to } => {
                o.code.push(0xe9);
                jumps.push((o.code.len(), *to));
                o.code.extend([0u8; 4]);
            }
            RegOp::JumpIfZero { cond, to } => {
                o.load(0, *cond);
                o.code.extend([0x48, 0x85, 0xc0]); // TESTQ RAX, RAX
                o.code.extend([0x0f, 0x84]); // JE rel32
                jumps.push((o.code.len(), *to));
                o.code.extend([0u8; 4]);
            }
            // A `return` from the entry point is the epilogue, which is
            // written once after the body. Go's `main` returns nothing, so
            // the status has nowhere to go and is dropped - the same thing
            // the Go compiler does with `func main() { return }`.
            RegOp::Return { .. } => {}
            RegOp::Call { name, args } if name == "printf" => {
                print_call(args, &texts, package, o)?;
            }
            RegOp::Call { name, .. } => {
                return Err(format!(
                    "a Go archive of a program that calls `{name}`. The Go runtime has no \
such function, and this writes calls to the runtime's own print functions and nothing else"
                ))
            }
            RegOp::ReadInt { .. } | RegOp::ReadStr { .. } => {
                return Err("a Go archive of a program that reads its input. That is \
`scanf` in the register form and the Go runtime has no equivalent: reading a line means \
`os.Stdin` and a package this compiler cannot import"
                    .into())
            }
            RegOp::StrToInt { .. } => {
                return Err("a Go archive of a program that converts text to a number. \
That is `atoi` in the register form, and the Go runtime's own conversion is in `strconv`, \
which this compiler cannot import"
                    .into())
            }
            RegOp::Float { .. }
            | RegOp::AddF { .. }
            | RegOp::SubF { .. }
            | RegOp::MulF { .. }
            | RegOp::DivF { .. }
            | RegOp::IntToFloat { .. }
            | RegOp::FloatToInt { .. } => {
                return Err("a Go archive of a program with a double in it. The arithmetic \
would be the same SSE instructions this tree already writes, but printing one needs \
`runtime.printfloat`, which formats by shortest round trip - and a slot holding a double \
would have to be told apart from one holding an integer at every print"
                    .into())
            }
            RegOp::EqStr { .. } => {
                return Err("a Go archive of a program that compares two strings. The \
register form compares them with `strcmp` and the Go runtime's own comparison takes two \
string headers, which this form does not build"
                    .into())
            }
            RegOp::Array { .. } | RegOp::Index { .. } | RegOp::SetIndex { .. } => {
                return Err("a Go archive of a program with an array in it. The storage is \
a run of frame slots, which is writable here, but the collector's bitmap for the frame \
would have to describe that run rather than the all-zero map this writes"
                    .into())
            }
            RegOp::CallHere { name, .. } => {
                return Err(format!(
                    "a Go archive of a program that calls `{name}`, which this unit \
defines. A second function is a second text symbol with its own frame, stack check, \
pointer map and line table, and this writes those for the entry point only"
                ))
            }
            RegOp::ReturnValue { .. } => {
                return Err("a Go archive of a program whose entry point returns a value. \
Go's `main` returns nothing"
                    .into())
            }
        }
    }
    for (hole, to) in jumps {
        let target = *labels
            .get(&to)
            .ok_or_else(|| format!("a jump to label {to} and no operation carries it"))?;
        let rel = target as i32 - (hole as i32 + 4);
        o.code[hole..hole + 4].copy_from_slice(&rel.to_le_bytes());
    }
    Ok(())
}

/// One `print`, as the Go runtime spells it.
///
/// `printlock`, then one call per piece of the format, then `printunlock` -
/// which is what Go's own compiler emits for the `print` builtin, and the
/// reason it matters is that the lock is what keeps two goroutines' output
/// from interleaving mid-number.
fn print_call(
    args: &[Reg],
    texts: &std::collections::BTreeMap<Reg, String>,
    package: &str,
    o: &mut Out,
) -> Result<(), String> {
    let (format, rest) = args
        .split_first()
        .ok_or("a print with no format register at all")?;
    let text = texts.get(format).ok_or(
        "a print whose format string this compiler cannot see. The front ends build it \
from the argument types in the same operation, so a format that is not a constant here \
means the form changed",
    )?;
    o.call("runtime.printlock");
    let mut next = rest.iter();
    let mut literal = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            literal.push(c);
            continue;
        }
        let Some(conv) = chars.next() else {
            return Err("a format ending in a bare `%`".into());
        };
        if conv == '%' {
            literal.push('%');
            continue;
        }
        if !literal.is_empty() {
            let which = o.constant(package, literal.as_bytes());
            let len = literal.len() as u32;
            o.lea_rodata(which);
            o.imm32(0xbb, len); // MOVL $len, EBX
            o.call("runtime.printstring");
            literal.clear();
        }
        let reg = *next
            .next()
            .ok_or_else(|| format!("a format wanting a `%{conv}` with no argument left"))?;
        match conv {
            'd' => {
                o.load(0, reg); // MOVQ slot, RAX
                o.call("runtime.printint");
            }
            's' => {
                let t = texts.get(&reg).ok_or(
                    "a Go archive printing a string this compiler does not know the text \
of. A Go string is an address AND a length, `runtime.printstring` takes both, and the \
register form carries only the address",
                )?;
                let which = o.constant(package, t.as_bytes());
                let len = t.len() as u32;
                o.lea_rodata(which);
                o.imm32(0xbb, len);
                o.call("runtime.printstring");
            }
            _ => {
                return Err(format!(
                    "a Go archive with a `%{conv}` in its format. The runtime has one \
print function per kind and this writes the two the front ends build: `%d` and `%s`"
                ))
            }
        }
    }
    if !literal.is_empty() {
        let which = o.constant(package, literal.as_bytes());
        let len = literal.len() as u32;
        o.lea_rodata(which);
        o.imm32(0xbb, len);
        o.call("runtime.printstring");
    }
    if next.next().is_some() {
        return Err("a print with more arguments than its format has conversions".into());
    }
    o.call("runtime.printunlock");
    Ok(())
}
