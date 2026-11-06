//! How many compilers to run, from what the machine says it is.
//!
//! # Why this was deferred seven times, and what changed
//!
//! Every plan from 1 to 6 put the scheduler on the list and took it off again,
//! with the same sentence: **scheduling cannot change a ratio.** That is still
//! true. `D < C(1 - R/S)` is about the cost of a derivation against the cost of
//! a compile, and running four compilers instead of two changes neither side.
//! Nothing in this module moves the inequality, and nothing in it computes,
//! reads or influences a key.
//!
//! What changed is that there is finally something to schedule *from*.
//! [040](../experiments/040-the-machine-measured/RESULT.md) made
//! `assessments.rs` measure rather than read: the cache hierarchy and what
//! shares it, memory copy bandwidth, and what a stat and a 64 KB read cost in a
//! named directory. Before that, a scheduler would have been guessing - and a
//! guess dressed as a plan is worse than no plan, because it reads as a
//! measurement.
//!
//! # What it decides, and what it refuses to decide
//!
//! It decides **one number**: how many units to compile at once. It derives
//! that from physical cores, never from logical ones, for a reason 040
//! measured on this machine:
//!
//! ```text
//! cache.l1.data  48K shared by cpu 0-1
//! cpu.logical    8
//! cpu.physical   4
//! cpu.smt        on
//! ```
//!
//! Two logical CPUs share one L1. A second compiler on the same core does not
//! get a second cache, and compilation is memory bound - so the eighth job on
//! an SMT pair buys far less than the fourth, while costing a full process's
//! memory. Starting from 4 rather than 8 is a statement about the measured
//! topology and not a convention.
//!
//! It refuses to decide two things:
//!
//! - **It never overrides a number a person gave.** `--jobs 8` means 8. The
//!   plan says what it would have chosen and why, and then does as it is told.
//! - **It never moves work.** When the project sits on a filesystem that
//!   040 classified `IMPOSED` - a translation layer charging 391 microseconds
//!   for a stat that costs 1 on the local disk - this module says so and
//!   proposes moving it. 039 measured that move at **9x** on libuv before any
//!   cache was involved, and it is still a person's decision, exactly as
//!   `assessments.rs` lifts nothing.

use crate::assessments::{Description, Limit};

/// How many compilers to run, and why.
#[derive(Debug, Clone)]
pub struct Plan {
    /// The number to use.
    pub jobs: usize,
    /// What this number was chosen from, in the order the rules applied.
    pub reasons: Vec<String>,
    /// Imposed limits that would make this build faster if lifted. Proposed,
    /// never acted on.
    pub proposals: Vec<String>,
    /// True when `asked` decided it and the plan is only an opinion.
    pub overridden: bool,
}

impl Plan {
    /// One line for a build's output.
    pub fn line(&self) -> String {
        let mut s = format!("schedule\tjobs={}", self.jobs);
        if self.overridden {
            s.push_str("\tasked");
        }
        for r in &self.reasons {
            s.push_str("\t");
            s.push_str(r);
        }
        s
    }
}

/// The value of a named resource, if it is there.
fn value<'a>(d: &'a Description, name: &str) -> Option<&'a str> {
    d.resources
        .iter()
        .find(|r| r.name == name)
        .map(|r| r.value.as_str())
}

fn number(d: &Description, name: &str) -> Option<usize> {
    value(d, name)?.trim().parse().ok()
}

/// How many units to compile at once on this machine.
///
/// `units` is how many there are to do; `asked` is what a person said, if they
/// said anything.
pub fn plan(d: &Description, units: usize, asked: Option<usize>) -> Plan {
    let mut reasons = Vec::new();
    let mut proposals = Vec::new();

    // A FACT, NOT A READING. `cpu.physical` is read out of the topology; it
    // does not move when the machine gets busy, which is why it can be the
    // basis of a decision at all.
    let physical = number(d, "cpu.physical");
    let logical = number(d, "cpu.logical");
    let mut jobs = match (physical, logical) {
        (Some(p), _) if p > 0 => {
            reasons.push(format!("physical={p}"));
            p
        }
        (_, Some(l)) if l > 0 => {
            // Said plainly: this is the weaker basis, because an SMT sibling
            // shares a cache rather than adding one.
            reasons.push(format!("logical={l}, physical unmeasured"));
            l
        }
        _ => {
            reasons.push("no core count measured, so one at a time".into());
            1
        }
    };

    // Never more processes than there is work for them.
    if units > 0 && jobs > units {
        reasons.push(format!("units={units}"));
        jobs = units;
    }
    if jobs == 0 {
        jobs = 1;
    }

    // What each job gets of the last level cache, for the person reading the
    // line. Not used to reduce the number: this module has measured no
    // per-compile working set, and reducing jobs on a figure it has not
    // measured would be the guess this file exists to avoid.
    if let Some(l3) = d
        .resources
        .iter()
        .find(|r| r.name.starts_with("cache.l3"))
        .map(|r| r.value.clone())
    {
        if let Some(kib) = l3
            .split_whitespace()
            .next()
            .and_then(|s| s.trim_end_matches('K').parse::<usize>().ok())
        {
            reasons.push(format!("l3_kib_per_job={}", kib / jobs.max(1)));
        }
    }

    // THE ONE THING WORTH SAYING ABOUT WHERE THE WORK IS.
    //
    // 039 compiled the same libuv unit at 893 ms on a 9p mount and 100 ms on
    // the local disk, with byte-identical objects. 040 measured the cause
    // directly - 391 microseconds for a stat against 1 - and classified it
    // imposed. No number of jobs fixes that, and a scheduler that stayed quiet
    // about it would be hiding the largest available saving behind the
    // smallest one.
    for r in &d.resources {
        if r.name.starts_with("fs.") && r.name.ends_with(".stat_us") {
            if let Limit::Imposed(why) = &r.limit {
                proposals.push(format!("{}: {} us - {}", r.name, r.value, why));
            }
        }
    }

    match asked {
        Some(n) if n > 0 => Plan {
            jobs: n,
            reasons,
            proposals,
            overridden: true,
        },
        _ => Plan {
            jobs,
            reasons,
            proposals,
            overridden: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assessments::Resource;

    fn machine(rows: Vec<Resource>) -> Description {
        Description { resources: rows }
    }

    fn fact(name: &str, value: &str) -> Resource {
        Resource {
            name: name.into(),
            value: value.into(),
            limit: Limit::Physical("silicon".into()),
            class: None,
        }
    }

    #[test]
    fn the_number_comes_from_physical_cores_and_not_logical_ones() {
        // 040 measured this machine: 8 logical, 4 physical, SMT on, and two
        // logical CPUs sharing one L1. A job per logical CPU would put two
        // compilers on one cache.
        let d = machine(vec![fact("cpu.logical", "8"), fact("cpu.physical", "4")]);
        let p = plan(&d, 40, None);
        assert_eq!(p.jobs, 4);
        assert!(p.reasons.iter().any(|r| r == "physical=4"));
    }

    #[test]
    fn logical_cores_are_used_when_physical_ones_were_not_measured_and_it_says_so() {
        let d = machine(vec![fact("cpu.logical", "8")]);
        let p = plan(&d, 40, None);
        assert_eq!(p.jobs, 8);
        assert!(p.reasons.iter().any(|r| r.contains("physical unmeasured")));
    }

    #[test]
    fn there_are_never_more_compilers_than_units() {
        let d = machine(vec![fact("cpu.physical", "4")]);
        assert_eq!(plan(&d, 2, None).jobs, 2);
        assert_eq!(plan(&d, 1, None).jobs, 1);
    }

    #[test]
    fn a_machine_that_measured_nothing_still_builds() {
        let p = plan(&machine(vec![]), 10, None);
        assert_eq!(p.jobs, 1);
        assert!(p.reasons.iter().any(|r| r.contains("one at a time")));
    }

    #[test]
    fn a_number_a_person_gave_is_never_overridden() {
        let d = machine(vec![fact("cpu.physical", "4")]);
        let p = plan(&d, 40, Some(12));
        assert_eq!(p.jobs, 12);
        assert!(p.overridden);
        // And the plan still says what it would have chosen.
        assert!(p.reasons.iter().any(|r| r == "physical=4"));
    }

    #[test]
    fn a_translated_filesystem_is_proposed_and_not_acted_on() {
        // The rule `assessments.rs` holds to: measure, classify, propose.
        let mut rows = vec![fact("cpu.physical", "4")];
        rows.push(Resource {
            name: "fs.work.stat_us".into(),
            value: "391".into(),
            limit: Limit::Imposed("a stat costs 391 us".into()),
            class: Some("translated".into()),
        });
        let d = machine(rows);
        let p = plan(&d, 40, None);
        assert_eq!(p.jobs, 4, "the job count must not change because of this");
        assert_eq!(p.proposals.len(), 1);
        assert!(p.proposals[0].contains("391"));
    }

    #[test]
    fn a_local_filesystem_proposes_nothing() {
        let mut rows = vec![fact("cpu.physical", "4")];
        rows.push(Resource {
            name: "fs.work.stat_us".into(),
            value: "1".into(),
            limit: Limit::Unrestricted,
            class: Some("local".into()),
        });
        let p = plan(&machine(rows), 40, None);
        assert!(p.proposals.is_empty());
    }

    #[test]
    fn the_last_level_cache_per_job_is_reported_and_decides_nothing() {
        let d = machine(vec![
            fact("cpu.physical", "4"),
            fact("cache.l3.unified", "12288K shared by cpu 0-7"),
        ]);
        let p = plan(&d, 40, None);
        assert_eq!(p.jobs, 4);
        assert!(p.reasons.iter().any(|r| r == "l3_kib_per_job=3072"));
    }
}
