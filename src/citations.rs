//! Citations — what one piece of work depends on, and what it reads of it.
//!
//! A scholar citing another work cites the published text, not the author's
//! drafts. If the author rewrites a paragraph without changing the sentence you
//! quoted, your citation still holds and your own work does not need rewriting.
//!
//! That is the whole mechanism this module exists to support. Experiment 002
//! found that 16 of 29 real commits to a real project changed the implementation
//! and left the interface byte-identical. Under the timestamp rule every one of
//! those forced each dependent to rebuild. A dependent keyed on its
//! dependency's *interface* rather than on its artifacts does not.
//!
//! Until this module existed, a dependent's identity did not mention its
//! dependencies at all — which was not merely a missed saving, it was wrong:
//! a dependency could change and the dependent would still be recognised. That
//! is the silent failure principle 7 exists to prevent, and it is fixed here in
//! the same change that earns the saving.
//!
//! Nothing here reads a clock, and a citation that cannot be resolved is an
//! error rather than an omission. Dropping a citation we failed to parse would
//! mean keying a dependent on less than it actually reads.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// One work citing another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Citation {
    /// How a dependent refers to the cited work.
    ///
    /// Taken from the project file's own name. `AssemblyName` can override what
    /// the assembly ends up called, which would make this label and the output
    /// file disagree; the label only has to be a stable name for *which work is
    /// cited*, and the file stem is that.
    pub name: String,
    /// Where the cited work is defined.
    pub project: PathBuf,
}

/// The citation graph reachable from one project.
#[derive(Debug)]
pub struct Graph {
    /// Every project involved, dependencies before the works that cite them,
    /// with the root last. Built once, so nothing downstream re-parses.
    pub order: Vec<PathBuf>,
    /// What each project directly cites.
    pub cites: BTreeMap<PathBuf, Vec<Citation>>,
}

impl Graph {
    /// Does anything in this graph cite that project?
    ///
    /// A work nothing cites owes nobody an interface. A work something cites
    /// must publish one, or its dependents would be keyed on nothing.
    pub fn is_cited(&self, project: &Path) -> bool {
        self.cites
            .values()
            .flatten()
            .any(|c| c.project.as_path() == project)
    }
}

/// How this work is referred to by the works that cite it.
pub fn name_of(csproj: &Path) -> String {
    csproj
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "unnamed".into())
}

/// What one project directly cites.
pub fn cited(csproj: &Path) -> io::Result<Vec<Citation>> {
    let text = std::fs::read_to_string(csproj)?;
    let dir = csproj
        .parent()
        .ok_or_else(|| io::Error::other("project has no directory"))?;

    let mut out = Vec::new();
    for include in includes(&text) {
        // Project files are written on Windows and read everywhere.
        let relative = include.replace('\\', "/");
        let project = dir.join(&relative);
        if !project.exists() {
            return Err(io::Error::other(format!(
                "{} cites {}, which is not there",
                csproj.display(),
                relative
            )));
        }
        let project = plain(&project);
        out.push(Citation {
            name: name_of(&project),
            project,
        });
    }
    out.sort_by(|a, b| a.project.cmp(&b.project));
    out.dedup();
    Ok(out)
}

/// Walk the citations from one project, dependencies first.
pub fn graph(root: &Path) -> io::Result<Graph> {
    let mut g = Graph {
        order: Vec::new(),
        cites: BTreeMap::new(),
    };
    let mut open: Vec<PathBuf> = Vec::new();
    visit(&plain(root), &mut open, &mut g)?;
    Ok(g)
}

fn visit(project: &Path, open: &mut Vec<PathBuf>, g: &mut Graph) -> io::Result<()> {
    if g.cites.contains_key(project) {
        // A diamond: reached twice, placed once.
        return Ok(());
    }
    if open.iter().any(|p| p == project) {
        let mut path: Vec<String> = open.iter().map(|p| name_of(p)).collect();
        path.push(name_of(project));
        return Err(io::Error::other(format!(
            "citation cycle: {}",
            path.join(" cites ")
        )));
    }

    open.push(project.to_path_buf());
    let direct = cited(project)?;
    for c in &direct {
        visit(&c.project, open, g)?;
    }
    open.pop();

    g.cites.insert(project.to_path_buf(), direct);
    g.order.push(project.to_path_buf());
    Ok(())
}

/// Every `Include` on every `<ProjectReference>` element.
///
/// Scanned rather than parsed as XML: a project file is the one input we cannot
/// afford to take a dependency to read, and the shape we need from it is this
/// narrow. A `<ProjectReference>` we fail to read is an error upstream, never a
/// silently shorter citation list.
fn includes(text: &str) -> Vec<String> {
    const TAG: &str = "<ProjectReference";
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(TAG) {
        rest = &rest[at + TAG.len()..];
        let end = rest.find('>').unwrap_or(rest.len());
        if let Some(value) = attribute(&rest[..end], "Include") {
            out.push(value);
        }
        rest = &rest[end..];
    }
    out
}

/// One attribute's value out of an element's text, either quoting style.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let at = tag.find(name)?;
    let after = tag[at + name.len()..].trim_start().strip_prefix('=')?.trim_start();
    let quote = after.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let body = &after[1..];
    Some(body[..body.find(quote)?].to_string())
}

/// An absolute path with Windows's extended-length prefix taken off.
///
/// `canonicalize` returns `\\?\C:\...`, which is correct and which several
/// external tools refuse. Two spellings of one path would also be two keys in
/// the graph, so this is about correctness here and not only about tidiness.
fn plain(path: &Path) -> PathBuf {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    match canonical.to_string_lossy().strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => canonical,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let p = std::env::temp_dir().join(format!("librarian-cite-{name}"));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Scratch(p)
        }

        /// A project file citing others, by directory name.
        fn project(&self, name: &str, cites: &[&str]) -> PathBuf {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let mut body = String::from("<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n");
            for c in cites {
                body.push_str(&format!(
                    "    <ProjectReference Include=\"..\\{c}\\{c}.csproj\" />\n"
                ));
            }
            body.push_str("  </ItemGroup>\n</Project>\n");
            let path = dir.join(format!("{name}.csproj"));
            std::fs::write(&path, body).unwrap();
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(paths: &[PathBuf]) -> Vec<String> {
        paths.iter().map(|p| name_of(p)).collect()
    }

    #[test]
    fn a_windows_path_in_a_reference_resolves() {
        let s = Scratch::new("windows-path");
        s.project("Library", &[]);
        let app = s.project("App", &["Library"]);
        let c = cited(&app).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].name, "Library");
        assert!(c[0].project.exists());
    }

    #[test]
    fn both_quoting_styles_are_read() {
        let s = Scratch::new("quotes");
        s.project("Library", &[]);
        let app = s.project("App", &[]);
        std::fs::write(
            &app,
            "<Project><ItemGroup>\n\
             <ProjectReference Include='../Library/Library.csproj' />\n\
             </ItemGroup></Project>",
        )
        .unwrap();
        assert_eq!(cited(&app).unwrap().len(), 1);
    }

    #[test]
    fn dependencies_come_before_the_works_that_cite_them() {
        let s = Scratch::new("order");
        s.project("Core", &[]);
        s.project("Middle", &["Core"]);
        let app = s.project("App", &["Middle"]);
        assert_eq!(names(&graph(&app).unwrap().order), ["Core", "Middle", "App"]);
    }

    #[test]
    fn a_diamond_is_placed_once() {
        let s = Scratch::new("diamond");
        s.project("Core", &[]);
        s.project("Left", &["Core"]);
        s.project("Right", &["Core"]);
        let app = s.project("App", &["Left", "Right"]);
        let order = names(&graph(&app).unwrap().order);
        assert_eq!(order.iter().filter(|n| *n == "Core").count(), 1);
        // Whatever order the branches come in, Core precedes both.
        let core = order.iter().position(|n| n == "Core").unwrap();
        for n in ["Left", "Right", "App"] {
            assert!(core < order.iter().position(|x| x == n).unwrap());
        }
    }

    #[test]
    fn a_cycle_is_an_error_not_a_hang() {
        let s = Scratch::new("cycle");
        s.project("A", &["B"]);
        s.project("B", &["A"]);
        let a = s.0.join("A").join("A.csproj");
        let e = graph(&a).unwrap_err().to_string();
        assert!(e.contains("cycle"), "{e}");
    }

    #[test]
    fn a_citation_that_is_not_there_is_an_error_never_dropped() {
        let s = Scratch::new("missing");
        let app = s.project("App", &["Absent"]);
        let e = cited(&app).unwrap_err().to_string();
        assert!(e.contains("not there"), "{e}");
    }

    #[test]
    fn a_project_citing_nothing_is_its_own_whole_graph() {
        let s = Scratch::new("leaf");
        let lib = s.project("Library", &[]);
        let g = graph(&lib).unwrap();
        assert_eq!(names(&g.order), ["Library"]);
        assert!(!g.is_cited(&plain(&lib)));
    }

    #[test]
    fn a_cited_work_knows_it_is_cited() {
        let s = Scratch::new("is-cited");
        let lib = s.project("Library", &[]);
        let app = s.project("App", &["Library"]);
        let g = graph(&app).unwrap();
        assert!(g.is_cited(&plain(&lib)), "Library is cited by App");
        assert!(!g.is_cited(&plain(&app)), "nothing cites App");
    }
}
