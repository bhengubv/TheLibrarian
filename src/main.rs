//! librarian - measures how much of a build is work that did not need to happen.
//!
//! `replay` walks the real history of a real repository. For each commit that
//! touched a project it builds that project and records two hashes: the
//! interface artifact, which is what dependents can see, and the implementation
//! artifact, which is everything.
//!
//! A commit where the implementation changed but the interface did not is a
//! commit whose dependents were rebuilt for nothing. Counting those is the
//! whole point. If the count is low, the central claim of this project is false
//! and we should find that out now.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

mod assessments;
mod benchmarking;
mod build;
mod catalogue;
mod citations;
mod identity;
mod marginalia;
mod normalise;
mod report;

use identity::hash_file;
use report::{Outcome, Replay, Row};

const USAGE: &str = "\
librarian build <path-to-csproj> [--catalogue <dir>]

  Build a project and everything it cites, or recognise what has already been
  built and take it from the shelf. The catalogue persists between runs.

  Projects are visited dependencies first, and each one keys on the interface
  its dependencies publish rather than on their artifacts. A dependency that
  was rebuilt without changing its public surface therefore leaves its
  dependents recognised: the rebuild stops at the boundary.

librarian explain <path-to-csproj>

  Print the canonical stream this project's identity is computed from, and the
  identity itself. For when something was recognised, or was not, and you need
  to see why.

librarian measure <path-to-csproj> [--runs N] [--catalogue <dir>]

  Measure compiling this project against recognising it, N runs each, and
  report the distribution rather than a mean. Default 5 runs.

  Also answers principle 9: whether consulting the shelf costs less than the
  work it avoids, and what a build that recognises nothing pays for our
  bookkeeping. PASS or FAIL, with the numbers.

librarian assess [--catalogue <dir>]

  Inventory this machine's resources and classify each limit as physical or
  imposed, and save the Description beside the catalogue. Measures and
  reports; never lifts anything.

  Until this has been run, builds record the machine as unmeasured - which is
  a different identity, deliberately.

librarian replay --repo <path> --project <path-to-csproj> [--commits N] [--work <dir>]

  --repo      repository to read history from. Never modified: it is cloned
              locally and all checkouts happen in the clone.
  --project   path to the .csproj, relative to the repository root.
  --commits   how many of the most recent commits touching that project to
              replay. Default 25.
  --work      where to put the clone. Default: a sibling temp directory.
";

struct Args {
    repo: PathBuf,
    project: String,
    commits: usize,
    work: Option<PathBuf>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print!("{USAGE}");
        return;
    }
    match args[0].as_str() {
        "build" => {
            if let Err(e) = cmd_build(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "measure" => {
            if let Err(e) = cmd_measure(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "explain" => {
            if let Err(e) = cmd_explain(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        "assess" => {
            let catalogue = match args.iter().position(|a| a == "--catalogue") {
                Some(i) => match args.get(i + 1) {
                    Some(v) => PathBuf::from(v),
                    None => {
                        eprintln!("error: --catalogue needs a value");
                        std::process::exit(2);
                    }
                },
                None => build::default_catalogue(),
            };
            let description = assessments::assess();
            print!("{}", description.report());
            match description.save(&catalogue) {
                Ok(p) => println!("saved        {}", p.display()),
                Err(e) => {
                    eprintln!("error: could not save the description: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        "replay" => {}
        other => {
            eprintln!("unknown command: {other}\n\n{USAGE}");
            std::process::exit(2);
        }
    }

    let parsed = match parse(&args[1..]) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(e) = run(parsed) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut repo = None;
    let mut project = None;
    let mut commits = 25usize;
    let mut work = None;
    let mut i = 0;
    while i < args.len() {
        let need = |i: usize| -> Result<&String, String> {
            args.get(i + 1)
                .ok_or_else(|| format!("{} needs a value", args[i]))
        };
        match args[i].as_str() {
            "--repo" => {
                repo = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            "--project" => {
                project = Some(need(i)?.replace('\\', "/"));
                i += 2;
            }
            "--commits" => {
                commits = need(i)?.parse().map_err(|_| "--commits needs a number")?;
                i += 2;
            }
            "--work" => {
                work = Some(PathBuf::from(need(i)?));
                i += 2;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(Args {
        repo: repo.ok_or("--repo is required")?,
        project: project.ok_or("--project is required")?,
        commits,
        work,
    })
}

fn run(args: Args) -> Result<(), String> {
    let repo = args
        .repo
        .canonicalize()
        .map_err(|e| format!("cannot read --repo: {e}"))?;

    let work = match args.work {
        Some(w) => w,
        None => std::env::temp_dir().join("librarian-replay"),
    };
    if work.exists() {
        std::fs::remove_dir_all(&work).map_err(|e| format!("cannot clear {work:?}: {e}"))?;
    }

    eprintln!("cloning {} (the source repository is never modified)", plain(&repo));
    git(
        Path::new("."),
        &[
            "clone",
            "--local",
            "--no-checkout",
            "--quiet",
            &plain(&repo),
            &plain(&work),
        ],
    )?;

    let project_dir = Path::new(&args.project)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let log = git(
        &work,
        &[
            "log",
            "--format=%H",
            &format!("-n{}", args.commits),
            "--",
            &project_dir,
        ],
    )?;
    let mut shas: Vec<String> = log.lines().map(|s| s.trim().to_string()).collect();
    shas.reverse(); // oldest first, so consecutive pairs read forwards in time

    if shas.is_empty() {
        return Err(format!("no commits touch {project_dir}"));
    }
    eprintln!("{} commits touch {}", shas.len(), project_dir);

    let csproj = work.join(&args.project);
    let mut replay = Replay::new(repo.clone(), args.project.clone());

    for (n, sha) in shas.iter().enumerate() {
        eprint!("[{:>3}/{}] {} ", n + 1, shas.len(), &sha[..8]);
        git(&work, &["checkout", "--force", "--quiet", sha])?;

        if !csproj.exists() {
            eprintln!("skip - project absent at this commit");
            replay.push(Row::skipped(sha, "project absent"));
            continue;
        }

        let subject = git(&work, &["log", "-1", "--format=%s", sha])
            .unwrap_or_default()
            .trim()
            .to_string();

        match build(&csproj) {
            Err(why) => {
                eprintln!("skip - {why}");
                replay.push(Row::skipped(sha, &why));
            }
            Ok(()) => {
                let iface =
                    find_artifact(&csproj, Artifact::Interface).and_then(|p| hash_file(&p).ok());
                let impl_ = find_artifact(&csproj, Artifact::Implementation)
                    .and_then(|p| hash_file(&p).ok());
                match (iface, impl_) {
                    (Some(i), Some(m)) => {
                        eprintln!("ok");
                        replay.push(Row::built(sha, &subject, i, m));
                    }
                    _ => {
                        eprintln!("skip - artifacts not found after build");
                        replay.push(Row::skipped(sha, "artifacts not found"));
                    }
                }
            }
        }
    }

    let out = replay.render();
    println!("{out}");

    let mut summary = String::new();
    let _ = write!(summary, "{}", replay.summary());
    eprintln!("\n{summary}");
    Ok(())
}

enum Artifact {
    Interface,
    Implementation,
}

/// Build one project, asking for the interface artifact explicitly in case the
/// project does not request it itself.
fn build(csproj: &Path) -> Result<(), String> {
    let dir = csproj.parent().unwrap();
    // A clean build every time. Incremental state would make the hashes a
    // measurement of the cache rather than of the code.
    for stale in ["obj", "bin"] {
        let _ = std::fs::remove_dir_all(dir.join(stale));
    }
    let out = Command::new("dotnet")
        .args([
            "build",
            &csproj.to_string_lossy(),
            "-c",
            "Release",
            "--nologo",
            "-v",
            "quiet",
            "-p:ProduceReferenceAssembly=true",
            "-p:Deterministic=true",
            // Build metadata defeats content identity, and it does so silently.
            // SourceLink stamps the commit hash into AssemblyInformationalVersion,
            // which lands in the interface artifact - so every commit changes the
            // interface whether or not a single declaration moved. Measured
            // without this, a real repository reports that nothing is ever
            // invisible, which is an artifact of the stamp and not a fact about
            // the code.
            "-p:IncludeSourceRevisionInInformationalVersion=false",
            "-p:SourceRevisionId=",
        ])
        .output()
        .map_err(|e| format!("cannot run dotnet: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let text = String::from_utf8_lossy(&out.stdout);
        let first = text
            .lines()
            .find(|l| l.contains("error"))
            .unwrap_or("build failed")
            .trim();
        Err(first.chars().take(90).collect())
    }
}

/// The interface artifact lands under obj in a `ref` directory; the
/// implementation under bin. Both are found by walking rather than by assuming
/// a framework moniker.
fn find_artifact(csproj: &Path, which: Artifact) -> Option<PathBuf> {
    let dir = csproj.parent()?;
    let stem = csproj.file_stem()?.to_string_lossy().to_string();
    let (root, want_ref) = match which {
        Artifact::Interface => (dir.join("obj"), true),
        Artifact::Implementation => (dir.join("bin"), false),
    };
    let mut found = Vec::new();
    walk(&root, &mut found);
    found
        .into_iter()
        .filter(|p| p.extension().map(|e| e == "dll").unwrap_or(false))
        .filter(|p| p.file_stem().map(|s| s == stem.as_str()).unwrap_or(false))
        .find(|p| build::is_interface(p) == want_ref)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// `canonicalize` on Windows returns an extended-length path (`\\?\C:\...`).
/// Git treats that as a remote with an invalid hostname, so it has to come off
/// before any path reaches git.
fn plain(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => rest.to_string(),
        None => s,
    }
}

fn git(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

// Keeps the compiler honest about the unused variant warning when only one
// outcome is constructed in a given run.
#[allow(dead_code)]
fn _outcomes() -> [Outcome; 3] {
    [Outcome::Invisible, Outcome::Propagates, Outcome::Skipped]
}

fn cmd_build(args: &[String]) -> Result<(), String> {
    let csproj = args
        .first()
        .ok_or("build needs a path to a .csproj")
        .map(PathBuf::from)?;
    let catalogue = match args.iter().position(|a| a == "--catalogue") {
        Some(i) => PathBuf::from(args.get(i + 1).ok_or("--catalogue needs a value")?),
        None => build::default_catalogue(),
    };

    let outcomes = build::run(&csproj, &catalogue).map_err(|e| e.to_string())?;
    let last = outcomes.last().ok_or("nothing to build")?;

    // Dependencies first, so the column reads in the order the work happened
    // and a ripple that stopped is visible as the row where it stopped.
    println!(
        "{:<16} {:<14} {:<14} {:>6} {:>7} {:>7}  {}",
        "WORK", "IDENTITY", "PUBLISHES", "IN", "OUT", "MS", "VERDICT"
    );
    for o in &outcomes {
        println!(
            "{:<16} {:<14} {:<14} {:>6} {:>7} {:>7}  {}",
            o.name,
            o.identity.short(),
            match &o.interface {
                Some(i) => i.short().to_string(),
                None => "-".to_string(),
            },
            o.inputs,
            o.outputs,
            benchmarking::ms(o.micros),
            if o.recognised {
                "RECOGNISED - nothing was compiled"
            } else {
                "built"
            }
        );
        for (name, interface) in &o.cited {
            println!("{:<16}   cites {} at {}", "", name, interface.short());
        }
    }

    let recognised = outcomes.iter().filter(|o| o.recognised).count();
    println!();
    println!(
        "works      {} visited, {} recognised, {} compiled",
        outcomes.len(),
        recognised,
        outcomes.len() - recognised
    );
    println!("machine    {}", last.machine.short());
    println!(
        "took       {} ms",
        benchmarking::ms(outcomes.iter().map(|o| o.micros).sum())
    );
    println!(
        "shelf      {:.1} MB  {}",
        last.catalogue_bytes as f64 / 1_048_576.0,
        catalogue.display()
    );
    println!(
        "marginalia {} measurements held  {}",
        last.recorded,
        last.ledger.display()
    );
    Ok(())
}

fn cmd_measure(args: &[String]) -> Result<(), String> {
    let csproj = args
        .first()
        .ok_or("measure needs a path to a .csproj")
        .map(PathBuf::from)?;
    let catalogue = match args.iter().position(|a| a == "--catalogue") {
        Some(i) => PathBuf::from(args.get(i + 1).ok_or("--catalogue needs a value")?),
        None => build::default_catalogue(),
    };
    let runs: usize = match args.iter().position(|a| a == "--runs") {
        Some(i) => args
            .get(i + 1)
            .ok_or("--runs needs a value")?
            .parse()
            .map_err(|_| "--runs needs a number")?,
        None => 5,
    };
    if runs < 2 {
        return Err("--runs must be at least 2: one run is not a measurement".into());
    }

    let scratch = benchmarking::scratch();
    eprintln!("compiling {runs} times with a cold shelf, then recognising {runs} times");

    let compile =
        benchmarking::compile_series(&csproj, runs, &scratch).map_err(|e| e.to_string())?;
    let recognise =
        benchmarking::recognise_series(&csproj, &catalogue, runs).map_err(|e| e.to_string())?;

    for series in [&compile, &recognise] {
        println!("\n=== {} ===", series.what);
        match &series.distribution {
            Some(d) => {
                println!("  runs        {} used of {}", d.used, series.runs.len());
                println!(
                    "  min/med/max {} / {} / {} ms",
                    benchmarking::ms(d.min),
                    benchmarking::ms(d.median),
                    benchmarking::ms(d.max)
                );
                println!("  spread      {:.1}% of the median", d.spread_pct());
                println!(
                    "  phases      identify {}  recall {}  transfer {}  compile {} ms (median)",
                    benchmarking::ms(d.phases.identify),
                    benchmarking::ms(d.phases.recall),
                    benchmarking::ms(d.phases.transfer),
                    benchmarking::ms(d.phases.compile)
                );
            }
            // Only PASS or FAIL. No measurement means the test was wrong.
            None => println!(
                "  NO MEASUREMENT - fewer than two usable runs of {}",
                series.runs.len()
            ),
        }
        for (n, why) in series.discarded() {
            println!("  discarded   run {n}: {why}");
        }
        if series.unstable() > 0 {
            println!(
                "  unstable    {} run(s) saw the machine state move mid-run, kept and flagged",
                series.unstable()
            );
        }
    }

    println!("\n=== Machine state ===");
    for (k, v) in &compile.state {
        println!("  {k:<26} {v}");
    }

    let (Some(c), Some(r)) = (&compile.distribution, &recognise.distribution) else {
        return Err("no measurement, so principle 9 is not answered".into());
    };

    let shelf = benchmarking::Shelf::read(&catalogue, c, r);
    let (pass, why) = shelf.verdict();
    println!("\n=== Principle 9: is the shelf cheaper than the clerk? ===");
    println!("  compile            {} ms (median)", benchmarking::ms(shelf.compile_us));
    println!("  consult            {} ms (median)", benchmarking::ms(shelf.consult_us));
    println!(
        "  saved per hit      {} ms, consulting is {:.0}x cheaper",
        benchmarking::ms(shelf.saved_us().unsigned_abs()),
        shelf.cheaper_by()
    );
    println!(
        "  cost of a miss     {} ms of bookkeeping on a build that recognised nothing",
        benchmarking::ms(shelf.overhead_on_compile_us)
    );
    println!(
        "  shelf              {} bytes over {} works and {} objects",
        shelf.bytes, shelf.works, shelf.objects
    );
    println!("  per work           {} bytes", shelf.bytes_per_work());
    println!(
        "  per second saved   {:.0} bytes",
        shelf.bytes_per_second_saved()
    );
    println!("  verdict            {} - {}", if pass { "PASS" } else { "FAIL" }, why);

    if !pass {
        std::process::exit(1);
    }
    Ok(())
}

fn cmd_explain(args: &[String]) -> Result<(), String> {
    let csproj = args
        .first()
        .ok_or("explain needs a path to a .csproj")
        .map(PathBuf::from)?;
    let catalogue = match args.iter().position(|a| a == "--catalogue") {
        Some(i) => PathBuf::from(args.get(i + 1).ok_or("--catalogue needs a value")?),
        None => build::default_catalogue(),
    };
    let machine = assessments::saved_description(&catalogue);
    let (known, unknown) =
        build::known_interfaces(&csproj, &catalogue).map_err(|e| e.to_string())?;
    let (work, _) = build::identify(&csproj, machine, &known).map_err(|e| e.to_string())?;
    print!("{}", work.canonical());
    println!("\nidentity\t{}", work.identity());

    // A key printed as if it were complete, when a citation's interface is not
    // held yet, would explain a recognition that cannot happen.
    if !unknown.is_empty() {
        println!(
            "\nincomplete\tnot in the catalogue yet, so this key is not the one a build \
             would use: {}",
            unknown.join(", ")
        );
    }
    Ok(())
}
