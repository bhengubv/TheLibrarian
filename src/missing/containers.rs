//! §3c: the four containers.
//!
//! The class file, the Ark record, the `.pyc` and the Go object. Three of the
//! four are written by this tree with no tool at all, so the bytes can be read
//! here.

use super::*;

/// BOTH ATTRIBUTES ARE ASKED FOR, AND ON THE PROGRAM EACH ONE IS ABOUT.
///
/// THE FIRST VERSION OF THIS TEST ASKED FOR BOTH ON ONE STRAIGHT-LINE
/// PROGRAM, AND THAT IS A QUESTION NO CORRECT COMPILER ANSWERS YES TO. A
/// `StackMapTable` describes the instructions two paths can reach; the demo
/// has no branch, so it has no such instruction, and JVMS 4.7.4 says the
/// attribute may then be absent. javac leaves it out of that method too.
/// Keeping the question would have held the row open on a table that must not
/// exist - a false FAIL, which is the same lie as a false PASS and costs more,
/// because it is paid by whoever tries to close the row next.
///
/// SO THE BRANCHING PROGRAM IS ASKED FOR THE FRAMES and the demo is asked for
/// the lines, and the VERSION is asked of both: at 49 a JVM runs the
/// inference verifier and a wrong map loads anyway, so the version is what
/// makes the frames mean anything.
#[test]
fn g_45_the_class_file_carries_a_stack_map_table_and_a_line_table() {
    let mut missing = Vec::new();
    let look = |src: &str| {
        let program = crate::java::compile(src).expect("the program compiles");
        let (class, pool) = crate::jvm::encode(&program).expect("the program encodes");
        let frames = class.methods[0]
            .code
            .as_ref()
            .map(|c| c.frames.len())
            .unwrap_or(0);
        let lines = class.methods[0]
            .code
            .as_ref()
            .map(|c| c.lines.clone())
            .unwrap_or_default();
        let bytes = class.write_with(pool);
        let major = u16::from_be_bytes([bytes[6], bytes[7]]);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        (major, text, frames, lines)
    };

    // The demo: three lines, one statement, no branch. The LINES row.
    let (major, text, _, lines) = look(&crate::java::demo("T"));
    if major < 50 {
        missing.push(format!("major version {major}, pinned below 50"));
    }
    if !text.contains("LineNumberTable") {
        missing.push("no LineNumberTable, so a stack trace has no line".into());
    }
    // AND THE LINE IS THE RIGHT ONE. An attribute present but invented sends
    // a reader to the wrong statement with a real one's authority, so the
    // number is checked and not just the name: `demo` puts its `println` on
    // line 3.
    if lines != vec![(0u16, 3u16)] {
        missing.push(format!(
            "the line table reads {lines:?} and the demo's one statement is on line 3 at offset 0"
        ));
    }

    // A branch, which is what a frame is about. The FRAMES row.
    let branching = "public class T {
    public static void main(String[] args) {
        int n = 0;
        if (3 < 4) {
            n = 7;
        }
        System.out.println(\"librarian \" + n);
    }
}
";
    let (major, text, frames, lines) = look(branching);
    if major < 50 {
        missing.push(format!("major version {major} on the branching program"));
    }
    if !text.contains("StackMapTable") {
        missing.push("no StackMapTable on a program that branches".into());
    }
    if frames == 0 {
        missing.push("the branching program carries no frame".into());
    }
    // FOUR STATEMENTS, FOUR LINES, and they go up: a table whose offsets or
    // whose lines ran backwards would load and misreport.
    if lines.len() < 4 {
        missing.push(format!("{} line(s) for four statements", lines.len()));
    }
    if lines.windows(2).any(|w| w[0].0 >= w[1].0 || w[0].1 >= w[1].1) {
        missing.push(format!("the line table is not in order: {lines:?}"));
    }

    assert!(missing.is_empty(), "G-45: {}", missing.join("; "));
}

/// AN ARK RECORD HOLDS A FIELD - CLOSED, and the Ark virtual machine is the
/// judge of it.
///
/// `class R { v: number = 7 }` is read by the front end, the stack form
/// carries `DefineClass`, `NewObjectInto` and `LoadFieldOf`, and the encoder
/// writes the class over a literal array with a CONSTRUCTOR NOTHING IN THE
/// SOURCE WROTE - the method that stores each field's constant into `this`.
///
/// WHAT THIS TEST CAN AND CANNOT DO, said plainly rather than implied. The
/// measurement that closes the row is in `tools/gaps.sh`: there the programme
/// RUNS on the Ark host at `~/arkhost` and prints `librarian 7`, `ark_disasm`
/// reads our container back, and the constructor is compared instruction for
/// instruction against the one `es2abc` writes for the same five lines. All
/// three of those live inside the distro - the SDK that matches our bytecode
/// version is the Linux one at `/opt/ohos-sdk/unpacked`, and the Ark host is
/// linked against its libraries - so they are not reachable from a cargo test
/// on the Windows side. WHAT IS ASKED HERE IS THE BYTES, which can be read
/// anywhere: the version, the two methods, the one literal array, and the
/// constructor's own opcodes.
///
/// THE VERSION IS PART OF THIS ROW, because getting it wrong looks exactly
/// like getting the class wrong. There are two unpacked SDKs on this machine:
/// the Linux one writes and reads 24.0.0.0, which is what `crate::abc`
/// measured, and the older Windows one under `C:/Development/toolchains`
/// refuses a 24 file outright. A reader reached in that order calls a correct
/// file broken.
#[test]
fn g_46_an_ark_record_holds_a_field() {
    let src = "class R {\n    v: number = 7;\n}\nlet r: R = new R();\nprint(\"librarian \" + r.v);\n";
    let mut missing: Vec<String> = Vec::new();
    let program = match crate::arkts::compile(src) {
        Ok(p) => p,
        Err(e) => panic!("G-46: the front end refuses the class: {}", first_line(&e)),
    };
    let file = match crate::arkbc::file(&program) {
        Ok(f) => f,
        Err(e) => panic!("G-46: the encoder refuses the class: {}", first_line(&e)),
    };
    let bytes = match file.write() {
        Ok(b) => b,
        Err(e) => panic!("G-46: the container refuses the class: {}", first_line(&e)),
    };
    if bytes.get(12..16) != Some(&crate::abc::VERSION_24[..]) {
        missing.push(format!(
            "the version at offset 12 is {:?} and the SDK that runs our files writes {:?}",
            bytes.get(12..16),
            crate::abc::VERSION_24
        ));
    }
    if file.literal_arrays.len() != 1 {
        missing.push(format!(
            "{} literal array(s) where a class with one field needs the one es2abc writes",
            file.literal_arrays.len()
        ));
    }
    let names: Vec<String> = file
        .records
        .iter()
        .flat_map(|r| r.methods.iter().map(|m| m.name.clone()))
        .collect();
    if !names.iter().any(|n| n.contains("#~R=#R")) {
        missing.push(format!(
            "no constructor among the methods {names:?} - a field's value has to be stored by one"
        ));
    }
    if !names.iter().any(|n| n == "func_main_0") {
        missing.push(format!("no entry point among the methods {names:?}"));
    }
    // THE CONSTRUCTOR'S OWN OPCODES, which are this row in one method:
    // `ldai 7`, a store of `v` into the third argument, and a return of it.
    // The STRING ID IS LEFT OUT OF THE COMPARISON and nothing else is: it is
    // a position in this file's own region index, so a test that pinned it
    // would fail the day a string is added ahead of it, which says nothing
    // about the row.
    let ctor = file
        .records
        .iter()
        .flat_map(|r| r.methods.iter())
        .find(|m| m.name.contains("#~R=#R"));
    if let Some(m) = ctor {
        let shape: Vec<(usize, u8)> = vec![
            (0, crate::arkbc::op::LDAI),
            (1, 7),
            (2, 0),
            (3, 0),
            (4, 0),
            (5, crate::arkbc::op::STOBJBYNAME),
            (6, 0),
            (9, 2),
            (10, crate::arkbc::op::LDA),
            (11, 2),
            (12, crate::arkbc::op::RETURN),
        ];
        if m.code.len() != 13 {
            missing.push(format!(
                "the constructor is {} byte(s) where the measured shape is 13: {:02x?}",
                m.code.len(),
                m.code
            ));
        } else if let Some((at, want)) = shape.iter().find(|(at, want)| m.code[*at] != *want).copied()
        {
            missing.push(format!(
                "byte {at} of the constructor is {:#04x} and the measured shape has {want:#04x}",
                m.code[at]
            ));
        }
    }
    assert!(missing.is_empty(), "G-46: {}", missing.join("; "));
}

/// A `.pyc` CAN BE ASKED FOR A VERSION OTHER THAN THE HOST'S - CLOSED.
///
/// `--python 3.10` writes the 3.8-to-3.10 code-object layout, 3.10's magic
/// number and 3.10's opcodes, and CPython 3.10.11 runs the result.
///
/// WHAT THIS TEST CAN AND CANNOT DO. The run is the measurement, and it needs
/// a 3.10 interpreter: `tools/gaps.sh` finds one (a Linux `python3.10` or a
/// Windows install reached through WSL) and refuses to close the row without
/// it. Here the interpreter is looked for in the two places this host keeps
/// one, and when it is found the file is RUN and its output compared with the
/// source's. When it is not, this falls back to the two structural facts that
/// can be checked anywhere - the magic number, and the absence of every
/// opcode 3.10 does not have - and says so, because a test that announced a
/// run it did not do would be the lie this register exists to catch.
///
/// A `def` IS IN THE PROGRAMME ON PURPOSE: `MAKE_FUNCTION` pops a qualified
/// name before 3.11 and does not from 3.11, and writing the later shape under
/// a 3.10 magic segfaulted CPython 3.10.11 on a file every structural check
/// passed.
///
/// THE ARGUMENTS ARE THE ONES `tools/gaps.sh` PUTS. The first version of this
/// test invented a flag name and a shape, and `emit` took the flag for the
/// output path - so the failure quoted a file error about a path, which says
/// nothing about whether a version can be asked for.
#[test]
fn g_47_a_pyc_can_be_asked_for_a_version_other_than_the_hosts() {
    let d = scratch("g47");
    let text = "def twice(n: int) -> int:\n    return n + n\n\n\n\
print(\"librarian \" + str(twice(2) + 3))\n";
    let src = put(&d, "v.py", text);
    let out = d.join("v.pyc");
    let (status, said) = ours(&[
        "emit",
        "python",
        &src,
        "-o",
        &out.display().to_string(),
        "--python",
        "3.10",
    ])
    .expect("ours runs");
    let bytes = std::fs::read(&out).unwrap_or_default();
    let ran = python310().map(|p| {
        let one = std::process::Command::new(&p).arg(&src).output();
        let two = std::process::Command::new(&p).arg(&out).output();
        let say = |o: std::io::Result<std::process::Output>| match o {
            Ok(o) => String::from_utf8_lossy(&o.stdout).replace('\r', "").trim().to_string(),
            Err(e) => format!("could not run: {e}"),
        };
        (p, say(one), say(two))
    });
    let _ = std::fs::remove_dir_all(&d);

    assert_eq!(
        status, 0,
        "G-47: no version can be asked for - `{}`",
        first_line(&said)
    );
    assert_eq!(
        bytes.get(..4),
        Some(&[111u8, 13, 13, 10][..]),
        "G-47: the file is not stamped for 3.10. The first four bytes are what an \
interpreter reads before anything else, and 3.10.11 is 6f 0d 0d 0a"
    );
    // AT THE INSTRUCTION POSITIONS AND NOT ANYWHERE IN THE FILE. The first
    // version of this check searched the whole container for the bytes and
    // failed a correct file on the source hash: byte 122 is also the letter
    // `z`, and eight bytes of hash hold whatever they hold. Every 3.10
    // instruction is exactly two bytes, so the opcodes are the even
    // positions - and the walk goes through the module's code and the code of
    // every function it holds, because a `def` is where the shapes differ.
    let mut bodies = vec![crate::pycode::encode_for(
        &crate::python::compile(text).expect("the programme compiles"),
        crate::pycode::Py::V310,
    )
    .expect("3.10 is written")];
    let mut seen = 0;
    while seen < bodies.len() {
        for c in bodies[seen].consts.clone() {
            if let crate::pyc::Const::Code(inner) = c {
                bodies.push(*inner);
            }
        }
        seen += 1;
    }
    for body in &bodies {
        let mut i = 0;
        while i < body.code.len() {
            // 151 RESUME, 171 CALL, 122 BINARY_OP, 121 RETURN_CONST, 140
            // JUMP_BACKWARD and 2 PUSH_NULL arrived in 3.11 or 3.12, and none
            // of them is an instruction in 3.10.
            for (code, name) in [
                (151u8, "RESUME"),
                (171, "CALL"),
                (122, "BINARY_OP"),
                (121, "RETURN_CONST"),
                (140, "JUMP_BACKWARD"),
                (2, "PUSH_NULL"),
            ] {
                assert!(
                    body.code[i] != code,
                    "G-47: `{}` written for 3.10 holds `{name}` at byte {i}, which is \
an instruction 3.10 does not have",
                    body.name
                );
            }
            i += 2;
        }
    }
    match ran {
        Some((p, want, got)) => assert!(
            got == "librarian 7" && want == got,
            "G-47: {} ran the .pyc and printed `{got}`, where it prints `{want}` for \
the source",
            p.display()
        ),
        None => {
            // NOT A PASS DRESSED UP. The structural facts above held; the run
            // did not happen here, and `tools/gaps.sh` is where it does.
            eprintln!(
                "G-47: no CPython 3.10 on this host, so only the magic number and the \
opcodes were checked. tools/gaps.sh runs the file."
            );
        }
    }
}

/// A CPython 3.10 on this host, if there is one.
///
/// ASKED OF THE BINARY AND NOT READ OFF THE PATH: a directory called
/// `Python310` is a name, and `-V` is a fact.
fn python310() -> Option<std::path::PathBuf> {
    let mut tries: Vec<std::path::PathBuf> = vec!["python3.10".into()];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        tries.push(
            std::path::Path::new(&local)
                .join("Programs")
                .join("Python")
                .join("Python310")
                .join("python.exe"),
        );
    }
    tries.push("C:/Python310/python.exe".into());
    for t in tries {
        if let Ok(o) = std::process::Command::new(&t).arg("-V").output() {
            let said = String::from_utf8_lossy(&o.stdout).to_string()
                + &String::from_utf8_lossy(&o.stderr);
            if said.starts_with("Python 3.10.") {
                return Some(t);
            }
        }
    }
    None
}

/// G-48 - a Go object the real Go linker eats.
///
/// WHAT THIS ASKS IN PROCESS AND WHAT IT CANNOT. The row is closed by
/// `go tool link`: it links our archive against the real Go runtime and the
/// binary prints the answer. That link needs a path for every one of the
/// twenty-nine packages a printing program pulls in, which only the
/// toolchain's own `go list -export -deps` knows, so the link and the run
/// live in `tools/gaps.sh` as `probe_G_48` where the toolchain is. What is
/// asked here is the bytes: the container, the preamble the linker compares
/// as text, a header whose nineteen block offsets run forwards, the function
/// symbol with its ABI and its eleven aux records, the lesson that a
/// metadata symbol carries no name, and the pc-value encoder held against
/// the control's own measured bytes.
#[test]
fn g_48_emit_go_writes_the_archive_go_build_eats() {
    // THE PC-VALUE ENCODER AGAINST THE CONTROL, FIRST, because it needs no
    // artifact and it is the one piece of this object whose bytes another
    // compiler also wrote. `go tool compile` produced this pcsp table for a
    // function of the same shape, measured 2026-12-06:
    let control: &[u8] = &[0x02, 0x07, 0x10, 0x07, 0x20, 0x2f, 0x1f, 0x01, 0x0f, 0x09, 0x00];
    // decoded: the frame is 0 bytes deep for the first 7, 8 for the next 7,
    // 24 up to offset 61, 8 for one byte more, and 0 again to the end.
    let pairs: &[(i32, u32)] = &[(0, 7), (8, 14), (24, 61), (8, 62), (0, 71)];
    assert_eq!(
        crate::gopcln::program(pairs),
        control,
        "G-48: the pc-value encoder does not write what `go tool compile` wrote \
for the same table, so no table in this object can be trusted"
    );

    let d = scratch("g48");
    let out = d.join("one.a");
    let r = crate::emitter::emit_cmd("go", &out, None);
    let bytes = std::fs::read(&out).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&d);
    if let Err(e) = &r {
        panic!("G-48: `emit go` to a `.a` refused: {}", first_line(e));
    }

    // ---- THE CONTAINER. `go tool compile -o x.a` writes an `ar` archive
    // with the export data first and the object second, and `cmd/link`
    // looks for them by name.
    assert!(
        crate::elf::is_archive(&bytes),
        "G-48: the artifact is not an archive, so a `go build` has nothing to open"
    );
    let members = crate::elf::ar_members("one.a", &bytes).expect("G-48: the archive does not walk");
    let names: Vec<&str> = members.iter().map(|m| m.0.as_str()).collect();
    assert_eq!(
        names,
        vec!["__.PKGDEF", "_go_.o"],
        "G-48: the archive's members are not the two a Go build reads"
    );

    // ---- THE PREAMBLE, WHICH THE LINKER COMPARES AS TEXT. One word wrong
    // and `cmd/link` says `linked object header mismatch` and stops; this
    // cost two refusals before it was right, so it is pinned here.
    let body = &members[1].1;
    let want = format!(
        "{}{}",
        crate::gowrite::header(crate::gowrite::host_os()),
        "\nmain\n\n!\n"
    );
    assert!(
        body.starts_with(want.as_bytes()),
        "G-48: the object's first line is not the one this toolchain's linker accepts. \
wanted {:?}, got {:?}",
        want,
        String::from_utf8_lossy(&body[..want.len().min(body.len())])
    );

    // ---- THE HEADER AND THE TABLES. `crate::goobj::parse` is this project's
    // reader of Go's format and it refuses a header whose nineteen block
    // offsets do not run forwards, so a successful parse is that check.
    let o = crate::goobj::parse("one.a(_go_.o)", body)
        .unwrap_or_else(|e| panic!("G-48: our own reader cannot read what we wrote: {}", first_line(&e)));
    assert_eq!(
        o.toolchain,
        crate::gowrite::TOOLCHAIN,
        "G-48: the object names a toolchain this machine does not have"
    );
    assert_eq!(
        o.files.len(),
        1,
        "G-48: the line table names {} files and the program came from one",
        o.files.len()
    );

    // ---- THE FUNCTION. ABI 1 is ABIInternal, which is what a Go function
    // compiled today is, and the eleven aux records are what `cmd/link`
    // reaches for: the FuncInfo, four pc-value tables, two pcdata tables,
    // the frame's pointer map, and two DWARF symbols. A text symbol WITHOUT
    // the DWARF pair makes the real linker panic rather than complain, which
    // is why they are counted here and not merely written.
    let main = o
        .symbols
        .iter()
        .find(|s| s.name == "main.main")
        .expect("G-48: the object defines no `main.main`, so there is nothing to link");
    assert_eq!(main.kind, crate::gowrite::kind::TEXT, "G-48: `main.main` is not a text symbol");
    assert_eq!(main.abi, 1, "G-48: `main.main` does not carry ABIInternal");
    assert!(
        !main.data.is_empty(),
        "G-48: `main.main` carries no machine code"
    );
    let kinds: Vec<u8> = main.aux.iter().map(|a| a.kind).collect();
    assert_eq!(
        kinds.len(),
        11,
        "G-48: `main.main` carries {} aux records and the linker reads eleven: {:?}",
        kinds.len(),
        kinds
    );
    for k in [
        crate::gowrite::aux::FUNCINFO,
        crate::gowrite::aux::PCSP,
        crate::gowrite::aux::PCFILE,
        crate::gowrite::aux::PCLINE,
        crate::gowrite::aux::PCINLINE,
        crate::gowrite::aux::FUNCDATA,
        crate::gowrite::aux::DWARFINFO,
        crate::gowrite::aux::DWARFLINES,
    ] {
        assert!(
            kinds.contains(&k),
            "G-48: `main.main` carries no aux record of kind {k}, and the linker reads it"
        );
    }

    // ---- A METADATA SYMBOL CARRIES NO NAME. Naming them is the obvious
    // thing to do and it is wrong: the linker then wants a Go type for
    // `main..funcinfo` and panics writing the pc tables. Go's own objects
    // leave them empty, so this object does too.
    let unnamed = o.symbols.iter().filter(|s| s.name.is_empty()).count();
    assert!(
        unnamed >= 8,
        "G-48: only {unnamed} of {} definitions are unnamed, and the metadata \
symbols must be - a named one makes the linker demand a Go type for it",
        o.symbols.len()
    );
    assert!(
        !String::from_utf8_lossy(body).contains("funcinfo"),
        "G-48: a metadata symbol is named in the object, which is the shape the \
real linker rejects"
    );

    // ---- AND THE FRAME IS BALANCED, read back out of the table this object
    // actually carries rather than out of the compiler that wrote it: the
    // depth at entry is zero and the depth at the end is zero again.
    let pcsp = main
        .aux
        .iter()
        .find(|a| a.kind == crate::gowrite::aux::PCSP)
        .expect("G-48: `main.main` carries no pcsp table");
    assert_eq!(
        pcsp.sym.pkg,
        crate::goobj::pkg::SELF,
        "G-48: the pcsp table is not a symbol of this object"
    );
    let table = &o.symbols[pcsp.sym.sym as usize];
    let depths = pc_values(&table.data);
    assert!(
        depths.len() >= 2,
        "G-48: the pcsp table decodes to {} entries, so it describes no frame",
        depths.len()
    );
    assert_eq!(
        depths.first().map(|p| p.0),
        Some(0),
        "G-48: the pcsp table says the frame is already deep at the function's first byte"
    );
    assert_eq!(
        depths.last().map(|p| p.0),
        Some(0),
        "G-48: the pcsp table leaves the frame deep at the end, and a traceback \
through the return would read the wrong words"
    );
}

/// A pc-value program decoded back to its `(value, up to this offset)` pairs.
///
/// The encoder is `crate::gopcln::program` and this is its inverse, here so
/// that a table can be read out of the object we wrote rather than out of the
/// values we gave it. The value starts at -1 and a zero delta that is not the
/// first one ends the program.
fn pc_values(data: &[u8]) -> Vec<(i32, u32)> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let mut value = -1i32;
    let mut pc = 0u32;
    let mut first = true;
    while at < data.len() {
        let (raw, used) = uvarint(&data[at..]);
        if used == 0 {
            break;
        }
        at += used;
        if raw == 0 && !first {
            break;
        }
        let delta = if raw & 1 == 1 {
            -(((raw >> 1) + 1) as i32)
        } else {
            (raw >> 1) as i32
        };
        value += delta;
        let (step, used) = uvarint(&data[at..]);
        if used == 0 {
            break;
        }
        at += used;
        pc += step;
        out.push((value, pc));
        first = false;
    }
    out
}

/// One unsigned varint, and how many bytes it took.
fn uvarint(data: &[u8]) -> (u32, usize) {
    let mut v = 0u32;
    let mut shift = 0u32;
    for (i, b) in data.iter().enumerate() {
        v |= ((b & 0x7f) as u32) << shift;
        if b & 0x80 == 0 {
            return (v, i + 1);
        }
        shift += 7;
        if shift > 28 {
            return (0, 0);
        }
    }
    (0, 0)
}
