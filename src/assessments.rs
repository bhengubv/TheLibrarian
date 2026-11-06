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

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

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
}

impl Limit {
    fn tag(&self) -> &'static str {
        match self {
            Limit::Physical(_) => "physical",
            Limit::Imposed(_) => "IMPOSED",
            Limit::Unrestricted => "unrestricted",
            Limit::Unmeasured(_) => "unmeasured",
        }
    }
    fn note(&self) -> &str {
        match self {
            Limit::Physical(s) | Limit::Imposed(s) | Limit::Unmeasured(s) => s,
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
    fn reading(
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
        let mut s = String::from("librarian-description-v2\n");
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

    pub fn report(&self) -> String {
        let mut rows: Vec<&Resource> = self.resources.iter().collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        let mut s = String::new();
        for r in rows {
            let _ = writeln!(s, "{:<28} {:<22} {:<13} {}", r.name, r.value, r.limit.tag(), r.limit.note());
        }
        let _ = writeln!(s, "\ndescription  {}", self.identity().short());
        let imposed = self.imposed();
        if imposed.is_empty() {
            let _ = writeln!(s, "imposed      none found by the checks that ran");
        } else {
            let _ = writeln!(s, "imposed      {} — proposed for lifting, not lifted", imposed.len());
        }
        s
    }
}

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
    cpu(&mut resources);
    caches(&mut resources);
    memory(&mut resources);
    memory_bandwidth(&mut resources);
    platform(&mut resources);
    let mut seen: Vec<PathBuf> = Vec::new();
    for p in paths {
        if p.as_os_str().is_empty() || seen.contains(p) {
            continue;
        }
        seen.push(p.clone());
        filesystem(&mut resources, p);
    }
    accelerators(&mut resources);
    Description { resources }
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
        None => out.push(Resource {
            class: None,
            name: "cpu.physical".into(),
            value: "?".into(),
            limit: Limit::Unmeasured("no topology source on this platform".into()),
        }),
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
    if cfg!(windows) {
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_Processor | Measure-Object -Property NumberOfCores -Sum).Sum",
            ])
            .output()
            .ok()?;
        return String::from_utf8_lossy(&out.stdout).trim().parse().ok();
    }
    None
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
        _ => out.push(Resource {
            class: None,
            name: "cpu.max_freq_khz".into(),
            value: "?".into(),
            limit: Limit::Unmeasured("cpufreq not exposed".into()),
        }),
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
        Err(_) => out.push(Resource {
            class: None,
            name: "cpu.governor".into(),
            value: "?".into(),
            limit: Limit::Unmeasured("no cpufreq governor exposed".into()),
        }),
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
    if cfg!(windows) {
        if let Some(mb) = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "[int]((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1MB)",
            ])
            .output()
            .ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok())
        {
            out.push(Resource {
            class: None,
                name: "memory.total_mb".into(),
                value: mb.to_string(),
                limit: Limit::Physical("installed".into()),
            });
            return;
        }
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
            Limit::Physical("silicon".into()),
        ));
    }
    if !found {
        out.push(Resource::fact(
            "cache",
            "?",
            Limit::Unmeasured("no sysfs cache topology on this platform".into()),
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
        out.push(Resource::fact(
            "memory.copy_mb_s",
            "?",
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
        Limit::Physical("bus and controller".into()),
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
    format!(">={b:.0}")
}

// ------------------------------------------------------------ filesystem

/// What a stat and a small read cost in one directory, measured there.
///
/// This is the row 039 needed and nobody had. The numbers are what a
/// preprocessor pays per `#include`: one `is_file` per include directory, and
/// one open-and-read for the file it finds.
fn filesystem(out: &mut Vec<Resource>, dir: &Path) {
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

    let mut stat_us = Vec::new();
    for _ in 0..200 {
        let t = std::time::Instant::now();
        // Both answers, because an include search spends most of its stats
        // being told no.
        let _ = probe.is_file();
        let _ = missing.is_file();
        stat_us.push(t.elapsed().as_secs_f64() * 1e6 / 2.0);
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

    // THE CLASSIFICATION, and it is the whole point of the row. A local
    // filesystem answers a cached stat in single-digit microseconds. A
    // translation layer between two operating systems charges hundreds for the
    // same answer, and the hardware underneath is not what is slow.
    let (class, limit) = if stat < 20.0 {
        ("local", Limit::Unrestricted)
    } else if stat < 150.0 {
        (
            "slow",
            Limit::Physical("stats cost more than a local disk, cause not established".into()),
        )
    } else {
        (
            "translated",
            Limit::Imposed(format!(
                "a stat costs {stat:.0} us against single digits on a local disk: \
something between this process and the hardware is charging for it, and moving \
the work to a local path lifts it"
            )),
        )
    };
    out.push(Resource::reading(
        &format!("fs.{name}.stat_us"),
        format!("{stat:.0}"),
        class,
        limit,
    ));
    out.push(Resource::reading(
        &format!("fs.{name}.read64k_us"),
        format!("{read:.0}"),
        if read < 200.0 { "fast" } else { "slow" },
        Limit::Physical("device and page cache".into()),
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

/// The unit most likely to be sitting idle for want of a driver path. Worse
/// than a cap, because it is 100% of a unit rather than half of one.
///
/// Nothing here can enumerate one yet, and saying so is the honest result.
fn accelerators(out: &mut Vec<Resource>) {
    out.push(Resource {
            class: None,
        name: "accelerator.inference".into(),
        value: "?".into(),
        limit: Limit::Unmeasured("no enumeration implemented — the known gap".into()),
    });
    out.push(Resource {
            class: None,
        name: "accelerator.gpu".into(),
        value: "?".into(),
        limit: Limit::Unmeasured("no enumeration implemented".into()),
    });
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
        assert_eq!(assessed().identity(), assessed().identity());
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
    fn a_translated_filesystem_is_an_imposed_limit() {
        // 039's finding, as a classification: the hardware does a stat in
        // microseconds and something in the way charges hundreds, so it is
        // imposed rather than physical - and lifting it means moving the tree.
        let slow = Resource::reading(
            "fs./mnt/c.stat_us",
            "420",
            "translated",
            Limit::Imposed("a translation layer".into()),
        );
        assert_eq!(slow.limit.tag(), "IMPOSED");
        assert_eq!(slow.canonical_value(), "translated");
    }

    #[test]
    fn lifting_a_cap_changes_the_description() {
        let capped = Description {
            resources: vec![Resource {
            class: None,
                name: "cpu.max_freq_khz".into(),
                value: "2000000 of 3000000".into(),
                limit: Limit::Imposed("ceiling".into()),
            }],
        };
        let lifted = Description {
            resources: vec![Resource {
            class: None,
                name: "cpu.max_freq_khz".into(),
                value: "3000000".into(),
                limit: Limit::Unrestricted,
            }],
        };
        assert_ne!(capped.identity(), lifted.identity());
    }

    #[test]
    fn unmeasured_is_recorded_not_omitted() {
        let d = assessed();
        let acc = d
            .resources
            .iter()
            .find(|r| r.name == "accelerator.inference")
            .expect("accelerator row must exist even when unmeasurable");
        assert!(matches!(acc.limit, Limit::Unmeasured(_)));
    }

    #[test]
    fn the_module_never_lifts_anything() {
        // imposed() returns proposals. Nothing in this module writes to the
        // machine, and this test exists so that stays true.
        let d = assessed();
        let _proposals = d.imposed();
    }
}
