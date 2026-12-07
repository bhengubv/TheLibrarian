//! A peephole optimiser over the assembly this compiler has just written.
//!
//! G-16 OF THE GAP REGISTER IS WHAT THIS IS FOR, and the row said the honest
//! thing: `-O2` was accepted and ignored, so `cc -S` and `cc -S -O2` were
//! byte-identical. A flag that changes nothing is worse than one that is
//! refused, because a build that passes `-O2` believes it got an optimiser.
//!
//! ## Why it works on text
//!
//! [`crate::cc::x86`] builds its output as a `String`, one instruction per
//! `emit` call. There is no instruction list to walk after the fact, so this
//! pass reads the lines back. That is a real limitation and it is stated
//! rather than hidden: the rules below are deliberately narrow, every one of
//! them is refused the moment it cannot see what it needs, and a line this
//! module does not recognise is a line it leaves alone.
//!
//! THE ALTERNATIVE WAS WORSE. The other way to get an optimiser is to grow a
//! second intermediate form between the parser and the emitter, and the whole
//! of the emitter would move onto it. That is a bigger change than this row
//! asks for, and a peephole pass is not a stand-in for it: `gcc` has one too,
//! after everything else, for the same reason - some shapes are only visible
//! once the instructions exist.
//!
//! ## What it is allowed to assume
//!
//! NOTHING ABOUT THE PROGRAM, and only this about the text: an instruction is
//! a line beginning with two spaces, a directive is a line whose first
//! non-space character is `.`, and a label is a line ending in `:`. Those
//! three facts are what `x86::emit` and `x86::raw` write, and
//! [`tests::the_shapes_this_reads_are_the_shapes_the_emitter_writes`] holds
//! them to it.
//!
//! EVERY RULE SHORTENS. A pass that could lengthen the output would make the
//! row's own probe - which demands fewer lines and not merely different ones -
//! pass on a run that made the program worse.

/// One register, by number, so that `%r12d` and `%r12` are the same thing.
///
/// THE WIDTH IS NOT KEPT. Every rule below either matches two operands of the
/// same spelling or asks whether a register is touched at all, and for the
/// second question a write to `%eax` is a write to `%rax`: the high half is
/// zeroed, which is a change to the 64-bit register however the operand was
/// spelled. A rule that compared widths would have to know which instructions
/// preserve the rest and none of them here needs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Reg(u8);

/// The register a `%name` means, or nothing for anything else - an `%xmm`,
/// a label, a constant.
///
/// SPELLED OUT RATHER THAN COMPUTED, for the reason `crate::asm::register`
/// gives: `%r8b` and `%bpl` are both the 8-bit form and neither name can be
/// derived from the other's.
fn register(name: &str) -> Option<Reg> {
    const G64: [&str; 16] = [
        "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11",
        "r12", "r13", "r14", "r15",
    ];
    const G32: [&str; 16] = [
        "eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d",
        "r11d", "r12d", "r13d", "r14d", "r15d",
    ];
    const G16: [&str; 16] = [
        "ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8w", "r9w", "r10w", "r11w",
        "r12w", "r13w", "r14w", "r15w",
    ];
    const G8: [&str; 16] = [
        "al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b",
        "r12b", "r13b", "r14b", "r15b",
    ];
    let name = name.strip_prefix('%')?;
    for table in [G64, G32, G16, G8] {
        if let Some(i) = table.iter().position(|r| *r == name) {
            return Some(Reg(i as u8));
        }
    }
    None
}

/// Whether a line is an instruction, and the instruction if it is.
///
/// `x86::emit` writes two spaces and then the instruction; `x86::raw` writes
/// a label or a section change at column zero. A directive begins with `.`
/// after the indent, and a directive is not an instruction however it is
/// indented - `.cfi_def_cfa_offset` is written through `emit`.
fn instruction(line: &str) -> Option<&str> {
    let body = line.strip_prefix("  ")?;
    if body.is_empty() || body.starts_with('.') || body.starts_with('#') {
        return None;
    }
    Some(body)
}

/// The mnemonic and the operands of an instruction, operands split on the
/// commas that are not inside brackets or parentheses.
///
/// `(%rax,%rbx,4)` IS ONE OPERAND AND HOLDS TWO COMMAS, which is why this
/// counts depth rather than splitting on every comma. Getting that wrong
/// would make a scaled-index memory operand look like three operands and
/// every rule below would read the wrong destination.
fn parts(text: &str) -> (&str, Vec<&str>) {
    let text = text.trim();
    let (op, rest) = match text.find(char::is_whitespace) {
        Some(i) => (&text[..i], text[i..].trim()),
        None => (text, ""),
    };
    if rest.is_empty() {
        return (op, Vec::new());
    }
    let mut operands = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, c) in rest.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                operands.push(rest[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    operands.push(rest[start..].trim());
    (op, operands)
}

/// Every register an instruction MIGHT write, over-approximated.
///
/// EVERY REGISTER IT MENTIONS COUNTS AS WRITTEN, and the three instructions
/// that write a register they do not mention are named. That is deliberately
/// cruder than the truth: a rule that needs to know a value survives asks
/// this, and over-reporting a write only stops the rule from firing, where
/// under-reporting it would move a value that something else has overwritten.
/// The direction of the error is the whole point.
fn touched(text: &str) -> Vec<Reg> {
    let (op, operands) = parts(text);
    let mut regs: Vec<Reg> = Vec::new();
    // `cltd`/`cqto` write `%rdx` from `%rax`'s sign; `idiv`/`div` write both
    // the quotient in `%rax` and the remainder in `%rdx`; the one-operand
    // `mul`/`imul` write the pair as well. None of them names either.
    if matches!(op, "cltd" | "cqto" | "cwtl" | "idiv" | "idivl" | "idivq" | "div" | "divl" | "divq")
        || (matches!(op, "mul" | "mull" | "mulq" | "imul" | "imull" | "imulq")
            && operands.len() == 1)
    {
        regs.push(Reg(0));
        regs.push(Reg(2));
    }
    // A CALL CLOBBERS EVERY CALLER-SAVED REGISTER and names none of them.
    // The System V list is `%rax`, `%rcx`, `%rdx`, `%rsi`, `%rdi` and
    // `%r8`-`%r11`; the rest belong to the caller and a callee that uses one
    // saves it.
    if op.starts_with("call") {
        for n in [0u8, 1, 2, 6, 7, 8, 9, 10, 11] {
            regs.push(Reg(n));
        }
    }
    for o in &operands {
        for word in o.split(|c: char| !(c.is_ascii_alphanumeric() || c == '%')) {
            if let Some(r) = register(word) {
                regs.push(r);
            }
        }
    }
    regs
}

/// Whether a line is a label.
///
/// A LABEL IS NOT A DIRECTIVE EVEN THOUGH IT LOOKS LIKE ONE. Every label this
/// emitter writes inside a function begins with `.L` - `.Lret.f`, `.L7` - so
/// the test cannot be the leading dot, and getting this wrong is not cosmetic:
/// a label is a place something can jump TO, so a run of straight-line code
/// ends at one, and a pass that read `.Lret.f:` as a directive would reason
/// across a join as if nothing arrived there.
fn is_label(line: &str) -> bool {
    let t = line.trim();
    t.ends_with(':') && !t.contains(char::is_whitespace)
}

/// Whether a line ends a straight-line run: a label, a jump, a call, a
/// return, or anything this module cannot read.
fn ends_run(line: &str) -> bool {
    if is_label(line) {
        return true;
    }
    match instruction(line) {
        None => !line.trim().is_empty() && !line.trim_start().starts_with('.'),
        Some(text) => {
            let (op, _) = parts(text);
            op.starts_with('j') || op.starts_with("call") || op.starts_with("ret")
        }
    }
}

/// The optimiser: the assembly in, a shorter assembly out.
///
/// ONE PASS PER RULE AND THEN AGAIN UNTIL NOTHING CHANGES, because the rules
/// feed each other - folding a constant into its destination can leave a
/// reload that was not redundant before. The loop is bounded by the fact that
/// every rule removes at least one line.
pub fn shorten(asm: &str, volatile_fns: &std::collections::BTreeSet<String>) -> String {
    let mut lines: Vec<String> = asm.lines().map(|l| l.to_string()).collect();
    loop {
        let before = lines.len();
        // THE ORDER IS NOT ARBITRARY and it cost a measurement to get right.
        // `redundant_reload` run first takes the `mov %r12d, %eax` that the
        // stack rule needs in order to see which register the pushed value
        // came from - so it removes one line and blocks four. The widest rule
        // goes first, and the narrow ones clean up after it.
        lines = stack_traffic_for_a_binary_operation(lines);
        lines = a_push_straight_into_a_pop(lines);
        lines = an_address_taken_and_immediately_read(lines);
        lines = an_offset_added_and_immediately_read(lines);
        lines = a_register_read_and_immediately_widened(lines);
        lines = redundant_reload(lines);
        lines = a_slot_stored_and_immediately_read(lines, volatile_fns);
        lines = constant_into_its_destination(lines);
        lines = jump_to_the_next_label(lines);
        if lines.len() == before {
            break;
        }
    }
    let mut out = lines.join("\n");
    if asm.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// `push %rX` and then `pop %rY`, which is a round trip through memory for a
/// value that could have been moved.
///
/// THE COMMONEST SHAPE IN THIS COMPILER'S OUTPUT AFTER `mov`. A call pushes
/// its arguments and pops them into the argument registers, and the LAST
/// argument pushed is popped immediately after - so one pair per call site is
/// adjacent, and `libuv`'s `fs.c` has 313 of them in 19,036 lines.
///
/// IT IS SAFE BECAUSE THE TWO ARE ADJACENT. The push writes the word at the
/// new top of stack and the pop reads it back and moves the pointer home;
/// with nothing in between, nothing can have written that word, and the stack
/// pointer ends where it began either way.
///
/// `push %rX` AND `pop %rX` OF THE SAME REGISTER go entirely, since the move
/// they become is a move of a register to itself - which is how a program
/// spells "and keep it", and the emitter writes it where an argument was
/// already in the right place.
fn a_push_straight_into_a_pop(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        let pair = (|| {
            let (op1, a1) = instruction(&lines[i]).map(parts)?;
            let (op2, a2) = lines.get(i + 1).and_then(|l| instruction(l)).map(parts)?;
            if op1 != "push" || op2 != "pop" || a1.len() != 1 || a2.len() != 1 {
                return None;
            }
            // A PUSH OF ANYTHING BUT A WHOLE REGISTER is left alone: `push $7`
            // and `push (%rax)` are both legal and neither becomes a `mov` of
            // the same width without knowing one.
            let from = register(a1[0])?;
            let to = register(a2[0])?;
            if width_of(a1[0])? != 8 || width_of(a2[0])? != 8 {
                return None;
            }
            Some((from, to, a1[0].to_string(), a2[0].to_string()))
        })();
        match pair {
            Some((from, to, _, _)) if from == to => {
                i += 2;
                continue;
            }
            Some((_, _, from, to)) => {
                out.push(format!("  mov {from}, {to}"));
                i += 2;
                continue;
            }
            None => {}
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

/// `lea M, %rax` and then `mov (%rax), %rD`, which is an address computed in
/// order to be dereferenced one instruction later.
///
/// EVERY READ OF A LOCAL THIS COMPILER DOES NOT PROMOTE looks like this. The
/// parser turns a name into an address and the load is a separate step, so
/// `n` becomes `lea -16(%rbp), %rax` and `mov (%rax), %rax` - and the two
/// together are the one instruction `mov -16(%rbp), %rax`, which is what
/// every other compiler writes for it. 142 of them in `fs.c`.
///
/// `M` CAN BE ANY MEMORY OPERAND, which is what makes this safe without
/// looking at it: `lea` computes an address and nothing else, so a load
/// through the address it computed reads the same bytes as a load naming the
/// operand. A GOT reference does not reach here, because that one is already
/// a `mov` and not a `lea` - the address of a symbol this unit does not
/// define is LOADED rather than computed, and this rule reads the mnemonic.
/// `add $N, %rax` then `mov (%rax), %rax` becomes `mov N(%rax), %rax` - G-34.
///
/// WHICH IS EVERY STRUCT FIELD THIS COMPILER READS. A member access is
/// emitted as the object's address and then an addition of the field's
/// offset, so `p->flags` is three instructions where the machine has an
/// addressing mode that does it in one. Measured on libuv's `fs.c` at `-O2`
/// there were 959 `add $N, %rax`, 286 of them immediately feeding a load back
/// into the same register.
///
/// THE CONDITIONS ARE THE SAME TWO AS THE RULE ABOVE, and for the same
/// reasons: the load has to go through exactly `(%rax)`, since `8(%rax)` is
/// that address plus something this would have to add to `N`; and the value
/// has to land in the register the address was in, or the address is still
/// live and folding it away would be deleting a value in use. The constant is
/// parsed rather than pattern-matched, because a negative offset is an
/// ordinary thing for a frame address to carry.
/// `mov %r15d, %eax` then `movsx %eax, %rax` becomes `movsx %r15d, %rax`.
///
/// WHICH IS EVERY ARRAY INDEX. An `int` index used to address memory is read
/// out of its register and then widened to a pointer, and the read is only
/// there because the widening was written against %eax. Measured on libuv's
/// `fs.c` at `-O2` there were 488 `mov %eax, %rax` and 488 `movsx`.
///
/// THE INTERMEDIATE HAS TO BE DEAD, and here it provably is: the widening
/// writes the SAME register the move wrote, so after the pair nothing can
/// read what the move put there. That is the condition, and it is checked
/// rather than assumed.
///
/// THE TWO SOURCES HAVE TO BE THE SAME WIDTH. The fold puts the first
/// instruction's source where the second's was, and `movsx` reads a width
/// from the spelling of its operand - so folding `mov %rbx, %rax` into a
/// `movsx %eax, %rax` would have to rewrite `%rbx` as `%ebx`, which is a
/// name this file does not derive. See `crate::asm::register` on why.
fn a_register_read_and_immediately_widened(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        let fused = (|| {
            let (op1, a1) = instruction(&lines[i]).map(parts)?;
            let (op2, a2) = lines.get(i + 1).and_then(|l| instruction(l)).map(parts)?;
            if op1 != "mov" || a1.len() != 2 || a2.len() != 2 {
                return None;
            }
            if !(op2.starts_with("movs") || op2.starts_with("movz")) {
                return None;
            }
            let from = register(a1[0])?;
            let through = register(a1[1])?;
            let into = register(a2[1])?;
            if register(a2[0])? != through || into != through {
                return None;
            }
            // And the move must not be the identity, which another rule
            // removes on its own.
            if from == through {
                return None;
            }
            if width_of(a1[0])? != width_of(a2[0])? {
                return None;
            }
            Some(format!("  {op2} {}, {}", a1[0], a2[1]))
        })();
        if let Some(line) = fused {
            out.push(line);
            i += 2;
            continue;
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

fn an_offset_added_and_immediately_read(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        let fused = (|| {
            let (op1, a1) = instruction(&lines[i]).map(parts)?;
            let (op2, a2) = lines.get(i + 1).and_then(|l| instruction(l)).map(parts)?;
            if op1 != "add" || !op2.starts_with("mov") || a1.len() != 2 || a2.len() != 2 {
                return None;
            }
            let n: i64 = a1[0].strip_prefix('$')?.parse().ok()?;
            let held = register(a1[1])?;
            if width_of(a1[1])? != 8 {
                return None;
            }
            let through = a2[0].strip_prefix('(')?.strip_suffix(')')?;
            if register(through)? != held {
                return None;
            }
            if register(a2[1])? != held {
                return None;
            }
            // A ZERO OFFSET IS LEFT ALONE. `add $0, %rax` is not something
            // this emitter writes, and folding it would produce `0(%rax)`
            // where every other line in this file writes `(%rax)` - a
            // difference the assembler does not care about and a reader does.
            if n == 0 {
                return None;
            }
            Some(format!("  {op2} {n}({through}), {}", a2[1]))
        })();
        if let Some(line) = fused {
            out.push(line);
            i += 2;
            continue;
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

fn an_address_taken_and_immediately_read(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        let fused = (|| {
            let (op1, a1) = instruction(&lines[i]).map(parts)?;
            let (op2, a2) = lines.get(i + 1).and_then(|l| instruction(l)).map(parts)?;
            if op1 != "lea" || !op2.starts_with("mov") || a1.len() != 2 || a2.len() != 2 {
                return None;
            }
            let held = register(a1[1])?;
            if width_of(a1[1])? != 8 {
                return None;
            }
            // THE LOAD HAS TO GO THROUGH EXACTLY THAT REGISTER AND NOTHING
            // ELSE. `(%rax)` and not `8(%rax)` or `(%rax,%rbx,4)`: the first
            // is the address the `lea` computed, and the other two are that
            // address plus something this rule would have to fold into `M`.
            let through = a2[0].strip_prefix('(')?.strip_suffix(')')?;
            if register(through)? != held {
                return None;
            }
            // AND THE REGISTER THE ADDRESS WAS IN HAS TO BE THE ONE THE VALUE
            // LANDS IN, so the address is gone after the pair and nothing
            // later can be reading it. Any other destination would leave the
            // address live, and this rule would be deleting a value in use.
            if register(a2[1])? != held {
                return None;
            }
            // `M` HAS TO BE A MEMORY OPERAND. A `lea` of anything else is not
            // one this emitter writes, and refusing it is cheaper than
            // guessing what it meant.
            if !(a1[0].contains('(') && a1[0].ends_with(')')) {
                return None;
            }
            Some(format!("  {op2} {}, {}", a1[0], a2[1]))
        })();
        if let Some(line) = fused {
            out.push(line);
            i += 2;
            continue;
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

/// `jmp .L` with `.L:` as the next thing in the file.
///
/// THE EMITTER WRITES ONE OF THESE PER `return`, because a function's return
/// is a jump to the epilogue and the last statement of a function is usually
/// a `return` - so the jump lands on the label immediately below it. Nothing
/// between them but directives, which a label does not care about.
fn jump_to_the_next_label(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        let drop = instruction(&lines[i])
            .map(parts)
            .filter(|(op, operands)| *op == "jmp" && operands.len() == 1)
            .map(|(_, operands)| operands[0].to_string())
            .filter(|target| !target.starts_with('*'))
            .is_some_and(|target| {
                lines[i + 1..]
                    .iter()
                    .find(|l| {
                        !l.trim().is_empty()
                            && (is_label(l) || !l.trim_start().starts_with('.'))
                    })
                    .is_some_and(|l| l.trim() == format!("{target}:"))
            });
        if !drop {
            out.push(lines[i].clone());
        }
        i += 1;
    }
    out
}

/// `mov A, B` and then `mov B, A`, the second of which copies a value back
/// into the register it came from.
///
/// IT HAS TO BE THE SAME SPELLING BOTH WAYS. `mov %eax, %rbx` is not a pair
/// with `mov %rbx, %eax` - the first would be an assembler error here, but
/// `movl` and `movq` of the same registers are two different instructions and
/// one does not undo the other. Requiring the operands to match as written is
/// what makes this rule not need a width at all.
///
/// A MEMORY OPERAND IS LEFT ALONE. `mov %eax, (%rbx)` then `mov (%rbx), %eax`
/// looks like the same pair and is not: anything between them could have
/// written that address, and on this machine something else could have
/// written it even with nothing between them.
fn redundant_reload(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        out.push(lines[i].clone());
        let this = instruction(&lines[i]).map(parts);
        let next = lines.get(i + 1).and_then(|l| instruction(l)).map(parts);
        if let (Some((op1, a1)), Some((op2, a2))) = (this, next) {
            let both_moves = op1 == op2 && (op1 == "mov" || op1 == "movl" || op1 == "movq");
            if both_moves
                && a1.len() == 2
                && a2.len() == 2
                && a1[0] == a2[1]
                && a1[1] == a2[0]
                && register(a1[0]).is_some()
                && register(a1[1]).is_some()
            {
                i += 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// `mov %eax, -N(%rbp)` and then `movl -N(%rbp), %eax`: a value stored into a
/// frame slot and read straight back out of it.
///
/// THE SHAPE THE EMITTER WRITES FOR EVERY ASSIGNMENT WHOSE VALUE IS THEN
/// USED. `int c = a + b; return c;` is an add into `%eax`, a store into `c`'s
/// slot and a load back out of it, because the statement and the expression
/// are compiled independently - which is what makes this a peephole's job
/// rather than a defect in either.
///
/// ## Why it is sound, in four parts
///
/// THE TWO INSTRUCTIONS ARE ADJACENT, so nothing in this thread runs between
/// them.
///
/// THE ADDRESS IS A FRAME SLOT OF THE RUNNING FUNCTION. Another thread can
/// only reach it if its address escaped, and a C program that writes it from
/// another thread without a lock or an atomic has a data race, which is
/// undefined - so there is no conforming program this changes.
///
/// THE REGISTER IS THE SAME ONE, SPELLED THE SAME WAY, and the store does not
/// change it.
///
/// AND THE UPPER HALF IS ALREADY WHAT THE LOAD WOULD MAKE IT. This is the
/// part that is easy to get wrong. `movl -N(%rbp), %eax` zeroes the high 32
/// bits of `%rax`; `mov %eax, -N(%rbp)` does not touch them. So the load is a
/// no-op only if they are zero already, which they are exactly when the
/// instruction that last wrote the register wrote its 32-BIT NAME - every
/// 32-bit write on this machine zero-extends. The rule therefore looks back
/// one instruction and fires only on a 32-bit destination; a `mov $K, %rax`
/// before the store blocks it, correctly.
///
/// `volatile` IS WHY THIS TAKES AN ARGUMENT. A volatile object's reload is
/// the program's whole purpose in declaring it, and `-4(%rbp)` in the text
/// cannot say whether the object is volatile - so the driver hands over the
/// functions that have such a local and this rule leaves them alone,
/// together with any stretch of text it cannot attribute to a function at
/// all. Before 2026-12-06 the qualifier never reached codegen, and this rule
/// could not have been written at all without lying about it.
fn a_slot_stored_and_immediately_read(
    lines: Vec<String>,
    volatile_fns: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    // WHICH FUNCTION WE ARE IN, or nothing before the first label and after
    // anything this cannot read. `None` blocks the rule.
    let mut here: Option<String> = None;
    let mut i = 0usize;
    while i < lines.len() {
        if is_label(&lines[i]) {
            let name = lines[i].trim().trim_end_matches(':');
            if !name.starts_with('.') {
                here = Some(name.to_string());
            }
        }
        out.push(lines[i].clone());
        let allowed = here.as_ref().is_some_and(|n| !volatile_fns.contains(n));
        if allowed && i + 1 < lines.len() {
            if let (Some(store), Some(load)) = (
                instruction(&lines[i]).map(parts),
                instruction(&lines[i + 1]).map(parts),
            ) {
                let prior = i
                    .checked_sub(1)
                    .and_then(|k| instruction(&lines[k]))
                    .map(parts);
                if forwards(&store, &load, prior.as_ref()) {
                    i += 2;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// Whether the store at hand makes the load after it dead.
fn forwards(
    store: &(&str, Vec<&str>),
    load: &(&str, Vec<&str>),
    prior: Option<&(&str, Vec<&str>)>,
) -> bool {
    let (sop, sargs) = store;
    let (lop, largs) = load;
    if !matches!(*sop, "mov" | "movl") || !matches!(*lop, "mov" | "movl") {
        return false;
    }
    if sargs.len() != 2 || largs.len() != 2 {
        return false;
    }
    // The register, written then read, spelled the same both times.
    if sargs[0] != largs[1] || sargs[1] != largs[0] {
        return false;
    }
    if register(sargs[0]).is_none() {
        return false;
    }
    // A FRAME SLOT AND NOTHING ELSE: `-N(%rbp)`. A positive offset is an
    // incoming argument's home, which is also the caller's frame and not
    // ours to reason about; `(%rax)` is an arbitrary address.
    let slot = sargs[1];
    if !slot.starts_with('-') || !slot.ends_with("(%rbp)") {
        return false;
    }
    if slot[1..slot.len() - 6].chars().any(|c| !c.is_ascii_digit()) {
        return false;
    }
    // AND THE UPPER HALF HAS TO BE ZERO ALREADY: the instruction before the
    // store must have written this register by its 32-bit name. `None` -
    // the store is the first instruction after a label - blocks the rule,
    // because whatever reached here came from somewhere this cannot see.
    // FOUR BYTES, which is what `width_of` counts: it answers in bytes and
    // not in bits, and asking it for 32 is a rule that never fires.
    if width_of(sargs[0]) != Some(4) {
        return false;
    }
    let Some((pop, pargs)) = prior else {
        return false;
    };
    if pargs.is_empty() {
        return false;
    }
    let dest = pargs[pargs.len() - 1];
    if width_of(dest) != Some(4) || register(dest) != register(sargs[0]) {
        return false;
    }
    // A COMPARISON WRITES NO REGISTER, whatever its operands look like.
    !matches!(*pop, "cmp" | "cmpl" | "cmpq" | "test" | "testl" | "testq" | "push")
}

/// `mov $K, %rax` and then `mov %eax, %rD`, which is a constant going to its
/// destination through a register it has no reason to visit.
///
/// THE EMITTER ROUTES EVERY VALUE THROUGH `%rax`, which is what a
/// stack-machine shape does: an expression leaves its result in one place and
/// the statement that wanted it moves it where it belongs. For a literal
/// that is one instruction too many.
///
/// WHY THE WIDTHS DO NOT MATTER HERE. `mov $K, %rax` writes all 64 bits and
/// `mov %eax, %ebx` then copies the low 32 and ZEROES the high 32 of `%rbx`;
/// `mov $K, %ebx` does exactly the same thing to `%rbx`. So for any `K` the
/// assembler will take as a 32-bit immediate the two are the same, negative
/// `K` included - and a `K` that needs 64 bits is refused, because
/// `mov $K, %ebx` would truncate it where `mov $K, %rax` did not.
///
/// AND `%rax` HAS TO BE DEAD. The next instruction that mentions it decides:
/// if it WRITES it - a `mov` into it, a `pop` into it - then nothing read the
/// constant, and if it reads it, or the run ends before either, the rule does
/// not fire. The run ending is not a licence: a jump goes somewhere this
/// module cannot see.
fn constant_into_its_destination(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        if let Some(fused) = fuse_at(&lines, i) {
            out.push(fused);
            i += 2;
            continue;
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

/// The pair at `i`, fused, or nothing.
fn fuse_at(lines: &[String], i: usize) -> Option<String> {
    let (op1, a1) = instruction(&lines[i]).map(parts)?;
    let (op2, a2) = lines.get(i + 1).and_then(|l| instruction(l)).map(parts)?;
    if !(op1 == "mov" && op2 == "mov" && a1.len() == 2 && a2.len() == 2) {
        return None;
    }
    let value = a1[0].strip_prefix('$')?;
    // A LABEL IS NOT A NUMBER. `mov $.Lstr0, %rax` is an address and the
    // assembler takes it as a 32-bit immediate only in a small-model object;
    // this compiler writes `lea` for an address it knows, so a `$` that is
    // not a number here is left alone rather than guessed at.
    let k: i64 = value.parse().ok()?;
    if i64::from(i32::try_from(k).ok()?) != k {
        return None;
    }
    if register(a1[1])? != Reg(0) || register(a2[0])? != Reg(0) {
        return None;
    }
    let dst = a2[1];
    // THE DESTINATION HAS TO BE A REGISTER THAT IS NOT `%rax` ITSELF: a pair
    // writing the constant into `%rax` and then copying `%eax` to `%eax` is
    // the reload rule's business, not this one, and fusing it here would turn
    // a 64-bit write into a 32-bit one.
    if register(dst).is_none_or(|r| r == Reg(0)) {
        return None;
    }
    // AND `%rax` HAS TO BE DEAD AFTER THE PAIR.
    let mut j = i + 2;
    let mut dead = false;
    while j < lines.len() {
        if let Some(text) = instruction(&lines[j]) {
            let (op, operands) = parts(text);
            let mentions = touched(text).contains(&Reg(0));
            if mentions {
                // A WRITE AND NOTHING ELSE. `mov SRC, %rax` and `pop %rax`
                // overwrite it; everything else that mentions it might read
                // it, `mov %rax, SRC` and `add %rax, %rcx` among them.
                let overwrites = (op.starts_with("mov")
                    && operands.len() == 2
                    && register(operands[1]) == Some(Reg(0))
                    && register(operands[0]) != Some(Reg(0)))
                    || (op.starts_with("pop")
                        && operands.len() == 1
                        && register(operands[0]) == Some(Reg(0)));
                dead = overwrites;
                break;
            }
        }
        if ends_run(&lines[j]) {
            break;
        }
        j += 1;
    }
    if !dead {
        return None;
    }
    Some(format!("  mov ${k}, {dst}"))
}

/// The push and the pop a binary operation puts round its operands.
///
/// THIS IS THE SHAPE THAT MAKES THIS COMPILER'S OUTPUT LONG, and G-34 of the
/// register is the row that measures it. The emitter evaluates one side into
/// `%rax`, pushes it, evaluates the other into `%rax`, pops the first into
/// `%rdi` and operates:
///
/// ```text
///   mov %r12d, %eax
///   push %rax
///   mov %ebx, %eax
///   pop %rdi
///   add %edi, %eax
/// ```
///
/// When the first side was already sitting in a register, the push and the
/// pop are moving a value that never went anywhere - and the operation can
/// name that register itself:
///
/// ```text
///   mov %ebx, %eax
///   add %r12d, %eax
/// ```
///
/// FIVE INSTRUCTIONS TO TWO, and the stack stays balanced because the push
/// and the pop go together or not at all.
///
/// WHAT STOPS IT. The source register must not be touched between the push
/// and the pop, which `touched` over-reports on purpose; nothing in between
/// may push or pop, because this rule counts on the pop finding what the push
/// left and a second pair in between is one it cannot see through; no `.cfi`
/// directive may be in between, because one of those describes the stack
/// depth this rule is changing; and the run must not end, since a jump out of
/// the middle would reach the pop with a different stack.
/// WHAT COUNTS AS A SOURCE this rule may name again later.
///
/// THREE KINDS, AND THE THIRD IS WHERE THE REAL CODE IS. A register is the
/// shape a promoted local makes; an immediate is a literal; and a FRAME SLOT
/// is what every local that was not promoted looks like, which on a real
/// translation unit is nearly all of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    /// A general-purpose register, by number.
    Register(Reg),
    /// A literal small enough to be an immediate in the operation too.
    Immediate,
    /// `OFF(%rbp)` and nothing else.
    ///
    /// `%rbp` AND NOT `%rsp`, WHICH IS NOT FUSSINESS: the `push` this rule
    /// removes MOVES `%rsp`, so `8(%rsp)` before it and `8(%rsp)` after it
    /// are two different addresses. The frame pointer does not move, which
    /// is what makes a slot named through it the same slot on both sides.
    FrameSlot,
}

/// Which of the three an operand is, or nothing for anything else - a global
/// through the GOT, a scaled index, an `%xmm`.
fn source_kind(text: &str) -> Option<Source> {
    if let Some(r) = register(text) {
        return Some(Source::Register(r));
    }
    if let Some(v) = text.strip_prefix('$') {
        let k: i64 = v.parse().ok()?;
        i32::try_from(k).ok()?;
        return Some(Source::Immediate);
    }
    let (off, rest) = text.split_once('(')?;
    let inside = rest.strip_suffix(')')?;
    if inside != "%rbp" {
        return None;
    }
    if off.is_empty() || off.parse::<i64>().is_err() {
        return None;
    }
    Some(Source::FrameSlot)
}

/// Whether an instruction in the middle of the pair could write MEMORY.
///
/// OVER-REPORTED ON PURPOSE, like `touched`. An instruction whose last
/// operand is a register writes a register and nothing else, so the test is
/// the other way round: anything else counts as a write. The no-operand
/// instructions are named, because `rep movsb` writes memory and names no
/// operand at all - and a rule that read "no operands, nothing written"
/// would move a load across a block copy.
fn may_write_memory(text: &str) -> bool {
    let (op, operands) = parts(text);
    if operands.is_empty() {
        return !matches!(op, "cltd" | "cqto" | "cwtl" | "leave" | "nop" | "cld" | "std");
    }
    if op.starts_with("call") || op.starts_with("rep") {
        return true;
    }
    register(operands[operands.len() - 1]).is_none()
}

fn stack_traffic_for_a_binary_operation(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0usize;
    while i < lines.len() {
        if let Some(fold) = fold_stack_at(&lines, i) {
            // THE MOV AND THE PUSH GO AND THE MIDDLE STAYS. What replaces the
            // pop depends on which form fired - see `Fold`.
            out.extend(lines[i + 2..fold.pop].iter().cloned());
            out.push(fold.line);
            i = fold.pop + if fold.takes_the_operation { 2 } else { 1 };
            continue;
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

/// What a fold replaces, and where.
struct Fold {
    /// Which line the `pop` is on.
    pop: usize,
    /// The one instruction that replaces the `pop`, and the operation after
    /// it when `takes_the_operation` is set.
    line: String,
    /// WHETHER THE OPERATION AFTER THE POP WENT TOO.
    ///
    /// TWO FORMS AND THEY SAVE DIFFERENT AMOUNTS. When the pop is into `%rdi`
    /// and the next instruction operates on it, five instructions become two:
    /// the operation names the source itself. Otherwise the pop becomes a
    /// `mov` of the source into the register the pop would have filled, which
    /// is four instructions into two - the value is MATERIALISED where it was
    /// wanted instead of being carried there through memory.
    takes_the_operation: bool,
}

/// The shape at `i`, folded, or nothing.
fn fold_stack_at(lines: &[String], i: usize) -> Option<Fold> {
    let (op1, a1) = instruction(&lines[i]).map(parts)?;
    let (op2, a2) = lines.get(i + 1).and_then(|l| instruction(l)).map(parts)?;
    if !(op1 == "mov" && a1.len() == 2 && register(a1[1]) == Some(Reg(0))) {
        return None;
    }
    if !(op2 == "push" && a2.len() == 1 && register(a2[0]) == Some(Reg(0))) {
        return None;
    }
    let src = a1[0];
    let kind = source_kind(src)?;
    // HOW MANY BYTES THE LOAD BROUGHT IN, which is the destination's width
    // and not the source's: `mov -8(%rbp), %eax` reads four bytes and zeroes
    // the top four of `%rax`, and that zeroing is part of what was pushed.
    let loaded = width_of(a1[1])?;
    if let Source::Register(r) = kind {
        // `%rax` IS WHAT THE OTHER SIDE WILL USE, and `%rsp`/`%rbp` are the
        // frame: neither is a value this rule may leave in a register while
        // the middle runs. `%rdi` is where the pop would have put it, and
        // leaving it where it already is would be right only by accident.
        if matches!(r, Reg(0) | Reg(4) | Reg(5) | Reg(7)) {
            return None;
        }
    }
    // AND `%rax` HAS TO BE DEAD WHERE THE DELETED `mov` WAS. The middle
    // computes the other side of the operation and so writes `%rax` before
    // it reads it - every time, as the emitter writes it. But "every time as
    // the emitter writes it" is an assumption and this is a check: the first
    // instruction of the middle that mentions `%rax` has to be one that
    // WRITES it, because the value this rule deletes was in there.
    let mut rax_is_dead = false;
    let mut j = i + 2;
    while j < lines.len() {
        if lines[j].trim_start().starts_with(".cfi") {
            // A `.cfi` DIRECTIVE DESCRIBES THE STACK DEPTH this rule is
            // changing, so a run holding one is left alone.
            return None;
        }
        if let Some(text) = instruction(&lines[j]) {
            let (op, operands) = parts(text);
            if op == "pop" && operands.len() == 1 {
                if !rax_is_dead {
                    return None;
                }
                return fold_against(lines, j, src, kind, loaded);
            }
            if op == "push" {
                // A SECOND PAIR IN BETWEEN is one this rule cannot see
                // through: the pop it finds may not be the push's.
                return None;
            }
            if !rax_is_dead && touched(text).contains(&Reg(0)) {
                rax_is_dead = overwrites(op, &operands, Reg(0));
                if !rax_is_dead {
                    return None;
                }
            }
            match kind {
                Source::Register(r) => {
                    if touched(text).contains(&r) {
                        return None;
                    }
                }
                Source::Immediate => {}
                Source::FrameSlot => {
                    // NOTHING MAY WRITE MEMORY, because this rule is about to
                    // read the slot later than the program did. A store the
                    // middle made could be to this slot - through a pointer
                    // the compiler cannot follow - and nothing here can tell.
                    if may_write_memory(text) {
                        return None;
                    }
                    // AND `%rbp` ITSELF HAS TO STAY WHERE IT IS, since the
                    // slot is named through it. The DESTINATION is what is
                    // asked, not `touched`: every frame-slot access in the
                    // middle MENTIONS `%rbp`, so the over-reporting that makes
                    // `touched` safe for a register source would stop this
                    // rule from ever firing for a slot - which is what it did
                    // until two of this module's own tests said so.
                    if register(operands[operands.len() - 1]) == Some(Reg(5)) {
                        return None;
                    }
                }
            }
        }
        if ends_run(&lines[j]) {
            return None;
        }
        j += 1;
    }
    None
}

/// Whether an instruction writes `want` and reads nothing out of it.
///
/// TWO SHAPES AND NO OTHERS. `mov SOMETHING, %want` and `pop %want` both put
/// a new value there without looking at the old one; `add %rcx, %want` writes
/// it too and reads it first, and `mov %want, %rcx` only reads it.
fn overwrites(op: &str, operands: &[&str], want: Reg) -> bool {
    (op.starts_with("mov")
        && operands.len() == 2
        && register(operands[1]) == Some(want)
        && register(operands[0]) != Some(want)
        && !operands[0].contains(&format!("{}", Printable(want))))
        || (op.starts_with("pop") && operands.len() == 1 && register(operands[0]) == Some(want))
}

/// A register's own number, written for the one message that needs it.
///
/// `mov (%rax), %rax` IS NOT AN OVERWRITE, which is why `overwrites` looks
/// inside the source operand rather than only asking `register` about it: the
/// load READS `%rax` as an address and then writes it, so the old value was
/// used. This renders the register's 64-bit name so that test can be a
/// substring one.
struct Printable(Reg);

impl std::fmt::Display for Printable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const G64: [&str; 16] = [
            "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10",
            "r11", "r12", "r13", "r14", "r15",
        ];
        write!(f, "%{}", G64[self.0 .0 as usize])
    }
}

/// The pop, and what replaces it.
fn fold_against(
    lines: &[String],
    j: usize,
    src: &str,
    kind: Source,
    loaded: u8,
) -> Option<Fold> {
    let (_, popped) = instruction(&lines[j]).map(parts)?;
    let into = popped[0];
    // THE FIRST FORM: the pop is into `%rdi` and the next instruction
    // operates on it. It has to be a two-operand instruction whose first
    // operand is `%rdi`'s family and whose second is `%rax`'s, which is the
    // only shape the emitter writes here.
    if register(into) == Some(Reg(7)) {
        if let Some((op3, a3)) = lines.get(j + 1).and_then(|l| instruction(l)).map(parts) {
            if a3.len() == 2
                && register(a3[0]) == Some(Reg(7))
                && register(a3[1]) == Some(Reg(0))
                && reads_its_first_operand(op3)
            {
                let used = width_of(a3[0])?;
                let fits = match kind {
                    // A REGISTER HAS TO BE SPELLED AT THE OPERATION'S WIDTH,
                    // and this does not respell it: `mov %r12, %rax` under
                    // `add %edi, %eax` would need `%r12d`, and writing `%r12`
                    // there is an assembler error while writing the wrong one
                    // is worse. So the two have to agree already, which they
                    // do wherever the emitter produced both.
                    Source::Register(_) => width_of(src)? == used,
                    // AN IMMEDIATE IS THE SAME BITS AT EVERY WIDTH THE
                    // OPERATION HAS, because `source_kind` already refused
                    // one that does not fit in thirty-two.
                    Source::Immediate => true,
                    // A SLOT MAY BE READ NARROWER THAN IT WAS LOADED AND NOT
                    // WIDER. Loading eight bytes and using four means the
                    // operation wanted the low four, which are the low four
                    // of the slot as well; loading four and using eight means
                    // the upper four were the ZEROES the load wrote, and the
                    // slot's own next four bytes are not those.
                    Source::FrameSlot => used <= loaded,
                };
                if fits {
                    return Some(Fold {
                        pop: j,
                        line: format!("  {op3} {src}, {}", a3[1]),
                        takes_the_operation: true,
                    });
                }
            }
        }
    }
    // THE SECOND FORM: the value is materialised where the pop would have put
    // it. `pop` moves eight bytes, so this needs the load to have been eight
    // too - otherwise the source would have to be respelled at the narrow
    // width and the destination with it, and `mov -8(%rbp), %rdi` after a
    // `mov -8(%rbp), %eax` would read four bytes the program never read.
    if loaded != 8 {
        return None;
    }
    let dst = register(into)?;
    // NOT INTO THE FRAME POINTER a slot is named through, and not into `%rax`
    // - which the middle has just written and something after the pop will be
    // reading.
    if matches!(dst, Reg(0) | Reg(4) | Reg(5)) {
        return None;
    }
    if let Source::Register(r) = kind {
        if r == dst {
            // `mov %r12, %rax; push %rax; MIDDLE; pop %r12` puts the register
            // back where it was, so the `mov` it becomes is a move to itself.
            return Some(Fold {
                pop: j,
                line: String::new(),
                takes_the_operation: false,
            })
            .filter(|_| false);
        }
    }
    Some(Fold {
        pop: j,
        line: format!("  mov {src}, {into}"),
        takes_the_operation: false,
    })
}

/// Whether an operation reads its first operand and writes only its second.
///
/// THE LIST IS THERE BECAUSE A `mov` IS NOT ONE. The popped value going
/// somewhere is not the same as it being operated on, and dropping the pop
/// in front of a `mov` would leave the stack right and the program wrong.
fn reads_its_first_operand(op: &str) -> bool {
    matches!(
        op,
        "add" | "addl" | "addq" | "sub" | "subl" | "subq" | "imul" | "imull" | "imulq"
            | "and" | "andl" | "andq" | "or" | "orl" | "orq" | "xor" | "xorl" | "xorq"
            | "cmp" | "cmpl" | "cmpq" | "test" | "testl" | "testq"
    )
}


/// How wide a register operand is, in bytes.
fn width_of(name: &str) -> Option<u8> {
    const G64: [&str; 16] = [
        "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11",
        "r12", "r13", "r14", "r15",
    ];
    const G32: [&str; 16] = [
        "eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d",
        "r11d", "r12d", "r13d", "r14d", "r15d",
    ];
    const G16: [&str; 16] = [
        "ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8w", "r9w", "r10w", "r11w",
        "r12w", "r13w", "r14w", "r15w",
    ];
    const G8: [&str; 16] = [
        "al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b",
        "r12b", "r13b", "r14b", "r15b",
    ];
    let name = name.strip_prefix('%')?;
    for (table, width) in [(G64, 8u8), (G32, 4), (G16, 2), (G8, 1)] {
        if table.contains(&name) {
            return Some(width);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    /// [`shorten`] with no volatile function in the unit, which is what every
    /// test below means: the slot rule's own test names its function.
    fn pass(asm: &str) -> String {
        shorten(asm, &std::collections::BTreeSet::new())
    }

    use super::*;

    /// The five rules, each on the shape it is for.
    ///
    /// THE SHAPES ARE WRITTEN THE WAY THE EMITTER WRITES THEM, two spaces and
    /// an instruction, because that is the only thing this module is allowed
    /// to assume - see the note at the top of the file, and
    /// `the_shapes_this_reads_are_the_shapes_the_emitter_writes` below, which
    /// asks the emitter rather than this test's author.
    #[test]
    fn a_push_into_an_adjacent_pop_becomes_a_move() {
        assert_eq!(
            pass("  push %rax\n  pop %rdi\n"),
            "  mov %rax, %rdi\n"
        );
        // AND OF THE SAME REGISTER IT BECOMES NOTHING.
        assert_eq!(pass("  push %rax\n  pop %rax\n"), "\n");
        // A PUSH OF SOMETHING THAT IS NOT A WHOLE REGISTER stays, because the
        // move it would become has no width this rule knows.
        let kept = "  push $7\n  pop %rdi\n";
        assert_eq!(pass(kept), kept);
    }

    /// G-34. A field offset added and then read back is one load.
    #[test]
    fn an_offset_added_and_read_becomes_one_load() {
        assert_eq!(
            pass("  add $280, %rax
  movl (%rax), %eax
"),
            "  movl 280(%rax), %eax
"
        );
        // A NEGATIVE OFFSET IS AN ORDINARY ONE.
        assert_eq!(
            pass("  add $-8, %rax
  mov (%rax), %rax
"),
            "  mov -8(%rax), %rax
"
        );
        // THE VALUE HAS TO LAND WHERE THE ADDRESS WAS, or the address is
        // still live and this would be deleting something in use.
        let live = "  add $8, %rax
  mov (%rax), %rdx
";
        assert_eq!(pass(live), live);
        // AND THROUGH EXACTLY THAT ADDRESS. `8(%rax)` is the address plus
        // eight and folding it would have to add the two.
        let kept = "  add $8, %rax
  mov 8(%rax), %rax
";
        assert_eq!(pass(kept), kept);
        // A REGISTER SOURCE IS NOT AN OFFSET.
        let reg = "  add %rdx, %rax
  mov (%rax), %rax
";
        assert_eq!(pass(reg), reg);
    }

    #[test]
    fn an_address_computed_and_read_becomes_one_load() {
        assert_eq!(
            pass("  lea -16(%rbp), %rax\n  mov (%rax), %rax\n"),
            "  mov -16(%rbp), %rax\n"
        );
        // THROUGH THE SAME REGISTER AND NO OTHER. `8(%rax)` is the address
        // the `lea` computed PLUS EIGHT, and folding it would read the wrong
        // word.
        let kept = "  lea -16(%rbp), %rax\n  mov 8(%rax), %rax\n";
        assert_eq!(pass(kept), kept);
        // AND THE VALUE HAS TO LAND WHERE THE ADDRESS WAS, or the address is
        // still live and this would be deleting something in use.
        let live = "  lea -16(%rbp), %rax\n  mov (%rax), %rbx\n";
        assert_eq!(pass(live), live);
    }

    #[test]
    fn the_stack_round_trip_round_a_binary_operation_goes() {
        let before = "  mov %r12d, %eax\n  push %rax\n  mov %ebx, %eax\n  pop %rdi\n  add %edi, %eax\n";
        assert_eq!(pass(before), "  mov %ebx, %eax\n  add %r12d, %eax\n");
    }

    /// The same shape with the source in memory, which is what real code
    /// looks like - a local this compiler did not promote is a frame slot.
    #[test]
    fn a_frame_slot_can_be_the_operand_the_operation_names() {
        let before =
            "  mov -8(%rbp), %eax\n  push %rax\n  mov -16(%rbp), %eax\n  pop %rdi\n  add %edi, %eax\n";
        assert_eq!(
            pass(before),
            "  mov -16(%rbp), %eax\n  add -8(%rbp), %eax\n"
        );
    }

    /// AND A STORE IN BETWEEN STOPS IT, because the store could be to that
    /// slot - through a pointer nothing here can follow.
    #[test]
    fn a_write_to_memory_between_the_push_and_the_pop_stops_the_fold() {
        let before = "  mov -8(%rbp), %eax\n  push %rax\n  mov %ecx, (%rdx)\n  mov -16(%rbp), %eax\n  pop %rdi\n  add %edi, %eax\n";
        assert_eq!(pass(before), before);
    }

    /// AND SO DOES A CALL, for two reasons at once: it writes memory and it
    /// clobbers the caller-saved registers a source might be sitting in.
    #[test]
    fn a_call_between_the_push_and_the_pop_stops_the_fold() {
        let before =
            "  mov %ecx, %eax\n  push %rax\n  call f\n  pop %rdi\n  add %edi, %eax\n";
        assert_eq!(pass(before), before);
    }

    /// `%rsp` IS NOT `%rbp`, and the push is what makes the difference: a
    /// slot named through the stack pointer is a different address once
    /// something has been pushed onto it.
    #[test]
    fn a_slot_named_through_the_stack_pointer_is_not_folded() {
        let before =
            "  mov 8(%rsp), %eax\n  push %rax\n  mov -16(%rbp), %eax\n  pop %rdi\n  add %edi, %eax\n";
        assert_eq!(pass(before), before);
    }

    /// A SLOT MAY BE READ NARROWER THAN IT WAS LOADED AND NOT WIDER: loading
    /// four bytes zeroes the top four of the register, and the slot's own
    /// next four bytes are not those zeroes.
    #[test]
    fn a_narrow_load_under_a_wide_operation_is_not_folded() {
        let before =
            "  mov -8(%rbp), %eax\n  push %rax\n  mov -16(%rbp), %rax\n  pop %rdi\n  add %rdi, %rax\n";
        assert_eq!(pass(before), before);
        // THE OTHER WAY ROUND IS FINE, because the operation wanted the low
        // four bytes and those are the slot's low four bytes.
        let wide =
            "  mov -8(%rbp), %rax\n  push %rax\n  mov -16(%rbp), %eax\n  pop %rdi\n  add %edi, %eax\n";
        assert_eq!(
            pass(wide),
            "  mov -16(%rbp), %eax\n  add -8(%rbp), %eax\n"
        );
    }

    /// AND A `mov` AFTER THE POP IS NOT AN OPERATION. The popped value going
    /// somewhere is not the same as it being operated on, and dropping the
    /// pop there would leave the stack right and the program wrong.
    #[test]
    fn a_move_after_the_pop_is_not_an_operation_to_fold_into() {
        let before =
            "  mov %r12d, %eax\n  push %rax\n  mov %ebx, %eax\n  pop %rdi\n  mov %edi, %eax\n";
        assert_eq!(pass(before), before);
    }

    #[test]
    fn a_constant_goes_straight_to_its_destination() {
        // `%rax` IS OVERWRITTEN BY THE NEXT INSTRUCTION, so nothing read the
        // constant out of it.
        let before = "  mov $3, %rax\n  mov %eax, %ebx\n  mov $4, %rax\n  mov %eax, %ecx\n  mov %ebx, %eax\n";
        assert_eq!(
            pass(before),
            "  mov $3, %ebx\n  mov $4, %ecx\n  mov %ebx, %eax\n"
        );
    }

    /// AND A CONSTANT SOMETHING READS OUT OF `%rax` STAYS WHERE IT IS.
    #[test]
    fn a_constant_still_in_use_is_not_folded() {
        let before = "  mov $3, %rax\n  mov %eax, %ebx\n  add %eax, %ecx\n";
        assert_eq!(pass(before), before);
    }

    /// A CONSTANT TOO BIG FOR A 32-BIT IMMEDIATE is not folded, because
    /// `mov $K, %ebx` would truncate what `mov $K, %rax` did not.
    #[test]
    fn a_sixty_four_bit_constant_is_not_folded() {
        let before = "  mov $4294967296, %rax\n  mov %eax, %ebx\n  mov $0, %rax\n";
        assert_eq!(pass(before), before);
    }

    #[test]
    fn a_jump_to_the_label_below_it_goes() {
        assert_eq!(pass("  jmp .Lret.f\n.Lret.f:\n"), ".Lret.f:\n");
        // AND ONE TO ANY OTHER LABEL STAYS.
        let kept = "  jmp .L7\n.Lret.f:\n";
        assert_eq!(pass(kept), kept);
    }

    #[test]
    fn a_value_moved_out_and_straight_back_is_moved_once() {
        assert_eq!(
            pass("  mov %eax, %r13d\n  mov %r13d, %eax\n"),
            "  mov %eax, %r13d\n"
        );
        // A MEMORY OPERAND IS LEFT ALONE: nothing here knows what else can
        // write that address.
        let kept = "  mov %eax, (%rbx)\n  mov (%rbx), %eax\n";
        assert_eq!(pass(kept), kept);
    }

    /// A LABEL ENDS A RUN, WHICH IS NOT A DETAIL. Every label inside a
    /// function here begins with `.L`, so a pass that read one as a directive
    /// would reason across a join as if nothing arrived there - and the first
    /// version of this module did exactly that, which is why
    /// `jmp .Lret.f` survived its own rule.
    #[test]
    fn a_label_is_not_a_directive() {
        assert!(is_label(".Lret.f:"));
        assert!(is_label("f:"));
        assert!(!is_label("  .cfi_endproc"));
        assert!(!is_label("  .byte 102,0"));
        assert!(ends_run(".Lret.f:"));
        // AND A RUN THAT ENDS BEFORE THE POP IS NOT FOLDED.
        let before =
            "  mov %r12d, %eax\n  push %rax\n.L1:\n  mov %ebx, %eax\n  pop %rdi\n  add %edi, %eax\n";
        assert_eq!(pass(before), before);
    }

    /// A SCALED-INDEX MEMORY OPERAND HOLDS A COMMA and is still one operand.
    #[test]
    fn an_operand_with_commas_inside_it_is_one_operand() {
        let (op, operands) = parts("mov (%rax,%rbx,4), %rcx");
        assert_eq!(op, "mov");
        assert_eq!(operands, vec!["(%rax,%rbx,4)", "%rcx"]);
    }

    /// `%r12d` AND `%r12` ARE ONE REGISTER, which every rule above depends
    /// on: a write to the narrow half is a write to the wide one.
    #[test]
    fn a_register_is_the_same_register_at_every_width() {
        assert_eq!(register("%rax"), register("%eax"));
        assert_eq!(register("%rax"), register("%al"));
        assert_eq!(register("%r12"), register("%r12d"));
        assert_ne!(register("%rax"), register("%rbx"));
        assert_eq!(register("%xmm0"), None);
        assert_eq!(register("rax"), None);
    }

    /// EVERY REGISTER AN INSTRUCTION MIGHT WRITE, over-reported on purpose -
    /// and the three kinds that write one they do not name.
    #[test]
    fn the_registers_an_instruction_writes_are_over_reported() {
        assert!(touched("cqto").contains(&register("%rdx").unwrap()));
        assert!(touched("idiv %ecx").contains(&register("%rax").unwrap()));
        assert!(touched("call f").contains(&register("%rdi").unwrap()));
        // AND A CALL DOES NOT CLAIM THE CALLEE-SAVED ONES, which is the whole
        // reason a value in `%r12` survives one.
        assert!(!touched("call f").contains(&register("%r12").unwrap()));
        assert!(touched("mov -8(%rbp), %eax").contains(&register("%rbp").unwrap()));
    }

    /// THE SHAPES THIS READS ARE THE SHAPES THE EMITTER WRITES, asked of the
    /// emitter rather than believed.
    ///
    /// This module's three assumptions - two spaces then an instruction, a
    /// directive after the indent, a label at column zero ending in a colon -
    /// are what `x86::emit` and `x86::raw` produce, and nothing enforces that
    /// but this test. A change to either one that did not change this file
    /// would make every rule above stop firing, silently, which is the
    /// failure this catches.
    #[test]
    fn the_shapes_this_reads_are_the_shapes_the_emitter_writes() {
        let dir = std::env::temp_dir().join(format!("librarian-peephole-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = dir.join("t.c");
        let out = dir.join("t.s");
        std::fs::write(&c, "int f(int a, int b) { int c = a + b; return c; }\n").unwrap();
        crate::cc::driver::run(&[
            "-S".to_string(),
            c.display().to_string(),
            "-o".to_string(),
            out.display().to_string(),
        ])
        .expect("our compiler should accept this");
        let asm = std::fs::read_to_string(&out).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            asm.lines().any(|l| instruction(l).is_some()),
            "no line of this assembly reads as an instruction:\n{asm}"
        );
        assert!(
            asm.lines().any(is_label),
            "no line of this assembly reads as a label:\n{asm}"
        );
        assert!(
            asm.lines().any(|l| l.starts_with("  .")),
            "no line of this assembly reads as a directive:\n{asm}"
        );
    }
}
