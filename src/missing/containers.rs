//! §3c: the four containers.
//!
//! The class file, the Ark record, the `.pyc` and the Go object. Three of the
//! four are written by this tree with no tool at all, so the bytes can be read
//! here.

use super::*;

/// VERSION 49 IS A REAL LIMIT AND NOT A DEFAULT: from 50 the verifier demands
/// a `StackMapTable` on every method with branches, and nothing writes one. The
/// only attribute beside `Code` is `SourceFile`, so a crash in our output has no
/// line where javac's has `T.java:2`. javac on this host writes 65.
#[test]
fn g_45_the_class_file_carries_a_stack_map_table_and_a_line_table() {
    let program = crate::java::compile(&crate::java::demo("T")).expect("the demo compiles");
    let (class, pool) = crate::jvm::encode(&program).expect("the demo encodes");
    let bytes = class.write_with(pool);
    assert!(bytes.len() > 8, "a class file is longer than its magic");
    let major = u16::from_be_bytes([bytes[6], bytes[7]]);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let mut missing = Vec::new();
    if major < 50 {
        missing.push(format!("major version {major}, pinned below 50"));
    }
    if !text.contains("StackMapTable") {
        missing.push("no StackMapTable, which is what pins it".into());
    }
    if !text.contains("LineNumberTable") {
        missing.push("no LineNumberTable, so a stack trace has no line".into());
    }
    assert!(missing.is_empty(), "G-45: {}", missing.join("; "));
}

/// AN ARK RECORD HOLDS METHODS AND NOTHING ELSE: no fields, literal arrays,
/// annotations, debug information or line number programs, and a code item
/// carries no try blocks. The front end refuses before the container is
/// reached, which is G-09 standing in front of this row - and the message
/// says so rather than leaving a reader to find out.
#[test]
fn g_46_an_ark_record_holds_a_field() {
    let e = front_end(
        "arkts",
        "class R {\n    v: number = 7;\n}\nlet r: R = new R();\nprint(\"librarian \" + r.v);\n",
    );
    assert!(
        e.is_ok(),
        "G-46: {} - the front end refuses before the container is reached, so the container's \
own limit cannot be asked yet",
        first_line(&e.unwrap_err())
    );
}

/// THE `.pyc` COVERS 3.11 TO 3.13 AND MARSHAL 4 ONLY: 3.8 to 3.10 order the
/// code-object fields differently and are refused by name, and nothing on the
/// command line can ask for a version other than the host's.
///
/// THE ARGUMENTS ARE THE ONES `tools/gaps.sh` PUTS. The first version of this
/// test invented a flag name and a shape, and `emit` took the flag for the
/// output path - so the failure quoted a file error about a path, which says
/// nothing about whether a version can be asked for.
#[test]
fn g_47_a_pyc_can_be_asked_for_a_version_other_than_the_hosts() {
    let d = scratch("g47");
    let src = put(&d, "v.py", "print(\"librarian \" + str(3 + 4))\n");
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
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(
        status, 0,
        "G-47: no version can be asked for - `{}`. The writer covers the 3.11 to 3.13 \
code-object layout and marshal 4 only",
        first_line(&said)
    );
}

/// NOTHING HERE WRITES A GO OBJECT: `emit go` goes through crate::x64 to an
/// executable, so what we compile cannot enter a `go build`, which eats Go's
/// own object format.
#[test]
fn g_48_emit_go_writes_the_archive_go_build_eats() {
    let d = scratch("g48");
    let out = d.join("one.a");
    let r = crate::emitter::emit_cmd("go", &out, None);
    let head = std::fs::read(&out).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&d);

    if let Err(e) = &r {
        assert!(
            !e.contains("could not run"),
            "G-48 UNASKED here: `emit go` reaches the assembler before any artifact exists, \
which is G-40 on this host: {}",
            first_line(e)
        );
        panic!("G-48: {}", first_line(e));
    }
    assert!(
        head.starts_with(b"!<arch>"),
        "G-48: the artifact is an executable and not the archive `go tool compile` would \
have written, so it cannot enter a `go build`"
    );
}
