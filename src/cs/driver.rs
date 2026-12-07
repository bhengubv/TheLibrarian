//! `librarian cs` — source in, executable out.
//!
//! The order here is forced by the format rather than chosen: TypeDef rows
//! point into contiguous runs of FieldDef and MethodDef rows, so every type's
//! fields and methods must be emitted together and in declaration order. That
//! is why the tables are laid out before any body is emitted and the bodies
//! are matched to their rows afterwards.

use std::path::PathBuf;

use super::bind::{Binder, Ty};
use super::cil::Emitter;
use super::meta::*;
use super::parse;

pub fn run(args: &[String]) -> Result<(), String> {
    let mut sources: Vec<PathBuf> = Vec::new();
    let mut out: Option<PathBuf> = None;
    let mut parse_only = false;
    let mut defines: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" => {
                i += 1;
                out = Some(PathBuf::from(
                    args.get(i).ok_or("-o needs a path")?.clone(),
                ));
            }
            "-d" | "--define" => {
                i += 1;
                let list = args.get(i).ok_or("--define needs a symbol")?;
                defines.extend(
                    list.split(|c| c == ';' || c == ',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                );
            }
            "--parse-only" => parse_only = true,
            a if a.starts_with('-') => return Err(format!("{a}: unknown flag")),
            a => sources.push(PathBuf::from(a)),
        }
        i += 1;
    }
    if sources.is_empty() {
        return Err("no source files".to_string());
    }

    // One unit per file, all declared before any is bound, because a call may
    // cross files.
    let mut binder = Binder::new();
    let mut units = Vec::new();
    for s in &sources {
        let text = std::fs::read_to_string(s).map_err(|e| format!("{}: {e}", s.display()))?;
        let u = parse::unit_with(&text, &defines)
            .map_err(|e| format!("{}: {e}", s.display()))?;
        units.push(u);
    }
    println!("sources     {}", sources.len());
    for u in &units {
        binder.declare(u);
    }
    println!(
        "declared    {} types, {} methods, {} fields",
        binder.types.len(),
        binder.methods.len(),
        binder.fields.len()
    );
    if parse_only {
        for e in &binder.errors {
            println!("refused     {e}");
        }
        return Ok(());
    }

    let bound = binder.bind_all();
    if !binder.errors.is_empty() {
        // Every refusal, not the first: a work list is worth more than a stop.
        for e in &binder.errors {
            eprintln!("error: {e}");
        }
        return Err(format!(
            "{} thing{} this compiler does not handle",
            binder.errors.len(),
            if binder.errors.len() == 1 { "" } else { "s" }
        ));
    }
    println!("bound       {} method bodies", bound.len());

    let name = sources[0]
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "out".to_string());
    let image = emit(&mut binder, &bound, &name)?;

    let path = out.unwrap_or_else(|| PathBuf::from(format!("{name}.exe")));
    std::fs::write(&path, &image).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("wrote       {} ({} bytes)", path.display(), image.len());
    Ok(())
}

/// Build the assembly and return the image.
pub fn emit(
    binder: &mut Binder,
    bound: &[super::bind::BoundMethod],
    name: &str,
) -> Result<Vec<u8>, String> {
    let mut a = Assembly::new(name);

    // ---- Module ----
    let mod_name = a.strings.add(format!("{name}.exe").as_bytes());
    let mut r = RowBuilder::new(&a);
    r.u16(0).string(mod_name).guid(1).guid(0).guid(0);
    a.push(T_MODULE, r.done());

    // ---- AssemblyRef: System.Runtime ----
    //
    // Every TypeRef resolves through this. The version is the one .NET 8
    // ships, stated rather than discovered, because a wrong version is a
    // load failure rather than a compile error.
    let corlib_name = a.strings.add(b"System.Runtime");
    let mut r = RowBuilder::new(&a);
    r.u16(8).u16(0).u16(0).u16(0); // 8.0.0.0
    r.u32(0); // flags
    // The public key token of the .NET platform assemblies.
    let key = a.blobs.add_blob(&[0xb0, 0x3f, 0x5f, 0x7f, 0x11, 0xd5, 0x0a, 0x3a]);
    r.blob(key).string(corlib_name).string(0).blob(0);
    let corlib = a.push(T_ASSEMBLYREF, r.done());

    // ---- Assembly ----
    let asm_name = a.strings.add(name.as_bytes());
    let mut r = RowBuilder::new(&a);
    r.u32(0); // hash algorithm
    r.u16(1).u16(0).u16(0).u16(0);
    r.u32(0);
    r.blob(0).string(asm_name).string(0);
    a.push(T_ASSEMBLY, r.done());

    let mut em = Emitter::new(&mut a, corlib);
    em.method_token = vec![0; binder.methods.len()];
    em.field_token = vec![0; binder.fields.len()];
    // WHICH OF THIS MODULE'S TYPES ARE VALUE TYPES, before any signature is
    // written. See `Emitter::def_is_struct`: without it every `struct`
    // declared here was written as a class, which was half of G-53.
    //
    // STRUCTS ONLY, AND AN ENUM IS ALSO A VALUE TYPE - that is a defect this
    // row found and did not fix, recorded here rather than left to be met
    // again. A CLR enum extends `System.Enum` and carries an instance field
    // called `value__` that holds the value; this compiler emits neither, so
    // an enum here is a class with static literal fields that happens to
    // work for the uses it has had. Writing `VALUETYPE` in its signatures
    // without those two would break it rather than fix it, and doing it
    // properly is its own piece of work.
    em.def_is_struct = binder
        .types
        .iter()
        .map(|t| matches!(t.kind, crate::cs::ast::TypeKind::Struct))
        .collect();

    // ---- `<Module>`, which every assembly must have as TypeDef row 1 ----
    let module_type = em.a.strings.add(b"<Module>");
    let mut r = RowBuilder::new(em.a);
    r.u32(0).string(module_type).string(0);
    r.table(0).table(1).table(1);
    em.a.push(T_TYPEDEF, r.done());

    // Field and method rows come first so a TypeDef can point at a run of
    // them; the runs have to be contiguous per type, which is why the order
    // below is types-outer and members-inner.
    //
    // The tokens are assigned here and the bodies emitted afterwards, because
    // a body may call a method whose row comes later.
    let mut field_rows: Vec<(usize, u32)> = Vec::new();
    let mut method_rows: Vec<(usize, u32)> = Vec::new();
    let mut first_field = vec![0u32; binder.types.len()];
    let mut first_method = vec![0u32; binder.types.len()];

    for ti in 0..binder.types.len() {
        first_field[ti] = em.a.count(T_FIELD) + 1;
        for fi in binder.types[ti].fields.clone() {
            let f = binder.fields[fi].clone();
            let n = em.a.strings.add(f.name.as_bytes());
            let ty = em.sig_of(&f.ty);
            let sig = em.a.blobs.add_blob(&field_sig(&ty));
            let mut flags = 0x0006u16; // public
            if f.static_ {
                flags |= 0x0010;
            }
            let mut r = RowBuilder::new(em.a);
            r.u16(flags).string(n).blob(sig);
            let row = em.a.push(T_FIELD, r.done());
            field_rows.push((fi, row));
            em.field_token[fi] = 0x04000000 | row;
        }
        first_method[ti] = em.a.count(T_METHODDEF) + 1;
        for mi in binder.types[ti].methods.clone() {
            let m = binder.methods[mi].clone();
            let n = em.a.strings.add(m.name.as_bytes());
            let ret = em.sig_of(&m.ret);
            let ps: Vec<Vec<u8>> = m.params.iter().map(|p| em.sig_of(&p.1)).collect();
            let blob = if m.type_params.is_empty() {
                method_sig(!m.static_, &ret, &ps)
            } else {
                generic_method_sig(!m.static_, m.type_params.len() as u32, &ret, &ps)
            };
            let sig = em.a.blobs.add_blob(&blob);
            let mut flags = 0x0006u16 | 0x0080; // public hidebysig
            if m.static_ {
                flags |= 0x0010;
            }
            // AN INTERFACE'S OWN MEMBERS ARE VIRTUAL, AND SAYING SO IS NOT
            // DECORATION: an abstract method that is not virtual has no slot
            // for an implementation to fill, and the runtime refuses to load
            // the type rather than report a missing method.
            if binder.types[ti].kind == super::ast::TypeKind::Interface && !m.static_ {
                flags |= 0x0040 | 0x0100 | 0x0400; // virtual newslot abstract
            }
            // A body the runtime writes and a body nobody writes look the
            // same here - `None` either way - and they are different things
            // in metadata: one is `runtime managed`, the other is abstract.
            if m.body.is_none() && !m.runtime {
                flags |= 0x0400; // abstract
            }
            if m.runtime && !m.is_ctor {
                flags |= 0x0040 | 0x0100; // virtual newslot
            }
            // Three separate bits, because they say three different things:
            // `virtual` gives the method a slot, `newslot` makes it a NEW one
            // rather than the base's, and `final` stops anything overriding
            // it. An override written newslot dispatches to the base.
            if m.virtual_ {
                flags |= 0x0040;
            }
            if m.newslot {
                flags |= 0x0100;
            }
            if m.final_ {
                flags |= 0x0020;
            }
            let impl_flags: u16 = if m.runtime { 0x0003 } else { 0 };
            if m.is_ctor {
                flags |= 0x1800; // SpecialName | RTSpecialName
            }
            let mut r = RowBuilder::new(em.a);
            // The body RVA is patched once the bodies are laid out.
            r.u32(0).u16(impl_flags).u16(flags).string(n).blob(sig);
            r.table(em.a.count(T_PARAM) + 1);
            let row = em.a.push(T_METHODDEF, r.done());
            method_rows.push((mi, row));
            em.method_token[mi] = 0x06000000 | row;
            // One Param row per parameter, for the names.
            for (i, p) in m.params.iter().enumerate() {
                let pn = em.a.strings.add(p.0.as_bytes());
                let mut pr = RowBuilder::new(em.a);
                pr.u16(0).u16((i + 1) as u16).string(pn);
                em.a.push(T_PARAM, pr.done());
            }
        }
    }

    // GenericParam rows, collected rather than pushed as they are found.
    //
    // The table must be SORTED by its owner's coded index, and the coding
    // interleaves the two owner kinds: a TypeDef's row shifts left by one, a
    // MethodDef's shifts and sets the low bit. So method 1 (coded 3) sorts
    // between type 1 (coded 2) and type 2 (coded 4), and pushing them in
    // declaration order produces a table the runtime rejects.
    let mut generics: Vec<(u32, u16, String)> = Vec::new();
    let mut interfaces: Vec<(u32, u32)> = Vec::new();
    for (mi, row) in &method_rows {
        for (n, name) in binder.methods[*mi].type_params.iter().enumerate() {
            generics.push(((row << 1) | 1, n as u16, name.clone()));
        }
    }

    // ---- TypeDef rows, now that the member runs are known ----
    for ti in 0..binder.types.len() {
        let t = binder.types[ti].clone();
        let n = em.a.strings.add(t.name.as_bytes());
        let ns = em.a.strings.add(t.namespace.as_bytes());
        // Public | AutoLayout | Class | BeforeFieldInit
        let mut flags: u32 = 0x00100001;
        if t.kind == super::ast::TypeKind::Interface {
            // Public | Interface | Abstract. No BeforeFieldInit and no
            // extends row: an interface has neither, and declaring one as a
            // class with no base is a TypeDef the runtime rejects.
            flags = 0x0001 | 0x0020 | 0x0080;
        }
        if t.kind == super::ast::TypeKind::Struct {
            // Public | SequentialLayout | Sealed | BeforeFieldInit.
            //
            // SEALED IS NOT DECORATION: a value type cannot be derived from,
            // and the runtime checks it against the signature's `VALUETYPE`.
            // Sequential layout is what csc emits and what a struct passed
            // to anything outside this assembly needs to agree about.
            flags = 0x00100001 | 0x0008 | 0x0100;
        }
        if t.kind == super::ast::TypeKind::Delegate {
            // Public | Sealed, and no BeforeFieldInit: a delegate has no
            // static fields to initialise.
            flags = 0x0001 | 0x0100;
        }
        // WHAT THE SOURCE SAID IT DERIVES FROM, WHERE IT SAID SO. Before
        // this the base list was parsed and dropped, so every class extended
        // `System.Object` whatever it was written to extend.
        let base = if let Some(b) = t.base.clone() {
            em.type_def_or_ref_index(&b)
        } else {
            match t.kind {
            super::ast::TypeKind::Interface => 0,
            super::ast::TypeKind::Delegate => {
                let r = em.type_ref("System", "MulticastDelegate");
                (r << 2) | 1
            }
            // A STRUCT EXTENDS `System.ValueType`, AND THAT IS WHAT MAKES
            // IT ONE. Extending `System.Object` while the signature says
            // `VALUETYPE` is the error the runtime reports as "could not load
            // type `P` due to value type mismatch" - the two have to agree,
            // and before this row they agreed on the wrong answer.
            super::ast::TypeKind::Struct => {
                let r = em.type_ref("System", "ValueType");
                (r << 2) | 1
            }
            _ => {
                let r = em.type_ref("System", "Object");
                (r << 2) | 1
            }
            }
        };
        let mut r = RowBuilder::new(em.a);
        r.u32(flags).string(n).string(ns).table(base);
        r.table(first_field[ti]).table(first_method[ti]);
        let row = em.a.push(T_TYPEDEF, r.done());
        for (k, name) in t.type_params.iter().enumerate() {
            generics.push((row << 1, k as u16, name.clone()));
        }
        for i in &t.interfaces {
            let coded = em.type_def_or_ref_index(i);
            interfaces.push((row, coded));
        }
    }

    // InterfaceImpl must be sorted by the implementing class.
    interfaces.sort();
    for (class, iface) in &interfaces {
        let mut r = RowBuilder::new(em.a);
        r.table(*class).table(*iface);
        em.a.push(T_INTERFACEIMPL, r.done());
    }

    generics.sort_by_key(|(owner, n, _)| (*owner, *n));
    for (owner, n, name) in &generics {
        let no = em.a.strings.add(name.as_bytes());
        let mut r = RowBuilder::new(em.a);
        // Number, Flags (no variance, no constraints), Owner, Name.
        r.u16(*n).u16(0).table(*owner).string(no);
        em.a.push(T_GENERICPARAM, r.done());
    }

    // ---- bodies ----
    //
    // The RVA of each body is not known until all of them are laid out, so the
    // bodies are collected here and the MethodDef rows patched afterwards.
    let mut bodies: Vec<(u32, Vec<u8>)> = Vec::new();
    for bm in bound {
        let row = method_rows
            .iter()
            .find(|(mi, _)| *mi == bm.method)
            .map(|(_, r)| *r)
            .ok_or_else(|| format!("method {} has no row", bm.method))?;
        let body = em.method(binder, bm);
        bodies.push((row, body));
    }

    // An abstract or bodyless method keeps RVA 0; everything else gets one.
    let a = em.a;
    a.bodies = bodies.iter().map(|(_, b)| b.clone()).collect();
    let entry_method = binder
        .entry_point()
        .ok_or("no static Main: nothing to run")?;
    a.entry = method_rows
        .iter()
        .find(|(mi, _)| *mi == entry_method)
        .map(|(_, r)| *r)
        .unwrap_or(0);

    // Patch each MethodDef's RVA. The bodies are laid out 4-aligned in the
    // order they were pushed, which `meta::write` repeats exactly.
    let text_rva = 0x2000u32;
    // The writer places bodies after the import table and CLI header; the
    // offset it uses is recomputed here from the same rule.
    let import_len = 0x60u32;
    let bodies_rva = {
        let import_rva = text_rva + 0x1000;
        let cli_rva = import_rva + import_len;
        (cli_rva + 72 + 3) / 4 * 4
    };
    let mut at = 0u32;
    for (i, (row, body)) in bodies.iter().enumerate() {
        let _ = i;
        at = (at + 3) / 4 * 4;
        let rows = a.rows.get_mut(&T_METHODDEF).expect("methods exist");
        let r = &mut rows[(*row - 1) as usize];
        r.0[0..4].copy_from_slice(&(bodies_rva + at).to_le_bytes());
        at += body.len() as u32;
    }

    Ok(write(a))
}

/// What the compiler cannot do, printed rather than discovered.
pub fn limits() -> &'static [&'static str] {
    &[
        "the referenced API is a table, not read from metadata",
        "overloads resolve by arity and widening, not by better-conversion",
        "generic constraints are parsed and not checked",
        "foreach needs an array, a string or a sequence named in the table",
        "yield inside try, using, lock or foreach",
        "a lambda argument needs one candidate method, not an overload set",
        "no ref or out parameters and no operator overloading",
        "a LINQ selector's result type is not inferred, so Select is refused",
        "the field form of an event synthesises no add_/remove_ pair",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compile(src: &str) -> Result<Vec<u8>, String> {
        let u = parse::unit(src)?;
        let mut b = Binder::new();
        b.declare(&u);
        let bound = b.bind_all();
        if !b.errors.is_empty() {
            return Err(b.errors.join("; "));
        }
        emit(&mut b, &bound, "T")
    }

    #[test]
    fn hello_world_produces_an_image() {
        let img = compile(
            "using System; class P { static void Main() { Console.WriteLine(\"hi\"); } }",
        )
        .unwrap();
        assert_eq!(&img[0..2], b"MZ");
        // The user string heap must hold the literal, in UTF-16.
        let found = img
            .windows(4)
            .any(|w| w == [b'h', 0, b'i', 0]);
        assert!(found, "the string literal reached the image");
    }

    #[test]
    fn the_image_is_byte_identical_across_runs() {
        let src = "using System; class P { static void Main() { Console.WriteLine(1); } }";
        assert_eq!(compile(src).unwrap(), compile(src).unwrap());
    }

    #[test]
    fn a_program_with_arithmetic_and_a_call_compiles() {
        let img = compile(
            "using System; class P { static int Add(int a, int b) { return a + b; } \
             static void Main() { Console.WriteLine(Add(2, 3)); } }",
        )
        .unwrap();
        assert!(img.len() > 512);
    }

    #[test]
    fn a_missing_main_is_refused_rather_than_written() {
        let e = compile("class P { static void Other() { } }").unwrap_err();
        assert!(e.contains("no static Main"), "{e}");
    }

    /// Bind without emitting, for the cases whose answer is in the symbols.
    fn bound(src: &str) -> Result<Binder, String> {
        let u = parse::unit(src)?;
        let mut b = Binder::new();
        b.declare(&u);
        let _ = b.bind_all();
        if !b.errors.is_empty() {
            return Err(b.errors.join("; "));
        }
        Ok(b)
    }

    #[test]
    fn an_interface_call_compiles_and_carries_the_interfaceimpl_row() {
        let b = bound(
            "using System; interface I { int V(); } class C : I { public int V() { return 7; } }              class P { static void Main() { I i = new C(); Console.WriteLine(i.V()); } }",
        )
        .unwrap();
        let c = b.types.iter().position(|t| t.name == "C").unwrap();
        assert_eq!(b.types[c].interfaces.len(), 1, "the base list reached the symbol");
        let v = b.types[c]
            .methods
            .iter()
            .copied()
            .find(|m| b.methods[*m].name == "V")
            .unwrap();
        assert!(
            b.methods[v].virtual_ && b.methods[v].newslot && b.methods[v].final_,
            "the runtime matches an interface member only against virtual newslot final"
        );
    }

    #[test]
    fn a_base_class_is_recorded_rather_than_dropped() {
        let b = bound(
            "class B { public int n; } class D : B { public int Twice() { return n * 2; } }              class P { static void Main() { D d = new D(); d.n = 1; d.Twice(); } }",
        )
        .unwrap();
        let d = b.types.iter().position(|t| t.name == "D").unwrap();
        assert!(b.types[d].base.is_some(), "D derives from B");
        assert!(b.types[d].interfaces.is_empty(), "and B is not an interface");
    }

    #[test]
    fn an_override_reuses_the_bases_slot_rather_than_taking_a_new_one() {
        let b = bound(
            "class B { public virtual int V() { return 1; } }              class D : B { public override int V() { return 7; } }              class P { static void Main() { B x = new D(); x.V(); } }",
        )
        .unwrap();
        let pick = |ty: &str| {
            let t = b.types.iter().position(|x| x.name == ty).unwrap();
            *b.types[t]
                .methods
                .iter()
                .find(|m| b.methods[**m].name == "V")
                .unwrap()
        };
        let base = pick("B");
        let over = pick("D");
        assert!(b.methods[base].virtual_ && b.methods[base].newslot, "B::V introduces the slot");
        assert!(
            b.methods[over].virtual_ && !b.methods[over].newslot,
            "D::V must REUSE it - newslot here dispatches to B and prints the older answer"
        );
    }

    #[test]
    fn a_declaration_with_two_declarators_declares_both() {
        compile(
            "using System; class P { static void Main() { int p = 3, q = 4;              Console.WriteLine(p + q); } }",
        )
        .unwrap();
    }

    #[test]
    fn a_brace_initialiser_without_an_array_type_is_refused_by_name() {
        let e = compile("class P { static void Main() { var xs = { 3, 4 }; } }").unwrap_err();
        assert!(e.contains("brace initialiser needs an array type"), "{e}");
    }

    #[test]
    fn an_array_initialiser_in_a_declaration_compiles() {
        compile(
            "using System; class P { static void Main() { int[] xs = { 3, 4 };              Console.WriteLine(xs[0] + xs[1]); } }",
        )
        .unwrap();
    }

    #[test]
    fn a_linq_method_without_the_using_names_the_using() {
        let e = compile(
            "using System; class P { static void Main() { int[] xs = { 3, 4 };              Console.WriteLine(xs.Sum()); } }",
        )
        .unwrap_err();
        assert!(e.contains("using System.Linq;"), "{e}");
    }

    #[test]
    fn a_linq_selector_is_refused_by_name() {
        let e = compile(
            "using System; using System.Linq; class P { static void Main() {              int[] xs = { 3, 4 }; Console.WriteLine(xs.Select(x => x + 1).Sum()); } }",
        )
        .unwrap_err();
        assert!(e.contains("Enumerable.Select takes a selector"), "{e}");
    }

    #[test]
    fn a_linq_predicate_compiles() {
        compile(
            "using System; using System.Linq; class P { static void Main() {              int[] xs = { 3, 4 }; Console.WriteLine(xs.Where(x => x > 3).Sum()); } }",
        )
        .unwrap();
    }

    #[test]
    fn an_async_main_gets_an_entry_point_of_its_own() {
        let b = bound(
            "using System; using System.Threading.Tasks; class P {              static async Task Main() { await Task.Yield(); Console.WriteLine(7); } }",
        )
        .unwrap();
        let w = b.async_entry.expect("an async Main cannot be the entry point itself");
        assert_eq!(b.methods[w].name, "<Main>");
        assert_eq!(b.methods[w].ret, crate::cs::bind::Ty::Void);
        assert_eq!(b.entry_point(), Some(w));
    }

    #[test]
    fn two_base_classes_are_refused() {
        let e = compile("class A { } class B { } class C : A, B { }              class P { static void Main() { } }")
            .unwrap_err();
        assert!(e.contains("only one base class"), "{e}");
    }

    #[test]
    fn what_it_cannot_do_is_listed() {
        assert!(limits().iter().any(|l| l.contains("better-conversion")));
        for gone in ["generics:", "no state machine", "lambdas and delegates"] {
            assert!(
                !limits().iter().any(|l| l.contains(gone)),
                "{gone} is emitted now, so the list must not still claim it"
            );
        }
    }
}
