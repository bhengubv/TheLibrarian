//! Marginalia — every measurement, bound to the state it was taken in.
//!
//! In Timbuktu a manuscript carried its accumulated corrections, and the next
//! copyist inherited them. The annotation travelled with the work.
//!
//! The failure this prevents is specific and quiet: numbers taken on a capped
//! machine and numbers taken on an uncapped one, averaged together, producing a
//! dataset that is worthless while still looking usable. A measurement without
//! its machine state is not a measurement.
//!
//! The ledger is append-only text. A measurement is never edited, because a
//! correction is itself a measurement — recorded after, not instead.
//!
//! This is the one place a clock is read, and it is read as *provenance*, never
//! to decide whether work is needed. When a thing was measured is a fact about
//! the measurement. It is never a fact about the work.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::identity::Identity;

const LEDGER_SCHEME: &str = "librarian-marginalia-v1";

/// One recorded number, with everything needed to know whether it may be
/// compared with another.
pub struct Measurement {
    /// What was measured, e.g. `build.wall_ms`.
    pub metric: String,
    pub value: String,
    /// What was being done. A number without its workload means nothing —
    /// the graphics unlock moved compute-bound work by a third and
    /// bandwidth-bound work not at all.
    pub workload: String,
    /// The machine, as Assessments described it.
    pub machine: Identity,
    /// The work this concerns, if it concerns one.
    pub work: Option<Identity>,
    /// Toolchain, flags, collection version — anything that would make two
    /// numbers incomparable.
    pub context: Vec<(String, String)>,
}

impl Measurement {
    pub fn new(
        metric: impl Into<String>,
        value: impl Into<String>,
        workload: impl Into<String>,
        machine: Identity,
    ) -> Self {
        Measurement {
            metric: metric.into(),
            value: value.into(),
            workload: workload.into(),
            machine,
            work: None,
            context: Vec::new(),
        }
    }

    pub fn about(mut self, work: Identity) -> Self {
        self.work = Some(work);
        self
    }

    pub fn with(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.context.push((key.into(), value.into()));
        self
    }

    /// One record, as a block of labelled lines.
    fn render(&self, taken_at: u64) -> String {
        let mut context = self.context.clone();
        context.sort();
        let mut s = String::new();
        let _ = writeln!(s, "--");
        let _ = writeln!(s, "metric\t{}", self.metric);
        let _ = writeln!(s, "value\t{}", self.value);
        let _ = writeln!(s, "workload\t{}", self.workload);
        let _ = writeln!(s, "machine\t{}", self.machine.full());
        match &self.work {
            Some(w) => {
                let _ = writeln!(s, "work\t{}", w.full());
            }
            None => {
                let _ = writeln!(s, "work\t-");
            }
        }
        for (k, v) in context {
            let _ = writeln!(s, "context\t{k}\t{v}");
        }
        // Provenance of the measurement, not an input to any decision.
        let _ = writeln!(s, "taken_at\t{taken_at}");
        s
    }
}

pub struct Ledger {
    path: PathBuf,
}

impl Ledger {
    pub fn at(path: impl Into<PathBuf>) -> Ledger {
        Ledger { path: path.into() }
    }

    /// Append one measurement. Creates the ledger with its scheme line if it
    /// does not exist.
    pub fn record(&self, m: &Measurement) -> io::Result<()> {
        self.record_at(m, now())
    }

    fn record_at(&self, m: &Measurement, taken_at: u64) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut text = if self.path.exists() {
            String::new()
        } else {
            format!("{LEDGER_SCHEME}\n")
        };
        text.push_str(&m.render(taken_at));

        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        f.write_all(text.as_bytes())
    }

    /// How many measurements are held. Cheap, and enough to tell whether a run
    /// recorded anything at all.
    pub fn count(&self) -> usize {
        std::fs::read_to_string(&self.path)
            .map(|t| t.lines().filter(|l| *l == "--").count())
            .unwrap_or(0)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::hash_bytes;

    fn scratch(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("librarian-marg-{name}"));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn a_measurement_carries_its_machine() {
        let dir = scratch("machine");
        let ledger = Ledger::at(dir.join("ledger.txt"));
        let machine = hash_bytes(b"capped");
        ledger
            .record(&Measurement::new("build.wall_ms", "6199", "Library.csproj", machine.clone()))
            .unwrap();
        let text = std::fs::read_to_string(ledger.path()).unwrap();
        assert!(text.contains(machine.full()));
        assert!(text.contains("workload\tLibrary.csproj"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_ledger_appends_and_never_rewrites() {
        let dir = scratch("append");
        let ledger = Ledger::at(dir.join("ledger.txt"));
        let m = hash_bytes(b"m");
        ledger.record(&Measurement::new("a", "1", "w", m.clone())).unwrap();
        let after_one = std::fs::read_to_string(ledger.path()).unwrap();
        ledger.record(&Measurement::new("b", "2", "w", m)).unwrap();
        let after_two = std::fs::read_to_string(ledger.path()).unwrap();
        assert!(after_two.starts_with(&after_one), "earlier record was rewritten");
        assert_eq!(ledger.count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_scheme_line_is_written_once() {
        let dir = scratch("scheme");
        let ledger = Ledger::at(dir.join("ledger.txt"));
        let m = hash_bytes(b"m");
        for _ in 0..3 {
            ledger.record(&Measurement::new("a", "1", "w", m.clone())).unwrap();
        }
        let text = std::fs::read_to_string(ledger.path()).unwrap();
        assert_eq!(text.matches(LEDGER_SCHEME).count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn context_is_sorted_so_records_compare() {
        let dir = scratch("sorted");
        let ledger = Ledger::at(dir.join("ledger.txt"));
        let m = hash_bytes(b"m");
        ledger
            .record(
                &Measurement::new("a", "1", "w", m)
                    .with("z", "last")
                    .with("a", "first"),
            )
            .unwrap();
        let text = std::fs::read_to_string(ledger.path()).unwrap();
        let a = text.find("context\ta\t").unwrap();
        let z = text.find("context\tz\t").unwrap();
        assert!(a < z);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_absent_ledger_counts_zero_rather_than_failing() {
        assert_eq!(Ledger::at(scratch("absent").join("nope.txt")).count(), 0);
    }
}
