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
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" => {
                i += 1;
                out = Some(PathBuf::from(
                    args.get(i).ok_or("-o needs a path")?.clone(),
                ));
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
        let u = parse::unit(&text).map_err(|e| format!("{}: {e}", s.display()))?;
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
            let sig = em.a.blobs.add_blob(&method_sig(!m.static_, &ret, &ps));
            let mut flags = 0x0006u16; // public
            if m.static_ {
                flags |= 0x0010;
            }
            if m.body.is_none() {
                flags |= 0x0400; // abstract
            }
            let mut impl_flags = 0u16; // IL, managed
            if m.body.is_none() {
                impl_flags = 0;
            }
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

    // ---- TypeDef rows, now that the member runs are known ----
    for ti in 0..binder.types.len() {
        let t = binder.types[ti].clone();
        let n = em.a.strings.add(t.name.as_bytes());
        let ns = em.a.strings.add(t.namespace.as_bytes());
        // Public | AutoLayout | Class | BeforeFieldInit
        let flags: u32 = 0x00100001;
        let base = match t.kind {
            super::ast::TypeKind::Interface => 0,
            _ => {
                let r = em.type_ref("System", "Object");
                (r << 2) | 1
            }
        };
        let mut r = RowBuilder::new(em.a);
        r.u32(flags).string(n).string(ns).table(base);
        r.table(first_field[ti]).table(first_method[ti]);
        em.a.push(T_TYPEDEF, r.done());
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
        "generics: parsed, refused by name",
        "async and iterators: no state machine",
        "try, switch, foreach, using, lock: parsed, not emitted",
        "lambdas and delegates: parsed, not emitted",
        "the preprocessor is skipped, not evaluated",
        "the referenced API is a table, not read from metadata",
        "overloads resolve by arity and widening, not by better-conversion",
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

    #[test]
    fn what_it_cannot_do_is_listed() {
        assert!(limits().iter().any(|l| l.contains("generics")));
    }
}
