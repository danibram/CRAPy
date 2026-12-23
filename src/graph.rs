//! Purpose: Report local JS and TS dependencies and possible orphan modules.
//! Invariants: Only context requests inspect the project. Graph evidence never changes a verdict.
//! Verify: cargo test --locked --test orphans --test cli

mod literal;
mod orphans;

use crate::{FileReport, ScanRoot};
use petgraph::{Direction, algo::kosaraju_scc, graphmap::DiGraphMap};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

#[derive(Default, Debug, Serialize)]
pub struct Modules {
    pub javascript_and_typescript: BTreeMap<String, Dependencies>,
    pub cycles: Vec<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub possible_orphans: Vec<String>,
}

impl Modules {
    pub fn is_empty(&self) -> bool {
        self.javascript_and_typescript.is_empty()
    }
}

#[derive(Debug, Serialize)]
pub struct Dependencies {
    pub imports: BTreeSet<String>,
    pub fan_in: usize,
    pub fan_out: usize,
    pub instability: Option<f64>,
}

fn relative_path(file: &str, import: &str) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for part in Path::new(file).parent()?.join(import).components() {
        match part {
            Component::Normal(p) => path.push(p),
            Component::ParentDir if path.pop() => {}
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(path)
}

fn source_extensions(path: &Path) -> &'static [&'static str] {
    match path.extension().and_then(|e| e.to_str()) {
        Some("js") | Some("jsx") => &["ts", "tsx"],
        Some("mjs") => &["mts"],
        Some("cjs") => &["cts"],
        _ => &[],
    }
}

const MODULE_EXTENSIONS: [&str; 8] = ["ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts"];

fn resolve_source<'a>(path: &Path, paths: &BTreeSet<&'a str>) -> Option<&'a str> {
    if let Some(p) = paths.get(path.to_str()?) {
        return Some(*p);
    }
    for ext in source_extensions(path) {
        if let Some(p) = paths.get(path.with_extension(ext).to_str()?) {
            return Some(*p);
        }
    }
    None
}

fn resolve<'a>(file: &str, import: &str, paths: &BTreeSet<&'a str>) -> Option<&'a str> {
    if !import.starts_with('.') {
        return None;
    }
    let path = relative_path(file, import)?;
    let base = import.rsplit(std::path::is_separator).next()?;
    let folder = matches!(base, "" | "." | "..");
    if !folder && let Some(target) = resolve_source(&path, paths) {
        return Some(target);
    }

    // Try all file extensions before the folder's indexes.
    let mut indexes = Vec::new();
    for name in MODULE_EXTENSIONS
        .into_iter()
        .flat_map(|ext| [format!("{base}.{ext}"), format!("{base}/index.{ext}")])
    {
        if let Some((_, index)) = name.split_once('/') {
            indexes.push(path.join(index).to_string_lossy().into_owned());
        } else if !folder
            && let Some(target) = paths.get(path.with_file_name(name).to_string_lossy().as_ref())
        {
            return Some(*target);
        }
    }
    indexes
        .iter()
        .find_map(|candidate| paths.get(candidate.as_str()).copied())
}

pub fn analyze(files: &[FileReport], root: &ScanRoot) -> Modules {
    let mut graph = DiGraphMap::<&str, ()>::new();
    let mut result = Modules::default();
    let sources = files
        .iter()
        .filter(|f| matches!(f.language.as_str(), "javascript" | "typescript" | "tsx"));
    let paths: BTreeSet<_> = sources.clone().map(|f| f.path.as_str()).collect();
    for f in sources {
        let path = f.path.as_str();
        graph.add_node(path);
        for import in &f.imports {
            if let Some(target) = resolve(path, import, &paths) {
                graph.add_edge(path, target, ());
            }
        }
    }
    for path in graph.nodes() {
        let imports: BTreeSet<_> = graph.neighbors(path).map(String::from).collect();
        let fan_in = graph.neighbors_directed(path, Direction::Incoming).count();
        let fan_out = imports.len();
        let total = fan_in + fan_out;
        let instability = (total > 0).then(|| fan_out as f64 / total as f64);
        result.javascript_and_typescript.insert(
            path.into(),
            Dependencies {
                imports,
                fan_in,
                fan_out,
                instability,
            },
        );
    }
    for group in kosaraju_scc(&graph) {
        if group.len() > 1 || graph.contains_edge(group[0], group[0]) {
            let mut members: Vec<String> = group.into_iter().map(String::from).collect();
            members.sort();
            result.cycles.push(members);
        }
    }
    result.cycles.sort();
    result.possible_orphans = orphans::find(root, files, &result).unwrap_or_default();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::MAIN_SEPARATOR;

    #[test]
    fn folder_imports_use_the_native_index_path() {
        let index = format!("pkg{MAIN_SEPARATOR}index.ts");
        let paths = BTreeSet::from(["pkg.js", index.as_str()]);
        assert_eq!(resolve("a.ts", "./pkg/", &paths), Some(index.as_str()));
        assert_eq!(resolve("a.ts", "./pkg", &paths), Some("pkg.js"));
    }

    #[test]
    fn a_folder_without_an_index_never_resolves_to_a_file() {
        let paths = BTreeSet::from(["pkg.ts"]);
        assert_eq!(resolve("a.ts", "./pkg/.", &paths), None);
        assert_eq!(resolve("a.ts", "./pkg.js/", &paths), None);
    }
}
