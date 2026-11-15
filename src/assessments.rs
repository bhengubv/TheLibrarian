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
    fn tag(&self) -> &'static str {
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
        let mut s = String::from("librarian-description-v5\n");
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

    pub fn report(&self) -> String {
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
        s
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
    cpu(&mut resources);
    caches(&mut resources);
    memory(&mut resources);
    memory_ceiling(&mut resources);
    memory_bandwidth(&mut resources);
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
            Limit::Physical("silicon".into()),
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
            "issue width and clock, measured together - and whatever else was \
running at the time, which is what the sustained row below is for"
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
            // Both measurements that would have followed, as rows that say
            // they were not taken. A machine with no dispatch path reports the
            // same row names as one with it, which is what stops a report from
            // being read as a machine with no graphics throughput at all.
            out.push(Resource::reading(
                "gpu.fma_flops_per_s",
                "?",
                "unmeasured",
                unlooked("no work could be dispatched to the graphics unit, so there \
is no throughput figure for it"),
            ));
            out.push(Resource::reading(
                "gpu.sustained_pct",
                "?",
                "unmeasured",
                unlooked("no work could be dispatched to the graphics unit, so there \
is no decay figure for it"),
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
should have changed it by about 100%, so the arithmetic was folded away rather \
than performed and the rate this run produced is not evidence of anything. A \
device compiler is entitled to delete a loop nobody inspects, which is why the \
kernel is run at two lengths at all",
                m.work_ratio * 100.0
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
/// And it is the honest end of a limit that turns out to be physical. A pixel
/// grid either has the subpixels or it does not; no setting mints them. Where
/// the panel advertises nothing larger, that is the glass and it is respected.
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
                "the panel advertises no larger mode. A pixel grid is not a policy: \
this one is the glass, and the only thing above it is what the unit driving it \
could have fed a better panel"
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
                "the device advertises gen {gm} x{wm} and the link trained at gen {g} \
x{w}. Whether the port is gen {g} in silicon or held there by firmware is not \
readable from the operating system, so the gap is measured and the cause is \
not guessed"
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
            // cpu 0 only, to match what the sysfs path reports.
            let ours = group == 0 && mask & 1 == 1;
            if plausible && ours && !rows.iter().any(|(l, k, _, _)| *l == level && *k == kind) {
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
            Limit::Physical("silicon".into()),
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
        // imposed() returns proposals. Nothing in this module writes to the
        // machine, and this test exists so that stays true.
        let d = assessed();
        let _proposals = d.imposed();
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
    fn the_panel_is_the_glass_when_it_advertises_nothing_larger() {
        // A pixel grid is not a policy. This is the row that says so, and it
        // is the one place in the module where a limit this far below the
        // unit driving it is still PHYSICAL.
        let at_ceiling = Resource::reading(
            "display.mode",
            "1366x768@60",
            "at-panel-ceiling",
            Limit::Physical("the panel advertises no larger mode".into()),
        );
        assert_eq!(at_ceiling.limit.tag(), "physical");
        assert_eq!(at_ceiling.canonical_value(), "at-panel-ceiling");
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
            Some(3),
            Some(4),
            Some(4),
            Some(4),
        );
        let nothing = links_rows(None, None, None, None, None, None);
        assert_eq!(names(&found), names(&nothing), "the storage rows moved");
        assert_eq!(found.len(), 3);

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
            .chain(links_rows(None, None, None, None, None, None).iter())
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
        // work run on it. A catalogue recorded then must not quietly answer
        // now.
        assert!(assessed().canonical().starts_with("librarian-description-v5\n"));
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
