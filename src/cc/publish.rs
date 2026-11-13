//! The published surface and the key, from the compiler's own parse.
//!
//! This is the module the whole compiler was written for. Thirty-one
//! experiments measured content identity by driving a compiler as a process;
//! [030](../../experiments/030-publish-cost/RESULT.md) measured what that
//! costs and found the floor is the ceiling - a separate tool parses the unit a
//! second time, and that parse alone is 78-94% of the whole compile, against a
//! bar of 77%. [031](../../experiments/031-clang-plugin/RESULT.md) got inside
//! the compile as a clang plugin and paid 8-13%, after a two-hour, 941 MB build
//! of LLVM with `LLVM_EXPORT_SYMBOLS_FOR_PLUGINS=ON`.
//!
//! Here there is no second parse and no plugin, because the walk and the code
//! generator read the same tree. What this module does is READ what the parser
//! already built.
//!
//! THE KEY IS THE HASH OF WHAT A UNIT ACTUALLY DEPENDS ON, which is why the
//! use set is computed and closed rather than the whole surface being hashed.
//! A unit that cites `uv_buf_t` must rebuild when `uv_buf_t`'s layout changes
//! and must NOT rebuild when an unrelated declaration three headers away does.
//! Getting that wrong in the safe direction wastes a rebuild; getting it wrong
//! in the other direction hands back an object built against a layout that no
//! longer exists, which is the failure this whole project exists to avoid.

use std::collections::HashSet;

use sha2::{Digest, Sha256};

use super::ast::{RowKind, Types, Unit};

pub struct Published {
    /// The macros this compilation expanded, and the conditionals it asked
    /// about, both already rendered. They are USED by construction - the
    /// expansion happened - so they go into the key without passing through
    /// the closure.
    pub macros: Vec<(String, String)>,
    /// Every row, as (names, rendering, from-the-unit).
    pub rows: Vec<(Vec<String>, String, bool)>,
    pub anon: usize,
    /// The names of the published declarations this unit depends on, closed
    /// transitively, in sorted order.
    pub used: Vec<String>,
    /// The hash of those declarations' renderings. This is the key.
    pub key: String,
}

/// Every identifier-like word in a string.
///
/// What a PUBLISHED declaration mentions is read back out of its rendering
/// rather than tracked while parsing. What the UNIT mentions comes from its
/// token stream instead - see `Unit::mentions`, which exists because a call in
/// a function body appears in no declaration at all. Both are conservative by
/// construction: a name that appears for any reason counts, so the closure can
/// only be too large, and too large is a wasted rebuild rather than a wrong
/// answer.
fn words(s: &str, out: &mut Vec<String>) {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'_' || c.is_ascii_alphabetic() {
            let start = i;
            while i < b.len() && (b[i] == b'_' || b[i].is_ascii_alphanumeric()) {
                i += 1;
            }
            out.push(s[start..i].to_string());
        } else {
            i += 1;
        }
    }
}

/// One row's rendering, built at the end of the parse so that every type it
/// names is as complete as it is ever going to be.
fn render_row(types: &Types, r: &super::ast::DeclRow) -> String {
    // A front end that renders its own rows says so, and nothing here second
    // guesses it. See `DeclRow::rendered`.
    if let Some(text) = &r.rendered {
        return match &r.body {
            Some(d) => format!("{text} {{{}}}", &d[..16]),
            None => text.clone(),
        };
    }
    let head = match r.kind {
        RowKind::Layout => {
            if r.is_typedef {
                format!("typedef {}", types.render_layout(r.ty))
            } else {
                types.render_layout(r.ty)
            }
        }
        RowKind::Object => format!("{}{}", r.storage, types.render_for_key(r.ty)),
    };
    // THE BODY, WHEN THERE IS ONE. A definition in a header is compiled into
    // every unit that includes it, so its body is part of what that header
    // publishes - and 038 measured the cost of pretending otherwise: ten
    // objects moved over `src/queue.h` and no key did.
    //
    // Only the first 16 characters of the digest go in. It is a dependency
    // marker inside a stream that is itself hashed, not a security boundary,
    // and a full digest on every row makes the rendering unreadable when
    // somebody has to diff two of them - which 031's second gate is the
    // reason to care about.
    match &r.body {
        Some(d) => format!("{head} {{{}}}", &d[..16]),
        None => head,
    }
}

pub fn compute_with(
    unit: &Unit,
    types: &Types,
    used_macros: &[(String, String)],
    tested_macros: &[(String, bool)],
) -> Published {
    // The seed is everything the unit itself declares and mentions. A unit's
    // own declarations are where its dependence on a header begins: the
    // function it defines names the types in its signature, the body names
    // what it calls.
    let rendered: Vec<String> =
        unit.decls.iter().map(|r| render_row(types, r)).collect();

    let mut seed: HashSet<String> = HashSet::new();
    // What the unit WRITES, which is where its dependence on a header actually
    // begins - including every function it calls, which appears in no
    // declaration of its own.
    for m in &unit.mentions {
        seed.insert(m.clone());
    }
    for (i, r) in unit.decls.iter().enumerate() {
        if !r.is_unit {
            continue;
        }
        let mut w = Vec::new();
        for n in &r.names {
            words(n, &mut w);
        }
        words(&rendered[i], &mut w);
        seed.extend(w);
        // The unit's own bodies too. `unit.mentions` already covers the whole
        // token stream, so this is belt and braces rather than new reach - and
        // it costs nothing, where leaving it out depends on a second mechanism
        // staying correct.
        for m in &r.body_mentions {
            seed.insert(m.clone());
        }
    }

    // Closed transitively: a cited declaration may name another, and a change
    // to that one reaches this unit through the first. Leaving the closure out
    // is a false negative, and a false negative ships.
    let mut used: HashSet<usize> = HashSet::new();
    loop {
        let mut added = false;
        for (i, r) in unit.decls.iter().enumerate() {
            if r.is_unit || used.contains(&i) {
                continue;
            }
            if !r.names.iter().any(|n| seed.contains(n)) {
                continue;
            }
            used.insert(i);
            let mut w = Vec::new();
            words(&rendered[i], &mut w);
            for x in w {
                seed.insert(x);
            }
            // AND WHAT ITS BODY WRITES, when it has one. A definition in a
            // header is compiled into every includer, so what its body calls
            // is something this unit depends on too - and the rendering
            // carries a digest of that body rather than its text, which no
            // amount of word-splitting can recover. M8 measured the gap: 40
            // objects moved and 11 keys, until this line existed.
            for m in &r.body_mentions {
                seed.insert(m.clone());
            }
            added = true;
        }
        if !added {
            break;
        }
    }

    // Sorted, so that the key depends on WHAT a unit uses and not on the order
    // the headers happened to declare it in. Moving a declaration from one
    // header to another, or reordering two of them, changes nothing about the
    // object - so it must change nothing about the key.
    let mut pairs: Vec<(String, &str)> = Vec::new();
    for &i in &used {
        for n in &unit.decls[i].names {
            pairs.push((n.clone(), rendered[i].as_str()));
        }
    }
    pairs.sort();
    pairs.dedup();

    // The macros, rendered and sorted beside the declarations. A macro that
    // was expanded is a dependency of this compilation whether or not any
    // declaration mentions it.
    let mut macros: Vec<(String, String)> = used_macros.to_vec();
    for (n, yes) in tested_macros {
        macros.push((
            n.clone(),
            format!("#tested {}", if *yes { "defined" } else { "undefined" }),
        ));
    }
    macros.sort();
    macros.dedup();

    let mut h = Sha256::new();
    for (name, render) in &macros {
        h.update(name.as_bytes());
        h.update([0x1f]);
        h.update(render.as_bytes());
        h.update([0x1e]);
    }
    for (name, render) in &pairs {
        h.update(name.as_bytes());
        h.update([0x1f]);
        h.update(render.as_bytes());
        h.update([0x1e]);
    }
    let key = format!("{:x}", h.finalize());

    let used_names: Vec<String> = pairs.into_iter().map(|(n, _)| n).collect();

    // The rows that are reported: what the unit declares, and what it uses.
    // The whole published surface is 4162 rows for one of libuv's units - every
    // declaration in every header it opened, glibc's included - and 19 of them
    // matter. Printing all of them buries the answer, so the full set is
    // available and not the default, exactly as it is in 031.
    let mut rows: Vec<(Vec<String>, String, bool)> = Vec::new();
    for (i, r) in unit.decls.iter().enumerate() {
        let keep = r.is_unit || r.names.iter().any(|n| used_names.contains(n));
        if keep {
            rows.push((r.names.clone(), rendered[i].clone(), r.is_unit));
        }
    }

    Published {
        macros,
        rows,
        anon: unit.anon,
        used: used_names,
        key,
    }
}

/// Every row, including the ones this unit does not use. For diagnosis: a
/// disagreement between two renderings of the same surface cannot be told
/// apart from a disagreement about what a unit USES unless both are available,
/// which is the lesson 031's second gate taught at the cost of an afternoon.
pub fn compute_whole(
    unit: &Unit,
    types: &Types,
    used_macros: &[(String, String)],
    tested_macros: &[(String, bool)],
) -> Published {
    let mut p = compute_with(unit, types, used_macros, tested_macros);
    p.rows = unit
        .decls
        .iter()
        .map(|r| (r.names.clone(), render_row(types, r), r.is_unit))
        .collect();
    p
}

/// The published surface as text: every row, then the use set, then the key.
///
/// One line per name rather than per declaration, because a name is what a unit
/// writes and the key is looked up by name. The format is deliberately close to
/// [031](../../experiments/031-clang-plugin/publish-plugin.cpp)'s, so the two
/// renderings of the same surface can be compared against each other.
pub fn render(p: &Published) -> String {
    let mut out = String::with_capacity(16 * 1024);
    for (names, render, is_unit) in &p.rows {
        let tag = if *is_unit { "UNIT" } else { "PUB" };
        for n in names {
            out.push_str(tag);
            out.push('\t');
            out.push_str(n);
            out.push('\t');
            out.push_str(render);
            out.push('\n');
        }
    }
    if p.anon > 0 {
        // Reported rather than ignored: a declaration nobody can cite is one
        // nobody can be excluded from, so the number is part of the answer.
        out.push_str(&format!("ANON\t{}\tdeclarations with no citable name\n", p.anon));
    }
    for (n, r) in &p.macros {
        out.push_str("MACRO\t");
        out.push_str(n);
        out.push('\t');
        out.push_str(r);
        out.push('\n');
    }
    for n in &p.used {
        out.push_str("USE\t");
        out.push_str(n);
        out.push('\n');
    }
    out.push_str("KEY\t");
    out.push_str(&p.key);
    out.push('\n');
    out
}
