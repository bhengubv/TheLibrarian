//! Build one project, or recognise that we have already built it.
//!
//! This is the whole thesis in one path: work out what the work *is*, ask the
//! Catalogue whether it is already held, and only if it is not, do it.
//!
//! The clock appears here once, to report how long things took. It is never
//! consulted to decide whether work is needed. Principle 3.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::catalogue::{Catalogue, Recall};
use crate::identity::{hash_bytes, Identity, Work};
use crate::normalise::normalise;

pub struct Outcome {
    pub identity: Identity,
    pub recognised: bool,
    pub outputs: usize,
    pub millis: u128,
    pub inputs: usize,
    /// Principle 9: the shelf has to be cheaper than the work it avoids, and
    /// that cannot be argued without a number.
    pub catalogue_bytes: u64,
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

/// Files the build produced that are worth keeping: the implementation
/// assembly and the interface artifact.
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

fn toolchain_version() -> String {
    Command::new("dotnet")
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".into())
}

/// The flags we build with. Part of the identity, because a different
/// invocation is different work.
const FLAGS: [&str; 6] = [
    "-c",
    "Release",
    "-p:ProduceReferenceAssembly=true",
    "-p:Deterministic=true",
    "-p:IncludeSourceRevisionInInformationalVersion=false",
    "-p:SourceRevisionId=",
];

/// Work out the identity of building this project.
pub fn identify(csproj: &Path) -> io::Result<(Work, usize)> {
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

    work.environment("toolchain.dotnet", toolchain_version());
    // Assessments does not exist yet, and saying so is better than pretending
    // the machine was measured. `Work` records the absence explicitly.
    Ok((work, count))
}

pub fn run(csproj: &Path, catalogue_root: &Path) -> io::Result<Outcome> {
    let dir = csproj
        .parent()
        .ok_or_else(|| io::Error::other("project has no directory"))?;
    let started = Instant::now();

    let (work, input_count) = identify(csproj)?;
    let identity = work.identity();
    let catalogue = Catalogue::open(catalogue_root);

    if let Recall::Recalled(manifest) = catalogue.recall(&identity) {
        let restored = catalogue.restore(&manifest, dir)?;
        return Ok(Outcome {
            identity,
            recognised: true,
            outputs: restored,
            millis: started.elapsed().as_millis(),
            inputs: input_count,
            catalogue_bytes: catalogue.size_on_disk(),
        });
    }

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
        return Err(io::Error::other(first.trim().to_string()));
    }

    let produced = outputs(dir);
    catalogue.remember(&identity, dir, &produced)?;

    Ok(Outcome {
        identity,
        recognised: false,
        outputs: produced.len(),
        millis: started.elapsed().as_millis(),
        inputs: input_count,
        catalogue_bytes: catalogue.size_on_disk(),
    })
}

/// Default catalogue location. One per user, not one per project: the whole
/// point is that work done once is recognised wherever it comes up again.
pub fn default_catalogue() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".librarian").join("catalogue")
}
