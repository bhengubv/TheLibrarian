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

use super::bind::{BExpr, BStmt, Binder, BoundMethod, Ty};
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
    labels: BTreeMap<usize, usize>,
    next_label: usize,
    /// Where `break` and `continue` go, innermost last.
    loops: Vec<(usize, usize)>,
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
    /// Resolve every branch once the whole body is known.
    fn link(&mut self) {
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
    /// The AssemblyRef row every TypeRef resolves through.
    corlib: u32,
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
            ("System", "Math") => "System.Runtime",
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
                let row = self.type_def_row(*i);
                let mut b = vec![et::CLASS];
                b.extend(type_def_or_ref(T_TYPEDEF, row));
                b
            }
            Ty::Ref(ns, n) => {
                let row = self.type_ref(ns, n);
                let mut b = vec![et::CLASS];
                b.extend(type_def_or_ref(T_TYPEREF, row));
                b
            }
        }
    }

    fn type_def_row(&self, i: usize) -> u32 {
        // TypeDef rows are laid out in declaration order starting at 2,
        // because row 1 is the `<Module>` type every assembly must have.
        (i as u32) + 2
    }

    /// Emit one method body and return the bytes.
    pub fn method(&mut self, b: &Binder, m: &BoundMethod) -> Vec<u8> {
        let mut c = Code::default();
        for s in &m.body {
            self.stmt(b, &mut c, s);
        }
        // Every path must end in a return; adding one is harmless where the
        // body already returned, because it is unreachable.
        if b.methods[m.method].ret == Ty::Void {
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
        self.wrap(&c, &m.locals)
    }

    /// A method body's header: tiny where it fits, fat where it does not.
    fn wrap(&mut self, c: &Code, locals: &[Ty]) -> Vec<u8> {
        let mut out = Vec::new();
        let tiny = locals.is_empty() && c.bytes.len() < 64 && c.max_stack <= 8;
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
        out.extend_from_slice(&0x3003u16.to_le_bytes());
        out.extend_from_slice(&c.max_stack.max(8).to_le_bytes());
        out.extend_from_slice(&(c.bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&sig.to_le_bytes());
        out.extend_from_slice(&c.bytes);
        out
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
                if let Some(e) = v {
                    self.expr(b, c, e);
                    c.stack(-1);
                }
                c.push(op::RET);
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
                c.loops.push((end, top));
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
            BStmt::Break => {
                if let Some((end, _)) = c.loops.last().copied() {
                    c.branch(op::BR, end);
                }
            }
            BStmt::Continue => {
                if let Some((_, top)) = c.loops.last().copied() {
                    c.branch(op::BR, top);
                }
            }
        }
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
                                self.expr(b, c, o);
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
                        c.push(if ty.is_value() { op::STELEM_I4 } else { op::STELEM_REF });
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
                c.push(if ty.is_value() { op::LDELEM_I4 } else { op::LDELEM_REF });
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
                    c.push(if of.is_value() { op::STELEM_I4 } else { op::STELEM_REF });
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
            BExpr::CallDef { method, this, args, ty } => {
                if let Some(t) = this {
                    self.expr(b, c, t);
                }
                for a in args {
                    self.expr(b, c, a);
                }
                let tok = self.method_token.get(*method).copied().unwrap_or(0);
                c.push(if this.is_some() { op::CALLVIRT } else { op::CALL });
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
                if let Some(t) = this {
                    self.expr(b, c, t);
                }
                for a in args {
                    self.expr(b, c, a);
                }
                let ret = self.sig_of(ty);
                let ps: Vec<Vec<u8>> = param_tys.iter().map(|p| self.sig_of(p)).collect();
                let sig = method_sig(!*static_, &ret, &ps);
                let tok = self.member_ref(namespace, type_name, member, sig);
                c.push(if *static_ { op::CALL } else { op::CALLVIRT });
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

#[cfg(test)]
mod tests {
    use super::*;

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
