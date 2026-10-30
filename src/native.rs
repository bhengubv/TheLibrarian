//! The native build path: recognise what is held, compile the rest, and put the
//! expensive bookkeeping where nobody is waiting.
//!
//! Plan 3 item A. [Experiment 011](../experiments/011-when-to-derive/RESULT.md)
//! left one measured failure behind: a cold C build costs about 90% extra,
//! because a declaration-level key costs a compiler process to derive and
//! [013](../experiments/013-concurrency/RESULT.md) showed parallelism does not
//! change that ratio.
//!
//! The observation this module is built on is that **a cold build does not need
//! those keys**. It compiles every unit regardless; the keys decide nothing
//! during it. They are needed by the *next* build. So the question is not how to
//! derive a key cheaply — 011 established there is no cheap way — but when to
//! derive it at all.
//!
//! ## When deriving a key can help, and when it cannot
//!
//! Deriving costs most of a compile and only saves anything if the key **hits**:
//! if this unit was recorded before under the same key. So:
//!
//! | Situation | What to do | Why |
//! | --- | --- | --- |
//! | The fingerprint hits | Recognise | Free: a file hash and two reads |
//! | Fingerprint misses, unit recorded before | Derive | A header probably moved, and this unit may be untouched by it. 011 measured this paying |
//! | Fingerprint misses, unit never recorded | **Compile** | There is nothing for a key to hit. Deriving is pure waste |
//!
//! The third row is the cold build, and it is the whole saving. The key for a
//! unit compiled this way still has to be recorded for next time, and that
//! recording is what moves off the critical path.
//!
//! ## What this does not claim
//!
//! It **moves** the work rather than removing it. Total processor time still
//! rises by roughly what 011 measured; it simply happens after the last object
//! is on disk. On a build server that is free. On a laptop it is heat and
//! battery, so [`Outcome`] reports both numbers and the experiment over this
//! quotes both. Reporting only the wall time would be gate 3 — two axes —
//! failing in a new costume.
//!
//! The deferred work also runs to completion before this function returns. It
//! is deferred past the objects, not past the command, so an interrupted build
//! loses it and the next build pays full price rather than serving something
//! stale. Safe, and not yet the durable background worker the plan asks for.

use std::io;
use std::path::{Path, PathBuf};

use crate::catalogue::{Catalogue, Recall};
use crate::identity::{hash_bytes, Identity};
use crate::interface::{self, Headers};
use crate::units::{self, Toolchain};

/// Where a unit's key came from, and what happened to the unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// Taken off the shelf. Nothing was compiled.
    Recognised,
    /// Compiled, because nothing held matched it.
    Compiled,
}

/// When to spend a compiler process deriving a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Policy {
    /// Derive whenever the cheap fingerprint misses, before deciding whether to
    /// compile. What experiment 011 measured, and what costs 90% on a cold
    /// build where no key can possibly hit.
    Eager,
    /// Derive only when it could hit. A unit never recorded before is compiled
    /// at once and its key is derived afterwards, off the critical path.
    Deferred,
    /// Compile everything and remember nothing. The status quo, run through
    /// exactly this code so a baseline is not a different program.
    ///
    /// Needed because the first version of experiment 014 compared the
    /// librarian's in-process batch against a bash loop spawning one clang per
    /// unit, and MSYS fork overhead made the baseline about 37 ms a unit slower
    /// than the work. The deferred policy came out *faster* than the status quo,
    /// which is not a result, it is a broken comparison. The same flaw is in
    /// experiment 011, where it understated the cold tax.
    Compile,
}

impl Policy {
    pub fn name(&self) -> &'static str {
        match self {
            Policy::Eager => "eager",
            Policy::Deferred => "deferred",
            Policy::Compile => "compile",
        }
    }

    pub fn parse(s: &str) -> Option<Policy> {
        match s {
            "eager" => Some(Policy::Eager),
            "deferred" => Some(Policy::Deferred),
            "compile" => Some(Policy::Compile),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct UnitOutcome {
    pub source: PathBuf,
    pub verdict: Verdict,
    /// True when a compiler process was spent deriving this unit's key before
    /// the build could proceed.
    pub derived_on_path: bool,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub units: Vec<UnitOutcome>,
    /// Wall time to the last object being on disk. The number principle 8 is
    /// about: the build somebody waits for.
    pub wall_us: u128,
    /// Wall time of the bookkeeping that followed it. Reported, never folded in.
    pub deferred_us: u128,
    pub policy: Policy,
}

impl Outcome {
    pub fn recognised(&self) -> usize {
        self.units.iter().filter(|u| u.verdict == Verdict::Recognised).count()
    }

    pub fn compiled(&self) -> usize {
        self.units.iter().filter(|u| u.verdict == Verdict::Compiled).count()
    }

    pub fn derived_on_path(&self) -> usize {
        self.units.iter().filter(|u| u.derived_on_path).count()
    }

    /// Everything the machine did, whether or not anybody waited for it.
    pub fn total_us(&self) -> u128 {
        self.wall_us + self.deferred_us
    }
}

const FINGERPRINTS: &str = "unit-fingerprints";
/// One note per unit, so a cold build can tell "never recorded" from "recorded
/// and something moved" without asking a compiler which it is.
const SEEN: &str = "unit-seen";
/// The project files each unit read, last time a compiler told us.
///
/// Keyed on the unit's *name* rather than on its contents, because the point is
/// to know what a unit reads **before** hashing anything — a fingerprint over
/// the right headers cannot be computed from the headers it is trying to pick.
///
/// Experiment 019 is why this exists. Without it the fingerprint covers every
/// header in the tree, and 47% of a replay's wall time went on four commits
/// where a header nothing read had moved. One of them, five files of unix-only
/// code, spent 50.9 seconds to avoid nothing.
const CLOSURES: &str = "unit-closures";

/// What identifies this unit across builds, independent of its contents.
///
/// Not the fingerprint: that moves whenever any byte moves, which is the point
/// of it. This is the unit's name in the declared environment, so a lookup
/// answers "have we ever recorded this unit, under these flags, on this
/// machine?".
fn unit_name(source: &Path, toolchain: &Toolchain, machine: &Option<Identity>) -> Identity {
    let mut s = String::from("librarian-unit-name-v1\n");
    s.push_str(&source.to_string_lossy().replace('\\', "/"));
    s.push('\n');
    s.push_str(&toolchain.cc);
    s.push('\n');
    s.push_str(&toolchain.version());
    s.push('\n');
    s.push_str(&toolchain.flags.join(" "));
    s.push('\n');
    s.push_str(match machine {
        Some(m) => m.full(),
        None => "unmeasured",
    });
    hash_bytes(s.as_bytes())
}

fn object_of(source: &Path) -> String {
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "unit".to_string());
    format!("obj/{stem}.o")
}

/// One unit's trip through the critical path. Returns what happened, and the
/// work to do afterwards if any.
struct Decided {
    outcome: UnitOutcome,
    /// Set when the unit was compiled without a key, so the key and the
    /// manifest still have to be recorded. Carries the fingerprint the key will
    /// be filed under.
    to_record: Option<Identity>,
}

#[allow(clippy::too_many_arguments)]
fn decide(
    source: &Path,
    toolchain: &Toolchain,
    root: &Path,
    headers: &Headers,
    machine: &Option<Identity>,
    catalogue: &Catalogue,
    policy: Policy,
) -> io::Result<Decided> {
    let object = object_of(source);

    // The baseline: no fingerprint, no lookup, no recording. Every other policy
    // is this plus bookkeeping, so the difference is the bookkeeping.
    if policy == Policy::Compile {
        units::compile_cost(source, toolchain, &root.join(&object))?;
        return Ok(Decided {
            outcome: UnitOutcome {
                source: source.to_path_buf(),
                verdict: Verdict::Compiled,
                derived_on_path: false,
            },
            to_record: None,
        });
    }

    // The unit's name is needed before the fingerprint now, because the
    // fingerprint is computed over the headers this unit reads and that list is
    // filed under the name. With no list recorded, `fingerprint` falls back to
    // the whole tree: too broad costs a derivation, too narrow serves a stale
    // key, and only one of those is a wrong answer.
    let name = unit_name(source, toolchain, machine);
    let closure = catalogue.noted_list(CLOSURES, &name);
    let print = interface::fingerprint(
        source,
        toolchain,
        headers,
        machine,
        closure.as_deref(),
    )?;

    // The cheap path: a fingerprint we have seen names the key, and the key
    // names the manifest.
    if let Some(key) = catalogue.noted(FINGERPRINTS, &print) {
        if let Recall::Recalled(manifest) = catalogue.recall(&key) {
            catalogue.restore(&manifest, root)?;
            return Ok(Decided {
                outcome: UnitOutcome {
                    source: source.to_path_buf(),
                    verdict: Verdict::Recognised,
                    derived_on_path: false,
                },
                to_record: None,
            });
        }
    }

    let recorded_before = catalogue.noted(SEEN, &name).is_some();

    // Deriving can only pay if something is there for it to hit. On a cold
    // build nothing is, so under Deferred the unit is compiled at once.
    let worth_deriving = match policy {
        Policy::Eager => true,
        Policy::Deferred => recorded_before,
        Policy::Compile => unreachable!("handled above"),
    };

    if worth_deriving {
        let keyed = interface::key(source, toolchain, root, headers, machine.clone(), None)?;
        // The compiler has just said what this unit reads, which is both more
        // and newer than whatever we looked it up with. Two things follow, and
        // the second is easy to get wrong:
        //
        //   The closure is recorded, because the next build's fingerprint is
        //   computed from it.
        //
        //   The key is filed under the fingerprint that closure produces, NOT
        //   under the `print` that just missed. `print` was computed from the
        //   previous closure, or from the whole tree if there was none. Filing
        //   under it is not incorrect, but the next build computes the narrow
        //   fingerprint and would never ask for it, so the note would be dead
        //   and every build after this one would derive again.
        let filed = match keyed.view.as_ref() {
            Some(view) => {
                catalogue.note_list(CLOSURES, &name, &view.reads)?;
                interface::fingerprint(
                    source,
                    toolchain,
                    headers,
                    machine,
                    Some(&view.reads),
                )?
            }
            None => print.clone(),
        };
        if let Recall::Recalled(manifest) = catalogue.recall(&keyed.identity) {
            catalogue.restore(&manifest, root)?;
            catalogue.note(FINGERPRINTS, &filed, &keyed.identity)?;
            return Ok(Decided {
                outcome: UnitOutcome {
                    source: source.to_path_buf(),
                    verdict: Verdict::Recognised,
                    derived_on_path: true,
                },
                to_record: None,
            });
        }
        units::compile_cost(source, toolchain, &root.join(&object))?;
        catalogue.remember(&keyed.identity, root, &[object], None)?;
        catalogue.note(FINGERPRINTS, &filed, &keyed.identity)?;
        catalogue.note(SEEN, &name, &keyed.identity)?;
        return Ok(Decided {
            outcome: UnitOutcome {
                source: source.to_path_buf(),
                verdict: Verdict::Compiled,
                derived_on_path: true,
            },
            to_record: None,
        });
    }

    units::compile_cost(source, toolchain, &root.join(&object))?;
    Ok(Decided {
        outcome: UnitOutcome {
            source: source.to_path_buf(),
            verdict: Verdict::Compiled,
            derived_on_path: false,
        },
        to_record: Some(print),
    })
}

/// Build these units, recognising what is held.
pub fn build(
    sources: &[PathBuf],
    toolchain: &Toolchain,
    root: &Path,
    catalogue: &Catalogue,
    machine: Option<Identity>,
    jobs: usize,
    policy: Policy,
) -> io::Result<Outcome> {
    std::fs::create_dir_all(root.join("obj"))?;
    let headers = interface::headers_of(root)?;

    use std::sync::Mutex;
    let decided: Mutex<Vec<Decided>> = Mutex::new(Vec::with_capacity(sources.len()));

    // ------------------------------------------------- the build somebody waits for
    let wall_us = units::batch(sources, jobs, |source| {
        let d = decide(source, toolchain, root, &headers, &machine, catalogue, policy)?;
        decided.lock().unwrap().push(d);
        Ok(())
    })?;

    let decided = decided.into_inner().unwrap();
    let pending: Vec<(PathBuf, Identity)> = decided
        .iter()
        .filter_map(|d| d.to_record.clone().map(|p| (d.outcome.source.clone(), p)))
        .collect();

    // --------------------------------------------- the bookkeeping, timed apart
    //
    // Everything past this line is work the build did not need. It is still
    // done before returning, so an interrupted build simply loses it and the
    // next one pays full price: wasteful, never wrong.
    let deferred_us = if pending.is_empty() {
        0
    } else {
        units::batch(&pending, jobs, |(source, _print)| {
            let keyed = interface::key(source, toolchain, root, &headers, machine.clone(), None)?;
            let name = unit_name(source, toolchain, &machine);
            catalogue.remember(&keyed.identity, root, &[object_of(source)], None)?;
            // The fingerprint this unit was looked up under was computed before
            // its closure was known, so it was the whole-tree one. Recording
            // the key against it would be correct but useless: the next build
            // computes a NARROW fingerprint and would never ask for it. So the
            // closure is recorded first and the note is filed under the
            // fingerprint the next build will actually compute.
            if let Some(view) = keyed.view.as_ref() {
                catalogue.note_list(CLOSURES, &name, &view.reads)?;
                let narrow =
                    interface::fingerprint(source, toolchain, &headers, &machine, Some(&view.reads))?;
                catalogue.note(FINGERPRINTS, &narrow, &keyed.identity)?;
            }
            catalogue.note(SEEN, &name, &keyed.identity)?;
            Ok(())
        })?
    };

    let mut units: Vec<UnitOutcome> = decided.into_iter().map(|d| d.outcome).collect();
    units.sort_by(|a, b| a.source.cmp(&b.source));
    Ok(Outcome {
        units,
        wall_us,
        deferred_us,
        policy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toolchain() -> Toolchain {
        Toolchain::new("no-such-compiler", vec!["-std=c17".into()])
    }

    #[test]
    fn policy_names_round_trip() {
        for p in [Policy::Eager, Policy::Deferred, Policy::Compile] {
            assert_eq!(Policy::parse(p.name()), Some(p));
        }
        assert_eq!(Policy::parse("whenever"), None);
    }

    #[test]
    fn an_object_lands_beside_its_unit() {
        assert_eq!(object_of(Path::new("src/u_00.c")), "obj/u_00.o");
        assert_eq!(object_of(Path::new("main.c")), "obj/main.o");
    }

    #[test]
    fn a_units_name_is_not_its_fingerprint() {
        // The name answers "have we ever recorded this unit"; the fingerprint
        // answers "are its bytes the ones we recorded". Conflating them would
        // make every cold build look like a unit it had seen before.
        let tc = toolchain();
        let a = unit_name(Path::new("src/a.c"), &tc, &None);
        let b = unit_name(Path::new("src/b.c"), &tc, &None);
        assert_ne!(a, b, "two units must not share a name");
    }

    #[test]
    fn a_units_name_depends_on_the_declared_environment() {
        let a = unit_name(Path::new("src/a.c"), &toolchain(), &None);
        let other = Toolchain::new("no-such-compiler", vec!["-std=c11".into()]);
        let b = unit_name(Path::new("src/a.c"), &other, &None);
        assert_ne!(a, b, "different flags are different work");
    }

    #[test]
    fn a_units_name_depends_on_the_machine() {
        let tc = toolchain();
        let unmeasured = unit_name(Path::new("src/a.c"), &tc, &None);
        let measured = unit_name(Path::new("src/a.c"), &tc, &Some(hash_bytes(b"uncapped")));
        assert_ne!(unmeasured, measured);
    }

    #[test]
    fn total_is_wall_plus_deferred_and_nothing_is_folded_in() {
        let o = Outcome {
            units: vec![
                UnitOutcome {
                    source: PathBuf::from("src/a.c"),
                    verdict: Verdict::Compiled,
                    derived_on_path: false,
                },
                UnitOutcome {
                    source: PathBuf::from("src/b.c"),
                    verdict: Verdict::Recognised,
                    derived_on_path: true,
                },
            ],
            wall_us: 1_000,
            deferred_us: 900,
            policy: Policy::Deferred,
        };
        assert_eq!(o.recognised(), 1);
        assert_eq!(o.compiled(), 1);
        assert_eq!(o.derived_on_path(), 1);
        assert_eq!(o.total_us(), 1_900);
        // The two numbers stay separate. A caller that wants one asks for it.
        assert_ne!(o.wall_us, o.total_us());
    }
}
