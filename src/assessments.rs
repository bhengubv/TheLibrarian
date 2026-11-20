//! Assessments — what the machine actually is.
//!
//! Inventory first, hunt second. Every resource is listed, then each one is
//! asked a single question: **is this limit physical, or imposed?**
//!
//! An imposed limit exists to protect a price tier or a product boundary. The
//! capability was bought and is being withheld, so lifting it takes nothing
//! from anyone. A physical limit is thermals, binning, bandwidth, topology —
//! respected, always, because a device we destroy is not a finding.
//!
//! The module never lifts anything. It measures, classifies, and reports. What
//! it produces is a **Description**: the machine's measured truth, which every
//! layer above optimises against and which belongs in every work identity,
//! because a result produced for one machine state is not valid for another.
//!
//! Where a fact cannot be measured it is recorded as unmeasured. Never guessed,
//! never quietly omitted. A false reading here would be inherited by every
//! identity in the catalogue.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use crate::identity::{hash_bytes, Identity};

/// Why a resource is limited where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Limit {
    /// Thermals, binning, bandwidth, topology. Respected.
    Physical(String),
    /// Price-tier segmentation, an access wall, an unwired unit, a
    /// conservative default. Proposed for lifting — never by this module.
    Imposed(String),
    /// Running at what the hardware offers.
    Unrestricted,
    /// Could not be read here. Stated, not guessed.
    Unmeasured(String),
    /// THE PLATFORM'S OWN NUMBER DISAGREES WITH THE MACHINE.
    ///
    /// Not a limit on the silicon - a limit on the truth, which is worse.
    /// Principle 2 has every layer above optimising against what this module
    /// produces, and a compiler is a target description plus a cost model, so
    /// a declaration that understates the part is baked into every schedule
    /// and every profile-guided artifact built on top of it. The part is not
    /// slow; everything above it has been told it is.
    ///
    /// It is deliberately NOT `Imposed`. `imposed()` is a list of things
    /// PROPOSED FOR LIFTING, and a wrong number is not lifted - it is
    /// corrected. `schedule.rs` reads `Imposed` to decide what to do about a
    /// held-back machine; handed a misdeclaration it would try to act on a
    /// figure rather than disbelieve it.
    Misdeclared(String),
}

impl Limit {
    pub(crate) fn tag(&self) -> &'static str {
        match self {
            Limit::Physical(_) => "physical",
            Limit::Imposed(_) => "IMPOSED",
            Limit::Unrestricted => "unrestricted",
            Limit::Unmeasured(_) => "unmeasured",
            Limit::Misdeclared(_) => "MISDECLARED",
        }
    }
    fn note(&self) -> &str {
        match self {
            Limit::Physical(s)
            | Limit::Imposed(s)
            | Limit::Unmeasured(s)
            | Limit::Misdeclared(s) => s,
            Limit::Unrestricted => "",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Resource {
    pub name: String,
    pub value: String,
    pub limit: Limit,
    /// WHAT GOES INTO THE IDENTITY WHEN THE MEASURED VALUE MUST NOT.
    ///
    /// A measured number cannot go into a machine identity as it was measured.
    /// A memory bandwidth of 9.4 GB/s on one run and 9.1 on the next is the
    /// same machine, and an identity that moved between them would recognise
    /// nothing ever again - the catalogue would miss on every unit, every
    /// build, for a difference nobody can control. So a measured row reports
    /// the number it saw and contributes a CLASS: a coarse bucket that a
    /// warm machine and a cold one both land in.
    ///
    /// `None` for a row whose value is already a fact rather than a reading -
    /// a core count, a governor's name, an installed capacity.
    ///
    /// A ROW WITH A CLASS IS LEFT OUT OF THE CANONICAL FORM ALTOGETHER, and
    /// finding that out cost one failing test and was worth it. The first
    /// version put the class in the identity on the grounds that a coarse
    /// bucket is stable where a reading is not. It is not stable either: under
    /// the load of the rest of the test suite a bandwidth reading crossed a
    /// bucket edge and the machine identity moved, which in a real catalogue
    /// means every unit misses because the machine got busy.
    ///
    /// The deeper reason is the right one. **An identity is over what can
    /// change an output, not over what can change a cost.** The same source
    /// compiled on a 9p mount and on a local disk produces byte-identical
    /// objects nine times apart in wall time - 039 measured both - so the
    /// filesystem's speed must not move a key. These readings are for the
    /// report and for a scheduler to read; the identity gets the facts.
    pub class: Option<String>,
}

impl Resource {
    /// A fact: the value is what goes into the identity.
    fn fact(name: &str, value: impl Into<String>, limit: Limit) -> Resource {
        Resource { name: name.into(), value: value.into(), limit, class: None }
    }

    /// A reading: the value is reported and the class is what the identity
    /// gets.
    pub(crate) fn reading(
        name: &str,
        value: impl Into<String>,
        class: impl Into<String>,
        limit: Limit,
    ) -> Resource {
        Resource {
            name: name.into(),
            value: value.into(),
            limit,
            class: Some(class.into()),
        }
    }

    /// Is this a fact, and therefore part of what the machine IS?
    fn is_fact(&self) -> bool {
        self.class.is_none()
    }

    /// What this row contributes to the canonical form. Readings contribute
    /// nothing; they are filtered out before this is called.
    fn canonical_value(&self) -> &str {
        match &self.class {
            Some(c) => c.as_str(),
            None => self.value.as_str(),
        }
    }
}

/// The measured truth about one machine.
pub struct Description {
    pub resources: Vec<Resource>,
}

impl Description {
    /// The canonical form that goes into a work identity. Sorted, labelled,
    /// and carrying the limit tags — because the same silicon with a cap
    /// lifted is not the same machine.
    pub fn canonical(&self) -> String {
        let mut rows: Vec<&Resource> = self.resources.iter().collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        // v2: FACTS ONLY. A measured reading - a bandwidth, a stat latency - is
        // reported and deliberately left out of here, because an identity is
        // over what can change an output and not over what can change a cost.
        // The version is in the text, so a catalogue recorded under v1 does not
        // quietly answer a v2 question.
        // v4: THE CACHE HIERARCHY AND THE INFERENCE UNIT. Under v3 a Windows
        // machine recorded `cache = ?` and `accelerator.inference = ?`,
        // because neither could be read. Both can be read now, so a Windows
        // description gained four cache facts and a named verdict on the
        // accelerator - and the same rule applies to this as to the move
        // below. A catalogue recorded against a machine with no known cache
        // hierarchy must not answer for one with a known hierarchy, so the
        // version moves and every identity moves with it.
        // v3: THE INVENTORY GREW, SO THE VERSION MOVED. v2 described a
        // machine with no graphics unit, no display, no link speeds and no
        // declared-versus-measured check, and a description that omits a
        // resource is not a smaller version of one that includes it - it is a
        // different claim about what the machine is. A catalogue recorded
        // under v2 must not quietly answer a v3 question, so every machine
        // identity moves once, here, on purpose.
        // v5 CARRIES TWO CHANGES, AND IS ONE VERSION BECAUSE IT WAS NEVER
        // COMMITTED BETWEEN THEM. No catalogue anywhere was recorded against
        // the first of them, so minting a v6 would put a version in this
        // history that never described a machine.
        //
        // v5, SECOND PART: EVERY PROBE NOW PRODUCES ITS ROW WHETHER OR NOT IT
        // FOUND ANYTHING. Ten row sites used to vanish when their probe came
        // back empty - six of them facts - so a platform that publishes no
        // memory ceiling, no storage model or no display mode recorded fewer
        // rows rather than unanswered ones. Those machines gain rows reading
        // `?` and their identities move once. See `unlooked` for why that is
        // the identity bug rather than a tidiness one.
        //
        // v5, FIRST PART: THE GRAPHICS DISPATCH ROW LEFT THE CANONICAL FORM
        // ALTOGETHER.
        //
        // Under v4 `gpu.compute` was a fact reading `?` and `unmeasured` on
        // every machine, because there was no dispatch path in this tool.
        // There is one now - and the row it produces is a READING, so this
        // line no longer appears here at all. Every machine's identity moves
        // once, by one row leaving rather than by any row changing value.
        //
        // Why it leaves is worth the paragraph, because the first attempt kept
        // it as a fact and the stability test above caught that within two
        // runs: a dispatch that a loaded machine is entitled to refuse made
        // the row flicker between `?` and `96 units`, and the machine's
        // identity flickered with it. An identity is over what can change an
        // output; a graphics throughput changes no byte of any artifact this
        // tool produces. See `gpu_compute` for the whole argument.
        // v6: WINDOWS HAS A PROCESSOR POWER POLICY AND THIS MODULE NOW READS
        // IT. `cpu.governor` was `?` on every Windows machine - true, and
        // useless, because the platform publishes an active power scheme and a
        // boost mode and a throttle ceiling, and a shell could read all three.
        // So that row gains a value and `cpu.max_freq_pct` arrives beside it,
        // which is the Windows counterpart of a cpufreq ceiling below the
        // silicon's own maximum and the one genuine imposed limit that was
        // going unchecked here.
        //
        // v6 CARRIES A THIRD FACT, AND THIS LIST HAD NOT SAID SO. `cpu.vector_bits`
        // joins the canonical form with them - how wide the vector units are, read
        // from the processor's own feature bits. It belongs to this bump for the
        // reason v5 covered two changes: nothing was committed between them, so one
        // version describes all three and minting a v7 would put a line in this
        // history that never described a machine. A version list that names two of
        // the three facts it moved is the same fault as a probe that drops its row -
        // the reader is told less than happened.
        //
        // v7: THE PORT THE STORAGE DEVICE HANGS OFF. `storage.link` has recorded
        // a gen 4 drive on a gen 3 link since v3 and could never say whose
        // decision that was; the port is now named, which does not answer it
        // either but makes it answerable. A fact, so it joins the canonical
        // form, so every identity moves once - by the same rule as every bump
        // below: a machine whose port was unknown and a machine whose port is
        // named are two different claims about what that machine is.
        //
        // THE COST IS A SECOND INVALIDATION IN TWO COMMITS, and it is taken
        // deliberately rather than smuggled: v5 is committed and pushed, so a
        // catalogue recorded against it exists and must not answer a v6
        // question. A machine that reported `cpu.governor = ?` and a machine
        // that reports its scheme are not the same description, and the whole
        // point of this line is that nobody finds that out by accident.
        let mut s = String::from("librarian-description-v7\n");
        for r in rows {
            if !r.is_fact() {
                continue;
            }
            let _ = writeln!(s, "{}\t{}\t{}", r.name, r.canonical_value(), r.limit.tag());
        }
        s
    }

    pub fn identity(&self) -> Identity {
        hash_bytes(self.canonical().as_bytes())
    }

    /// Everything the module proposes lifting. Proposals only.
    pub fn imposed(&self) -> Vec<&Resource> {
        self.resources
            .iter()
            .filter(|r| matches!(r.limit, Limit::Imposed(_)))
            .collect()
    }

    /// Every row where the platform's own declaration disagrees with the
    /// machine. Separate from `imposed()` because the remedy is different:
    /// nothing is unlocked, the number is simply not to be believed.
    pub fn misdeclared(&self) -> Vec<&Resource> {
        self.resources
            .iter()
            .filter(|r| matches!(r.limit, Limit::Misdeclared(_)))
            .collect()
    }

    /// THE ROWS ALONE, FOR A CALLER THAT HOLDS ONLY SOME OF THEM.
    ///
    /// `report` ends with this module's own footer: the description identity,
    /// the imposed count and the register of what was never measured. A
    /// Description holding only `crate::access`'s five rows has no business
    /// printing any of that. It never looked at the machine, so it cannot say
    /// what about the machine went unmeasured, and a gap register printed
    /// under five rows would claim a completeness nobody asked for.
    pub fn report_rows_only(&self) -> String {
        self.rows_table()
    }

    pub fn report(&self) -> String {
        let mut s = self.rows_table();
        let _ = writeln!(s, "\ndescription  {}", self.identity().short());
        let imposed = self.imposed();
        if imposed.is_empty() {
            let _ = writeln!(s, "imposed      none found by the checks that ran");
        } else {
            let _ = writeln!(s, "imposed      {} — proposed for lifting, not lifted", imposed.len());
        }
        let wrong = self.misdeclared();
        if wrong.is_empty() {
            let _ = writeln!(s, "misdeclared  none found by the checks that ran");
        } else {
            let _ = writeln!(
                s,
                "misdeclared  {} — the platform's own figure is not to be believed",
                wrong.len()
            );
        }
        self.write_gaps(&mut s);
        s
    }

    /// Every row, sized to what it actually holds, with its reasoning under
    /// it. Shared by both reports so that the two cannot drift.
    fn rows_table(&self) -> String {
        let mut rows: Vec<&Resource> = self.resources.iter().collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        // COLUMNS SIZED TO THE DATA, and the first version was not.
        //
        // It padded to a fixed 28 and 22, which is fine until a row has
        // something long to say - and the longest value in this report belongs
        // to the misdeclaration, the one finding on the machine this was
        // written for. Its value ran straight through the tag column and the
        // verdict landed in the middle of a sentence. The report is where a
        // person meets this module, so it is sized to what it actually holds.
        let nw = rows.iter().map(|r| r.name.chars().count()).max().unwrap_or(4);
        let vw = rows.iter().map(|r| r.value.chars().count()).max().unwrap_or(5);
        let mut s = String::new();
        for r in rows {
            let _ = writeln!(
                s,
                "{name:<nw$}  {value:<vw$}  {tag}",
                name = r.name,
                value = r.value,
                tag = r.limit.tag(),
                nw = nw,
                vw = vw,
            );
            // THE REASONING ON ITS OWN LINES, not in a fourth column. It runs
            // to a sentence or three because the method says to record the
            // reasoning and not just the verdict, and a paragraph pushed off
            // the right edge of a terminal is a paragraph nobody reads.
            for line in wrap(r.limit.note(), 76) {
                let _ = writeln!(s, "    {line}");
            }
        }
        s
    }

    /// WHAT THIS REPORT DOES NOT MEASURE, WITH EVERY ROUTE OUT OF IT.
    ///
    /// The register sat in a `const` that nothing outside the test suite ever
    /// read. So a person reading this report saw every row that COULD be read
    /// and had no way at all to learn which questions were never asked - eight
    /// of them, each with a route recorded beside it. A finding nobody is shown
    /// is not a finding that was reported.
    ///
    /// Every route is printed, including the ones nobody here can take, because
    /// the owner is the part a reader acts on. A ceiling owned by a part is a
    /// purchase; one owned by firmware is a different kind of afternoon; one
    /// owned by `code here` is ours, and overdue.
    fn write_gaps(&self, s: &mut String) {
        let _ = writeln!(
            s,
            "\nnot measured  {} gaps this module declares, each with every route found.",
            GAPS.len()
        );
        let _ = writeln!(
            s,
            "              A route is listed whether or not anyone here can take it:"
        );
        let _ = writeln!(
            s,
            "              a solution we will not perform is still the finding."
        );
        for gap in GAPS {
            let _ = writeln!(
                s,
                "\n  {}",
                gap.row.unwrap_or("(no row of its own - the absence is the gap)")
            );
            for line in wrap(gap.missing, 68) {
                let _ = writeln!(s, "      {line}");
            }
            for route in gap.routes {
                let mut first = true;
                for line in wrap(route.how, 60) {
                    if first {
                        let _ = writeln!(s, "      {:<10}  {line}", route.who.label());
                        first = false;
                    } else {
                        let _ = writeln!(s, "                  {line}");
                    }
                }
            }
        }
        // A blank line, because whatever the caller prints next is not a route.
        let _ = writeln!(s);
    }
}

/// Break a note into lines no wider than `width`, at word boundaries.
///
/// No hyphenation and no truncation: every word that was written comes out
/// the other side. A report that silently drops the end of a sentence is a
/// report that lies by omission, and the ends of these sentences are where
/// the reasoning is.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// WHOSE CACHE HIERARCHY THIS IS, WHICH IS NOT THE WHOLE MACHINE'S.
///
/// Both platforms report the caches **cpu 0** belongs to and no other core's -
/// the sysfs path reads `cpu0/cache`, and the kernel path filters on the
/// mask's first bit. That was a fair simplification while every core on a
/// machine was the same core. It is not one on a hybrid part, where a
/// performance core and an efficiency core have different L2s and often
/// different L2 sharing, so these rows describe one core type while the report
/// reads as though they described the machine.
///
/// The ROW says so rather than this comment saying it, because `schedule.rs`
/// divides the last level by the number of compilers it plans to run, and a
/// figure that is only cpu 0's over-plans the other kind of core.
const CACHE_IS_CPU_ZEROS_VIEW: &str =
    "silicon - but this is the hierarchy CPU 0 SEES AND NOT THE MACHINE'S. \
Both platforms read one core's caches here, which is the same answer for every \
core on a uniform part and the wrong one on a hybrid part, where performance \
and efficiency cores differ in their L2 and in what shares it";

/// Where a saved Description lives, beside the catalogue it qualifies.
pub fn description_path(catalogue_root: &Path) -> PathBuf {
    catalogue_root.join("description.txt")
}

/// Read a previously saved Description's identity.
///
/// Assessments produces the Description; everything above consumes it. Building
/// does not re-measure the machine, for two reasons. Architecturally it is a
/// different module's job. Practically, reading the platform means launching a
/// shell on some of them, and doing that per build cost nearly four seconds a
/// run - principle 9 applies to our own bookkeeping as much as to anything
/// else.
///
/// Absent returns `None`, and the identity then records the machine as
/// unmeasured. That is honest and it is also a different identity, which is
/// correct: a result produced without knowing the machine is not interchangeable
/// with one produced knowing it.
pub fn saved_description(catalogue_root: &Path) -> Option<Identity> {
    let text = std::fs::read_to_string(description_path(catalogue_root)).ok()?;
    Some(hash_bytes(text.as_bytes()))
}

impl Description {
    /// Write this Description beside a catalogue. The canonical form *is* the
    /// stored form, so what is read back hashes to what was measured.
    pub fn save(&self, catalogue_root: &Path) -> std::io::Result<PathBuf> {
        let path = description_path(catalogue_root);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, self.canonical())?;
        Ok(path)
    }
}

/// The parts of the machine that change between one run and the next.
///
/// Gate 2 requires the thermal state and governor recorded at the start and end
/// of every run, which means this has to be cheap enough to call twice per run:
/// file reads only, never a shell. `assess()` is not usable here — launching
/// PowerShell per probe is the four-second mistake already made once.
///
/// Where a platform exposes nothing cheaply the fact is recorded as unreadable
/// rather than left out. A run whose thermal state we could not see is a run
/// whose spread we cannot explain, and that belongs in the report rather than
/// in a footnote.
pub fn volatile_state() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let cpufreq = Path::new("/sys/devices/system/cpu/cpu0/cpufreq");
    let read = |p: PathBuf| std::fs::read_to_string(p).ok().map(|s| s.trim().to_string());

    out.push((
        "cpu.governor".into(),
        read(cpufreq.join("scaling_governor")).unwrap_or_else(|| "unreadable".into()),
    ));
    out.push((
        "cpu.cur_freq_khz".into(),
        read(cpufreq.join("scaling_cur_freq")).unwrap_or_else(|| "unreadable".into()),
    ));
    out.push(("thermal.max_millicelsius".into(), hottest_zone()));

    out.sort();
    out
}

/// The hottest thermal zone the host will show us, which is the figure that
/// explains a slow run on a handset.
fn hottest_zone() -> String {
    let Ok(zones) = std::fs::read_dir("/sys/class/thermal") else {
        return "unreadable".into();
    };
    let hottest = zones
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("thermal_zone"))
        .filter_map(|e| std::fs::read_to_string(e.path().join("temp")).ok())
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .max();
    match hottest {
        Some(t) => t.to_string(),
        None => "unreadable".into(),
    }
}

/// Measure this machine.
pub fn assess() -> Description {
    assess_for(&[std::env::current_dir().unwrap_or_default(), std::env::temp_dir()])
}

/// The same, told which directories the work will actually happen in.
///
/// THE FILESYSTEM IS PART OF THE MACHINE, and leaving it out was this module's
/// largest omission. [039](../experiments/039-sharing-the-headers/RESULT.md)
/// compiled one unit of libuv twice with the same binary and the same flags:
/// **893 ms with the tree on a 9p mount, 100 ms with it on the local disk**,
/// and four fifths of the difference was `is_file` calls searching the include
/// path. A machine description that reported eight cores and 32 GB and said
/// nothing about that would have described two machines identically while one
/// of them built nine times slower.
///
/// It is also the clean example of what this module is for. A translation layer
/// between two operating systems is not thermals and not binning: the hardware
/// underneath does a stat in microseconds and something in the way is charging
/// hundreds. That is an IMPOSED limit by this module's definition, and the
/// cheapest of all to lift - by moving the tree, which is what 039 did for a
/// 9x saving before any cache was written.
pub fn assess_for(paths: &[PathBuf]) -> Description {
    let mut resources = Vec::new();
    // WHAT THIS PROCESS MAY USE OF THE MACHINE, BEFORE ANYTHING ABOUT THE
    // MACHINE IS MEASURED.
    //
    // Every reading below is taken under whatever restriction is in force,
    // so the restriction belongs on the page before them. It is also the
    // defect `crate::access` was written for: this module reported eight
    // logical processors and `imposed: none found` while six of the eight
    // were unreachable from the process doing the reporting.
    resources.extend(crate::access::rows());
    // THE CORES FIRST, BEFORE THIS TOOL MAKES THE MACHINE BUSY ITSELF.
    //
    // Reading the platform launches a shell, and on the machine this was
    // written for that shell takes over a minute of real work. Measuring the
    // cores after it meant measuring them on a machine the tool had just
    // loaded and heated: the first reading came back at 3.1 billion ops/s and
    // 72% sustained, the second at 0.6 billion and 172% - a machine that
    // finished faster than it started, which nothing thermal can do. The
    // measurement has to come before the shell.
    cpu_rate(&mut resources);
    // The floating-point side goes here, beside the integer rate and for the
    // same reason: before the platform probe makes the machine busy.
    cpu_float(&mut resources);
    cpu(&mut resources);
    caches(&mut resources);
    memory(&mut resources);
    memory_ceiling(&mut resources);
    memory_bandwidth(&mut resources);
    memory_depth(&mut resources);
    thermal(&mut resources);
    platform(&mut resources);
    power_policy(&mut resources);
    // ONCE, BEFORE THE PROBES, AND SHARED BY ALL OF THEM. What it qualifies is
    // every filesystem reading below, and measuring it per directory would pay
    // for the same answer twice.
    let available = processor_availability();
    let mut seen: Vec<PathBuf> = Vec::new();
    for p in paths {
        if p.as_os_str().is_empty() || seen.contains(p) {
            continue;
        }
        seen.push(p.clone());
        filesystem(&mut resources, p, available);
    }
    accelerators(&mut resources);
    display(&mut resources);
    links(&mut resources);
    // LAST, AND FOR THE OPPOSITE REASON THE CORES ARE FIRST. This one
    // makes the machine busy with device traffic rather than with
    // arithmetic, and it is the only row that writes to the disk, so
    // nothing above it is measured on a machine this module has just
    // given 96 MB of work to. It is handed the deduplicated list so a
    // directory named twice is not written to twice.
    storage_transfer(&mut resources, &seen);
    Description { resources }
}

// ------------------------------------------- what the platform says it is
//
// ONE PROBE, CACHED, FOR THE WHOLE MODULE - AND EVERY SOURCE IN IT TIMED.
//
// Reading the platform means launching a shell on Windows, and doing that
// once per fact is the four-second mistake this module already made and wrote
// down. So every Windows figure anything below wants comes back from a single
// invocation, parsed once into `key=value` pairs and memoised for the life of
// the process.
//
// The first version of this took about fifty seconds, which is its own kind of
// dishonesty: a tool that charges a minute to tell you what your machine is
// does not get run. Each source was timed rather than guessed at, and three
// were replaced by something measured to be faster for the same answer:
//
//   Win32_Processor            9.3 s  -> the registry and the kernel, free
//   Get-PhysicalDisk          18.4 s  -> Win32_DiskDrive, 0.4 s
//   Get-PnpDevice + Property  20.6 s  -> Win32_PnPEntity's own CIM method, 2.3 s
//
// The link speeds are the interesting one. The data was never expensive; the
// `PnpDevice` PowerShell module was. `Win32_PnPEntity.GetDeviceProperties`
// returns the same DEVPKEY values through plain CIM, and names them, so they
// are read by name here instead of by index.
//
// THE UPSTREAM PORT COSTS ABOUT A SECOND AND IS WORTH IT. `storage.link`
// records a gen 4 drive on a gen 3 link and cannot say whether the port is gen
// 3 in silicon or held there, and the register used to leave it at that. The
// port's own four link properties come back EMPTY - measured, not assumed - so
// the operating system will not answer it; but the port NAMES ITSELF, and a
// question with the part number in it is one somebody can go and answer from a
// datasheet. Two routes were timed for the parent lookup: a `PNPClass='System'`
// filter at 1.05 s and an unfiltered enumeration at 0.94 s. The filtered one is
// used - the difference is inside the noise and the query is bounded.
//
// Two things were left alone because measuring said so. `Get-Service` takes
// 0.8 s and the obvious CIM replacement for it took 7.1 s - nine times worse.
// And the registry does not persist the PCIe link properties at all, which
// was checked before it was assumed.
//
// `volatile_state()` deliberately touches none of this. Gate 2 calls it twice
// per run and it stays file reads only.
const WINDOWS_PROBE: &str = r#"
$ErrorActionPreference='SilentlyContinue'
$o=New-Object Collections.ArrayList
$cpu0=Get-ItemProperty 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0'
$null=$o.Add("cpu.registry_mhz=$($cpu0.'~MHz')")
$null=$o.Add("cpu.registry_model=$($cpu0.ProcessorNameString)")
$rm=$cpu0.'~MHz'
$printed=0
if($cpu0.ProcessorNameString -match '@\s*([0-9.]+)\s*GHz'){ $printed=[int]([double]$matches[1]*1000) }
elseif($cpu0.ProcessorNameString -match '@\s*([0-9.]+)\s*MHz'){ $printed=[int][double]$matches[1] }
if($printed -gt 0 -and $rm -gt 0 -and $printed -gt $rm*1.02){
  $pf=Get-CimInstance Win32_PerfFormattedData_Counters_ProcessorInformation -Filter "Name='_Total'"
  $null=$o.Add("cpu.performance_pct=$($pf.PercentProcessorPerformance)")
  $null=$o.Add("cpu.counter_mhz=$($pf.ProcessorFrequency)")
}
$cs=Get-CimInstance Win32_ComputerSystem
$null=$o.Add("memory.total_mb=$([int]($cs.TotalPhysicalMemory/1MB))")
$null=$o.Add("machine.model=$($cs.Manufacturer) $($cs.Model)")
$a=Get-CimInstance Win32_PhysicalMemoryArray|Select-Object -First 1
$null=$o.Add("memory.declared_max_mb=$([int]($a.MaxCapacity/1024))")
$null=$o.Add("memory.slots=$($a.MemoryDevices)")
$m=@(Get-CimInstance Win32_PhysicalMemory)
$null=$o.Add("memory.modules=$($m.Count)")
if($m.Count -gt 0){
  $null=$o.Add("memory.rated_mhz=$($m[0].Speed)")
  $null=$o.Add("memory.configured_mhz=$($m[0].ConfiguredClockSpeed)")
}
$v=Get-CimInstance Win32_VideoController|Select-Object -First 1
$null=$o.Add("gpu.model=$($v.Name)")
$null=$o.Add("gpu.driver=$($v.DriverVersion)")
$null=$o.Add("display.mode=$($v.CurrentHorizontalResolution)x$($v.CurrentVerticalResolution)@$($v.CurrentRefreshRate)")
$gk='HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000'
if(Test-Path $gk){
  $g=Get-ItemProperty $gk
  $null=$o.Add("gpu.dedicated_mb=$([int]($g.'HardwareInformation.qwMemorySize'/1MB))")
}
$px=@()
foreach($x in Get-CimInstance -Namespace root\wmi -ClassName WmiMonitorListedSupportedSourceModes){
  foreach($mm in $x.MonitorSourceModes){ $px+=($mm.HorizontalActivePixels*$mm.VerticalActivePixels) }
}
if($px.Count -gt 0){ $null=$o.Add("display.panel_max_pixels=$(($px|Measure-Object -Maximum).Maximum)") }
$dk=@(Get-CimInstance Win32_DiskDrive|Where-Object {$_.PNPDeviceID -notlike 'USBSTOR*'})|Select-Object -First 1
if($dk){
  $null=$o.Add("storage.model=$($dk.Model)")
  if($dk.PNPDeviceID -match 'VEN_NVME'){ $null=$o.Add("storage.bus=NVMe") }
  elseif($dk.InterfaceType){ $null=$o.Add("storage.bus=$($dk.InterfaceType)") }
}
$K='{3ab22e31-8264-4b4e-9af5-a8d2d8e33e62}'
$ctl=@(Get-CimInstance Win32_PnPEntity -Filter "PNPClass='SCSIAdapter'"|Where-Object {$_.DeviceID -like 'PCI\*'})|Select-Object -First 1
if($ctl){
  $lk=Invoke-CimMethod -InputObject $ctl -MethodName GetDeviceProperties -Arguments @{devicePropertyKeys=@("$K 9","$K 10","$K 11","$K 12")}
  foreach($p in $lk.deviceProperties){
    switch($p.KeyName){
      'DEVPKEY_PciDevice_CurrentLinkSpeed' { $null=$o.Add("storage.link_gen=$($p.Data)") }
      'DEVPKEY_PciDevice_CurrentLinkWidth' { $null=$o.Add("storage.link_width=$($p.Data)") }
      'DEVPKEY_PciDevice_MaxLinkSpeed' { $null=$o.Add("storage.link_gen_max=$($p.Data)") }
      'DEVPKEY_PciDevice_MaxLinkWidth' { $null=$o.Add("storage.link_width_max=$($p.Data)") }
    }
  }
  $PK='{4340a6c5-93fa-4706-972c-7b648008a5a7}'
  $pr=Invoke-CimMethod -InputObject $ctl -MethodName GetDeviceProperties -Arguments @{devicePropertyKeys=@("$PK 8")}
  $up=($pr.deviceProperties|Where-Object {$_.KeyName -eq 'DEVPKEY_Device_Parent'}).Data
  if($up){
    $br=@(Get-CimInstance Win32_PnPEntity -Filter "PNPClass='System'"|Where-Object {$_.DeviceID -eq $up})|Select-Object -First 1
    if($br.Name){ $null=$o.Add("storage.port=$($br.Name)") }
  }
}
$ps='HKLM:\SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes'
$act=(Get-ItemProperty $ps).ActivePowerScheme
if($act){
  $null=$o.Add("power.scheme_guid=$act")
  $sub='54533251-82be-4824-96c1-47b60b740d00'
  $settings=@(@('throttle_min','893dee8e-2bef-41e0-89c6-b55d0929964c'),@('throttle_max','bc5038f7-23e0-4960-96da-33abaf5935ec'),@('boost_mode','be337238-0d82-4146-a960-4f3749d470c7'))
  foreach($s in $settings){
    $k="$ps\$act\$sub\$($s[1])"
    $ac=$null;$dc=$null
    if(Test-Path $k){ $r=Get-ItemProperty $k; $ac=$r.ACSettingIndex; $dc=$r.DCSettingIndex }
    if($null -eq $ac){
      $d="HKLM:\SYSTEM\CurrentControlSet\Control\Power\PowerSettings\$sub\$($s[1])\DefaultPowerSchemeValues\$act"
      if(Test-Path $d){ $r=Get-ItemProperty $d; $ac=$r.ACSettingIndex; $dc=$r.DCSettingIndex }
    }
    if($null -ne $ac){ $null=$o.Add("power.$($s[0])_ac=$ac") }
    if($null -ne $dc){ $null=$o.Add("power.$($s[0])_dc=$dc") }
  }
}
$svc=@(Get-Service|Where-Object {$_.Status -eq 'Running' -and $_.DisplayName -match 'Dynamic Tuning|Dynamic Platform|Thermal Framework'})
if($svc.Count -gt 0){ $null=$o.Add("power.policy_agent=$($svc[0].Name)") }
$q="Name LIKE '%Neural%' OR Name LIKE '%Gaussian%' OR Name LIKE '%AI Boost%' OR Name LIKE '%NPU%' OR Name LIKE '%VPU%' OR Name LIKE '%XDNA%' OR Name LIKE '%Hexagon%' OR Name LIKE '%Movidius%'"
$ai=@(Get-CimInstance Win32_PnPEntity -Filter $q|Where-Object {$_.Name -match '\bNPU\b|\bVPU\b|\bXDNA\b|\bGNA\b|Gaussian|Neural|AI Boost|Hexagon|Movidius'})
if($ai.Count -gt 0){
  $null=$o.Add("accelerator.inference=$($ai[0].Name)")
  $null=$o.Add("accelerator.inference_status=$($ai[0].Status)")
  $null=$o.Add("accelerator.inference_problem=cm_error_$($ai[0].ConfigManagerErrorCode)")
}
$o -join [Environment]::NewLine
"#;

fn windows_facts() -> &'static BTreeMap<String, String> {
    static FACTS: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    FACTS.get_or_init(|| {
        let mut map = BTreeMap::new();
        if !cfg!(windows) {
            return map;
        }
        let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", WINDOWS_PROBE])
            .output()
        else {
            return map;
        };
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some((k, v)) = line.trim().split_once('=') {
                let v = v.trim();
                if !v.is_empty() {
                    map.insert(k.trim().to_string(), v.to_string());
                }
            }
        }
        map
    })
}

/// One figure from the platform's own story, or nothing. Never a default:
/// a fact we could not read is reported as unmeasured by the caller.
fn win(key: &str) -> Option<&'static str> {
    windows_facts().get(key).map(|s| s.as_str())
}

/// THE VERDICT FOR A ROW WHOSE PROBE FOUND NOTHING, AND THE REASON IT IS A ROW
/// AT ALL RATHER THAN A GAP.
///
/// This module's own header has said from the beginning that a fact which
/// cannot be measured is *recorded as unmeasured - never guessed, never
/// quietly omitted*. In ten places it was quietly omitted: a `if let Some`
/// with no else, a `match` with a `_ => {}`, an early `return`. Six of those
/// ten were facts.
///
/// THAT IS NOT A TIDINESS PROBLEM, IT IS THE IDENTITY BUG AGAIN. All six came
/// from the single memoised platform probe, so a machine where that probe
/// fails - a slow shell, a locked-down host, no PowerShell at all - did not
/// report those rows as unknown. It dropped them, the canonical form lost six
/// lines, and the same machine hashed to a different identity. The stability
/// test two hundred lines down cannot catch it, because `windows_facts` is a
/// `OnceLock`: two assessments in one process read the same map and always
/// agree. It only ever appears across runs, which is exactly where a catalogue
/// lives.
///
/// So every probe now produces its row whether or not it found anything, and
/// the row builders are pure functions over `Option`s so that absence can be
/// tested without making a probe fail.
///
/// The boundary is worth stating, because "a row for what we might not have"
/// has no natural end: there is no row here for a device this module has no
/// check for. **A probe implies a row, present or absent. No probe implies no
/// row** - and that is honest, because a row asserting the absence of something
/// never looked for would be the datasheet problem with its sign flipped.
fn unlooked(what: &str) -> Limit {
    Limit::Unmeasured(format!(
        "{what}. The row is present and unanswered rather than missing: a \
description that leaves a resource out is not a smaller description of the same \
machine but a different claim about what that machine is, and a probe that fails \
must never be able to move a machine identity"
    ))
}

// ------------------------------------------- what this module does not measure

/// WHAT THIS MODULE DOES NOT MEASURE, DECLARED WHERE A TEST CAN READ IT.
///
/// Every gap in this module used to live in prose - a paragraph in
/// `docs/ASSESSMENTS.md`, a comment, a sentence in a report. That makes the
/// test suite a record of what was FIXED and nothing else, so it can only ever
/// tell you about work already done. Nothing failed when a gap quietly closed,
/// nothing failed when a probe that cannot read was added without a word about
/// it, and the only way to know what was missing was to read the whole file and
/// believe the comments.
///
/// This module already contained the counter-example. `gpu.rs` carries
/// `the_loader_is_wired_for_both_platforms_including_the_one_it_has_not_run_on`,
/// a test whose whole job is to assert that something is UNPROVEN - the
/// `dlopen` branch compiles, names plausible libraries, and has never loaded
/// anything. One test doing this properly, and the pattern was never
/// generalised.
///
/// So the register is the declaration and [`tests`] holds the two assertions
/// that make it binding:
///
/// - **Every entry here is still open.** A row declared unreadable that starts
///   reading means the gap CLOSED, and the test fails until this list says so.
/// - **Every unmeasured row is declared.** A probe that cannot read, with no
///   entry here and not named in [`WITHHELD`], fails the suite. That is the
///   direction that makes the register complete rather than decorative.
///
/// THE SECOND ONE FAILS ON A DIFFERENT MACHINE, DELIBERATELY. On a part that
/// enumerates an inference unit, `accelerator.inference` reads and the first
/// test fails saying the gap has closed. That is the finish line working: the
/// register describes what is missing HERE, and a machine where something is no
/// longer missing must change the record rather than pass quietly. A test that
/// cannot fail when the world changes is not measuring the world.
struct Gap {
    /// THE PLATFORMS THIS ENTRY IS ABOUT, OR EMPTY FOR ALL OF THEM.
    ///
    /// The register says what is missing HERE, and "here" became two machines
    /// the day this tree got a native Linux build. `power.policy_agent` is the
    /// worked example and the one that failed: a vendor power and thermal
    /// agent sets the package's sustained envelope from firmware tables on the
    /// Windows host, and in the distro there is no such agent and nothing is
    /// restricting anything - so the row reads `unrestricted` rather than
    /// `unmeasured`. Asserting the gap there would be asserting a fact about a
    /// machine that does not have it.
    ///
    /// Empty means every platform, which is what nearly every entry wants: a
    /// question nobody's operating system answers is a gap wherever you stand.
    only_on: &'static [&'static str],
    /// The row this is about, or `None` when the absence of a row is the gap.
    row: Option<&'static str>,
    /// What is missing.
    missing: &'static str,
    /// EVERY ROUTE TO CLOSING IT, AND WHO CAN TAKE EACH ONE.
    ///
    /// This was one sentence - `closes_when` - and one sentence holds one
    /// route, so the register recorded the first route thought of and nothing
    /// about whose hands it was in. That is the narrow reading of a limit this
    /// whole module exists to refuse: a cap can sit at a fuse, a firmware
    /// table, a driver, a kernel policy, a runtime's dispatch or a licence,
    /// and checking the layer you happened to think of is not an audit.
    ///
    /// So a gap lists every route found, each owned, INCLUDING THE ONES NOBODY
    /// HERE CAN TAKE. A solution we will not perform is still the finding: it
    /// is what tells the reader whether the ceiling belongs to the machine or
    /// to the product. A report listing only the routes its author was willing
    /// to walk is an edited report, and nothing in it says what was left out.
    routes: &'static [Route],
    /// How a test can tell whether it is still open.
    state: State,
}

/// One way out, and whose hands it is in.
struct Route {
    /// What would close it - a condition, never a promise about when.
    how: &'static str,
    /// Who can take this route.
    who: Who,
}

/// WHOSE HANDS A ROUTE IS IN.
///
/// Worth naming because the answer is usually not "nobody" and rarely "us",
/// and a register that does not say which cannot be read as a work list by
/// anybody. Ordered roughly by how close the lever is to this tree.
#[derive(PartialEq, Eq, Debug, Clone, Copy)]
enum Who {
    /// A change in this tree closes it: this module's own backlog, and the
    /// only owner that is ours. An entry here is work owed rather than a fact
    /// about the machine.
    CodeHere,
    /// A different component, fitted. The panel is the worked example.
    APart,
    /// Firmware, config space, or a setting below the operating system.
    Firmware,
    /// The vendor's own documentation, driver or tool.
    Vendor,
    /// The platform would have to publish it to user space at all.
    Platform,
}

impl Who {
    /// The word the report prints.
    fn label(self) -> &'static str {
        match self {
            Who::CodeHere => "code here",
            Who::APart => "a part",
            Who::Firmware => "firmware",
            Who::Vendor => "vendor",
            Who::Platform => "platform",
        }
    }
}

/// What a test may assert about a gap, which is not the same question for all
/// of them.
#[derive(PartialEq, Eq, Debug)]
enum State {
    /// The row exists and reads unmeasured, and nothing here can change that.
    /// If it ever reads, this entry is stale.
    Unreadable,
    /// There is no row at all. If one appears under this name, the gap closed.
    NoRow,
    /// The row reads a number and what is missing is the CAUSE behind it.
    /// Nothing in the value can show this one closing, so the test checks only
    /// that the row is still there to be explained.
    Unexplained,
    /// A path that compiles here and has never executed. Only a run on that
    /// platform closes it, and it carries the test that says it is unproven.
    Unexecuted { proof: &'static str },
}

/// The gaps, each one measured into existence rather than imagined.
const GAPS: &[Gap] = &[
    Gap {
        only_on: &[],
        row: Some("accelerator.inference"),
        missing: "any inference unit on this platform. A unit hidden by firmware and a \
        unit that was never fitted look identical from here",
        routes: &[
            Route { how: "a platform enumerates one", who: Who::Platform },
            Route {
                how: "the part's own datasheet names a unit this check cannot see, \
                which is the next place to look and is why the row says so rather than \
                reporting an absence",
                who: Who::Vendor,
            },
        ],
        state: State::Unreadable,
    },
    Gap {
        // A VENDOR POWER AGENT IS A FACT ABOUT THE WINDOWS HOST. In the
        // distro nothing is enforcing an envelope, so the row reads
        // `unrestricted` and there is no gap to claim.
        only_on: &["windows"],
        row: Some("power.policy_agent"),
        missing: "the package's sustained power envelope. A vendor policy agent is \
        running and sets it from firmware tables; the agent is named and its tables \
        are not readable",
        routes: &[
            Route {
                how: "RAPL or the vendor's own MSRs are read, which needs a kernel \
                driver rather than a user-space probe",
                who: Who::Firmware,
            },
            Route {
                how: "the vendor's own policy tool reports the envelope it is \
                enforcing - the agent is named here precisely so that it can be asked",
                who: Who::Vendor,
            },
        ],
        state: State::Unreadable,
    },
    Gap {
        only_on: &[],
        row: Some("memory.declared_max_mb"),
        missing: "whether the controller would take more than the firmware declares. \
        The slots are full and the figure is a firmware table, not a measurement",
        routes: &[
            Route {
                how: "SMBIOS type 16 is read directly rather than through the \
                platform's summary of it",
                who: Who::Firmware,
            },
            Route {
                how: "modules settle it by being fitted, which is the only route that \
                produces a measurement rather than another declaration",
                who: Who::APart,
            },
        ],
        state: State::Unreadable,
    },
    Gap {
        only_on: &[],
        row: Some("storage.link"),
        missing: "why a gen 4 device trained at gen 3. Silicon and a firmware cap look \
        the same from the operating system",
        routes: &[
            Route {
                how: "the port's own capability register is read, which needs config \
                space. MEASURED AND NOT ASSUMED: the upstream root port does enumerate \
                here and its four link DEVPKEYs come back empty, so this platform will \
                not answer it",
                who: Who::Firmware,
            },
            Route {
                how: "the port is identified and its generation read from the \
                chipset's own documentation. `storage.port` names it for exactly this \
                reason - a question nobody can answer is worth less than the same \
                question with the part number in it",
                who: Who::Vendor,
            },
        ],
        state: State::Unreadable,
    },
    Gap {
        only_on: &[],
        row: Some("thermal.max_millicelsius"),
        missing: "any temperature. Four sources were tried and all four are empty on \
        this platform",
        routes: &[
            Route { how: "a platform publishes one to user space", who: Who::Platform },
            Route {
                how: "a vendor driver is read, which is the only remaining route after \
                the four this module already tried and reported by name",
                who: Who::Vendor,
            },
        ],
        state: State::Unreadable,
    },
    Gap {
        only_on: &[],
        row: None,
        missing: "a row for long-horizon decay. `cpu.sustained_pct` measures about a \
        second, and a machine whose capability halves over a working session is \
        invisible to that window",
        routes: &[
            Route {
                how: "a row exists that samples over minutes rather than a second, \
                which needs somewhere to keep the samples between runs - and the \
                catalogue this description is already saved beside is somewhere. OURS, \
                therefore, and owed",
                who: Who::CodeHere,
            },
        ],
        state: State::NoRow,
    },
    Gap {
        only_on: &[],
        row: Some("fs.stat_us"),
        missing: "the cause behind what a stat costs. The number is measured per \
        directory; whether a filter driver, a translation layer or the medium is \
        responsible is not",
        routes: &[
            Route {
                how: "kernel tracing or ETW is read, which is a different kind of \
                probe from anything here",
                who: Who::CodeHere,
            },
            Route {
                how: "the filter drivers on the volume are enumerated, which names the \
                candidates without attributing the cost to any of them",
                who: Who::Platform,
            },
        ],
        state: State::Unexplained,
    },
    Gap {
        only_on: &[],
        row: None,
        missing: "any execution of the Linux loader branch in `crate::gpu`. It \
        compiles under cfg and has never loaded a library",
        routes: &[
            Route {
                how: "this runs on Linux, where `measure` is what proves it",
                who: Who::CodeHere,
            },
        ],
        state: State::Unexecuted {
            proof: "gpu::tests::the_loader_is_wired_for_both_platforms_including_the_one_it_has_not_run_on",
        },
    },
    // THE GAP THIS REGISTER WAS MISSING, AND IT WAS MISSING BECAUSE THE ROW IT
    // IS ABOUT SOUNDED FINISHED.
    //
    // `display.mode` classifies a panel at its own ceiling as PHYSICAL and said
    // so in a sentence that closed the subject: *a pixel grid is not a policy,
    // this one is the glass*. Every word of that is true about the glass and
    // none of it is an answer about the machine. A panel is a FITTED COMPONENT,
    // so the ceiling it advertises is the ceiling of the part somebody chose -
    // and on the machine this was written for that part is a 1366x768 panel in
    // a chassis whose display controller drives far more. The report named a
    // physical limit, respected it, and recorded no route at all, which is how
    // a product decision gets filed as a property of silicon.
    //
    // It is the same error as reading a blown fuse as a yield fact. The check
    // was not wrong; the register was incomplete, and nothing could fail while
    // it was, because a gap nobody declares is a gap no test can see.
    Gap {
        only_on: &[],
        row: Some("display.mode"),
        missing: "whether this chassis and its display controller would drive a denser \
        panel. The row measures the fitted panel's own ceiling, which is the ceiling \
        of a component and not of the machine",
        routes: &[
            Route {
                how: "a denser panel is fitted, which is the route that settles it - \
                and the one this row's wording used to foreclose by calling the glass \
                the end of the matter",
                who: Who::APart,
            },
            Route {
                how: "the chassis service documentation is read for the panel options \
                this port was qualified with, which answers it without buying anything",
                who: Who::Vendor,
            },
            Route {
                how: "the display controller's own maximum mode is read rather than \
                the panel's mode list, which is what would let this module tell a \
                panel at the machine's ceiling from a panel below it",
                who: Who::CodeHere,
            },
        ],
        state: State::Unexplained,
    },
];


/// A ROW THAT GOES UNREAD BECAUSE THE MACHINE HAS NO SUCH PART, WHICH IS NOT A
/// GAP IN THIS MODULE.
///
/// THE DISTRO IS THE CASE THAT FORCED THIS. Running the whole suite in WSL for
/// the first time, ten rows came back unmeasured and undeclared: no cpufreq,
/// no graphics unit, no display mode, no storage device, no memory slots.
/// Every one of them reads on the Windows host standing next to it, on the
/// same silicon - what changed is that a virtual machine publishes almost none
/// of it.
///
/// That is not work owed. A machine with no graphics unit reporting `gpu = ?`
/// is a machine with no graphics unit, and a register that called it a gap
/// would be a backlog of other people's hardware. The distinction this whole
/// module exists for applies to itself here: a limit of the machine is not a
/// limit of the code.
///
/// AND IT COSTS NO COVERAGE WHERE THE PART IS REALLY THERE. Each entry names
/// the platforms the row MUST still read on, so a Windows regression that made
/// `gpu` stop reading still fails the suite. The acceptance applies only where
/// the row was never going to read.
///
/// WHAT IT DOES COST, stated: on a bare-metal Linux these rows WOULD read, and
/// this list would accept them unread there. Narrowing that needs the module
/// to tell a host that publishes no device from a probe that failed, which is
/// the `storage.link` problem in another costume and is not solved here.
struct Absent {
    /// The row.
    row: &'static str,
    /// Why this kind of host publishes nothing here.
    because: &'static str,
    /// Platforms where the row must still read, so accepting it elsewhere
    /// takes nothing away.
    must_read_on: &'static [&'static str],
}

const ABSENT: &[Absent] = &[
    Absent {
        row: "cpu.max_freq_khz",
        because: "a virtual machine exposes no cpufreq at all, so there is no \
declared ceiling to read and no silicon maximum to compare it against",
        // EMPTY, AND IT HAS TO BE: this is cpufreq's own row name and Windows
        // does not emit it at all - that platform answers the same question
        // through `cpu.max_freq_mhz` and `cpu.max_freq_pct`. Declaring it
        // readable on Windows failed the suite there, which is this list
        // learning the lesson the register above it had just learned.
        must_read_on: &[],
    },
    Absent {
        row: "cpu.governor",
        because: "neither a cpufreq governor nor a Windows power scheme exists in a \
distro, so this machine's processor power policy is genuinely unpublished",
        must_read_on: &["windows"],
    },
    Absent {
        row: "cpu.max_freq_pct",
        because: "the Windows counterpart of a cpufreq ceiling, and there is no \
Windows power policy in a distro to read it from",
        must_read_on: &["windows"],
    },
    Absent {
        row: "memory.slots",
        because: "a virtual machine has no board and publishes no slot count",
        must_read_on: &["windows"],
    },
    Absent {
        row: "memory.clock_mhz",
        because: "the modules' rated speed is an SMBIOS fact and a virtual machine \
publishes no SMBIOS memory table",
        must_read_on: &["windows"],
    },
    Absent {
        row: "gpu",
        because: "no graphics unit is enumerated in the distro - the host's unit is \
not passed through - so there is no device to dispatch to",
        // EMPTY for a different reason from the row above: this row EXISTS
        // ONLY in the absent case. A machine with a graphics unit reports
        // `gpu.model`, `gpu.compute` and the rate rows instead and never emits
        // a bare `gpu` at all, so there is no platform on which it must read.
        must_read_on: &[],
    },
    Absent {
        row: "display.mode",
        because: "a distro with no display server attached publishes no mode list",
        must_read_on: &["windows"],
    },
    Absent {
        row: "storage.model",
        because: "the distro's root is a virtual disk and no physical storage device \
is enumerated behind it",
        must_read_on: &["windows"],
    },
    Absent {
        row: "storage.bus",
        because: "nothing names a bus for a virtual disk",
        must_read_on: &["windows"],
    },
    Absent {
        row: "storage.port",
        because: "nothing names a port for a virtual disk, so the question \
`storage.link` raises cannot even be addressed to a part",
        must_read_on: &["windows"],
    },
];

/// Whether this row is unread because the host has no such part.
fn absent_on_this_host(name: &str) -> bool {
    ABSENT
        .iter()
        .any(|a| a.row == name && !a.must_read_on.contains(&std::env::consts::OS))
}

/// ROWS THEIR OWN CONTROL CAN REFUSE, WHICH IS NOT THE SAME AS A GAP.
///
/// Every arithmetic and bandwidth row here is taken from the difference between
/// two runs, and the control is that the time moves with the work. On a busy
/// machine that control fires and the row withholds - the same row reads on a
/// quiet one. So a test must demand neither answer from them, and they are
/// named here rather than left to widen the register into meaninglessness.
///
/// `cpu.fp32_flops_per_s` is the measured case: six assessments of one
/// unchanging part gave control ratios of 18, 31, 98, 138 and 219 per cent, and
/// one run where the doubled loop was not slower at all. Two of those six
/// reported a figure.
const WITHHELD: &[&str] = &[
    "cpu.chain_ops_per_s",
    "cpu.fp32_flops_per_s",
    "cpu.sustained_pct",
    "gpu.compute",
    // NOT A RATE, AND STILL CONTINGENT. `gpu.fp64` reads `absent` when the
    // dispatch path reaches the unit and reads its extension list, and
    // withholds when nothing reached the unit at all - so the same machine
    // answers it on one run and not the next. This entry was added because the
    // completeness test below refused the suite on the register's first run: a
    // row I had not thought of, which is the whole reason that test exists.
    "gpu.fp64",
    "gpu.fma_flops_per_s",
    "gpu.half_flops_per_s",
    "gpu.int8_ops_per_s",
    "gpu.read_gb_s",
    "gpu.sustained_pct",
    "memory.copy_mb_s",
    "memory.latency_ns",
    "memory.threads_copy_mb_s",
    "storage.write_mb_s",
];

/// Whether a row is one the register accounts for without demanding an answer.
///
/// The filesystem rows carry the directory they measured in their name, so they
/// are matched by shape rather than by equality - a name that contains a user's
/// path cannot be a constant in this file.
fn withheld_or_path_row(name: &str) -> bool {
    WITHHELD.contains(&name)
        || (name.starts_with("fs.") && (name.ends_with(".stat_us") || name.ends_with(".read64k_us")))
}

// ---------------------------------------------------------------- CPU

fn cpu(out: &mut Vec<Resource>) {
    let logical = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);

    let physical = physical_cores();

    out.push(Resource {
            class: None,
        name: "cpu.logical".into(),
        value: logical.to_string(),
        limit: Limit::Physical("topology".into()),
    });

    match physical {
        Some(p) => {
            out.push(Resource {
            class: None,
                name: "cpu.physical".into(),
                value: p.to_string(),
                limit: Limit::Physical("topology".into()),
            });
            // Principle 5. A build scheduled by one integer cannot tell these
            // apart, and compilation is memory-bound, so two compilers on one
            // physical core evict each other.
            let smt = logical > p;
            out.push(Resource {
            class: None,
                name: "cpu.smt".into(),
                value: if smt { "on".into() } else { "off".into() },
                limit: Limit::Physical(if smt {
                    "sibling threads share execution ports".into()
                } else {
                    "one thread per core".into()
                }),
            });
        }
        None => {
            out.push(Resource {
                class: None,
                name: "cpu.physical".into(),
                value: "?".into(),
                limit: Limit::Unmeasured("no topology source on this platform".into()),
            });
            // AND THE SMT ROW, WHICH USED TO VANISH WITH IT. Whether sibling
            // threads share execution ports is unanswerable without a physical
            // core count - but unanswerable is a verdict, and dropping the row
            // instead took a line out of the canonical form.
            out.push(Resource::fact(
                "cpu.smt",
                "?",
                unlooked(
                    "whether sibling threads share execution ports cannot be told \
without a physical core count, and this platform published none",
                ),
            ));
        }
    }

    frequency_cap(out);
    governor(out);
}

fn physical_cores() -> Option<usize> {
    if let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") {
        let cores: Option<usize> = text
            .lines()
            .find(|l| l.starts_with("cpu cores"))
            .and_then(|l| l.split(':').nth(1))
            .and_then(|v| v.trim().parse().ok());
        if cores.is_some() {
            return cores;
        }
    }
    // THE KERNEL, NOT WMI. `Win32_Processor` answers this in 9.3 measured
    // seconds and needs a shell to do it; the topology API answers it in
    // microseconds and needs nothing.
    windows_physical_cores()
}

/// A frequency ceiling below what the silicon reports is the clean example of
/// an imposed limit: the hardware says it can do more, and policy says no.
fn frequency_cap(out: &mut Vec<Resource>) {
    let base = Path::new("/sys/devices/system/cpu/cpu0/cpufreq");
    let read = |f: &str| -> Option<u64> {
        std::fs::read_to_string(base.join(f))
            .ok()
            .and_then(|s| s.trim().parse().ok())
    };
    match (read("cpuinfo_max_freq"), read("scaling_max_freq")) {
        (Some(hw), Some(set)) if set < hw => out.push(Resource {
            class: None,
            name: "cpu.max_freq_khz".into(),
            value: format!("{set} of {hw}"),
            limit: Limit::Imposed(format!(
                "ceiling set {:.1}% below what the silicon reports",
                100.0 - (set as f64 / hw as f64) * 100.0
            )),
        }),
        (Some(hw), Some(_)) => out.push(Resource {
            class: None,
            name: "cpu.max_freq_khz".into(),
            value: hw.to_string(),
            limit: Limit::Unrestricted,
        }),
        // NOT "unmeasured" ANY MORE. A platform with no cpufreq still has an
        // opinion about this machine, and on Windows that opinion is where the
        // 1690 MHz came from.
        _ => declared_frequency(out),
    }
}

/// A conservative default is a limit set by a build rather than by the
/// hardware's envelope. Imposed, and the cheapest of all to lift.
fn governor(out: &mut Vec<Resource>) {
    let p = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor";
    match std::fs::read_to_string(p) {
        Ok(g) => {
            let g = g.trim().to_string();
            let conservative = matches!(g.as_str(), "powersave" | "conservative");
            out.push(Resource {
            class: None,
                name: "cpu.governor".into(),
                value: g,
                limit: if conservative {
                    Limit::Imposed("a policy default, not a thermal limit".into())
                } else {
                    Limit::Unrestricted
                },
            });
        }
        // NOT "no cpufreq governor exposed" ANY MORE, WHICH WAS TRUE AND
        // USELESS. A platform without cpufreq still has a processor power
        // policy; Windows publishes one and this module reported `?` for it
        // while a shell two directories away could read it. The row said
        // nothing about the machine and everything about where we had looked.
        Err(_) => out.extend(governor_rows(
            win("power.scheme_guid"),
            win("power.boost_mode_ac").and_then(|v| v.parse::<u32>().ok()),
            win("power.throttle_max_ac").and_then(|v| v.parse::<u32>().ok()),
            win("power.throttle_max_dc").and_then(|v| v.parse::<u32>().ok()),
            win("power.throttle_min_ac").and_then(|v| v.parse::<u32>().ok()),
        )),
    }
}

/// WINDOWS' ANSWER TO A GOVERNOR, WHICH IS THREE SETTINGS RATHER THAN ONE
/// WORD.
///
/// Linux hands over a single token - `powersave`, `performance`, `schedutil` -
/// and the whole policy is in it. Windows splits the same question up:
///
/// - **the active power scheme**, which is the closest thing to the governor's
///   name and the thing a person actually chooses;
/// - **`PERFBOOSTMODE`**, which decides whether turbo happens at all and is
///   therefore the setting with teeth;
/// - **`PROCTHROTTLEMAX`**, a percentage ceiling on the processor, which is
///   the exact counterpart of `scaling_max_freq` sitting below
///   `cpuinfo_max_freq` - the clean imposed limit [`frequency_cap`] catches on
///   Linux and nothing caught here.
///
/// So this produces two rows: the policy, and the ceiling. The ceiling is the
/// one that can be a finding. On the machine this was written for it reads 100
/// and is `Unrestricted`, which is the answer being right rather than the check
/// being absent - and that distinction is the whole reason the row exists
/// instead of a comment saying Windows has no governor.
///
/// THE AC VALUE DECIDES THE VERDICT AND THE DC VALUE IS RECORDED BESIDE IT. A
/// lower ceiling on battery is power management doing its job and must not be
/// reported as a cap; a lower ceiling on mains is somebody's policy. Reading
/// which one is in force would cost another CIM call, so the row classifies the
/// unconstrained state and says what the other one is.
fn governor_rows(
    scheme: Option<&str>,
    boost: Option<u32>,
    ceiling_ac: Option<u32>,
    ceiling_dc: Option<u32>,
    floor_ac: Option<u32>,
) -> Vec<Resource> {
    let mut out = Vec::new();

    match scheme {
        Some(guid) => {
            let name = power_scheme_name(guid);
            let boost_name = boost.map(boost_mode_name).unwrap_or("boost mode unread");
            let value = format!("{name}, {boost_name}");
            // Turbo switched off by policy is the strongest finding available
            // here: the silicon's whole upper range withheld by a setting.
            let limit = if boost == Some(0) {
                Limit::Imposed(format!(
                    "the power scheme is {name} and processor boost is DISABLED by \
policy, so the part is held at its base clock and its entire turbo range is \
withheld by a setting rather than by thermals"
                ))
            } else if name == "Power saver" {
                Limit::Imposed(
                    "a policy default, not a thermal limit - the same finding this \
module reports for a `powersave` governor on Linux"
                        .into(),
                )
            } else {
                Limit::Unrestricted
            };
            out.push(Resource::fact("cpu.governor", value, limit));
        }
        None => out.push(Resource::fact(
            "cpu.governor",
            "?",
            unlooked(
                "neither a cpufreq governor nor a Windows power scheme could be read \
here, so this machine's processor power policy is unknown",
            ),
        )),
    }

    match (ceiling_ac, ceiling_dc) {
        (Some(ac), dc) if ac < 100 => out.push(Resource::fact(
            "cpu.max_freq_pct",
            format!("{ac} of 100"),
            Limit::Imposed(format!(
                "the processor is held at {ac}% of its range on mains by the active \
power scheme, {}% below what the hardware offers. This is the same shape of limit \
as a cpufreq ceiling below the silicon's own maximum: a setting, not a thermal \
event, and the cheapest of all to lift{}",
                100 - ac,
                match dc {
                    Some(d) if d != ac => format!(" (on battery it is {d}%)"),
                    _ => String::new(),
                }
            )),
        )),
        (Some(ac), _) => out.push(Resource::fact(
            "cpu.max_freq_pct",
            ac.to_string(),
            Limit::Unrestricted,
        )),
        (None, _) => out.push(Resource::fact(
            "cpu.max_freq_pct",
            "?",
            unlooked("no processor throttle ceiling could be read on this platform"),
        )),
    }
    // The floor is read and deliberately not a row of its own: a low minimum
    // processor state is how a machine idles cheaply and is not a limit on what
    // it can do when asked. It belongs in the note or nowhere.
    let _ = floor_ac;
    out
}

/// The schemes Windows ships, by the GUIDs it ships them under.
///
/// A custom scheme keeps the head of its GUID so that two different custom
/// schemes do not hash to one machine. The friendly name is NOT read from the
/// registry: the `(default)` value beside the scheme key is empty on this
/// machine, so it would produce a blank for a row that is in the identity.
fn power_scheme_name(guid: &str) -> String {
    match guid.trim().to_ascii_lowercase().as_str() {
        "381b4222-f694-41f0-9685-ff5bb260df2e" => "Balanced".into(),
        "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c" => "High performance".into(),
        "a1841308-3541-4fab-bc81-f71556f20b4a" => "Power saver".into(),
        "e9a42b02-d5df-448d-aa00-03f14749eb61" => "Ultimate performance".into(),
        other => format!(
            "a custom scheme {}",
            other.split('-').next().unwrap_or("unknown")
        ),
    }
}

/// `PERFBOOSTMODE`, which is the setting that decides whether turbo happens.
fn boost_mode_name(mode: u32) -> &'static str {
    match mode {
        0 => "boost disabled",
        1 => "boost enabled",
        2 => "boost aggressive",
        3 => "boost efficient",
        4 => "boost efficient aggressive",
        5 => "boost aggressive at guaranteed",
        6 => "boost efficient aggressive at guaranteed",
        _ => "boost mode unrecognised",
    }
}

// ------------------------------------------------------------- memory

fn memory(out: &mut Vec<Resource>) {
    if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
        if let Some(kb) = text
            .lines()
            .find(|l| l.starts_with("MemTotal:"))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u64>().ok())
        {
            out.push(Resource {
            class: None,
                name: "memory.total_mb".into(),
                value: (kb / 1024).to_string(),
                limit: Limit::Physical("installed".into()),
            });
            return;
        }
    }
    if let Some(mb) = win("memory.total_mb").and_then(|v| v.parse::<u64>().ok()) {
        out.push(Resource::fact(
            "memory.total_mb",
            mb.to_string(),
            Limit::Physical("installed".into()),
        ));
        return;
    }
    out.push(Resource {
            class: None,
        name: "memory.total_mb".into(),
        value: "?".into(),
        limit: Limit::Unmeasured("no memory source on this platform".into()),
    });
}

// ---------------------------------------------------------------- caches

/// The cache hierarchy, which is what decides how many compilers fit on a
/// machine before they start evicting each other. Principle 5's other half:
/// `--jobs 8` on eight cores sharing one 32 MB L3 is a different machine from
/// eight cores with 32 MB each.
fn caches(out: &mut Vec<Resource>) {
    let base = Path::new("/sys/devices/system/cpu/cpu0/cache");
    let mut found = false;
    for i in 0..5 {
        let d = base.join(format!("index{i}"));
        let read = |f: &str| std::fs::read_to_string(d.join(f)).ok().map(|s| s.trim().to_string());
        let (Some(level), Some(size)) = (read("level"), read("size")) else {
            continue;
        };
        let kind = read("type").unwrap_or_else(|| "unified".into());
        let shared = read("shared_cpu_list").unwrap_or_else(|| "?".into());
        found = true;
        out.push(Resource::fact(
            &format!("cache.l{level}.{}", kind.to_lowercase()),
            format!("{size} shared by cpu {shared}"),
            Limit::Physical(CACHE_IS_CPU_ZEROS_VIEW.into()),
        ));
    }
    if !found {
        found = windows_caches(out);
    }
    if !found {
        out.push(Resource::fact(
            "cache",
            "?",
            Limit::Unmeasured(
                "no cache topology from sysfs and none from the kernel here".into(),
            ),
        ));
    }
}

/// What the memory actually does, as opposed to how much of it there is.
///
/// A copy through a buffer several times the last-level cache, timed. Reported
/// as it was measured and contributing only a BUCKET to the identity, because a
/// machine that reads 9.4 GB/s on one run and 9.1 on the next is the same
/// machine and an identity that moved between them would recognise nothing
/// again.
fn memory_bandwidth(out: &mut Vec<Resource>) {
    const MB: usize = 64;
    let src = vec![1u8; MB * 1024 * 1024];
    let mut dst = vec![0u8; MB * 1024 * 1024];
    // Once to fault both buffers in, so what is timed is the copy and not the
    // page faults.
    dst.copy_from_slice(&src);
    let mut best = f64::MAX;
    for _ in 0..3 {
        let t = std::time::Instant::now();
        dst.copy_from_slice(&src);
        let s = t.elapsed().as_secs_f64();
        if s > 0.0 && s < best {
            best = s;
        }
    }
    if best == f64::MAX {
        out.push(Resource::reading(
            "memory.copy_mb_s",
            "?",
            "unmeasured",
            Limit::Unmeasured("the clock reported no elapsed time".into()),
        ));
        return;
    }
    // Read and written, so twice the buffer crosses the bus.
    let mb_s = (2.0 * MB as f64) / best;
    out.push(Resource::reading(
        "memory.copy_mb_s",
        format!("{mb_s:.0}"),
        bucket_2x(mb_s),
        // THE ROW STATES WHAT IT IS NOT, because what it is not is the figure
        // somebody will reach for. This is ONE THREAD copying, so it is a
        // floor and not this machine's bandwidth: a memory controller is
        // saturated by several cores at once and a single core cannot keep
        // enough requests outstanding to do it. There is no latency figure
        // here either, and no per-channel one. An integrated graphics unit's
        // throughput depends on all three, and this row answers one of them.
        Limit::Physical(
            "bus and controller, measured by one thread copying a buffer past every \
cache. A FLOOR RATHER THAN THIS MACHINE'S BANDWIDTH: one core cannot keep enough \
requests in flight to saturate a controller that several can, and this row \
carries no latency figure and no per-channel one"
                .into(),
        ),
    ));
    // The one check that costs nothing: a copy nobody else is competing for
    // tells us the floor, and a buffer this size is past every cache.
    std::hint::black_box(&dst);
}

/// A power-of-two bucket, as `>=N`. Two readings of the same machine land in
/// the same bucket; a machine twice as fast does not.
fn bucket_2x(v: f64) -> String {
    if !(v > 0.0) {
        return "unmeasured".into();
    }
    let mut b = 1.0f64;
    while b * 2.0 <= v {
        b *= 2.0;
    }
    // AND DOWNWARD, WHICH THE FIRST VERSION COULD NOT DO. It started at
    // one and only ever doubled, so every value below one came back as
    // ">=1" - a bucket that asserts the opposite of what was measured.
    // No row needed it until a per-file write cost came in under a
    // millisecond. Every existing reading here is above one, so this
    // changes nothing any row already says.
    while b > v {
        b /= 2.0;
    }
    if b >= 1.0 {
        format!(">={b:.0}")
    } else {
        format!(">={b}")
    }
}

// ------------------------------------------- the cores' floating-point side

/// HOW WIDE THIS PART'S VECTOR UNITS ARE, AND WHAT THEY ACHIEVE.
///
/// `cpu.chain_ops_per_s` measures a dependent chain of integer arithmetic on
/// purpose: it answers "how fast is one thing after another", which is what a
/// compiler's inner loops mostly are. It is not a floating-point rate and the
/// row says so, because the obvious thing to do with a graphics unit's
/// throughput is to compare it against the processor's and those two numbers
/// were not comparable.
///
/// These two rows make them comparable. The width is a capability and a fact;
/// the rate is measured with the same two-length control the graphics kernels
/// use, because an FMA loop is exactly the loop an optimiser is entitled to
/// delete.
fn cpu_float(out: &mut Vec<Resource>) {
    let (bits, name) = vector_width();
    out.push(Resource::fact(
        "cpu.vector_bits",
        bits.to_string(),
        Limit::Physical(format!(
            "{name}, so one instruction operates on {} single-precision lanes. A \
capability of the silicon, read from the processor's own feature bits rather than \
from a model name",
            bits / 32
        )),
    ));

    // AN UNOPTIMISED BUILD MEASURES THE BUILD, NOT THE MACHINE.
    //
    // This row read **4.3 GFLOP/s** the first time it ran, against the roughly
    // 380 that four cores of sixteen single-precision lanes imply. The cause
    // was not the silicon and not the kernel: `cargo build` is a debug build at
    // `opt-level = 0`, where eight 256-bit accumulators in an array never reach
    // registers and every iteration round-trips through memory.
    //
    // THE CONSEQUENCE IS WHY THIS GUARD EXISTS RATHER THAN A FOOTNOTE. The
    // whole purpose of this row is to make `gpu.fma_flops_per_s` comparable,
    // and 4.3 against the graphics unit's 890 would have reported a 200-fold
    // advantage for offloading that does not exist. A wrong ratio here is worse
    // than no ratio, because somebody would act on it.
    //
    // It applies to `cpu.chain_ops_per_s` for the same reason, and that row's
    // note now says so.
    if cfg!(debug_assertions) {
        out.push(Resource::reading(
            "cpu.fp32_flops_per_s",
            match fma_rate() {
                Ok((rate, _)) => format!("{rate:.0}"),
                Err(_) => "?".into(),
            },
            "unmeasured",
            Limit::Unmeasured(
                "THIS BINARY IS UNOPTIMISED, so an arithmetic rate measured by it \
describes the build and not the machine. At opt-level 0 the accumulators never \
reach registers and this row read 4.3 GFLOP/s against the roughly 380 that this \
part's core count and vector width imply - a figure which, set beside the graphics \
unit's, would have claimed a 200-fold advantage for offloading that does not \
exist. Run a release build to measure the processor"
                    .into(),
            ),
        ));
        return;
    }

    // THE WITNESS, READ EITHER SIDE OF THE MEASUREMENT. Before, so a machine
    // that was already somebody else's is caught; after, so a load that
    // arrived partway through is - and that second case is the one the
    // two-length control is blind to by construction.
    let before = all_core_availability();
    let outcome = fma_rate();
    let crowding = Crowding { before, after: all_core_availability() };

    match outcome {
        // CROWDED BEATS EVERY OTHER VERDICT, including a control that passed.
        // A rate measured while another process held the machine is not a
        // reading of this part, whatever its internal consistency.
        Ok((rate, _)) if crowding.refuses().is_some() => {
            let worst = crowding.refuses().unwrap_or_default();
            out.push(Resource::reading(
                "cpu.fp32_flops_per_s",
                format!("{rate:.0}"),
                "unmeasured",
                crowded_note(worst, rate),
            ));
        }
        Ok((rate, ratio)) if (0.7..=1.4).contains(&ratio) => {
            // The witness travels with the accepted row too, because a figure
            // somebody is going to divide should say what the machine was doing
            // while it was taken.
            let witness = match crowding.worst() {
                Some(w) => format!(
                    ", and a busy thread got {:.0}% of a processor while it ran, so the \
machine was not somebody else's at the time",
                    w * 100.0
                ),
                None => ", though this platform would not report what share of a \
processor a busy thread got, so there is no contention witness on this reading"
                    .to_string(),
            };
            out.push(Resource::reading(
                "cpu.fp32_flops_per_s",
                format!("{rate:.0}"),
                bucket_2x(rate),
                Limit::Physical(format!(
                    "{:.1} GFLOP/s of single-precision fused multiply-add across all \
cores, measured with the same two-length control the graphics kernels use - \
doubling the loop changed the time by {:.0}%, so the arithmetic was performed{}. \
THIS IS THE ROW THAT MAKES gpu.fma_flops_per_s MEAN SOMETHING: the two are the \
same unit of the same work, so the ratio between them is what offloading buys \
before any memory traffic is counted",
                    rate / 1e9,
                    ratio * 100.0,
                    witness
                )),
            ));
        }
        Ok((rate, ratio)) => out.push(Resource::reading(
            "cpu.fp32_flops_per_s",
            format!("{rate:.0}"),
            "unmeasured",
            Limit::Unmeasured(format!(
                "doubling the loop changed the time by {:.0}% when it should have \
changed it by about 100%, {}",
                ratio * 100.0,
                control_failure(ratio)
            )),
        )),
        // AND THE ARM THAT USED TO DENY THE PART HAS THE INSTRUCTION. It now
        // reports whichever of the three causes fired; see [`NoFmaRate`].
        Err(why) => out.push(fp32_unmeasured(&why)),
    }
}

/// The widest vector unit the processor advertises, from its own feature bits.
fn vector_width() -> (u32, &'static str) {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx512f") {
            return (512, "AVX-512 is present");
        }
        if std::arch::is_x86_feature_detected!("avx2") {
            return (256, "AVX2 is present and AVX-512 is not");
        }
        if std::arch::is_x86_feature_detected!("sse2") {
            return (128, "SSE2 only");
        }
        (0, "no vector unit detected, which on this architecture should be impossible")
    }
    #[cfg(target_arch = "aarch64")]
    {
        // Every aarch64 has Advanced SIMD; SVE's width is not fixed and is not
        // read here, which the row's figure therefore understates.
        (128, "Advanced SIMD (NEON); any SVE width is not read here")
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        (0, "no vector width is read for this architecture")
    }
}

/// WHY A TWO-LENGTH CONTROL FAILED, WHICH IS NOT ONE CAUSE BUT TWO.
///
/// Every arithmetic rate in this module is taken from the difference between a
/// run and a doubled one, and the control is that the time roughly doubles
/// with the work. Three sites report that control failing - this file's
/// processor rate, [`gpu_precision_row`] and [`gpu_rate_class`] - and all
/// three used to name the same cause: the arithmetic was folded away. THAT IS
/// THE DIAGNOSIS FOR ONE EDGE ONLY.
///
/// A compiler that deleted the loop makes the extra work free, so the ratio
/// collapses towards zero. It cannot make the extra work cost MORE than
/// proportionally. A ratio above the band is the machine changing between the
/// two runs - a clock ramping down, a thread descheduled, a device taken by
/// something else - and telling somebody their optimiser ate a loop when the
/// truth is a busy machine sends them to fix the wrong thing. Both readings
/// are correctly refused either way; only the sentence was wrong.
///
/// Measured here rather than imagined: `cpu.fp32_flops_per_s` failed at 219%
/// on one assessment of this machine and at 31% on another, so both edges are
/// real on one unchanging part and neither sentence covers the other.
///
/// The split is at 1.0 rather than at a band edge on purpose. Below one the
/// extra work cost less than proportionally and above one it cost more, which
/// is the physical meaning of the two cases and stays correct if the band
/// itself is ever widened.
fn control_failure(ratio: f64) -> &'static str {
    if ratio < 1.0 {
        "so the arithmetic was folded away rather than performed"
    } else {
        "so the extra work cost MORE than proportionally - which no optimiser can \
cause, so what changed between the two runs was the machine and not the \
arithmetic"
    }
}

/// WHY THERE IS NO PROCESSOR RATE, WHICH WAS THREE CAUSES WEARING ONE SENTENCE.
///
/// `fma_rate` returned an `Option`, so every way of failing arrived as `None`
/// and the row printed the only sentence there was: *this build has no
/// fused-multiply-add path for this architecture*. Two of the three causes are
/// not that.
///
/// On this machine the third one fired. The doubled loop finished no slower
/// than the single one, there was no interval to divide the work by, and the
/// report denied this part has the instruction TWO ROWS BENEATH a
/// `cpu.vector_bits` of 512 that says it has AVX-512. A module whose purpose is
/// to stop a machine being described by a wrong declaration issued one itself,
/// which is worse than the wording defect above it: that one misnamed a cause,
/// this one asserted an absent capability.
///
/// So the cause now travels with the refusal, and the distinction it carries is
/// the one this module draws everywhere else. `Unlooked` is no probe: this part
/// does not advertise the instructions, or this build measures no rate for this
/// architecture, and nothing was timed. `Failed` is a probe that ran and
/// produced nothing usable. The first takes [`unlooked`]'s wording about a row
/// that is present and unanswered; the second must not, because something was
/// looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NoFmaRate {
    /// Nothing was timed, because there was no path to time.
    Unlooked(&'static str),
    /// The loops ran and left no interval to divide by.
    Failed(&'static str),
}

/// The part does not advertise what the loop is built from.
const NO_FMA_BITS: &str = "this processor does not advertise both AVX2 and fused \
multiply-add, which this probe's loop is built from, so no floating-point rate was \
timed and there is none to compare the graphics unit against";

/// No probe exists here at all, which is a property of this build.
///
/// Unused on x86-64 by construction - the arm that returns it is compiled out
/// here, and only the test build reads it. Suppressed rather than deleted,
/// because it is the row's answer on every other architecture and the point of
/// this change is that each cause keeps its own sentence.
#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
const NO_FMA_ARCH: &str = "a fused-multiply-add rate is measured only on x86-64 \
here, so none was timed for this architecture and there is none to compare the \
graphics unit against";

/// THE SENTENCE THE DEFECT WAS. A probe that ran and came back with nothing to
/// divide by, saying so, and explicitly not saying the part lacks the
/// instruction - because it advertises it, and the loop ran.
const FMA_NO_INTERVAL: &str = "doubling the loop did not make it take any longer \
at all, so there is no difference between the two runs to divide the work by. THIS \
IS NOT THE PART LACKING THE INSTRUCTION - it advertises AVX2 and fused \
multiply-add and both loops ran. Either the arithmetic was folded away or the clock \
cannot separate the two runs, and nothing measured here distinguishes those";

/// The shorter run took no measurable time, so there is no baseline either.
const FMA_NO_BASELINE: &str = "the clock reported no elapsed time for the shorter \
of the two loops, so there is no interval to measure a rate against";

/// The row for a processor rate there is none of, with its cause.
///
/// Pure over the cause so that both branches can be tested without a machine
/// that exhibits them - which is how the defect survived: the only cause anyone
/// could reproduce was the one whose sentence was correct.
fn fp32_unmeasured(why: &NoFmaRate) -> Resource {
    Resource::reading(
        "cpu.fp32_flops_per_s",
        "?",
        "unmeasured",
        match why {
            NoFmaRate::Unlooked(what) => unlooked(what),
            NoFmaRate::Failed(what) => Limit::Unmeasured((*what).to_string()),
        },
    )
}

/// HOW MANY THREADS THE ALL-CORE ARITHMETIC ROWS USE.
///
/// One source of truth, because the measurement and its contention witness
/// have to agree on it - and a count stated in two places is the same defect
/// this module has now fixed for the timed window, the warm-up and the
/// repetition count.
fn fma_threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

/// The same count, named for what the test asserts about it.
fn measurement_threads() -> usize {
    fma_threads()
}

/// The mean of the shares the threads got, or `None` where none reported.
///
/// THE MEAN AND NOT THE MINIMUM. What depresses an all-core rate is how much of
/// the machine the set of threads got between them, not how badly the unluckiest
/// one did - and a minimum over eight samples would refuse a quiet machine on
/// one descheduled thread, which is the same positive-bias error that made the
/// rate itself wrong before the barrier went in.
fn mean_share(shares: &[f64]) -> Option<f64> {
    if shares.is_empty() {
        return None;
    }
    Some(shares.iter().sum::<f64>() / shares.len() as f64)
}

/// WHAT THE WHOLE SET OF THREADS GOT OF THE MACHINE, which is the witness this
/// row needs and [`processor_availability`] is not.
///
/// Same construction as the rate it guards: a barrier so every thread is
/// running at once, each thread timing its own CPU time against its own wall
/// time, and the mean across them. On a quiet machine each thread gets
/// essentially a whole processor; where another program holds half the machine,
/// they get about half of one each, and that is the number that explains a
/// halved rate.
fn all_core_availability() -> Option<f64> {
    use std::sync::{Arc, Barrier, Mutex};
    let threads = fma_threads();
    let gate = Arc::new(Barrier::new(threads + 1));
    let shares: Arc<Mutex<Vec<f64>>> = Arc::new(Mutex::new(Vec::new()));
    let mut handles = Vec::new();
    for _ in 0..threads {
        let gate = Arc::clone(&gate);
        let shares = Arc::clone(&shares);
        handles.push(std::thread::spawn(move || {
            gate.wait();
            let before = thread_cpu_nanos();
            let t = std::time::Instant::now();
            while t.elapsed() < std::time::Duration::from_millis(200) {
                std::hint::black_box(chain(20_000, 11));
            }
            let wall = t.elapsed().as_nanos();
            if let (Some(b), Some(a)) = (before, thread_cpu_nanos()) {
                if wall > 0 {
                    if let Ok(mut s) = shares.lock() {
                        s.push(a.saturating_sub(b) as f64 / wall as f64);
                    }
                }
            }
        }));
    }
    gate.wait();
    for h in handles {
        let _ = h.join();
    }
    let got = shares.lock().ok()?.clone();
    mean_share(&got)
}

/// WHAT A BUSY THREAD GOT OF A PROCESSOR WHILE AN ARITHMETIC ROW WAS MEASURED.
///
/// THE DEFECT THIS EXISTS FOR. The two-length control catches a folded loop and
/// a clock that moved between the two timed windows, because both distort the
/// DIFFERENCE between them - and the difference is the only thing that control
/// measures. Another process taking the memory system distorts BOTH windows
/// about equally, so their ratio stays near 1.0 and the control reports a
/// healthy measurement of a machine that was somebody else's at the time.
///
/// MEASURED, five assessments on 180-second gaps, during two of which another
/// program on this machine was restarting an 8.8 GB engine - established by
/// asking that program, not inferred from the numbers:
///
/// | run | rate | control | `memory.latency_ns` |
/// |---|---|---|---|
/// | 1 | 358.2 GFLOP/s | 108% | 55.8 ns |
/// | 2 | **272.2** | **105%** | **116.5** |
/// | 3 | 359.2 | 107% | 73.7 |
/// | 4 | **376.4** | **77%** | 93.8 |
/// | 5 | 406.6 | 105% | 23.0 |
///
/// Run 2 published a rate 24% below its two neighbours as `Physical`, with its
/// control at 105%. The row that saw both crowded runs was `memory.latency_ns`
/// at 5.9x and 4.7x the quiet baseline, and that row gates nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Crowding {
    before: Option<f64>,
    after: Option<f64>,
}

impl Crowding {
    /// The worse of the two readings, because a load that arrived halfway
    /// through is still a load this row was measured under - and that is
    /// precisely the case the two-length control cannot see.
    fn worst(&self) -> Option<f64> {
        match (self.before, self.after) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        }
    }

    /// The share to refuse on, or `None` where the machine was quiet enough -
    /// or where the probe could not read at all, which is a MISSING WITNESS and
    /// not evidence of a crowd. The thread clock is unavailable on some
    /// platforms and this row must not refuse itself everywhere one runs.
    fn refuses(&self) -> Option<f64> {
        self.worst().filter(|w| *w < CROWDED_BELOW)
    }
}

/// THE LINE, WHICH IS A JUDGMENT AND IS STATED AS ONE.
///
/// [`fs_class`] withholds a stat's CLASSIFICATION below 0.7 and says in the row
/// that the line is a judgment. This one is stricter, because what it guards is
/// not a classification: an arithmetic rate is divided into the graphics unit's
/// and published as what offloading buys, and the whole reason this module is
/// being read today is that such a ratio was wrong by a third.
///
/// MEASURED AT BOTH ENDS RATHER THAN CHOSEN, with the all-core witness, this
/// machine quiet against this machine under its own release test suite:
///
/// | | witness | rate | verdict |
/// |---|---|---|---|
/// | quiet | 93% | 404.8 GFLOP/s | published |
/// | quiet | 90% | 426.7 | published |
/// | quiet | 86% | 428.3 | published |
/// | loaded | 90% | 351.3 | published |
/// | loaded | **75%** | 370.3 | **refused by this line** |
///
/// 0.80 sits six points below the lowest quiet reading, so it never refuses a
/// quiet machine, and above the loaded run it has to catch.
///
/// AND IT IS A PARTIAL GUARD, WHICH THE ROW HAS TO SAY. The two distributions
/// OVERLAP - quiet reads 86-93% and loaded reads 75-90% - so no single line
/// separates them. The loaded run at 90% was published at 351.3 GFLOP/s against
/// a quiet mean of 420, which is 16% low. This line catches a machine that is
/// heavily crowded and does not catch one that is mildly crowded, and a reading
/// it accepts is therefore not a promise that the machine was ours.
///
/// The single-threaded witness this gate was FIRST built on could not be given
/// a useful line at all: it read 94% on a loaded run that published 200.5
/// GFLOP/s against 406.6 quiet, so every threshold low enough to catch that run
/// was also low enough to accept it. That is why the witness runs all the
/// cores now.
const CROWDED_BELOW: f64 = 0.80;

/// THE REFUSAL, WHICH MUST NOT BORROW THE CONTROL'S DIAGNOSIS.
///
/// Two previous defects on this page were two causes sharing one sentence. The
/// figure travels with the refusal because a reader has to know how crowded is
/// crowded, and the withheld rate travels with it because the next question
/// anybody asks is what it would have said.
fn crowded_note(worst: f64, rate: f64) -> Limit {
    Limit::Unmeasured(format!(
        "a busy thread got only {:.0}% of a processor while this was measured, so this figure is other people's work as much as this part's and it is withheld rather than published. It would have read {:.1} GFLOP/s. THE TWO-LENGTH CONTROL CANNOT CATCH THIS and passing it is not evidence the machine was ours: a crowd slows both timed windows about equally, so the ratio between them stays healthy while the rate falls. Measured on this machine, a crowded run read 24% under its two neighbours with a control of 105%. Run it again on a quiet machine",
        worst * 100.0,
        rate / 1e9
    ))
}

/// THE WINDOW THE CORES ARE TIMED OVER, WHICH IS THE GRAPHICS UNIT'S WINDOW.
///
/// Read from [`crate::gpu`] rather than written here, because the whole
/// purpose of `cpu.fp32_flops_per_s` is to be divided into
/// `gpu.fma_flops_per_s`, and a convention that lives in two places is a
/// convention that drifts. It did: the graphics unit was timed over a
/// calibrated forty milliseconds and the cores over an uncalibrated three.
const FMA_WINDOW_S: f64 = crate::gpu::ARITHMETIC_WINDOW_S;

/// THE WARM-UP BEFORE THE OPENING READING, WHICH THE CORES DID NOT HAVE.
const FMA_WARM_MS: u64 = crate::gpu::WARM_MS;

/// HOW MANY TIMES EACH WINDOW IS RUN. Read from [`crate::gpu`] for the reason
/// the other two are: this row's only purpose is to be divided into that
/// module's, and a repetition count that differs between them puts the ratio's
/// scatter on whichever side was left with the weaker instrument.
const FMA_TRIES: usize = crate::gpu::ARITHMETIC_TRIES;

/// Short enough that the thread stagger and the clock transition are not most
/// of the window.
const FMA_ITERS_MIN: u64 = 1_000_000;

/// Long enough that one loop of it is about half a second and the doubled one
/// a second, which is a coarse reading rather than something that looks to the
/// person running it like a hang.
const FMA_ITERS_MAX: u64 = 400_000_000;

/// A loop length that puts one timed run near `target` seconds, from a
/// calibration run of `at_iters`.
///
/// Pure, and clamped at both ends, for the reasons
/// `crate::gpu::calibrated_iters` gives for the same function on the other
/// unit. Pure is the point: the policy can be tested on a machine that is not
/// exhibiting the defect, which is how this one survived. The only thing
/// anybody could reproduce was a number, and a number has no convention
/// attached to it.
fn fma_iters_for(calib: std::time::Duration, at_iters: u64, target: f64) -> u64 {
    let per_iter = calib.as_secs_f64() / at_iters as f64;
    if !(per_iter > 0.0) {
        return at_iters;
    }
    ((target / per_iter) as u64).clamp(FMA_ITERS_MIN, FMA_ITERS_MAX)
}

/// Lanes of single-precision arithmetic in flight per thread: eight 256-bit
/// accumulators of eight lanes each, which covers the FMA latency without the
/// register pressure that cost the graphics unit four times its half-precision
/// rate.
const FMA_LANES: f64 = 64.0;

/// A fused multiply-add is a multiply and an add, counted the way every vendor
/// counts it when printing a peak figure.
const FMA_FLOPS_PER_FMA: f64 = 2.0;

/// THE RATE AND ITS CONTROL, FROM TWO TIMED WINDOWS.
///
/// Pure, and separate from the measurement, because
/// `crate::gpu::rate_from_pair` is both of those and this side was neither.
/// The subtraction is the whole point: both windows paid the same thread
/// creation, the same first ramp and the same teardown, so the difference is
/// the arithmetic and nothing else.
///
/// The two refusals are distinct causes and keep distinct sentences. No
/// interval means a difference that collapsed, and that one is load-bearing: a
/// rate is the work over the difference, so a collapsed difference publishes an
/// enormous number rather than an obvious error.
fn fma_rate_from(t1: f64, t2: f64, threads: usize, n: u64) -> Result<(f64, f64), NoFmaRate> {
    if !(t1 > 0.0) {
        return Err(NoFmaRate::Failed(FMA_NO_BASELINE));
    }
    let dt = t2 - t1;
    if !(dt > 0.0) {
        return Err(NoFmaRate::Failed(FMA_NO_INTERVAL));
    }
    let ops = threads as f64 * n as f64 * FMA_LANES * FMA_FLOPS_PER_FMA;
    Ok((ops / dt, dt / t1))
}

/// ALL CORES, FUSED MULTIPLY-ADD, TIMED AT TWO LOOP LENGTHS.
///
/// Returns the rate and the control ratio. The intrinsics are reached through
/// runtime detection rather than through build flags, deliberately: a figure
/// that depended on how this binary was compiled would describe the build and
/// not the machine, and this module's whole job is the machine.
fn fma_rate() -> Result<(f64, f64), NoFmaRate> {
    #[cfg(target_arch = "x86_64")]
    {
        if !std::arch::is_x86_feature_detected!("fma")
            || !std::arch::is_x86_feature_detected!("avx2")
        {
            return Err(NoFmaRate::Unlooked(NO_FMA_BITS));
        }
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);

        // A BARRIER, AND ONE CLOCK OVER THE WHOLE SET - WHICH IS WHAT
        // `memory_depth` WAS FIXED TO DO AND THIS ROW WAS NOT.
        //
        // Every thread used to time itself and the slowest was taken. Two
        // things are wrong with that and they are the same two the sibling row
        // records. Nothing in it made the work CONCURRENT: a thread timed from
        // inside itself starts whenever the scheduler gets to it, so eight
        // threads spread over a few hundred microseconds and the early ones ran
        // against fewer competitors than the late ones. And a maximum over
        // eight independent samples carries a positive bias that differs
        // between the two windows - while the rate is computed from precisely
        // the difference between them, so the bias does not cancel, it is
        // amplified.
        //
        // The fix is one clock from the moment every thread is released to the
        // moment the last one finishes. Thread creation and the first ramp sit
        // before the gate and are not timed; the joins sit inside it and cost
        // microseconds against a forty-millisecond window.
        let run = |iters: u64| -> f64 {
            use std::sync::{Arc, Barrier};
            let gate = Arc::new(Barrier::new(threads + 1));
            let mut handles = Vec::new();
            for _ in 0..threads {
                let gate = Arc::clone(&gate);
                handles.push(std::thread::spawn(move || {
                    gate.wait();
                    unsafe { avx_fma(iters) };
                }));
            }
            gate.wait();
            let t = std::time::Instant::now();
            for h in handles {
                let _ = h.join();
            }
            t.elapsed().as_secs_f64()
        };
        // THE FASTEST OF SEVERAL RUNS AT ONE LENGTH, not the mean. Every
        // source of error here adds time - a preemption, another process, the
        // scheduler moving a thread - so the fastest run is the least
        // contaminated. The same choice `memory_bandwidth` makes a few
        // functions up, and the one `crate::gpu::Ready::best` makes on the
        // other unit.
        let best = |iters: u64, tries: usize| -> f64 {
            let mut shortest = f64::MAX;
            for _ in 0..tries.max(1) {
                let t = run(iters);
                if t > 0.0 && t < shortest {
                    shortest = t;
                }
            }
            if shortest == f64::MAX {
                0.0
            } else {
                shortest
            }
        };

        // CALIBRATED, SO THE WINDOW IS THE GRAPHICS UNIT'S WINDOW.
        //
        // The fixed 2,000,000 that used to stand here timed about three
        // milliseconds of arithmetic, and two things make a window that short
        // the wrong instrument. Each thread is timed from inside itself, so the
        // stagger between eight of them starting - a few hundred microseconds -
        // was a seventh of what was being measured. And three milliseconds sits
        // inside the frequency transition an all-core vector load provokes, so
        // the first loop was timed on one side of it and the doubled loop on
        // the other. That is a difference between two runs of two different
        // machines, and the rate is computed from exactly that difference.
        const PROBE: u64 = 2_000_000;
        run(PROBE); // thrown away: the threads, the pages and the first ramp
        let calib = best(PROBE, 2);
        let n =
            fma_iters_for(std::time::Duration::from_secs_f64(calib), PROBE, FMA_WINDOW_S);

        // THE CORES ARE BROUGHT TO THEIR WORKING CLOCK BEFORE THE OPENING
        // READING, WHICH IS WHAT THE GRAPHICS UNIT HAS ALWAYS DONE.
        //
        // `crate::gpu` warms its device and says why: a unit at rest sits in a
        // low power state and ramps up when work arrives, so a reading taken
        // cold and one taken hot are not readings of the same device. The cores
        // are the same and worse, because an all-core 256-bit FMA load drops
        // the package's clock and the drop happens DURING the measurement.
        //
        // MEASURED, five sequential assessments of this one part: control
        // ratios of 79, 107, 136, 139 and 286 per cent, a processor rate moving
        // 2.33x (169.7 to 394.8 GFLOP/s) while the graphics unit's moved 1.09x,
        // and the ratio between the two tracking that control ratio at
        // r = 0.954. The two runs whose control sat near 1.0 imply 2.97 and
        // 3.08 GHz all-core; the two that produced the published high end imply
        // 2.07 and 2.23 GHz, on a part that names itself 2800 MHz. The span in
        // ASSESSMENTS.md - "between about four and six times the cores" - was
        // this absence, not the silicon.
        let warm = std::time::Instant::now();
        while warm.elapsed() < std::time::Duration::from_millis(FMA_WARM_MS) {
            run(n);
        }

        // THE SAME REPETITION COUNT THE GRAPHICS UNIT USES, from the same
        // constant. The minimum of three samples of a noisy quantity is closer
        // to the quantity than the minimum of two, and this row's scatter is
        // what the whole exercise is about. Six windows of forty milliseconds
        // is a quarter of a second against an assessment of ten.
        let t1 = best(n, FMA_TRIES);
        let t2 = best(n * 2, FMA_TRIES);
        fma_rate_from(t1, t2, threads, n)
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        Err(NoFmaRate::Unlooked(NO_FMA_ARCH))
    }
}

/// Eight independent 256-bit FMA chains.
///
/// `target_feature` rather than a build flag, so one binary measures whatever
/// machine it is run on. Reached only after `is_x86_feature_detected`.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn avx_fma(iters: u64) {
    use std::arch::x86_64::*;
    let m = _mm256_set1_ps(1.000_000_1);
    let c = _mm256_set1_ps(1e-8);
    let mut a = [
        _mm256_set1_ps(1.0),
        _mm256_set1_ps(1.1),
        _mm256_set1_ps(1.2),
        _mm256_set1_ps(1.3),
        _mm256_set1_ps(1.4),
        _mm256_set1_ps(1.5),
        _mm256_set1_ps(1.6),
        _mm256_set1_ps(1.7),
    ];
    for _ in 0..iters {
        for slot in a.iter_mut() {
            *slot = _mm256_fmadd_ps(*slot, m, c);
        }
    }
    // The results are consumed, so none of the arithmetic is dead.
    let mut sum = _mm256_setzero_ps();
    for slot in a.iter() {
        sum = _mm256_add_ps(sum, *slot);
    }
    let mut buf = [0f32; 8];
    _mm256_storeu_ps(buf.as_mut_ptr(), sum);
    std::hint::black_box(buf);
}

// --------------------------------------------- what the memory system costs

/// THE TWO FIGURES `memory.copy_mb_s` IS NOT.
///
/// That row is one thread copying, which the row now says is a floor: a single
/// core cannot keep enough requests outstanding to saturate a controller that
/// several can. These two fill the gap it names.
///
/// **Peak** is every core copying at once, which is the figure a parallel build
/// and a graphics unit both actually compete for. **Latency** is a dependent
/// pointer chase past every cache, which is the figure that decides what a
/// pointer-heavy workload costs and which no bandwidth number predicts - a
/// machine can have ample bandwidth and still stall on every load.
fn memory_depth(out: &mut Vec<Resource>) {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    const MB: usize = 32;
    let per_thread = MB * 1024 * 1024;

    // A BARRIER, BECAUSE "AT ONCE" HAS TO BE MADE TRUE RATHER THAN ASSUMED.
    //
    // The first version let each thread time its own best-of-three copy and
    // took the slowest. Nothing in that made the copies CONCURRENT: a thread's
    // fastest attempt could land in a moment when the others had finished, so
    // the figure mixed contended and uncontended copies. It reported **61,985
    // MB/s** on a machine whose two 3200 MT/s channels cannot carry more than
    // 51,200 - an impossible number, which is the only reason the flaw was
    // visible at all.
    //
    // Now every thread waits at a barrier, one clock covers the whole set, and
    // the figure is bytes moved divided by the window in which all of them
    // were moving.
    use std::sync::{Arc, Barrier};
    let gate = Arc::new(Barrier::new(threads + 1));
    let mut handles = Vec::new();
    for _ in 0..threads {
        let gate = Arc::clone(&gate);
        handles.push(std::thread::spawn(move || {
            let src = vec![1u8; per_thread];
            let mut dst = vec![0u8; per_thread];
            dst.copy_from_slice(&src); // fault both in before anything is timed
            gate.wait();
            for _ in 0..3 {
                dst.copy_from_slice(&src);
            }
            std::hint::black_box(&dst);
        }));
    }
    gate.wait();
    let t = std::time::Instant::now();
    for h in handles {
        let _ = h.join();
    }
    let window = t.elapsed().as_secs_f64();

    // Three copies each, read and written, so six times the buffer per thread
    // crosses the bus.
    let mb_s = if window > 0.0 {
        6.0 * (MB * threads) as f64 / window
    } else {
        0.0
    };
    // THE CEILING THE PARTS THEMSELVES IMPLY, AS A FALSIFIER. A figure above
    // what the fitted modules can carry is not a fast machine, it is a wrong
    // measurement - the same shape of check as a sustained rate above 100%.
    let ceiling = declared_memory_ceiling_mb_s();
    match (mb_s, ceiling) {
        (m, _) if !(m > 0.0) => out.push(Resource::reading(
            "memory.threads_copy_mb_s",
            "?",
            "unmeasured",
            unlooked("no thread completed a timed copy"),
        )),
        (m, Some(c)) if m > c * 1.05 => out.push(Resource::reading(
            "memory.threads_copy_mb_s",
            format!("{m:.0}"),
            "unmeasured",
            Limit::Unmeasured(format!(
                "this reads {m:.0} MB/s against the {c:.0} MB/s the fitted modules can \
carry at their rated speed, which is impossible - so some of it was served from \
cache or the threads were not all copying at once, and the figure is reported \
without a verdict rather than believed"
            )),
        )),
        (m, c) => out.push(Resource::reading(
            "memory.threads_copy_mb_s",
            format!("{m:.0}"),
            bucket_2x(m),
            Limit::Physical(format!(
                "{threads} threads copying simultaneously behind a barrier, which is \
what a parallel build and the graphics unit actually compete for. The \
single-threaded row is a floor; this is the controller's own ceiling, and the ratio \
between the two is how much of this machine's bandwidth one core can reach alone{}",
                match c {
                    Some(c) => format!(
                        ". The fitted modules allow {c:.0} MB/s at their rated speed, so \
this is {:.0}% of what the parts can carry",
                        m / c * 100.0
                    ),
                    None => String::new(),
                }
            )),
        )),
    }

    match memory_latency_ns() {
        Some(ns) => out.push(Resource::reading(
            "memory.latency_ns",
            format!("{ns:.1}"),
            bucket_2x(ns),
            Limit::Physical(
                "a dependent pointer chase through a buffer four times the last-level \
cache, so every load misses and waits. THE FIGURE NO BANDWIDTH NUMBER PREDICTS: a \
machine with ample bandwidth still stalls on every load in pointer-heavy code, \
which is most of a compiler"
                    .into(),
            ),
        )),
        None => out.push(Resource::reading(
            "memory.latency_ns",
            "?",
            "unmeasured",
            unlooked("the pointer chase completed no measurable steps"),
        )),
    }
}

/// WHAT THE FITTED MODULES COULD CARRY, FROM THEIR OWN RATED SPEED.
///
/// A transfer rate per module is its rated mega-transfers a second times eight
/// bytes, and the modules run in parallel across channels. This assumes one
/// channel per module, which is true for the common one- and two-module
/// configurations and wrong on a board that gangs two modules onto a channel -
/// so it is a CEILING and used only to falsify a measurement that exceeds it,
/// never to classify one that does not.
///
/// `None` where the module speeds were not readable, in which case a measured
/// figure has nothing to be checked against and says so.
fn declared_memory_ceiling_mb_s() -> Option<f64> {
    let rated = win("memory.rated_mhz").and_then(|v| v.parse::<f64>().ok())?;
    let modules = win("memory.modules").and_then(|v| v.parse::<f64>().ok())?;
    if !(rated > 0.0) || !(modules > 0.0) {
        return None;
    }
    // MT/s * 8 bytes per transfer = MB/s per module.
    Some(rated * 8.0 * modules)
}

/// One dependent load after another, through a random permutation.
///
/// A random permutation rather than a stride, because a stride is what a
/// prefetcher exists to defeat and a prefetched chase measures bandwidth
/// wearing latency's clothes. Each step's address depends on the previous
/// step's loaded value, so nothing can run ahead.
fn memory_latency_ns() -> Option<f64> {
    // 64 MB, which is past this machine's 12 MB last level by a factor of
    // five. Sized in cache lines so each step lands on its own line.
    const LINE: usize = 64;
    const BYTES: usize = 64 * 1024 * 1024;
    let steps = BYTES / LINE;
    let mut next: Vec<u32> = (0..steps as u32).collect();
    // A deterministic shuffle: no dependency, and the same walk every run so
    // two assessments of one machine measure the same chase.
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    for i in (1..steps).rev() {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = (state >> 33) as usize % (i + 1);
        next.swap(i, j);
    }
    // Turn the permutation into a single cycle of line offsets.
    let mut chase: Vec<usize> = vec![0; steps];
    for i in 0..steps {
        chase[next[i] as usize] = next[(i + 1) % steps] as usize;
    }
    let mut p = 0usize;
    // Walk it once to fault the pages in before the clock starts.
    for _ in 0..steps {
        p = chase[p];
    }
    let laps = 4;
    let t = std::time::Instant::now();
    for _ in 0..laps {
        for _ in 0..steps {
            p = chase[p];
        }
    }
    let elapsed = t.elapsed().as_secs_f64();
    std::hint::black_box(p);
    if !(elapsed > 0.0) {
        return None;
    }
    Some(elapsed * 1e9 / (laps * steps) as f64)
}

// ------------------------------------------------------- can we see the heat

/// THE THERMAL STATE, WHICH THIS PLATFORM DOES NOT PUBLISH - AND THAT IS NOW A
/// MEASUREMENT RATHER THAN AN ABSENCE.
///
/// Gate 2 wants the thermal state recorded at the start and end of every run,
/// and [`volatile_state`] reads Linux sysfs for it. On Windows that returned
/// `unreadable` and the module left it there, which reads as *we did not look*.
///
/// Four sources were then tried on the machine this was written for and all
/// four came back empty: `MSAcpi_ThermalZoneTemperature` returned no
/// instances, `Win32_PerfFormattedData_Counters_ThermalZoneInformation`
/// returned none, the `\Thermal Zone Information(*)\Temperature` counter
/// reported no such instance, and `Win32_TemperatureProbe` returned five
/// "Numeric Sensor" entries with every reading blank - the classic stub.
///
/// So the row says the platform does not expose it, names what was tried, and
/// stays `Unmeasured` because a temperature is not something this module can
/// derive. That is a different and much more useful statement than silence: it
/// tells the next person a kernel driver is the only route, rather than
/// sending them to look for an easier source that is not there.
///
/// A reading, not a fact, because installing such a driver would change the
/// answer without changing the machine's outputs.
fn thermal(out: &mut Vec<Resource>) {
    let hottest = hottest_zone();
    if hottest != "unreadable" {
        out.push(Resource::reading(
            "thermal.max_millicelsius",
            hottest,
            "readable",
            Limit::Physical(
                "the hottest zone the host exposes. The figure that explains a slow \
run, and the one Gate 2 records at both ends of one"
                    .into(),
            ),
        ));
        return;
    }
    out.push(Resource::reading(
        "thermal.max_millicelsius",
        "?",
        "not-exposed",
        Limit::Unmeasured(
            "this platform publishes no temperature to user space. Four sources were \
tried and all four are empty here: MSAcpi_ThermalZoneTemperature returns no \
instances, the thermal-zone performance counter has no instance, and \
Win32_TemperatureProbe returns sensor entries with blank readings. A kernel driver \
is the only remaining route, so this is the platform's limit rather than this \
module's - and every decay figure in this report is therefore unexplained by \
temperature, which is why they are stated as decay and never as thermal"
                .into(),
        ),
    ));
}

// ------------------------------------------------------------ filesystem

/// What a stat and a small read cost in one directory, measured there.
///
/// This is the row 039 needed and nobody had. The numbers are what a
/// preprocessor pays per `#include`: one `is_file` per include directory, and
/// one open-and-read for the file it finds.
fn filesystem(out: &mut Vec<Resource>, dir: &Path, available: Option<f64>) {
    let name = dir.display().to_string().replace('\t', " ");
    // The name carries a counter as well as the process id, because two
    // probes of two directories - or two tests - must not collide on one file.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let probe = dir.join(format!("librarian-fs-probe-{}-{}", std::process::id(), serial));
    // 64 KB, which is the size of a real header rather than of nothing.
    let payload = vec![b'x'; 64 * 1024];
    if std::fs::write(&probe, &payload).is_err() {
        out.push(Resource::fact(
            &format!("fs.{name}"),
            "?",
            Limit::Unmeasured("could not write a probe file here".into()),
        ));
        return;
    }
    let missing = dir.join(format!("librarian-fs-absent-{}-{}", std::process::id(), serial));

    // A HUNDRED MILLISECONDS OF SAMPLES RATHER THAN A FIXED COUNT, so that a
    // machine where a stat costs 2 microseconds and one where it costs 200
    // both produce a median worth having.
    let window = std::time::Duration::from_millis(100);
    let started = std::time::Instant::now();

    let mut stat_us = Vec::new();
    while started.elapsed() < window {
        let t = std::time::Instant::now();
        // Both answers, because an include search spends most of its stats
        // being told no.
        let _ = probe.is_file();
        let _ = missing.is_file();
        stat_us.push(t.elapsed().as_secs_f64() * 1e6 / 2.0);
    }
    if stat_us.is_empty() {
        out.push(Resource::reading(
            &format!("fs.{name}.stat_us"),
            "?",
            "unmeasured",
            Limit::Unmeasured("the clock reported no elapsed time".into()),
        ));
        let _ = std::fs::remove_file(&probe);
        return;
    }
    stat_us.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let stat = stat_us[stat_us.len() / 2];

    let mut read_us = Vec::new();
    for _ in 0..50 {
        let t = std::time::Instant::now();
        let r = std::fs::read(&probe);
        read_us.push(t.elapsed().as_secs_f64() * 1e6);
        if r.is_err() {
            break;
        }
    }
    read_us.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let read = read_us[read_us.len() / 2];
    let _ = std::fs::remove_file(&probe);

    let contended = available.filter(|f| *f < 0.7);
    let (class, limit) = fs_class(stat, available);
    out.push(Resource::reading(
        &format!("fs.{name}.stat_us"),
        format!("{stat:.0}"),
        class,
        limit,
    ));
    // The read pays the same inflation, so it is withheld on the same grounds
    // rather than classified as though the machine had been quiet.
    let (rclass, rlimit) = match contended {
        Some(f) => (
            "unmeasured",
            Limit::Unmeasured(format!(
                "this machine would give a busy thread only {:.0}% of a processor when \
this was measured, so what it says about the device is withheld for the same \
reason as the stat row above",
                f * 100.0
            )),
        ),
        None if read < 200.0 => ("fast", Limit::Physical("device and page cache".into())),
        None => ("slow", Limit::Physical("device and page cache".into())),
    };
    out.push(Resource::reading(
        &format!("fs.{name}.read64k_us"),
        format!("{read:.0}"),
        rclass,
        rlimit,
    ));
}

fn platform(out: &mut Vec<Resource>) {
    out.push(Resource {
            class: None,
        name: "platform.os".into(),
        value: std::env::consts::OS.into(),
        limit: Limit::Physical("host".into()),
    });
    out.push(Resource {
            class: None,
        name: "platform.arch".into(),
        value: std::env::consts::ARCH.into(),
        limit: Limit::Physical("host".into()),
    });
}

// -------------------------------------------------------- accelerators

/// Everything that is not a general-purpose core: the graphics unit, and the
/// unit most likely to be sitting idle for want of a driver path.
fn accelerators(out: &mut Vec<Resource>) {
    graphics(out);
    inference(out);
}

/// WHERE THERE IS NO CPUFREQ, THE PLATFORM STILL HAS AN OPINION, AND ON THE
/// MACHINE THIS WAS WRITTEN FOR IT CONTRADICTS ITSELF.
///
/// Windows publishes a maximum clock through SMBIOS and again in the registry,
/// and in that same registry key it publishes the processor's model name, which
/// carries the base clock as the vendor printed it on the part. Those two
/// numbers were **1690 MHz and 2.80 GHz**: one platform, one key, a 40%
/// disagreement.
///
/// The check reads the registry pair, `~MHz` against `ProcessorNameString`,
/// and no longer asks SMBIOS for its copy of the figure. Both said 1690, so
/// the finding is unchanged - and reading SMBIOS through `Win32_Processor`
/// cost 9.3 measured seconds for a second opinion that agreed. Nothing was throttled. The figure was simply wrong, and
/// Windows' own scheduler, this module, and anything reading WMI for a cost
/// model were all planning against a 1.69 GHz machine that does not exist.
///
/// Two of the platform's own declarations disagreeing is provable without a
/// cycle counter, which is exactly why this check is here and a MHz
/// measurement is not. We cannot read the real clock without MSR access. We
/// can read that the number on offer is not the part's, and refuse to believe
/// it - which is the whole of principle 1 in one row.
fn declared_frequency(out: &mut Vec<Resource>) {
    let declared = win("cpu.declared_max_mhz").and_then(|v| v.parse::<u64>().ok());
    let registry = win("cpu.registry_mhz").and_then(|v| v.parse::<u64>().ok());
    // The part's own name, which is a declaration too - but one made by whoever
    // made the silicon rather than by whoever assembled the firmware tables.
    let printed = win("cpu.registry_model")
        .or_else(|| win("cpu.model"))
        .and_then(mhz_in_model_name);

    match (declared.or(registry), printed) {
        (Some(d), Some(p)) if p > d + d / 50 => out.push(Resource::fact(
            "cpu.max_freq_mhz",
            // THE VALUE STAYS THE TWO STABLE FACTS. The counter evidence goes
            // in the note, because a percentage moves between runs and the
            // value is in the identity while the note is not.
            format!("{d} declared, {p} printed on the part"),
            Limit::Misdeclared(misdeclared_note(
                d,
                p,
                win("cpu.performance_pct").and_then(|v| v.parse().ok()),
                win("cpu.counter_mhz").and_then(|v| v.parse().ok()),
            )),
        )),
        (Some(d), _) => out.push(Resource::fact(
            "cpu.max_freq_mhz",
            d.to_string(),
            Limit::Unmeasured(
                "a declaration, not a measurement: no cpufreq on this platform and no \
MSR access, so this figure is believed rather than checked"
                    .into(),
            ),
        )),
        (None, _) => out.push(Resource::fact(
            "cpu.max_freq_khz",
            "?",
            Limit::Unmeasured("cpufreq not exposed".into()),
        )),
    }
}

/// WHY THE DECLARED FIGURE IS NOT TO BE BELIEVED, IN WORDS, WITH WHATEVER
/// EVIDENCE THERE IS.
///
/// Two declarations disagreeing is enough to distrust both. It is not enough
/// to say which one is wrong, and the module said so for as long as that was
/// all it had.
///
/// Where the platform publishes a performance counter against its own nominal
/// clock, there is more. On the machine this was written for that counter
/// reads 130-151% of the 1690 MHz it calls the maximum - so the cores are
/// MEASURABLY running above the figure, which settles the direction: the low
/// number is the wrong one and nothing is being held back. The ratio is
/// established. The absolute clock still is not, because the percentage is
/// relative to the same unverified nominal, and saying "2383 MHz" out of
/// 141% of 1690 would be inventing a measurement out of two numbers we do
/// not trust.
///
/// The frequency counter is worth naming too. It reported 1690, 1627 and 1565
/// across samples and never once went above the declared maximum, while the
/// performance counter beside it said 130-151% - so the platform contradicts
/// itself a third time, and anything on this machine reading a current clock
/// sees a figure the cores are measurably above.
fn misdeclared_note(
    declared: u64,
    printed: u64,
    performance_pct: Option<u64>,
    counter_mhz: Option<u64>,
) -> String {
    let low = 100.0 - (declared as f64 / printed as f64) * 100.0;
    let mut note = format!(
        "the platform declares a maximum of {declared} MHz while naming the part at \
{printed} MHz in the same registry key, {low:.0}% low. Nothing is capped - the \
figure is wrong, and a target description built from it plans for a machine \
that was never shipped"
    );
    if let Some(pct) = performance_pct.filter(|p| *p > 105) {
        note.push_str(&format!(
            ". Measured, not just disagreed with: the platform's own performance \
counter reads {pct}% of that nominal, so the cores run above the figure it \
calls a maximum. The ratio is established and the absolute clock is not, \
because the percentage is relative to the same unverified number"
        ));
        if let Some(mhz) = counter_mhz.filter(|m| *m <= declared) {
            note.push_str(&format!(
                ", and the frequency counter beside it reports {mhz} MHz, at or below \
that same declared maximum, so anything here reading a current clock sees a \
figure the cores are measurably above"
            ));
        }
    }
    note
}

/// The clock the vendor printed in the part's own name - `... @ 2.80GHz`.
///
/// Returns `None` for a name with no such suffix, which is most of them: AMD
/// parts and every Apple one carry no clock in the model string, and a missing
/// cross-check is not a finding.
fn mhz_in_model_name(name: &str) -> Option<u64> {
    let at = name.rfind('@')?;
    let tail = name[at + 1..].trim();
    let digits: String = tail
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let unit = tail[digits.len()..].trim().to_ascii_lowercase();
    let v: f64 = digits.parse().ok()?;
    if !(v > 0.0) {
        return None;
    }
    if unit.starts_with("ghz") {
        Some((v * 1000.0).round() as u64)
    } else if unit.starts_with("mhz") {
        Some(v.round() as u64)
    } else {
        None
    }
}

/// WHAT THE CORES SUSTAIN, BY RUNNING WORK ON THEM.
///
/// Step 2 of the method: measure, never read a declaration. This deliberately
/// does not produce a frequency. Turning dependent operations per second into
/// MHz needs a cycles-per-operation figure for the microarchitecture, and
/// inventing one would be the same sin as believing SMBIOS - a number with a
/// unit on it and no measurement behind it.
///
/// What it produces is a rate, and the rate's **decay**: the same work timed
/// in the first quarter-second of a load and again in the last, with every
/// thread busy throughout. That second number is the one that qualifies every
/// other reading in the report, because step 4 says a measurement taken while
/// throttling is not evidence of a cap. Now there is a row that says whether
/// it was.
///
/// Both are readings, so neither moves a work identity. A machine that was
/// warm when it was assessed compiles the same bytes as one that was cool.
fn cpu_rate(out: &mut Vec<Resource>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    const CHUNK: u64 = 4096;
    let total = Duration::from_millis(900);
    let window = Duration::from_millis(250);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);

    let first = Arc::new(AtomicU64::new(0));
    let last = Arc::new(AtomicU64::new(0));
    let start = Instant::now();

    let mut handles = Vec::new();
    for t in 0..threads {
        let first = Arc::clone(&first);
        let last = Arc::clone(&last);
        handles.push(std::thread::spawn(move || {
            let mut x = 0x9E37_79B9_7F4A_7C15u64 ^ (t as u64 + 1);
            let mut f = 0u64;
            let mut l = 0u64;
            loop {
                if start.elapsed() >= total {
                    break;
                }
                x = chain(CHUNK, x);
                let at = start.elapsed();
                if at <= window {
                    f += CHUNK;
                } else if at + window >= total {
                    l += CHUNK;
                }
            }
            std::hint::black_box(x);
            first.fetch_add(f, Ordering::Relaxed);
            last.fetch_add(l, Ordering::Relaxed);
        }));
    }
    for h in handles {
        let _ = h.join();
    }

    let f = first.load(Ordering::Relaxed) as f64 / window.as_secs_f64();
    let l = last.load(Ordering::Relaxed) as f64 / window.as_secs_f64();
    if !(f > 0.0) {
        out.push(Resource::reading(
            "cpu.chain_ops_per_s",
            "?",
            "unmeasured",
            Limit::Unmeasured("the load window completed no chunks".into()),
        ));
        // The decay row goes with it rather than disappearing: a reading that
        // could not be taken is still a row, and this one qualifies every
        // other reading in the report.
        out.push(Resource::reading(
            "cpu.sustained_pct",
            "?",
            "unmeasured",
            Limit::Unmeasured(
                "there was no opening rate to compare a closing one against, so \
nothing in this report is qualified by a decay figure"
                    .into(),
            ),
        ));
        return;
    }
    out.push(Resource::reading(
        "cpu.chain_ops_per_s",
        format!("{f:.0}"),
        bucket_2x(f),
        Limit::Physical(
            if cfg!(debug_assertions) {
                "issue width and clock, measured together - and whatever else was \
running at the time, which is what the sustained row below is for. AND THIS BINARY \
IS UNOPTIMISED: at opt-level 0 the chain below is compiled without keeping its \
state in a register, so this figure is a property of the build as much as of the \
machine. The floating-point row measured 90 times low for exactly this reason and \
withholds its verdict; this one reports its number because the chain is simple \
enough to remain a chain, and says so rather than letting the figure pass for the \
silicon's"
            } else {
                "issue width and clock, measured together - and whatever else was \
running at the time, which is what the sustained row below is for"
            }
            .into(),
        ),
    ));

    if !(l > 0.0) {
        out.push(Resource::reading(
            "cpu.sustained_pct",
            "?",
            "unmeasured",
            Limit::Unmeasured("the closing window completed no chunks".into()),
        ));
        return;
    }
    let held = (l / f) * 100.0;
    let (class, limit) = sustained_class(held, total.as_millis());
    out.push(Resource::reading(
        "cpu.sustained_pct",
        format!("{held:.0}"),
        class,
        limit,
    ));
}

/// A serial dependency chain. Each step needs the previous step's result, so
/// the machine cannot widen the loop and the rate measured is a rate of
/// dependent operations rather than of issue slots. `inline(never)` because a
/// visible, foldable loop is a loop the optimiser deletes, and a measurement
/// of nothing is worse than no measurement.
#[inline(never)]
fn chain(iters: u64, seed: u64) -> u64 {
    let mut x = seed | 1;
    for _ in 0..iters {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        x ^= x >> 29;
    }
    x
}

/// WHAT A SUSTAINED FIGURE MEANS, AND WHEN IT MEANS NOTHING.
///
/// A coarse class on purpose: the percentage swings with whatever else the
/// machine is doing, and what has to survive two assessments of one machine is
/// only which side of the line it fell on.
///
/// THE FIRST BRANCH IS THE ONE THAT MATTERS. A machine pulling itself back
/// cannot finish faster than it started, so a ratio above 100% does not mean
/// "nothing is throttling" - it means something else owned the cores when the
/// window opened and the control conditions for the measurement were never
/// met. The first run of this on a real machine returned 172% and called it
/// `unrestricted`: a clean bill of health awarded because the tool had loaded
/// the machine itself moments earlier. That is the false pass this project
/// refuses - no measurement is a wrong test, and a wrong test has no verdict
/// to give.
fn sustained_class(held: f64, over_ms: u128) -> (&'static str, Limit) {
    if !(held > 0.0) || held > 105.0 {
        return (
            "unmeasured",
            Limit::Unmeasured(format!(
                "the closing window ran at {held:.0}% of the opening one - faster, \
which a machine pulling itself back cannot do. Something else was using the \
cores when this started, so there is no decay figure from this run and no \
reading in this report is qualified by one"
            )),
        );
    }
    if held >= 95.0 {
        return ("holds", Limit::Unrestricted);
    }
    (
        "decays",
        Limit::Physical(format!(
            "the rate falls to {held:.0}% of its opening value over {over_ms} ms of \
all-core load. Thermal or power protection, which is respected - and every \
other reading in this report was taken on a machine already pulling itself \
back"
        )),
    )
}

/// How much memory the firmware will admit to, against how much is fitted, and
/// whether what is fitted is running at the speed it is rated for.
///
/// The second one is a genuine imposed limit and a common one: modules rated
/// for a speed, running slower because a profile was never enabled. The first
/// is a declaration we cannot check - the firmware's maximum is a number in a
/// table, and whether the controller would take more is only answerable by
/// fitting more.
fn memory_ceiling(out: &mut Vec<Resource>) {
    out.extend(memory_ceiling_rows(
        win("memory.total_mb").and_then(|v| v.parse::<u64>().ok()),
        win("memory.declared_max_mb").and_then(|v| v.parse::<u64>().ok()),
        win("memory.slots"),
        win("memory.modules"),
        win("memory.rated_mhz").and_then(|v| v.parse::<u64>().ok()),
        win("memory.configured_mhz").and_then(|v| v.parse::<u64>().ok()),
    ));
}

/// The three memory-ceiling rows, as a function of what the probe found.
///
/// Pure, and taking `Option`s rather than reading the probe itself, because
/// this is the seam that makes [`unlooked`]'s case testable: the probe is
/// memoised for the life of the process and cannot be made to fail from a
/// test, so the only way to prove these rows survive a probe that found
/// nothing is to hand them nothing.
fn memory_ceiling_rows(
    fitted: Option<u64>,
    declared: Option<u64>,
    slots: Option<&str>,
    modules: Option<&str>,
    rated: Option<u64>,
    running: Option<u64>,
) -> Vec<Resource> {
    let mut out = Vec::new();
    match (fitted, declared) {
        (Some(fit), Some(max)) => {
            let full = fit + fit / 20 >= max;
            out.push(Resource::fact(
                "memory.declared_max_mb",
                max.to_string(),
                Limit::Unmeasured(if full {
                    "the firmware names this as the maximum and the slots are full, so \
the machine is at its declared ceiling. Whether the controller would take more is \
a number in a firmware table, and only modules would settle it"
                        .into()
                } else {
                    format!("{fit} MB fitted against a declared maximum of {max} MB")
                }),
            ));
        }
        _ => out.push(Resource::fact(
            "memory.declared_max_mb",
            "?",
            unlooked("no firmware memory ceiling is published on this platform"),
        )),
    }

    match slots {
        Some(slots) => out.push(Resource::fact(
            "memory.slots",
            format!("{} of {slots} filled", modules.unwrap_or("?")),
            Limit::Physical("board".into()),
        )),
        None => out.push(Resource::fact(
            "memory.slots",
            "?",
            unlooked("nothing here publishes how many memory slots the board has"),
        )),
    }

    match (rated, running) {
        (Some(r), Some(c)) if c < r => out.push(Resource::fact(
            "memory.clock_mhz",
            format!("{c} of {r}"),
            Limit::Imposed(format!(
                "the modules are rated for {r} MHz and the controller is running them \
at {c}, {:.0}% low. A profile nobody enabled, not a property of the parts",
                100.0 - (c as f64 / r as f64) * 100.0
            )),
        )),
        (Some(r), Some(_)) => out.push(Resource::fact(
            "memory.clock_mhz",
            r.to_string(),
            Limit::Unrestricted,
        )),
        _ => out.push(Resource::fact(
            "memory.clock_mhz",
            "?",
            unlooked(
                "the modules' rated speed and the speed the controller is running them \
at are not both readable here, so the one imposed limit this row exists to catch - \
parts rated faster than the profile in force - cannot be checked",
            ),
        )),
    }
    out
}

/// A vendor power and thermal policy agent, recorded because it is there.
///
/// Its presence is a fact. Its effect is NOT, and the distinction is the
/// honest part: the limits such an agent enforces live in firmware tables
/// this module cannot read, so this row says a policy is being applied and
/// stops short of saying it is applied too hard. Classifying it as imposed
/// would be proposing to lift something we have not measured and cannot reach.
fn power_policy(out: &mut Vec<Resource>) {
    match win("power.policy_agent") {
        Some(name) => out.push(Resource::fact(
            "power.policy_agent",
            name,
            Limit::Unmeasured(
                "a vendor power and thermal policy agent is running, so the package's \
sustained envelope is set by firmware tables rather than by the part's own \
range. Those tables are not readable here: the agent is recorded, its \
severity is not assumed"
                    .into(),
            ),
        )),
        None => out.push(Resource::fact(
            "power.policy_agent",
            "none found",
            Limit::Unrestricted,
        )),
    }
}

/// THE GRAPHICS UNIT - ENUMERATED HERE, AND NOT MEASURED, WHICH THE ROWS SAY
/// OUT LOUD.
///
/// The method's step 2 is to run work on a unit rather than read about it, and
/// there is no dispatch path in this tool yet: no queue, no kernel to submit,
/// nothing to time. So these rows are an inventory, `gpu.compute` stays
/// unmeasured with the reason attached, and the gap is written into the report
/// instead of being smoothed over. An enumeration that passes itself off as a
/// measurement is precisely how a machine ends up described by its datasheet
/// again, which is the thing this module exists to stop.
///
/// One real cap check is available without a dispatch path, and it is the
/// graphics unlock's own shape: Intel's driver publishes the hardware's
/// ceiling (`gt_RP0_freq_mhz`) beside the ceiling currently in force
/// (`gt_max_freq_mhz`), so the two disagreeing is readable from a file.
fn graphics(out: &mut Vec<Resource>) {
    let mut found = false;

    if let Ok(cards) = std::fs::read_dir("/sys/class/drm") {
        let mut names: Vec<String> = cards
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("card") && !n.contains('-'))
            .collect();
        names.sort();
        for name in names {
            found = true;
            let dir = Path::new("/sys/class/drm").join(&name);
            let read = |f: &str| {
                std::fs::read_to_string(dir.join(f))
                    .ok()
                    .map(|s| s.trim().to_string())
            };
            out.push(Resource::fact(
                &format!("gpu.{name}.device"),
                read("device/device").unwrap_or_else(|| "?".into()),
                Limit::Physical("silicon".into()),
            ));
            let hw = read("gt_RP0_freq_mhz").and_then(|s| s.parse::<u64>().ok());
            let set = read("gt_max_freq_mhz").and_then(|s| s.parse::<u64>().ok());
            match (hw, set) {
                (Some(h), Some(s)) if s < h => out.push(Resource::fact(
                    &format!("gpu.{name}.max_freq_mhz"),
                    format!("{s} of {h}"),
                    Limit::Imposed(format!(
                        "the driver publishes a hardware ceiling of {h} MHz and holds \
the unit at {s}, {:.0}% below what it says the silicon will do",
                        100.0 - (s as f64 / h as f64) * 100.0
                    )),
                )),
                (Some(h), Some(_)) => out.push(Resource::fact(
                    &format!("gpu.{name}.max_freq_mhz"),
                    h.to_string(),
                    Limit::Unrestricted,
                )),
                // A card whose driver publishes no frequency pair still gets
                // the row. Dropping it made the fact count depend on which
                // driver was loaded, which is the same defect as a fact count
                // that depends on whether a shell answered.
                _ => out.push(Resource::fact(
                    &format!("gpu.{name}.max_freq_mhz"),
                    "?",
                    unlooked(
                        "this driver publishes no hardware ceiling beside the ceiling \
in force, so the one cap this row exists to catch cannot be checked",
                    ),
                )),
            }
        }
    }

    // THE GATE IS THE PLATFORM, NOT WHETHER THE PROBE ANSWERED. This read
    // `if let Some(model) = win("gpu.model")`, so a Windows machine whose probe
    // came back empty reported neither `gpu.model` nor `gpu.dedicated_mb` and
    // got the `gpu` catch-all below instead - two facts replaced by one with a
    // different name, which moves the canonical form exactly as a dropped row
    // does. Windows is where this probe exists, so Windows is where these rows
    // exist, answered or not.
    if cfg!(windows) {
        found = true;
        match win("gpu.model") {
            Some(model) => out.push(Resource::fact(
                "gpu.model",
                model,
                Limit::Physical("silicon".into()),
            )),
            None => out.push(Resource::fact(
                "gpu.model",
                "?",
                unlooked("the platform probe named no graphics adapter"),
            )),
        }
        match win("gpu.dedicated_mb").and_then(|v| v.parse::<u64>().ok()) {
            Some(0) => out.push(Resource::fact(
                "gpu.dedicated_mb",
                "0",
                Limit::Physical(
                    "no private memory: every byte and every watt the unit uses comes \
out of the system's, so a graphics allocation is a memory allocation and the \
two compete"
                        .into(),
                ),
            )),
            Some(mb) => out.push(Resource::fact(
                "gpu.dedicated_mb",
                mb.to_string(),
                Limit::Physical("fitted on the card".into()),
            )),
            None => out.push(Resource::fact(
                "gpu.dedicated_mb",
                "?",
                Limit::Unmeasured("not published by the driver".into()),
            )),
        }
    }

    if !found {
        out.push(Resource::fact(
            "gpu",
            "?",
            Limit::Unmeasured("no graphics unit enumerated on this platform".into()),
        ));
    }

    gpu_compute(out);
}

/// THE GRAPHICS UNIT, WITH WORK ACTUALLY RUN ON IT.
///
/// This row said `unmeasured` for as long as that was the truth: the reason it
/// carried was *there is no dispatch path in this tool*. There is one now -
/// [`crate::gpu`] loads an OpenCL runtime, builds a kernel, runs it and times
/// it - so the row reports what the unit did rather than what the driver says
/// about it.
///
/// EVERY ROW HERE IS A READING, AND THE FIRST VERSION MADE `gpu.compute` A
/// FACT. THAT WAS WRONG, AND THE MODULE'S OWN TEST CAUGHT IT.
///
/// The reasoning for the fact was that which unit a dispatch path reached, and
/// how many compute units it declares, changes what the machine *is*. It
/// survived one test run and failed the next: under the load of the rest of
/// this suite, one assessment's dispatch was refused by a busy device and the
/// next one's succeeded, so the row moved between `?` and `96 units` and **the
/// machine identity moved with it** - which in a real catalogue means every
/// unit misses because the graphics driver was briefly busy.
///
/// The precedent was already here and sitting two functions away.
/// [`links`] makes `storage.link` a reading because a link can downshift
/// between one assessment and the next; [`display`] does the same for a mode.
/// The rule those two encode is **a row whose value can legitimately differ
/// between two assessments of one machine belongs in the report and not in the
/// identity**, and a dispatch a loaded machine is entitled to refuse is exactly
/// such a row.
///
/// The deeper justification is the one [`Resource::class`] gives. An identity
/// is over what can change an OUTPUT, not over what can change a cost. Nothing
/// in this tool compiles anything on the graphics unit, so its throughput
/// changes no byte of any artifact; and if a route through it is ever built,
/// that route becomes part of the work's key the way `libclang`'s does, rather
/// than part of the machine's description.
///
/// What the identity still carries is `gpu.model` and `gpu.dedicated_mb`, which
/// come from enumeration and do not flicker. Which graphics unit is fitted is
/// still a fact about this machine. What it managed this afternoon is not.
fn gpu_compute(out: &mut Vec<Resource>) {
    let m = match crate::gpu::measure() {
        Ok(m) => m,
        Err(why) => {
            out.push(Resource::reading(
                "gpu.compute",
                "?",
                "no-dispatch-path",
                Limit::Unmeasured(why),
            ));
            // EVERY MEASUREMENT THAT WOULD HAVE FOLLOWED, AS A ROW SAYING IT
            // WAS NOT TAKEN - AND GETTING THIS WRONG ONCE IS WHY THE LIST IS
            // SPELT OUT RATHER THAN SUMMARISED.
            //
            // This branch pushed three rows while the measured path pushed
            // seven, so a machine whose dispatch was refused under load lost
            // four of them. The gap register caught it within one suite run,
            // which is the whole point of that test: a machine with no
            // dispatch path must report the same row NAMES as one with it, or
            // the report reads as a machine with no graphics throughput rather
            // than as one nobody could measure.
            for (name, what) in [
                ("gpu.fma_flops_per_s", "a single-precision throughput"),
                ("gpu.half_flops_per_s", "a half-precision throughput"),
                ("gpu.int8_ops_per_s", "an eight-bit throughput"),
                ("gpu.read_gb_s", "a bandwidth figure"),
                ("gpu.sustained_pct", "a decay figure"),
            ] {
                out.push(Resource::reading(
                    name,
                    "?",
                    "unmeasured",
                    unlooked(format!(
                        "no work could be dispatched to the graphics unit, so there is \
{what} for it"
                    )
                    .as_str()),
                ));
            }
            out.push(Resource::reading(
                "gpu.fp64",
                "?",
                "unmeasured",
                unlooked(
                    "no dispatch path reached the unit, so its extension list was not \
read and whether it supports double precision is unknown",
                ),
            ));
            return;
        }
    };

    out.push(Resource::reading(
        "gpu.compute",
        format!("{} units via {}", m.units, m.platform),
        "dispatched",
        Limit::Physical(format!(
            "a dispatch path reached {} and ran work on it through {} - {}, driver \
{}. It declares {} compute units at {} MHz, and those are its own declarations: \
the rate below is not",
            m.device,
            m.runtime_kind(),
            m.version,
            m.driver,
            m.units,
            m.declared_mhz
        )),
    ));

    let (class, limit) = gpu_rate_class(&m);
    out.push(Resource::reading(
        "gpu.fma_flops_per_s",
        format!("{:.0}", m.flops),
        class,
        limit,
    ));

    // THE PRECISIONS INFERENCE ACTUALLY USES. Single precision is the one
    // every datasheet quotes and very nearly the one nothing runs: a model's
    // weights are half-precision or eight-bit, so these two rows are the ones
    // that say what this unit would do with one.
    //
    // An `Err` here is not always a gap. A device that does not advertise
    // `cl_khr_fp16` cannot do half-precision arithmetic at all, and that is a
    // property of the silicon - so the row carries the sentence the runtime
    // or the extension list gave, and the reader can tell "this part cannot"
    // from "we did not look".
    gpu_precision_row(out, "gpu.half_flops_per_s", &m.half, "half-precision");
    gpu_precision_row(out, "gpu.int8_ops_per_s", &m.int8, "eight-bit");

    out.push(Resource::reading(
        "gpu.fp64",
        if m.double_supported { "supported" } else { "absent" },
        if m.double_supported { "supported" } else { "absent" },
        if m.double_supported {
            Limit::Unmeasured(
                "the device advertises cl_khr_fp64 and nothing here has measured it \
yet, so double-precision throughput is an open gap on this machine rather than a \
missing capability"
                    .into(),
            )
        } else {
            Limit::Physical(
                "the device does not advertise cl_khr_fp64, so it has no \
double-precision arithmetic to measure. A capability the silicon lacks, not a \
measurement this module skipped"
                    .into(),
            )
        },
    ));

    // WHAT THE UNIT CAN READ, WHICH IS WHAT GENERATING A TOKEN IS LIMITED BY.
    //
    // An arithmetic rate says what a unit could do if the data were already in
    // its registers. Producing one token reads every weight in a model once,
    // so the figure that decides how fast that goes is bandwidth - and on a
    // unit with no private memory it is the system's own bus being measured,
    // shared with the cores that are also running.
    match &m.bandwidth {
        // THE SAME FALSIFIER THE PROCESSOR'S BANDWIDTH ROW GETS, AND FOR A
        // BETTER REASON: this unit has no private memory, so it is reading the
        // very modules whose rated speed sets the ceiling. A figure above what
        // they can carry is not a fast unit, it is some of the buffer being
        // served from a cache - and this row read 54.1 GB/s against a 51.2
        // ceiling before the check was here.
        Ok(bytes)
            if declared_memory_ceiling_mb_s()
                .is_some_and(|c| bytes / 1e6 > c * 1.05) =>
        {
            let gb = bytes / 1e9;
            let ceiling = declared_memory_ceiling_mb_s().unwrap_or_default() / 1000.0;
            out.push(Resource::reading(
                "gpu.read_gb_s",
                format!("{gb:.1}"),
                "unmeasured",
                Limit::Unmeasured(format!(
                    "this reads {gb:.1} GB/s against the {ceiling:.1} GB/s the fitted \
modules can carry at their rated speed. The unit has no private memory, so it \
cannot exceed them: some of the buffer was served from a cache rather than from \
the bus, and the figure is reported without a verdict rather than believed"
                )),
            ));
        }
        Ok(bytes) => {
            let gb = bytes / 1e9;
            out.push(Resource::reading(
                "gpu.read_gb_s",
                format!("{gb:.1}"),
                bucket_2x(gb),
                Limit::Physical(format!(
                    "{gb:.1} GB/s streaming a 256 MB buffer past every cache on the \
unit, taken from the difference between two pass counts so that launch cost \
cancels. THIS IS THE CEILING ON TOKEN GENERATION, not the arithmetic rate above: \
producing one token reads every weight once, so a model of N gigabytes cannot be \
read faster than {gb:.1} divided by N times a second however fast the unit can \
multiply. The unit has no private memory, so this is the system bus and the cores \
are competing for it"
                )),
            ));
        }
        Err(why) => out.push(Resource::reading(
            "gpu.read_gb_s",
            "?",
            "unmeasured",
            Limit::Unmeasured(why.clone()),
        )),
    }

    // The decay row, on the same terms as the cores': a unit that opens fast
    // and closes slow is inside a power or thermal envelope, which this module
    // respects rather than proposes lifting.
    match m.held_pct().filter(|_| m.work_was_done()) {
        Some(held) => {
            let (class, limit) = gpu_sustained_class(held);
            out.push(Resource::reading(
                "gpu.sustained_pct",
                format!("{held:.0}"),
                class,
                limit,
            ));
        }
        None => out.push(Resource::reading(
            "gpu.sustained_pct",
            "?",
            "unmeasured",
            Limit::Unmeasured(
                "the closing measurement did not produce a rate, so there is no decay \
figure from this run".into(),
            ),
        )),
    }
}

/// ONE PRECISION'S ROW, WITH THE SAME CONTROL THE FULL-PRECISION ROW GETS.
///
/// The two-length check applies per precision, not once for the device: a
/// device compiler may fold a half-precision loop and keep a single-precision
/// one, and a rate that survived the control in one precision is no evidence
/// about another.
fn gpu_precision_row(
    out: &mut Vec<Resource>,
    name: &str,
    run: &Result<crate::gpu::Run, String>,
    what: &str,
) {
    match run {
        Err(why) => out.push(Resource::reading(
            name,
            "?",
            "unmeasured",
            Limit::Unmeasured(why.clone()),
        )),
        Ok(r) if !r.work_was_done() => out.push(Resource::reading(
            name,
            format!("{:.0}", r.rate),
            "unmeasured",
            Limit::Unmeasured(format!(
                "doubling the {what} loop changed the time by {:.0}% when it should \
have changed it by about 100%, {} and the rate is not evidence of anything",
                r.work_ratio * 100.0,
                control_failure(r.work_ratio)
            )),
        )),
        Ok(r) => out.push(Resource::reading(
            name,
            format!("{:.0}", r.rate),
            bucket_2x(r.rate),
            Limit::Physical(format!(
                "{:.1} billion {what} operations a second, measured by dispatch across \
{} work items. Doubling the loop changed the time by {:.0}%, so the arithmetic was \
performed, and the rate comes from the difference between the two runs{}",
                r.rate / 1e9,
                r.work_items,
                r.work_ratio * 100.0,
                match r.held_pct() {
                    Some(h) => format!(". It held {h:.0}% of that rate under continuous load"),
                    None => String::new(),
                }
            )),
        )),
    }
}

/// WHETHER THE GRAPHICS UNIT HELD ITS RATE - WHICH IS NOT THE SAME QUESTION AS
/// WHETHER THE CORES DID, AND THE FIRST VERSION OF THIS GOT THAT WRONG.
///
/// [`sustained_class`] treats a closing window faster than its opening one as
/// proof that no measurement happened, and on the cores that is exactly right:
/// a processor pulling itself back cannot finish faster than it started, so a
/// ratio above 100% means something else owned the machine when the window
/// opened. This function existed as a call to that one for about an hour, and
/// the machine it was written for reported 103%, 104% and 105% across three
/// runs - a hair from being declared a failed test.
///
/// IT WAS NOT A FAILED TEST. A graphics unit at rest sits in a low power state
/// and ramps up when work arrives, so a cold opening reading against a warm
/// closing one shows a gain, and the gain is the power manager doing its job.
/// [`crate::gpu`] now warms the unit before the opening pair so that both ends
/// measure a working device, and this classifier says what a residual gain
/// means instead of calling it a lie.
///
/// A real shortfall is still `Physical` and still respected. A unit inside a
/// power or thermal envelope is not a unit being held back for a price tier,
/// and this module proposes lifting nothing it has not understood.
fn gpu_sustained_class(held: f64) -> (&'static str, Limit) {
    if !(held > 0.0) {
        return (
            "unmeasured",
            Limit::Unmeasured(
                "the closing window produced no rate, so there is no decay figure from \
this run"
                    .into(),
            ),
        );
    }
    if held > 115.0 {
        return (
            "unmeasured",
            Limit::Unmeasured(format!(
                "the closing window ran at {held:.0}% of the opening one. A clock \
waking up explains a few per cent and not this, so the opening reading was not \
of a working device and there is no decay figure from this run"
            )),
        );
    }
    // THE BAND IS SET FROM THE MEASURED SPREAD, NOT FROM A ROUND NUMBER.
    //
    // Four consecutive assessments of the machine this was written for
    // reported 101%, 100%, 105% and 95% - a spread of ten points on a unit
    // that was doing the same work each time. A threshold at 95 therefore sits
    // exactly on the noise, and one run in four would have reported `decays`
    // with a note about thermal protection that nothing had measured. The line
    // is at 90 so that a verdict of decay means a shortfall larger than this
    // measurement's own scatter.
    if held >= 90.0 {
        return ("holds", Limit::Unrestricted);
    }
    (
        "decays",
        Limit::Physical(format!(
            "the rate falls to {held:.0}% of its opening value over half a second of \
continuous dispatch. Power or thermal protection on a unit with no private \
memory and no private power budget - it shares both with the cores - which is \
respected rather than proposed for lifting"
        )),
    )
}

/// WHAT A MEASURED GRAPHICS THROUGHPUT MEANS, AND WHAT IT DELIBERATELY DOES
/// NOT MEAN.
///
/// The first branch is the one that matters, and it is the same shape as the
/// guard on the cores and the one on the filesystem. An arithmetic benchmark's
/// characteristic failure is that the compiler deletes the arithmetic, and the
/// rate then reported is enormous and meaningless. [`crate::gpu`] runs the
/// kernel at two loop lengths for exactly this reason: if doubling the work did
/// not change the time, the work was not done, and there is no reading here to
/// classify.
///
/// WHERE IT IS MEASURED, THE VERDICT IS `Physical` AND NOT `Unrestricted`.
/// `Unrestricted` is a claim that the part is running at what the hardware
/// offers, and establishing that needs a peak to compare against. A peak needs
/// the architecture's floating-point lanes per compute unit, which nothing here
/// measured - inventing one would be the same sin as believing the firmware's
/// 1690 MHz. So the measured figure, the device's own two declarations and the
/// arithmetic between them all go in the note, and the verdict is left to
/// somebody holding a datasheet. That is a smaller claim than this module would
/// like to make and it is the one the evidence supports.
fn gpu_rate_class(m: &crate::gpu::Measured) -> (String, Limit) {
    if !m.work_was_done() {
        return (
            "unmeasured".into(),
            Limit::Unmeasured(format!(
                "doubling the kernel's inner loop changed the time by {:.0}% when it \
should have changed it by about 100%, {} and the rate this run produced is not \
evidence of anything. A device compiler is entitled to delete a loop nobody \
inspects, which is why the kernel is run at two lengths at all",
                m.work_ratio * 100.0,
                control_failure(m.work_ratio)
            )),
        );
    }
    let mut note = format!(
        "measured by dispatch and not read off a driver: {:.1} GFLOP/s of \
single-precision fused multiply-add across {} work items. Doubling the inner \
loop changed the time by {:.0}%, so the arithmetic was performed, and the rate \
is taken from the DIFFERENCE between the two runs so that queueing, launch and \
teardown - which both runs paid once - cancel out",
        m.flops / 1e9,
        m.work_items,
        m.work_ratio * 100.0
    );
    if let Some(per) = m.fma_per_unit_per_mhz() {
        note.push_str(&format!(
            ". That works out at {per:.1} fused multiply-adds per declared compute \
unit per declared megahertz, against the device's own declarations of {} units at \
{} MHz. NO VERDICT IS DRAWN FROM THAT FIGURE: turning it into a fraction of the \
part's peak needs a floating-point lanes-per-unit constant for this architecture \
that nothing here measured, and a percentage invented from a datasheet is what \
this module exists to refuse",
            m.units, m.declared_mhz
        ));
    }
    if !m.is_gpu {
        note.push_str(
            ". AND WHAT ANSWERED WAS NOT A GRAPHICS UNIT: the fastest device the \
runtime offered declares itself a processor, so this figure describes the cores \
again and the graphics unit remains unmeasured",
        );
    }
    if !m.passed_over.is_empty() {
        // WHAT ELSE WAS OFFERED AND WHY IT DID NOT ANSWER. This machine
        // enumerates the same silicon twice, through the vendor's runtime and
        // through a Direct3D translation layer, and a report that named only
        // the winner would hide the fact that there was a choice to get wrong.
        note.push_str(&format!(
            ". This device was chosen by a timed probe; also offered was {}",
            m.passed_over.join("; and ")
        ));
    }
    // The class is a bucket, because a throughput moves between runs and an
    // identity must not. The bucket is the part a warm machine and a cool one
    // both land in.
    (bucket_2x(m.flops), Limit::Physical(note))
}

/// The panel, and whether the mode in use is the panel's ceiling or somebody's
/// choice.
///
/// A reading rather than a fact: a display mode cannot change a compiled
/// object, so it must not move a work identity. What it contributes is the
/// class - at the panel's ceiling, or below it - because that is the part a
/// person reading the report needs and the part that is stable.
///
/// A pixel grid either has the subpixels or it does not; no setting mints them,
/// so where the panel advertises nothing larger that is the glass and it is
/// respected.
///
/// IT IS NOT THE END OF THE QUESTION, and this comment used to say it was. The
/// glass is the ceiling of the panel THAT IS FITTED, and a panel is a component
/// somebody chose - so `physical` here is a true verdict about the part and an
/// incomplete one about the machine. The register carries the open half with the
/// routes to closing it, because a limit this module calls physical and then
/// says nothing more about is indistinguishable from one nobody looked into.
fn display(out: &mut Vec<Resource>) {
    out.push(display_row(
        win("display.mode"),
        win("display.panel_max_pixels").and_then(|v| v.parse::<u64>().ok()),
    ));
}

/// The display row, as a function of what the probe found. Pure for the reason
/// [`memory_ceiling_rows`] is pure.
fn display_row(mode: Option<&str>, panel: Option<u64>) -> Resource {
    let Some(mode) = mode else {
        return Resource::reading(
            "display.mode",
            "?",
            "unknown-panel-ceiling",
            unlooked("no display mode is published on this platform"),
        );
    };
    let current = pixels_in_mode(mode);
    let (class, limit) = match (current, panel) {
        (Some(c), Some(p)) if c + c / 100 < p => (
            "below-panel-ceiling",
            Limit::Imposed(format!(
                "the panel advertises a mode of {p} pixels and {c} are in use: a \
choice, not the glass"
            )),
        ),
        (Some(_), Some(_)) => (
            "at-panel-ceiling",
            Limit::Physical(
                "the panel advertises no larger mode, so this is the glass and no \
setting mints subpixels. THAT IS THE FITTED PART'S CEILING AND NOT THE MACHINE'S: \
a panel is a component somebody chose, the unit driving this one could have fed a \
denser one, and whether this chassis takes one is the open question the register \
records with its routes. Physical here means respected, not settled"
                    .into(),
            ),
        ),
        _ => (
            "unknown-panel-ceiling",
            Limit::Unmeasured("the panel publishes no mode list here".into()),
        ),
    };
    Resource::reading("display.mode", mode, class, limit)
}

/// Pixels in a `WIDTHxHEIGHT@HZ` mode string.
fn pixels_in_mode(mode: &str) -> Option<u64> {
    let geometry = mode.split('@').next()?;
    let (w, h) = geometry.split_once('x')?;
    Some(w.trim().parse::<u64>().ok()? * h.trim().parse::<u64>().ok()?)
}

/// WHAT THE LINKS NEGOTIATED, AGAINST WHAT THE DEVICES ON THEM ADVERTISE.
///
/// A device that advertises twice the rate its link trained at is not a
/// throttled device and not a slow one. It is a device at the end of a path
/// that cannot carry it, and on the machine this was written for it is exactly
/// half: a drive advertising gen 4 on a link trained at gen 3.
///
/// AND THE CLASSIFICATION IS WITHHELD, WHICH IS THE POINT OF THE ROW. Whether
/// the port is gen 3 in silicon or held at gen 3 by firmware decides whether
/// this is physical or imposed, and the operating system cannot tell us which.
/// Guessing would put a proposal to lift something in front of somebody with
/// no lever to pull. So the gap is recorded as measured and the cause is
/// recorded as unknown, which is the honest state and a question somebody can
/// go and answer.
///
/// A reading, because a link can downshift to save power between one
/// assessment and the next, and a work identity that moved when the drive
/// idled would miss on every unit in the catalogue.
fn links(out: &mut Vec<Resource>) {
    out.extend(links_rows(
        win("storage.model"),
        win("storage.bus"),
        win("storage.port"),
        win("storage.link_gen").and_then(|v| v.parse::<u32>().ok()),
        win("storage.link_gen_max").and_then(|v| v.parse::<u32>().ok()),
        win("storage.link_width").and_then(|v| v.parse::<u32>().ok()),
        win("storage.link_width_max").and_then(|v| v.parse::<u32>().ok()),
    ));
}

/// The three storage rows, as a function of what the probe found. Pure for the
/// reason [`memory_ceiling_rows`] is pure.
fn links_rows(
    model: Option<&str>,
    bus: Option<&str>,
    port: Option<&str>,
    gen: Option<u32>,
    gen_max: Option<u32>,
    width: Option<u32>,
    width_max: Option<u32>,
) -> Vec<Resource> {
    let mut out = Vec::new();
    match model {
        Some(model) => out.push(Resource::fact(
            "storage.model",
            model,
            Limit::Physical("fitted".into()),
        )),
        None => out.push(Resource::fact(
            "storage.model",
            "?",
            unlooked("no storage device is enumerated on this platform"),
        )),
    }
    match bus {
        Some(bus) => out.push(Resource::fact(
            "storage.bus",
            bus,
            Limit::Physical("board".into()),
        )),
        None => out.push(Resource::fact(
            "storage.bus",
            "?",
            unlooked("nothing here names the bus the storage device is attached to"),
        )),
    }

    // THE PORT ABOVE THE DEVICE, WHICH IS WHO THE LINK QUESTION IS ABOUT.
    //
    // `storage.link` below reports a device advertising more than its link
    // trained at, and cannot say whether the port is slow in silicon or held
    // slow. It never named the port, so the question it raised could not be
    // taken anywhere. This row names it, and that is the whole of its job: the
    // answer lives in the chipset's documentation and a reader needs the part
    // to look it up.
    match port {
        Some(port) => out.push(Resource::fact(
            "storage.port",
            port,
            Limit::Physical(
                "the port the storage device hangs off, named so that the \
generation question `storage.link` raises can be taken to the chipset's own \
documentation. This module will not read it from a datasheet - that is the \
declaration this whole module exists to distrust - but a question carrying the \
part is one somebody can answer"
                    .into(),
            ),
        )),
        None => out.push(Resource::fact(
            "storage.port",
            "?",
            unlooked("nothing here names the port the storage device hangs off"),
        )),
    }

    let (Some(g), Some(gm)) = (gen, gen_max) else {
        out.push(Resource::reading(
            "storage.link",
            "?",
            "unknown-capability",
            unlooked(
                "the link's trained speed and the device's advertised maximum are not \
both readable here, so the gap this row exists to catch - a device at the end of a \
path that cannot carry it - cannot be checked",
            ),
        ));
        return out;
    };
    let w = width.unwrap_or(0);
    let wm = width_max.unwrap_or(0);
    let value = format!("gen{g} x{w} of gen{gm} x{wm}");
    if g < gm || (w > 0 && wm > 0 && w < wm) {
        out.push(Resource::reading(
            "storage.link",
            value,
            "below-capability",
            Limit::Unmeasured(format!(
                "the device advertises gen {gm} x{wm} and the link trained at gen \
{g} x{w}. Whether the port is gen {g} in silicon or held there by firmware is not \
readable from the operating system - the port's own link properties come back \
empty, measured rather than assumed - so the gap is measured and the cause is not \
guessed. `storage.port` names the port, because the remaining route is its own \
documentation and that route needs the part number"
            )),
        ));
    } else {
        out.push(Resource::reading(
            "storage.link",
            value,
            "at-capability",
            Limit::Unrestricted,
        ));
    }
    out
}


// --------------------------------- what the storage path carries, by transfer

/// One transfer, in megabytes, and how many of them are timed.
///
/// THE COST IS STATED HERE RATHER THAN DISCOVERED LATER. Every assessment
/// writes the product of these two - 192 MB - to the first directory it can
/// write in, and this is the first row in this module that costs WEAR rather
/// than only time. On the two-terabyte part this was written against that is
/// about one and a half ten-millionths of the drive's rated endurance, so a
/// million assessments spend under a fifth of one percent of it. Negligible is
/// a judgment, so it is written down beside the arithmetic that justifies it.
///
/// The time is the price that shows, and it is MEASURED rather than estimated:
/// the probe times itself whole and the row reports what it cost.
const TRANSFER_MB: usize = 64;
const TRANSFER_WRITES: usize = 3;

/// WHAT THE STORAGE PATH CARRIES, FROM BYTES ACTUALLY SENT DOWN IT.
///
/// [`links_rows`] already catches the gap this machine has - a gen 4 drive
/// trained at gen 3, half the lanes' worth of bandwidth left on the table -
/// and it catches it by comparing **two declarations with each other**. This
/// module's whole argument is that a declaration is not a measurement:
/// `cpu.registry_mhz` says 1690 MHz where the part's own model name, in the
/// same registry key, says 2800. Nothing makes a link-speed register more
/// trustworthy than a clock register, and until something moves bytes,
/// `gen3 x4` is a number Windows read out of configuration space.
///
/// THE FIRST VERSION OF THIS USED THE TWO-LENGTH CONTROL AND THAT WAS WRONG,
/// WHICH MEASURING IT IS HOW I FOUND OUT.
///
/// Everywhere else in this module a fixed cost sitting beside a proportional
/// one is removed by timing the work at `n` and at `2n` and taking the rate
/// from the difference. That control assumes the non-proportional part is
/// FIXED. For a write it is not. The phases were timed separately - create,
/// buffered write, flush to device, close - and on five pairs the flush of a
/// 32 MB file ranged from 29 to 313 milliseconds while the flush of a 64 MB
/// file ranged from 48 to 123. It is not proportional to the bytes and its
/// variation is the same size as the whole signal, because `FlushFileBuffers`
/// on this filesystem flushes what the volume has dirty and not only this
/// file. The intercept of two points through that noise produced per-file
/// costs of -147 ms, +2151 ms and -13 ms on three consecutive assessments:
/// three answers, two of them negative, for one unchanging machine.
///
/// So the control here is repetition instead. The same transfer is written
/// [`TRANSFER_WRITES`] times and the FASTEST is reported, because the fastest
/// is the one least disturbed by whatever else the machine was doing, and the
/// slow ones are measuring the rest of the machine rather than the path. The
/// spread between fastest and slowest is reported with it, so a reader can see
/// how much of that there was.
///
/// THREE THINGS THIS DELIBERATELY IS NOT.
///
/// It is not an unbuffered measurement. The stronger instrument is to open
/// with the platform's no-buffering flag and bypass the page cache
/// altogether, which wants sector-aligned buffers, sector-aligned lengths and
/// a different open path per operating system. What is here instead is the
/// ORDINARY path - `File::create`, `write_all`, `sync_all` - which is the path
/// a compiler writing an object file takes, so the figure is the one a build
/// gets rather than the one a benchmark gets. It includes the copy into the
/// page cache and the flush of the volume, which makes it a FLOOR on what the
/// device can do and never a ceiling - and the size of that was measured
/// rather than asserted. The same writes without the flush read about 1300
/// MB/s against 400 to 600 with it; and across six passes the WRITING PROCESS
/// ITSELF accounted for 41% of the wall clock in its own CPU time, copying
/// bytes into the page cache. A little under half of this figure is therefore
/// the software path rather than the device, which is the whole reason it may
/// only ever be read as a floor.
///
/// THE SCANNER WAS THE OBVIOUS SUSPECT AND IT IS INNOCENT, which is worth
/// recording because the next person will suspect it too. Real-time protection
/// is on here and the exclusion list needs an administrator to read, so it
/// looked like the explanation for a figure a tenth of what the part is rated
/// for. Its service spent 0.00 CPU SECONDS across six timed 64 MB writes. What
/// is left is the software path above and a volume that is 85% full - a
/// consumer part shrinks its fast write region as it fills - and neither of
/// those is this module's to fix or to guess between, so the row reports the
/// figure and says where the constraint is NOT.
///
/// It is not a sustained figure. Sixty-four megabytes fits inside the fast
/// write region of any modern solid-state part, so this is burst throughput.
/// The number that collapses after tens of gigabytes is a different
/// measurement and this one must not be read as it.
///
/// And it is not a read figure. The bytes just written are in the page cache,
/// evicting it needs privileges this module does not have and will not ask
/// for, and a read served out of RAM reported as a device read would be
/// exactly the false reading this module exists not to produce. There is no
/// `storage.read_mb_s` row, by the rule [`unlooked`] states: a probe implies a
/// row, and no probe implies no row.
///
/// WHAT THE FALSIFIER BELOW CAN AND CANNOT CATCH, stated because an instrument
/// that oversells itself is worse than none. A figure above what the trained
/// link carries proves the bytes never reached the device. A figure below it
/// proves nothing of the kind: on a link this fast, an unflushed write would
/// read around 1300 MB/s and pass the check comfortably. What stands behind
/// the flush having happened is `sync_all` returning success, and that is the
/// whole of it.
fn storage_transfer(out: &mut Vec<Resource>, paths: &[PathBuf]) {
    let probe = std::time::Instant::now();
    let mut dir = None;
    let mut rates: Vec<f64> = Vec::new();
    let mut why: Option<String> = None;
    for p in paths {
        if p.as_os_str().is_empty() {
            continue;
        }
        match time_transfers(p) {
            Ok(found) => {
                dir = Some(p.display().to_string().replace('\t', " "));
                rates = found;
                break;
            }
            // Keep looking: the next directory may be writable. A failure
            // costs nothing, because it is the CREATE that fails and no bytes
            // have been sent by then.
            Err(e) => why = Some(e),
        }
    }
    if dir.is_none() && why.is_none() {
        why = Some("this assessment was given no directory to write a transfer into".into());
    }
    out.extend(transfer_rows(
        dir.as_deref(),
        &rates,
        probe.elapsed().as_secs_f64(),
        declared_link_ceiling_mb_s(),
        why.as_deref(),
    ));
}

/// [`TRANSFER_WRITES`] timed transfers through one path, with the probe file
/// removed whether or not they finished.
fn time_transfers(dir: &Path) -> Result<Vec<f64>, String> {
    // A DETERMINISTIC PSEUDO-RANDOM FILL, NOT A RUN OF ZEROS. A controller
    // that compresses transparently - and some generations of them did -
    // squeezes zeros to nothing, and this row would then report the
    // compressor's rate rather than the path's. Deterministic because two
    // assessments of one machine must write the same bytes: a reading that
    // moves with its own input is not a reading about the machine.
    const CHUNK: usize = 4 * 1024 * 1024;
    let mut chunk = vec![0u8; CHUNK];
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    for b in chunk.iter_mut() {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *b = (state >> 33) as u8;
    }
    // The name carries the process id and a counter, so two probes - or two
    // tests running at once - cannot collide on one file.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let probe = dir.join(format!("librarian-xfer-{}-{}", std::process::id(), serial));
    // ONE PATH, REWRITTEN, NOT THREE FILES. `File::create` truncates, so each
    // pass is a full create-write-flush-close over the same name. Three
    // different names would have added a fresh extent allocation to each pass
    // and put a variable this row is not measuring inside the thing it is.
    let mut rates = Vec::new();
    let mut failed = None;
    for _ in 0..TRANSFER_WRITES {
        match time_one_write(&probe, TRANSFER_MB, &chunk) {
            Ok(seconds) if seconds > 0.0 => rates.push(TRANSFER_MB as f64 / seconds),
            // A clock that reported nothing is not a fast write.
            Ok(_) => {}
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    let _ = std::fs::remove_file(&probe);
    match failed {
        // A FAILURE PART WAY THROUGH IS STILL A FAILURE. The passes that did
        // complete came off a path that then stopped working, and reporting
        // their rate as the machine's would be reporting the state before
        // whatever went wrong.
        Some(e) => Err(e),
        None if rates.is_empty() => Err("no timed write completed in this directory".into()),
        None => Ok(rates),
    }
}

/// One transfer, created, filled, flushed to the device and closed inside one
/// clock.
fn time_one_write(path: &Path, mb: usize, chunk: &[u8]) -> Result<f64, String> {
    use std::io::Write as _;
    let chunks = mb * 1024 * 1024 / chunk.len();
    let t = std::time::Instant::now();
    let mut f = std::fs::File::create(path)
        .map_err(|e| format!("no probe file could be created in this directory: {e}"))?;
    for _ in 0..chunks {
        f.write_all(chunk)
            .map_err(|e| format!("a {mb} MB probe write failed partway: {e}"))?;
    }
    // THE FLUSH IS INSIDE THE CLOCK ON PURPOSE. Without it this times a
    // memory copy into the page cache and says nothing whatever about the
    // device: measured on this machine, 1300 MB/s rather than 400 to 600.
    f.sync_all()
        .map_err(|e| format!("{mb} MB could not be flushed to the device: {e}"))?;
    // The close is inside it too, because it is part of what the transfer
    // costs the thing doing it.
    drop(f);
    Ok(t.elapsed().as_secs_f64())
}

/// WHAT THE TRAINED LINK COULD CARRY, FROM ITS OWN GENERATION AND WIDTH.
///
/// The falsifier, in the shape [`declared_memory_ceiling_mb_s`] established: a
/// transfer figure above what the link can carry is not a fast drive, it is a
/// wrong measurement - the flush did not reach the device, or the directory
/// measured is not on the device these rows name.
///
/// It is built from the TRAINED speed and width, not the advertised maximum,
/// because what the path can deliver now is bounded by what it actually
/// negotiated. On this machine that is the whole finding: gen 3 x4 trained
/// where the drive advertises gen 4 x4, so the ceiling this returns is half
/// the one the device is capable of.
fn declared_link_ceiling_mb_s() -> Option<f64> {
    let gen = win("storage.link_gen").and_then(|v| v.parse::<u32>().ok())?;
    let width = win("storage.link_width").and_then(|v| v.parse::<u32>().ok())?;
    let per_lane = pcie_lane_mb_s(gen)?;
    let total = per_lane * width as f64;
    (total > 0.0).then_some(total)
}

/// Effective megabytes a second one PCIe lane carries, after the link's own
/// encoding overhead.
///
/// The raw transfer rates are 2.5, 5, 8, 16, 32 and 64 giga-transfers a
/// second. The first two generations spend a fifth of that on 8b/10b coding;
/// the next three spend a sixty-fifth on 128b/130b; the sixth changes the
/// scheme again. These are the figures AFTER that, because a ceiling that
/// ignored encoding would sit too high to falsify anything.
///
/// `None` for a generation this table does not know, which is the honest
/// answer rather than extrapolating: a future generation that doubled again
/// would get a ceiling twice too low here and start falsifying correct
/// measurements.
fn pcie_lane_mb_s(generation: u32) -> Option<f64> {
    Some(match generation {
        1 => 250.0,
        2 => 500.0,
        3 => 985.0,
        4 => 1969.0,
        5 => 3938.0,
        6 => 7563.0,
        _ => return None,
    })
}

/// The transfer row as a function of what the passes timed. Pure for the
/// reason [`memory_ceiling_rows`] is pure: a probe cannot be made to fail from
/// a test, so absence is tested here instead of there.
fn transfer_rows(
    dir: Option<&str>,
    rates_mb_s: &[f64],
    probe_s: f64,
    ceiling_mb_s: Option<f64>,
    why: Option<&str>,
) -> Vec<Resource> {
    let mut out = Vec::new();
    let unanswered = |out: &mut Vec<Resource>, because: &str| {
        out.push(Resource::reading(
            "storage.write_mb_s",
            "?",
            "unmeasured",
            unlooked(&format!(
                "{because}, so there is no measured transfer rate for the storage path \
and `storage.link` beside it is the comparison of two declarations it has always been"
            )),
        ));
    };

    let Some(dir) = dir else {
        unanswered(
            &mut out,
            why.unwrap_or("no directory here would take a transfer probe"),
        );
        return out;
    };
    let mut sorted: Vec<f64> = rates_mb_s.iter().copied().filter(|r| *r > 0.0).collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let (Some(&slowest), Some(&best)) = (sorted.first(), sorted.last()) else {
        unanswered(&mut out, "no pass of the transfer probe produced a rate");
        return out;
    };

    // What it cost to learn this, measured rather than claimed.
    let cost = format!(
        ". The probe wrote {} MB in {TRANSFER_WRITES} passes of {TRANSFER_MB} MB and took \
{probe_s:.2} s of this assessment to do it",
        TRANSFER_MB * TRANSFER_WRITES
    );
    let spread = if sorted.len() > 1 && slowest > 0.0 {
        format!(
            ". The fastest of {} passes is reported: the slowest read {slowest:.0} MB/s, a \
spread of {:.1}x, and the slow ones are measuring what else the machine was doing",
            sorted.len(),
            best / slowest
        )
    } else {
        String::new()
    };

    match ceiling_mb_s {
        // THE FALSIFIER, in the shape `memory.threads_copy_mb_s` established.
        Some(c) if best > c * 1.05 => out.push(Resource::reading(
            "storage.write_mb_s",
            format!("{best:.0}"),
            "unmeasured",
            Limit::Unmeasured(format!(
                "this reads {best:.0} MB/s against the {c:.0} MB/s the trained link can \
carry, which is impossible - the bytes cannot have reached the device. Either the \
flush returned before they did, or {dir} is not on the device these storage rows \
name. The figure is reported without a verdict rather than believed{cost}"
            )),
        )),
        _ => out.push(Resource::reading(
            "storage.write_mb_s",
            format!("{best:.0}"),
            bucket_2x(best),
            Limit::Physical(format!(
                "{TRANSFER_MB} MB written in {dir} and flushed to the device. A FLOOR AND \
A BURST, both: it goes through the page cache and the volume flush the way a \
compiler's own writes do rather than around them, and {TRANSFER_MB} MB fits inside a \
solid-state part's fast write region, so the sustained figure is lower and is not \
measured here{}{spread}{cost}",
                match ceiling_mb_s {
                    Some(c) => format!(
                        ". The link trained here could carry {c:.0} MB/s, so this reaches \
{:.0}% of it{}",
                        best / c * 100.0,
                        if best < c * 0.5 {
                            // THE FINDING THAT INVERTS THE ROW ABOVE, and the
                            // reason this row had to exist. `storage.link`
                            // reports a device held below its own capability,
                            // which reads as bandwidth being withheld. It
                            // cannot be what is costing anything here: raising
                            // the link cannot speed up something not using
                            // half of the link it already has, so the
                            // constraint is above the link and lifting the
                            // link would change nothing until that is found
                            ". AT UNDER HALF THE LINK, THE LINK IS NOT THE CONSTRAINT: \
whatever `storage.link` says about the generation this device was given, raising it \
cannot speed up a path not using half of the one it already has, so the cost is \
above the link and the capability gap is not what to spend effort on"
                                .to_string()
                        } else {
                            String::new()
                        }
                    ),
                    None => ". The link's trained generation and width are not both \
readable here, so there is nothing to compare this against and it is reported alone"
                        .to_string(),
                }
            )),
        )),
    }
    out
}

// --------------------------------------------- the cache hierarchy, on Windows

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalProcessorInformationEx(
        relationship: u32,
        buffer: *mut u8,
        returned_length: *mut u32,
    ) -> i32;
}

/// Windows publishes this through `GetLogicalProcessorInformationEx`, and the
/// obvious alternative was rejected on purpose.
///
/// WMI was the first place to look and it is the wrong source twice over.
/// `Win32_CacheMemory` reports sizes that are widely and famously wrong, and
/// `Win32_Processor` publishes a per-socket L2 and L3 total with no L1 at all.
/// Worse, NEITHER OF THEM CAN SAY WHICH CORES SHARE WHICH CACHE, which is the
/// only question this row exists to answer: eight cores sharing one 12 MB L3
/// is a different machine from eight cores with 12 MB each, and a scheduler
/// told the total without the sharing has been told nothing.
/// `GetLogicalProcessorInformationEx` is where Windows itself gets the answer.
///
/// The fields are read out of the returned buffer at explicit offsets rather
/// than through a struct mirrored in Rust, and every one is range-checked
/// before it becomes a fact. A cache row is inherited by every identity in the
/// catalogue, so an offset that lands anywhere implausible has to produce
/// nothing rather than a number: a wrong size here would be quietly wrong
/// everywhere, forever.
///
/// Only the caches cpu 0 belongs to are reported, which is what the sysfs path
/// above does as well - it reads `cpu0/cache` and no other core's.
/// The kernel's own answer about processor topology, as raw bytes.
///
/// Two callers want it - the cache hierarchy and the physical core count -
/// and asking twice costs nothing next to asking WMI once. `Win32_Processor`
/// took 9.3 measured seconds to report a core count this returns in
/// microseconds, and it needed a shell to do it.
#[cfg(windows)]
fn logical_processor_info(relationship: u32) -> Option<(Vec<u8>, usize)> {
    // The first call is meant to fail. It is how the kernel is asked how much
    // room its answer needs.
    let mut len: u32 = 0;
    unsafe {
        GetLogicalProcessorInformationEx(relationship, std::ptr::null_mut(), &mut len);
    }
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    let ok = unsafe { GetLogicalProcessorInformationEx(relationship, buf.as_mut_ptr(), &mut len) };
    if ok == 0 {
        return None;
    }
    let end = (len as usize).min(buf.len());
    Some((buf, end))
}

/// Physical cores, counted off the kernel's topology. One
/// `RelationProcessorCore` record is one physical core.
#[cfg(windows)]
fn windows_physical_cores() -> Option<usize> {
    const RELATION_PROCESSOR_CORE: u32 = 0;
    let (buf, end) = logical_processor_info(RELATION_PROCESSOR_CORE)?;
    let at = |i: usize| u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]);
    let mut cores = 0usize;
    let mut p = 0usize;
    while p + 8 <= end {
        let size = at(p + 4) as usize;
        if size < 8 || p + size > end {
            break;
        }
        if at(p) == RELATION_PROCESSOR_CORE {
            cores += 1;
        }
        p += size;
    }
    if cores == 0 {
        None
    } else {
        Some(cores)
    }
}

#[cfg(not(windows))]
fn windows_physical_cores() -> Option<usize> {
    None
}

#[cfg(windows)]
fn windows_caches(out: &mut Vec<Resource>) -> bool {
    const RELATION_CACHE: u32 = 2;
    let Some((buf, end)) = logical_processor_info(RELATION_CACHE) else {
        return false;
    };

    // SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX: Relationship at 0, Size at 4,
    // and the union at 8. CACHE_RELATIONSHIP within it: Level at 0,
    // Associativity at 1, LineSize at 2, CacheSize at 4, Type at 8, then
    // twenty reserved bytes, then GROUP_AFFINITY - a mask and a group number.
    let u16at = |i: usize| u16::from_le_bytes([buf[i], buf[i + 1]]);
    let u32at = |i: usize| {
        u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]])
    };
    let u64at = |i: usize| {
        let mut b = [0u8; 8];
        b.copy_from_slice(&buf[i..i + 8]);
        u64::from_le_bytes(b)
    };

    let mut rows: Vec<(u8, &'static str, u64, u64)> = Vec::new();
    let mut p = 0usize;
    while p + 8 <= end {
        let size = u32at(p + 4) as usize;
        // A size the kernel did not set, or one that walks off the end, means
        // the walk is lost. Stop rather than read whatever is next.
        if size < 8 || p + size > end {
            break;
        }
        if u32at(p) == RELATION_CACHE && size >= 50 {
            let base = p + 8;
            let level = buf[base];
            let bytes = u32at(base + 4) as u64;
            let kind = match u32at(base + 8) {
                0 => "unified",
                1 => "instruction",
                2 => "data",
                3 => "trace",
                _ => "unknown",
            };
            let mask = u64at(base + 32);
            let group = u16at(base + 40);
            let kib = bytes / 1024;
            // EVERY FIELD CHECKED BEFORE IT IS BELIEVED. A level outside 1..4,
            // a size under a kilobyte or over a gigabyte, or a cache belonging
            // to no processor at all means the offsets are wrong, and a wrong
            // cache fact is worse than a missing one.
            let plausible = (1..=4).contains(&level)
                && (1..=1024 * 1024).contains(&kib)
                && mask != 0
                && kind != "unknown";
            // EVERY DISTINCT CACHE, NOT JUST CPU 0'S.
            //
            // This filtered on `group == 0 && mask & 1 == 1` - cpu 0 only, to
            // match the sysfs path. That is the same answer for every core on a
            // uniform part and the wrong one on a hybrid part, where a
            // performance core and an efficiency core differ in their L2 and in
            // what shares it, so the report described one core type as though
            // it were the machine.
            //
            // Now every cache is kept and the de-duplication is on the SHAPE -
            // level, kind, size and how many processors share it - rather than
            // on level and kind alone. Four identical L2s collapse to one row,
            // which is what makes this the same output on a uniform part; two
            // different L2s stay two rows, which is the point.
            let sharing = mask.count_ones();
            if plausible
                && group == 0
                && !rows
                    .iter()
                    .any(|(l, k, s, m): &(u8, &str, u64, u64)| {
                        *l == level && *k == kind && *s == kib && m.count_ones() == sharing
                    })
            {
                rows.push((level, kind, kib, mask));
            }
        }
        p += size;
    }

    if rows.is_empty() {
        return false;
    }
    rows.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    for (level, kind, kib, mask) in rows {
        // The same shape the sysfs path produces, because schedule.rs parses
        // the leading figure off it and must not need to know which platform
        // measured the machine.
        out.push(Resource::fact(
            &format!("cache.l{level}.{kind}"),
            format!("{kib}K shared by cpu {}", cpu_list(mask)),
            Limit::Physical(CACHE_IS_CPU_ZEROS_VIEW.into()),
        ));
    }
    true
}

#[cfg(not(windows))]
fn windows_caches(_out: &mut Vec<Resource>) -> bool {
    false
}

/// A processor mask written the way sysfs writes one: `0-7`, or `0,4` where
/// the set bits are not contiguous.
#[cfg_attr(not(windows), allow(dead_code))]
fn cpu_list(mask: u64) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0u32;
    while i < 64 {
        if (mask >> i) & 1 == 1 {
            let start = i;
            while i + 1 < 64 && (mask >> (i + 1)) & 1 == 1 {
                i += 1;
            }
            if i > start {
                parts.push(format!("{start}-{i}"));
            } else {
                parts.push(format!("{start}"));
            }
        }
        i += 1;
    }
    parts.join(",")
}

// ------------------------------------------------- the unit most likely idle

/// THE INFERENCE UNIT, AND THE DIFFERENCE BETWEEN NOT THERE AND NOT WIRED.
///
/// The taxonomy's worst case is an unwired unit: an accelerator physically
/// present and completely idle because no driver path was ever built. Worse
/// than a cap, because it is 100% of a unit rather than half of one. So where
/// the platform enumerates such a unit AND reports it unreachable, that is an
/// imposed limit by this module's definition and it is named as one.
///
/// Where nothing is enumerated the row says exactly that and no more. A unit
/// hidden by firmware and a unit that was never fitted are indistinguishable
/// from up here, and "no inference unit is enumerated" is a true statement
/// about this check where "this machine has no inference unit" would be a
/// claim about the silicon that nothing in this module measured.
///
/// Where one is enumerated and driven, it is still not measured - the same
/// gap as `gpu.compute`, for the same reason: there is no dispatch path in
/// this tool, so nothing has been run on it.
fn inference(out: &mut Vec<Resource>) {
    // Linux exposes a neural accelerator through the accel subsystem, and
    // Intel's older one as a character device of its own.
    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/accel") {
        for e in entries.flatten() {
            names.push(e.file_name().to_string_lossy().to_string());
        }
    }
    for gna in ["/dev/gna0", "/dev/gna"] {
        if Path::new(gna).exists() {
            names.push(gna.into());
        }
    }
    names.sort();
    if let Some(first) = names.first() {
        out.push(Resource::fact(
            "accelerator.inference",
            first.clone(),
            Limit::Unmeasured(
                "enumerated and not measured: there is no dispatch path to an inference \
unit in this tool, so nothing has been run on it and this row is an inventory \
entry rather than evidence"
                    .into(),
            ),
        ));
        return;
    }

    match win("accelerator.inference") {
        Some(name) => {
            let status = win("accelerator.inference_status").unwrap_or("?");
            let problem = win("accelerator.inference_problem").unwrap_or("?");
            let reachable = status.eq_ignore_ascii_case("ok");
            out.push(Resource::fact(
                "accelerator.inference",
                name,
                if reachable {
                    Limit::Unmeasured(
                        "enumerated and not measured: there is no dispatch path to an \
inference unit in this tool, so nothing has been run on it and this row is an \
inventory entry rather than evidence"
                            .into(),
                    )
                } else {
                    // THE UNWIRED UNIT, CAUGHT. The platform can see it and no
                    // software can reach it, which is not a cap on a unit but
                    // the whole of one sitting idle.
                    Limit::Imposed(format!(
                        "the platform enumerates this unit and reports it as {status} \
({problem}), so it is physically present and completely unreachable. Not a \
limit on a unit but the whole of one idle, and a driver path is the lever"
                    ))
                },
            ));
        }
        None => out.push(Resource::fact(
            "accelerator.inference",
            "none enumerated",
            Limit::Unmeasured(
                "nothing on this platform enumerated as an inference unit. That is a \
statement about this check and not about the silicon: a unit hidden by firmware \
and a unit that was never fitted look identical from here, and the part's own \
datasheet is the next place to look rather than this row"
                    .into(),
            ),
        )),
    }
}

// ------------------------------------------- was the machine quiet enough?

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThread() -> isize;
    fn GetThreadTimes(h: isize, creation: *mut u64, exit: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
}

/// This thread's own CPU time in nanoseconds, kernel and user together.
/// Accounted on the scheduler tick, so only a window of many tens of
/// milliseconds gives a fraction worth having.
#[cfg(windows)]
fn thread_cpu_nanos() -> Option<u128> {
    let mut c = 0u64;
    let mut e = 0u64;
    let mut k = 0u64;
    let mut u = 0u64;
    if unsafe { GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u) } == 0 {
        return None;
    }
    // FILETIME units are 100 ns.
    Some((k as u128 + u as u128) * 100)
}

#[cfg(not(windows))]
fn thread_cpu_nanos() -> Option<u128> {
    // Fields 14 and 15 of this thread's stat line are its user and system
    // time in clock ticks. USER_HZ is 100 for /proc on every Linux this will
    // meet, so a tick is 10 ms - coarse, which is why the probe below runs
    // for a fixed stretch of time rather than a fixed number of iterations.
    let text = std::fs::read_to_string("/proc/thread-self/stat").ok()?;
    // The second field is the command name in brackets and may contain
    // spaces, so the fields after it are counted from the closing bracket.
    let rest = &text[text.rfind(')')? + 1..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    let utime: u128 = f.get(11)?.parse().ok()?;
    let stime: u128 = f.get(12)?.parse().ok()?;
    Some((utime + stime) * 10_000_000)
}

/// HOW MUCH OF THE PROBE'S OWN WALL TIME IT ACTUALLY SPENT RUNNING.
///
/// The filesystem readings move by a factor of two with load. Measured on the
/// machine this was written for: a stat read 40-53 microseconds while a build
/// of this project was running and 19-25 at rest, same directory, same disk.
/// Those fall on opposite sides of this module's own `local` threshold, so the
/// classification depended on what else the machine happened to be doing - and
/// at the far end that produces an IMPOSED proposal to move somebody's tree
/// off a disk that was never slow.
///
/// TWO OBVIOUS SIGNALS WERE TRIED AND BOTH MEASURED USELESS, which is why the
/// one here looks indirect.
///
/// The spread of the timings themselves does not separate the cases. A loaded
/// run measured 48.0 us median against 69.2 at p90, a ratio of 1.44; a quiet
/// run measured 20.7 against 33.1, a ratio of 1.60. The busier machine had the
/// tighter spread.
///
/// The system's idle counter does not work on this machine. `GetSystemTimes`
/// reported an idle delta of exactly zero over windows from 10 ms to 600 ms
/// while its total advanced correctly, and WMI's
/// `Win32_PerfRawData_PerfOS_Processor` reported an idle delta of exactly zero
/// over three one-second samples - both claiming 100% busy while per-process
/// accounting put the machine at about half that. A guard built on either
/// would have fired on every run on every machine, which is worse than no
/// guard: it would withhold every verdict and look like caution.
///
/// So the question is asked locally instead. **A loop of pure arithmetic is run
/// for a fifth of a second, and what fraction of its own wall time it spent on
/// a processor is the signal.** A machine with nothing else to do gives a busy
/// thread almost all of a core; a contended one does not, and the shortfall is
/// the thing that inflates a stat.
///
/// THE STAT LOOP ITSELF WAS THE FIRST CHOICE FOR THIS AND IS THE WRONG ONE.
/// Measured on the same machine in the same moment: the arithmetic loop was on
/// a processor 75-87% of its wall time while a loop of cached stats managed
/// 60-62%. Stats are partly off-processor by nature, so a threshold set on
/// them fires on a machine that is merely ordinarily busy - the idle
/// counter's failure again, in a different disguise. Arithmetic has no such
/// excuse: when it is off a processor, something else is on one.
///
/// It is read once per assessment rather than per directory, and immediately
/// before the probes rather than during them. A load that comes and goes
/// inside one assessment will not be caught, and that is a limit of this
/// check rather than a claim about the machine.
/// Returns the share of a processor, from 0 to 1, or `None` where the thread
/// clock cannot be read.
fn processor_availability() -> Option<f64> {
    use std::time::{Duration, Instant};
    let before = thread_cpu_nanos()?;
    let t = Instant::now();
    // A fifth of a second, because thread CPU time is accounted on the
    // scheduler tick - about 15 ms here - so a shorter window could not tell
    // a thread that ran throughout from one that got half the processor.
    while t.elapsed() < Duration::from_millis(200) {
        std::hint::black_box(chain(20_000, 11));
    }
    let wall = t.elapsed();
    let used = thread_cpu_nanos()?.saturating_sub(before);
    if wall.as_nanos() == 0 {
        return None;
    }
    Some(used as f64 / wall.as_nanos() as f64)
}

/// WHAT A STAT LATENCY MEANS, AND WHEN IT MEANS NOTHING.
///
/// The thresholds are the ones 039 and 040 measured against: a local
/// filesystem answers a cached stat in single digits, and a translation layer
/// between two operating systems charges hundreds for the same answer.
///
/// THE FIRST BRANCH IS THE ONE THAT MATTERS, and it is the same lesson the
/// core rate taught: a reading taken while something else owned the machine is
/// not evidence about a disk. The 0.7 line is a judgment and not a
/// measurement, and it is stated as one.
fn fs_class(stat_us: f64, on_cpu: Option<f64>) -> (&'static str, Limit) {
    if let Some(f) = on_cpu.filter(|f| *f < 0.7) {
        return (
            "unmeasured",
            Limit::Unmeasured(format!(
                "this machine would give a busy thread only {:.0}% of a processor when \
this was measured, so the figure is other people's work as much as the disk's. \
These readings move by a factor of two with load - 40 to 53 microseconds under \
a build of this project against 19 to 25 at rest, same directory, same disk. \
The number is reported and the classification is withheld, because a contended \
machine must not produce a proposal to move somebody's tree off a disk that was \
never slow",
                f * 100.0
            )),
        );
    }
    if stat_us < 20.0 {
        return ("local", Limit::Unrestricted);
    }
    if stat_us < 150.0 {
        return (
            "slow",
            Limit::Physical(
                "stats cost more than a local disk, cause not established. Three have \
been proposed and all three measured and rejected: the call we make, real-time \
scanning of the path, and the cost of a syscall"
                    .into(),
            ),
        );
    }
    (
        "translated",
        Limit::Imposed(format!(
            "a stat costs {stat_us:.0} us against single digits on a local disk: \
something between this process and the hardware is charging for it, and moving \
the work to a local path lifts it"
        )),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests measure the temporary directory rather than the working
    /// directory, so that running them never writes a probe file into a
    /// checkout.
    fn assessed() -> Description {
        assess_for(&[std::env::temp_dir()])
    }

    #[test]
    fn something_is_always_measured() {
        let d = assessed();
        assert!(!d.resources.is_empty());
        assert!(d.resources.iter().any(|r| r.name == "platform.os"));
    }

    #[test]
    fn description_is_stable_across_calls() {
        // THE TEST THAT KEEPS READINGS OUT OF THE IDENTITY. Two assessments of
        // one machine measure different numbers - a bandwidth, a stat latency -
        // and must still hash alike, or a machine identity moves on its own and
        // the catalogue recognises nothing ever again.
        let first = assessed().canonical();
        let second = assessed().canonical();
        if first != second {
            // A BARE HASH MISMATCH IS NOT A DIAGNOSIS. This failed once for
            // real - a measured row pushed as a fact on the path where its
            // measurement came up empty - and finding that out meant reading
            // the module rather than the failure. The test names the row now.
            let mut moved: Vec<String> = Vec::new();
            let a: Vec<&str> = first.lines().collect();
            let b: Vec<&str> = second.lines().collect();
            for line in &a {
                if !b.contains(line) {
                    moved.push(format!("  only in the first:  {line}"));
                }
            }
            for line in &b {
                if !a.contains(line) {
                    moved.push(format!("  only in the second: {line}"));
                }
            }
            panic!(
                "two assessments of one machine produced two identities, so the \
catalogue would miss on every unit. The rows that moved:\n{}",
                moved.join("\n")
            );
        }
    }

    #[test]
    fn the_filesystem_the_work_happens_on_is_measured() {
        let d = assessed();
        let fs: Vec<&Resource> =
            d.resources.iter().filter(|r| r.name.starts_with("fs.")).collect();
        assert!(!fs.is_empty(), "a machine description with no filesystem in it");
        assert!(
            fs.iter().any(|r| r.name.ends_with(".stat_us")),
            "the cost of a stat is what an include search pays: {fs:?}"
        );
    }

    #[test]
    fn a_reading_contributes_its_class_and_not_its_number() {
        let warm = Description {
            resources: vec![Resource::reading(
                "memory.copy_mb_s",
                "9400",
                ">=8192",
                Limit::Physical("bus".into()),
            )],
        };
        let cool = Description {
            resources: vec![Resource::reading(
                "memory.copy_mb_s",
                "9100",
                ">=8192",
                Limit::Physical("bus".into()),
            )],
        };
        assert_eq!(warm.identity(), cool.identity(), "two readings, one machine");
        // And a machine twice as fast is STILL the same identity, because the
        // objects it produces are the same objects. That is the whole
        // distinction: identity is over outputs, the report is over costs.
        let faster = Description {
            resources: vec![Resource::reading(
                "memory.copy_mb_s",
                "19000",
                ">=16384",
                Limit::Physical("bus".into()),
            )],
        };
        assert_eq!(
            warm.identity(),
            faster.identity(),
            "a cost reading must not move a work identity"
        );
    }

    #[test]
    fn a_reading_taken_on_a_contended_machine_gets_no_verdict() {
        // THE GUARD. A stat at 46 us is `slow` on a quiet machine and means
        // nothing on a contended one, and this module measured both for one
        // directory on one disk within an hour. The number is still reported;
        // the verdict is not.
        let (class, limit) = fs_class(46.0, Some(0.35));
        assert_eq!(class, "unmeasured");
        assert!(matches!(limit, Limit::Unmeasured(_)));
        assert!(limit.note().contains("only 35% of a processor"), "{}", limit.note());

        // AND THE CASE THAT MATTERS MOST: a contended machine must never
        // produce a proposal to move somebody's tree.
        let (class, limit) = fs_class(400.0, Some(0.35));
        assert_eq!(class, "unmeasured");
        assert!(
            !matches!(limit, Limit::Imposed(_)),
            "a contended machine proposed moving a tree off a disk that may be fine"
        );

        // Running nearly all the time, and the thresholds do their original
        // job.
        assert_eq!(fs_class(4.0, Some(0.98)).0, "local");
        assert_eq!(fs_class(46.0, Some(0.98)).0, "slow");
        assert_eq!(fs_class(400.0, Some(0.98)).0, "translated");
        assert!(matches!(fs_class(400.0, Some(0.98)).1, Limit::Imposed(_)));

        // AND NO READING AT ALL IS NOT A REASON TO WITHHOLD. That is the state
        // of every platform where the thread clock cannot be read, and a
        // module that reported nothing there would be useless rather than
        // careful.
        assert_eq!(fs_class(46.0, None).0, "slow");
        assert_eq!(fs_class(400.0, None).0, "translated");
    }

    #[test]
    fn what_share_of_a_processor_the_machine_offers_is_readable() {
        // The guard is worth nothing if the platform will not answer, and the
        // two system-wide idle counters on the machine this was written for
        // both answered zero forever. What is asserted is only that this one
        // answers, and answers something possible.
        //
        // NOT THAT IT ANSWERS A HIGH NUMBER. Thread CPU time is sampled on the
        // scheduler tick, so a thread competing with the rest of this suite
        // can legitimately record nothing at all - and an earlier version of
        // this test demanded otherwise and failed on a busy machine, which is
        // the very thing the guard exists to notice.
        if let Some(f) = processor_availability() {
            assert!(
                (0.0..=1.5).contains(&f),
                "an impossible share of a processor: {f}"
            );
        }
    }

    #[test]
    fn a_translated_filesystem_is_an_imposed_limit() {
        // THIS TEST USED TO HAND-BUILD A `Limit::Imposed` AND ASSERT THAT
        // `tag()` RETURNED "IMPOSED".
        //
        // That is a test of how an enum formats itself. Every probe on this
        // machine could have stopped detecting anything and it would still
        // have passed - and it was the only one of 1783 questions that so much
        // as mentioned an imposed limit, which is how a detector that had
        // never fired came to look tested. It asks the real classifier now, in
        // all four directions that classifier can answer.
        let quiet = Some(0.95);

        // 039's measurement: the hardware answers a stat in a microsecond and
        // a translation layer charges 391 for the same answer. Imposed, and
        // the lift is moving the tree.
        let (class, limit) = fs_class(391.0, quiet);
        assert_eq!(class, "translated");
        assert!(matches!(limit, Limit::Imposed(_)), "{limit:?}");
        assert!(limit.note().contains("moving the work to a local path"));

        // A local disk. Nothing to propose, and proposing something here would
        // send somebody moving a tree off a disk that was never slow.
        let (class, limit) = fs_class(1.0, quiet);
        assert_eq!(class, "local");
        assert!(matches!(limit, Limit::Unrestricted), "{limit:?}");

        // Dearer than a local disk and nowhere near a translation layer. The
        // module says physical because it has measured and rejected three
        // candidate causes, and a verdict it cannot support must not be
        // IMPOSED: an imposed verdict is a proposal somebody acts on.
        let (class, limit) = fs_class(60.0, quiet);
        assert_eq!(class, "slow");
        assert!(matches!(limit, Limit::Physical(_)), "{limit:?}");

        // AND THE WITHHOLDING, which is what keeps the other three honest. The
        // same 391 microseconds, measured while the machine would give a busy
        // thread half a processor, is not evidence about a disk.
        let (class, limit) = fs_class(391.0, Some(0.5));
        assert_eq!(class, "unmeasured");
        assert!(matches!(limit, Limit::Unmeasured(_)), "{limit:?}");
    }

    #[test]
    fn lifting_a_cap_changes_the_description() {
        // THIS TEST USED TO BUILD BOTH DESCRIPTIONS BY HAND, so what it
        // actually proved is that two different strings hash differently. The
        // property worth holding is that the VERDICT is part of the canonical
        // form - the same silicon with a cap lifted is not the same machine -
        // and that is a claim about the real description this machine
        // produces, so it is checked against that.
        let real = assessed();
        let canonical = real.canonical();

        // Every fact's verdict tag is in the stream. A canonical form that
        // carried the values and dropped the tags would recognise a capped
        // machine and a freed one as the same shelf, and every figure measured
        // on one would answer for the other.
        let facts: Vec<&Resource> = real.resources.iter().filter(|r| r.is_fact()).collect();
        assert!(!facts.is_empty(), "a description with no facts in it");
        for f in &facts {
            let row = format!("{}\t{}\t{}", f.name, f.canonical_value(), f.limit.tag());
            assert!(
                canonical.contains(&row),
                "{} is a fact and its row is not in the canonical form as `{row}`",
                f.name
            );
        }

        // And flipping one verdict, with every value left exactly as it was,
        // moves the identity. That is the claim in one assertion.
        let mut lifted = Description { resources: real.resources.clone() };
        let flip = lifted
            .resources
            .iter_mut()
            .find(|r| r.is_fact())
            .expect("a fact to flip");
        let before = flip.limit.tag();
        flip.limit = match &flip.limit {
            Limit::Unrestricted => Limit::Imposed("a cap, for this test".into()),
            _ => Limit::Unrestricted,
        };
        let after = lifted
            .resources
            .iter()
            .find(|r| r.is_fact())
            .expect("the same fact")
            .limit
            .tag();
        assert_ne!(before, after, "the flip did not change the verdict");
        assert_ne!(
            real.identity(),
            lifted.identity(),
            "the verdict is not in the identity, so a machine with a cap lifted would be \
recognised as the machine that still had it"
        );
    }

    // ------------------------------------------------------ the gap register

    #[test]
    fn every_gap_in_the_register_is_still_open() {
        // A GAP THAT HAS CLOSED MUST NOT STAY ON THE LIST. This is the half of
        // the register that catches the record going stale: if a row declared
        // unreadable starts reading, the finding is that the machine or the
        // module changed, and the entry has to go. `accelerator.inference`
        // already did this once by hand - a test asserted Unmeasured, something
        // learned to enumerate a unit, and the assertion had to be widened.
        let d = assessed();
        let named = |n: &str| d.resources.iter().find(|r| r.name == n);
        for gap in GAPS {
            assert!(!gap.missing.is_empty(), "a gap with nothing missing");
            // AN ENTRY ABOUT ANOTHER PLATFORM IS NOT AN ENTRY ABOUT THIS ONE.
            // `power.policy_agent` reads `unrestricted` in the distro because
            // no agent is enforcing anything there, and claiming the gap would
            // be claiming a fact about a machine that does not have it.
            if !gap.only_on.is_empty() && !gap.only_on.contains(&std::env::consts::OS) {
                continue;
            }
            assert!(
                !gap.routes.is_empty(),
                "a gap with no route out of it: {}",
                gap.missing
            );
            match (&gap.state, gap.row) {
                (State::Unreadable, Some(row)) => {
                    let r = named(row).unwrap_or_else(|| {
                        panic!("the register names `{row}`, which this module does not report")
                    });
                    assert_eq!(
                        r.limit.tag(),
                        "unmeasured",
                        "`{row}` reads `{}` now, so this gap has closed and the register \
must say so rather than keep claiming it: {}",
                        r.limit.tag(),
                        gap.missing
                    );
                }
                (State::NoRow, None) => {}
                (State::Unexplained, Some(row)) => {
                    // The row carries a directory in its name, so it is matched
                    // by shape. What has to hold is that something is still
                    // there to be explained.
                    assert!(
                        d.resources.iter().any(|r| r.name.contains(row)
                            || (r.name.starts_with("fs.") && r.name.ends_with(".stat_us"))),
                        "the register explains `{row}`, which no row resembles"
                    );
                }
                (State::Unexecuted { proof }, None) => {
                    assert!(!proof.is_empty(), "an unproven path with no test naming it");
                }
                (state, row) => panic!("this state and row do not belong together: {state:?} {row:?}"),
            }
        }
    }

    #[test]
    fn every_gap_names_every_route_out_and_whose_hands_each_one_is_in() {
        // THE HALF THE REGISTER WAS NOT RECORDING, AND THE REASON IT MATTERS.
        //
        // `closes_when` was one sentence, so it held one route and said nothing
        // about who could take it. One sentence per gap is the narrow reading of
        // a limit: a cap can sit at a fuse, a firmware table, a driver, a kernel
        // policy, a runtime's dispatch or a licence, and the route somebody
        // thought of first is not the only one there is.
        //
        // What this demands is not that a gap be closeable - most of them are
        // not, by anyone here. It is that every route FOUND is written down with
        // its owner, including the routes nobody here will walk, because the
        // owner is what a reader acts on. A register that lists only the routes
        // its author was willing to take is an edited register and nothing in it
        // says so.
        for gap in GAPS {
            let what = gap.row.unwrap_or(gap.missing);
            assert!(!gap.routes.is_empty(), "`{what}` names no route out");
            for route in gap.routes {
                assert!(
                    !route.how.is_empty(),
                    "`{what}` has a route with no description"
                );
                assert!(
                    !route.who.label().is_empty(),
                    "`{what}` has a route in nobody's hands"
                );
            }
        }

        // AND THE REPORT HAS TO SHOW THEM. The register existed for a while
        // with the report printing not one word of it, which is the same defect
        // as the prose it replaced: a finding nobody is shown was not reported.
        let text = assessed().report();
        assert!(
            text.contains("not measured"),
            "the report does not say what it did not measure"
        );
        for gap in GAPS {
            if let Some(row) = gap.row {
                assert!(text.contains(row), "the report never mentions the gap on `{row}`");
            }
        }
        for who in [Who::CodeHere, Who::APart, Who::Firmware, Who::Vendor, Who::Platform] {
            if GAPS.iter().any(|g| g.routes.iter().any(|r| r.who == who)) {
                assert!(
                    text.contains(who.label()),
                    "a route is owned by `{}` and the report does not print the owner",
                    who.label()
                );
            }
        }
    }

    #[test]
    fn a_panel_at_its_own_ceiling_is_the_parts_limit_and_not_the_machines() {
        // THE ROW THAT USED TO SOUND FINISHED. A pixel grid is not a policy, so
        // a panel at its own ceiling is `physical` and the verdict stays - but
        // the glass is the ceiling of the part THAT IS FITTED, and a panel is a
        // component somebody chose. The old note ended the subject; the module
        // then reported a limit, respected it, and recorded no route, which is
        // how a product decision gets filed as a property of silicon.
        //
        // So the verdict is unchanged and two things are now demanded of it:
        // the note must not claim the machine's ceiling, and the register must
        // carry the open half with somewhere to go.
        let row = display_row(Some("1366x768@60"), Some(1366 * 768));
        assert_eq!(row.limit.tag(), "physical");
        assert_eq!(row.canonical_value(), "at-panel-ceiling");
        let note = row.limit.note();
        assert!(
            note.contains("FITTED PART'S CEILING AND NOT THE MACHINE'S"),
            "the note reads as though the glass settled it: {note}"
        );

        let gap = GAPS
            .iter()
            .find(|g| g.row == Some("display.mode"))
            .expect("the panel's open half is not in the register");
        assert!(
            gap.routes.iter().any(|r| r.who == Who::APart),
            "the register knows of no part that would lift it"
        );
    }

    #[test]
    fn the_port_above_the_storage_device_is_named() {
        // A QUESTION WITH NO PART NUMBER IN IT CANNOT BE TAKEN ANYWHERE.
        //
        // `storage.link` has recorded a gen 4 drive on a gen 3 link since v3,
        // and could not say whether the port is gen 3 in silicon or held there.
        // The port's own link properties come back empty here - measured - so
        // the operating system will not answer it. It does name itself, and the
        // remaining route is its documentation, which needs the part.
        let rows = links_rows(
            Some("a drive"),
            Some("NVMe"),
            Some("Intel(R) PCI Express Root Port #5 - A0BC"),
            Some(3),
            Some(4),
            Some(4),
            Some(4),
        );
        let port = rows
            .iter()
            .find(|r| r.name == "storage.port")
            .expect("no row names the port");
        assert_eq!(port.value, "Intel(R) PCI Express Root Port #5 - A0BC");
        let link = rows.iter().find(|r| r.name == "storage.link").unwrap();
        assert!(
            link.limit.note().contains("storage.port"),
            "the link row raises a question and points nowhere: {}",
            link.limit.note()
        );
        // Still not a proposal: naming the port establishes nothing about whose
        // decision the generation was.
        let d = Description { resources: rows };
        assert!(d.imposed().is_empty() && d.misdeclared().is_empty());
    }

    #[test]
    fn every_unmeasured_row_is_declared_in_the_register() {
        // THE DIRECTION THAT MAKES THE REGISTER COMPLETE RATHER THAN
        // DECORATIVE. The test above only checks what is on the list. This one
        // checks the other way: a probe that cannot read, with no entry in the
        // register and no place in `WITHHELD`, fails here.
        //
        // Without it the register is a comment that happens to compile. A new
        // probe could be added tomorrow, report `?` on every machine, and
        // nothing would ask why - which is how every gap in this module came to
        // live in prose in the first place.
        let d = assessed();
        let declared: Vec<&str> = GAPS
            .iter()
            .filter(|g| g.state == State::Unreadable)
            .filter_map(|g| g.row)
            .collect();

        let mut undeclared = Vec::new();
        for r in &d.resources {
            if r.limit.tag() != "unmeasured" {
                continue;
            }
            if declared.contains(&r.name.as_str()) || withheld_or_path_row(&r.name) {
                continue;
            }
            // A ROW THE HOST HAS NO PART FOR IS THE HOST, NOT A GAP. Ten of
            // these came out of the first run in the distro, every one of them
            // reading on the Windows host beside it.
            if absent_on_this_host(&r.name) {
                continue;
            }
            undeclared.push(format!("{} - {}", r.name, r.limit.note()));
        }
        assert!(
            undeclared.is_empty(),
            "these rows cannot be read and the register does not account for them. \
Declare the gap, name the row in WITHHELD, or - if this host simply has no such \
part - name it in ABSENT with the platforms it must still read on:\n  {}",
            undeclared.join("\n  ")
        );
    }

    #[test]
    fn the_register_has_no_duplicates_and_no_dead_entries() {
        // ABSENT IS A REGISTER TOO, so it gets the same treatment: no entry
        // without a reason, no entry naming a row this module never reports,
        // and no entry that is accepted everywhere - one with no platform at
        // all would silently excuse the row on the machine where the part is
        // really fitted.
        let all = assessed();
        for a in ABSENT {
            assert!(!a.because.is_empty(), "{} is absent for no stated reason", a.row);
            // THE ASSERTION THAT KEEPS THIS LIST FROM EXCUSING A REGRESSION,
            // and it is directional on purpose.
            //
            // Two earlier versions were wrong in the same way: they demanded
            // that every entry name a row this module reports, and that every
            // entry read on some platform. Both failed on Windows, because
            // `cpu.max_freq_khz` is cpufreq's own row name and `gpu` exists
            // only when nothing was enumerated - neither is emitted on a
            // machine with the part. A list of rows is not portable just
            // because the questions are.
            //
            // So what is asserted is the thing worth asserting: where an entry
            // says the row reads on the platform we are standing on, it must
            // really read. A Windows regression that made the graphics unit or
            // the storage device stop being enumerated still fails here.
            if a.must_read_on.contains(&std::env::consts::OS) {
                let r = all
                    .resources
                    .iter()
                    .find(|r| r.name == a.row)
                    .unwrap_or_else(|| {
                        panic!(
                            "ABSENT says `{}` reads on {}, and this module does not \
report that row here at all",
                            a.row,
                            std::env::consts::OS
                        )
                    });
                assert_ne!(
                    r.limit.tag(),
                    "unmeasured",
                    "ABSENT says `{}` reads on {} and it does not. Either the part \
stopped being enumerated - which is a regression this entry would otherwise excuse - \
or the entry is wrong",
                    a.row,
                    std::env::consts::OS
                );
            }
        }
        let mut rows: Vec<&str> = ABSENT.iter().map(|a| a.row).collect();
        rows.sort();
        let before = rows.len();
        rows.dedup();
        assert_eq!(before, rows.len(), "a row is in ABSENT twice");

        // A register with the same row twice says different things about it in
        // two places, which is the prose problem with extra steps.
        let mut rows: Vec<&str> = GAPS.iter().filter_map(|g| g.row).collect();
        let before = rows.len();
        rows.sort_unstable();
        rows.dedup();
        assert_eq!(before, rows.len(), "the register names a row twice");

        // And every name in WITHHELD has to be a row this module reports, or it
        // is excusing something that does not exist - which would hide a real
        // undeclared row the day a name changes.
        let d = assessed();
        for name in WITHHELD {
            assert!(
                d.resources.iter().any(|r| &r.name == name),
                "WITHHELD names `{name}`, which this module does not report"
            );
        }
    }

    #[test]
    fn unmeasured_is_recorded_not_omitted() {
        let d = assessed();
        let acc = d
            .resources
            .iter()
            .find(|r| r.name == "accelerator.inference")
            .expect("accelerator row must exist even when unmeasurable");
        // WIDENED WHEN THE ENUMERATION LANDED. This asserted Unmeasured back
        // when nothing could enumerate an inference unit at all. Now something
        // can, and a machine that enumerates a unit it cannot reach reports
        // IMPOSED - which is the finding rather than a regression. What has to
        // hold is that the row is present and carries a reason.
        assert!(matches!(acc.limit, Limit::Unmeasured(_) | Limit::Imposed(_)));
        assert!(!acc.limit.note().is_empty(), "a verdict with no reasoning");
    }

    #[test]
    fn the_module_never_lifts_anything() {
        // THIS TEST USED TO BE `let _proposals = d.imposed();` AND NOTHING
        // ELSE. It asserted nothing whatever and could not fail, which is the
        // worst shape a test has: it answers "is this checked" with yes.
        //
        // The claim it is named after is that this module measures, classifies
        // and reports and never writes to the machine it is describing. That
        // claim lives in the source, so the source is where it is checked.
        let whole = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assessments.rs"),
        )
        .expect("this module's own source is readable");

        // THE PRODUCTION HALF ONLY, and the first version of this failed
        // because of it: the names below are written out in this very test, in
        // this very file, so a scan of the whole thing finds every one of them
        // and the test fails on its own evidence. Split at the test module.
        let cut = whole
            .find("#[cfg(test)]")
            .expect("this file has a test module and the split depends on it");
        let src = &whole[..cut];

        // Every entry point this crate uses to change a machine's own
        // settings. All of them are in `crate::access`, deliberately, because
        // that module lifts and this one does not.
        for writer in [
            "SetProcessAffinityMask",
            "SetPriorityClass",
            "SetProcessInformation",
            "SetInformationJobObject",
            "AssignProcessToJobObject",
            "sched_setaffinity",
            "setpriority(",
        ] {
            assert!(
                !src.contains(writer),
                "src/assessments.rs names `{writer}`, so this module can now change the \
machine it is supposed to be describing. Lifting belongs in crate::access, which says \
so in its own header and is gated by tools/freed.sh"
            );
        }

        // And a proposal really is only a proposal: an imposed row comes back
        // for a reader to act on, and nothing in here acts on it.
        let d = Description {
            resources: vec![Resource::reading(
                "fs./mnt/c.stat_us",
                "391",
                "translated",
                fs_class(391.0, Some(0.95)).1,
            )],
        };
        assert_eq!(d.imposed().len(), 1);
        assert!(d.misdeclared().is_empty());
    }

    #[test]
    fn the_clock_printed_on_the_part_is_read_out_of_its_name() {
        // The real string out of the registry on the machine this was written
        // for, and the reason the 1690 was catchable at all.
        assert_eq!(
            mhz_in_model_name("11th Gen Intel(R) Core(TM) i7-1165G7 @ 2.80GHz"),
            Some(2800)
        );
        assert_eq!(mhz_in_model_name("Intel(R) Xeon(R) CPU @ 900MHz"), Some(900));
        // Most parts carry no clock at all, and a missing cross-check is not a
        // finding. It must not become one.
        assert_eq!(mhz_in_model_name("AMD Ryzen 7 5800X 8-Core Processor"), None);
        assert_eq!(mhz_in_model_name("Apple M2"), None);
        assert_eq!(mhz_in_model_name("Some CPU @ fast"), None);
    }

    #[test]
    fn the_reason_cites_a_measurement_when_there_is_one_and_claims_none_when_there_is_not() {
        // With no counter to read, two declarations disagreeing is all there
        // is, and the note must not imply more.
        let bare = misdeclared_note(1690, 2800, None, None);
        assert!(bare.contains("1690"), "{bare}");
        assert!(bare.contains("40% low"), "{bare}");
        assert!(!bare.contains("Measured"), "nothing was measured here: {bare}");

        // With one, the direction is settled: the cores run above the figure
        // the platform calls a maximum, so the low number is the wrong one.
        let measured = misdeclared_note(1690, 2800, Some(141), Some(1690));
        assert!(measured.contains("141%"), "{measured}");
        assert!(measured.contains("run above the figure"), "{measured}");
        assert!(measured.contains("reports 1690 MHz"), "{measured}");
        // AND IT STILL REFUSES TO NAME AN ABSOLUTE CLOCK. 141% of 1690 is
        // 2383, and printing that would be inventing a measurement out of two
        // numbers we do not trust.
        assert!(!measured.contains("2383"), "a derived clock is not a measured one");
        assert!(measured.contains("absolute clock is not"), "{measured}");

        // A counter that agrees with the declaration proves nothing either
        // way, so it is not cited.
        let quiet = misdeclared_note(1690, 2800, Some(99), Some(1670));
        assert!(!quiet.contains("Measured"), "{quiet}");
    }

    #[test]
    fn a_declaration_below_the_part_is_misdeclared_and_not_imposed() {
        // THE DISTINCTION THIS WHOLE VARIANT EXISTS FOR. schedule.rs reads
        // imposed() to decide what to do about a held-back machine. A wrong
        // number is not something to lift - it is something to disbelieve -
        // and if it leaked into imposed() the scheduler would act on a figure.
        let d = Description {
            resources: vec![Resource::fact(
                "cpu.max_freq_mhz",
                "1690 declared, 2800 printed on the part",
                Limit::Misdeclared("40% low".into()),
            )],
        };
        assert_eq!(d.misdeclared().len(), 1);
        assert!(
            d.imposed().is_empty(),
            "a misdeclaration must never arrive as a proposal to lift something"
        );
        assert!(d.report().contains("MISDECLARED"));
        assert!(d.report().contains("not to be believed"));
    }

    #[test]
    fn correcting_a_declaration_changes_the_description() {
        // The same silicon, honestly described, is a different machine from
        // the same silicon described by a number nobody checked - because
        // every cost model above was built against the wrong one.
        let lying = Description {
            resources: vec![Resource::fact(
                "cpu.max_freq_mhz",
                "1690 declared, 2800 printed on the part",
                Limit::Misdeclared("40% low".into()),
            )],
        };
        let honest = Description {
            resources: vec![Resource::fact(
                "cpu.max_freq_mhz",
                "2800",
                Limit::Unrestricted,
            )],
        };
        assert_ne!(lying.identity(), honest.identity());
    }

    #[test]
    fn a_pixel_count_comes_out_of_a_mode_string() {
        assert_eq!(pixels_in_mode("1366x768@60"), Some(1366 * 768));
        assert_eq!(pixels_in_mode("3840x2160"), Some(3840 * 2160));
        assert_eq!(pixels_in_mode("nonsense"), None);
    }

    #[test]
    fn a_link_below_its_devices_capability_records_the_gap_and_withholds_the_cause() {
        // Honest-state test. The gap is measured; whether the port is slow in
        // silicon or held slow by firmware decides physical vs imposed and
        // the operating system cannot say which. A guess here would put a
        // proposal in front of somebody with no lever to pull.
        let half = Resource::reading(
            "storage.link",
            "gen3 x4 of gen4 x4",
            "below-capability",
            Limit::Unmeasured("the cause is not readable from the operating system".into()),
        );
        assert_eq!(half.limit.tag(), "unmeasured");
        assert_eq!(half.canonical_value(), "below-capability");
        let d = Description { resources: vec![half] };
        assert!(
            d.imposed().is_empty() && d.misdeclared().is_empty(),
            "a gap with an unestablished cause is neither a proposal nor a lie"
        );
    }

    #[test]
    fn the_graphics_unit_is_either_measured_or_says_why_not() {
        // THE ROW THAT KEEPS AN INVENTORY FROM PASSING ITSELF OFF AS A
        // MEASUREMENT. It asserted `Unmeasured` for as long as that was the
        // truth - there was no dispatch path in this tool. There is one now,
        // so the two honest outcomes are a unit that ran work, or a sentence
        // saying why none could be run. What is NOT allowed is a verdict with
        // no reasoning behind it, on either path.
        let d = assessed();
        let compute = d
            .resources
            .iter()
            .find(|r| r.name == "gpu.compute")
            .expect("a graphics row must exist on every platform");
        assert!(!compute.limit.note().is_empty(), "a verdict with no reasoning");
        // AND IT IS A READING, NOT A FACT. A dispatch a busy machine may
        // refuse must not be able to move a machine identity; this assertion
        // is the one that failed when it was a fact.
        assert!(
            !compute.is_fact(),
            "a graphics dispatch that a loaded machine can refuse must not be in \
the canonical form"
        );
        match &compute.limit {
            Limit::Unmeasured(_) => {
                assert_eq!(compute.value, "?", "an unmeasured unit must not carry a figure");
            }
            Limit::Physical(_) => {
                // Work ran, so there must be a rate beside it - and that rate
                // must be a reading, because a throughput is a cost and the
                // same kernel on a faster unit produces the same floats.
                let rate = d
                    .resources
                    .iter()
                    .find(|r| r.name == "gpu.fma_flops_per_s")
                    .expect("a measured unit must report what it managed");
                assert!(
                    !rate.is_fact(),
                    "a graphics throughput must not move a work identity"
                );
                assert!(!rate.limit.note().is_empty());
            }
            other => panic!(
                "a graphics unit is measured or it is not; nothing else is honest: {}",
                other.tag()
            ),
        }
    }

    #[test]
    fn a_graphics_rate_from_a_loop_that_was_folded_away_gets_no_verdict() {
        // THE GUARD, AND THE REASON THE KERNEL IS RUN AT TWO LENGTHS AT ALL.
        // An arithmetic benchmark's characteristic failure is that the device
        // compiler deletes the arithmetic, and what it then reports is not a
        // slightly optimistic number - it is an enormous one for work that
        // never happened. A ratio near zero means exactly that.
        let folded = gpu_sample(0.01);
        let (class, limit) = gpu_rate_class(&folded);
        assert_eq!(class, "unmeasured");
        assert!(matches!(limit, Limit::Unmeasured(_)), "a wrong test has no verdict");
        assert!(limit.note().contains("folded away"), "{}", limit.note());

        // And where the work was done, the rate is classified - but as
        // PHYSICAL and never as unrestricted, because calling it unrestricted
        // would claim the part is at its peak and no peak was measured.
        let real = gpu_sample(1.0);
        let (class, limit) = gpu_rate_class(&real);
        assert_eq!(class, bucket_2x(real.flops));
        assert!(matches!(limit, Limit::Physical(_)));
        assert!(
            limit.note().contains("NO VERDICT IS DRAWN"),
            "the derived per-unit figure must refuse to become a percentage: {}",
            limit.note()
        );
        // The measured figure is cited, and the two declarations it is set
        // against are named as declarations.
        assert!(limit.note().contains("measured by dispatch"), "{}", limit.note());
        assert!(limit.note().contains("declared compute unit"), "{}", limit.note());
    }

    #[test]
    fn a_failed_control_names_the_edge_it_failed_on() {
        // WHAT THIS PINS, AND WHY IT IS NOT A WORDING QUIBBLE. All three sites
        // that report a failed two-length control said the same thing - the
        // arithmetic was FOLDED AWAY - whichever edge fired. That is the
        // diagnosis for one edge. An optimiser that deleted the loop makes the
        // extra work free, so a failing ratio below one is that; it cannot
        // make the extra work cost MORE than proportionally, so a ratio above
        // one is the machine changing between the two runs. Somebody told
        // their optimiser ate a loop when the truth is a busy machine goes and
        // reads disassembly instead of running it again on a quiet box.
        //
        // BOTH EDGES ARE REAL ON ONE MACHINE, which is what makes this worth a
        // test: `cpu.fp32_flops_per_s` failed at 31% on one assessment of this
        // part and at 219% on another.
        assert!(control_failure(0.31).contains("folded away"));
        assert!(!control_failure(0.31).contains("MORE than"));
        assert!(control_failure(2.19).contains("MORE than proportionally"));
        assert!(
            !control_failure(2.19).contains("folded away"),
            "a ratio above the band is not an optimiser deleting work: {}",
            control_failure(2.19)
        );

        // AND THE REFUSAL ITSELF WAS NEVER WRONG, only its explanation - so
        // both edges still get no verdict, checked through a real row rather
        // than through the helper alone.
        for ratio in [0.01, 0.31, 2.19, 4.0] {
            let (class, limit) = gpu_rate_class(&gpu_sample(ratio));
            assert_eq!(class, "unmeasured", "ratio {ratio} was given a verdict");
            assert!(matches!(limit, Limit::Unmeasured(_)));
            assert!(
                limit.note().contains(control_failure(ratio)),
                "the row must carry the diagnosis for the edge that fired: {}",
                limit.note()
            );
        }
    }

    #[test]
    fn a_probe_that_ran_and_failed_does_not_deny_the_instruction() {
        // THE DEFECT THIS PINS WAS NOT A WRONG NUMBER, IT WAS A WRONG
        // CAPABILITY. Every way of having no processor rate arrived as one
        // `None`, so the row printed the only sentence there was - this build
        // has no fused-multiply-add path for this architecture - including on
        // the run where the part advertises AVX-512, both loops ran, and all
        // that was missing was a difference between their times.
        //
        // IT COULD NOT BE CAUGHT ON A MACHINE, which is why the row is built
        // by a pure function over the cause: the only cause reproducible here
        // is the one whose sentence was correct.
        let ran = fp32_unmeasured(&NoFmaRate::Failed(FMA_NO_INTERVAL));
        let never = fp32_unmeasured(&NoFmaRate::Unlooked(NO_FMA_ARCH));

        assert_eq!(ran.name, "cpu.fp32_flops_per_s");
        assert_eq!(ran.value, "?");
        assert_eq!(ran.class.as_deref(), Some("unmeasured"));

        // The row must not claim an absent capability, and must say so.
        assert!(
            !ran.limit.note().contains("no fused-multiply-add path"),
            "a probe that ran denied the part has the instruction: {}",
            ran.limit.note()
        );
        assert!(ran.limit.note().contains("NOT THE PART LACKING THE INSTRUCTION"));
        assert!(ran.limit.note().contains("nothing measured here distinguishes"));

        // AND IT MUST NOT BORROW THE WORDING FOR A ROW NOBODY LOOKED AT.
        // `unlooked` explains a row that is present and unanswered because no
        // probe ran. Something did run here.
        assert!(!ran.limit.note().contains("a probe that fails"));
        assert!(never.limit.note().contains("a probe that fails"));
        assert_ne!(ran.limit.note(), never.limit.note());

        // Both still refuse, which was never the part in question.
        assert_eq!(ran.limit.tag(), "unmeasured");
        assert_eq!(never.limit.tag(), "unmeasured");

        // And whatever this machine does, the row it produces carries a cause.
        match fma_rate() {
            Ok((rate, ratio)) => {
                assert!(rate > 0.0, "a rate was returned that is not a rate: {rate}");
                assert!(ratio > 0.0 && ratio.is_finite(), "control ratio {ratio}");
            }
            Err(why) => {
                let row = fp32_unmeasured(&why);
                assert!(!row.limit.note().is_empty());
                if matches!(why, NoFmaRate::Failed(_)) {
                    assert!(!row.limit.note().contains("no fused-multiply-add path"));
                }
            }
        }
    }

    /// THE WITNESS MUST BE THE SAME SHAPE AS THE MEASUREMENT, AND THE FIRST
    /// VERSION OF IT WAS NOT.
    ///
    /// The gate was built on [`processor_availability`], which runs ONE thread
    /// for 200 ms and reports what share of a processor it got. That is the
    /// right instrument for the filesystem rows, whose work is one thread
    /// calling stat. It is the wrong one for this row, which runs eight.
    ///
    /// MEASURED, under this project's own release test suite as a real
    /// eight-core load:
    ///
    /// | run | single-thread witness | rate published |
    /// |---|---|---|
    /// | quiet | 102% | 279.6 GFLOP/s |
    /// | quiet | 102% | 363.8 |
    /// | loaded | **86%** | 337.3 |
    /// | loaded | **94%** | **200.5 as `Physical`** |
    ///
    /// With the all-core witness, the same two conditions read 86-93% quiet and
    /// 75-90% loaded, and the loaded run at 75% is refused.
    ///
    /// A single thread on an eight-processor machine keeps most of a processor
    /// even while the other seven are taken, so the witness barely moved - 94%
    /// on the run that published a rate **half** the 406.6 this part gives on a
    /// quiet machine. The gate did not fire on the exact case it was built for.
    ///
    /// So the witness runs as many threads as the measurement does, from one
    /// source of truth for that count, and this test is what pins them
    /// together.
    #[test]
    fn the_contention_witness_runs_as_many_threads_as_the_row_it_guards() {
        // One source for the count, so the two cannot drift - the same defect
        // this module has now fixed three times over for the window, the
        // warm-up and the repetition count.
        assert!(fma_threads() >= 1);
        assert_eq!(fma_threads(), measurement_threads());

        // The mean is the share the measurement AS A WHOLE got, which is what
        // depresses the rate. Pure, so the policy is testable without a
        // machine that is busy.
        assert_eq!(mean_share(&[1.0, 1.0, 1.0, 1.0]), Some(1.0));
        assert_eq!(mean_share(&[0.5, 0.5]), Some(0.5));
        // Eight threads where half the machine is somebody else's.
        let half = mean_share(&[0.5; 8]).expect("eight shares average");
        assert!((half - 0.5).abs() < 1e-9, "{half}");
        // No thread reported, so there is no witness - not a verdict of zero.
        assert_eq!(mean_share(&[]), None);
    }

    /// A CROWDED MACHINE MUST NOT PUBLISH AN ARITHMETIC RATE, AND THE
    /// TWO-LENGTH CONTROL CANNOT TELL THAT IT IS CROWDED.
    ///
    /// MEASURED, and the measurement is why this exists. Five assessments on
    /// 180-second gaps, during two of which another program on this machine was
    /// restarting an 8.8 GB engine - established by asking it, not inferred:
    ///
    /// | run | rate | control | `memory.latency_ns` |
    /// |---|---|---|---|
    /// | 1 | 358.2 GFLOP/s | 108% | 55.8 ns |
    /// | 2 | **272.2** | **105%** | **116.5** |
    /// | 3 | 359.2 | 107% | 73.7 |
    /// | 4 | **376.4** | **77%** | 93.8 |
    /// | 5 | 406.6 | 105% | 23.0 |
    ///
    /// Runs 2 and 4 are the crowded ones and the control passed on both. It had
    /// to: a folded loop or a clock transition distorts the DIFFERENCE between
    /// the two timed windows, which is the only thing that control measures,
    /// while another process taking the memory system distorts BOTH windows
    /// about equally - so the ratio stays near 1.0 and the guard sees nothing
    /// wrong. Run 2 published a rate 24% below its neighbours as `Physical`.
    ///
    /// Two different failures, two different witnesses, and this test is what
    /// holds them apart.
    #[test]
    fn a_crowded_machine_refuses_a_rate_the_two_length_control_would_accept() {
        let quiet = Crowding { before: Some(0.97), after: Some(0.95) };
        assert!(quiet.refuses().is_none(), "a quiet machine must publish");

        // THE CASE THE CONTROL CANNOT SEE: the load arrived partway through, so
        // both windows were crowded about equally and their ratio is fine.
        let crowded = Crowding { before: Some(0.96), after: Some(0.42) };
        assert_eq!(crowded.refuses(), Some(0.42), "the worse of the two decides");

        // A PROBE THAT COULD NOT READ IS A MISSING WITNESS, NOT A CROWD. The
        // thread clock is unavailable on some platforms and this row must not
        // refuse itself everywhere one of them runs.
        let blind = Crowding { before: None, after: None };
        assert!(blind.refuses().is_none(), "no witness is not an accusation");
        // One end present is still a witness.
        assert_eq!(
            Crowding { before: Some(0.30), after: None }.refuses(),
            Some(0.30)
        );
    }

    /// THE TWO REFUSALS MUST NOT SHARE A SENTENCE, which is the defect this
    /// module has already made twice - once when all three two-length sites
    /// said a loop had been folded away whichever edge fired, and once when
    /// three causes of having no rate at all shared one sentence that denied
    /// the part has the instruction.
    #[test]
    fn being_crowded_and_failing_the_control_are_different_sentences() {
        let crowd = crowded_note(0.42, 272.2e9);
        let control = control_failure(1.39);

        assert_eq!(crowd.tag(), "unmeasured");
        // The figure travels with the refusal, because a reader has to know how
        // crowded is crowded.
        assert!(crowd.note().contains("42%"), "{}", crowd.note());
        // It must not borrow the control's diagnosis.
        assert!(!crowd.note().contains("folded"), "{}", crowd.note());
        assert!(!crowd.note().contains("doubling the loop"), "{}", crowd.note());
        // Nor accuse the silicon or the optimiser of anything.
        assert!(crowd.note().contains("other"), "{}", crowd.note());
        assert_ne!(crowd.note().to_string(), control.to_string());
    }

    /// The threshold is a judgment, and it is stated as one rather than
    /// implied - the same shape `fs_class` uses for its own 0.7 line.
    #[test]
    fn the_crowding_threshold_is_stated_and_sits_above_the_filesystem_rows() {
        // The filesystem rows withhold a CLASSIFICATION below 0.7. An
        // arithmetic rate is a number somebody divides by another number, so it
        // is held to a stricter line than a classification is.
        assert!(
            CROWDED_BELOW > 0.7,
            "an arithmetic rate must not be laxer than a stat's classification"
        );
        assert!(CROWDED_BELOW <= 0.9, "a line this high refuses ordinary machines");
    }

    /// THE ARITHMETIC OF THE RATE, WHICH THE OTHER UNIT HAS TESTED AND THIS
    /// ONE DID NOT.
    ///
    /// `crate::gpu::rate_from_pair` is a pure function with two tests on it.
    /// This side computed the same quantity inline, where neither the
    /// subtraction nor either of its two failure modes could be reached without
    /// a machine exhibiting them - and one of those failure modes is the guard
    /// that stops a collapsed difference publishing an enormous rate.
    #[test]
    fn a_processor_rate_comes_from_the_difference_between_two_windows() {
        // 8 threads, 1000 iterations, 64 lanes, 2 flops: the doubled window
        // took twice as long, so the difference is exactly one window's
        // arithmetic over one window's time, and every fixed cost both paid
        // has cancelled.
        let (rate, ratio) = fma_rate_from(0.010, 0.020, 8, 1_000)
            .expect("two different windows must produce a rate");
        assert!((rate - 8.0 * 1_000.0 * 64.0 * 2.0 / 0.010).abs() < 1.0, "{rate}");
        assert!((ratio - 1.0).abs() < 1e-9, "{ratio}");
    }

    /// THE CONTROL, AS A UNIT TEST. The same pair `crate::gpu` pins, and the
    /// reason this one matters more: the rate is the work divided by the
    /// DIFFERENCE, so a difference that collapses sends the quotient to the
    /// moon. ASSESSMENTS.md records what that looked like - a control of 18%
    /// would have printed 1358 GFLOP/s for this part.
    #[test]
    fn two_windows_of_the_same_length_produce_no_processor_rate() {
        assert_eq!(
            fma_rate_from(0.010, 0.010, 8, 1_000),
            Err(NoFmaRate::Failed(FMA_NO_INTERVAL))
        );
        // A doubled window that somehow came back shorter is the same nonsense,
        // not a negative rate.
        assert_eq!(
            fma_rate_from(0.020, 0.010, 8, 1_000),
            Err(NoFmaRate::Failed(FMA_NO_INTERVAL))
        );
        // And no baseline is its own cause, because there is nothing to
        // measure the difference against.
        assert_eq!(
            fma_rate_from(0.0, 0.010, 8, 1_000),
            Err(NoFmaRate::Failed(FMA_NO_BASELINE))
        );
    }

    // ------------------------------- the two units, timed the same way

    /// THE WINDOW AND THE WARM-UP ARE ONE CONVENTION, NOT TWO.
    ///
    /// `crate::gpu` warms its device to its working clock before the opening
    /// reading and times a calibrated window of
    /// `crate::gpu::ARITHMETIC_WINDOW_S`. It says why in its own comment: a
    /// unit at rest sits in a low power state and ramps up when work arrives,
    /// so a cold opening reading and a hot closing one are not readings of the
    /// same device.
    ///
    /// `fma_rate` had neither. It timed two uncalibrated loops of about three
    /// milliseconds each, from whatever clock the cores happened to be at, and
    /// the row it produces is divided into the graphics unit's and published as
    /// what offloading buys.
    ///
    /// MEASURED, over five sequential assessments of one unchanging part:
    /// the graphics rate moved by 1.09x and the processor rate by **2.33x**
    /// (169.7 to 394.8 GFLOP/s), and the ratio between them tracked the
    /// processor's own control ratio at r = 0.954 - a control of 79% gave
    /// 3.23x and one of 139% gave 5.18x. The span in ASSESSMENTS.md, "between
    /// about four and six times the cores", is that scatter and not the
    /// silicon. The runs whose control sat near 1.0 imply 2.97 and 3.08 GHz
    /// all-core; the two that produced the high end imply 2.07 and 2.23 GHz,
    /// on a part that names itself 2800 MHz.
    ///
    /// So both sides read the same two constants, and this is what stops them
    /// drifting apart again.
    #[test]
    fn the_cores_and_the_graphics_unit_are_timed_under_one_convention() {
        assert_eq!(FMA_WINDOW_S, crate::gpu::ARITHMETIC_WINDOW_S);
        assert_eq!(FMA_WARM_MS, crate::gpu::WARM_MS);
        assert_eq!(FMA_TRIES, crate::gpu::ARITHMETIC_TRIES);
        // AND THE REPETITION COUNT, WHICH IS THE THIRD HALF OF THE SAME
        // CONVENTION. The minimum of three samples of a noisy quantity is
        // closer to the quantity than the minimum of two, and the cores were
        // raised to three while the graphics unit was left at two - which put
        // the whole of the remaining scatter in the ratio on the unit's side.
        assert!(
            crate::gpu::ARITHMETIC_TRIES >= 3,
            "two samples of a noisy window is not a best-of"
        );
        // A WINDOW LONG ENOUGH TO BE ONE. The old three-millisecond loop was
        // short enough that the stagger between eight threads starting was a
        // seventh of it, and short enough to sit inside the clock transition
        // the warm-up now takes place in.
        assert!(
            FMA_WINDOW_S >= 0.020,
            "a window of {FMA_WINDOW_S}s cannot contain a settled clock"
        );
        assert!(
            FMA_WARM_MS >= 100,
            "a warm-up of {FMA_WARM_MS} ms is shorter than the transition it exists to              get past"
        );
    }

    /// The calibration is pure, so the policy can be tested without a machine
    /// that exhibits it - the same shape `crate::gpu::calibrated_iters` has and
    /// for the same reason.
    #[test]
    fn a_processor_calibration_lands_between_its_two_guards() {
        // 2,000,000 iterations in 2.8 ms, so a 40 ms window wants about
        // 28,500,000 of them.
        let n = fma_iters_for(std::time::Duration::from_micros(2_800), 2_000_000, 0.040);
        assert!((28_000_000..29_000_000).contains(&n), "{n}");
        // Clamped at both ends. Too short and the measurement is all stagger
        // and clock transition; too long and one dispatch of it is a hang.
        assert_eq!(
            fma_iters_for(std::time::Duration::from_nanos(1), 2_000_000, 0.040),
            FMA_ITERS_MAX
        );
        assert_eq!(
            fma_iters_for(std::time::Duration::from_secs(10), 2_000_000, 0.040),
            FMA_ITERS_MIN
        );
        // A calibration that measured nothing falls back to what it probed at
        // rather than dividing by zero.
        assert_eq!(
            fma_iters_for(std::time::Duration::ZERO, 2_000_000, 0.040),
            2_000_000
        );
    }

    /// THE ABSENCE, CHECKED BY BEHAVIOUR, BECAUSE AN ABSENCE HAS NO CONSTANT.
    ///
    /// The defect was that no warm-up ran. Nothing about the code's shape
    /// asserts one does; what asserts it is that the function cannot return
    /// before it has performed one. It returned in about eight milliseconds
    /// before this fix.
    #[test]
    fn the_processor_rate_is_not_taken_before_the_cores_reach_their_working_clock() {
        let t = std::time::Instant::now();
        let outcome = fma_rate();
        let took = t.elapsed();
        if matches!(outcome, Err(NoFmaRate::Unlooked(_))) {
            // No probe exists on this part, so there was nothing to warm.
            return;
        }
        assert!(
            took >= std::time::Duration::from_millis(FMA_WARM_MS),
            "fma_rate returned in {:?}, under the {} ms warm-up it must run before              its first timed loop - the cores were measured cold",
            took,
            FMA_WARM_MS
        );
    }

    // ============================================================= the gaps
    //
    // WHAT A TEST CAN AND CANNOT CLOSE, STATED ONCE HERE SO THAT NOTHING BELOW
    // READS AS MORE THAN IT IS.
    //
    // This module's gaps fall into three kinds and only two of them can be
    // closed by a test at all.
    //
    // A THRESHOLD THAT IS A JUDGMENT is genuinely closed. Pinning it to the
    // measurement that set it means it cannot drift without a test failing,
    // and the evidence stops living in a comment somebody can edit away.
    //
    // A PERMANENT LIMIT is genuinely closed too, and this is the valuable
    // half. `storage.link` cannot say whether a gen 3 link is gen 3 in silicon
    // or held there by firmware; a test that asserts it never becomes a
    // PROPOSAL is what stops the next person filling that gap with a guess.
    // The same for a clock we cannot read without MSR access and a memory
    // ceiling only modules would settle. These tests do not remove the
    // ignorance - they make the ignorance load-bearing.
    //
    // A MISSING MEASUREMENT CANNOT BE CLOSED BY A TEST, and no test below
    // pretends otherwise. No assertion will make this module read a Windows
    // thermal sensor or measure half-precision throughput. What the tests do
    // is pin the gap as DECLARED: the row exists, it says it was not measured,
    // and it says what was not measured. That is the "a probe implies a row"
    // rule turned on the module's own ignorance, and it is the difference
    // between a known hole and a silent one - but it is not the measurement,
    // and the day somebody writes the measurement these tests are what tells
    // them which rows were waiting for it.

    #[test]
    fn every_threshold_that_is_a_judgment_is_pinned_to_the_figure_that_set_it() {
        // THE FILESYSTEM LINES, from 039 and 040. A local disk answers a
        // cached stat in single digits; a translation layer between two
        // operating systems charges hundreds. 039 measured 893 ms against
        // 100 ms for one unit of libuv on either side of that.
        assert_eq!(fs_class(4.0, Some(0.98)).0, "local", "single digits is local");
        assert_eq!(fs_class(19.9, Some(0.98)).0, "local");
        assert_eq!(fs_class(20.0, Some(0.98)).0, "slow", "the first line is at 20 us");
        assert_eq!(fs_class(149.9, Some(0.98)).0, "slow");
        assert_eq!(
            fs_class(150.0, Some(0.98)).0,
            "translated",
            "the second line is at 150 us"
        );

        // THE AVAILABILITY LINE, which the module itself calls a judgment and
        // not a measurement. The figures behind it: an arithmetic loop got
        // 75-87% of a processor on a free machine and 8% under eight spinners,
        // while the stat it qualifies doubled from 57 to 116 us.
        assert_eq!(fs_class(400.0, Some(0.69)).0, "unmeasured", "below the line");
        assert_eq!(fs_class(400.0, Some(0.70)).0, "translated", "at the line");
        assert_eq!(fs_class(46.0, Some(0.08)).0, "unmeasured", "the eight-spinner case");

        // THE CORES' DECAY BAND. 95% down, and 105% up because above that a
        // machine finished faster than it started and the control failed.
        assert_eq!(sustained_class(94.9, 900).0, "decays");
        assert_eq!(sustained_class(95.0, 900).0, "holds");
        assert_eq!(sustained_class(105.0, 900).0, "holds");
        assert_eq!(sustained_class(105.1, 900).0, "unmeasured");

        // THE GRAPHICS UNIT'S DECAY BAND, AND ITS EVIDENCE IS THE THINNEST IN
        // THE MODULE - FOUR RUNS. 101%, 100%, 105% and 95% for the same work.
        // The band is 90 to 115 so that the whole of that spread is inside it,
        // and this assertion exists to make the next person widening or
        // narrowing it say what they measured. n=4 is not much and the test
        // says so rather than letting the numbers look established.
        for held in [95.0, 100.0, 101.0, 105.0] {
            assert_eq!(gpu_sustained_class(held).0, "holds", "the measured spread: {held}");
        }
        assert_eq!(gpu_sustained_class(89.9).0, "decays");
        assert_eq!(gpu_sustained_class(90.0).0, "holds");
        assert_eq!(gpu_sustained_class(115.0).0, "holds");
        assert_eq!(gpu_sustained_class(115.1).0, "unmeasured");

        // THE GRAPHICS WORK-RATIO BAND, also a judgment. Doubling the loop
        // measured 104-111% on this machine; the band is 70 to 140 because the
        // check is not trying to measure anything, only to catch a loop that
        // was deleted - which shows up near zero, not near 0.8.
        for ratio in [1.04, 1.06, 1.08, 1.09, 1.10, 1.11] {
            assert!(gpu_sample(ratio).work_was_done(), "the measured spread: {ratio}");
        }
        assert!(!gpu_sample(0.69).work_was_done());
        assert!(gpu_sample(0.70).work_was_done());
        assert!(gpu_sample(1.40).work_was_done());
        assert!(!gpu_sample(1.41).work_was_done());
    }

    #[test]
    fn a_limit_this_module_cannot_reach_never_turns_into_a_verdict() {
        // THE GAPS THAT ARE PERMANENT, ENFORCED. None of these can be measured
        // from where this module stands, and the risk is not that they stay
        // unknown - it is that somebody later fills one with a guess, because a
        // guess reads exactly like a measurement once it is in a row.

        // A CLOCK WITH NO COUNTER BEHIND IT. Two declarations disagreeing is
        // enough to distrust both and never enough to name the real figure.
        let bare = misdeclared_note(1690, 2800, None, None);
        assert!(!bare.contains("Measured"), "nothing was measured: {bare}");
        // Even WITH a counter, the absolute clock stays unnamed: 141% of 1690
        // is 2383, and printing that is inventing a measurement from two
        // numbers we do not trust.
        let measured = misdeclared_note(1690, 2800, Some(141), Some(1690));
        assert!(!measured.contains("2383"), "a derived clock is not a measured one");
        assert!(measured.contains("absolute clock is not"));

        // A MEMORY CEILING ONLY MODULES WOULD SETTLE. Full slots at the
        // declared maximum is not evidence the controller would refuse more.
        let full = memory_ceiling_rows(Some(32511), Some(32768), Some("2"), Some("2"), None, None);
        let ceiling = full.iter().find(|r| r.name == "memory.declared_max_mb").unwrap();
        assert!(
            matches!(ceiling.limit, Limit::Unmeasured(_)),
            "a firmware table is not a measurement"
        );
        assert!(ceiling.limit.note().contains("only modules would settle it"));

        // A LINK BELOW ITS DEVICE'S CAPABILITY, CAUSE UNKNOWN. This is the one
        // that matters most: silicon-versus-firmware decides physical against
        // imposed, the operating system cannot say which, and a guess here puts
        // a proposal in front of somebody with no lever to pull.
        let rows =
            links_rows(Some("a drive"), Some("NVMe"), Some("a port"), Some(3), Some(4), Some(4), Some(4));
        let d = Description { resources: rows };
        assert!(
            d.imposed().is_empty() && d.misdeclared().is_empty(),
            "an unestablished cause must never arrive as a proposal"
        );

        // A VENDOR POLICY AGENT WHOSE TABLES ARE NOT READABLE. Its presence is
        // a fact; its severity is not, and must never become one.
        let agent = assessed()
            .resources
            .into_iter()
            .find(|r| r.name == "power.policy_agent")
            .expect("the row exists whether or not an agent is found");
        assert!(
            !matches!(agent.limit, Limit::Imposed(_)),
            "we have not measured what it does and cannot reach the tables it does \
it from"
        );

        // AND A DEVICE THAT IS NOT A GRAPHICS UNIT MUST SAY SO. If the fastest
        // device an OpenCL runtime offers declares itself a processor, the
        // figure describes the cores a second time and the graphics unit is
        // still unmeasured. This path has never run on a real machine, so the
        // note is the only thing holding it.
        let mut cpu_fallback = gpu_sample(1.09);
        cpu_fallback.is_gpu = false;
        let (_, limit) = gpu_rate_class(&cpu_fallback);
        assert!(
            limit.note().contains("NOT A GRAPHICS UNIT"),
            "a processor device must not be reported as the graphics unit: {}",
            limit.note()
        );
        assert!(limit.note().contains("remains unmeasured"), "{}", limit.note());

        // AND THE GRAPHICS PEAK, WHICH NEEDS A CONSTANT NOBODY HERE MEASURED.
        let (_, limit) = gpu_rate_class(&gpu_sample(1.09));
        assert!(limit.note().contains("NO VERDICT IS DRAWN"));
        assert!(
            !limit.note().contains("% of peak") && !limit.note().contains("of its peak"),
            "a percentage of peak needs lanes per compute unit: {}",
            limit.note()
        );
    }

    #[test]
    fn every_measurement_this_module_does_not_take_is_a_row_that_says_so() {
        // THE NINE GAPS A TEST CANNOT CLOSE, PINNED AS DECLARED RATHER THAN
        // SILENT. Each assertion below says: this thing is not measured, the
        // report admits it, and the admission names what is missing. When one
        // of these starts failing it means somebody did the work, and the test
        // is the list of what they should have updated.
        let d = assessed();
        let row = |name: &str| {
            d.resources
                .iter()
                .find(|r| r.name == name)
                .unwrap_or_else(|| panic!("{name} must exist on every platform"))
        };

        // 1. THERMAL STATE: THE PLATFORM DOES NOT PUBLISH IT, WHICH IS NOW A
        // MEASUREMENT AND NOT AN ABSENCE. Four sources were tried on this
        // machine and all four are empty - no MSAcpi thermal zone instances,
        // no thermal-zone performance counter instance, and a
        // Win32_TemperatureProbe that returns sensors with blank readings. The
        // row says so and names what was tried, which tells the next person a
        // kernel driver is the only route rather than sending them looking.
        let heat = row("thermal.max_millicelsius");
        assert!(!heat.is_fact(), "installing a driver must not move an identity");
        if heat.value == "?" {
            let n = heat.limit.note();
            assert!(matches!(heat.limit, Limit::Unmeasured(_)));
            assert!(n.contains("Four sources were tried"), "{n}");
            assert!(
                n.contains("never as thermal"),
                "every decay figure in the report must be marked unexplained by \
temperature while this is unreadable: {n}"
            );
        }

        // 1b. AND `volatile_state` STILL CANNOT SEE IT EITHER. Gate 2 calls
        // that twice a run and it is file-reads-only by design, so what is
        // pinned is that the key is PRESENT and says "unreadable" rather than
        // being absent - a run whose thermal state we could not see belongs in
        // the report, not in a footnote.
        let volatile = volatile_state();
        for key in ["thermal.max_millicelsius", "cpu.cur_freq_khz"] {
            let found = volatile.iter().find(|(k, _)| k == key);
            let (_, value) = found.unwrap_or_else(|| panic!("{key} must be reported"));
            if !cfg!(target_os = "linux") {
                assert_eq!(
                    value, "unreadable",
                    "{key} is a Linux-only source and must say so rather than vanish"
                );
            }
        }

        // 2. THE PRECISIONS ARE MEASURED NOW, AND THIS IS WHERE THAT STOPPED
        // BEING A GAP. Single precision is the one every datasheet quotes and
        // nearly the one nothing runs: a model's weights are half or eight-bit.
        // All three rows must exist, each must name its own precision, and the
        // single-precision one must not pass for the others.
        let gpu = row("gpu.fma_flops_per_s");
        if matches!(gpu.limit, Limit::Physical(_)) {
            assert!(
                gpu.limit.note().contains("single-precision"),
                "the row must name which precision it measured: {}",
                gpu.limit.note()
            );
        }
        for (name, what) in [
            ("gpu.half_flops_per_s", "half-precision"),
            ("gpu.int8_ops_per_s", "eight-bit"),
        ] {
            let r = row(name);
            assert!(!r.is_fact(), "{name} is a throughput and must not move an identity");
            assert!(!r.limit.note().is_empty(), "{name} carries no reasoning");
            // Either it was measured and names its precision, or it says why
            // this device cannot do that arithmetic. Silence is not an option.
            assert!(
                r.limit.note().contains(what) || r.limit.note().contains("does not advertise"),
                "{name} must name its precision or say the device lacks it: {}",
                r.limit.note()
            );
        }
        // Double precision is absent from this part rather than unmeasured, and
        // the row has to tell those two apart.
        let fp64 = row("gpu.fp64");
        assert!(
            // `?` is the third honest answer: no dispatch path reached the
            // unit, so its extension list was never read.
            matches!(fp64.value.as_str(), "supported" | "absent" | "?"),
            "fp64 is in the silicon, absent from it, or unread: {}",
            fp64.value
        );

        // 2b. AND THE FIGURE TOKEN GENERATION IS ACTUALLY LIMITED BY. An
        // arithmetic rate says what the unit could do with data already in
        // registers; producing one token reads every weight once, so bandwidth
        // is the ceiling and the row must say so where somebody will see it.
        let band = row("gpu.read_gb_s");
        assert!(!band.is_fact());
        if matches!(band.limit, Limit::Physical(_)) {
            assert!(
                band.limit.note().contains("CEILING ON TOKEN GENERATION"),
                "the bandwidth row must not read as just another throughput: {}",
                band.limit.note()
            );
        }

        // 2c. THE PROCESSOR'S FLOATING-POINT SIDE, WHICH IS WHAT MAKES THE
        // GRAPHICS FIGURE MEAN ANYTHING. Without it the only comparison
        // available was a dependent integer chain against a parallel
        // floating-point rate, which is no comparison at all.
        let width = row("cpu.vector_bits");
        assert!(width.is_fact(), "a vector width is a capability, not a cost");
        let fp = row("cpu.fp32_flops_per_s");
        assert!(!fp.is_fact());
        // AND IN AN UNOPTIMISED BUILD IT MUST REFUSE TO CLASSIFY. This read 4.3
        // GFLOP/s at opt-level 0 against the ~380 this part implies, and set
        // beside the graphics unit that would have claimed a 200-fold
        // advantage for offloading that does not exist.
        if cfg!(debug_assertions) {
            assert!(
                matches!(fp.limit, Limit::Unmeasured(_)),
                "an unoptimised binary must not publish a processor arithmetic verdict"
            );
            assert!(fp.limit.note().contains("UNOPTIMISED"), "{}", fp.limit.note());
        }

        // 2d. THE MEMORY SYSTEM'S OTHER TWO FIGURES, which the single-threaded
        // copy row names as the ones it is not.
        let many = row("memory.threads_copy_mb_s");
        assert!(!many.is_fact());
        let lat = row("memory.latency_ns");
        assert!(!lat.is_fact());
        if matches!(lat.limit, Limit::Physical(_)) {
            assert!(
                lat.limit.note().contains("NO BANDWIDTH NUMBER PREDICTS"),
                "latency must not read as a bandwidth figure: {}",
                lat.limit.note()
            );
        }

        // 3. THE CORES' RATE IS INTEGER WORK AND MUST NOT LOOK LIKE FLOPS.
        // This is the row somebody would otherwise compare against the
        // graphics figure above, and they are not the same unit of anything.
        let cpu = row("cpu.chain_ops_per_s");
        let note = cpu.limit.note().to_lowercase();
        assert!(
            !note.contains("flop") && !cpu.name.contains("flop"),
            "a dependent integer chain is not a floating-point rate: {} = {}",
            cpu.name,
            cpu.limit.note()
        );

        // 4. MEMORY BANDWIDTH IS ONE THREAD, SO IT IS A FLOOR. The row has to
        // say so, because an integrated graphics unit's throughput depends on
        // the figure this row is NOT.
        let mem = row("memory.copy_mb_s");
        if matches!(mem.limit, Limit::Physical(_)) {
            let n = mem.limit.note();
            assert!(n.contains("FLOOR"), "the row must not pass for peak: {n}");
            assert!(n.contains("latency"), "the missing latency figure must be named: {n}");
        }

        // 5. THE PROCESSOR POWER POLICY IS NO LONGER A GAP, AND THIS IS WHERE
        // IT STOPPED BEING ONE. On Windows the row used to read `?` while the
        // platform published a scheme, a boost mode and a ceiling. It must
        // never go back to being unread - so on Windows this asserts a value,
        // and the volatile path below is what is still outstanding.
        let gov = row("cpu.governor");
        if cfg!(windows) {
            assert_ne!(
                gov.value, "?",
                "Windows publishes a processor power policy and this row must read it"
            );
            let pct = row("cpu.max_freq_pct");
            assert_ne!(pct.value, "?", "the throttle ceiling is readable on Windows");
        }

        // 5b. BUT `volatile_state` STILL CANNOT SEE IT. Gate 2 calls that
        // twice a run and it is file-reads-only by design, so it reads sysfs
        // and reports `unreadable` on Windows while the row above has a value.
        // Two different answers to one question, and the honest state until
        // somebody reads the registry without a shell.
        if !cfg!(target_os = "linux") {
            let v = volatile_state();
            let (_, governor) = v.iter().find(|(k, _)| k == "cpu.governor").unwrap();
            assert_eq!(
                governor, "unreadable",
                "the volatile path has no registry reader yet; when it gains one this \
test is what says the two paths must agree"
            );
        }

        // 6. THE CACHE HIERARCHY IS CPU 0'S VIEW, NOT THE MACHINE'S. On a
        // hybrid part that is one core type described as though it were all of
        // them, and `schedule.rs` divides this figure by a job count.
        for level in d.resources.iter().filter(|r| r.name.starts_with("cache.l")) {
            assert!(
                level.limit.note().contains("CPU 0 SEES AND NOT THE MACHINE'S"),
                "a cache row must say whose view it is: {} = {}",
                level.name,
                level.limit.note()
            );
        }

        // 6. NO PACKAGE POWER, SO EVERY SUSTAINED VERDICT IS INFERRED FROM
        // RATE DECAY RATHER THAN FROM WATTS. The policy agent row is where
        // that admission lives.
        assert!(
            row("power.policy_agent").limit.note().contains("not readable")
                || row("power.policy_agent").limit.note().is_empty(),
            "the firmware envelope must be named as unreachable"
        );

        // 7. THE STORAGE LINK IS TWO DECLARATIONS, AND THE TRANSFER BESIDE
        // IT IS THE MEASUREMENT. This entry used to read "read and never
        // measured by transfer"; `storage.write_mb_s` is what stopped that
        // being true. The division of labour has to hold in both
        // directions: a link row may never claim to be a throughput, and a
        // transfer row may never be mistaken for the link's capability.
        let link = row("storage.link");
        assert!(
            !link.value.to_lowercase().contains("mb/s") && !link.value.contains("GB/s"),
            "a negotiated link width is not a measured transfer rate: {}",
            link.value
        );
        let moved = row("storage.write_mb_s");
        assert!(!moved.is_fact(), "a drive that was busy must not move an identity");
        assert!(!moved.limit.note().is_empty(), "the transfer row carries no reasoning");
        if matches!(moved.limit, Limit::Physical(_)) {
            // A BURST THROUGH THE PAGE CACHE IS WHAT IT IS, and the row has
            // to say so where somebody reading it will see it, because this
            // is the figure that otherwise gets quoted as the drive's speed.
            let n = moved.limit.note();
            assert!(n.contains("FLOOR AND A BURST"), "{n}");
            assert!(
                n.contains("sustained figure is lower"),
                "the sustained rate is not measured here and must be named: {n}"
            );
        }
        // AND THERE IS NO PER-FILE COST ROW, WHICH IS A REMOVAL AND NOT AN
        // OMISSION. One was written: the intercept of a 32 MB write and a
        // 64 MB one, which is what a build pays per artifact rather than
        // per byte. It was wrong. The flush of a 32 MB file was timed from
        // 29 to 313 ms against 48 to 123 for a 64 MB one, so the fixed part
        // is not fixed and the intercept through it gave -147 ms, +2151 ms
        // and -13 ms on three consecutive assessments of one machine. A
        // probe implies a row and no probe implies no row, so when the
        // probe went the row went with it. This is what says it must not
        // come back on two points.
        assert!(
            !d.resources.iter().any(|r| r.name == "storage.write_file_ms"),
            "a per-file write cost cannot be had from the intercept of two \
lengths on this filesystem - the flush is neither fixed nor proportional. Measure \
it with its own probe over many small files, or leave it out"
        );

        // 8. THE INFERENCE UNIT HAS NO DISPATCH PATH. Exactly where
        // `gpu.compute` stood before src/gpu.rs existed, and the row carries
        // the same admission in the same words.
        let inf = row("accelerator.inference");
        assert!(
            matches!(inf.limit, Limit::Unmeasured(_) | Limit::Imposed(_)),
            "an inference unit must never be reported as fine without being measured"
        );
        if matches!(inf.limit, Limit::Unmeasured(_)) {
            let n = inf.limit.note();
            assert!(
                n.contains("no dispatch path") || n.contains("not about the silicon"),
                "the gap or the absence must be named: {n}"
            );
        }

        // 9. AND NO ROW ANYWHERE CARRIES A VERDICT WITH NO REASONING. The
        // whole method rests on recording why, and `Unrestricted` is the one
        // verdict that needs no sentence because it claims nothing beyond
        // "running at what the hardware offers".
        for r in &d.resources {
            if !matches!(r.limit, Limit::Unrestricted) {
                assert!(
                    !r.limit.note().trim().is_empty(),
                    "a verdict with no reasoning: {} = {} ({})",
                    r.name,
                    r.value,
                    r.limit.tag()
                );
            }
        }
    }

    #[test]
    fn a_windows_power_policy_is_read_the_way_a_governor_is() {
        // THE SCHEMES, BY THE GUIDS WINDOWS SHIPS THEM UNDER. The real GUID
        // off this machine is the first one.
        assert_eq!(power_scheme_name("381b4222-f694-41f0-9685-ff5bb260df2e"), "Balanced");
        assert_eq!(
            power_scheme_name("8C5E7FDA-E8BF-4A96-9A85-A6E23A8C635C"),
            "High performance",
            "the comparison must not care about case"
        );
        assert_eq!(power_scheme_name("a1841308-3541-4fab-bc81-f71556f20b4a"), "Power saver");
        // A CUSTOM SCHEME KEEPS THE HEAD OF ITS GUID, because this row is in
        // the identity and two different custom schemes must not hash alike.
        let a = power_scheme_name("11111111-2222-3333-4444-555555555555");
        let b = power_scheme_name("99999999-2222-3333-4444-555555555555");
        assert_ne!(a, b, "two custom schemes collapsed to one machine");

        // THE STATE OF THIS MACHINE: Balanced, boost aggressive, no ceiling.
        // Nothing withheld, which is the check being right rather than absent.
        let rows = governor_rows(
            Some("381b4222-f694-41f0-9685-ff5bb260df2e"),
            Some(2),
            Some(100),
            Some(100),
            Some(5),
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].value, "Balanced, boost aggressive");
        assert!(matches!(rows[0].limit, Limit::Unrestricted));
        assert_eq!(rows[1].name, "cpu.max_freq_pct");
        assert_eq!(rows[1].value, "100");
        assert!(matches!(rows[1].limit, Limit::Unrestricted));

        // BOOST SWITCHED OFF BY POLICY IS THE STRONGEST FINDING HERE: the
        // part's whole turbo range withheld by a setting rather than by heat.
        let off = governor_rows(
            Some("381b4222-f694-41f0-9685-ff5bb260df2e"),
            Some(0),
            Some(100),
            Some(100),
            Some(5),
        );
        assert!(matches!(off[0].limit, Limit::Imposed(_)));
        assert!(off[0].limit.note().contains("entire turbo range"), "{}", off[0].limit.note());

        // POWER SAVER IS THE SAME FINDING THIS MODULE ALREADY REPORTS FOR A
        // `powersave` GOVERNOR ON LINUX, and it must read as that one.
        let saver = governor_rows(
            Some("a1841308-3541-4fab-bc81-f71556f20b4a"),
            Some(2),
            Some(100),
            Some(100),
            Some(5),
        );
        assert!(matches!(saver[0].limit, Limit::Imposed(_)));
        assert!(saver[0].limit.note().contains("not a thermal limit"));

        // A CEILING BELOW THE HARDWARE IS THE WINDOWS COUNTERPART OF A CPUFREQ
        // CEILING, and it is the imposed limit that was going unchecked here.
        let capped = governor_rows(
            Some("381b4222-f694-41f0-9685-ff5bb260df2e"),
            Some(2),
            Some(70),
            Some(50),
            Some(5),
        );
        let pct = &capped[1];
        assert_eq!(pct.value, "70 of 100");
        assert!(matches!(pct.limit, Limit::Imposed(_)));
        assert!(pct.limit.note().contains("30% below"), "{}", pct.limit.note());
        // THE BATTERY FIGURE IS RECORDED AND NEVER THE ONE JUDGED. A lower
        // ceiling on battery is power management working, not a cap.
        assert!(pct.limit.note().contains("on battery it is 50%"), "{}", pct.limit.note());
        let battery_only = governor_rows(
            Some("381b4222-f694-41f0-9685-ff5bb260df2e"),
            Some(2),
            Some(100),
            Some(40),
            Some(5),
        );
        assert!(
            matches!(battery_only[1].limit, Limit::Unrestricted),
            "a ceiling that applies only on battery is not a finding"
        );

        // AND NOTHING READ IS STILL TWO ROWS, by the rule the rest of this
        // module now follows.
        let blind = governor_rows(None, None, None, None, None);
        assert_eq!(blind.len(), 2);
        for r in &blind {
            assert_eq!(r.value, "?");
            assert!(matches!(r.limit, Limit::Unmeasured(_)));
            assert!(r.limit.note().contains("move a machine identity"));
        }
        let d = Description { resources: blind };
        assert!(d.imposed().is_empty(), "an unread policy must not become a proposal");

        // The boost modes, including one Windows may add later.
        assert_eq!(boost_mode_name(0), "boost disabled");
        assert_eq!(boost_mode_name(2), "boost aggressive");
        assert_eq!(boost_mode_name(99), "boost mode unrecognised");
    }

    #[test]
    fn the_storage_path_is_measured_by_transfer_and_not_only_declared() {
        // WHAT THIS CLOSES. `storage.link` compares two declarations with each
        // other - the generation the link trained at against the generation the
        // device advertises - and on this machine that comparison finds a real
        // gap: gen 3 x4 where the drive offers gen 4 x4. But it is still two
        // registers agreeing about a third, and this module's own history says
        // what that is worth: `cpu.registry_mhz` reads 1690 MHz where the
        // part's model name in the same key reads 2800. So the path now gets a
        // figure from bytes that actually went down it.

        // THE PER-LANE TABLE IS AFTER ENCODING, because a ceiling that ignored
        // the link's own coding overhead would sit too high to falsify
        // anything. Gen 3 is 8 GT/s at 128b/130b, which is 985 MB/s and not
        // 1000.
        assert_eq!(pcie_lane_mb_s(3), Some(985.0));
        assert_eq!(pcie_lane_mb_s(4), Some(1969.0));
        // AND A GENERATION THIS TABLE DOES NOT KNOW HAS NO CEILING RATHER THAN
        // AN EXTRAPOLATED ONE. A guess here would be too low for a faster
        // future link and would start falsifying correct measurements.
        assert_eq!(pcie_lane_mb_s(0), None);
        assert_eq!(pcie_lane_mb_s(9), None);

        // THE FASTEST PASS IS THE MEASUREMENT AND THE SLOW ONES ARE THE REST OF
        // THE MACHINE. These three rates are the real spread off this machine.
        let gen3_x4 = Some(985.0 * 4.0);
        let rows = transfer_rows(Some("C:\\work"), &[400.0, 614.0, 331.0], 0.85, gen3_x4, None);
        assert_eq!(rows.len(), 1, "one probe, one row");
        let rate = &rows[0];
        assert_eq!(rate.name, "storage.write_mb_s");
        assert_eq!(rate.value, "614");
        assert!(matches!(rate.limit, Limit::Physical(_)));
        assert!(
            !rate.is_fact(),
            "a drive that was busy must not move a machine identity"
        );
        let note = rate.limit.note();
        // IT MUST READ AS A FLOOR AND A BURST, both of which it is, because a
        // figure like this one gets quoted as the drive's speed otherwise.
        assert!(note.contains("FLOOR AND A BURST"), "{note}");
        assert!(note.contains("C:\\work"), "the row must name where it measured: {note}");
        // THE SPREAD IS REPORTED WITH THE FIGURE. Taking a best-of without
        // saying how much was discarded is how a noisy machine comes to look
        // like a quiet one.
        assert!(note.contains("slowest read 331 MB/s"), "{note}");
        assert!(note.contains("1.9x"), "{note}");
        // AND SO IS WHAT IT COST, measured rather than claimed, because this is
        // the only row here that writes to the disk.
        assert!(note.contains("192 MB"), "the bytes written must be stated: {note}");
        assert!(note.contains("0.85 s"), "the time it took must be stated: {note}");

        // THE FINDING THAT INVERTS THE ROW ABOVE IT, and the reason this row
        // had to exist. 614 MB/s down a link that carries 3940 is 16% of it, so
        // the generation `storage.link` reports as withheld cannot be what is
        // costing anything: raising a link nothing is filling speeds up
        // nothing.
        assert!(note.contains("16%"), "{note}");
        assert!(
            note.contains("THE LINK IS NOT THE CONSTRAINT"),
            "a transfer far under the link must say the link is not the cost: {note}"
        );

        // AND IT MUST NOT SAY THAT WHEN THE TRANSFER IS ACTUALLY NEAR THE
        // LINK, which is the case where the capability gap IS the lever.
        let near = transfer_rows(Some("C:\\work"), &[3000.0], 0.4, gen3_x4, None);
        assert!(near[0].limit.note().contains("76%"), "{}", near[0].limit.note());
        assert!(
            !near[0].limit.note().contains("NOT THE CONSTRAINT"),
            "a transfer near the link must not dismiss the link: {}",
            near[0].limit.note()
        );

        // THE FALSIFIER. 9000 MB/s down a link that carries 3940 is not a fast
        // drive, it is bytes that never left RAM - and the note must offer the
        // other cause too, because a directory on a different device reads the
        // same way and this module does not guess between them.
        let impossible = transfer_rows(Some("C:\\work"), &[9000.0], 0.1, gen3_x4, None);
        assert_eq!(impossible[0].value, "9000");
        assert!(matches!(impossible[0].limit, Limit::Unmeasured(_)));
        let n = impossible[0].limit.note();
        assert!(n.contains("impossible"), "{n}");
        assert!(n.contains("flush returned before they did"), "{n}");
        assert!(n.contains("is not on the device"), "{n}");

        // NO CEILING IS NOT A VERDICT EITHER WAY. The figure stands alone and
        // the row says it has nothing to be checked against, rather than
        // reading as though it had passed a check.
        let unchecked = transfer_rows(Some("C:\\work"), &[614.0], 0.3, None, None);
        assert_eq!(unchecked[0].value, "614");
        assert!(matches!(unchecked[0].limit, Limit::Physical(_)));
        assert!(
            unchecked[0].limit.note().contains("nothing to compare this against"),
            "{}",
            unchecked[0].limit.note()
        );

        // A DIRECTORY THAT TOOK THE FILE BUT TIMED NOTHING IS NOT A RATE OF
        // ZERO AND NOT A MISSING ROW.
        let nothing_timed = transfer_rows(Some("C:\\work"), &[], 0.2, gen3_x4, None);
        assert_eq!(nothing_timed.len(), 1);
        assert_eq!(nothing_timed[0].value, "?");
        assert!(nothing_timed[0].limit.note().contains("no pass"), "{}", nothing_timed[0].limit.note());

        // AND THE ROW SAYS WHAT `storage.link` IS WITHOUT IT, so a report with
        // no transfer figure does not read as a report with no storage.
        let blind = transfer_rows(None, &[], 0.0, None, None);
        assert_eq!(blind.len(), 1);
        assert_eq!(blind[0].value, "?");
        assert!(matches!(blind[0].limit, Limit::Unmeasured(_)));
        assert!(
            blind[0].limit.note().contains("comparison of two declarations"),
            "{}",
            blind[0].limit.note()
        );

        // AND THE COARSE BUCKET COULD NOT GO BELOW ONE UNTIL THIS WORK NEEDED
        // IT TO. `bucket_2x` started at one and only doubled, so any value
        // under one came back as ">=1" - a class asserting the opposite of the
        // measurement it came from. Every figure above one is unchanged.
        assert_eq!(bucket_2x(0.4), ">=0.25");
        assert_eq!(bucket_2x(1.0), ">=1");
        assert_eq!(bucket_2x(104.0), ">=64");
        assert_eq!(bucket_2x(614.0), ">=512");
        assert_eq!(bucket_2x(0.0), "unmeasured");

        // ON THIS MACHINE, END TO END. The row must be present, and if it was
        // classified as measured it must be under what the trained link can
        // carry - the falsifier above, running against real numbers rather
        // than fixtures.
        let d = assessed();
        let live = d
            .resources
            .iter()
            .find(|r| r.name == "storage.write_mb_s")
            .expect("storage.write_mb_s must exist on every platform");
        if let Limit::Physical(_) = live.limit {
            let mb_s: f64 = live.value.parse().expect("a measured rate must be a number");
            assert!(mb_s > 0.0);
            if let Some(c) = declared_link_ceiling_mb_s() {
                assert!(
                    mb_s <= c * 1.05,
                    "{mb_s} MB/s was classified as measured against a {c} MB/s link"
                );
            }
        }
    }

    #[test]
    fn a_probe_that_found_nothing_still_produces_every_row() {
        // THE BLIND SPOT THIS CLOSES, AND WHY IT HAD TO BE CLOSED THIS WAY.
        //
        // Six facts in the canonical form came from the single platform probe
        // through `if let Some` with no else, or a `match` with `_ => {}`. On a
        // machine where that probe fails they were not reported as unknown -
        // they were dropped, the canonical form lost six lines, and the same
        // machine hashed to a different identity.
        //
        // `description_is_stable_across_calls` cannot catch it. `windows_facts`
        // is a `OnceLock`, so two assessments in one process read the same map
        // and always agree; the fault only appears across runs, which is
        // exactly where a catalogue lives. The probe cannot be made to fail
        // from a test, so the row builders were made pure and are handed
        // nothing here instead.
        //
        // What is asserted is that the row NAMES do not depend on what was
        // found. The values may and must.
        let names = |rows: &[Resource]| -> Vec<String> {
            let mut n: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
            n.sort();
            n
        };

        let found = memory_ceiling_rows(
            Some(32511),
            Some(32768),
            Some("2"),
            Some("2"),
            Some(3200),
            Some(3200),
        );
        let nothing = memory_ceiling_rows(None, None, None, None, None, None);
        assert_eq!(names(&found), names(&nothing), "the memory rows moved");
        assert_eq!(found.len(), 3);

        let found = links_rows(
            Some("PM9A1 NVMe Samsung 2048GB"),
            Some("NVMe"),
            Some("Intel(R) PCI Express Root Port #5 - A0BC"),
            Some(3),
            Some(4),
            Some(4),
            Some(4),
        );
        let nothing = links_rows(None, None, None, None, None, None, None);
        assert_eq!(names(&found), names(&nothing), "the storage rows moved");
        assert_eq!(found.len(), 4);

        let found = transfer_rows(Some("C:\\work"), &[614.0], 0.3, Some(3940.0), None);
        let nothing = transfer_rows(None, &[], 0.0, None, None);
        assert_eq!(names(&found), names(&nothing), "the transfer rows moved");
        assert_eq!(found.len(), 1);

        assert_eq!(
            display_row(Some("1366x768@60"), Some(1049088)).name,
            display_row(None, None).name
        );

        // EVERY ONE OF THEM CARRIES ITS REASONING. A row reading `?` with no
        // sentence attached is the omission again in a thinner disguise: it
        // tells somebody the machine was asked and nothing about what was
        // asked or why there is no answer.
        for row in memory_ceiling_rows(None, None, None, None, None, None)
            .iter()
            .chain(links_rows(None, None, None, None, None, None, None).iter())
            .chain(transfer_rows(None, &[], 0.0, None, None).iter())
            .chain(std::iter::once(&display_row(None, None)))
        {
            assert_eq!(row.value, "?", "{}", row.name);
            assert!(matches!(row.limit, Limit::Unmeasured(_)), "{}", row.name);
            assert!(
                row.limit.note().contains("move a machine identity"),
                "the reason an absent row is still a row must be in it: {} = {}",
                row.name,
                row.limit.note()
            );
        }

        // AND THE ONE THAT MATTERS MOST: a probe that found nothing must never
        // produce a proposal to lift something. `memory.clock_mhz` is the row
        // that catches modules running below their rating, and with nothing
        // read there is nothing to propose.
        let blind = Description {
            resources: memory_ceiling_rows(None, None, None, None, None, None),
        };
        assert!(
            blind.imposed().is_empty() && blind.misdeclared().is_empty(),
            "an unread probe must not become a finding"
        );
    }

    #[test]
    fn a_graphics_unit_that_woke_up_mid_measurement_is_not_a_failed_test() {
        // THE DEFECT THIS PINS, WHICH WAS REAL AND WAS MINE. This classifier
        // started life as a call to `sustained_class`, the cores' one, whose
        // rule is that a closing window faster than its opening one proves no
        // measurement happened. On three consecutive runs this machine
        // reported 103%, 104% and 105% - a hair from having a perfectly good
        // reading declared a lie. A graphics unit at rest sits in a low power
        // state and ramps up when work arrives; that is the power manager
        // working, not a failed control.
        assert_eq!(gpu_sustained_class(103.0).0, "holds");
        assert_eq!(gpu_sustained_class(105.0).0, "holds");
        assert_eq!(gpu_sustained_class(112.0).0, "holds");
        // The cores' classifier draws its line at 105%, so the 105% run was a
        // single point from being thrown away and the next run up would have
        // been. That is the margin this function exists to remove.
        assert_eq!(sustained_class(105.0, 500).0, "holds");
        assert_eq!(sustained_class(106.0, 500).0, "unmeasured");
        assert_eq!(gpu_sustained_class(106.0).0, "holds");

        // A ramp explains a few per cent and not a doubling, so the far end is
        // still a wrong test with no verdict to give.
        let (class, limit) = gpu_sustained_class(140.0);
        assert_eq!(class, "unmeasured");
        assert!(matches!(limit, Limit::Unmeasured(_)));

        // And a real shortfall is respected rather than proposed for lifting:
        // a shared power budget is physics, not a price tier.
        assert_eq!(gpu_sustained_class(100.0).0, "holds");
        // THE WHOLE MEASURED SPREAD IS INSIDE THE BAND. Four runs on this
        // machine gave 101, 100, 105 and 95, and a classifier whose line fell
        // inside that would have called one run in four a thermal event.
        for held in [95.0, 96.0, 99.0, 101.0, 105.0] {
            assert_eq!(gpu_sustained_class(held).0, "holds", "{held}");
        }
        let (class, limit) = gpu_sustained_class(70.0);
        assert_eq!(class, "decays");
        assert!(
            matches!(limit, Limit::Physical(_)),
            "a thermal or power envelope is never an imposed limit"
        );
        // Nothing at all is still not a pass.
        assert_eq!(gpu_sustained_class(0.0).0, "unmeasured");
    }

    /// A measurement with the shape this machine produces, for the
    /// classification tests. The numbers are the real ones where they are
    /// known: 96 compute units declared at 1300 MHz.
    fn gpu_sample(work_ratio: f64) -> crate::gpu::Measured {
        crate::gpu::Measured {
            platform: "Intel(R) OpenCL Graphics".into(),
            device: "Intel(R) Iris(R) Xe Graphics".into(),
            driver: "32.0.101.7088".into(),
            version: "OpenCL 3.0 NEO".into(),
            is_gpu: true,
            units: 96,
            declared_mhz: 1300,
            work_items: 98_304,
            iters: 4096,
            flops: 1.5e12,
            closing_flops: 1.4e12,
            work_ratio,
            double_supported: false,
            half: Err("not measured in this fixture".into()),
            int8: Err("not measured in this fixture".into()),
            bandwidth: Err("not measured in this fixture".into()),
            passed_over: vec![],
        }
    }

    #[test]
    fn what_the_cores_sustain_is_measured_and_stays_out_of_the_identity() {
        let d = assessed();
        let rate = d
            .resources
            .iter()
            .find(|r| r.name == "cpu.chain_ops_per_s")
            .expect("the cores must be measured, not read about");
        assert!(
            !rate.is_fact(),
            "a rate is a cost and must not move a work identity"
        );
        // And the decay row, which is what qualifies every other reading here.
        if let Some(sustained) = d.resources.iter().find(|r| r.name == "cpu.sustained_pct") {
            assert!(
                !sustained.is_fact(),
                "a machine that was warm when assessed compiles the same bytes as one \
that was cool"
            );
            assert!(matches!(
                sustained.canonical_value(),
                "holds" | "decays" | "unmeasured"
            ));
        }
    }

    #[test]
    fn a_power_policy_agent_is_recorded_without_its_severity_being_assumed() {
        let d = assessed();
        let agent = d
            .resources
            .iter()
            .find(|r| r.name == "power.policy_agent")
            .expect("the row exists whether or not an agent is found");
        // Present or absent, it is never a proposal: we have not measured what
        // it does and cannot reach the tables it does it from.
        assert!(!matches!(agent.limit, Limit::Imposed(_)));
    }

    #[test]
    fn the_canonical_form_says_which_version_it_is() {
        // v2 described a machine with no graphics unit, no display and no
        // links; v3 described one with no cache hierarchy and no verdict on
        // its accelerator; v4 described one whose graphics unit had never had
        // work run on it; v5 described a Windows machine as having no
        // processor power policy at all; v6 described one whose storage port
        // had no name, so the one open question about its link could not be
        // taken anywhere. A catalogue recorded then must not quietly answer
        // now.
        assert!(assessed().canonical().starts_with("librarian-description-v7\n"));
    }

    #[test]
    fn a_machine_that_finished_faster_than_it_started_measured_nothing() {
        // THE FALSE-PASS GUARD, PINNED. The first run of this on a real
        // machine came back at 172% and reported `unrestricted` - a clean bill
        // of health awarded because the tool had loaded the machine itself
        // just before measuring it. 172% is not a machine that holds its
        // clock; it is a measurement that did not happen.
        let (class, limit) = sustained_class(172.0, 900);
        assert_eq!(class, "unmeasured");
        assert!(matches!(limit, Limit::Unmeasured(_)), "a wrong test has no verdict");

        assert_eq!(sustained_class(100.0, 900).0, "holds");
        assert_eq!(sustained_class(96.0, 900).0, "holds");
        assert_eq!(sustained_class(94.0, 900).0, "decays");
        // The real reading off the machine this was written on, from before the
        // tool stopped making itself busy first.
        let (class, limit) = sustained_class(72.0, 900);
        assert_eq!(class, "decays");
        assert!(
            matches!(limit, Limit::Physical(_)),
            "thermal protection is respected, never proposed for lifting"
        );
        // And nothing at all is still not a pass.
        assert_eq!(sustained_class(0.0, 900).0, "unmeasured");
    }

    #[test]
    fn a_processor_mask_prints_as_ranges() {
        assert_eq!(cpu_list(0b1111_1111), "0-7");
        assert_eq!(cpu_list(0b0000_0011), "0-1");
        // Not every machine numbers its siblings next to each other, and a
        // mask printed as a range it is not would describe the wrong cores as
        // sharing a cache.
        assert_eq!(cpu_list(0b0001_0001), "0,4");
        assert_eq!(cpu_list(1), "0");
        assert_eq!(cpu_list(0), "");
    }

    #[test]
    fn the_cache_hierarchy_is_measured_or_says_it_was_not() {
        let d = assessed();
        let levels: Vec<&Resource> = d
            .resources
            .iter()
            .filter(|r| r.name.starts_with("cache.l"))
            .collect();
        if levels.is_empty() {
            let row = d
                .resources
                .iter()
                .find(|r| r.name == "cache")
                .expect("a machine with no cache rows must still say so");
            assert!(matches!(row.limit, Limit::Unmeasured(_)));
            return;
        }
        // THE CONTRACT WITH schedule.rs, PINNED HERE. That module finds the
        // last level by name prefix, takes the first whitespace-separated
        // word of the value and trims a trailing K to get kibibytes. Two
        // platforms measure this and both have to answer in the same shape,
        // or the scheduler silently stops reporting what each job gets.
        for r in &levels {
            let head = r.value.split_whitespace().next().unwrap_or("");
            assert!(
                head.ends_with('K') && head.trim_end_matches('K').parse::<usize>().is_ok(),
                "schedule.rs parses kibibytes off the front of this: {} = {}",
                r.name,
                r.value
            );
            assert!(
                r.value.contains("shared by cpu"),
                "a cache size without its sharing is the half of the answer that \
decides nothing: {} = {}",
                r.name,
                r.value
            );
        }
    }

    #[test]
    fn a_long_value_does_not_run_into_the_tag_column() {
        // The defect this fixed was on the one row that mattered: the
        // misdeclaration has the longest value in the report, so the verdict
        // on it was the verdict that landed mid-sentence.
        let d = Description {
            resources: vec![
                Resource::fact("a.short", "1", Limit::Unrestricted),
                Resource::fact(
                    "b.a.much.longer.name",
                    "1690 declared, 2800 printed on the part",
                    Limit::Misdeclared("40% low".into()),
                ),
            ],
        };
        let text = d.report();
        let mut columns: Vec<usize> = Vec::new();
        for line in text.lines() {
            for tag in ["unrestricted", "MISDECLARED"] {
                if let Some(i) = line.find(tag) {
                    columns.push(i);
                }
            }
        }
        assert_eq!(columns.len(), 2, "both rows must print a verdict:\n{text}");
        assert_eq!(columns[0], columns[1], "the verdict column moved:\n{text}");
    }

    #[test]
    fn a_long_note_is_wrapped_and_nothing_is_dropped() {
        let note = "the platform declares a maximum of 1690 MHz while naming the part at \
2800 MHz in the same registry key, 40% low";
        let lines = wrap(note, 40);
        assert!(lines.len() > 1, "a long note must be broken up");
        assert!(lines.iter().all(|l| l.chars().count() <= 40));
        // EVERY WORD COMES OUT THE OTHER SIDE. A report that drops the end of
        // a sentence lies by omission, and the end is where the reasoning is.
        assert_eq!(
            lines.join(" ").split_whitespace().collect::<Vec<_>>(),
            note.split_whitespace().collect::<Vec<_>>()
        );
        assert!(wrap("", 40).is_empty());
    }

    #[test]
    fn an_inference_unit_is_reported_present_unreachable_or_not_enumerated() {
        let d = assessed();
        let row = d
            .resources
            .iter()
            .find(|r| r.name == "accelerator.inference")
            .expect("the row exists whether or not a unit does");
        // THE THREE HONEST ANSWERS AND NO FOURTH ONE. Enumerated and
        // unreachable is the taxonomy's worst case - a whole unit idle for
        // want of a driver path - and it is the one state here that is a
        // proposal. Enumerated and driven is unmeasured, because there is no
        // dispatch path in this tool. Nothing enumerated is unmeasured too,
        // and deliberately not a claim that the silicon has no such unit.
        assert!(
            matches!(row.limit, Limit::Unmeasured(_) | Limit::Imposed(_)),
            "an inference unit must never be reported as fine without being \
measured: {} = {} ({})",
            row.name,
            row.value,
            row.limit.tag()
        );
        if row.value == "none enumerated" {
            assert!(
                row.limit.note().contains("not about the silicon"),
                "absence found by this check must not read as absence in the part"
            );
        }
    }
}
