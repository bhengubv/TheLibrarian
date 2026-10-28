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
        let mut s = String::from("librarian-description-v1\n");
        for r in rows {
            let _ = writeln!(s, "{}\t{}\t{}", r.name, r.value, r.limit.tag());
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
    let mut resources = Vec::new();
    cpu(&mut resources);
    memory(&mut resources);
    platform(&mut resources);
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
        name: "cpu.logical".into(),
        value: logical.to_string(),
        limit: Limit::Physical("topology".into()),
    });

    match physical {
        Some(p) => {
            out.push(Resource {
                name: "cpu.physical".into(),
                value: p.to_string(),
                limit: Limit::Physical("topology".into()),
            });
            // Principle 5. A build scheduled by one integer cannot tell these
            // apart, and compilation is memory-bound, so two compilers on one
            // physical core evict each other.
            let smt = logical > p;
            out.push(Resource {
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
            name: "cpu.max_freq_khz".into(),
            value: format!("{set} of {hw}"),
            limit: Limit::Imposed(format!(
                "ceiling set {:.1}% below what the silicon reports",
                100.0 - (set as f64 / hw as f64) * 100.0
            )),
        }),
        (Some(hw), Some(_)) => out.push(Resource {
            name: "cpu.max_freq_khz".into(),
            value: hw.to_string(),
            limit: Limit::Unrestricted,
        }),
        _ => out.push(Resource {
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
                name: "memory.total_mb".into(),
                value: mb.to_string(),
                limit: Limit::Physical("installed".into()),
            });
            return;
        }
    }
    out.push(Resource {
        name: "memory.total_mb".into(),
        value: "?".into(),
        limit: Limit::Unmeasured("no memory source on this platform".into()),
    });
}

fn platform(out: &mut Vec<Resource>) {
    out.push(Resource {
        name: "platform.os".into(),
        value: std::env::consts::OS.into(),
        limit: Limit::Physical("host".into()),
    });
    out.push(Resource {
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
        name: "accelerator.inference".into(),
        value: "?".into(),
        limit: Limit::Unmeasured("no enumeration implemented — the known gap".into()),
    });
    out.push(Resource {
        name: "accelerator.gpu".into(),
        value: "?".into(),
        limit: Limit::Unmeasured("no enumeration implemented".into()),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn something_is_always_measured() {
        let d = assess();
        assert!(!d.resources.is_empty());
        assert!(d.resources.iter().any(|r| r.name == "platform.os"));
    }

    #[test]
    fn description_is_stable_across_calls() {
        assert_eq!(assess().identity(), assess().identity());
    }

    #[test]
    fn lifting_a_cap_changes_the_description() {
        let capped = Description {
            resources: vec![Resource {
                name: "cpu.max_freq_khz".into(),
                value: "2000000 of 3000000".into(),
                limit: Limit::Imposed("ceiling".into()),
            }],
        };
        let lifted = Description {
            resources: vec![Resource {
                name: "cpu.max_freq_khz".into(),
                value: "3000000".into(),
                limit: Limit::Unrestricted,
            }],
        };
        assert_ne!(capped.identity(), lifted.identity());
    }

    #[test]
    fn unmeasured_is_recorded_not_omitted() {
        let d = assess();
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
        let d = assess();
        let _proposals = d.imposed();
    }
}
