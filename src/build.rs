//! Build one project and everything it cites, or recognise what is already held.
//!
//! This is the whole thesis in one path: work out what the work *is*, ask the
//! Catalogue whether it is already held, and only if it is not, do it.
//!
//! Projects are visited in citation order, dependencies first, because a
//! dependent's identity depends on what its dependencies publish. Each work
//! keys on the *interface* of the works it cites and never on their artifacts,
//! so a dependency whose method bodies were rewritten does not drag its
//! dependents along with it.
//!
//! The clock appears here once, to report how long things took. It is never
//! consulted to decide whether work is needed. Principle 3.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Instant;

use crate::assessments;
use crate::catalogue::{Catalogue, Manifest, Recall};
use crate::citations;
use crate::identity::{hash_bytes, Identity, Work};
use crate::marginalia::{Ledger, Measurement};
use crate::normalise::normalise;

/// Where the time went, split so principle 9 can be argued rather than
/// asserted.
///
/// A single figure for a recognition says it was fast. It does not say whether
/// the cost is hashing the inputs, consulting the shelf, or copying bytes back
/// — and those three have different fixes. If hashing dominates, the input set
/// is the thing to narrow; if transfer dominates, the catalogue's layout is.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Phases {
    /// Working out what the work is: walking inputs, normalising, hashing.
    pub identify: u128,
    /// Asking the Catalogue whether it is held.
    pub recall: u128,
    /// Bytes moving: restoring outputs, or storing them.
    pub transfer: u128,
    /// The compiler itself. Zero on a recognition, which is the point.
    pub compile: u128,
}

impl Phases {
    pub fn plus(self, other: Phases) -> Phases {
        Phases {
            identify: self.identify + other.identify,
            recall: self.recall + other.recall,
            transfer: self.transfer + other.transfer,
            compile: self.compile + other.compile,
        }
    }

    /// Everything that is our bookkeeping rather than the work itself.
    pub fn overhead(&self) -> u128 {
        self.identify + self.recall + self.transfer
    }
}

pub struct Outcome {
    /// How the works that cite this one refer to it.
    pub name: String,
    pub identity: Identity,
    pub recognised: bool,
    pub outputs: usize,
    pub micros: u128,
    pub inputs: usize,
    /// Principle 9: the shelf has to be cheaper than the work it avoids, and
    /// that cannot be argued without a number.
    pub catalogue_bytes: u64,
    /// The machine this result is valid for.
    pub machine: Identity,
    /// Measurements held in the ledger after this run.
    pub recorded: usize,
    /// Where those measurements live. A number nobody can go and read is not
    /// much of a record.
    pub ledger: PathBuf,
    /// What this work publishes to the works that cite it.
    pub interface: Option<Identity>,
    /// The interfaces this work keyed on, by cited name.
    pub cited: Vec<(String, Identity)>,
    /// Where the time went.
    pub phases: Phases,
}

/// Source files that feed the build, relative to the project directory.
///
/// Deliberately conservative: anything under `obj` or `bin` is output, not
/// input, and a file we are unsure about is included rather than skipped.
/// Missing an input would mean failing to notice a change, which is the silent
/// failure principle 7 exists to prevent.
fn inputs(project_dir: &Path) -> io::Result<Vec<String>> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) -> io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if matches!(name, "obj" | "bin" | ".git") {
                    continue;
                }
                walk(&path, base, out)?;
            } else {
                let relevant = matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("cs" | "csproj" | "json" | "props" | "targets" | "editorconfig")
                );
                if relevant {
                    if let Ok(rel) = path.strip_prefix(base) {
                        out.push(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(project_dir, project_dir, &mut out)?;
    out.sort();
    Ok(out)
}

/// Is this output the interface artifact — the one carrying only what
/// dependents can see?
///
/// The .NET SDK writes the reference assembly under a `ref` directory, and the
/// intermediate copy of it under `refint`. One definition of this question,
/// used by both the builder and the replay, because two definitions that drift
/// apart would mean the thing we measure and the thing we key on are not the
/// same thing.
pub fn is_interface(path: &Path) -> bool {
    path.components()
        .any(|c| c.as_os_str() == "ref" || c.as_os_str() == "refint")
}

/// Files the build produced that are worth keeping: the implementation
/// assembly, the interface artifact, and anything copied alongside them that a
/// dependent's build will look for.
fn outputs(project_dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("dll") {
                if let Ok(rel) = path.strip_prefix(base) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(&project_dir.join("bin"), project_dir, &mut out);
    walk(&project_dir.join("obj"), project_dir, &mut out);
    out.sort();
    out
}

/// Which of this project's outputs is its interface.
///
/// The file stem has to match the project: a dependency's assembly copied into
/// this project's output directory is not this project's interface, and
/// treating it as one would publish the wrong thing to everything downstream.
fn interface_output(project: &Path, produced: &[String]) -> Option<String> {
    let stem = project.file_stem()?.to_string_lossy().to_string();
    let mine = |rel: &String| {
        Path::new(rel)
            .file_stem()
            .map(|s| s.to_string_lossy() == stem)
            .unwrap_or(false)
            && is_interface(Path::new(rel))
    };
    // `ref` is the published reference assembly; `refint` is the intermediate
    // the SDK writes on the way to it. Prefer the published one.
    produced
        .iter()
        .find(|rel| mine(rel) && rel.contains("/ref/"))
        .or_else(|| produced.iter().find(|rel| mine(rel)))
        .cloned()
}

/// The toolchain's own version, which belongs in every identity.
///
/// Asked once per process. `dotnet --version` is a subprocess costing around
/// 400 ms, and this was being called twice per project per build — once to
/// build the identity and once to record the measurement. On a recognition that
/// was the entire cost: 421 ms of a 427 ms "fast path", spent asking a question
/// whose answer cannot change while we run.
///
/// Found by the phase instrumentation in the same commit that added it, which
/// is the second time our own bookkeeping has been the expensive part. Principle
/// 9 applies to us before it applies to anyone else.
fn toolchain_version() -> String {
    static VERSION: OnceLock<String> = OnceLock::new();
    VERSION
        .get_or_init(|| {
            Command::new("dotnet")
                .arg("--version")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_else(|| "unknown".into())
        })
        .clone()
}

/// The flags we build with. Part of the identity, because a different
/// invocation is different work.
///
/// `BuildProjectReferences=false` is here because we schedule the graph
/// ourselves. Each cited work has already been built or restored by the time
/// its dependents are reached, and letting MSBuild rebuild it would hand back
/// the decision this tool exists to make.
const FLAGS: [&str; 7] = [
    "-c",
    "Release",
    "-p:ProduceReferenceAssembly=true",
    "-p:Deterministic=true",
    "-p:IncludeSourceRevisionInInformationalVersion=false",
    "-p:SourceRevisionId=",
    "-p:BuildProjectReferences=false",
];

/// Work out the identity of building this project.
///
/// `machine` is the Description that Assessments saved beside the catalogue.
/// `None` means the machine has not been measured, and the identity says so
/// rather than pretending otherwise.
///
/// `cited` is what each cited work publishes. The interface and not the
/// artifact: that substitution is the entire saving.
pub fn identify(
    csproj: &Path,
    machine: Option<Identity>,
    cited: &[(String, Identity)],
) -> io::Result<(Work, usize)> {
    let dir = csproj
        .parent()
        .ok_or_else(|| io::Error::other("project has no directory"))?;

    let mut work = Work::new(format!("dotnet build {}", FLAGS.join(" ")));
    let files = inputs(dir)?;
    let count = files.len();

    for rel in &files {
        let bytes = std::fs::read(dir.join(rel))?;
        let n = normalise(Path::new(rel), bytes);
        work.input(rel.clone(), hash_bytes(&n.content));
        // Provenance lifted out of an input does not vanish. It is declared.
        for (key, value) in n.provenance {
            work.environment(format!("{rel}:{key}"), value);
        }
    }

    for (name, interface) in cited {
        work.cites(name.clone(), interface.clone());
    }

    work.environment("toolchain.dotnet", toolchain_version());
    // A result produced for one machine state is not valid for another, so
    // the Description goes in the key. Where a resource could not be read,
    // Assessments records it as unmeasured rather than guessing, and that
    // honesty propagates into the identity.
    if let Some(m) = machine {
        work.machine(m);
    }
    Ok((work, count))
}

/// Build a project and everything it cites, dependencies first.
///
/// Returns one outcome per project, in the order they were visited, so the
/// caller can see where a change stopped.
pub fn run(csproj: &Path, catalogue_root: &Path) -> io::Result<Vec<Outcome>> {
    let graph = citations::graph(csproj)?;
    let machine = assessments::saved_description(catalogue_root);
    let catalogue = Catalogue::open(catalogue_root);
    let ledger = Ledger::at(catalogue_root.join("marginalia.txt"));

    let mut published: BTreeMap<String, Identity> = BTreeMap::new();
    let mut outcomes = Vec::new();

    for project in &graph.order {
        let direct = graph.cites.get(project).map(Vec::as_slice).unwrap_or(&[]);
        let keys = resolve(direct, &published);

        // Every cited work precedes this one, so every interface should be
        // published by the time we get here. One that is not means we cannot
        // say what this work reads — and work we cannot describe must not be
        // recognised, however much of it we would avoid.
        let describable = keys.len() == direct.len();

        let outcome = one(
            project,
            &catalogue,
            &ledger,
            machine.clone(),
            keys,
            describable,
            graph.is_cited(project),
        )?;

        if let Some(interface) = &outcome.interface {
            published.insert(outcome.name.clone(), interface.clone());
        }
        outcomes.push(outcome);
    }
    Ok(outcomes)
}

/// Pair each citation with what that work published, dropping the ones nobody
/// has published yet. The caller checks the count: a short list is a refusal to
/// recognise, never a shorter key.
fn resolve(
    direct: &[citations::Citation],
    published: &BTreeMap<String, Identity>,
) -> Vec<(String, Identity)> {
    direct
        .iter()
        .filter_map(|c| published.get(&c.name).map(|id| (c.name.clone(), id.clone())))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn one(
    csproj: &Path,
    catalogue: &Catalogue,
    ledger: &Ledger,
    machine: Option<Identity>,
    cited: Vec<(String, Identity)>,
    describable: bool,
    is_cited: bool,
) -> io::Result<Outcome> {
    let dir = csproj
        .parent()
        .ok_or_else(|| io::Error::other("project has no directory"))?;
    let name = citations::name_of(csproj);
    let started = Instant::now();
    let mut phases = Phases::default();

    let at = Instant::now();
    let (work, input_count) = identify(csproj, machine.clone(), &cited)?;
    let identity = work.identity();
    phases.identify = at.elapsed().as_micros();
    let machine = machine.unwrap_or_else(|| hash_bytes(b"unmeasured"));

    if describable {
        let at = Instant::now();
        let recalled = catalogue.recall(&identity);
        phases.recall = at.elapsed().as_micros();
        if let Recall::Recalled(manifest) = recalled {
            // A work something cites owes its dependents an interface. A
            // manifest that cannot name one — an older scheme, or a build that
            // produced no reference assembly — cannot be honoured here, because
            // the dependent would then be keyed on nothing. Rebuilding is the
            // expensive answer and the only correct one.
            if manifest.interface.is_some() || !is_cited {
                let at = Instant::now();
                let restored = catalogue.restore(&manifest, dir)?;
                phases.transfer = at.elapsed().as_micros();
                let micros = started.elapsed().as_micros();
                record(
                    ledger, &identity, &machine, &name, &manifest, micros, true, input_count,
                    phases,
                );
                return Ok(Outcome {
                    name,
                    identity,
                    recognised: true,
                    outputs: restored,
                    micros,
                    inputs: input_count,
                    catalogue_bytes: catalogue.size_on_disk(),
                    machine,
                    recorded: ledger.count(),
                    ledger: ledger.path().to_path_buf(),
                    interface: manifest.interface,
                    cited,
                    phases,
                });
            }
        }
    }

    let at = Instant::now();
    for stale in ["obj", "bin"] {
        let _ = std::fs::remove_dir_all(dir.join(stale));
    }
    let result = Command::new("dotnet")
        .arg("build")
        .arg(csproj)
        .args(FLAGS)
        .args(["--nologo", "-v", "quiet"])
        .output()?;
    if !result.status.success() {
        let text = String::from_utf8_lossy(&result.stdout);
        let first = text
            .lines()
            .find(|l| l.contains("error"))
            .unwrap_or("build failed");
        return Err(io::Error::other(format!("{name}: {}", first.trim())));
    }
    phases.compile = at.elapsed().as_micros();

    let produced = outputs(dir);
    let interface = interface_output(csproj, &produced);
    let at = Instant::now();
    let manifest = catalogue.remember(&identity, dir, &produced, interface.as_deref())?;
    phases.transfer = at.elapsed().as_micros();
    let micros = started.elapsed().as_micros();
    record(
        ledger, &identity, &machine, &name, &manifest, micros, false, input_count, phases,
    );

    Ok(Outcome {
        name,
        identity,
        recognised: false,
        outputs: produced.len(),
        micros,
        inputs: input_count,
        catalogue_bytes: catalogue.size_on_disk(),
        machine,
        recorded: ledger.count(),
        ledger: ledger.path().to_path_buf(),
        interface: manifest.interface,
        cited,
        phases,
    })
}

/// What each work in this graph publishes, as far as the catalogue already
/// knows. Builds nothing.
///
/// For `explain`, which has to show the key without doing the work. A citation
/// whose interface is not held comes back by name in the second list, because
/// "we do not know yet" and "it has not changed" are different answers and
/// printing one for the other is how a tool starts lying.
pub fn known_interfaces(
    csproj: &Path,
    catalogue_root: &Path,
) -> io::Result<(Vec<(String, Identity)>, Vec<String>)> {
    let graph = citations::graph(csproj)?;
    let machine = assessments::saved_description(catalogue_root);
    let catalogue = Catalogue::open(catalogue_root);
    let mut published: BTreeMap<String, Identity> = BTreeMap::new();

    for project in &graph.order {
        let direct = graph.cites.get(project).map(Vec::as_slice).unwrap_or(&[]);
        let keys = resolve(direct, &published);
        if keys.len() != direct.len() {
            continue;
        }
        let (work, _) = identify(project, machine.clone(), &keys)?;
        if let Recall::Recalled(Manifest {
            interface: Some(interface),
            ..
        }) = catalogue.recall(&work.identity())
        {
            published.insert(citations::name_of(project), interface);
        }
    }

    let root = graph.order.last().cloned().unwrap_or_default();
    let direct = graph.cites.get(&root).map(Vec::as_slice).unwrap_or(&[]);
    let known = resolve(direct, &published);
    let unknown = direct
        .iter()
        .filter(|c| !published.contains_key(&c.name))
        .map(|c| c.name.clone())
        .collect();
    Ok((known, unknown))
}

/// Every run writes to the ledger, hit or miss. A dataset of only the fast
/// cases would be a flattering lie, and the ratio is the thing worth knowing.
///
/// The interface identity is recorded too. It is the one number that says
/// whether a rebuild had any business reaching the works downstream of it, and
/// across runs the ledger is where that gets answered.
///
/// A ledger that cannot be written is not a reason to fail a build — principle
/// 8 — but it is a reason to say so.
#[allow(clippy::too_many_arguments)]
fn record(
    ledger: &Ledger,
    work: &Identity,
    machine: &Identity,
    workload: &str,
    manifest: &Manifest,
    micros: u128,
    recognised: bool,
    inputs: usize,
    phases: Phases,
) {
    let m = Measurement::new("build.wall_us", micros.to_string(), workload, machine.clone())
        .about(work.clone())
        .with("outcome", if recognised { "recognised" } else { "built" })
        .with("inputs", inputs.to_string())
        .with("phase.identify_us", phases.identify.to_string())
        .with("phase.recall_us", phases.recall.to_string())
        .with("phase.transfer_us", phases.transfer.to_string())
        .with("phase.compile_us", phases.compile.to_string())
        .with(
            "interface",
            match &manifest.interface {
                Some(i) => i.short().to_string(),
                None => "none".to_string(),
            },
        )
        .with("toolchain.dotnet", toolchain_version());
    if let Err(e) = ledger.record(&m) {
        eprintln!("warning: measurement not recorded: {e}");
    }
}

/// Default catalogue location. One per user, not one per project: the whole
/// point is that work done once is recognised wherever it comes up again.
pub fn default_catalogue() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".librarian").join("catalogue")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dependencys_assembly_is_not_this_projects_interface() {
        // Library.dll gets copied into App's output. Publishing it as App's
        // interface would key everything downstream of App on the wrong work.
        let produced = vec![
            "bin/Release/net10.0/App.dll".to_string(),
            "bin/Release/net10.0/Library.dll".to_string(),
            "obj/Release/net10.0/ref/Library.dll".to_string(),
            "obj/Release/net10.0/ref/App.dll".to_string(),
        ];
        assert_eq!(
            interface_output(Path::new("x/App/App.csproj"), &produced).as_deref(),
            Some("obj/Release/net10.0/ref/App.dll")
        );
    }

    #[test]
    fn the_published_reference_assembly_is_preferred_to_the_intermediate() {
        let produced = vec![
            "obj/Release/net10.0/refint/Library.dll".to_string(),
            "obj/Release/net10.0/ref/Library.dll".to_string(),
        ];
        assert_eq!(
            interface_output(Path::new("x/Library/Library.csproj"), &produced).as_deref(),
            Some("obj/Release/net10.0/ref/Library.dll")
        );
    }

    #[test]
    fn a_project_with_no_reference_assembly_publishes_nothing() {
        let produced = vec!["bin/Release/net10.0/Tool.dll".to_string()];
        assert_eq!(interface_output(Path::new("x/Tool/Tool.csproj"), &produced), None);
    }

    #[test]
    fn an_implementation_assembly_is_not_an_interface() {
        assert!(!is_interface(Path::new("bin/Release/net10.0/Library.dll")));
        assert!(is_interface(Path::new("obj/Release/net10.0/ref/Library.dll")));
        assert!(is_interface(Path::new("obj/Release/net10.0/refint/Library.dll")));
    }

    #[test]
    fn an_unpublished_citation_shortens_the_list_so_the_caller_can_refuse() {
        let direct = vec![
            citations::Citation {
                name: "Core".into(),
                project: PathBuf::from("Core/Core.csproj"),
            },
            citations::Citation {
                name: "Util".into(),
                project: PathBuf::from("Util/Util.csproj"),
            },
        ];
        let mut published = BTreeMap::new();
        published.insert("Core".to_string(), hash_bytes(b"core-iface"));

        let keys = resolve(&direct, &published);
        assert_eq!(keys.len(), 1);
        assert_ne!(keys.len(), direct.len(), "the caller must see the shortfall");
    }

    #[test]
    fn a_citation_changes_the_identity_it_is_folded_into() {
        // Not a build: just the arithmetic that makes propagation work.
        let mut before = Work::new("dotnet build");
        before.input("Program.cs", hash_bytes(b"unchanged"));
        before.cites("Library", hash_bytes(b"iface-v1"));

        let mut after = Work::new("dotnet build");
        after.input("Program.cs", hash_bytes(b"unchanged"));
        after.cites("Library", hash_bytes(b"iface-v2"));

        assert_ne!(before.identity(), after.identity());
    }
}
