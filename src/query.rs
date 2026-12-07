//! One question about one position in one file.
//!
//! # Why this is the primary path and the batch commands are callers of it
//!
//! G-55: the architecture says the query path is primary and the batch path a
//! caller of it, and every command in this binary took a file LIST and answered
//! about the whole of it. Nothing answered about a position. That is not a
//! missing convenience - it is the difference between a compiler an editor can
//! ask and a compiler a Makefile can run, and this project's whole argument is
//! about what a build is allowed to not do. A tool that can only answer about
//! everything has to do everything before it answers.
//!
//! # What it answers, and what it cannot
//!
//! Given `file:line:col` it says which top-level declaration covers that
//! position, that declaration's own digest - the key a dependent would cite -
//! whether it is published, and what it mentions. `crate::surface` already
//! computes every one of those per declaration; what did not exist was a way to
//! ask about one.
//!
//! **THE EXTENT IS BETWEEN NEIGHBOURS, AND THAT IS STATED RATHER THAN HIDDEN.**
//! `surface::Row` carries the line a declaration STARTS on and no end, because
//! nothing until now needed one. So a declaration's extent here is from its own
//! line to the line before the next declaration, and the last one runs to the
//! end of the file. That is exact for a file whose top level is a list of
//! declarations, which is what these surfaces are, and it is wrong in one
//! direction only: a position in blank space or a comment after a declaration
//! is attributed to that declaration. The answer says `extent` so a reader can
//! see what was assumed, rather than being told a name with no span.
//!
//! A column is taken and reported and NOT used to narrow the answer. Nothing in
//! a surface is finer than a line, so a column that changed the answer would be
//! a precision this cannot back.

use std::path::{Path, PathBuf};

/// A position a caller asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    pub line: usize,
    pub col: usize,
}

/// `--at 12:5`, or `--at 12` for a whole line.
///
/// One-based, like every editor and every compiler diagnostic. A zero is
/// refused rather than clamped: a caller that computed a zero has an off-by-one
/// and a silently clamped answer would hide it.
pub fn parse_at(s: &str) -> Result<At, String> {
    let mut parts = s.split(':');
    let line: usize = parts
        .next()
        .ok_or_else(|| "--at wants line:col".to_string())?
        .parse()
        .map_err(|_| format!("--at {s}: the line is not a number"))?;
    let col: usize = match parts.next() {
        Some(c) => c.parse().map_err(|_| format!("--at {s}: the column is not a number"))?,
        None => 1,
    };
    if line == 0 || col == 0 {
        return Err(format!(
            "--at {s}: lines and columns are one-based, so a zero is an \
off-by-one somewhere and not a position"
        ));
    }
    Ok(At { line, col })
}

/// What covers a position, as one answer.
pub struct Answer {
    pub file: PathBuf,
    pub at: At,
    pub language: String,
    /// The declaration covering the position, if one does.
    pub name: Option<String>,
    pub kind: Option<String>,
    pub key: Option<String>,
    pub published: Option<bool>,
    pub mentions: Vec<String>,
    /// First and last line of what was taken to be the declaration's extent.
    pub extent: Option<(usize, usize)>,
    /// A refusal on this line, where the scanner could not key it.
    pub refusal: Option<String>,
    /// The text of the line itself, because an editor asking about a position
    /// wants to see what it asked about.
    pub text: String,
}

/// Answer about one position.
pub fn answer(path: &Path, at: At) -> Result<Answer, String> {
    let s = crate::surface::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .lines()
        .nth(at.line - 1)
        .map(|l| l.trim_end().to_string())
        .unwrap_or_default();

    // The rows in the order the file has them, so a neighbour is a neighbour.
    let mut rows: Vec<&crate::surface::Row> = s.rows.iter().collect();
    rows.sort_by_key(|r| r.line);
    let mut found: Option<(&crate::surface::Row, usize, usize)> = None;
    for (n, r) in rows.iter().enumerate() {
        let ends = rows.get(n + 1).map(|next| next.line.saturating_sub(1)).unwrap_or(s.lines.max(r.line));
        if at.line >= r.line && at.line <= ends {
            found = Some((r, r.line, ends));
            break;
        }
    }

    let refusal = s
        .refusals
        .iter()
        .find(|r| r.line == at.line)
        .map(|r| r.why.clone());

    Ok(Answer {
        file: path.to_path_buf(),
        at,
        language: s.language.name().to_string(),
        name: found.map(|(r, _, _)| r.name.clone()),
        kind: found.map(|(r, _, _)| r.kind.clone()),
        key: found.map(|(r, _, _)| r.digest.short().to_string()),
        published: found.map(|(r, _, _)| r.published),
        mentions: found.map(|(r, _, _)| r.mentions.clone()).unwrap_or_default(),
        extent: found.map(|(_, a, b)| (a, b)),
        refusal,
        text,
    })
}

impl Answer {
    /// Tab-separated and named, like every other machine-readable line this
    /// binary prints. An editor reads a name rather than a column.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!(
            "at\t{}:{}:{}\tlanguage={}",
            self.file.display(),
            self.at.line,
            self.at.col,
            self.language
        )];
        match (&self.name, &self.kind, &self.key, self.published, self.extent) {
            (Some(n), Some(k), Some(key), Some(p), Some((a, b))) => {
                out.push(format!(
                    "declaration\tname={n}\tkind={k}\tkey={key}\tpublished={p}\textent={a}-{b}"
                ));
            }
            // SAID, NOT OMITTED. A position in a file's folded remainder - a
            // conditional directive, an attribute, a top-level statement - has
            // no declaration, and `crate::surface` says that remainder is one
            // digest over the lot. An empty answer would read as a tool that
            // failed rather than a position that has no name.
            _ => out.push(
                "declaration\tnone\twhy=this position is in the file's folded \
remainder, which has no name of its own"
                    .into(),
            ),
        }
        if !self.mentions.is_empty() {
            out.push(format!("mentions\t{}", self.mentions.join(" ")));
        }
        if let Some(w) = &self.refusal {
            out.push(format!("refusal\t{w}"));
        }
        out.push(format!("text\t{}", self.text));
        out
    }
}

/// `librarian query <file> --at line:col`
pub fn run(args: &[String]) -> Result<(), String> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut at: Option<At> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--at" => {
                let v = args.get(i + 1).ok_or_else(|| "--at wants line:col".to_string())?;
                at = Some(parse_at(v)?);
                i += 2;
            }
            other if other.starts_with("--") => {
                return Err(format!("query does not take {other}"))
            }
            other => {
                files.push(PathBuf::from(other));
                i += 1;
            }
        }
    }
    if files.len() != 1 {
        return Err("query answers about ONE file, which is the whole point of \
it: every other command here takes a list"
            .into());
    }
    let at = at.ok_or_else(|| {
        "query wants --at line:col. A command that answered about a whole file \
would be `surface`, which already exists"
            .to_string()
    })?;
    for l in answer(&files[0], at)?.lines() {
        println!("{l}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(body: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("librarian-query-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let p = dir.join("q.c");
        std::fs::write(&p, body).expect("the file is written");
        p
    }

    /// THE POSITION PICKS THE DECLARATION, which is the whole row.
    ///
    /// Two functions, and a line inside each: the answer has to name the one
    /// the position is in, not the first in the file and not the last. A tool
    /// that returned the same declaration whatever it was asked would pass a
    /// test that asked once.
    #[test]
    fn a_position_names_the_declaration_it_is_inside() {
        let p = scratch(
            "int first(void) {\n    return 1;\n}\n\nint second(void) {\n    return 2;\n}\n",
        );
        let in_first = answer(&p, At { line: 2, col: 5 }).expect("the first is answered about");
        let in_second = answer(&p, At { line: 6, col: 5 }).expect("the second is answered about");
        let _ = std::fs::remove_dir_all(p.parent().expect("a parent"));
        assert_eq!(in_first.name.as_deref(), Some("first"), "{:?}", in_first.lines());
        assert_eq!(in_second.name.as_deref(), Some("second"), "{:?}", in_second.lines());
        // AND THE TWO KEYS DIFFER, because a key that did not would make the
        // answer useless to the thing that asks it: the two bodies differ.
        assert_ne!(in_first.key, in_second.key, "two different declarations, two keys");
    }

    /// A zero is an off-by-one and is refused rather than clamped.
    #[test]
    fn a_zero_position_is_refused_because_it_is_somebody_s_mistake() {
        assert!(parse_at("0:1").is_err());
        assert!(parse_at("1:0").is_err());
        assert_eq!(parse_at("12").expect("a bare line"), At { line: 12, col: 1 });
        assert_eq!(parse_at("12:5").expect("a position"), At { line: 12, col: 5 });
    }
}
