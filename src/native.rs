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
    /// Derive the key as a BY-PRODUCT of compiling, with our own compiler,
    /// and never speculatively.
    ///
    /// The route [032](../experiments/032-key-from-our-own-parse/RESULT.md)
    /// measured, wired into the build. Every other policy can spend a compiler
    /// process to answer "has this unit changed" before deciding whether to
    /// compile it. This one cannot, and that is deliberate: our own compiler's
    /// PARSE is 93-109% of its own COMPILE - measured, because the back end is
    /// a fraction of its cost - so a derivation whose only purpose is to decide
    /// costs about what it was trying to avoid. 032's 1.2-4.1% is the cost of
    /// the WALK over a tree the compile built anyway, which is a different
    /// quantity, and conflating the two is how this route came to look
    /// eighteen times cheaper than the bar.
    ///
    /// So: the cheap fingerprint recognises, or the unit is compiled and its
    /// key falls out of the same parse. Identity wins exactly where the
    /// fingerprint hits, and pays a walk everywhere else.
    Published,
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
            Policy::Published => "published",
            Policy::Compile => "compile",
        }
    }

    pub fn parse(s: &str) -> Option<Policy> {
        match s {
            "eager" => Some(Policy::Eager),
            "deferred" => Some(Policy::Deferred),
            "published" => Some(Policy::Published),
            "compile" => Some(Policy::Compile),
            _ => None,
        }
    }
}

/// Which parser answers "what does this unit use".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    /// Drive the toolchain's compiler and read the AST it writes out as JSON.
    /// What every experiment before 032 measured, and what
    /// [037](../experiments/037-the-replay-on-linux/RESULT.md) measured at
    /// 387% of a compile.
    AstJson,
    /// Parse with our own compiler, in process.
    /// [032](../experiments/032-key-from-our-own-parse/RESULT.md)'s route. No
    /// second process and no JSON - but it is still a parse, and our parse is
    /// 93-109% of our own compile, so what decides whether it pays is the
    /// compile it is being weighed against.
    OwnParse,
    /// Parse with libclang, in process, and walk the AST where it is
    /// rather than writing it out.
    /// [026](../experiments/026-native-extractor/RESULT.md)'s route, in
    /// `src/` since
    /// [042](../experiments/042-the-libclang-scheme-on-windows/RESULT.md).
    /// Needs a libclang shared library, which is why it is a route and
    /// not the route.
    Libclang,
}

impl Route {
    /// Every route this product offers, in one enumerable place.
    ///
    /// DECLARED ONCE, BECAUSE THE SECOND COPY IS WHERE A ROUTE GOES MISSING.
    /// `experiments/020-replay-measured/measure.py` - the harness that
    /// produces every cost figure this project quotes - kept its own tuple of
    /// TWO route names and refused the third outright:
    ///
    /// ```text
    /// DERIVE must be ast-json or own-parse, not 'libclang'
    /// ```
    ///
    /// So the one route this project has measured UNDER the bar it has to
    /// clear - 58.5% of a compile, time-weighted, on the replay's own fixture
    /// ([035](../experiments/035-where-the-time-is/RESULT.md) against a 74.8%
    /// bar) - was the one route the harness would not run. `tools/efficiency.sh`
    /// then failed C and C++ on figures from the two routes that are DEARER,
    /// 2.18x and 6.15x, with nothing in the row saying a third route existed.
    ///
    /// A list of routes is a fact about this enum. Anything that needs it asks
    /// here, or asks the binary, and keeps no list of its own.
    pub const ALL: &'static [Route] = &[Route::AstJson, Route::OwnParse, Route::Libclang];

    pub fn name(&self) -> &'static str {
        match self {
            Route::AstJson => "ast-json",
            Route::OwnParse => "own-parse",
            Route::Libclang => "libclang",
        }
    }

    /// Does this route parse with OUR compiler, which has to be TOLD where
    /// the system headers are?
    ///
    /// `src/cc/sysinclude.sh` is why that is a declared fact and not a guess:
    /// a distribution puts the multiarch headers in
    /// /usr/include/x86_64-linux-gnu and the driver keeps its own stddef.h
    /// inside its installation, which moves with every release. clang's
    /// driver and libclang both find their own; ours does not have any.
    ///
    /// It is asked here rather than spelled by each caller because the one
    /// caller that spelled it - the replay harness - wrote `if DERIVE !=
    /// "own-parse"`, which is right about this route and silently wrong the
    /// moment a fourth route parses with our compiler too.
    pub fn parses_with_our_compiler(&self) -> bool {
        match self {
            Route::OwnParse => true,
            Route::AstJson | Route::Libclang => false,
        }
    }

    /// The `note`/`noted` kind this route's fingerprint index lives under.
    ///
    /// DECLARED HERE, AND CONSUMED BY THE TWO MODULES THAT DO THE NOTING.
    /// `interface::FINGERPRINTS` and `libclang::FINGERPRINTS` both take their
    /// value from this function, so the mapping from a route to its index
    /// exists once. `src/declared.rs` already keys its six languages this
    /// way - one `unit-fingerprints-<name>` each - and `src/surface.rs` says
    /// why in one line: two indexes sharing a fingerprint answer each
    /// other's questions.
    ///
    /// The JSON route keeps the unsuffixed kind it has always had, so no
    /// catalogue written before this function has to be discarded. The
    /// own-parse route is the one that was sharing it.
    pub const fn fingerprints(self) -> &'static str {
        match self {
            Route::AstJson => "unit-fingerprints",
            Route::OwnParse => "unit-fingerprints-own-parse",
            Route::Libclang => "unit-fingerprints-libclang",
        }
    }

    pub fn parse(s: &str) -> Option<Route> {
        match s {
            "ast-json" => Some(Route::AstJson),
            "own-parse" => Some(Route::OwnParse),
            "libclang" => Some(Route::Libclang),
            _ => None,
        }
    }
}

/// One route's answer for one unit, for the routes that publish a surface.
///
/// DECLARED ONCE, BECAUSE IT WAS WRITTEN OUT TWICE HERE AND NOT AT ALL WHERE
/// IT WAS NEEDED MOST. `decide` and the deferred batch in `build` each spelled
/// this pair of arms, and `src/main.rs` - the only caller in the product of
/// `interface::published_consistently`, the gate that asks whether a header's
/// published surface is a property of the header - called `interface::key`
/// directly. So `librarian unit` asked the JSON route whatever route the
/// caller wanted, and the route carrying the C row's figure had never been
/// through the gate the whole mechanism rests on.
///
/// `Route::OwnParse` is REFUSED here rather than answered. It returns no
/// published surface at all - its `Keyed` carries `view: None` and a `reads`
/// set instead - so there is nothing for this function to hand back. Its two
/// callers keep an arm of their own, which falls back to the proven route when
/// our parser cannot describe a unit: that is a policy decision about a build,
/// and it belongs beside the build rather than in here.
pub fn keyed_by(
    route: Route,
    source: &Path,
    toolchain: &Toolchain,
    root: &Path,
    headers: &Headers,
    machine: Option<Identity>,
    catalogue: Option<&Catalogue>,
) -> io::Result<interface::Keyed> {
    match route {
        Route::AstJson => interface::key(source, toolchain, root, headers, machine, catalogue),
        Route::Libclang => {
            crate::libclang::key(source, toolchain, root, headers, machine, catalogue)
        }
        Route::OwnParse => Err(io::Error::other(format!(
            "the {} route keys a unit by what it READS and publishes no \
surface, so it has no answer of this shape",
            route.name()
        ))),
    }
}

/// The same question, for the derivation itself rather than for its key.
///
/// `--cost` needs the phases - the parse, the walk, the bytes read back - and
/// a remembered key carries none of them. Same refusal for the same reason.
pub fn view_by(
    route: Route,
    source: &Path,
    toolchain: &Toolchain,
    root: &Path,
    machine: Option<Identity>,
) -> io::Result<interface::UnitView> {
    match route {
        Route::AstJson => interface::view(source, toolchain, root, machine),
        Route::Libclang => crate::libclang::view(source, toolchain, root, machine),
        Route::OwnParse => Err(io::Error::other(format!(
            "the {} route produces no view: it renders no published surface, \
so there is nothing to walk",
            route.name()
        ))),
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
    /// Under `Published`, the time the walks inside the compiles took, summed.
    /// The marginal cost of every key this build produced, measured from inside
    /// the compiler rather than differenced from two wall times - 032 had to
    /// make that change after a difference of two seconds reported a negative
    /// cost.
    pub walk_us: u128,
    /// Units no key could be computed for, which are compiled every build and
    /// never recognised. Reported, because a route that silently keys fewer
    /// units than it was asked about would look cheap for the wrong reason.
    pub unkeyable: Vec<(PathBuf, String)>,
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

/// WHICH FINGERPRINT INDEX THIS BUILD'S KEYS BELONG IN.
///
/// A function and not a constant, because a note in such an index says "the
/// bytes this unit's key was computed from have not moved" and says NOTHING
/// about which parser computed that key. `src/libclang.rs` states the rule
/// where it declares its own kind; this is the other half of it, and the half
/// that was missing: there was one route-blind `FINGERPRINTS` here, `decide`
/// consulted it BEFORE the route was consulted at all, and every route wrote
/// its derived key back into it. So on an unchanged tree `build --route
/// own-parse` followed by `--route libclang` recognised units against keys the
/// first route computed, and under `--policy published` the object behind such
/// a key was emitted by OUR compiler while the key named the external
/// toolchain.
///
/// The parser is chosen by the route, EXCEPT under [`Policy::Published`],
/// where the policy chooses it: that path never consults `route` and always
/// parses with our own compiler, so its keys belong in our own compiler's
/// index whatever `--route` asked for. Its fallback - our compiler cannot
/// build the unit, so the toolchain compiles it and the JSON route keys it -
/// files here too, and that is deliberate rather than sloppy. The object
/// recorded is the one this policy will restore for a unit our compiler
/// CANNOT build, and filing it in the JSON route's index instead would leave
/// it unfindable under this policy and compiled on every build, which is the
/// defect that broke 020's subset gate.
fn space(policy: Policy, route: Route) -> &'static str {
    match policy {
        Policy::Published => Route::OwnParse.fingerprints(),
        Policy::Eager | Policy::Deferred | Policy::Compile => route.fingerprints(),
    }
}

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
fn unit_name(
    source: &Path,
    toolchain: &Toolchain,
    machine: &Option<Identity>,
    policy: Policy,
    route: Route,
) -> Identity {
    let mut s = String::from("librarian-unit-name-v2\n");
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
    s.push('\n');
    // AND WHICH ROUTE, because `CLOSURES` and `SEEN` are keyed on this name
    // and neither means the same thing to two parsers. The three routes
    // report what a unit reads from three different places - a depfile, our
    // preprocessor's own list, and `clang_getInclusions` - so the closure one
    // route recorded is what the next route's narrow fingerprint would be
    // computed over, and "have we ever recorded this unit" would be answered
    // yes for a route that never has. Taken from `space`, so a unit's name
    // and its index move together and v2 is the one version bump for both.
    s.push_str(space(policy, route));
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
    /// What the walk inside this unit's compile cost, when there was one.
    walk_us: u128,
    /// Why no key could be computed for this unit, when none could. A unit
    /// with one of these is compiled every time and never recognised.
    unkeyable: Option<String>,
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
    ours: &interface::Ours,
    route: Route,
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
            walk_us: 0,
            unkeyable: None,
        });
    }

    // The index this policy and route key into. Everything below notes and
    // looks up here and nowhere else.
    let index = space(policy, route);

    // The unit's name is needed before the fingerprint now, because the
    // fingerprint is computed over the headers this unit reads and that list is
    // filed under the name. With no list recorded, `fingerprint` falls back to
    // the whole tree: too broad costs a derivation, too narrow serves a stale
    // key, and only one of those is a wrong answer.
    let name = unit_name(source, toolchain, machine, policy, route);
    let closure = catalogue.noted_list(CLOSURES, &name);
    let print = interface::fingerprint(
        source,
        toolchain,
        headers,
        machine,
        closure.as_deref(),
    )?;

    // The published route, which never spends a parse on a question.
    if policy == Policy::Published {
        if let Some(key) = catalogue.noted(index, &print) {
            if let Recall::Recalled(manifest) = catalogue.recall(&key) {
                catalogue.restore(&manifest, root)?;
                return Ok(Decided {
                    outcome: UnitOutcome {
                        source: source.to_path_buf(),
                        verdict: Verdict::Recognised,
                        derived_on_path: false,
                    },
                    to_record: None,
                    walk_us: 0,
                    unkeyable: None,
                });
            }
        }
        // One parse, the object and the key. The object is produced by OUR
        // compiler here, not by the toolchain named on the command line -
        // which is the whole point and also a limit: this policy builds what
        // `librarian cc` can build.
        let op = match interface::own_parse(
            source,
            toolchain,
            root,
            machine,
            ours,
            Some(&root.join(&object)),
        ) {
            Ok(op) => op,
            Err(why) => {
                // Our compiler could not build it, so the toolchain's does and
                // the proven route keys it. Recording nothing would leave this
                // unit compiled on every build, which is the defect that broke
                // 020's subset gate the first time this route ran.
                units::compile_cost(source, toolchain, &root.join(&object))?;
                let keyed =
                    interface::key(source, toolchain, root, headers, machine.clone(), None)?;
                if let Some(reads) = keyed.closure() {
                    catalogue.note_list(CLOSURES, &name, reads)?;
                    let filed = interface::fingerprint(
                        source,
                        toolchain,
                        headers,
                        machine,
                        Some(reads),
                    )?;
                    catalogue.remember(&keyed.identity, root, &[object], None)?;
                    catalogue.note(index, &filed, &keyed.identity)?;
                    catalogue.note(SEEN, &name, &keyed.identity)?;
                }
                return Ok(Decided {
                    outcome: UnitOutcome {
                        source: source.to_path_buf(),
                        verdict: Verdict::Compiled,
                        derived_on_path: true,
                    },
                    to_record: None,
                    walk_us: 0,
                    unkeyable: Some(why.to_string()),
                });
            }
        };
        catalogue.remember(&op.identity, root, &[object], None)?;
        catalogue.note_list(CLOSURES, &name, &op.reads)?;
        // Filed under the fingerprint the NEXT build will compute, which is the
        // narrow one over the closure this parse just reported - not under the
        // `print` that missed, which was computed from the previous closure.
        // Filing under that one is not wrong, it is dead: nobody would ask for
        // it again.
        let filed =
            interface::fingerprint(source, toolchain, headers, machine, Some(&op.reads))?;
        catalogue.note(index, &filed, &op.identity)?;
        catalogue.note(SEEN, &name, &op.identity)?;
        return Ok(Decided {
            outcome: UnitOutcome {
                source: source.to_path_buf(),
                verdict: Verdict::Compiled,
                // No compiler process was spent on a question. The walk was,
                // and it is reported as itself rather than folded in here.
                derived_on_path: false,
            },
            to_record: None,
            walk_us: op.walk_us,
            unkeyable: None,
        });
    }

    // The cheap path: a fingerprint we have seen names the key, and the key
    // names the manifest.
    if let Some(key) = catalogue.noted(index, &print) {
        if let Recall::Recalled(manifest) = catalogue.recall(&key) {
            catalogue.restore(&manifest, root)?;
            return Ok(Decided {
                outcome: UnitOutcome {
                    source: source.to_path_buf(),
                    verdict: Verdict::Recognised,
                    derived_on_path: false,
                },
                to_record: None,
                walk_us: 0,
                unkeyable: None,
            });
        }
    }

    let recorded_before = catalogue.noted(SEEN, &name).is_some();

    // Deriving can only pay if something is there for it to hit. On a cold
    // build nothing is, so under Deferred the unit is compiled at once.
    let worth_deriving = match policy {
        Policy::Eager => true,
        Policy::Deferred => recorded_before,
        // Both are handled above and return before this point: Compile at the
        // top, Published at the fingerprint. `unreachable!` rather than a
        // default arm, so a policy added later fails to compile here instead
        // of quietly inheriting somebody else's rule.
        Policy::Compile | Policy::Published => unreachable!("handled above"),
    };

    let mut fell_back: Option<String> = None;
    if worth_deriving {
        // One question, two parsers. The AST-JSON route spends a compiler
        // process and reads back tens of megabytes; the own-parse route is a
        // function call in this binary. Which one answers is the whole subject
        // of 030, 031 and 032, so it is a parameter rather than a constant.
        let keyed = match route {
            // THE SAME QUESTION, ASKED OF A LIBRARY RATHER THAN A PROCESS -
            // and both arms live in `keyed_by` now, because this pair was
            // written out here, again in the deferred batch below, and
            // nowhere in the command that gates the claim. A missing
            // libclang is a sentence naming what was tried, not a quiet
            // switch to another route whose keys live in another key space.
            Route::AstJson | Route::Libclang => {
                keyed_by(route, source, toolchain, root, headers, machine.clone(), None)?
            }
            // A KEY ORACLE THAT CANNOT DESCRIBE A UNIT IS NOT A FAILED BUILD.
            // Our own compiler is a real compiler and a partial one: libuv
            // reaches C11 atomics through clang's own stdatomic.h, which
            // expands to `__c11_atomic_fetch_and` and friends, and those
            // builtins are not implemented here. The honest answer for such a
            // unit is to compile it and remember NOTHING, so it is compiled on
            // every build and can never be recognised. Wasteful, and it cannot
            // be wrong, which is the only direction this project may fail in.
            Route::OwnParse => {
                match interface::own_parse(source, toolchain, root, machine, ours, None) {
                    Ok(op) => interface::Keyed {
                        identity: op.identity,
                        remembered: false,
                        micros: op.micros,
                        view: None,
                        reads: Some(op.reads),
                    },
                    // FALL BACK TO THE PROVEN ROUTE, and say so.
                    //
                    // The first version of this recorded nothing for such a
                    // unit, on the grounds that a unit with no key can never
                    // be wrongly recognised. True, and it broke the other
                    // gate: with no fingerprint recorded, the unit is
                    // compiled on EVERY build, including the commits where it
                    // is not stale - so identity rebuilt 26 units the
                    // timestamp rule would have left alone and 020's subset
                    // gate failed. Being unable to answer cheaply is not a
                    // licence to answer expensively every time.
                    Err(why) => {
                        fell_back = Some(why.to_string());
                        interface::key(
                            source,
                            toolchain,
                            root,
                            headers,
                            machine.clone(),
                            None,
                        )?
                    }
                }
            }
        };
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
        let filed = match keyed.closure() {
            Some(reads) => {
                catalogue.note_list(CLOSURES, &name, reads)?;
                interface::fingerprint(source, toolchain, headers, machine, Some(reads))?
            }
            None => print.clone(),
        };
        if let Recall::Recalled(manifest) = catalogue.recall(&keyed.identity) {
            catalogue.restore(&manifest, root)?;
            catalogue.note(index, &filed, &keyed.identity)?;
            return Ok(Decided {
                outcome: UnitOutcome {
                    source: source.to_path_buf(),
                    verdict: Verdict::Recognised,
                    derived_on_path: true,
                },
                to_record: None,
                walk_us: 0,
                unkeyable: fell_back,
            });
        }
        units::compile_cost(source, toolchain, &root.join(&object))?;
        catalogue.remember(&keyed.identity, root, &[object], None)?;
        catalogue.note(index, &filed, &keyed.identity)?;
        catalogue.note(SEEN, &name, &keyed.identity)?;
        return Ok(Decided {
            outcome: UnitOutcome {
                source: source.to_path_buf(),
                verdict: Verdict::Compiled,
                derived_on_path: true,
            },
            to_record: None,
            walk_us: 0,
            unkeyable: fell_back,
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
        walk_us: 0,
        unkeyable: None,
    })
}

/// Build these units, recognising what is held.
#[allow(clippy::too_many_arguments)]
pub fn build(
    sources: &[PathBuf],
    toolchain: &Toolchain,
    root: &Path,
    catalogue: &Catalogue,
    machine: Option<Identity>,
    jobs: usize,
    policy: Policy,
    // What our own compiler needs, needed by `Policy::Published` and by
    // `Route::OwnParse`. Declared rather than discovered, because it changes
    // the key - see `interface::Ours`.
    ours: &interface::Ours,
    route: Route,
) -> io::Result<Outcome> {
    std::fs::create_dir_all(root.join("obj"))?;
    let headers = interface::headers_of(root)?;

    use std::sync::Mutex;
    let decided: Mutex<Vec<Decided>> = Mutex::new(Vec::with_capacity(sources.len()));

    // ------------------------------------------------- the build somebody waits for
    let wall_us = units::batch(sources, jobs, |source| {
        let d = decide(
            source, toolchain, root, &headers, &machine, catalogue, policy, ours,
            route,
        )?;
        decided.lock().unwrap().push(d);
        Ok(())
    })?;

    let decided = decided.into_inner().unwrap();
    let walk_us: u128 = decided.iter().map(|d| d.walk_us).sum();
    let unkeyable: Vec<(PathBuf, String)> = decided
        .iter()
        .filter_map(|d| {
            d.unkeyable
                .as_ref()
                .map(|w| (d.outcome.source.clone(), w.clone()))
        })
        .collect();
    let pending: Vec<(PathBuf, Identity)> = decided
        .iter()
        .filter_map(|d| d.to_record.clone().map(|p| (d.outcome.source.clone(), p)))
        .collect();

    // --------------------------------------------- the bookkeeping, timed apart
    //
    // Everything past this line is work the build did not need. It is still
    // done before returning, so an interrupted build simply loses it and the
    // next one pays full price: wasteful, never wrong.
    let index = space(policy, route);
    let deferred_us = if pending.is_empty() {
        0
    } else {
        units::batch(&pending, jobs, |(source, _print)| {
            let keyed = match route {
                Route::AstJson | Route::Libclang => keyed_by(
                    route,
                    source,
                    toolchain,
                    root,
                    &headers,
                    machine.clone(),
                    None,
                )?,
                Route::OwnParse => {
                    match interface::own_parse(
                        source, toolchain, root, &machine, ours, None,
                    ) {
                        Ok(op) => interface::Keyed {
                            identity: op.identity,
                            remembered: false,
                            micros: op.micros,
                            view: None,
                            reads: Some(op.reads),
                        },
                        // The proven route, off the critical path, so the
                        // unit is recognisable next time. Declining here is
                        // what left units unrecorded and compiled on every
                        // build.
                        Err(_) => interface::key(
                            source,
                            toolchain,
                            root,
                            &headers,
                            machine.clone(),
                            None,
                        )?,
                    }
                }
            };
            let name = unit_name(source, toolchain, &machine, policy, route);
            catalogue.remember(&keyed.identity, root, &[object_of(source)], None)?;
            // The fingerprint this unit was looked up under was computed before
            // its closure was known, so it was the whole-tree one. Recording
            // the key against it would be correct but useless: the next build
            // computes a NARROW fingerprint and would never ask for it. So the
            // closure is recorded first and the note is filed under the
            // fingerprint the next build will actually compute.
            if let Some(reads) = keyed.closure() {
                catalogue.note_list(CLOSURES, &name, reads)?;
                let narrow =
                    interface::fingerprint(source, toolchain, &headers, &machine, Some(reads))?;
                catalogue.note(index, &narrow, &keyed.identity)?;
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
        walk_us,
        unkeyable,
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
        for p in [
            Policy::Eager,
            Policy::Deferred,
            Policy::Published,
            Policy::Compile,
        ] {
            assert_eq!(Policy::parse(p.name()), Some(p));
        }
        assert_eq!(Policy::parse("whenever"), None);
    }

    #[test]
    fn every_route_is_in_all_and_round_trips_through_its_name() {
        // ALL is a hand-written list beside a hand-written match, so the thing
        // that can go wrong is a variant added to one and not the other. The
        // match arms are what `parse` and `name` are made of, so a route
        // missing from ALL round-trips perfectly and is still invisible to
        // every caller that enumerates. Counted, not just iterated.
        for r in Route::ALL {
            assert_eq!(Route::parse(r.name()), Some(*r), "{} does not round trip", r.name());
        }
        for r in [Route::AstJson, Route::OwnParse, Route::Libclang] {
            assert!(Route::ALL.contains(&r), "{} is not in Route::ALL", r.name());
        }
        assert_eq!(Route::ALL.len(), 3, "a route was added without reaching ALL");
        assert_eq!(Route::parse("whichever"), None);
    }

    #[test]
    fn the_replay_harness_can_be_asked_for_every_route_the_product_offers() {
        // THE DEFECT THIS EXISTS FOR, and it is the one `tools/efficiency.sh`
        // reports as "C is 2.18x dearer". The cost figure in that row comes
        // from this harness. The harness decided for itself which routes are
        // real, with a literal tuple of two, and refused `libclang` - the only
        // route measured under the bar. A row cannot be answered by a harness
        // that will not run the answer.
        //
        // So the harness must take the list from the binary it is measuring,
        // the way `tools/all.sh` takes the register from `librarian harnesses
        // --tsv`. Two things are checked, because either alone passes while the
        // defect stands: that it ASKS, and that it keeps no list to fall back
        // on.
        let py = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("experiments/020-replay-measured/measure.py");
        let text = std::fs::read_to_string(&py).expect("the replay harness is readable");

        assert!(
            text.contains("\"routes\""),
            "the harness must ask the binary for its routes, as tools/all.sh asks \
             it for the register; nothing in {} invokes `librarian routes`",
            py.display()
        );

        // A line that tests membership against route names spelled in the
        // harness is the list it is not allowed to keep. `libclang` appearing
        // in a COMMENT is fine and wanted; appearing in a check is the bug.
        for line in text.lines() {
            let code = line.split('#').next().unwrap_or("");
            let named = Route::ALL.iter().filter(|r| code.contains(r.name())).count();
            assert!(
                named < 2,
                "the harness spells {named} route names in one line of code, which is \
                 a second register: {code:?}"
            );
        }
    }

    /// ONE FINGERPRINT INDEX FOR THREE ROUTES, WHICH THE LIBCLANG MODULE
    /// ALREADY SAYS IS WRONG.
    ///
    /// `src/libclang.rs` states the rule where it declares its own index
    /// kind: "A note says 'the bytes this unit's key was computed from have
    /// not moved' - it does not say WHICH route computed that key, so one
    /// index shared between routes would serve a JSON-derived key to answer a
    /// libclang question."
    ///
    /// `libclang::key` honoured it and this module did not. There was one
    /// route-blind index kind here, `decide` consulted it BEFORE the route
    /// was consulted at all, and every route wrote its derived key back into
    /// it - so on an unchanged tree `build --route own-parse` followed by
    /// `--route libclang` recognised units against keys the first route
    /// computed, and under `--policy published` the object behind such a key
    /// was emitted by our own compiler while the key named the external
    /// toolchain. `CLOSURES` and `SEEN` were keyed on a route-blind
    /// `unit_name` as well, so the closure one route recorded was what the
    /// next route's narrow fingerprint was computed over.
    ///
    /// `space` and `Route::fingerprints` are the fix, and this test is what
    /// holds it: the index is chosen once, from the policy and the route, and
    /// no call may name a route-blind kind again.
    ///
    /// Read from the source, as the test above reads `measure.py`: what was
    /// wrong was not a value this module returns but the call it made, and
    /// only the text says which kind a call notes into.
    ///
    /// THE NEEDLE IS BUILT AND NOT SPELLED. A literal "noted(FINGER-
    /// PRINTS," in this function would itself be a line of code containing
    /// exactly what the function forbids, so the first version of this test
    /// could never have gone green however the module was fixed - it would
    /// have gone on reporting a defect that was no longer there, which is the
    /// mirror image of a false PASS and just as much a lie.
    #[test]
    fn the_fingerprint_index_is_not_shared_between_routes() {
        const SOURCE: &str = include_str!("native.rs");
        // Only the code, so this module's own prose about the defect cannot
        // satisfy or break it.
        let code: String = SOURCE
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                !t.starts_with("//") && !t.starts_with("///")
            })
            .collect::<Vec<&str>>()
            .join("\n");
        let needle = |call: &str| format!("{call}(FINGER{}", "PRINTS,");
        assert!(
            !code.contains(&needle("noted")),
            "every route looks its key up in one route-blind index, so a key \
computed by one is served to another. The kind, or the fingerprint, has to \
carry the route"
        );
        assert!(
            !code.contains(&needle("note")),
            "every route files its key into one route-blind index"
        );
    }

    /// AND THE SAME QUESTION ABOUT THE OTHER TWO INDEXES.
    ///
    /// A unit's name is what `CLOSURES` and `SEEN` are keyed on, and it was
    /// built from the source path, the external compiler, its version, its
    /// flags and the machine - nothing about which parser answered. The three
    /// routes report `reads` from three different places (a depfile, our
    /// preprocessor's own list, and `clang_getInclusions`), so the closure
    /// one route recorded was what the next one's fingerprint was computed
    /// over, and "have we ever recorded this unit" was answered yes for a
    /// route that never had. The name carries `space` now, so the name and
    /// the index move together.
    #[test]
    fn a_units_name_says_which_route_keyed_it() {
        const SOURCE: &str = include_str!("native.rs");
        let at = SOURCE
            .find("fn unit_name(")
            .expect("unit_name is in this file");
        let body = &SOURCE[at..];
        // BY LINES, NOT BY A SEARCH FOR A BRACE ON ITS OWN LINE: half the
        // files in this tree are CRLF, that pattern never matches in one, and
        // the slice then ran to the end of the file - where every word anybody
        // looks for is present somewhere. This test passed while asserting
        // nothing, which is the one outcome this suite may not produce.
        let body: String = body
            .lines()
            .take_while(|l| *l != "}")
            .collect::<Vec<&str>>()
            .join("\n");
        let body = body.as_str();
        assert!(
            body.contains("route"),
            "a unit's name carries no route, and CLOSURES and SEEN are keyed \
on it, so one route reads the closure another recorded"
        );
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
        let a = unit_name(Path::new("src/a.c"), &tc, &None, Policy::Deferred, Route::AstJson);
        let b = unit_name(Path::new("src/b.c"), &tc, &None, Policy::Deferred, Route::AstJson);
        assert_ne!(a, b, "two units must not share a name");
    }

    #[test]
    fn a_units_name_depends_on_the_declared_environment() {
        let a = unit_name(
            Path::new("src/a.c"),
            &toolchain(),
            &None,
            Policy::Deferred,
            Route::AstJson,
        );
        let other = Toolchain::new("no-such-compiler", vec!["-std=c11".into()]);
        let b = unit_name(Path::new("src/a.c"), &other, &None, Policy::Deferred, Route::AstJson);
        assert_ne!(a, b, "different flags are different work");
    }

    #[test]
    fn a_units_name_depends_on_the_machine() {
        let tc = toolchain();
        let unmeasured =
            unit_name(Path::new("src/a.c"), &tc, &None, Policy::Deferred, Route::AstJson);
        let measured = unit_name(
            Path::new("src/a.c"),
            &tc,
            &Some(hash_bytes(b"uncapped")),
            Policy::Deferred,
            Route::AstJson,
        );
        assert_ne!(unmeasured, measured);
    }

    /// THE SAME TWO DEFECTS, ASKED OF THE VALUES RATHER THAN OF THE SOURCE.
    ///
    /// The two tests above read this file's text, which is how a defect in
    /// the CALL rather than in a return value gets stated at all. These two
    /// ask the functions. BORN GREEN, with the fix, and recorded that way:
    /// they guard it, they did not find it.
    /// THE ONE GATE UNDER THE WHOLE MECHANISM IS ASKED OF ONE ROUTE IN THREE.
    ///
    /// `interface::published_consistently` asks whether a header's published
    /// surface is the same no matter which unit the compiler was asked about.
    /// `src/main.rs` says what rests on it, beside the call: if a declaration
    /// hashes differently depending on which unit the compiler was asked
    /// about, then "what this header publishes" is not a property of the
    /// header and nothing above it means anything.
    ///
    /// MEASURED, by reading the tree: there is exactly ONE call to it in the
    /// product, in `unit_declarations`, and that function derives through
    /// `interface::view` - the JSON route - whichever route the caller wants,
    /// because the `unit` command has no way to name one. So the route
    /// carrying the C row's figure (libclang, 1.21x) and the route carrying
    /// the own-parse figure have never been through the gate the claim rests
    /// on. A gate over one of three implementations is a gate on that
    /// implementation, not on the claim.
    ///
    /// It matters now rather than in principle: deriving a header's surface
    /// ONCE instead of once per dependent unit is the same claim applied, and
    /// it cannot be measured on the route that clears the bar until that route
    /// can be asked.
    ///
    /// AND IT IS NOT EVERY ROUTE. `Route::OwnParse` returns no published
    /// surface at all - `decide` builds its `Keyed` with `view: None` and a
    /// `reads` set instead - so there is nothing for this gate to compare and
    /// the command has to REFUSE that route by name rather than derive by
    /// another one and print a verdict about the wrong parser.
    ///
    /// RED WHEN WRITTEN, on both counts.
    #[test]
    fn the_agreement_gate_can_be_asked_of_the_routes_that_publish_a_surface() {
        const MAIN: &str = include_str!("main.rs");
        // The declared usage of the one command that runs the gate.
        let at = MAIN
            .find("librarian unit <source.c>")
            .expect("the unit command is declared in the usage");
        let declared: String = MAIN[at..]
            .lines()
            .take(4)
            .collect::<Vec<&str>>()
            .join("
");
        assert!(
            declared.contains("--derive"),
            "the only caller of the agreement gate cannot be told which route to ask about:
{declared}"
        );
        // And the function behind it. BY LINES rather than by searching for a
        // brace on its own line: this file and main.rs are both CRLF, where
        // that pattern matches nothing and the slice runs to the end of the
        // file - where every word anybody looks for appears somewhere.
        let at = MAIN
            .find("fn unit_declarations(")
            .expect("the function behind the gate is in this file");
        let body: String = MAIN[at..]
            .lines()
            .take_while(|l| *l != "}")
            .collect::<Vec<&str>>()
            .join("
");
        assert!(
            body.contains("Route"),
            "unit_declarations names no route, so it derives one way whatever the caller asked for, and two of three routes are never gated"
        );
    }

    #[test]
    fn no_two_routes_share_a_fingerprint_index() {
        for a in Route::ALL {
            for b in Route::ALL {
                if a == b {
                    continue;
                }
                assert_ne!(
                    a.fingerprints(),
                    b.fingerprints(),
                    "{} and {} would answer each other's questions",
                    a.name(),
                    b.name()
                );
            }
        }
    }

    #[test]
    fn a_units_name_moves_with_its_index() {
        let tc = toolchain();
        let mut seen: Vec<(String, Identity)> = Vec::new();
        for r in Route::ALL {
            let n = unit_name(Path::new("src/a.c"), &tc, &None, Policy::Deferred, *r);
            for (other, id) in &seen {
                assert_ne!(
                    *id, n,
                    "{} and {} name the same unit, so one reads the closure the \
other recorded",
                    other,
                    r.name()
                );
            }
            seen.push((r.name().to_string(), n));
        }
        // And the published policy parses with our own compiler whatever
        // `--route` says, so its name and index follow the policy.
        assert_eq!(
            space(Policy::Published, Route::Libclang),
            Route::OwnParse.fingerprints(),
            "published parses with our compiler, so its keys are our compiler's"
        );
        assert_eq!(
            unit_name(Path::new("src/a.c"), &tc, &None, Policy::Published, Route::Libclang),
            unit_name(Path::new("src/a.c"), &tc, &None, Policy::Published, Route::AstJson),
            "under published the route decides nothing, so it must not split the name"
        );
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
            walk_us: 0,
            unkeyable: Vec::new(),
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
