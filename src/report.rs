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

/// One commit of a replay over a project *graph*.
///
/// Experiment 002 replayed one project and could only count commits: it had no
/// dependents, so "16 of 29 changes were invisible" was as far as it reached.
/// This counts what was actually avoided, which needs two numbers per commit —
/// what the timestamp rule would rebuild, and what identity rebuilt.
pub struct GraphRow {
    pub sha: String,
    pub subject: String,
    /// Projects in the graph at this commit.
    pub projects: usize,
    /// What the timestamp rule would rebuild: the projects whose own files this
    /// commit touched, plus every project downstream of them.
    pub stale: usize,
    /// What identity rebuilt.
    pub rebuilt: usize,
    /// Named, because a surprising row is read rather than trusted.
    pub rebuilt_names: Vec<String>,
    pub micros: u128,
    pub note: Option<String>,
}

impl GraphRow {
    pub fn skipped(sha: &str, why: &str) -> GraphRow {
        GraphRow {
            sha: sha.to_string(),
            subject: String::new(),
            projects: 0,
            stale: 0,
            rebuilt: 0,
            rebuilt_names: Vec::new(),
            micros: 0,
            note: Some(why.to_string()),
        }
    }

    fn measurable(&self) -> bool {
        self.note.is_none()
    }
}

pub struct GraphReplay {
    repo: PathBuf,
    root: String,
    rows: Vec<GraphRow>,
}

impl GraphReplay {
    pub fn new(repo: PathBuf, root: String) -> Self {
        GraphReplay {
            repo,
            root,
            rows: Vec::new(),
        }
    }

    pub fn push(&mut self, row: GraphRow) {
        self.rows.push(row);
    }

    pub fn render(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "# Replay over a project graph");
        let _ = writeln!(s);
        let _ = writeln!(s, "Repository: `{}`", self.repo.display());
        let _ = writeln!(s, "Root project: `{}`", self.root);
        let _ = writeln!(s);
        let _ = writeln!(
            s,
            "STALE is what the timestamp rule would rebuild: the projects this commit"
        );
        let _ = writeln!(
            s,
            "touched, plus everything downstream of them. REBUILT is what identity did."
        );
        let _ = writeln!(s);
        let _ = writeln!(
            s,
            "| Commit | Graph | Stale | Rebuilt | Avoided | Seconds | Subject |"
        );
        let _ = writeln!(s, "| --- | --- | --- | --- | --- | --- | --- |");
        for (i, row) in self.rows.iter().enumerate() {
            if !row.measurable() {
                let _ = writeln!(
                    s,
                    "| `{}` | - | - | - | - | - | skipped: {} |",
                    &row.sha[..8],
                    row.note.clone().unwrap_or_default()
                );
                continue;
            }
            let subject = row.subject.chars().take(40).collect::<String>().replace('|', "/");
            let avoided = row.stale.saturating_sub(row.rebuilt);
            let note = if i == 0 {
                " (baseline: nothing on the shelf)".to_string()
            } else {
                String::new()
            };
            let _ = writeln!(
                s,
                "| `{}` | {} | {} | {} | **{}** | {:.1} | {}{} |",
                &row.sha[..8],
                row.projects,
                row.stale,
                row.rebuilt,
                avoided,
                row.micros as f64 / 1_000_000.0,
                subject,
                note
            );
        }

        // Which projects moved, per commit. A row where the count surprises is
        // a row to read rather than trust, and the count alone cannot be read.
        let moved: Vec<&GraphRow> = self
            .rows
            .iter()
            .skip(1)
            .filter(|r| r.measurable() && !r.rebuilt_names.is_empty())
            .collect();
        if !moved.is_empty() {
            let _ = writeln!(s);
            let _ = writeln!(s, "## What moved, after the baseline");
            let _ = writeln!(s);
            for row in moved {
                let _ = writeln!(
                    s,
                    "- `{}` — {}",
                    &row.sha[..8],
                    row.rebuilt_names.join(", ")
                );
            }
        }
        s
    }

    pub fn summary(&self) -> String {
        let mut s = String::new();
        let measured: Vec<&GraphRow> = self.rows.iter().filter(|r| r.measurable()).collect();
        let skipped = self.rows.len() - measured.len();

        if measured.is_empty() {
            let _ = writeln!(s, "Nothing measurable. No number, so no claim.");
            return s;
        }

        // The first measurable commit builds everything because the shelf is
        // empty. Folding that into the total would report the cost of a cold
        // catalogue as if it were the steady state, so it is separated.
        let (baseline, rest) = measured.split_at(1);
        let stale: usize = rest.iter().map(|r| r.stale).sum();
        let rebuilt: usize = rest.iter().map(|r| r.rebuilt).sum();

        let _ = writeln!(s, "commits replayed        : {}", self.rows.len());
        let _ = writeln!(s, "not measurable          : {skipped}");
        let _ = writeln!(
            s,
            "projects in the graph   : {}",
            measured.iter().map(|r| r.projects).max().unwrap_or(0)
        );
        let _ = writeln!(
            s,
            "baseline commit         : {} of {} rebuilt, with an empty shelf",
            baseline[0].rebuilt, baseline[0].projects
        );
        let _ = writeln!(s);
        let _ = writeln!(s, "over the {} commits after it:", rest.len());
        let _ = writeln!(s, "  the timestamp rule rebuilds : {stale} project-builds");
        let _ = writeln!(s, "  identity rebuilds           : {rebuilt}");
        let _ = writeln!(s, "  avoided                     : {}", stale.saturating_sub(rebuilt));

        if stale > 0 {
            let pct = (stale.saturating_sub(rebuilt)) as f64 / stale as f64 * 100.0;
            let _ = writeln!(s);
            let _ = writeln!(
                s,
                "{pct:.0}% of the dependent rebuilds the timestamp rule would do were avoided."
            );
        } else {
            let _ = writeln!(s);
            let _ = writeln!(
                s,
                "The timestamp rule would rebuild nothing over these commits, so there was"
            );
            let _ = writeln!(s, "nothing to avoid. No number, so no claim.");
        }
        s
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
