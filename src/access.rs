//! Access — what this process may use of the machine it is on.
//!
//! WHY THIS MODULE EXISTS, AND IT IS A DEFECT RATHER THAN AN IDEA.
//!
//! `assessments.rs` asks of every resource: is this limit physical, or
//! imposed? It asks that about the MACHINE. It never asked what this process
//! is allowed to reach of the machine, and the two are different numbers.
//!
//! Measured, with the control run first. This process was started under a
//! Windows affinity mask of `3` — two of eight logical processors, the mask
//! read back as 3 against a system mask of 255, so the restriction was
//! provably in force — and the assessment reported:
//!
//! ```text
//! cpu.logical   8     physical   topology
//! imposed       none found by the checks that ran
//! ```
//!
//! Eight, physical, nothing imposed, while six of the eight were unreachable.
//! That is the module's own thesis failing on its own machine: the capability
//! was bought, something in the way is withholding it, and the detector built
//! to find exactly that said the machine was unrestricted. Every layer above
//! then plans against eight — `--jobs auto` starts eight compilers on two
//! processors, a fourfold oversubscription of the thing a build is bound by.
//!
//! WHY THE ROWS ARE READINGS AND NOT FACTS. By this module's own rule an
//! identity is over what can change an output, not over what can change a
//! cost. The same source compiled under a two-processor mask produces
//! byte-identical objects; it merely takes longer. So every row here carries a
//! class and is filtered out of the canonical form, and no catalogue anywhere
//! is invalidated by this module arriving. A description version was NOT
//! minted, deliberately, and that is the reason.
//!
//! WHAT IS OURS TO LIFT AND WHAT IS NOT. A process's own affinity mask,
//! priority class and power-throttling state belong to the process: lifting
//! them changes this program and nothing else on the machine, and a child it
//! starts inherits the lift. A job object's CPU or memory cap was set by
//! whoever created the job and CANNOT be relaxed from inside it — so those
//! rows name the remedy and its owner rather than pretending. Nothing in this
//! module touches a system setting, a security setting, or another process.

use std::path::Path;

use crate::assessments::{Limit, Resource};

/// What one access limit is, once it has been found.
pub struct Lift {
    /// The row it came from.
    pub row: &'static str,
    /// What is being withheld, in one sentence.
    pub withheld: String,
    /// Whether this program can lift it for itself.
    pub ours: bool,
    /// The remedy, and whose hands it is in.
    pub remedy: String,
}

/// Every row this module produces, whether or not its probe found anything.
///
/// A probe that comes back empty still produces a row, for the reason
/// `assessments::unlooked` gives: a row that vanishes takes a question with
/// it, and a reader cannot tell a question that was answered from one that
/// was never asked.
pub const ROWS: &[&str] = &[
    "access.cpu",
    "access.cpu_rate",
    "access.memory",
    "access.priority",
    "access.throttle",
];

/// The five rows, in the order `ROWS` declares them.
pub fn rows() -> Vec<Resource> {
    let mut out = Vec::new();
    cpu_access(&mut out);
    cpu_rate(&mut out);
    memory_cap(&mut out);
    priority(&mut out);
    throttle(&mut out);
    out
}

/// Every access limit that is imposed, with its remedy and its owner.
pub fn lifts() -> Vec<Lift> {
    let mut out = Vec::new();
    for r in rows() {
        if let Limit::Imposed(_) = r.limit {
            let (ours, remedy) = remedy_for(&r.name);
            out.push(Lift {
                row: ROWS.iter().find(|n| **n == r.name).copied().unwrap_or("access.?"),
                withheld: r.value.clone(),
                ours,
                remedy: remedy.to_string(),
            });
        }
    }
    out
}

/// Whose hands each remedy is in. Separate from the row so that the report
/// and the lift cannot disagree about who owns what.
fn remedy_for(row: &str) -> (bool, &'static str) {
    match row {
        "access.cpu" => (
            true,
            "ours: this process's own affinity mask is widened to the system mask, \
and every child it starts inherits the widening",
        ),
        "access.priority" => (
            true,
            "ours on Windows, where a process may raise its own class to normal. On \
Linux lowering a positive nice value back to zero needs CAP_SYS_NICE or an \
RLIMIT_NICE that allows it, so the kernel may refuse and the refusal is reported",
        ),
        "access.throttle" => (
            true,
            "ours: the execution-speed throttle is a per-process state and is cleared \
by asking for it to be cleared",
        ),
        "access.cpu_rate" => (
            false,
            "NOT OURS. A job object's rate cap is set by whoever created the job and \
cannot be relaxed from inside it. Whoever launched this process is the owner: on \
Windows that is the parent that created the job, and under a container runtime or \
a service manager it is that runtime's own configuration",
        ),
        "access.memory" => (
            false,
            "NOT OURS. A job object or cgroup memory cap is set from outside and \
cannot be raised from inside. The owner is whoever launched this process - a \
service manager unit file, a container runtime's memory flag, or the parent",
        ),
        _ => (false, "no remedy is recorded for this row, which is a defect in this module"),
    }
}

// ------------------------------------------------------- how many processors

/// HOW MANY OF THE MACHINE'S PROCESSORS THIS PROCESS MAY ACTUALLY RUN ON.
///
/// `cpu.logical` answers how many the machine has. This answers how many are
/// reachable, and the gap between them is the finding.
///
/// THE OBVIOUS SOURCE IS THE WRONG ONE AND WAS MEASURED TO BE.
/// `std::thread::available_parallelism()` is what `cpu.logical` uses and what
/// a reader would reach for here. Under a provably-applied affinity mask of
/// two processors it returns EIGHT on this platform, so it answers the
/// machine's question and not this one. `GetProcessAffinityMask` returns both
/// masks from one call, which is the only way to report a fraction without
/// two sources that can disagree.
///
/// THE BOUND, STATED. Windows groups processors in sets of at most 64 and
/// this call reports the calling process's group. On a machine with more than
/// 64 logical processors the denominator is that group's size rather than the
/// whole machine's, which would understate the machine and never the
/// restriction. The row says so rather than leaving it to be rediscovered.
fn cpu_access(out: &mut Vec<Resource>) {
    match (reachable_cpus(), machine_cpus()) {
        (Some(allowed), Some(total)) if total > 0 => {
            let value = format!("{allowed} of {total} logical processors reachable");
            if allowed >= total {
                out.push(Resource::reading(
                    "access.cpu",
                    value,
                    "full",
                    Limit::Unrestricted,
                ));
            } else {
                let pct = (allowed as f64 / total as f64 * 100.0).round() as u64;
                out.push(Resource::reading(
                    "access.cpu",
                    value,
                    "restricted",
                    Limit::Imposed(format!(
                        "{} of this machine's {} logical processors are unreachable from \
this process, so {pct}% of the silicon the machine has is available to it. Nothing \
physical is in the way - the processors are present, powered and idle - and an \
affinity mask is a software decision somebody took. A build scheduled against \
the machine's own count oversubscribes the reachable set by {:.1}x, and every \
compiler past the first {} is competing for a processor rather than using one",
                        total - allowed,
                        total,
                        total as f64 / allowed as f64,
                        allowed,
                    )),
                ));
            }
        }
        _ => out.push(Resource::reading(
            "access.cpu",
            "?",
            "unknown",
            Limit::Unmeasured(
                "neither the set of processors this process may run on nor the \
machine's own count could be read on this platform, so the fraction cannot be \
formed. On Windows that means `GetProcessAffinityMask` failed; on Linux it means \
neither `/proc/self/status` published a `Cpus_allowed` mask nor \
`/sys/devices/system/cpu/present` a range"
                    .into(),
            ),
        )),
    }
}

#[cfg(windows)]
fn reachable_cpus() -> Option<usize> {
    let (process, _system) = affinity_masks()?;
    Some(process.count_ones() as usize)
}

#[cfg(windows)]
fn machine_cpus() -> Option<usize> {
    let (_process, system) = affinity_masks()?;
    Some(system.count_ones() as usize)
}

#[cfg(windows)]
fn affinity_masks() -> Option<(usize, usize)> {
    let mut p: usize = 0;
    let mut s: usize = 0;
    let ok = unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut p, &mut s) };
    if ok == 0 || s == 0 {
        return None;
    }
    Some((p, s))
}

/// Linux publishes the allowed set as a hex mask in `/proc/self/status`,
/// comma-separated into 32-bit words most-significant first.
///
/// The list form (`Cpus_allowed_list: 0-7`) is beside it and is NOT used: a
/// range has to be parsed into a count and a mask already is one, so the
/// shorter route is the one with fewer ways to be wrong.
#[cfg(not(windows))]
fn reachable_cpus() -> Option<usize> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    linux_text::reachable_in_status(&text)
}

/// The machine's own count, from the kernel's list of processors that are
/// present. `/proc/cpuinfo` would also answer it; `present` is one line and
/// one range rather than a block per processor.
#[cfg(not(windows))]
fn machine_cpus() -> Option<usize> {
    let text = std::fs::read_to_string("/sys/devices/system/cpu/present").ok()?;
    linux_text::cpus_in_present(&text)
}

// ------------------------------------------------------------ a rate ceiling

/// A CEILING ON HOW MUCH PROCESSOR TIME THIS PROCESS MAY HAVE, WHICH IS A
/// DIFFERENT LIMIT FROM HOW MANY PROCESSORS IT CAN SEE.
///
/// A process can be allowed every processor on the machine and still be held
/// to a fraction of one. Windows does it with a job object's rate control and
/// Linux with a cgroup quota, and a build under either runs at a speed that
/// has nothing to do with the hardware it is on.
///
/// Both are read without naming a container runtime, deliberately. The
/// question is whether a cap is in force, not what put it there.
#[cfg(windows)]
fn cpu_rate(out: &mut Vec<Resource>) {
    // JobObjectCpuRateControlInformation. A null job handle asks about the
    // job this process is in, and fails when it is in none - which is the
    // common and unrestricted case, not an error.
    const CLASS: u32 = 15;
    const ENABLE: u32 = 0x1;
    const HARD_CAP: u32 = 0x4;
    const MIN_MAX: u32 = 0x10;
    let mut buf = [0u8; 8];
    let mut got: u32 = 0;
    let ok = unsafe {
        QueryInformationJobObject(0, CLASS, buf.as_mut_ptr(), buf.len() as u32, &mut got)
    };
    if ok == 0 || (got as usize) < buf.len() {
        out.push(Resource::reading(
            "access.cpu_rate",
            "uncapped",
            "full",
            Limit::Unrestricted,
        ));
        return;
    }
    let flags = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    if flags & ENABLE == 0 {
        out.push(Resource::reading(
            "access.cpu_rate",
            "uncapped",
            "full",
            Limit::Unrestricted,
        ));
        return;
    }
    // The second word is a union. Under MIN_MAX it is two 16-bit rates and
    // the maximum is the ceiling; otherwise it is one rate in hundredths of a
    // percent of the machine's total processor time.
    let pct = if flags & MIN_MAX != 0 {
        u16::from_le_bytes([buf[6], buf[7]]) as f64 / 100.0
    } else {
        u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as f64 / 100.0
    };
    let hard = if flags & HARD_CAP != 0 {
        "a hard cap, so the cycles are refused rather than merely deprioritised"
    } else {
        "a soft cap, so the cycles are given up when something else wants them"
    };
    out.push(Resource::reading(
        "access.cpu_rate",
        format!("capped at {pct}% of the machine's processor time"),
        "capped",
        Limit::Imposed(format!(
            "a job object holds this process to {pct}% of the machine's total processor \
time - {hard}. The processors are present and the mask may well allow all of them; \
this is a ceiling on the time, so a build here runs at a speed that is a decision \
rather than a property of the hardware"
        )),
    ));
}

#[cfg(not(windows))]
fn cpu_rate(out: &mut Vec<Resource>) {
    match cgroup_cpu_quota() {
        Some((quota, period)) => {
            let pct = quota / period * 100.0;
            out.push(Resource::reading(
                "access.cpu_rate",
                format!("capped at {:.1}% of one processor's time", pct),
                "capped",
                Limit::Imposed(format!(
                    "a cgroup quota holds this process to {quota} microseconds of \
processor time in every {period} - {:.2} of one processor. The processors are \
present and may all be reachable; this is a ceiling on the time, so a build here \
runs at a speed that is a decision rather than a property of the hardware",
                    quota / period
                )),
            ));
        }
        None => out.push(Resource::reading(
            "access.cpu_rate",
            "uncapped",
            "full",
            Limit::Unrestricted,
        )),
    }
}

/// The cgroup this process is in, version 2 first and version 1 after it.
///
/// Returns the quota and the period in microseconds, or `None` where there is
/// no quota - which `cpu.max` spells `max` and the version 1 files spell
/// `-1`.
#[cfg(not(windows))]
fn cgroup_cpu_quota() -> Option<(f64, f64)> {
    for dir in cgroup_dirs() {
        if let Ok(text) = std::fs::read_to_string(dir.join("cpu.max")) {
            return linux_text::quota_in_cpu_max(&text);
        }
        let q = std::fs::read_to_string(dir.join("cpu.cfs_quota_us"));
        let p = std::fs::read_to_string(dir.join("cpu.cfs_period_us"));
        if let (Ok(qt), Ok(pt)) = (q, p) {
            return linux_text::quota_in_v1(&qt, &pt);
        }
    }
    None
}

/// Where to look for this process's own cgroup files. The unified hierarchy
/// puts the path in `/proc/self/cgroup` after `0::`; the controller mount is
/// also tried directly, because a container often shows the root there.
#[cfg(not(windows))]
fn cgroup_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(text) = std::fs::read_to_string("/proc/self/cgroup") {
        for (unified, path) in linux_text::cgroup_paths_in(&text) {
            let root = if unified {
                Path::new("/sys/fs/cgroup")
            } else {
                Path::new("/sys/fs/cgroup/cpu")
            };
            dirs.push(root.join(path));
        }
    }
    // The roots last. Under cgroup v2 the root has no `cpu.max` at all -
    // measured on this machine, where `init.scope` has one and
    // `/sys/fs/cgroup` does not - so the child has to be looked at first or
    // every machine reads `uncapped`.
    dirs.push(Path::new("/sys/fs/cgroup").to_path_buf());
    dirs.push(Path::new("/sys/fs/cgroup/cpu").to_path_buf());
    dirs
}

// --------------------------------------------------------- a memory ceiling

/// A CEILING ON MEMORY, WHICH DECIDES WHETHER A UNIT CAN BE COMPILED AT ALL.
///
/// Unlike every other row here this one can change an OUTPUT rather than a
/// cost: a compiler that cannot allocate does not produce a slower object, it
/// produces no object. It is still a reading rather than a fact, because the
/// ceiling belongs to the launcher and not to the machine, and a catalogue
/// must not miss on every unit because a service manager was reconfigured.
#[cfg(windows)]
fn memory_cap(out: &mut Vec<Resource>) {
    // JobObjectExtendedLimitInformation. The basic limit block is 64 bytes on
    // x86-64, the IO counters 48 after it, and the two memory ceilings follow
    // at 112 and 120. Read at explicit offsets and range-checked, which is
    // the rule `assessments::logical_processor_info` set for this kind of
    // buffer: a wrong offset must produce nothing rather than a number.
    const CLASS: u32 = 9;
    const LIMIT_PROCESS_MEMORY: u32 = 0x0000_0100;
    const LIMIT_JOB_MEMORY: u32 = 0x0000_0200;
    let mut buf = [0u8; 144];
    let mut got: u32 = 0;
    let ok = unsafe {
        QueryInformationJobObject(0, CLASS, buf.as_mut_ptr(), buf.len() as u32, &mut got)
    };
    if ok == 0 || (got as usize) < buf.len() {
        out.push(Resource::reading(
            "access.memory",
            "uncapped",
            "full",
            Limit::Unrestricted,
        ));
        return;
    }
    let flags = u32::from_le_bytes([buf[16], buf[17], buf[18], buf[19]]);
    let at64 = |i: usize| {
        u64::from_le_bytes([
            buf[i], buf[i + 1], buf[i + 2], buf[i + 3],
            buf[i + 4], buf[i + 5], buf[i + 6], buf[i + 7],
        ])
    };
    let cap = if flags & LIMIT_PROCESS_MEMORY != 0 {
        Some(("this process", at64(112)))
    } else if flags & LIMIT_JOB_MEMORY != 0 {
        Some(("every process in this job together", at64(120)))
    } else {
        None
    };
    match cap {
        Some((whose, bytes)) if bytes > 0 => {
            let mb = bytes / (1024 * 1024);
            out.push(Resource::reading(
                "access.memory",
                format!("capped at {mb} MB for {whose}"),
                "capped",
                Limit::Imposed(format!(
                    "a job object holds {whose} to {mb} MB. This is the one access row \
that can change an output rather than a cost: a compiler that cannot allocate \
produces no object at all, so a unit too large for this ceiling fails here and \
succeeds on the same machine outside the job"
                )),
            ));
        }
        _ => out.push(Resource::reading(
            "access.memory",
            "uncapped",
            "full",
            Limit::Unrestricted,
        )),
    }
}

#[cfg(not(windows))]
fn memory_cap(out: &mut Vec<Resource>) {
    for dir in cgroup_dirs() {
        for name in ["memory.max", "memory.limit_in_bytes"] {
            let Ok(text) = std::fs::read_to_string(dir.join(name)) else {
                continue;
            };
            let Some(bytes) = linux_text::ceiling_in_memory_max(&text, installed_bytes())
            else {
                out.push(Resource::reading(
                    "access.memory",
                    "uncapped",
                    "full",
                    Limit::Unrestricted,
                ));
                return;
            };
            let mb = bytes / (1024 * 1024);
            out.push(Resource::reading(
                "access.memory",
                format!("capped at {mb} MB by a cgroup"),
                "capped",
                Limit::Imposed(format!(
                    "a cgroup holds this process to {mb} MB. This is the one access row \
that can change an output rather than a cost: a compiler that cannot allocate \
produces no object at all, so a unit too large for this ceiling fails here and \
succeeds on the same machine outside the cgroup"
                )),
            ));
            return;
        }
    }
    out.push(Resource::reading(
        "access.memory",
        "uncapped",
        "full",
        Limit::Unrestricted,
    ));
}

#[cfg(not(windows))]
fn installed_bytes() -> u64 {
    match std::fs::read_to_string("/proc/meminfo") {
        Ok(text) => linux_text::bytes_in_meminfo(&text),
        Err(_) => 0,
    }
}

// ------------------------------------------------------------ the scheduler

/// WHERE THIS PROCESS SITS IN THE SCHEDULER'S QUEUE.
///
/// A process below normal gets a processor only when nothing above it wants
/// one. On an idle machine that costs nothing and the row says so; under any
/// load at all it is a cap, and it is the cap most often applied by accident
/// — a build started from a tool that lowers its children, a service unit
/// with a nice value nobody revisited.
#[cfg(windows)]
fn priority(out: &mut Vec<Resource>) {
    const IDLE: u32 = 0x0000_0040;
    const BELOW_NORMAL: u32 = 0x0000_4000;
    const NORMAL: u32 = 0x0000_0020;
    const ABOVE_NORMAL: u32 = 0x0000_8000;
    const HIGH: u32 = 0x0000_0080;
    const REALTIME: u32 = 0x0000_0100;
    let class = unsafe { GetPriorityClass(GetCurrentProcess()) };
    let name = match class {
        IDLE => "idle",
        BELOW_NORMAL => "below normal",
        NORMAL => "normal",
        ABOVE_NORMAL => "above normal",
        HIGH => "high",
        REALTIME => "realtime",
        0 => {
            out.push(Resource::reading(
                "access.priority",
                "?",
                "unknown",
                Limit::Unmeasured(
                    "`GetPriorityClass` failed on this process, which it does not do \
for a handle the caller owns, so this is recorded rather than explained"
                        .into(),
                ),
            ));
            return;
        }
        other => {
            out.push(Resource::reading(
                "access.priority",
                format!("class {other:#x}"),
                "unknown",
                Limit::Unmeasured(
                    "the platform reported a priority class this module does not have a \
name for. The number is printed rather than guessed at"
                        .into(),
                ),
            ));
            return;
        }
    };
    if class == IDLE || class == BELOW_NORMAL {
        out.push(Resource::reading(
            "access.priority",
            name,
            "lowered",
            Limit::Imposed(format!(
                "this process runs at {name} priority, so it is given a processor only \
when nothing at normal priority wants one. On an idle machine that costs nothing \
and under any load it is a ceiling - and it is a ceiling nobody chose for this \
work, because a priority class is inherited from whatever started the process"
            )),
        ));
    } else {
        out.push(Resource::reading(
            "access.priority",
            name,
            "normal or above",
            Limit::Unrestricted,
        ));
    }
}

#[cfg(not(windows))]
fn priority(out: &mut Vec<Resource>) {
    match nice_value() {
        Some(n) if n > 0 => out.push(Resource::reading(
            "access.priority",
            format!("nice {n}"),
            "lowered",
            Limit::Imposed(format!(
                "this process runs at nice {n}, so the scheduler gives it a processor \
only when nothing at a lower nice value wants one. On an idle machine that costs \
nothing and under any load it is a ceiling - and a nice value is inherited from \
whatever started the process, so it is a ceiling nobody chose for this work"
            )),
        )),
        Some(n) => out.push(Resource::reading(
            "access.priority",
            format!("nice {n}"),
            "normal or above",
            Limit::Unrestricted,
        )),
        None => out.push(Resource::reading(
            "access.priority",
            "?",
            "unknown",
            Limit::Unmeasured(
                "`/proc/self/stat` could not be read or did not hold the nice field \
where this module expects it"
                    .into(),
            ),
        )),
    }
}

/// The nice value is field 19 of `/proc/self/stat`, counted from the closing
/// bracket of the command name because the name itself may hold spaces -
/// which is the rule `assessments::thread_cpu_nanos` already follows for the
/// two clock fields in the same line.
#[cfg(not(windows))]
fn nice_value() -> Option<i64> {
    let text = std::fs::read_to_string("/proc/self/stat").ok()?;
    linux_text::nice_in_stat(&text)
}

// -------------------------------------------------------- the speed throttle

/// WHETHER THE PLATFORM IS DELIBERATELY RUNNING THIS PROCESS SLOWLY.
///
/// Windows can mark a process for efficiency rather than speed: it is then
/// put on the slowest cores the part has and held at a low frequency,
/// whatever the machine is doing. It is the cleanest imposed limit on this
/// platform because nothing about it is physical and nothing about it is
/// visible — the cores are present, the frequency is available, and the
/// process is simply not given either.
///
/// THE ENTRY POINT IS RESOLVED AT RUN TIME AND NOT LINKED.
/// `GetProcessInformation` is a Windows 8 export and the throttling class it
/// answers is newer than that. An import that does not resolve stops the
/// whole binary from starting, which is a catastrophic failure mode for one
/// row — so the symbol is looked up, and an absence becomes a measurement
/// with its route named, which is this project's rule for a question the
/// platform will not answer.
#[cfg(windows)]
fn throttle(out: &mut Vec<Resource>) {
    const CLASS: u32 = 4; // ProcessPowerThrottling
    const EXECUTION_SPEED: u32 = 0x1;
    let Some(f) = get_process_information() else {
        out.push(Resource::reading(
            "access.throttle",
            "?",
            "unknown",
            Limit::Unmeasured(
                "`GetProcessInformation` is not exported by this platform's kernel32, \
so whether the execution-speed throttle is in force cannot be read. The route is a \
platform new enough to publish it; the symbol is looked up rather than linked \
precisely so that this is one unanswered row instead of a binary that will not start"
                    .into(),
            ),
        ));
        return;
    };
    // PROCESS_POWER_THROTTLING_STATE: Version, ControlMask, StateMask. The
    // version goes in before the call - the platform is being asked about a
    // versioned structure and a zero there is not a version it knows.
    let mut state: [u32; 3] = [1, 0, 0];
    let ok = unsafe {
        f(
            GetCurrentProcess(),
            CLASS,
            state.as_mut_ptr() as *mut u8,
            (state.len() * 4) as u32,
        )
    };
    // A FAILED READ IS NOT AN ABSENCE OF A THROTTLE, AND THE FIRST VERSION OF
    // THIS SAID IT WAS.
    //
    // It reported `not throttled` whenever the call failed, which is a false
    // negative wearing a measurement's clothes - and the control caught it
    // within a minute: `--control throttle` set the throttle, the row read
    // `not throttled`, and nothing in the output said the question had not
    // been answered. Exactly the shape this project calls a false pass.
    if ok == 0 {
        out.push(Resource::reading(
            "access.throttle",
            "?",
            "unknown",
            Limit::Unmeasured(format!(
                "`GetProcessInformation` refused the ProcessPowerThrottling class for \
this process with error {}. The symbol is exported, so the class rather than the call \
is what this platform will not answer - and an unanswered question is recorded as one \
rather than reported as an absence of a throttle",
                unsafe { GetLastError() }
            )),
        ));
        return;
    }
    let controlled = state[1] & EXECUTION_SPEED != 0;
    let throttled = state[2] & EXECUTION_SPEED != 0;
    if controlled && throttled {
        out.push(Resource::reading(
            "access.throttle",
            "execution speed throttled",
            "throttled",
            Limit::Imposed(
                "the platform has this process marked for efficiency rather than speed, \
so it is scheduled onto the slowest cores the part has and held at a low frequency \
whatever else the machine is doing. Nothing physical is in the way: the cores are \
present and the frequency is available, and this process is given neither"
                    .into(),
            ),
        ));
    } else {
        out.push(Resource::reading(
            "access.throttle",
            "not throttled",
            "full",
            Limit::Unrestricted,
        ));
    }
}

#[cfg(not(windows))]
fn throttle(out: &mut Vec<Resource>) {
    out.push(Resource::reading(
        "access.throttle",
        "no such mechanism here",
        "full",
        Limit::Unrestricted,
    ));
}

// ------------------------------------------------------------- lifting them

/// What one lift did, measured rather than asserted.
pub struct Applied {
    pub row: &'static str,
    /// What happened, in one sentence a person reads.
    pub outcome: String,
    /// Whether the row reads unrestricted afterwards. The gate reads this.
    pub lifted: bool,
}

/// Lift every access limit that is ours to lift, for this process.
///
/// A child started afterwards inherits the affinity mask and the priority
/// class, which is what makes this worth doing at all: the lift is applied
/// once and the build that follows it runs unrestricted.
///
/// NOTHING OUTSIDE THIS PROCESS IS TOUCHED. No system setting, no security
/// setting, no other process. A cap this process did not set on itself and
/// cannot clear is reported with its owner instead, by `lifts`.
pub fn apply() -> Vec<Applied> {
    let mut done = Vec::new();
    for l in lifts() {
        if !l.ours {
            done.push(Applied {
                row: l.row,
                outcome: format!("not ours to lift - {}", l.remedy),
                lifted: false,
            });
            continue;
        }
        let outcome = match l.row {
            "access.cpu" => widen_affinity(),
            "access.priority" => raise_priority(),
            "access.throttle" => clear_throttle(),
            other => Err(format!("no lift is implemented for {other}")),
        };
        let after = rows();
        let lifted = after
            .iter()
            .find(|r| r.name == l.row)
            .map(|r| !matches!(r.limit, Limit::Imposed(_)))
            .unwrap_or(false);
        done.push(Applied {
            row: l.row,
            outcome: match outcome {
                Ok(s) => s,
                Err(e) => format!("refused: {e}"),
            },
            lifted,
        });
    }
    done
}

#[cfg(windows)]
fn widen_affinity() -> Result<String, String> {
    let (before, system) = affinity_masks().ok_or("the masks could not be read")?;
    if unsafe { SetProcessAffinityMask(GetCurrentProcess(), system) } == 0 {
        return Err("the platform refused to widen this process's affinity mask".into());
    }
    Ok(format!(
        "the affinity mask went from {} to {} reachable processors, and every child \
started from here inherits that",
        before.count_ones(),
        system.count_ones()
    ))
}

#[cfg(not(windows))]
fn widen_affinity() -> Result<String, String> {
    let total = machine_cpus().ok_or("the machine's processor count could not be read")?;
    let before = reachable_cpus().unwrap_or(0);
    // A set of 1024 processors, which is what glibc's own default is, so the
    // length passed is the length the kernel expects for that set.
    let words = (total + 63) / 64;
    let mut mask = vec![0u64; words.max(1)];
    for i in 0..total {
        mask[i / 64] |= 1u64 << (i % 64);
    }
    let rc = unsafe { sched_setaffinity(0, words.max(1) * 8, mask.as_ptr()) };
    if rc != 0 {
        return Err("the kernel refused `sched_setaffinity` for this process".into());
    }
    Ok(format!(
        "the allowed set went from {before} to {total} reachable processors, and every \
child started from here inherits that"
    ))
}

#[cfg(windows)]
fn raise_priority() -> Result<String, String> {
    const NORMAL: u32 = 0x0000_0020;
    if unsafe { SetPriorityClass(GetCurrentProcess(), NORMAL) } == 0 {
        return Err("the platform refused to raise this process's priority class".into());
    }
    Ok("the priority class is normal, and every child started from here inherits it".into())
}

#[cfg(not(windows))]
fn raise_priority() -> Result<String, String> {
    // PRIO_PROCESS, this process, nice 0. Lowering a nice value is privileged
    // unless RLIMIT_NICE allows it, so a refusal here is the expected answer
    // on an ordinary account and is reported as one.
    let rc = unsafe { setpriority(0, 0, 0) };
    if rc != 0 {
        return Err(
            "the kernel refused to lower the nice value, which needs CAP_SYS_NICE or an \
RLIMIT_NICE that allows it. The owner is whoever launched this process"
                .into(),
        );
    }
    Ok("the nice value is 0, and every child started from here inherits it".into())
}

#[cfg(windows)]
fn clear_throttle() -> Result<String, String> {
    const CLASS: u32 = 4;
    const EXECUTION_SPEED: u32 = 0x1;
    let f = set_process_information()
        .ok_or("`SetProcessInformation` is not exported by this platform's kernel32")?;
    // Version 1, control the execution-speed bit, and leave its state clear:
    // that is how the platform is told to stop throttling rather than to
    // start.
    let mut state: [u32; 3] = [1, EXECUTION_SPEED, 0];
    if unsafe { f(GetCurrentProcess(), CLASS, state.as_mut_ptr() as *mut u8, 12) } == 0 {
        return Err("the platform refused to clear the execution-speed throttle".into());
    }
    Ok("the execution-speed throttle is cleared for this process".into())
}

#[cfg(not(windows))]
fn clear_throttle() -> Result<String, String> {
    Err("this platform has no per-process execution-speed throttle to clear".into())
}

// ------------------------------------------------- what the lift is worth

/// WHAT A LIFT ACTUALLY BOUGHT, BY RUNNING WORK RATHER THAN BY ARITHMETIC.
///
/// A lift that changes a row and not the machine's behaviour is not a lift.
/// So the same workload is run before and after: as many threads as the
/// MACHINE has processors, each doing dependent integer arithmetic for a
/// fixed stretch of time, and the figure is the total iterations they got
/// through.
///
/// The threads are sized to the machine and not to the reachable set on
/// purpose. That is what a build scheduled against `cpu.logical` does, so the
/// before figure is what the oversubscription actually costs and not a
/// tidier number measured by a program that already knew about the cap.
///
/// Dependent arithmetic, because an independent loop is turned into vector
/// work by the optimiser and then measures the vector units rather than the
/// scheduler. Each iteration needs the previous one's result.
pub fn throughput(millis: u64) -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let threads = machine_cpus().unwrap_or(1).max(1);
    let total = Arc::new(AtomicU64::new(0));
    let window = Duration::from_millis(millis);
    let mut handles = Vec::new();
    for t in 0..threads {
        let total = Arc::clone(&total);
        handles.push(std::thread::spawn(move || {
            let start = Instant::now();
            let mut n = 0u64;
            let mut x = 0x9e37_79b9_7f4a_7c15u64 ^ t as u64;
            while start.elapsed() < window {
                // A block between clock reads, because asking the clock every
                // iteration measures the clock.
                for _ in 0..4096 {
                    x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    x ^= x >> 29;
                }
                n += 4096;
            }
            std::hint::black_box(x);
            total.fetch_add(n, Ordering::Relaxed);
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    total.load(Ordering::Relaxed)
}

// ------------------------------------------------------- the positive control

/// Put one of these limits in force against this process, so that the
/// detector can be asked whether it notices.
///
/// WHY THE CONTROL IS IN THE PRODUCT AND NOT IN THE HARNESS. The two caps
/// below are read through `QueryInformationJobObject` with a null job handle,
/// which asks about the job THE CALLING PROCESS IS IN. Nothing outside the
/// process can arrange that for it without a parent that creates a job,
/// spawns a child, assigns it and then releases it to measure - four
/// operations with a race in the middle. A process can create a job and
/// assign itself in three calls with no race at all, and it exits a moment
/// later taking the job with it.
#[cfg(windows)]
fn impose_for_control(what: &str) -> Result<(), String> {
    const CPU_RATE_CLASS: u32 = 15;
    const EXTENDED_LIMIT_CLASS: u32 = 9;
    const ENABLE: u32 = 0x1;
    const HARD_CAP: u32 = 0x4;
    const LIMIT_PROCESS_MEMORY: u32 = 0x0000_0100;
    const EXECUTION_SPEED: u32 = 0x1;

    match what {
        "throttle" => {
            let f = set_process_information()
                .ok_or("`SetProcessInformation` is not exported by this kernel32")?;
            // Version 1, control the execution-speed bit, and SET it - the
            // opposite of the lift, which clears the same bit.
            let mut state: [u32; 3] = [1, EXECUTION_SPEED, EXECUTION_SPEED];
            if unsafe { f(GetCurrentProcess(), 4, state.as_mut_ptr() as *mut u8, 12) } == 0 {
                return Err("the platform refused to throttle this process".into());
            }
            Ok(())
        }
        "cpu-rate" => {
            let job = new_job()?;
            // 20% of the machine's total processor time, as a hard cap, in
            // hundredths of a percent.
            let mut info = [0u8; 8];
            info[0..4].copy_from_slice(&(ENABLE | HARD_CAP).to_le_bytes());
            info[4..8].copy_from_slice(&2000u32.to_le_bytes());
            if unsafe { SetInformationJobObject(job, CPU_RATE_CLASS, info.as_mut_ptr(), 8) } == 0 {
                return Err("the platform refused a rate cap on a job this process created".into());
            }
            assign_self(job)
        }
        "memory" => {
            let job = new_job()?;
            // 512 MB per process. Far above anything this run allocates, so
            // the control proves the row rather than killing the process -
            // and the row's own note is about a unit too large for a ceiling,
            // which is a different measurement from this one.
            let mut info = [0u8; 144];
            info[16..20].copy_from_slice(&LIMIT_PROCESS_MEMORY.to_le_bytes());
            info[112..120].copy_from_slice(&(512u64 * 1024 * 1024).to_le_bytes());
            if unsafe { SetInformationJobObject(job, EXTENDED_LIMIT_CLASS, info.as_mut_ptr(), 144) }
                == 0
            {
                return Err("the platform refused a memory cap on a job this process created".into());
            }
            assign_self(job)
        }
        other => Err(format!(
            "`--control` takes one of cpu-rate, memory or throttle; `{other}` is none of them. \
The affinity and priority rows are controlled from outside instead, because a process \
that widens its own mask cannot then prove it noticed a narrow one"
        )),
    }
}

#[cfg(windows)]
fn new_job() -> Result<isize, String> {
    let job = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
    if job == 0 {
        return Err("the platform refused to create a job object".into());
    }
    Ok(job)
}

#[cfg(windows)]
fn assign_self(job: isize) -> Result<(), String> {
    if unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) } == 0 {
        return Err(
            "the platform refused to assign this process to the job it just created. Nested \
jobs need Windows 8 or later, so on anything older this control cannot run and the row \
it proves is therefore untested rather than passing"
                .into(),
        );
    }
    Ok(())
}

/// On Linux the two caps are a cgroup's, and writing to another process's
/// cgroup files is a change to the machine rather than to this process.
///
/// So the control is not available here and says so, which is the honest
/// answer: a row proved on one platform and unproved on the other is not a
/// row proved everywhere. The route is a harness that creates a cgroup and
/// launches the binary inside it, which is a different kind of harness from
/// anything in this tree.
#[cfg(not(windows))]
fn impose_for_control(_what: &str) -> Result<(), String> {
    Err(
        "`--control` is implemented on Windows only. On Linux the rate and memory caps \
are a cgroup's, and a process cannot put itself into a cgroup without writing to files \
that belong to the machine rather than to it. The route is a harness that creates the \
cgroup and launches this binary inside it"
            .into(),
    )
}

// ------------------------------------------------------------------- Windows

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(attrs: *mut std::ffi::c_void, name: *const u16) -> isize;
    fn SetInformationJobObject(job: isize, class: u32, info: *mut u8, len: u32) -> i32;
    fn AssignProcessToJobObject(job: isize, process: isize) -> i32;
    fn GetCurrentProcess() -> isize;
    fn GetLastError() -> u32;
    fn GetProcessAffinityMask(h: isize, process: *mut usize, system: *mut usize) -> i32;
    fn SetProcessAffinityMask(h: isize, mask: usize) -> i32;
    fn GetPriorityClass(h: isize) -> u32;
    fn SetPriorityClass(h: isize, class: u32) -> i32;
    fn QueryInformationJobObject(
        job: isize,
        class: u32,
        info: *mut u8,
        len: u32,
        returned: *mut u32,
    ) -> i32;
    // `c_char` AND NOT `u8`, BECAUSE THESE TWO ARE DECLARED ELSEWHERE IN
    // THIS CRATE. `gpu.rs` and `libclang.rs` both resolve symbols at run
    // time and both spell the name `*const c_char`. Two declarations of one
    // extern symbol with different signatures is a warning rustc is right to
    // emit: these two are the same width, so nothing would have gone wrong,
    // and a crate that accumulates benign clashes cannot see a real one.
    fn LoadLibraryA(name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    fn GetProcAddress(
        lib: *mut std::ffi::c_void,
        name: *const std::ffi::c_char,
    ) -> *mut std::ffi::c_void;
}

#[cfg(windows)]
type ProcessInfoFn = unsafe extern "system" fn(isize, u32, *mut u8, u32) -> i32;

/// The two newer entry points, looked up once each.
///
/// `gpu.rs` resolves OpenCL the same way and for the same reason: a symbol
/// that may not be there must not be a link-time dependency of the whole
/// program.
#[cfg(windows)]
fn kernel32_symbol(name: &[u8]) -> Option<*mut std::ffi::c_void> {
    use std::sync::OnceLock;
    static LIB: OnceLock<usize> = OnceLock::new();
    let lib = *LIB.get_or_init(|| unsafe { LoadLibraryA(b"kernel32.dll\0".as_ptr() as *const std::ffi::c_char) } as usize);
    if lib == 0 {
        return None;
    }
    let p = unsafe { GetProcAddress(
        lib as *mut std::ffi::c_void,
        name.as_ptr() as *const std::ffi::c_char,
    ) };
    if p.is_null() {
        None
    } else {
        Some(p)
    }
}

#[cfg(windows)]
fn get_process_information() -> Option<ProcessInfoFn> {
    kernel32_symbol(b"GetProcessInformation\0")
        .map(|p| unsafe { std::mem::transmute::<*mut std::ffi::c_void, ProcessInfoFn>(p) })
}

#[cfg(windows)]
fn set_process_information() -> Option<ProcessInfoFn> {
    kernel32_symbol(b"SetProcessInformation\0")
        .map(|p| unsafe { std::mem::transmute::<*mut std::ffi::c_void, ProcessInfoFn>(p) })
}

// ------------------------------------------------- reading what Linux publishes
//
// THE PARSING IS SEPARATED FROM THE FILES, AND THE REASON IS THAT NONE OF IT
// HAD EVER RUN.
//
// Every Linux branch in this module was written, compiled under `cfg`, and
// never executed once - the same shape as this project's own declared gap
// about `crate::gpu`'s Linux loader branch, which "compiles under cfg and has
// never loaded a library". There is no Rust toolchain in the distro on this
// machine and installing one is a change to a build environment, which is not
// ours to make unasked. So the half of this that can be proved anywhere is
// made provable anywhere: these functions take the TEXT a `/proc` or cgroup
// file holds and are compiled on both platforms, so the tests below run on
// the Windows host and exercise the real parsing.
//
// THE FIXTURES ARE CAPTURED AND NOT INVENTED. Every string in those tests was
// read out of Ubuntu-24.04 on this machine, including the restricted ones:
// `taskset -c 0,1` really does make `/proc/self/status` say `Cpus_allowed:
// 03` against `ff`, and `nice -n 10` really does move field 17 of
// `/proc/self/stat`. A fixture an author wrote from memory of a file format
// tests the author's memory.
//
// WHAT THIS STILL DOES NOT PROVE, stated rather than left to be found: that
// the files are at these paths on every Linux, and that `sched_setaffinity`
// and `setpriority` do what their manual pages say when called from here.
// Both need the binary to run on Linux. The rows report what they measured
// either way, and `tools/hostages.sh` reports every one of them UNASKED on a
// platform where the controls cannot be applied, which fails the run - a
// machine that cannot ask these questions must not be the greenest.
pub(crate) mod linux_text {
    /// How many processors a `Cpus_allowed:` mask names.
    ///
    /// The mask is hexadecimal, comma-separated into 32-bit words with the
    /// most significant first. The `Cpus_allowed_list:` line beside it says
    /// the same thing as ranges and is deliberately NOT used: a range has to
    /// be parsed into a count and a mask already is one, so the shorter route
    /// has fewer ways to be wrong.
    pub fn reachable_in_status(text: &str) -> Option<usize> {
        let line = text.lines().find(|l| l.starts_with("Cpus_allowed:"))?;
        bits_in_mask(line.split(':').nth(1)?.trim())
    }

    pub fn bits_in_mask(mask: &str) -> Option<usize> {
        if mask.is_empty() {
            return None;
        }
        let mut bits = 0usize;
        for word in mask.split(',') {
            let w = u32::from_str_radix(word.trim(), 16).ok()?;
            bits += w.count_ones() as usize;
        }
        Some(bits)
    }

    /// How many processors `/sys/devices/system/cpu/present` names.
    /// A comma-separated list of single indices and inclusive ranges.
    pub fn cpus_in_present(text: &str) -> Option<usize> {
        let mut n = 0usize;
        for part in text.trim().split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let mut ends = part.split('-');
            let lo: usize = ends.next()?.trim().parse().ok()?;
            match ends.next() {
                Some(hi) => {
                    let hi: usize = hi.trim().parse().ok()?;
                    if hi < lo {
                        return None;
                    }
                    n += hi - lo + 1;
                }
                None => n += 1,
            }
        }
        if n == 0 {
            None
        } else {
            Some(n)
        }
    }

    /// The quota and period a cgroup v2 `cpu.max` holds, in microseconds, or
    /// `None` where there is no ceiling.
    ///
    /// `max 100000` is what an unrestricted cgroup says and is what this
    /// machine's `init.scope` really holds; `200000 100000` is two
    /// processors' worth.
    pub fn quota_in_cpu_max(text: &str) -> Option<(f64, f64)> {
        let mut f = text.split_whitespace();
        let quota = f.next()?;
        let period: f64 = f.next().unwrap_or("100000").parse().ok()?;
        if quota == "max" || period <= 0.0 {
            return None;
        }
        let quota: f64 = quota.parse().ok()?;
        if quota <= 0.0 {
            return None;
        }
        Some((quota, period))
    }

    /// The same for cgroup v1's pair of files, where no ceiling is `-1`.
    pub fn quota_in_v1(quota: &str, period: &str) -> Option<(f64, f64)> {
        let quota: f64 = quota.trim().parse().ok()?;
        let period: f64 = period.trim().parse().ok()?;
        if quota <= 0.0 || period <= 0.0 {
            return None;
        }
        Some((quota, period))
    }

    /// A memory ceiling, or `None` where there is none.
    ///
    /// Version 2 writes the word `max`. Version 1 writes a sentinel close to
    /// `u64::MAX`, so a ceiling at or above what the machine holds is no
    /// ceiling - which is why the installed figure is a parameter rather than
    /// read in here.
    pub fn ceiling_in_memory_max(text: &str, installed: u64) -> Option<u64> {
        let t = text.trim();
        if t == "max" {
            return None;
        }
        let bytes: u64 = t.parse().ok()?;
        if bytes == 0 || (installed > 0 && bytes >= installed) {
            return None;
        }
        Some(bytes)
    }

    /// This process's nice value, from `/proc/self/stat`.
    ///
    /// Counted from the CLOSING BRACKET of the command name, because the name
    /// is in brackets and may hold spaces - the rule
    /// `crate::assessments::thread_cpu_nanos` already follows for the two
    /// clock fields in the same line. After that bracket the nice value is
    /// index 16, which was confirmed against a captured line rather than
    /// counted off a manual page: `nice -n 10` moves it from 0 to 10 and
    /// moves the priority beside it from 20 to 30.
    pub fn nice_in_stat(text: &str) -> Option<i64> {
        let rest = &text[text.rfind(')')? + 1..];
        let f: Vec<&str> = rest.split_whitespace().collect();
        f.get(16)?.parse().ok()
    }

    /// The cgroup paths `/proc/self/cgroup` names, as directory suffixes.
    ///
    /// A unified-hierarchy line is `0::/init.scope` - an empty controller
    /// field - and a version 1 line names its controllers. THE CHILD CGROUP
    /// IS WHERE THE LIMITS ARE: cgroup v2 gives the root no `cpu.max` at all,
    /// measured on this machine, so a reader that looked only at
    /// `/sys/fs/cgroup` would find nothing on every machine and report
    /// `uncapped` forever.
    pub fn cgroup_paths_in(text: &str) -> Vec<(bool, String)> {
        let mut out = Vec::new();
        for line in text.lines() {
            let mut f = line.split(':');
            let _id = f.next();
            let controllers = f.next().unwrap_or("");
            let path = f.next().unwrap_or("").trim_start_matches('/').to_string();
            if controllers.is_empty() {
                out.push((true, path));
            } else if controllers.split(',').any(|c| c == "cpu") {
                out.push((false, path));
            }
        }
        out
    }

    /// Installed memory in bytes, from `/proc/meminfo`'s first line.
    pub fn bytes_in_meminfo(text: &str) -> u64 {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                if let Some(kb) = rest.split_whitespace().next() {
                    if let Ok(v) = kb.parse::<u64>() {
                        return v * 1024;
                    }
                }
            }
        }
        0
    }
}

// --------------------------------------------------------------------- Linux

/// The two calls the lifts need on Linux.
///
/// No crate is added for them. Rust's standard library already links the
/// platform's C library on this target, so these resolve with nothing in
/// `Cargo.toml` - which matters because this project has exactly one
/// dependency and the reason is deliberate.
#[cfg(not(windows))]
extern "C" {
    fn sched_setaffinity(pid: i32, len: usize, mask: *const u64) -> i32;
    fn setpriority(which: i32, who: u32, prio: i32) -> i32;
}

// ------------------------------------------------------------------ the CLI

/// `librarian access` - the rows on their own, so that a gate can read them
/// without the rest of an assessment's probes running.
///
/// An assessment measures bandwidth, dispatches work to the graphics unit and
/// writes to the disk, which takes seconds and makes a positive control
/// expensive to run. These five rows cost nothing to read, and a control that
/// has to be run five ways needs them cheap.
pub fn access_cmd(args: &[String]) -> Result<(), String> {
    // THE POSITIVE CONTROL, AND IT IS NOT A FEATURE.
    //
    // A detector that has only ever been run on an unrestricted machine
    // reports `nothing withheld` whether it works or it is broken, and the
    // two look identical. Three of these five rows can be put in force
    // against this very process, so they are, and the gate reads the answer.
    //
    // ON THIS PROCESS AND NOTHING ELSE. A job object is created and this
    // process is assigned to it, which lasts until it exits; the throttle is
    // a per-process state. No system setting, no security setting, no other
    // process, and nothing that outlives the run.
    if let Some(i) = args.iter().position(|a| a == "--control") {
        let what = args.get(i + 1).map(|s| s.as_str()).unwrap_or("");
        impose_for_control(what)?;
    }
    let rows = rows();
    if args.iter().any(|a| a == "--tsv") {
        for r in &rows {
            println!("{}\t{}\t{}", r.name, r.value, r.limit.tag());
        }
        return Ok(());
    }
    let d = crate::assessments::Description { resources: rows };
    print!("{}", d.report_rows_only());
    let imposed = d.imposed();
    if imposed.is_empty() {
        println!("access       nothing withheld by the checks that ran");
    } else {
        println!(
            "access       {} withheld - `librarian free` says whose each one is",
            imposed.len()
        );
    }
    Ok(())
}

/// `librarian free` - what is withheld, who owns the remedy, and with
/// `--apply` the lifts that are ours, measured.
pub fn free_cmd(args: &[String]) -> Result<(), String> {
    // THE SAME CONTROL `access` TAKES, AND IT HAS TO BE HERE TOO.
    //
    // A job object's cap is read with a null job handle, which asks about the
    // job the CALLING process is in. So a gate that wants to know whether
    // this command correctly refuses a cap it cannot lift must have the cap
    // in force in THIS process - not in a child, and not in an earlier run.
    if let Some(i) = args.iter().position(|a| a == "--control") {
        let what = args.get(i + 1).map(|s| s.as_str()).unwrap_or("");
        impose_for_control(what)?;
    }
    let do_apply = args.iter().any(|a| a == "--apply");
    let tsv = args.iter().any(|a| a == "--tsv");
    let rest: Vec<String> = match args.iter().position(|a| a == "--") {
        Some(i) => args[i + 1..].to_vec(),
        None => Vec::new(),
    };

    let found = lifts();
    if found.is_empty() {
        if tsv {
            println!("withheld\t0");
        } else {
            println!(
                "Nothing is withheld from this process by the checks that ran. The \
machine's own limits are `librarian assess`."
            );
        }
        if !rest.is_empty() {
            return run_after(&rest);
        }
        return Ok(());
    }

    if !do_apply {
        if tsv {
            for l in &found {
                println!("{}\t{}\t{}", l.row, if l.ours { "ours" } else { "theirs" }, l.withheld);
            }
        } else {
            println!("{} limit(s) withheld from this process:\n", found.len());
            for l in &found {
                println!("  {}  {}", l.row, l.withheld);
                println!("      {}\n", l.remedy);
            }
            println!("Nothing was lifted. `--apply` lifts the ones marked ours.");
        }
        return Ok(());
    }

    // BOTH AXES, WHICH IS GATE 3 AND NOT A FLOURISH. A lift that moves a row
    // and not the machine's behaviour is not a lift, so the same workload runs
    // before and after and the figure is reported either way.
    let before = throughput(300);
    let applied = apply();
    let after = throughput(300);
    let ratio = if before == 0 { 0.0 } else { after as f64 / before as f64 };

    if tsv {
        for a in &applied {
            println!("{}\t{}\t{}", a.row, if a.lifted { "lifted" } else { "not-lifted" }, a.outcome);
        }
        println!("throughput\t{before}\t{after}\t{ratio:.3}");
    } else {
        for a in &applied {
            println!("{}  {}", a.row, if a.lifted { "lifted" } else { "NOT lifted" });
            println!("      {}\n", a.outcome);
        }
        println!("throughput   {before} before, {after} after, {ratio:.2}x");
        println!(
            "             as many threads as the machine has processors, dependent \
integer arithmetic, 300 ms each way"
        );
    }
    if !rest.is_empty() {
        return run_after(&rest);
    }
    Ok(())
}

/// Run what the caller asked for, with the lift in place.
///
/// This is the point of lifting at all: a child inherits the affinity mask
/// and the priority class, so the build that follows runs on the whole
/// machine.
fn run_after(cmd: &[String]) -> Result<(), String> {
    let status = std::process::Command::new(&cmd[0])
        .args(&cmd[1..])
        .status()
        .map_err(|e| format!("could not start `{}`: {e}", cmd[0]))?;
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

// ----------------------------------------------------------------- the tests
//
// The behaviour of these rows is proved by tools/hostages.sh and
// tools/freed.sh, which put each limit really in force and read what the
// detector says. That is a stronger test than anything assertable in process
// and it is not repeated here.
//
// What IS here is the pair of things a shell gate cannot see: that the
// declared list of rows is total over the rows the module actually produces,
// and that every one of them has a remedy with an owner. Both are the same
// shape of test as `crate::harnesses` - a register bound to the code, so that
// it cannot be wrong in a way nothing notices.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_the_module_produces_is_declared_and_every_declared_row_is_produced() {
        let produced: Vec<String> = rows().iter().map(|r| r.name.clone()).collect();
        for name in &produced {
            assert!(
                ROWS.contains(&name.as_str()),
                "{name} is produced and is not in ROWS, so nothing that reads the \
declared list knows about it - and tools/hostages.sh checks the declared list"
            );
        }
        for declared in ROWS {
            assert!(
                produced.iter().any(|p| p == declared),
                "{declared} is declared and was not produced. A probe that comes back \
empty must still produce its row: a row that vanishes takes a question with it, and a \
reader cannot tell a question that was answered from one that was never asked"
            );
        }
        assert_eq!(
            produced.len(),
            ROWS.len(),
            "a row was produced twice: {produced:?}"
        );
    }

    // WHAT LINUX ACTUALLY WROTE, ON THIS MACHINE, INCLUDING WHEN RESTRICTED.
    //
    // Every string below was read out of Ubuntu-24.04 on this machine rather
    // than written from memory of a file format, because a fixture an author
    // invents tests the author's memory of the format and not the format. The
    // restricted ones are real too: `taskset -c 0,1` makes the kernel write
    // `Cpus_allowed: 03` where it otherwise writes `ff`, and `nice -n 10`
    // moves two fields of `/proc/self/stat`.
    //
    // These run on the Windows host, which is the point. The Linux branches of
    // this module had never been executed once - there is no Rust toolchain in
    // the distro and installing one is not ours to do - so the parsing was
    // separated from the files to make the half that can be proved anywhere
    // provable anywhere. What is still unproved is named in `linux_text`'s own
    // header: that these paths exist on every Linux, and that the two libc
    // calls behave as documented when made from here.

    /// `/proc/self/status`, unrestricted and under `taskset -c 0,1`.
    const STATUS_FF: &str = "Cpus_allowed:\tff\nCpus_allowed_list:\t0-7\n";
    const STATUS_03: &str = "Cpus_allowed:\t03\nCpus_allowed_list:\t0-1\n";

    /// `/proc/self/stat` for `cat`, and for `nice -n 10 cat`. Field 16 after
    /// the closing bracket is the nice value; the field before it is the
    /// priority, and it moves from 20 to 30 with it, which is what makes the
    /// index a measurement rather than a count off a manual page.
    const STAT_NICE_0: &str = "362 (cat) R 268 268 268 34816 268 4194304 80 0 0 0 0 0 0 0 20 0 1 0 2994 3358720 432 18446744073709551615 109707078463488 109707078481073 140735379132080 0 0 0 0 0 0 0 0 0 17 1 0 0 0 0 0 109707078494864 109707078496360 109707442573312 140735379138390 140735379138410 140735379138410 140735379140587 0\n";
    const STAT_NICE_10: &str = "363 (cat) R 268 268 268 34816 268 4194304 158 0 1 0 0 0 0 0 30 10 1 0 2994 3358720 432 18446744073709551615 96464745418752 96464745436337 140729318450624 0 0 0 0 0 0 0 0 0 17 4 0 0 0 0 0 96464745450128 96464745451624 96465302458368 140729318459222 140729318459242 140729318459242 140729318461419 0\n";

    #[test]
    fn the_allowed_mask_is_read_the_way_the_kernel_writes_it() {
        use linux_text::*;
        // Both captured: the second from a process really confined to two
        // processors. This pair is the Linux counterpart of the Windows
        // affinity control in tools/hostages.sh.
        assert_eq!(reachable_in_status(STATUS_FF), Some(8));
        assert_eq!(reachable_in_status(STATUS_03), Some(2));
        // A machine with more than 32 processors gets several words, most
        // significant first.
        assert_eq!(bits_in_mask("ffffffff,ffffffff"), Some(64));
        assert_eq!(bits_in_mask("1"), Some(1));
        // Nothing to read is not zero processors. A process always has one.
        assert_eq!(reachable_in_status("Name:\tcat\n"), None);
        assert_eq!(bits_in_mask(""), None);
        assert_eq!(bits_in_mask("zz"), None);
    }

    #[test]
    fn the_machines_own_count_comes_off_the_present_list() {
        use linux_text::cpus_in_present;
        // Captured: this machine's distro reports `0-7`.
        assert_eq!(cpus_in_present("0-7\n"), Some(8));
        assert_eq!(cpus_in_present("0"), Some(1));
        // A list of ranges is the documented form on a machine with gaps.
        assert_eq!(cpus_in_present("0-3,8-11"), Some(8));
        // A RANGE THAT RUNS BACKWARDS MUST NOT UNDERFLOW. The first version
        // of this used saturating_sub and would have answered 1 for `7-0`,
        // which is a plausible number from an impossible file.
        assert_eq!(cpus_in_present("7-0"), None);
        assert_eq!(cpus_in_present(""), None);
        assert_eq!(cpus_in_present("nonsense"), None);
    }

    #[test]
    fn an_unrestricted_cgroup_has_no_quota_and_a_restricted_one_does() {
        use linux_text::{quota_in_cpu_max, quota_in_v1};
        // Captured: `/sys/fs/cgroup/init.scope/cpu.max` on this machine, which
        // is the cgroup this process would really be in. The root has no
        // cpu.max at all, which is why `cgroup_dirs` looks at the child first.
        assert_eq!(quota_in_cpu_max("max 100000\n"), None);
        // Two processors' worth, and a fifth of one.
        assert_eq!(quota_in_cpu_max("200000 100000\n"), Some((200000.0, 100000.0)));
        assert_eq!(quota_in_cpu_max("20000 100000\n"), Some((20000.0, 100000.0)));
        // Version 1 spells no ceiling as -1 rather than as a word.
        assert_eq!(quota_in_v1("-1", "100000"), None);
        assert_eq!(quota_in_v1("50000", "100000"), Some((50000.0, 100000.0)));
        // A zero period would divide by zero in the row above.
        assert_eq!(quota_in_v1("50000", "0"), None);
        assert_eq!(quota_in_cpu_max(""), None);
    }

    #[test]
    fn a_memory_ceiling_at_or_above_the_machine_is_no_ceiling() {
        use linux_text::{bytes_in_meminfo, ceiling_in_memory_max};
        // Captured: this machine's distro reports 24610416 kB installed and
        // `max` for the cgroup.
        let installed = bytes_in_meminfo("MemTotal:       24610416 kB\nMemFree: 1 kB\n");
        assert_eq!(installed, 24_610_416 * 1024);
        assert_eq!(ceiling_in_memory_max("max\n", installed), None);
        // Version 1's sentinel for "no limit" is a number near u64::MAX, and
        // reporting it as a ceiling would say every machine is capped.
        assert_eq!(
            ceiling_in_memory_max("9223372036854771712", installed),
            None
        );
        // A real ceiling, which is the one row here that can change an output
        // rather than a cost.
        assert_eq!(
            ceiling_in_memory_max("536870912", installed),
            Some(536_870_912)
        );
        // With nothing known about the machine, a number is still a ceiling.
        assert_eq!(ceiling_in_memory_max("536870912", 0), Some(536_870_912));
        assert_eq!(bytes_in_meminfo("Nothing: 1 kB\n"), 0);
    }

    #[test]
    fn the_nice_value_is_read_past_a_command_name_that_may_hold_brackets() {
        use linux_text::nice_in_stat;
        // Both captured, from `cat` and from `nice -n 10 cat`.
        assert_eq!(nice_in_stat(STAT_NICE_0), Some(0));
        assert_eq!(nice_in_stat(STAT_NICE_10), Some(10));
        // A command name may hold spaces AND brackets, so the fields are
        // counted from the LAST closing bracket. Derived from the captured
        // line by renaming the process, which is the one thing here that
        // could not be captured without running a program called `a ) b`.
        let awkward = STAT_NICE_10.replace("(cat)", "(a ) b)");
        assert_eq!(nice_in_stat(&awkward), Some(10));
        assert_eq!(nice_in_stat("nothing like a stat line"), None);
    }

    #[test]
    fn the_cgroup_line_names_the_child_the_limits_are_actually_on() {
        use linux_text::cgroup_paths_in;
        // Captured: `/proc/self/cgroup` on this machine is one unified line.
        assert_eq!(
            cgroup_paths_in("0::/init.scope\n"),
            vec![(true, "init.scope".to_string())]
        );
        // A version 1 hierarchy names its controllers, and only the cpu one
        // is of any use here.
        let v1 = "12:cpu,cpuacct:/docker/abc\n11:memory:/docker/abc\n";
        assert_eq!(
            cgroup_paths_in(v1),
            vec![(false, "docker/abc".to_string())]
        );
        // The root itself, which is what a machine outside any container says.
        assert_eq!(cgroup_paths_in("0::/\n"), vec![(true, String::new())]);
    }

    #[test]
    fn every_declared_row_has_a_remedy_and_an_owner() {
        // `remedy_for` has a fallback arm for a row it does not know, and a
        // row that reached it would be reported as withheld with no way out -
        // a complaint rather than a finding. This is the arm asserting it is
        // unreachable from the declared list.
        for row in ROWS {
            let (_ours, remedy) = remedy_for(row);
            assert!(
                !remedy.contains("no remedy is recorded"),
                "{row} is declared and `remedy_for` does not know it, so it would be \
reported as withheld with nothing a reader could do about it"
            );
            assert!(
                remedy.len() > 40,
                "{row}'s remedy is too short to say whose it is: {remedy}"
            );
        }
    }
}
