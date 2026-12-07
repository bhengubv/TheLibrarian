//! §3b: the assembler, the linker and the host.
//!
//! The chain from the processor backwards. Two of these read what this binary
//! declares about itself - which is how the register marks them, `read` and
//! not `measured`, because no command on this host can ask them any other
//! way.

use super::*;
use crate::linker::Done;

/// THE ASSEMBLER IS NOT OURS: `-c` spawns `as`, and on Windows - the host this
/// tree is developed and built on - there is none, so our compiler stops at
/// assembly text and every suite that needs an object runs in a distro.
#[test]
fn g_40_an_object_is_produced_without_somebody_elses_assembler() {
    let d = scratch("g40");
    let c = put(&d, "one.c", "int f(int a) { return a + 1; }\n");
    let o = d.join("one.o");
    let args: Vec<String> = vec![
        "-c".into(),
        "-o".into(),
        o.display().to_string(),
        "--assembler".into(),
        d.join("nothing-at-this-path").display().to_string(),
        c,
    ];
    let r = crate::cc::driver::run(&args);
    let wrote = o.exists();
    // A FILE EXISTING IS NOT AN OBJECT. The assembly text would satisfy
    // `exists`, and so would an empty file, so the first bytes are read and
    // the header is asked what it is.
    let bytes = std::fs::read(&o).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        r.is_ok() && wrote,
        "G-40: with no external assembler there is no object - {}. crate::coff and \
crate::elf write containers here, and the step from our assembly text to their bytes is the \
one nobody has written",
        first_line(&r.err().unwrap_or_else(|| "it reported success and wrote nothing".into()))
    );
    assert!(
        bytes.len() > 64 && bytes[..4] == *b"\x7fELF",
        "G-40: {} bytes and they do not begin with the ELF magic",
        bytes.len()
    );
    assert_eq!(
        u16::from_le_bytes([bytes[16], bytes[17]]),
        1,
        "G-40: the object has to say ET_REL. An executable would be a different file to \
the linker, and crate::elf already writes those"
    );
    assert_eq!(
        u16::from_le_bytes([bytes[18], bytes[19]]),
        0x3e,
        "G-40: and x86-64, which is the only machine this emits for"
    );
}

/// `-shared`, `-l<name>` AND `-pie`, ALL THREE DONE BY OUR OWN LINKER.
///
/// `tools/gaps.sh` is where this row is measured end to end, because the
/// claims are "gcc links against it", "the loader loads it" and "the image
/// loads somewhere else every run", and none of those is a question about
/// bytes. It needs a NATIVE build to ask them, because the driver's host fork
/// sends an ELF link to the toolchain off Linux - the boundary G-42's row
/// records at length - so from a Windows process the thing answering "does
/// our linker do this" would be gcc.
///
/// WHAT CAN STILL BE ASKED HERE IS THE ONE ELF LINK THAT OPENS NO PLATFORM
/// FILE. A shared object has no startup objects and no libc: `-shared` skips
/// `crt1.o`, `crti.o`, `crtbegin*.o`, `crtend*.o`, `crtn.o`, `libc.a`,
/// `libm.a` and both halves of libgcc, so `crate::elf::link_as` can be handed
/// an object this compiler produced and the bytes read back on any host. So
/// that is what this does, and it reads the table THE WAY THE LOADER WOULD -
/// the `.dynamic` found through the program header, the tags walked, and each
/// published name looked up through the hash table with the hash function
/// written out again from the ELF specification rather than called out of
/// `crate::elf`, which would be the table checking itself.
///
/// AND THE CONTROL, which is the half that matters: an object holding an
/// absolute address has to be REFUSED. A library whose code carries a fixed
/// address cannot be loaded anywhere but one place, and a linker that wrote
/// one anyway would satisfy every question above and produce a file that
/// fails at load time in somebody else's program.
#[test]
fn g_41_shared_and_pie_and_dash_l() {
    let d = scratch("g41");

    // The hash function from the ELF specification, written out here so the
    // table is checked against the standard and not against itself.
    fn spec_hash(name: &[u8]) -> u32 {
        let mut h: u32 = 0;
        for &c in name {
            h = (h << 4).wrapping_add(u32::from(c));
            let g = h & 0xf000_0000;
            if g != 0 {
                h ^= g >> 24;
            }
            h &= !g;
        }
        h
    }

    let src = put(
        &d,
        "lib41.c",
        "static int base(void) { return 4; }\n\
         static const char tag[] = \"librarian\";\n\
         int three(void) { return base() - 1; }\n\
         const char *tagof(void) { return tag; }\n\
         int twice(int n) { return n + n; }\n",
    );
    let obj = d.join("lib41.o");
    let compiled = crate::cc::driver::run(&[
        "-c".into(),
        "-o".into(),
        obj.display().to_string(),
        src,
    ]);
    if let Err(e) = &compiled {
        // The assembler is G-40's row, not this one.
        assert!(
            e.contains("could not run"),
            "G-41: the library source did not compile: {}",
            first_line(e)
        );
        let _ = std::fs::remove_dir_all(&d);
        return;
    }

    let so = d.join("lib41.so");
    let linked = crate::elf::link_as(
        &[obj.clone()],
        &so,
        false,
        crate::elf::Output::Shared {
            soname: "lib41.so".into(),
        },
    );
    assert!(
        linked.is_ok(),
        "G-41: -shared did not write a shared object: {}",
        first_line(&linked.clone().err().unwrap_or_default())
    );
    let b = std::fs::read(&so).unwrap_or_default();
    assert!(b.len() > 64 && b[..4] == *b"\x7fELF", "G-41: {} bytes, and not an ELF", b.len());
    let rd16 = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
    let rd64 = |at: usize| u64::from_le_bytes(b[at..at + 8].try_into().unwrap());
    assert_eq!(
        rd16(16),
        3,
        "G-41: a shared object has to say ET_DYN. ET_EXEC is a file the loader will not \
map anywhere but its own address"
    );

    // THE `.dynamic` IS FOUND THE WAY THE LOADER FINDS IT: through PT_DYNAMIC
    // in the program header, not through the section table, which a stripped
    // library need not carry at all.
    let (phoff, phentsize, phnum) = (rd64(32) as usize, rd16(54) as usize, rd16(56) as usize);
    let mut dynamic: Option<(usize, usize)> = None;
    for k in 0..phnum {
        let p = phoff + k * phentsize;
        if u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) == 2 {
            dynamic = Some((rd64(p + 8) as usize, rd64(p + 32) as usize));
        }
    }
    let (dyn_off, dyn_len) = dynamic.expect(
        "G-41: no PT_DYNAMIC, so the loader is never told the library has a dynamic \
section at all and the tables below it might as well not be there",
    );

    // The file offset of a vaddr, read off the loadable segments rather than
    // assumed, because the two are not the same number here.
    let at_vaddr = |v: u64| -> Option<usize> {
        (0..phnum).find_map(|k| {
            let p = phoff + k * phentsize;
            if u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) != 1 {
                return None;
            }
            let (off, va, fsz) = (rd64(p + 8), rd64(p + 16), rd64(p + 32));
            (v >= va && v < va + fsz).then(|| (off + (v - va)) as usize)
        })
    };

    let mut tags: Vec<(i64, u64)> = Vec::new();
    for k in 0..dyn_len / 16 {
        let p = dyn_off + k * 16;
        tags.push((i64::from_le_bytes(b[p..p + 8].try_into().unwrap()), rd64(p + 8)));
    }
    let tag = |t: i64| tags.iter().find(|(k, _)| *k == t).map(|(_, v)| *v);
    for (t, what) in [
        (4i64, "HASH, and without it no name in the library can be looked up"),
        (6, "SYMTAB, so there are no symbols"),
        (5, "STRTAB, so the symbols have no names"),
        (10, "STRSZ"),
        (11, "SYMENT"),
        (14, "SONAME, so nothing that links against it can record what to load"),
    ] {
        assert!(tag(t).is_some(), "G-41: the dynamic section carries no DT_{what}");
    }
    assert_eq!(
        tags.last().map(|(k, _)| *k),
        Some(0),
        "G-41: the dynamic section does not end in DT_NULL, so the loader reads past it"
    );

    let strtab = at_vaddr(tag(5).unwrap()).expect("G-41: DT_STRTAB is not in a loaded segment");
    let symtab = at_vaddr(tag(6).unwrap()).expect("G-41: DT_SYMTAB is not in a loaded segment");
    let hash = at_vaddr(tag(4).unwrap()).expect("G-41: DT_HASH is not in a loaded segment");
    let syment = tag(11).unwrap() as usize;
    let name_of = |off: usize| {
        let s = strtab + off;
        let end = b[s..].iter().position(|&c| c == 0).unwrap_or(0) + s;
        String::from_utf8_lossy(&b[s..end]).into_owned()
    };
    assert_eq!(
        name_of(tag(14).unwrap() as usize),
        "lib41.so",
        "G-41: the SONAME is not the name the library was asked to publish itself under"
    );

    let rd32 = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let nbucket = rd32(hash) as usize;
    let nchain = rd32(hash + 4) as usize;
    assert!(
        nbucket > 0 && nchain > 1,
        "G-41: a hash table of {nbucket} bucket(s) over {nchain} chain slot(s) cannot \
resolve anything"
    );
    // THE LOOKUP, done as the loader does it: hash the name, take the bucket,
    // walk the chain, stop at STN_UNDEF.
    let lookup = |want: &str| -> Option<(u64, u8)> {
        let mut i = rd32(hash + 8 + (spec_hash(want.as_bytes()) as usize % nbucket) * 4) as usize;
        while i != 0 {
            let e = symtab + i * syment;
            if name_of(rd32(e) as usize) == want {
                return Some((rd64(e + 8), b[e + 4] & 0xf));
            }
            i = rd32(hash + 8 + nbucket * 4 + i * 4) as usize;
        }
        None
    };
    for want in ["three", "tagof", "twice"] {
        let found = lookup(want);
        assert!(
            found.is_some(),
            "G-41: `{want}` is not findable through the library's own hash table, which \
is the only way the loader looks"
        );
        let (value, kind) = found.unwrap();
        assert!(value != 0, "G-41: `{want}` resolves to address zero");
        assert_eq!(kind, 2, "G-41: `{want}` is published but not as STT_FUNC");
    }
    assert!(
        lookup("base").is_none() && lookup("tag").is_none(),
        "G-41: a `static` name is published, so two libraries built from two files that \
each have a `base` would collide"
    );

    // ---- THE CONTROL. A library holding a fixed address cannot be loaded
    // anywhere, and has to be refused rather than written.
    let bad = put(
        &d,
        "abs41.c",
        "int seven = 7;\nint *p = &seven;\nint *q(void) { return p; }\n",
    );
    let bobj = d.join("abs41.o");
    let ok = crate::cc::driver::run(&[
        "-c".into(),
        "-o".into(),
        bobj.display().to_string(),
        bad,
    ])
    .is_ok();
    if ok {
        let r = crate::elf::link_as(
            &[bobj],
            &d.join("abs41.so"),
            false,
            crate::elf::Output::Shared {
                soname: "abs41.so".into(),
            },
        );
        let msg = r.clone().err().unwrap_or_default();
        assert!(
            r.is_err() && msg.contains("absolute address"),
            "G-41: a library whose data holds a fixed address was written instead of \
refused - {}",
            if r.is_err() { first_line(&msg) } else { "it succeeded".into() }
        );
    }

    // ---- AND THE FLAGS REACH THE DRIVER. What each of them then DOES is
    // measured natively by the suite; what is checked here is that none of
    // them is an unknown option any more, and that a library name nothing
    // provides is refused by its own name before any linker is reached.
    let mut wrong = Vec::new();
    for flag in ["-shared", "-pie", "-no-pie", "-L."] {
        let src2 = put(&d, "p41.c", "int main(void) { return 0; }\n");
        if let Err(e) = crate::cc::driver::run(&[
            flag.to_string(),
            "-o".into(),
            d.join("p41").display().to_string(),
            src2,
        ]) {
            if e.contains("unknown option") {
                wrong.push(format!("{flag}: {}", first_line(&e)));
            }
        }
    }
    let src3 = put(&d, "p41b.c", "int main(void) { return 0; }\n");
    let miss = crate::cc::driver::run(&[
        "-lnosuchlibraryanywhere".into(),
        "-o".into(),
        d.join("p41b").display().to_string(),
        src3,
    ]);
    let mmsg = miss.clone().err().unwrap_or_default();
    if miss.is_ok() || !mmsg.contains("nosuchlibraryanywhere") {
        wrong.push(format!(
            "-l: a name nothing provides was answered with `{}`",
            if miss.is_ok() { "success".into() } else { first_line(&mmsg) }
        ));
    }
    let _ = std::fs::remove_dir_all(&d);
    assert!(wrong.is_empty(), "G-41: {}", wrong.join("; "));
}

/// AN IMPORT DIRECTORY, so a program that calls into a DLL links on Windows.
///
/// This builds the two files a link needs and checks the image it produced:
/// an object that calls a name nothing defines, and a short-import member
/// saying which DLL that name lives in. It cannot RUN what it builds on an
/// ELF host, and `tools/gaps.sh` does exactly that where the host allows it;
/// what is in process here is the directory itself, and the CONTROL - the
/// same object with no library, which has to fail, or a linker that resolved
/// undefined names to zero would satisfy every question about a directory.
#[test]
fn g_42_a_program_that_calls_into_a_dll_gets_an_import_directory() {
    use crate::coff::{flags, reloc, MACHINE_AMD64, SECTION_HEADER_SIZE};
    let d = scratch("g42");

    // A short-import member: twenty bytes and two NUL-terminated strings.
    let mut strings = b"WriteFile\0KERNEL32.dll\0".to_vec();
    let mut member = Vec::new();
    member.extend(0u16.to_le_bytes()); // Sig1, the zero
    member.extend(0xffffu16.to_le_bytes()); // Sig2, the marker
    member.extend(0u16.to_le_bytes()); // version
    member.extend(MACHINE_AMD64.to_le_bytes());
    member.extend(0u32.to_le_bytes()); // timestamp
    member.extend((strings.len() as u32).to_le_bytes());
    member.extend(1632u16.to_le_bytes()); // the hint kernel32.lib records
    member.extend(4u16.to_le_bytes()); // code, by name
    member.append(&mut strings);
    let mut lib = b"!<arch>\n".to_vec();
    let mut hdr = vec![b' '; 60];
    hdr[..13].copy_from_slice(b"KERNEL32.dll/");
    for (at, v) in [(16, "0"), (28, "0"), (34, "0"), (40, "0")] {
        hdr[at..at + v.len()].copy_from_slice(v.as_bytes());
    }
    let size = member.len().to_string();
    hdr[48..48 + size.len()].copy_from_slice(size.as_bytes());
    hdr[58] = b'`';
    hdr[59] = b'\n';
    lib.extend(hdr);
    lib.extend(&member);
    if member.len() % 2 == 1 {
        lib.push(b'\n');
    }

    // An object whose `.text` calls `WriteFile` and defines `main`.
    let code: [u8; 7] = [0xe8, 0, 0, 0, 0, 0xc3, 0x90];
    let mut strtab: Vec<u8> = vec![0, 0, 0, 0];
    let call_off = strtab.len();
    strtab.extend(b"WriteFile\0");
    let n = strtab.len() as u32;
    strtab[0..4].copy_from_slice(&n.to_le_bytes());
    let data_at = 20 + SECTION_HEADER_SIZE;
    let rel_at = data_at + code.len();
    let sym_at = rel_at + 10;
    let mut obj = Vec::new();
    obj.extend(MACHINE_AMD64.to_le_bytes());
    obj.extend(1u16.to_le_bytes());
    obj.extend(0u32.to_le_bytes());
    obj.extend((sym_at as u32).to_le_bytes());
    obj.extend(2u32.to_le_bytes());
    obj.extend(0u16.to_le_bytes());
    obj.extend(0u16.to_le_bytes());
    let mut sname = [0u8; 8];
    sname[..5].copy_from_slice(b".text");
    obj.extend(sname);
    obj.extend(0u32.to_le_bytes()); // virtual size
    obj.extend(0u32.to_le_bytes()); // virtual address
    obj.extend((code.len() as u32).to_le_bytes());
    obj.extend((data_at as u32).to_le_bytes());
    obj.extend((rel_at as u32).to_le_bytes());
    obj.extend(0u32.to_le_bytes());
    obj.extend(1u16.to_le_bytes());
    obj.extend(0u16.to_le_bytes());
    obj.extend((flags::CODE | flags::MEM_EXECUTE | flags::MEM_READ).to_le_bytes());
    obj.extend(code);
    obj.extend(1u32.to_le_bytes()); // the displacement of the call
    obj.extend(1u32.to_le_bytes()); // names symbol 1
    obj.extend(reloc::REL32.to_le_bytes());
    let mut m = [0u8; 8];
    m[..4].copy_from_slice(b"main");
    obj.extend(m);
    obj.extend(0u32.to_le_bytes());
    obj.extend(1i16.to_le_bytes());
    obj.extend(0x20u16.to_le_bytes());
    obj.push(2);
    obj.push(0);
    let mut u = [0u8; 8];
    let r = format!("/{call_off}");
    u[..r.len()].copy_from_slice(r.as_bytes());
    obj.extend(u);
    obj.extend(0u32.to_le_bytes());
    obj.extend(0i16.to_le_bytes()); // undefined
    obj.extend(0x20u16.to_le_bytes());
    obj.push(2);
    obj.push(0);
    obj.extend(strtab);

    let op = d.join("one.obj");
    let lp = d.join("kernel32.lib");
    let xp = d.join("one.exe");
    std::fs::write(&op, &obj).expect("the object");
    std::fs::write(&lp, &lib).expect("the library");

    // THE CONTROL.
    let control = crate::coff::link(&[op.clone()], &xp, "main");
    // And the link that has the library.
    let linked = crate::coff::link(&[op.clone(), lp.clone()], &xp, "main");
    let image = std::fs::read(&xp).unwrap_or_default();
    // Which linker the driver uses on a PE host, read rather than assumed.
    let windows_is_ours = {
        use crate::linker::Linker;
        crate::linker::PeLinker.protocol() == "system"
    };
    let _ = std::fs::remove_dir_all(&d);

    let e = control.expect_err("G-42: an object calling a name in no file on the line linked");
    assert!(
        e.contains("import library"),
        "G-42: the refusal does not say a library is what is missing: {e}"
    );
    linked.expect("G-42: the same object with the library would not link");
    assert!(windows_is_ours, "G-42: PeLinker is not on the system protocol");
    assert!(image.len() > 0x200, "G-42: the image is {} bytes", image.len());
    let sections = u16::from_le_bytes([image[0x86], image[0x87]]);
    assert_eq!(sections, 3, "G-42: `.idata` is not a section of the image");
    // The data directories begin 112 bytes into the optional header, which
    // starts after the DOS header, the signature and the COFF header.
    let dirs = 0x98 + 112;
    let read = |i: usize| {
        (
            u32::from_le_bytes(image[dirs + 8 * i..dirs + 8 * i + 4].try_into().expect("4")),
            u32::from_le_bytes(
                image[dirs + 8 * i + 4..dirs + 8 * i + 8].try_into().expect("4"),
            ),
        )
    };
    let (import_rva, import_len) = read(1);
    let (iat_rva, iat_len) = read(12);
    assert_eq!(
        (import_len, iat_len),
        (40, 16),
        "G-42: one DLL and one name want a 40-byte directory and a 16-byte table"
    );
    assert!(
        import_rva != 0 && iat_rva > import_rva,
        "G-42: directory 1 is at {import_rva:#x} and 12 at {iat_rva:#x}"
    );
}

/// MACH-O, AND THE TEST ASKS FOR AN OBJECT RATHER THAN FOR A ROW IN A TABLE.
///
/// What this asked until 2026-12-06 was whether any entry in
/// `crate::linker::PROTOCOLS` MENTIONED a Mach-O. That is the criterion a
/// wrong answer satisfies: adding the entry is one line and says nothing
/// about whether a byte of the format can be written, so the test would have
/// gone green over a writer that emitted ELF.
///
/// Now it compiles one and reads the header out of the bytes - the magic, the
/// cputype and the filetype, against the format own numbers rather than
/// through `crate::macho`, so that the writer is not its own judge. And it
/// builds THE SAME SOURCE for Linux, because the check that matters is that
/// the target chose the format: an object that is ELF both times passes
/// everything else here.
#[test]
fn g_43_a_protocol_ends_in_a_mach_o() {
    let found = crate::linker::PROTOCOLS.iter().any(|p| p.name == "mach");
    assert!(
        found,
        "G-43: no protocol in the chain ends in a Mach-O, so none of the five languages that \
reach machine code can be built for an Apple platform - and Swift is one of the five"
    );
    let d = scratch("g43");
    let c = put(&d, "one.c", "int f(int a) { return a + 1; }\n");
    let build = |target: &str, out: &str| -> Result<Vec<u8>, String> {
        let o = d.join(out);
        let args: Vec<String> = vec![
            format!("--target={target}"),
            "-c".into(),
            "-o".into(),
            o.display().to_string(),
            c.clone(),
        ];
        crate::cc::driver::run(&args)?;
        std::fs::read(&o).map_err(|e| e.to_string())
    };
    let mach = build("x86_64-apple-darwin", "one.macho");
    let elf = build("x86_64-unknown-linux-gnu", "one.o");
    let _ = std::fs::remove_dir_all(&d);
    let mach = mach.unwrap_or_else(|e| panic!("G-43: the Darwin target refused: {e}"));
    let elf = elf.unwrap_or_else(|e| panic!("G-43: the Linux target refused: {e}"));
    assert_eq!(
        &mach[0..4],
        &[0xcf, 0xfa, 0xed, 0xfe],
        "G-43: the object does not begin with a 64-bit Mach-O magic"
    );
    assert_eq!(
        u32::from_le_bytes(mach[4..8].try_into().expect("4")),
        0x0100_0007,
        "G-43: the header does not say x86-64"
    );
    assert_eq!(
        u32::from_le_bytes(mach[12..16].try_into().expect("4")),
        1,
        "G-43: the header does not say MH_OBJECT"
    );
    assert!(
        mach.windows(2).any(|w| w == b"_f"),
        "G-43: the object carries no symbol named _f, so no leading underscore was added"
    );
    assert_eq!(
        &elf[0..4],
        b"\x7fELF",
        "G-43: the Linux route did not write an ELF either, so --target changes nothing"
    );
}

/// NO DEPENDENCY OUTPUT, so this compiler cannot be dropped into a Make or
/// Ninja build that asks it what a unit reads - although `-H` answers the same
/// question in another format.
#[test]
fn g_44_the_compiler_can_be_asked_what_a_unit_reads_in_makes_format() {
    let d = scratch("g44");
    let c = put(&d, "one.c", "int main(void) { return 0; }\n");
    let r = crate::cc::driver::run(&["-MM".to_string(), c]);
    let _ = std::fs::remove_dir_all(&d);
    assert!(
        r.is_ok(),
        "G-44: {} - and -MD is the same answer",
        first_line(&r.unwrap_err())
    );
}

/// A PROGRAM FROM TWO TRANSLATION UNITS. CLOSED 2026-12-04, and what cargo can
/// ask here is the first half of it: that the two sources are ACCEPTED and the
/// run gets as far as the LINK. Both routes linking and the programs RUNNING is
/// asked by `tools/gaps.sh` in the distro - not for want of an assembler, which
/// has been ours since 2026-12-05, but because an ELF link needs the platform's
/// own startup files and on this host they are across the WSL boundary.
#[test]
fn g_57_a_program_is_built_from_two_translation_units() {
    let d = scratch("g57");
    let a = put(&d, "a.c", "int helper(void) { return 3 + 4; }\n");
    let b = put(
        &d,
        "b.c",
        "int helper(void);\nint main(void) { return helper() == 7 ? 0 : 1; }\n",
    );
    let out = d.join("program");
    let args: Vec<String> = vec!["-o".into(), out.display().to_string(), a, b];
    let r = crate::cc::driver::run(&args);
    let _ = std::fs::remove_dir_all(&d);
    let e = match r {
        Ok(()) => return,
        Err(e) => e,
    };
    assert!(
        !e.contains("could not run"),
        "G-57 UNASKED here: the two sources were accepted and both were assembled by \
crate::asm; what cannot run on this host is the LINKER: {}",
        first_line(&e)
    );
    panic!(
        "G-57: {} - and two objects handed to one command are refused the same way, so \
neither route a Makefile uses exists",
        first_line(&e)
    );
}
