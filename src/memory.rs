//! What this compiler's own work costs in MEMORY.
//!
//! # Why a peak and not a current figure
//!
//! G-59, and principles 1 and 2 one layer down from G-25: the machine's memory
//! is measured by `crate::assessments` and no command reported what a compile
//! does with it. So there was no figure to schedule against - `crate::schedule`
//! says in as many words that it will not reduce the job count on a per-compile
//! working set it has not measured - no figure to compare two derivation routes
//! by, and no figure to notice growing.
//!
//! The number that matters is the PEAK and not the current size, for the reason
//! a scheduler exists: four compilers at once have to fit at the same time, and
//! what has to fit is the high-water mark. A current figure read at the end of a
//! run is the smallest number the run ever had that was still true, because
//! everything the parser allocated has been dropped by then.
//!
//! # How each host is asked, and why neither is a guess
//!
//! Both hosts keep a high-water mark themselves, so neither of these samples or
//! polls. Nothing here allocates, so the act of asking does not move the answer.
//!
//! - **Linux** publishes `VmHWM` in `/proc/self/status`, in kibibytes. That is
//!   the kernel's own peak resident set, which is exactly what `/usr/bin/time
//!   -v` reports as "Maximum resident set size" - so our figure and the
//!   control's are the same measurement rather than two things being compared.
//! - **Windows** keeps `PeakWorkingSetSize` in `PROCESS_MEMORY_COUNTERS`, which
//!   `GetProcessMemoryInfo` fills in. This calls the `K32`-prefixed alias of
//!   that function, which lives in `kernel32` rather than in `psapi`, so the
//!   binary needs no second import library. In bytes, converted here.
//!
//! A host that is neither answers `None` rather than zero. Zero is a figure and
//! would read as one; a compile that used no memory did not happen.

/// The peak resident set of this process so far, in kibibytes.
///
/// `None` where this host publishes no high-water mark. A caller printing this
/// says so rather than printing a zero, which is the whole of why the return
/// type is an option.
pub fn peak_kib() -> Option<u64> {
    peak_kib_inner()
}

#[cfg(target_os = "linux")]
fn peak_kib_inner() -> Option<u64> {
    // `VmHWM:   41236 kB` - the name, the number, the unit. The unit is read
    // rather than assumed, because a line that ever says anything else should
    // stop this returning a wrong number silently.
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        let rest = match line.strip_prefix("VmHWM:") {
            Some(r) => r,
            None => continue,
        };
        let mut parts = rest.split_whitespace();
        let n: u64 = parts.next()?.parse().ok()?;
        return match parts.next() {
            Some("kB") | Some("kb") | None => Some(n),
            Some(_) => None,
        };
    }
    None
}

#[cfg(windows)]
fn peak_kib_inner() -> Option<u64> {
    // The layout of PROCESS_MEMORY_COUNTERS, in the order the header declares
    // it. `cb` is the size of the structure and the call fails if it is wrong,
    // which is the one field that has to be right before the call rather than
    // after it.
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    // THE HANDLE IS AN `isize` HERE BECAUSE `crate::access` ALREADY DECLARES
    // `GetCurrentProcess` THAT WAY, and two declarations of one import with
    // different return types is a `clashing_extern_declarations` warning and,
    // on a host where the two sizes differed, a wrong value. One shape, so
    // there is nothing to disagree about.
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters {
        cb: core::mem::size_of::<Counters>() as u32,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
    };
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    if ok == 0 {
        return None;
    }
    // Bytes to kibibytes, so the figure is the same unit Linux publishes and
    // the control reports. Rounded UP, because a peak reported smaller than it
    // was is the direction that misleads a scheduler.
    Some((c.peak_working_set_size as u64 + 1023) / 1024)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn peak_kib_inner() -> Option<u64> {
    None
}

/// The one line a command prints to report this.
///
/// TAB-SEPARATED AND NAMED, like `crate::schedule::Plan::line` and the stage
/// line beside it, so a harness greps a name rather than a column.
pub fn line() -> String {
    match peak_kib() {
        Some(k) => format!("memory\tpeak_kib={k}\thost={}", host()),
        // SAID RATHER THAN SKIPPED. A missing line reads as a compile that was
        // never asked; this reads as a host that cannot answer.
        None => format!("memory\tpeak_kib=unmeasured\thost={}", host()),
    }
}

fn host() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    /// THE FIGURE IS THERE AND IT IS NOT ABSURD.
    ///
    /// A test cannot assert a particular number - the peak depends on what the
    /// rest of the suite did first - so it asserts the two things that would
    /// catch the mistakes worth catching: that this host answers at all, and
    /// that the answer is in the range a process has rather than the range a
    /// unit error produces. Bytes reported as kibibytes would be a thousand
    /// times too large and would fail the upper bound.
    #[test]
    fn this_host_reports_a_peak_and_it_is_in_kibibytes() {
        let k = super::peak_kib().expect("this host publishes a high-water mark");
        assert!(
            k > 512,
            "a process that has run a test suite used more than half a mebibyte: {k} KiB"
        );
        assert!(
            k < 64 * 1024 * 1024,
            "{k} KiB is 64 GiB, which is a unit mistake rather than a measurement"
        );
    }

    /// The line names the figure, because a harness reads the name.
    #[test]
    fn the_line_names_the_figure_and_the_host() {
        let l = super::line();
        assert!(l.starts_with("memory\t"), "{l}");
        assert!(l.contains("peak_kib="), "{l}");
        assert!(!l.contains("peak_kib=unmeasured"), "this host can answer: {l}");
    }
}
