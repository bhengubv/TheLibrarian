//! The result of a replay, and the one number it exists to produce.

use std::fmt::Write;
use std::path::PathBuf;

use crate::identity::Identity;

#[derive(PartialEq)]
pub enum Outcome {
    /// Implementation changed, interface did not. Every dependent was rebuilt
    /// for nothing.
    Invisible,
    /// The interface changed. Dependents genuinely had to rebuild.
    Propagates,
    /// Could not be measured. Counted separately and never silently dropped.
    Skipped,
}

pub struct Row {
    sha: String,
    subject: String,
    interface: Option<Identity>,
    implementation: Option<Identity>,
    note: Option<String>,
}

impl Row {
    pub fn built(sha: &str, subject: &str, interface: Identity, implementation: Identity) -> Self {
        Row {
            sha: sha.to_string(),
            subject: subject.to_string(),
            interface: Some(interface),
            implementation: Some(implementation),
            note: None,
        }
    }

    pub fn skipped(sha: &str, why: &str) -> Self {
        Row {
            sha: sha.to_string(),
            subject: String::new(),
            interface: None,
            implementation: None,
            note: Some(why.to_string()),
        }
    }
}

pub struct Replay {
    repo: PathBuf,
    project: String,
    rows: Vec<Row>,
}

impl Replay {
    pub fn new(repo: PathBuf, project: String) -> Self {
        Replay {
            repo,
            project,
            rows: Vec::new(),
        }
    }

    pub fn push(&mut self, row: Row) {
        self.rows.push(row);
    }

    /// Classify each commit against the one before it that was measurable.
    fn outcomes(&self) -> Vec<(usize, Outcome)> {
        let mut out = Vec::new();
        let mut previous: Option<(&Identity, &Identity)> = None;
        for (i, row) in self.rows.iter().enumerate() {
            match (&row.interface, &row.implementation) {
                (Some(iface), Some(imp)) => {
                    if let Some((prev_iface, prev_imp)) = previous {
                        if imp == prev_imp {
                            // The build produced the same bytes. Nothing to say.
                        } else if iface == prev_iface {
                            out.push((i, Outcome::Invisible));
                        } else {
                            out.push((i, Outcome::Propagates));
                        }
                    }
                    previous = Some((iface, imp));
                }
                _ => out.push((i, Outcome::Skipped)),
            }
        }
        out
    }

    pub fn render(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "# Replay");
        let _ = writeln!(s);
        let _ = writeln!(s, "Repository: `{}`", self.repo.display());
        let _ = writeln!(s, "Project: `{}`", self.project);
        let _ = writeln!(s);
        let _ = writeln!(s, "| Commit | Interface | Implementation | Verdict | Subject |");
        let _ = writeln!(s, "| --- | --- | --- | --- | --- |");

        let outcomes = self.outcomes();
        for (i, row) in self.rows.iter().enumerate() {
            let verdict = match outcomes.iter().find(|(j, _)| *j == i).map(|(_, o)| o) {
                Some(Outcome::Invisible) => "**invisible**",
                Some(Outcome::Propagates) => "propagates",
                Some(Outcome::Skipped) => "skipped",
                None => "baseline",
            };
            let iface = row.interface.as_ref().map(|i| i.short()).unwrap_or("-");
            let imp = row.implementation.as_ref().map(|i| i.short()).unwrap_or("-");
            let subject = row.note.clone().unwrap_or_else(|| {
                row.subject.chars().take(48).collect::<String>().replace('|', "/")
            });
            let _ = writeln!(
                s,
                "| `{}` | `{}` | `{}` | {} | {} |",
                &row.sha[..8],
                iface,
                imp,
                verdict,
                subject
            );
        }
        s
    }

    pub fn summary(&self) -> String {
        let outcomes = self.outcomes();
        let invisible = outcomes.iter().filter(|(_, o)| *o == Outcome::Invisible).count();
        let propagates = outcomes.iter().filter(|(_, o)| *o == Outcome::Propagates).count();
        let skipped = outcomes.iter().filter(|(_, o)| *o == Outcome::Skipped).count();
        let measured = invisible + propagates;

        let mut s = String::new();
        let _ = writeln!(s, "commits replayed : {}", self.rows.len());
        let _ = writeln!(s, "not measurable   : {skipped}");
        let _ = writeln!(s, "changed the build: {measured}");
        let _ = writeln!(s, "  propagates     : {propagates}");
        let _ = writeln!(s, "  invisible      : {invisible}");
        if measured > 0 {
            let pct = (invisible as f64 / measured as f64) * 100.0;
            let _ = writeln!(s);
            let _ = writeln!(
                s,
                "{:.0}% of changes rebuilt every dependent for nothing.",
                pct
            );
        } else {
            let _ = writeln!(s);
            let _ = writeln!(s, "Nothing measurable. No number, so no claim.");
        }
        s
    }
}
