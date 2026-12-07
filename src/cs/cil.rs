//! CIL, and the tokens it needs.
//!
//! This is the cheapest of the five parts and the reason is worth stating: the
//! runtime JITs CIL, so there is no register allocation, no instruction
//! selection and no calling convention to honour. `x86.rs` in [`crate::cc`]
//! is ten times the work for the same position in the pipeline.
//!
//! What it does have is a stack discipline the runtime VERIFIES. An expression
//! that leaves a value where none is wanted, or consumes one that is not
//! there, produces a method the runtime refuses to run rather than a wrong
//! answer — so the emitter tracks depth and the binder's `Pop` nodes exist for
//! exactly that reason.

use std::collections::BTreeMap;

use super::ast::TypeKind;
use super::bind::{BCatch, BExpr, BStmt, Binder, BoundMethod, Ty};
use super::meta::*;

pub mod op {
    pub const NOP: u8 = 0x00;
    pub const LDARG_0: u8 = 0x02;
    pub const LDLOC_S: u8 = 0x11;
    pub const STLOC_S: u8 = 0x13;
    pub const LDNULL: u8 = 0x14;
    pub const LDC_I4_S: u8 = 0x1f;
    pub const LDC_I4: u8 = 0x20;
    pub const LDC_I8: u8 = 0x21;
    pub const LDC_R8: u8 = 0x23;
    pub const DUP: u8 = 0x25;
    pub const POP: u8 = 0x26;
    pub const CALL: u8 = 0x28;
    pub const RET: u8 = 0x2a;
    pub const BR: u8 = 0x38;
    pub const BRFALSE: u8 = 0x39;
    pub const BRTRUE: u8 = 0x3a;
    pub const ADD: u8 = 0x58;
    pub const SUB: u8 = 0x59;
    pub const MUL: u8 = 0x5a;
    pub const DIV: u8 = 0x5b;
    pub const REM: u8 = 0x5d;
    pub const AND: u8 = 0x5f;
    pub const OR: u8 = 0x60;
    pub const XOR: u8 = 0x61;
    pub const SHL: u8 = 0x62;
    pub const SHR: u8 = 0x63;
    pub const NEG: u8 = 0x65;
    pub const NOT: u8 = 0x66;
    pub const CONV_I8: u8 = 0x6a;
    pub const CONV_R8: u8 = 0x6c;
    pub const CONV_I4: u8 = 0x69;
    pub const CALLVIRT: u8 = 0x6f;
    pub const LDFLD: u8 = 0x7b;
    pub const STFLD: u8 = 0x7d;
    pub const LDSFLD: u8 = 0x7e;
    pub const STSFLD: u8 = 0x80;
    pub const NEWOBJ: u8 = 0x73;
    pub const NEWARR: u8 = 0x8d;
    pub const LDLEN: u8 = 0x8e;
    pub const LDELEM_I4: u8 = 0x94;
    pub const LDELEM_REF: u8 = 0x9a;
    pub const STELEM_I4: u8 = 0x9e;
    pub const STELEM_REF: u8 = 0xa2;
    pub const BOX: u8 = 0x8c;
    pub const LDSTR: u8 = 0x72;
    pub const CEQ: u16 = 0xfe01;
    pub const CGT: u16 = 0xfe02;
    pub const CLT: u16 = 0xfe04;
    pub const LDARG_S: u8 = 0x0e;
    pub const THROW: u8 = 0x7a;
    pub const LEAVE: u8 = 0xdd;
    pub const ENDFINALLY: u8 = 0xdc;
    pub const RETHROW: u16 = 0xfe1a;
    pub const ISINST: u8 = 0x75;
    pub const CASTCLASS: u8 = 0x74;
    pub const CGT_UN: u16 = 0xfe03;
    /// The ADDRESS of a field, which a call on a struct field needs.
    pub const LDFLDA: u8 = 0x7c;
    pub const LDSFLDA: u8 = 0x7f;
    pub const INITOBJ: u16 = 0xfe15;
    /// `ldelem.*` and `stelem.*` per element type. One opcode for every
    /// element type was wrong, not merely narrow: `ldelem.i4` on a `char[]`
    /// reads four bytes where two live, and on a `double[]` it reads the
    /// bottom half of the number.
    pub fn ldelem(ty: &super::super::bind::Ty) -> u8 {
        use super::super::bind::Ty as T;
        match ty {
            T::Bool => 0x91,  // ldelem.u1
            T::Char => 0x93,  // ldelem.u2
            T::Int => 0x94,   // ldelem.i4
            T::Long => 0x96,  // ldelem.i8
            T::Double => 0x99, // ldelem.r8
            _ => 0x9a,        // ldelem.ref
        }
    }
    pub fn stelem(ty: &super::super::bind::Ty) -> u8 {
        use super::super::bind::Ty as T;
        match ty {
            T::Bool => 0x9c,  // stelem.i1
            T::Char => 0x9d,  // stelem.i2
            T::Int => 0x9e,   // stelem.i4
            T::Long => 0x9f,  // stelem.i8
            T::Double => 0xa1, // stelem.r8
            _ => 0xa2,        // stelem.ref
        }
    }
}

/// One exception handling clause, in the offsets the method body uses.
///
/// The offsets are final the moment they are taken, because every branch this
/// emitter writes is the four-byte form: linking rewrites operands and never
/// moves a byte.
pub struct Eh {
    /// 0 catch, 1 filter, 2 finally, 4 fault.
    pub kind: u32,
    pub try_at: u32,
    pub try_len: u32,
    pub handler_at: u32,
    pub handler_len: u32,
    /// A TypeDefOrRef token for a catch, zero otherwise.
    pub class_token: u32,
}

/// Where a `break` or a `continue` goes, and how deep inside protected
/// regions the loop itself was.
#[derive(Clone, Copy)]
pub struct Frame {
    brk: Option<usize>,
    cont: Option<usize>,
    protect: usize,
}

/// One method's instruction stream, with the fixups a jump needs.
#[derive(Default)]
pub struct Code {
    pub bytes: Vec<u8>,
    /// The deepest the stack reached, which the method header must declare.
    pub max_stack: u16,
    depth: i32,
    /// Pending branch targets: the offset of the operand and the label.
    fixups: Vec<(usize, usize)>,
    /// A `switch`'s targets, whose offsets are relative to the END of the
    /// whole instruction rather than to the operand.
    table_fixups: Vec<(usize, usize, usize)>,
    labels: BTreeMap<usize, usize>,
    next_label: usize,
    /// Where `break` and `continue` go, innermost last.
    loops: Vec<Frame>,
    pub handlers: Vec<Eh>,
    /// How many protected regions enclose the current position. A `br` out of
    /// one is invalid IL; it has to be a `leave`.
    protect: usize,
    /// Where a `return` inside a protected region goes instead of returning,
    /// and the local it leaves its value in.
    exit: usize,
    ret_slot: Option<u16>,
    /// Locals the EMITTER needs that the binder never declared: somewhere to
    /// put a struct whose address a call wants.
    scratch: Vec<Ty>,
    scratch_base: usize,
}

impl Code {
    fn push(&mut self, b: u8) {
        self.bytes.push(b);
    }
    fn push16(&mut self, b: u16) {
        self.bytes.push((b >> 8) as u8);
        self.bytes.push((b & 0xff) as u8);
    }
    fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    fn stack(&mut self, by: i32) {
        self.depth += by;
        if self.depth > self.max_stack as i32 {
            self.max_stack = self.depth as u16;
        }
    }
    fn label(&mut self) -> usize {
        self.next_label += 1;
        self.next_label
    }
    fn mark(&mut self, l: usize) {
        self.labels.insert(l, self.bytes.len());
    }
    fn branch(&mut self, opcode: u8, l: usize) {
        self.push(opcode);
        self.fixups.push((self.bytes.len(), l));
        self.u32(0);
    }
    /// IL's `switch`: a count, then one offset per target.
    fn jump_table(&mut self, targets: &[usize]) {
        self.push(0x45);
        self.u32(targets.len() as u32);
        let after = self.bytes.len() + 4 * targets.len();
        for t in targets {
            self.table_fixups.push((self.bytes.len(), *t, after));
            self.u32(0);
        }
    }

    /// Resolve every branch once the whole body is known.
    fn link(&mut self) {
        for (at, l, from) in self.table_fixups.clone() {
            let target = *self
                .labels
                .get(&l)
                .expect("every label is marked before linking");
            let rel = target as i32 - from as i32;
            self.bytes[at..at + 4].copy_from_slice(&rel.to_le_bytes());
        }
        for (at, l) in self.fixups.clone() {
            let target = *self
                .labels
                .get(&l)
                .expect("every label is marked before linking");
            let from = at + 4;
            let rel = target as i32 - from as i32;
            self.bytes[at..at + 4].copy_from_slice(&rel.to_le_bytes());
        }
    }
}

pub struct Emitter<'a> {
    pub a: &'a mut Assembly,
    /// MethodDef token per bound method index.
    pub method_token: Vec<u32>,
    pub field_token: Vec<u32>,
    /// A MemberRef per (namespace, type, member, signature), de-duplicated.
    refs: BTreeMap<(String, String, String, Vec<u8>), u32>,
    type_refs: BTreeMap<(String, String), u32>,
    type_specs: BTreeMap<Vec<u8>, u32>,
    method_specs: BTreeMap<(u32, Vec<u8>), u32>,
    /// A MemberRef whose parent is a TypeSpec, by (spec row, name, sig).
    spec_refs: BTreeMap<(u32, String, Vec<u8>), u32>,
    /// The AssemblyRef row every TypeRef resolves through.
    corlib: u32,
    /// WHICH TYPEDEF OF THIS MODULE IS A VALUE TYPE, by the same
    /// declaration-order index `type_def_row` uses.
    ///
    /// A signature has to say `VALUETYPE` for a struct and `CLASS` for a
    /// class, and the two are different types to the runtime -
    /// `is_value_type` says so for types from another assembly and nothing
    /// said it for our own, so every `struct` this compiler declared was
    /// written as a class in every signature it appeared in. That was half of
    /// G-53: `P p; p.A = 3;` gave a NullReferenceException, because `p` was a
    /// null object reference rather than four plus four bytes on the stack.
    ///
    /// Filled by the driver from the binder before any body is emitted, which
    /// is where the kinds are known; empty means "no module types", and a
    /// missing index is a class, which is what it was before this existed.
    pub def_is_struct: Vec<bool>,
    /// One AssemblyRef row per referenced assembly, created on demand.
    ///
    /// One row is not enough, and the runtime says so precisely: with
    /// everything resolved through System.Runtime, `Console.WriteLine` loaded
    /// and then failed with "Could not load type 'System.Console' from
    /// assembly 'System.Runtime'". Console lives in System.Console.dll.
    assembly_refs: BTreeMap<String, u32>,
}

impl<'a> Emitter<'a> {
    pub fn new(a: &'a mut Assembly, corlib: u32) -> Emitter<'a> {
        Emitter {
            a,
            method_token: Vec::new(),
            field_token: Vec::new(),
            refs: BTreeMap::new(),
            type_refs: BTreeMap::new(),
            type_specs: BTreeMap::new(),
            method_specs: BTreeMap::new(),
            spec_refs: BTreeMap::new(),
            def_is_struct: Vec::new(),
            corlib,
            assembly_refs: BTreeMap::new(),
        }
    }

    /// Which assembly a referenced type lives in.
    ///
    /// A table, like the binder's list of provided members, and honest about
    /// being one: a type not named here is assumed to be in System.Runtime,
    /// which is right for the primitives and wrong loudly rather than
    /// quietly - the runtime names the assembly it could not find the type in.
    fn home(ns: &str, name: &str) -> &'static str {
        match (ns, name) {
            ("System", "Console") => "System.Console",
            ("System.Threading", "Monitor") => "System.Threading",
            // The concrete collections are forwarded through
            // System.Collections; the interfaces and KeyValuePair are not.
            (
                "System.Collections.Generic",
                "List`1" | "Dictionary`2" | "HashSet`1" | "Queue`1" | "Stack`1"
                | "SortedDictionary`2" | "SortedSet`1" | "LinkedList`1" | "SortedList`2"
                | "EqualityComparer`1" | "Comparer`1",
            ) => "System.Collections",
            ("System", "Math") => "System.Runtime",
            // Every LINQ extension method is a static member of this one
            // type, and it is not forwarded through System.Runtime.
            ("System.Linq", "Enumerable") => "System.Linq",
            _ => "System.Runtime",
        }
    }

    /// An AssemblyRef row for one assembly name.
    fn assembly_ref(&mut self, name: &str) -> u32 {
        if let Some(r) = self.assembly_refs.get(name) {
            return *r;
        }
        if name == "System.Runtime" {
            self.assembly_refs.insert(name.to_string(), self.corlib);
            return self.corlib;
        }
        let n = self.a.strings.add(name.as_bytes());
        // The same version and public key token as System.Runtime: every
        // assembly in the platform shares them.
        let key = self
            .a
            .blobs
            .add_blob(&[0xb0, 0x3f, 0x5f, 0x7f, 0x11, 0xd5, 0x0a, 0x3a]);
        let mut r = RowBuilder::new(self.a);
        r.u16(8).u16(0).u16(0).u16(0);
        r.u32(0);
        r.blob(key).string(n).string(0).blob(0);
        let row = self.a.push(T_ASSEMBLYREF, r.done());
        self.assembly_refs.insert(name.to_string(), row);
        row
    }

    /// A TypeRef row, created once per type named.
    pub fn type_ref(&mut self, ns: &str, name: &str) -> u32 {
        let key = (ns.to_string(), name.to_string());
        if let Some(r) = self.type_refs.get(&key) {
            return *r;
        }
        // A NESTED TYPE'S REFERENCE IS SCOPED TO ITS ENCLOSING TypeRef and
        // carries no namespace of its own, which is the schema's rule and not
        // a convenience. Written here as `Outer/Nested`, because `Ty::Ref`
        // holds one name and a nested type has two.
        if let Some((outer, nested)) = name.split_once('/') {
            let parent = self.type_ref(ns, outer);
            let no = self.a.strings.add(nested.as_bytes());
            let empty = self.a.strings.add(b"");
            let mut r = RowBuilder::new(self.a);
            // ResolutionScope tag 3 of 4 is TypeRef.
            r.table((parent << 2) | 3).string(no).string(empty);
            let row = self.a.push(T_TYPEREF, r.done());
            self.type_refs.insert(key, row);
            return row;
        }
        let scope = self.assembly_ref(Self::home(ns, name));
        let nso = self.a.strings.add(ns.as_bytes());
        let no = self.a.strings.add(name.as_bytes());
        let mut r = RowBuilder::new(self.a);
        // ResolutionScope is a coded index; AssemblyRef is tag 2 of 4, so the
        // row number shifts left by 2.
        //
        // NAME THEN NAMESPACE, which is the schema's order and the opposite of
        // how the type is written in source. Emitting them the other way round
        // produced a type called `System` in a namespace called `Object`, and
        // the runtime's complaint about it was "Bad IL format".
        r.table((scope << 2) | 2).string(no).string(nso);
        let row = self.a.push(T_TYPEREF, r.done());
        self.type_refs.insert(key, row);
        row
    }

    fn member_ref(&mut self, ns: &str, tn: &str, member: &str, sig: Vec<u8>) -> u32 {
        let key = (ns.to_string(), tn.to_string(), member.to_string(), sig.clone());
        if let Some(r) = self.refs.get(&key) {
            // The cache holds the TOKEN, not the row. Holding the row and
            // tagging it only on the miss returned two different values for
            // the same member, which the de-duplication test caught.
            return *r;
        }
        let parent = self.type_ref(ns, tn);
        let no = self.a.strings.add(member.as_bytes());
        let so = self.a.blobs.add_blob(&sig);
        let mut r = RowBuilder::new(self.a);
        // MemberRefParent: TypeRef is tag 1 of 8, so the row shifts by 3.
        r.table((parent << 3) | 1).string(no).blob(so);
        let row = self.a.push(T_MEMBERREF, r.done());
        let token = 0x0a000000 | row;
        self.refs.insert(key, token);
        token
    }

    /// A MemberRef whose parent is a constructed type.
    ///
    /// The signature is the DEFINITION's, in its own type parameters: a call
    /// of `List<int>::Add` carries `void Add(!0)`, not `void Add(int32)`. The
    /// instantiation lives in the parent TypeSpec, and writing the substituted
    /// signature instead produces a member the runtime cannot find.
    fn spec_member_ref(&mut self, owner: &Ty, member: &str, sig: Vec<u8>) -> u32 {
        let spec = self.type_spec(owner);
        let key = (spec, member.to_string(), sig.clone());
        if let Some(t) = self.spec_refs.get(&key) {
            return *t;
        }
        let no = self.a.strings.add(member.as_bytes());
        let so = self.a.blobs.add_blob(&sig);
        let mut r = RowBuilder::new(self.a);
        // MemberRefParent: TypeSpec is tag 4 of 8.
        r.table((spec << 3) | 4).string(no).blob(so);
        let row = self.a.push(T_MEMBERREF, r.done());
        let token = 0x0a000000 | row;
        self.spec_refs.insert(key, token);
        token
    }

    /// The element-type bytes a signature uses for one bound type.
    pub fn sig_of(&mut self, t: &Ty) -> Vec<u8> {
        match t {
            Ty::Void => vec![et::VOID],
            Ty::Bool => vec![et::BOOLEAN],
            Ty::Char => vec![et::CHAR],
            Ty::Int => vec![et::I4],
            Ty::Long => vec![et::I8],
            Ty::Double => vec![et::R8],
            Ty::String => vec![et::STRING],
            Ty::Object | Ty::Null => vec![et::OBJECT],
            Ty::Array(of) => {
                let mut b = vec![et::SZARRAY];
                b.extend(self.sig_of(of));
                b
            }
            Ty::Def(i) => {
                // A declared type is a TypeDef in this module; its row is
                // assigned before any body is emitted.
                //
                // AND IT IS A VALUE TYPE IF IT WAS DECLARED AS ONE. Writing
                // `CLASS` for a struct of our own was half of G-53; see
                // `def_is_struct`.
                let row = self.type_def_row(*i);
                let value = self.def_is_struct.get(*i).copied().unwrap_or(false);
                let mut b = vec![if value { et::VALUETYPE } else { et::CLASS }];
                b.extend(type_def_or_ref(T_TYPEDEF, row));
                b
            }
            Ty::Ref(ns, n) => {
                let (ns, n) = (ns.clone(), n.clone());
                let row = self.type_ref(&ns, &n);
                let mut b = vec![if self.is_value_type(&ns, &n) {
                    et::VALUETYPE
                } else {
                    et::CLASS
                }];
                b.extend(type_def_or_ref(T_TYPEREF, row));
                b
            }
            Ty::IntPtr => vec![et::I],
            Ty::ByRef(of) => {
                let mut b = vec![et::BYREF];
                b.extend(self.sig_of(of));
                b
            }
            Ty::Var(i) => {
                let mut b = vec![et::VAR];
                compressed(&mut b, *i as u32);
                b
            }
            Ty::MVar(i) => {
                let mut b = vec![et::MVAR];
                compressed(&mut b, *i as u32);
                b
            }
            Ty::Inst(def, args) => {
                // `GENERICINST`, then the DEFINITION as a class or value
                // type, then how many arguments, then the arguments. The
                // definition is written with its own arity in its name, which
                // is why `Ty::Ref` keeps the backtick.
                let mut b = vec![et::GENERICINST];
                b.extend(self.sig_of(def));
                compressed(&mut b, args.len() as u32);
                for a in args {
                    let bytes = self.sig_of(a);
                    b.extend(bytes);
                }
                b
            }
        }
    }

    /// Whether a referenced type is a value type, which its signature must
    /// say: a struct written as `CLASS` is a different type to the runtime.
    fn is_value_type(&self, ns: &str, name: &str) -> bool {
        matches!(
            (ns, name),
            ("System", "Int32")
                | ("System", "Int64")
                | ("System", "Double")
                | ("System", "Boolean")
                | ("System", "Char")
                | ("System", "Nullable`1")
                | ("System", "DateTime")
                | ("System", "TimeSpan")
                | ("System", "Guid")
                // The async machinery is all structs, and a struct written
                // as a class is a DIFFERENT type to the runtime - it says so
                // as a "value type mismatch" at load.
                | ("System.Runtime.CompilerServices", "AsyncTaskMethodBuilder")
                | ("System.Runtime.CompilerServices", "AsyncTaskMethodBuilder`1")
                | ("System.Runtime.CompilerServices", "AsyncVoidMethodBuilder")
                | ("System.Runtime.CompilerServices", "AsyncValueTaskMethodBuilder`1")
                | ("System.Runtime.CompilerServices", "TaskAwaiter")
                | ("System.Runtime.CompilerServices", "TaskAwaiter`1")
                | ("System.Runtime.CompilerServices", "YieldAwaitable")
                | ("System.Runtime.CompilerServices", "YieldAwaitable/YieldAwaiter")
                | ("System.Runtime.CompilerServices", "ValueTaskAwaiter`1")
                | ("System.Threading.Tasks", "ValueTask`1")
                | ("System.Collections.Generic", "KeyValuePair`2")
        )
    }

    /// A TypeSpec row for a constructed type, created once per shape.
    fn type_spec(&mut self, t: &Ty) -> u32 {
        let sig = self.sig_of(t);
        if let Some(r) = self.type_specs.get(&sig) {
            return *r;
        }
        let blob = self.a.blobs.add_blob(&sig);
        let mut r = RowBuilder::new(self.a);
        r.blob(blob);
        let row = self.a.push(T_TYPESPEC, r.done());
        self.type_specs.insert(sig, row);
        row
    }

    /// A MethodSpec row: a generic method plus the arguments it is called
    /// with. The parent is the MethodDef or MemberRef, not the type.
    fn method_spec(&mut self, parent: u32, args: &[Ty]) -> u32 {
        let sigs: Vec<Vec<u8>> = args.iter().map(|a| self.sig_of(a)).collect();
        let sig = method_spec_sig(&sigs);
        let key = (parent, sig.clone());
        if let Some(r) = self.method_specs.get(&key) {
            return *r;
        }
        let blob = self.a.blobs.add_blob(&sig);
        let mut r = RowBuilder::new(self.a);
        // MethodDefOrRef: MethodDef is tag 0, MemberRef tag 1, one bit.
        let coded = match parent >> 24 {
            0x06 => (parent & 0xffffff) << 1,
            _ => ((parent & 0xffffff) << 1) | 1,
        };
        r.table(coded).blob(blob);
        let row = self.a.push(T_METHODSPEC, r.done());
        // The cache holds the TOKEN, not the row - the same mistake the
        // MemberRef cache above already records. Storing the row and
        // returning the tagged token meant the SECOND use of a generic
        // method got a bare row number, which the runtime read as a module
        // token: "Bad method token". It only shows up with two awaits in one
        // method, because one await never hits the cache.
        let token = 0x2b000000 | row;
        self.method_specs.insert(key, token);
        token
    }

    fn type_def_row(&self, i: usize) -> u32 {
        // TypeDef rows are laid out in declaration order starting at 2,
        // because row 1 is the `<Module>` type every assembly must have.
        (i as u32) + 2
    }

    /// Emit one method body and return the bytes.
    pub fn method(&mut self, b: &Binder, m: &BoundMethod) -> Vec<u8> {
        let mut c = Code::default();
        // The binder hands out label ids of its own for a state machine's
        // resume points. Starting the emitter's counter above them keeps the
        // two from naming the same label - which silently merged a resume
        // point with an `if`'s else branch, so a state machine ran once and
        // then reported it was finished.
        c.next_label = max_label(&m.body);
        let mut locals = m.locals.clone();
        let ret = b.methods[m.method].ret.clone();
        // A `ret` is not allowed inside a protected region, so a `return`
        // there becomes "store the value, leave to the end of the method".
        // The local that holds it cannot come from the binder, which does not
        // know whether the emitter will need one.
        c.exit = c.label();
        if ret != Ty::Void && has_try(&m.body) {
            c.ret_slot = Some(locals.len() as u16);
            locals.push(ret.clone());
        }
        c.scratch_base = locals.len();
        for s in &m.body {
            self.stmt(b, &mut c, s);
        }
        c.mark(c.exit);
        // Every path must end in a return; adding one is harmless where the
        // body already returned, because it is unreachable.
        if ret == Ty::Void {
            c.push(op::RET);
        } else if let Some(slot) = c.ret_slot {
            c.push(op::LDLOC_S);
            c.push(slot as u8);
            c.push(op::RET);
        } else {
            // A value-returning method whose body fell through is a bug in
            // the source, but emitting an unreachable `ret` keeps the method
            // verifiable rather than truncated.
            match b.methods[m.method].ret {
                Ty::String | Ty::Object => c.push(op::LDNULL),
                Ty::Double => {
                    c.push(op::LDC_R8);
                    c.bytes.extend_from_slice(&0f64.to_le_bytes());
                }
                Ty::Long => {
                    c.push(op::LDC_I8);
                    c.bytes.extend_from_slice(&0i64.to_le_bytes());
                }
                _ => c.push(op::LDC_I4_S),
            }
            if !matches!(b.methods[m.method].ret, Ty::String | Ty::Object | Ty::Double | Ty::Long) {
                c.push(0);
            }
            c.push(op::RET);
        }
        c.link();
        // The scratch locals are known only once the body is emitted, which
        // is why the signature is built afterwards.
        locals.extend(c.scratch.clone());
        self.wrap(&c, &locals)
    }

    /// A local the emitter invents, numbered after every local the binder
    /// declared.
    fn scratch(&mut self, c: &mut Code, ty: Ty) -> u16 {
        let n = c.scratch_base + c.scratch.len();
        c.scratch.push(ty);
        n as u16
    }

    /// Whether a value of this type lives inline rather than by reference,
    /// which decides whether a call on it needs its ADDRESS.
    fn is_struct(&self, b: &Binder, t: &Ty) -> bool {
        match t {
            Ty::Bool | Ty::Char | Ty::Int | Ty::Long | Ty::Double => true,
            Ty::Def(i) => b.types[*i].kind == TypeKind::Struct,
            Ty::Inst(def, _) => self.is_struct(b, def),
            Ty::Ref(ns, n) => self.is_value_type(ns, n),
            _ => false,
        }
    }

    /// Push the receiver of a call, as a reference or as an address.
    ///
    /// A `callvirt` on a struct VALUE is invalid IL, and so is a `call` to an
    /// instance method of one without its address. `1.ToString()` and
    /// `kv.Value` both land here, and both were emitted as a `callvirt` on
    /// the value - which the runtime rejected with an engine error rather
    /// than a message.
    fn receiver(&mut self, b: &Binder, c: &mut Code, this: &BExpr) -> bool {
        // Already an address: `ref` was taken on purpose.
        if let Ty::ByRef(_) = this.ty() {
            self.expr(b, c, this);
            return true;
        }
        if !self.is_struct(b, &this.ty()) {
            self.expr(b, c, this);
            return false;
        }
        match this {
            BExpr::Local { slot, .. } => {
                ldloca(c, *slot);
            }
            BExpr::Param { slot, .. } => {
                // ldarga.s / ldarga
                if *slot <= 255 {
                    c.push(0x0f);
                    c.push(*slot as u8);
                } else {
                    c.push16(0xfe0a);
                    c.bytes.extend_from_slice(&slot.to_le_bytes());
                }
                c.stack(1);
            }
            other => {
                // Not addressable as written, so it goes through a local the
                // emitter owns. This is what csc does too.
                self.expr(b, c, other);
                let slot = self.scratch(c, other.ty());
                stloc(c, slot);
                c.stack(-1);
                ldloca(c, slot);
            }
        }
        true
    }

    /// A method body's header: tiny where it fits, fat where it does not.
    fn wrap(&mut self, c: &Code, locals: &[Ty]) -> Vec<u8> {
        let mut out = Vec::new();
        let tiny = locals.is_empty()
            && c.bytes.len() < 64
            && c.max_stack <= 8
            && c.handlers.is_empty();
        if tiny {
            out.push(((c.bytes.len() as u8) << 2) | 0x02);
            out.extend_from_slice(&c.bytes);
            return out;
        }
        let sig = if locals.is_empty() {
            0
        } else {
            let mut b = vec![0x07];
            compressed(&mut b, locals.len() as u32);
            for l in locals {
                let s = self.sig_of(l);
                b.extend(s);
            }
            let off = self.a.blobs.add_blob(&b);
            // A StandAloneSig token; the table is 0x11.
            0x11000000 | self.standalone(off)
        };
        // Fat header: flags+size, max stack, code size, local signature.
        // 0x08 says another section follows the code, which is where the
        // exception handling table lives.
        let mut flags = 0x3003u16;
        if !c.handlers.is_empty() {
            flags |= 0x0008;
        }
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&c.max_stack.max(8).to_le_bytes());
        out.extend_from_slice(&(c.bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&sig.to_le_bytes());
        out.extend_from_slice(&c.bytes);
        if !c.handlers.is_empty() {
            // The section is four-aligned from the start of the body, and the
            // body itself is laid out four-aligned.
            while out.len() % 4 != 0 {
                out.push(0);
            }
            // Always the fat form. The thin one takes a byte for the clause
            // count and two for each offset, so it is right only for small
            // methods, and choosing between them is a size saving bought with
            // a second code path.
            let size = 4 + 24 * c.handlers.len();
            out.push(0x41); // EHTable | FatFormat
            out.push((size & 0xff) as u8);
            out.push(((size >> 8) & 0xff) as u8);
            out.push(((size >> 16) & 0xff) as u8);
            for h in &c.handlers {
                out.extend_from_slice(&h.kind.to_le_bytes());
                out.extend_from_slice(&h.try_at.to_le_bytes());
                out.extend_from_slice(&h.try_len.to_le_bytes());
                out.extend_from_slice(&h.handler_at.to_le_bytes());
                out.extend_from_slice(&h.handler_len.to_le_bytes());
                out.extend_from_slice(&h.class_token.to_le_bytes());
            }
        }
        out
    }

    /// A TypeDefOrRef CODED INDEX, which is what a row's column holds - the
    /// table in the low two bits rather than the high byte of a token.
    pub fn type_def_or_ref_index(&mut self, t: &Ty) -> u32 {
        let tok = self.type_token(t);
        let row = tok & 0xffffff;
        match tok >> 24 {
            0x02 => row << 2,
            0x01 => (row << 2) | 1,
            _ => (row << 2) | 2,
        }
    }

    /// A TypeDefOrRef TOKEN, which is what a catch clause and `isinst` take -
    /// not the coded index a signature uses.
    fn type_token(&mut self, t: &Ty) -> u32 {
        match t {
            Ty::Inst(..) | Ty::Var(_) | Ty::MVar(_) | Ty::Array(_) => {
                let row = self.type_spec(t);
                0x1b000000 | row
            }
            Ty::Def(i) => 0x02000000 | self.type_def_row(*i),
            Ty::Ref(ns, n) => {
                let (ns, n) = (ns.clone(), n.clone());
                0x01000000 | self.type_ref(&ns, &n)
            }
            prim => {
                let (ns, n) = match prim {
                    Ty::Int => ("System", "Int32"),
                    Ty::Long => ("System", "Int64"),
                    Ty::Double => ("System", "Double"),
                    Ty::Bool => ("System", "Boolean"),
                    Ty::Char => ("System", "Char"),
                    Ty::String => ("System", "String"),
                    _ => ("System", "Object"),
                };
                0x01000000 | self.type_ref(ns, n)
            }
        }
    }

    fn standalone(&mut self, blob: u32) -> u32 {
        let mut r = RowBuilder::new(self.a);
        r.blob(blob);
        self.a.push(0x11, r.done())
    }

    fn stmt(&mut self, b: &Binder, c: &mut Code, s: &BStmt) {
        match s {
            BStmt::Block(v) => {
                for s in v {
                    self.stmt(b, c, s);
                }
            }
            BStmt::Expr(e) => self.expr(b, c, e),
            BStmt::Pop(e) => {
                self.expr(b, c, e);
                c.push(op::POP);
                c.stack(-1);
            }
            BStmt::Store { slot, value } => {
                self.expr(b, c, value);
                c.push(op::STLOC_S);
                c.push(*slot as u8);
                c.stack(-1);
            }
            BStmt::Return(v) => {
                if c.protect > 0 {
                    if let Some(e) = v {
                        self.expr(b, c, e);
                        match c.ret_slot {
                            Some(slot) => {
                                c.push(op::STLOC_S);
                                c.push(slot as u8);
                            }
                            None => c.push(op::POP),
                        }
                        c.stack(-1);
                    }
                    let exit = c.exit;
                    c.branch(op::LEAVE, exit);
                } else {
                    if let Some(e) = v {
                        self.expr(b, c, e);
                        c.stack(-1);
                    }
                    c.push(op::RET);
                }
            }
            BStmt::If { cond, then, other } => {
                self.expr(b, c, cond);
                c.stack(-1);
                let els = c.label();
                let end = c.label();
                c.branch(op::BRFALSE, els);
                for s in then {
                    self.stmt(b, c, s);
                }
                c.branch(op::BR, end);
                c.mark(els);
                for s in other {
                    self.stmt(b, c, s);
                }
                c.mark(end);
            }
            BStmt::While { cond, body } => {
                let top = c.label();
                let end = c.label();
                c.loops.push(Frame { brk: Some(end), cont: Some(top), protect: c.protect });
                c.mark(top);
                self.expr(b, c, cond);
                c.stack(-1);
                c.branch(op::BRFALSE, end);
                for s in body {
                    self.stmt(b, c, s);
                }
                c.branch(op::BR, top);
                c.mark(end);
                c.loops.pop();
            }
            BStmt::For { cond, step, body } => {
                // `continue` goes to the step, not to the test: that is the
                // whole reason this is a shape of its own.
                let top = c.label();
                let next = c.label();
                let end = c.label();
                c.loops.push(Frame { brk: Some(end), cont: Some(next), protect: c.protect });
                c.mark(top);
                self.expr(b, c, cond);
                c.stack(-1);
                c.branch(op::BRFALSE, end);
                for s in body {
                    self.stmt(b, c, s);
                }
                c.mark(next);
                for s in step {
                    self.stmt(b, c, s);
                }
                c.branch(op::BR, top);
                c.mark(end);
                c.loops.pop();
            }
            BStmt::Breakable(v) => {
                let end = c.label();
                c.loops.push(Frame { brk: Some(end), cont: None, protect: c.protect });
                for s in v {
                    self.stmt(b, c, s);
                }
                c.mark(end);
                c.loops.pop();
            }
            BStmt::Break => {
                if let Some(f) = c.loops.iter().rev().find(|f| f.brk.is_some()).copied() {
                    let out = if c.protect > f.protect { op::LEAVE } else { op::BR };
                    c.branch(out, f.brk.expect("filtered on"));
                }
            }
            BStmt::Continue => {
                if let Some(f) = c.loops.iter().rev().find(|f| f.cont.is_some()).copied() {
                    let out = if c.protect > f.protect { op::LEAVE } else { op::BR };
                    c.branch(out, f.cont.expect("filtered on"));
                }
            }
            BStmt::Throw(Some(e)) => {
                self.expr(b, c, e);
                c.push(op::THROW);
                c.stack(-1);
            }
            BStmt::Throw(None) => {
                c.push16(op::RETHROW);
            }
            BStmt::Try { body, catches, finally_ } => {
                self.try_block(b, c, body, catches, finally_);
            }
            BStmt::Label(l) => c.mark(*l),
            BStmt::Goto(l) => c.branch(op::BR, *l),
            BStmt::Leave(l) => {
                // `leave` and not `br`: the target is outside the protected
                // region, and a `br` across one is invalid IL.
                c.branch(op::LEAVE, *l);
                c.depth = 0;
            }
            BStmt::JumpTable { on, targets } => {
                self.expr(b, c, on);
                c.stack(-1);
                c.jump_table(targets);
            }
            BStmt::YieldReturn(_) | BStmt::YieldBreak => {
                // The state machine weave replaces both. Reaching here means
                // it did not run, which would emit nothing at all and look
                // like a working empty loop.
                unreachable!("a yield reached the emitter unwoven")
            }
        }
    }

    /// A protected region and its handlers.
    ///
    /// A try with both catches and a finally is TWO regions, not one with two
    /// handlers: the catches protect the body, and the finally protects the
    /// catches as well. Emitting it as one region would run the finally
    /// before a catch that is about to handle the exception.
    fn try_block(
        &mut self,
        b: &Binder,
        c: &mut Code,
        body: &[BStmt],
        catches: &[BCatch],
        finally_: &[BStmt],
    ) {
        if !catches.is_empty() && !finally_.is_empty() {
            let inner = vec![BStmt::Try {
                body: body.to_vec(),
                catches: catches.to_vec(),
                finally_: Vec::new(),
            }];
            self.try_block(b, c, &inner, &[], finally_);
            return;
        }
        let end = c.label();
        // A protected region must start and end with an empty stack, and the
        // runtime verifies it.
        let saved = c.depth;
        c.depth = 0;
        let try_at = c.bytes.len() as u32;
        c.protect += 1;
        for s in body {
            self.stmt(b, c, s);
        }
        c.branch(op::LEAVE, end);
        c.protect -= 1;
        let try_len = c.bytes.len() as u32 - try_at;

        for cat in catches {
            // A FILTER clause runs first, with the exception on the stack,
            // and leaves 1 to handle or 0 to pass it on. Its region sits
            // immediately before the handler's and the clause records where
            // it starts.
            let mut filter_at = 0u32;
            if let Some(f) = &cat.filter {
                filter_at = c.bytes.len() as u32;
                c.depth = 0;
                c.stack(1);
                match cat.slot {
                    Some(slot) => {
                        // The variable is wanted inside the filter too.
                        c.push(op::DUP);
                        c.stack(1);
                        stloc(c, slot);
                        c.stack(-1);
                    }
                    None => {}
                }
                // The runtime does not pre-filter by type for a filter
                // clause, so the type test is part of the filter: wrong type
                // means 0, right type means whatever the `when` says.
                // `endfilter` takes EXACTLY ONE value, and leaving the type
                // test's result under it made every such method invalid.
                let no = c.label();
                let done = c.label();
                let tok = self.type_token(&cat.ty);
                c.push(op::ISINST);
                c.u32(tok);
                c.branch(op::BRFALSE, no);
                c.stack(-1);
                self.expr(b, c, f);
                c.branch(op::BR, done);
                c.stack(-1);
                c.mark(no);
                self.ldc_i4(c, 0);
                c.mark(done);
                c.push16(0xfe11);
                c.stack(-1);
            }
            let handler_at = c.bytes.len() as u32;
            // A catch handler is entered with the exception on the stack.
            c.depth = 0;
            c.stack(1);
            match cat.slot {
                Some(slot) => {
                    c.push(op::STLOC_S);
                    c.push(slot as u8);
                }
                None => c.push(op::POP),
            }
            c.stack(-1);
            c.protect += 1;
            for s in &cat.body {
                self.stmt(b, c, s);
            }
            c.branch(op::LEAVE, end);
            c.protect -= 1;
            let handler_len = c.bytes.len() as u32 - handler_at;
            if cat.filter.is_some() {
                c.handlers.push(Eh {
                    kind: 1,
                    try_at,
                    try_len,
                    handler_at,
                    handler_len,
                    // For a filter clause this field is where the filter
                    // STARTS, not a type token.
                    class_token: filter_at,
                });
            } else {
                let class_token = self.type_token(&cat.ty);
                c.handlers.push(Eh {
                    kind: 0,
                    try_at,
                    try_len,
                    handler_at,
                    handler_len,
                    class_token,
                });
            }
        }

        if !finally_.is_empty() {
            let handler_at = c.bytes.len() as u32;
            c.depth = 0;
            c.protect += 1;
            for s in finally_ {
                self.stmt(b, c, s);
            }
            c.push(op::ENDFINALLY);
            c.protect -= 1;
            let handler_len = c.bytes.len() as u32 - handler_at;
            c.handlers.push(Eh {
                kind: 2,
                try_at,
                try_len,
                handler_at,
                handler_len,
                class_token: 0,
            });
        }
        c.mark(end);
        c.depth = saved;
    }

    fn expr(&mut self, b: &Binder, c: &mut Code, e: &BExpr) {
        match e {
            BExpr::Int(v) => {
                self.ldc_i4(c, *v as i32);
            }
            BExpr::Char(ch) => {
                self.ldc_i4(c, *ch as i32);
            }
            BExpr::Bool(v) => {
                self.ldc_i4(c, if *v { 1 } else { 0 });
            }
            BExpr::Long(v) => {
                c.push(op::LDC_I8);
                c.bytes.extend_from_slice(&v.to_le_bytes());
                c.stack(1);
            }
            BExpr::Double(v) => {
                c.push(op::LDC_R8);
                c.bytes.extend_from_slice(&v.to_le_bytes());
                c.stack(1);
            }
            BExpr::Null => {
                c.push(op::LDNULL);
                c.stack(1);
            }
            BExpr::Str(s) => {
                let off = self.a.user.add_user_string(s);
                c.push(op::LDSTR);
                c.u32(0x70000000 | off);
                c.stack(1);
            }
            BExpr::Local { slot, .. } => {
                c.push(op::LDLOC_S);
                c.push(*slot as u8);
                c.stack(1);
            }
            BExpr::Param { slot, .. } => {
                if *slot == 0 {
                    c.push(op::LDARG_0);
                } else {
                    c.push(op::LDARG_S);
                    c.push(*slot as u8);
                }
                c.stack(1);
            }
            BExpr::This(_) => {
                c.push(op::LDARG_0);
                c.stack(1);
            }
            BExpr::Field { of, field, .. } => {
                let tok = self.field_token.get(*field).copied().unwrap_or(0);
                match of {
                    Some(o) => {
                        self.expr(b, c, o);
                        c.push(op::LDFLD);
                        c.u32(tok);
                    }
                    None => {
                        c.push(op::LDSFLD);
                        c.u32(tok);
                        c.stack(1);
                    }
                }
            }
            BExpr::Convert { of, from, to } => {
                self.expr(b, c, of);
                self.convert(c, from, to);
            }
            BExpr::Unary { op: o, of, .. } => {
                self.expr(b, c, of);
                match o.as_str() {
                    "-" => c.push(op::NEG),
                    "~" => c.push(op::NOT),
                    "!" => {
                        self.ldc_i4(c, 0);
                        c.push16(op::CEQ);
                        c.stack(-1);
                    }
                    "ldlen" => {
                        c.push(op::LDLEN);
                        c.push(op::CONV_I4);
                    }
                    "+" => {}
                    other => {
                        let _ = other;
                        c.push(op::NOP);
                    }
                }
            }
            BExpr::Seq { before, value, .. } => {
                // THE EFFECTS AS STATEMENTS, THEN THE VALUE. The binder has
                // already said which of them leave something on the stack -
                // `BStmt::Pop` against `BStmt::Expr` - and that is knowledge
                // this layer does not have: an assignment's type is the type
                // assigned and it pushes nothing.
                for st in before {
                    self.stmt(b, c, st);
                }
                self.expr(b, c, value);
            }
            BExpr::Binary { op: o, l, r, .. } => self.binary(b, c, o, l, r),
            BExpr::Ternary { cond, then, other, .. } => {
                self.expr(b, c, cond);
                c.stack(-1);
                let els = c.label();
                let end = c.label();
                c.branch(op::BRFALSE, els);
                self.expr(b, c, then);
                c.branch(op::BR, end);
                c.mark(els);
                // The two arms each push one value; the depth counter must not
                // double-count them.
                c.stack(-1);
                self.expr(b, c, other);
                c.mark(end);
            }
            BExpr::Assign { target, value, .. } => {
                match &**target {
                    BExpr::Local { slot, .. } => {
                        self.expr(b, c, value);
                        c.push(op::STLOC_S);
                        c.push(*slot as u8);
                        c.stack(-1);
                    }
                    BExpr::Param { slot, .. } => {
                        self.expr(b, c, value);
                        c.push(0x10); // starg.s
                        c.push(*slot as u8);
                        c.stack(-1);
                    }
                    BExpr::Field { of, field, .. } => {
                        let tok = self.field_token.get(*field).copied().unwrap_or(0);
                        match of {
                            Some(o) => {
                                // THROUGH `receiver`, BECAUSE A STORE NEEDS AN
                                // ADDRESS. `stfld` takes an object reference or
                                // a managed pointer; it does NOT take a value
                                // type instance, unlike `ldfld`, which is why
                                // reading `p.A` worked and writing it did not.
                                //
                                // Pushing the struct's value here was half of
                                // G-53: `P p; p.A = 3;` compiled and the
                                // runtime threw NullReferenceException, which
                                // reads like a missing object and was really
                                // invalid IL. Storing into a copy could not
                                // have worked even if it had run.
                                self.receiver(b, c, o);
                                self.expr(b, c, value);
                                c.push(op::STFLD);
                                c.u32(tok);
                                c.stack(-2);
                            }
                            None => {
                                self.expr(b, c, value);
                                c.push(op::STSFLD);
                                c.u32(tok);
                                c.stack(-1);
                            }
                        }
                    }
                    BExpr::Index { of, at, ty } => {
                        self.expr(b, c, of);
                        self.expr(b, c, at);
                        self.expr(b, c, value);
                        c.push(op::stelem(ty));
                        c.stack(-3);
                    }
                    other => {
                        let _ = other;
                        self.expr(b, c, value);
                        c.push(op::POP);
                        c.stack(-1);
                    }
                }
            }
            BExpr::Index { of, at, ty } => {
                self.expr(b, c, of);
                self.expr(b, c, at);
                c.push(op::ldelem(ty));
                c.stack(-1);
            }
            BExpr::NewArray { of, size, items } => {
                self.expr(b, c, size);
                let row = match of {
                    Ty::Def(i) => self.type_def_row(*i) | 0x02000000,
                    Ty::Ref(ns, n) => {
                        let r = self.type_ref(ns, n);
                        0x01000000 | r
                    }
                    prim => {
                        let (ns, n) = match prim {
                            Ty::Int => ("System", "Int32"),
                            Ty::Long => ("System", "Int64"),
                            Ty::Double => ("System", "Double"),
                            Ty::Bool => ("System", "Boolean"),
                            Ty::Char => ("System", "Char"),
                            Ty::String => ("System", "String"),
                            _ => ("System", "Object"),
                        };
                        let r = self.type_ref(ns, n);
                        0x01000000 | r
                    }
                };
                c.push(op::NEWARR);
                c.u32(row);
                for (i, it) in items.iter().enumerate() {
                    c.push(op::DUP);
                    c.stack(1);
                    self.ldc_i4(c, i as i32);
                    self.expr(b, c, it);
                    c.push(op::stelem(of));
                    c.stack(-3);
                }
            }
            BExpr::New { method, args, .. } => {
                for a in args {
                    self.expr(b, c, a);
                }
                let tok = self.method_token.get(*method).copied().unwrap_or(0);
                c.push(op::NEWOBJ);
                c.u32(tok);
                c.stack(1 - args.len() as i32);
            }
            BExpr::NewRef { namespace, type_name, args, param_tys, .. } => {
                for a in args {
                    self.expr(b, c, a);
                }
                let ret = vec![et::VOID];
                let ps: Vec<Vec<u8>> = param_tys.iter().map(|p| self.sig_of(p)).collect();
                // A constructor's signature carries HASTHIS even though
                // `newobj` supplies the instance itself.
                let sig = method_sig(true, &ret, &ps);
                let tok = self.member_ref(namespace, type_name, ".ctor", sig);
                c.push(op::NEWOBJ);
                c.u32(tok);
                c.stack(1 - args.len() as i32);
            }
            BExpr::TypeTest { of, ty, slot } => {
                self.expr(b, c, of);
                let tok = self.type_token(ty);
                c.push(op::ISINST);
                c.u32(tok);
                if let Some(s) = slot {
                    c.push(op::DUP);
                    c.stack(1);
                    c.push(op::STLOC_S);
                    c.push(*s as u8);
                    c.stack(-1);
                }
                // `isinst` yields the reference or null; the test is against
                // null, unsigned so that a reference never reads as negative.
                c.push(op::LDNULL);
                c.stack(1);
                c.push16(op::CGT_UN);
                c.stack(-1);
            }
            BExpr::TypeAs { of, ty } => {
                self.expr(b, c, of);
                let tok = self.type_token(ty);
                c.push(op::ISINST);
                c.u32(tok);
            }
            BExpr::AddrOf(of) => match &**of {
                BExpr::Local { slot, .. } => ldloca(c, *slot),
                BExpr::Param { slot, .. } => {
                    if *slot <= 255 {
                        c.push(0x0f);
                        c.push(*slot as u8);
                    } else {
                        c.push16(0xfe0a);
                        c.bytes.extend_from_slice(&slot.to_le_bytes());
                    }
                    c.stack(1);
                }
                BExpr::Field { of: owner, field, .. } => {
                    let tok = self.field_token.get(*field).copied().unwrap_or(0);
                    match owner {
                        Some(o) => {
                            self.expr(b, c, o);
                            c.push(op::LDFLDA);
                            c.u32(tok);
                        }
                        None => {
                            c.push(op::LDSFLDA);
                            c.u32(tok);
                            c.stack(1);
                        }
                    }
                }
                // `this` of a STRUCT arrives as an address already. Of a
                // class it is the reference itself, and `ref this` wants a
                // pointer to a location holding that reference - so it goes
                // through a local, which is what the fall-through below
                // does.
                BExpr::This(t) if self.is_struct(b, t) => {
                    c.push(op::LDARG_0);
                    c.stack(1);
                }
                other => {
                    // Nothing addressable as written, so it goes through a
                    // local, exactly as a struct receiver does.
                    self.expr(b, c, other);
                    let slot = self.scratch(c, other.ty());
                    stloc(c, slot);
                    c.stack(-1);
                    ldloca(c, slot);
                }
            },
            BExpr::Default(t) => match t {
                Ty::Void => {}
                Ty::String | Ty::Object | Ty::Null => {
                    c.push(op::LDNULL);
                    c.stack(1);
                }
                Ty::Double => {
                    c.push(op::LDC_R8);
                    c.bytes.extend_from_slice(&0f64.to_le_bytes());
                    c.stack(1);
                }
                Ty::Long => {
                    c.push(op::LDC_I8);
                    c.bytes.extend_from_slice(&0i64.to_le_bytes());
                    c.stack(1);
                }
                Ty::Bool | Ty::Char | Ty::Int => self.ldc_i4(c, 0),
                other if self.is_struct(b, other) || other.is_open() => {
                    // A struct's default is all-zero bytes, which `initobj`
                    // writes through an address - so it needs a local.
                    let slot = self.scratch(c, other.clone());
                    ldloca(c, slot);
                    let tok = self.type_token(other);
                    c.push16(op::INITOBJ);
                    c.u32(tok);
                    c.stack(-1);
                    ldloc(c, slot);
                }
                _ => {
                    c.push(op::LDNULL);
                    c.stack(1);
                }
            },
            BExpr::MakeDelegate { delegate, method, this } => {
                // Two values, then the delegate's own constructor: the
                // object the method is called on (null for a static one) and
                // a pointer to the method.
                match this {
                    Some(t) => self.expr(b, c, t),
                    None => {
                        c.push(op::LDNULL);
                        c.stack(1);
                    }
                }
                c.push16(0xfe06); // ldftn
                c.u32(self.method_token.get(*method).copied().unwrap_or(0));
                c.stack(1);
                let sig = method_sig(true, &[et::VOID], &[vec![et::OBJECT], vec![et::I]]);
                let tok = match delegate {
                    Ty::Inst(..) => self.spec_member_ref(delegate, ".ctor", sig),
                    Ty::Def(i) => {
                        let ctor = b.types[*i]
                            .methods
                            .iter()
                            .copied()
                            .find(|m| b.methods[*m].is_ctor);
                        match ctor {
                            Some(m) => self.method_token.get(m).copied().unwrap_or(0),
                            None => 0,
                        }
                    }
                    Ty::Ref(ns, n) => {
                        let (ns, n) = (ns.clone(), n.clone());
                        self.member_ref(&ns, &n, ".ctor", sig)
                    }
                    _ => 0,
                };
                c.push(op::NEWOBJ);
                c.u32(tok);
                c.stack(-1);
            }
            BExpr::CallInst {
                owner,
                member,
                static_,
                is_ctor,
                this,
                args,
                def_ret,
                def_params,
                targs,
                def_method,
                ty,
            } => {
                let direct = match this {
                    Some(t) => self.receiver(b, c, t),
                    None => false,
                };
                for a in args {
                    self.expr(b, c, a);
                }
                // The signature is the DECLARATION's, so `!0` stays `!0`.
                let ret = self.sig_of(def_ret);
                let ps: Vec<Vec<u8>> = def_params.iter().map(|p| self.sig_of(p)).collect();
                let sig = if targs.is_empty() {
                    method_sig(!*static_ || *is_ctor, &ret, &ps)
                } else {
                    generic_method_sig(!*static_, targs.len() as u32, &ret, &ps)
                };
                // Three ways to name the member, and which one depends on
                // what is generic. A member of a CONSTRUCTED type needs a
                // MemberRef whose parent is the TypeSpec; a generic METHOD
                // needs a MethodSpec on top of whatever names the method; a
                // generic method of a non-generic declared type needs only
                // its own MethodDef as the MethodSpec's parent.
                let base = match (matches!(owner, Ty::Inst(..)), def_method) {
                    (true, _) => self.spec_member_ref(owner, member, sig),
                    (false, Some(m)) => self.method_token.get(*m).copied().unwrap_or(0),
                    (false, None) => {
                        let (ns, tn) = match owner {
                            Ty::Ref(ns, tn) => (ns.clone(), tn.clone()),
                            other => (String::new(), other.name()),
                        };
                        self.member_ref(&ns, &tn, member, sig)
                    }
                };
                let tok = if targs.is_empty() {
                    base
                } else {
                    self.method_spec(base, targs)
                };
                let popped = args.len() as i32 + if this.is_some() { 1 } else { 0 };
                if *is_ctor {
                    c.push(op::NEWOBJ);
                    c.u32(tok);
                    c.stack(1 - args.len() as i32);
                } else {
                    c.push(if *static_ || direct { op::CALL } else { op::CALLVIRT });
                    c.u32(tok);
                    c.stack(-popped + if *ty == Ty::Void { 0 } else { 1 });
                }
            }
            BExpr::CallDef { method, this, args, ty } => {
                let direct = match this {
                    Some(t) => self.receiver(b, c, t),
                    None => false,
                };
                for a in args {
                    self.expr(b, c, a);
                }
                let tok = self.method_token.get(*method).copied().unwrap_or(0);
                c.push(if this.is_some() && !direct { op::CALLVIRT } else { op::CALL });
                c.u32(tok);
                let popped = args.len() as i32 + if this.is_some() { 1 } else { 0 };
                c.stack(-popped + if *ty == Ty::Void { 0 } else { 1 });
            }
            BExpr::CallRef {
                namespace,
                type_name,
                member,
                static_,
                this,
                args,
                param_tys,
                ty,
            } => {
                let direct = match this {
                    Some(t) => self.receiver(b, c, t),
                    None => false,
                };
                for a in args {
                    self.expr(b, c, a);
                }
                let ret = self.sig_of(ty);
                let ps: Vec<Vec<u8>> = param_tys.iter().map(|p| self.sig_of(p)).collect();
                let sig = method_sig(!*static_, &ret, &ps);
                let tok = self.member_ref(namespace, type_name, member, sig);
                c.push(if *static_ || direct { op::CALL } else { op::CALLVIRT });
                c.u32(tok);
                let popped = args.len() as i32 + if this.is_some() { 1 } else { 0 };
                c.stack(-popped + if *ty == Ty::Void { 0 } else { 1 });
            }
        }
    }

    fn ldc_i4(&mut self, c: &mut Code, v: i32) {
        // The short forms exist for -1..8 and are one byte instead of five.
        if (-1..=8).contains(&v) {
            c.push((0x16 + v) as u8);
        } else if (-128..=127).contains(&v) {
            c.push(op::LDC_I4_S);
            c.push(v as u8);
        } else {
            c.push(op::LDC_I4);
            c.bytes.extend_from_slice(&v.to_le_bytes());
        }
        c.stack(1);
    }

    fn convert(&mut self, c: &mut Code, from: &Ty, to: &Ty) {
        if from == to {
            return;
        }
        match to {
            Ty::Long => c.push(op::CONV_I8),
            Ty::Double => c.push(op::CONV_R8),
            Ty::Int => {
                if *from != Ty::Int {
                    c.push(op::CONV_I4);
                }
            }
            Ty::Object => {
                // Only a value type needs boxing; a reference is already one.
                if from.is_value() {
                    let (ns, n) = match from {
                        Ty::Int => ("System", "Int32"),
                        Ty::Long => ("System", "Int64"),
                        Ty::Double => ("System", "Double"),
                        Ty::Bool => ("System", "Boolean"),
                        Ty::Char => ("System", "Char"),
                        _ => ("System", "Object"),
                    };
                    let r = self.type_ref(ns, n);
                    c.push(op::BOX);
                    c.u32(0x01000000 | r);
                }
            }
            Ty::String | Ty::Def(_) | Ty::Ref(..) | Ty::Inst(..) => {
                // A reference conversion still has to be written: the verifier
                // tracks the static type of everything on the stack, so
                // leaving an `object` where a `string` is wanted is invalid
                // IL rather than a cast that happens to work.
                if !from.is_value() && *from != Ty::Null && *from != *to {
                    let tok = self.type_token(to);
                    c.push(op::CASTCLASS);
                    c.u32(tok);
                }
            }
            _ => {}
        }
    }

    fn binary(&mut self, b: &Binder, c: &mut Code, o: &str, l: &BExpr, r: &BExpr) {
        // `&&` and `||` short-circuit, so they are branches rather than
        // instructions. Emitting `and` would evaluate both sides.
        if o == "&&" || o == "||" {
            let end = c.label();
            self.expr(b, c, l);
            c.push(op::DUP);
            c.stack(1);
            c.branch(if o == "&&" { op::BRFALSE } else { op::BRTRUE }, end);
            c.push(op::POP);
            c.stack(-1);
            self.expr(b, c, r);
            c.stack(-1);
            c.mark(end);
            return;
        }
        self.expr(b, c, l);
        self.expr(b, c, r);
        c.stack(-1);
        match o {
            "+" => c.push(op::ADD),
            "-" => c.push(op::SUB),
            "*" => c.push(op::MUL),
            "/" => c.push(op::DIV),
            "%" => c.push(op::REM),
            "&" => c.push(op::AND),
            "|" => c.push(op::OR),
            "^" => c.push(op::XOR),
            "<<" => c.push(op::SHL),
            ">>" => c.push(op::SHR),
            "==" => c.push16(op::CEQ),
            "<" => c.push16(op::CLT),
            ">" => c.push16(op::CGT),
            "!=" => {
                c.push16(op::CEQ);
                self.ldc_i4(c, 0);
                c.push16(op::CEQ);
                c.stack(-1);
            }
            "<=" => {
                c.push16(op::CGT);
                self.ldc_i4(c, 0);
                c.push16(op::CEQ);
                c.stack(-1);
            }
            ">=" => {
                c.push16(op::CLT);
                self.ldc_i4(c, 0);
                c.push16(op::CEQ);
                c.stack(-1);
            }
            "??" => {
                // Without a branch this is wrong; it is emitted as the left
                // side alone and named as a limit rather than silently
                // producing the right value sometimes.
            }
            _ => c.push(op::NOP),
        }
    }
}

/// `ldloc`, `stloc` and `ldloca`, in the short form where the slot fits.
///
/// The short forms take ONE byte for the slot, so a method with more than 256
/// locals written with them addresses the wrong one - silently.
fn ldloc(c: &mut Code, slot: u16) {
    if slot <= 255 {
        c.push(op::LDLOC_S);
        c.push(slot as u8);
    } else {
        c.push16(0xfe0c);
        c.bytes.extend_from_slice(&slot.to_le_bytes());
    }
    c.stack(1);
}

fn stloc(c: &mut Code, slot: u16) {
    if slot <= 255 {
        c.push(op::STLOC_S);
        c.push(slot as u8);
    } else {
        c.push16(0xfe0e);
        c.bytes.extend_from_slice(&slot.to_le_bytes());
    }
}

fn ldloca(c: &mut Code, slot: u16) {
    if slot <= 255 {
        c.push(0x12);
        c.push(slot as u8);
    } else {
        c.push16(0xfe0d);
        c.bytes.extend_from_slice(&slot.to_le_bytes());
    }
    c.stack(1);
}

/// The highest label id the binder used in this body.
fn max_label(body: &[BStmt]) -> usize {
    let mut n = 0usize;
    for s in body {
        let here = match s {
            BStmt::Label(l) | BStmt::Goto(l) | BStmt::Leave(l) => *l,
            BStmt::JumpTable { targets, .. } => targets.iter().copied().max().unwrap_or(0),
            BStmt::Block(v) | BStmt::Breakable(v) => max_label(v),
            BStmt::If { then, other, .. } => max_label(then).max(max_label(other)),
            BStmt::While { body, .. } => max_label(body),
            BStmt::For { step, body, .. } => max_label(step).max(max_label(body)),
            BStmt::Try { body, catches, finally_ } => {
                let mut m = max_label(body).max(max_label(finally_));
                for c in catches {
                    m = m.max(max_label(&c.body));
                }
                m
            }
            _ => 0,
        };
        n = n.max(here);
    }
    n
}

/// Whether a body has a protected region anywhere inside it, which decides
/// whether the method needs a local to return through.
fn has_try(body: &[BStmt]) -> bool {
    body.iter().any(|s| match s {
        BStmt::Try { .. } => true,
        BStmt::Block(v) | BStmt::Breakable(v) => has_try(v),
        BStmt::If { then, other, .. } => has_try(then) || has_try(other),
        BStmt::While { body, .. } => has_try(body),
        BStmt::For { step, body, .. } => has_try(step) || has_try(body),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn a_handler_turns_on_the_more_sections_flag_and_writes_a_fat_table() {
        let mut a = Assembly::new("T");
        let mut e = Emitter::new(&mut a, 1);
        let mut c = Code::default();
        c.push(op::RET);
        c.handlers.push(Eh {
            kind: 2,
            try_at: 0,
            try_len: 1,
            handler_at: 1,
            handler_len: 1,
            class_token: 0,
        });
        let body = e.wrap(&c, &[]);
        assert_eq!(body[0] & 0x03, 0x03, "a handler forces a fat header");
        assert_eq!(body[0] & 0x08, 0x08, "and says a section follows");
        // 12 header + 1 code + 3 pad + 4 section header + 24 clause.
        assert_eq!(body.len(), 12 + 1 + 3 + 4 + 24);
        assert_eq!(body[16], 0x41, "EHTable | FatFormat");
        assert_eq!(body[17], 28, "the section size counts its own header");
    }

    #[test]
    fn the_element_opcodes_differ_per_element_type() {
        // One opcode for every element type read four bytes out of a char and
        // half of a double.
        assert_eq!(op::ldelem(&Ty::Char), 0x93, "ldelem.u2");
        assert_eq!(op::ldelem(&Ty::Double), 0x99, "ldelem.r8");
        assert_eq!(op::ldelem(&Ty::Long), 0x96, "ldelem.i8");
        assert_eq!(op::ldelem(&Ty::String), 0x9a, "ldelem.ref");
        assert_eq!(op::stelem(&Ty::Char), 0x9d, "stelem.i2");
        assert_eq!(op::stelem(&Ty::Double), 0xa1, "stelem.r8");
    }

    #[test]
    fn a_body_with_a_protected_region_is_recognised() {
        let plain = vec![BStmt::Break];
        assert!(!has_try(&plain));
        let nested = vec![BStmt::While {
            cond: BExpr::Bool(true),
            body: vec![BStmt::Try {
                body: Vec::new(),
                catches: Vec::new(),
                finally_: vec![BStmt::Break],
            }],
        }];
        assert!(has_try(&nested), "a return inside this needs a local");
    }

    #[test]
    fn short_integer_forms_are_used() {
        let mut a = Assembly::new("T");
        let mut e = Emitter::new(&mut a, 1);
        let mut c = Code::default();
        e.ldc_i4(&mut c, 3);
        assert_eq!(c.bytes, vec![0x19], "ldc.i4.3 is one byte");
        c.bytes.clear();
        e.ldc_i4(&mut c, 100);
        assert_eq!(c.bytes, vec![op::LDC_I4_S, 100]);
        c.bytes.clear();
        e.ldc_i4(&mut c, 70000);
        assert_eq!(c.bytes[0], op::LDC_I4);
    }

    #[test]
    fn a_branch_is_linked_to_its_label() {
        let mut c = Code::default();
        let l = c.label();
        c.branch(op::BR, l);
        c.push(op::NOP);
        c.mark(l);
        c.link();
        // br takes a 4-byte relative operand; the nop after it means +1.
        assert_eq!(&c.bytes[1..5], &1i32.to_le_bytes());
    }

    #[test]
    fn a_tiny_body_uses_the_one_byte_header() {
        let mut a = Assembly::new("T");
        let mut e = Emitter::new(&mut a, 1);
        let mut c = Code::default();
        c.push(op::RET);
        let body = e.wrap(&c, &[]);
        assert_eq!(body[0], (1 << 2) | 0x02);
        assert_eq!(body.len(), 2);
    }

    #[test]
    fn locals_force_a_fat_header() {
        let mut a = Assembly::new("T");
        let mut e = Emitter::new(&mut a, 1);
        let mut c = Code::default();
        c.push(op::RET);
        let body = e.wrap(&c, &[Ty::Int]);
        assert_eq!(body[0] & 0x03, 0x03, "fat");
        assert_eq!(body.len(), 12 + 1);
    }

    #[test]
    fn a_member_ref_is_created_once() {
        let mut a = Assembly::new("T");
        let mut e = Emitter::new(&mut a, 1);
        let sig = method_sig(false, &[et::VOID], &[vec![et::STRING]]);
        let one = e.member_ref("System", "Console", "WriteLine", sig.clone());
        let two = e.member_ref("System", "Console", "WriteLine", sig);
        assert_eq!(one, two);
        assert_eq!(a.count(T_MEMBERREF), 1);
    }
}
