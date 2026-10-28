//! Benchmarking — gate 2, and the number principle 9 has been missing.
//!
//! Every figure this project produced in its first four commits was a single
//! run. Each result said so, which was honest, and saying so is not the same as
//! fixing it: the honest label was doing the work the measurement should have
//! been doing. [BENCHMARKING.md](../docs/BENCHMARKING.md) requires N runs with
//! the distribution reported, the machine state recorded at both ends of every
//! run, and nothing discarded silently.
//!
//! So three rules are structural here rather than left to the caller:
//!
//! - A distribution needs at least two runs. One run produces no distribution,
//!   and this module returns `None` rather than a mean of one.
//! - A run that did not do what the arm asked for is **discarded with its
//!   reason attached** and still printed. A dataset of only the runs that
//!   behaved is the flattering lie Marginalia exists to prevent.
//! - Volatile machine state is probed before and after each run. A run whose
//!   state moved is flagged, never dropped: discarding unstable runs would
//!   quietly select for the quiet ones and report a spread the machine does not
//!   actually have.
//!
//! Gate 3 — two axes — is satisfied by construction on the recognition path and
//! not by anything here. What comes off the shelf is the byte-identical
//! artifact the real compiler produced, so the quality of the output cannot
//! have changed. That is a proof rather than a measurement, and it expires the
//! moment this project generates anything itself.

use std::io;
use std::path::{Path, PathBuf};

use crate::assessments;
use crate::build::{self, Phases};
use crate::catalogue::Catalogue;

/// One measured run of one invocation.
pub struct Run {
    pub micros: u128,
    pub phases: Phases,
    /// Why this run is excluded from the distribution, if it is.
    ///
    /// This is the only record of what the run did, deliberately: storing the
    /// verdict as well would be two fields that have to agree, and the day they
    /// disagree the report is wrong in a way nobody can see.
    pub discarded: Option<String>,
    /// True when the volatile state moved between the start and the end.
    pub state_moved: bool,
}

/// What N runs actually say.
pub struct Distribution {
    pub used: usize,
    pub min: u128,
    pub median: u128,
    pub max: u128,
    /// Median of each phase, so the overhead can be read as well as the total.
    pub phases: Phases,
}

impl Distribution {
    /// Spread as a share of the median. The one number that says whether the
    /// median deserves to be quoted at all.
    pub fn spread_pct(&self) -> f64 {
        if self.median == 0 {
            return 0.0;
        }
        (self.max - self.min) as f64 / self.median as f64 * 100.0
    }

    /// `None` from fewer than two usable runs. A single run is not a
    /// measurement, and dressing one up as a distribution of one would be the
    /// exact thing gate 2 exists to stop.
    pub fn of(runs: &[Run]) -> Option<Distribution> {
        let kept: Vec<&Run> = runs.iter().filter(|r| r.discarded.is_none()).collect();
        if kept.len() < 2 {
            return None;
        }
        let mut totals: Vec<u128> = kept.iter().map(|r| r.micros).collect();
        totals.sort_unstable();
        Some(Distribution {
            used: kept.len(),
            min: totals[0],
            median: median(&totals),
            max: totals[totals.len() - 1],
            phases: Phases {
                identify: median_of(&kept, |p| p.identify),
                recall: median_of(&kept, |p| p.recall),
                transfer: median_of(&kept, |p| p.transfer),
                compile: median_of(&kept, |p| p.compile),
            },
        })
    }
}

fn median(sorted: &[u128]) -> u128 {
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2
    }
}

fn median_of(runs: &[&Run], field: impl Fn(&Phases) -> u128) -> u128 {
    let mut v: Vec<u128> = runs.iter().map(|r| field(&r.phases)).collect();
    v.sort_unstable();
    median(&v)
}

/// N runs of one question, with everything gate 2 asks for attached.
pub struct Series {
    pub what: String,
    pub runs: Vec<Run>,
    pub distribution: Option<Distribution>,
    /// The volatile state as it was before the first run.
    pub state: Vec<(String, String)>,
}

impl Series {
    pub fn discarded(&self) -> Vec<(usize, &str)> {
        self.runs
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.discarded.as_deref().map(|why| (i + 1, why)))
            .collect()
    }

    pub fn unstable(&self) -> usize {
        self.runs.iter().filter(|r| r.state_moved).count()
    }
}

/// Run one invocation and measure it, probing the machine at both ends.
fn once(csproj: &Path, catalogue: &Path, want_recognised: bool) -> io::Result<Run> {
    let before = assessments::volatile_state();
    let outcomes = build::run(csproj, catalogue)?;
    let after = assessments::volatile_state();

    let micros = outcomes.iter().map(|o| o.micros).sum();
    let phases = outcomes
        .iter()
        .fold(Phases::default(), |acc, o| acc.plus(o.phases));
    let recognised = outcomes.iter().all(|o| o.recognised);

    // The arm asked a specific question. A run that answered a different one is
    // not a slow or fast data point, it is a different measurement, and
    // averaging it in would be the quiet kind of wrong.
    let discarded = if recognised != want_recognised {
        Some(format!(
            "asked for {}, got {} — not the same work",
            if want_recognised { "a recognition" } else { "a compile" },
            if recognised { "a recognition" } else { "a compile" },
        ))
    } else {
        None
    };

    Ok(Run {
        micros,
        phases,
        discarded,
        state_moved: before != after,
    })
}

/// Compiling the same work N times, with a cold shelf each run.
///
/// Cold by giving each run its own catalogue rather than by perturbing the
/// source: changing the input would measure N different pieces of work, and
/// then the two arms would not be a pair. The Description is saved into each
/// one, so the identity — and therefore the work — is the same in both arms.
pub fn compile_series(csproj: &Path, runs: usize, scratch: &Path) -> io::Result<Series> {
    let state = assessments::volatile_state();
    let description = assessments::assess();
    let mut out = Vec::new();

    for i in 0..runs {
        let cold = scratch.join(format!("cold-{i}"));
        let _ = std::fs::remove_dir_all(&cold);
        description.save(&cold)?;
        out.push(once(csproj, &cold, false)?);
        let _ = std::fs::remove_dir_all(&cold);
    }

    Ok(Series {
        what: "compile (cold shelf each run)".into(),
        distribution: Distribution::of(&out),
        runs: out,
        state,
    })
}

/// Recognising the same work N times, against a shelf that already holds it.
///
/// One warming run first, which is not measured: it is a compile, and counting
/// it would put a compile in the recognition distribution.
pub fn recognise_series(csproj: &Path, catalogue: &Path, runs: usize) -> io::Result<Series> {
    let state = assessments::volatile_state();
    build::run(csproj, catalogue)?;

    let mut out = Vec::new();
    for _ in 0..runs {
        out.push(once(csproj, catalogue, true)?);
    }

    Ok(Series {
        what: "recognise (warm shelf)".into(),
        distribution: Distribution::of(&out),
        runs: out,
        state,
    })
}

/// Principle 9, as a verdict rather than an impression.
pub struct Shelf {
    pub bytes: u64,
    pub works: usize,
    pub objects: usize,
    /// Median cost of consulting the shelf and taking the result from it.
    pub consult_us: u128,
    /// Median cost of doing the work instead.
    pub compile_us: u128,
    /// What our own bookkeeping cost on a compile, which is the part of
    /// principle 9 that applies even when nothing is recognised.
    pub overhead_on_compile_us: u128,
}

impl Shelf {
    pub fn read(
        catalogue: &Path,
        compile: &Distribution,
        recognise: &Distribution,
    ) -> Shelf {
        let c = Catalogue::open(catalogue);
        let (works, objects) = c.held();
        Shelf {
            bytes: c.size_on_disk(),
            works,
            objects,
            consult_us: recognise.median,
            compile_us: compile.median,
            overhead_on_compile_us: compile.phases.overhead(),
        }
    }

    /// How many times cheaper consulting the shelf is than doing the work.
    pub fn cheaper_by(&self) -> f64 {
        if self.consult_us == 0 {
            return f64::INFINITY;
        }
        self.compile_us as f64 / self.consult_us as f64
    }

    pub fn saved_us(&self) -> i128 {
        self.compile_us as i128 - self.consult_us as i128
    }

    pub fn bytes_per_work(&self) -> u64 {
        if self.works == 0 {
            return 0;
        }
        self.bytes / self.works as u64
    }

    /// Bytes held for each second of compiling avoided. Not a pass or a fail —
    /// a figure for a reader to judge against what a second of their time and
    /// their disk is worth.
    pub fn bytes_per_second_saved(&self) -> f64 {
        let saved = self.saved_us();
        if saved <= 0 {
            return f64::INFINITY;
        }
        self.bytes as f64 / (saved as f64 / 1_000_000.0)
    }

    /// The whole of principle 9 in one word.
    ///
    /// It fails if consulting the shelf costs as much as the work it replaces.
    /// It also fails if our bookkeeping on a plain compile — hashing inputs,
    /// storing outputs, with nothing recognised — is a material share of the
    /// build, because that cost is paid by every user who never gets a hit, and
    /// principle 8 promises them the status quo rather than a tax.
    pub fn verdict(&self) -> (bool, String) {
        if self.consult_us >= self.compile_us {
            return (
                false,
                format!(
                    "consulting costs {} ms against {} ms to do the work",
                    self.consult_us, self.compile_us
                ),
            );
        }
        let tax = if self.compile_us == 0 {
            0.0
        } else {
            self.overhead_on_compile_us as f64 / self.compile_us as f64 * 100.0
        };
        if tax > 25.0 {
            return (
                false,
                format!("bookkeeping is {tax:.1}% of a build that recognises nothing"),
            );
        }
        (
            true,
            format!(
                "consulting is {:.1}x cheaper than the work, and costs a miss {tax:.1}%",
                self.cheaper_by()
            ),
        )
    }
}

/// Microseconds as milliseconds, to one decimal.
///
/// Everything is measured in microseconds and reported in milliseconds, because
/// the two ends of what this project compares are four orders of magnitude
/// apart. At a median of 8 ms, whole-millisecond resolution quantises a figure
/// to within 12% of itself, and then the reported spread is the clock's and not
/// the machine's.
pub fn ms(micros: u128) -> String {
    format!("{:.1}", micros as f64 / 1000.0)
}

/// Somewhere to put the cold catalogues the compile arm needs.
pub fn scratch() -> PathBuf {
    std::env::temp_dir().join("librarian-measure")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(micros: u128, discarded: Option<&str>) -> Run {
        Run {
            micros,
            phases: Phases {
                identify: micros / 10,
                recall: 1,
                transfer: micros / 5,
                compile: 0,
            },
            discarded: discarded.map(|s| s.to_string()),
            state_moved: false,
        }
    }

    #[test]
    fn a_single_run_is_not_a_distribution() {
        assert!(Distribution::of(&[run(100, None)]).is_none());
        assert!(Distribution::of(&[]).is_none());
    }

    #[test]
    fn the_distribution_is_the_order_statistics_not_a_mean() {
        // A mean of these is 220, which no run resembles. The median does not
        // flatter the outlier and the spread exposes it.
        let runs = vec![run(100, None), run(110, None), run(850, None)];
        let d = Distribution::of(&runs).unwrap();
        assert_eq!((d.min, d.median, d.max), (100, 110, 850));
        assert!(d.spread_pct() > 600.0, "{}", d.spread_pct());
    }

    #[test]
    fn an_even_number_of_runs_takes_the_middle_pair() {
        let runs = vec![run(10, None), run(20, None), run(30, None), run(40, None)];
        assert_eq!(Distribution::of(&runs).unwrap().median, 25);
    }

    #[test]
    fn identical_runs_have_no_spread() {
        let runs = vec![run(250, None), run(250, None), run(250, None)];
        assert_eq!(Distribution::of(&runs).unwrap().spread_pct(), 0.0);
    }

    #[test]
    fn a_discarded_run_leaves_the_distribution_but_not_the_record() {
        let runs = vec![
            run(100, None),
            run(9000, Some("asked for a recognition, got a compile")),
            run(104, None),
        ];
        let d = Distribution::of(&runs).unwrap();
        assert_eq!(d.used, 2, "the discarded run must not be averaged in");
        assert_eq!(d.max, 104);

        let s = Series {
            what: "test".into(),
            distribution: Distribution::of(&runs),
            runs,
            state: Vec::new(),
        };
        assert_eq!(s.discarded().len(), 1, "but it must still be reported");
        assert_eq!(s.discarded()[0].0, 2, "by run number");
    }

    #[test]
    fn discarding_everything_yields_no_number_rather_than_a_zero() {
        let runs = vec![run(100, Some("wrong arm")), run(110, Some("wrong arm"))];
        assert!(
            Distribution::of(&runs).is_none(),
            "no measurement means the test was wrong, not that the answer is 0"
        );
    }

    #[test]
    fn principle_nine_fails_when_consulting_costs_as_much_as_the_work() {
        let slow = Distribution::of(&[run(500_000, None), run(500_000, None)]).unwrap();
        let shelf = Shelf {
            bytes: 1_000_000,
            works: 10,
            objects: 12,
            consult_us: 500_000,
            compile_us: 500_000,
            overhead_on_compile_us: 10_000,
        };
        let _ = slow;
        let (pass, why) = shelf.verdict();
        assert!(!pass, "{why}");
        assert!(why.contains("consulting costs"), "{why}");
    }

    #[test]
    fn principle_nine_fails_when_a_miss_is_taxed() {
        // Nothing recognised, and a third of the build spent on our own
        // bookkeeping. Principle 8 promises a cold catalogue behaves like the
        // status quo, and a third is not that.
        let shelf = Shelf {
            bytes: 1_000_000,
            works: 10,
            objects: 12,
            consult_us: 100_000,
            compile_us: 3_000_000,
            overhead_on_compile_us: 1_000_000,
        };
        let (pass, why) = shelf.verdict();
        assert!(!pass, "{why}");
        assert!(why.contains("bookkeeping"), "{why}");
    }

    #[test]
    fn principle_nine_passes_when_the_shelf_is_plainly_cheaper() {
        let shelf = Shelf {
            bytes: 112_300,
            works: 14,
            objects: 19,
            consult_us: 8_000,
            compile_us: 5_557_000,
            overhead_on_compile_us: 27_000,
        };
        let (pass, _) = shelf.verdict();
        assert!(pass);
        assert_eq!(shelf.bytes_per_work(), 8021);
        assert!((shelf.cheaper_by() - 694.6).abs() < 0.5, "{}", shelf.cheaper_by());
    }

    #[test]
    fn a_shelf_that_saves_nothing_reports_an_infinite_price() {
        // Guards the division: saving zero seconds must not read as a bargain.
        let shelf = Shelf {
            bytes: 1_000,
            works: 1,
            objects: 1,
            consult_us: 300_000,
            compile_us: 300_000,
            overhead_on_compile_us: 1_000,
        };
        assert!(shelf.bytes_per_second_saved().is_infinite());
    }
}
