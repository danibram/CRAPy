//! Purpose: Find exporting modules with no inbound edge or other project reference.
//! Invariants: Paths in the report stay scan-relative. Incomplete searches yield no candidates.
//! Verify: cargo test --locked --test orphans --test cli

use super::{Modules, relative_path};
use crate::{FileReport, ScanRoot, discovery_walker, engine, git::RepositoryWalk};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::{fs, io};

const MAX_BYTES: u64 = 2 * 1024 * 1024;

fn project_root(root: &Path) -> Option<&Path> {
    if !root.is_dir() {
        return None;
    }
    for parent in root.ancestors() {
        if parent.join(".git").try_exists().ok()? {
            return Some(parent);
        }
    }
    Some(root)
}

fn entry_point(path: &Path) -> bool {
    const FOLDERS: &[&str] = &[
        "test",
        "tests",
        "__tests__",
        "e2e",
        "scripts",
        "bin",
        "examples",
        "fixtures",
        "benchmark",
        "benchmarks",
        "bench",
        "pages",
        "routes",
        "api",
        "app",
    ];
    let Some(name) = path.file_name().and_then(std::ffi::OsStr::to_str) else {
        return true;
    };
    if matches!(
        path.file_stem().and_then(std::ffi::OsStr::to_str),
        Some("index" | "main")
    ) {
        return true;
    }
    for part in [".config.", ".test.", ".spec.", ".stories.", ".bench."] {
        if name.contains(part) {
            return true;
        }
    }
    for folder in path.ancestors().skip(1).filter_map(Path::file_name) {
        if FOLDERS.contains(&folder.to_str().unwrap_or_default()) {
            return true;
        }
    }
    false
}

fn separator(c: char) -> bool {
    !name_char(c)
}

fn name_char(c: char) -> bool {
    c == '-' || identifier_char(c)
}

fn identifier_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$')
}

struct Candidate<'a> {
    display: &'a str,
    path: PathBuf,
    stem: &'a str,
    mentioned: bool,
}

#[derive(Default)]
struct Search<'a> {
    by_first_word: HashMap<&'a str, Vec<Candidate<'a>>>,
    protected: BTreeSet<PathBuf>,
}

impl<'a> Search<'a> {
    fn add(&mut self, display: &'a str, path: PathBuf) -> Option<()> {
        let stem = Path::new(display).file_stem()?.to_str()?;
        let first = stem.split(separator).next()?;
        self.by_first_word
            .entry(first)
            .or_default()
            .push(Candidate {
                display,
                path,
                stem,
                mentioned: false,
            });
        Some(())
    }

    fn mentions(&mut self, file: &Path, text: &str) {
        // A stem can contain punctuation, as in "old.parser.ts".
        let mut rest = text;
        for part in text.split_inclusive(separator) {
            let word = part.trim_end_matches(separator);
            if let Some(group) = self.by_first_word.get_mut(word) {
                for candidate in group {
                    if candidate.path != file
                        && let Some(tail) = rest.strip_prefix(candidate.stem)
                        && !tail.starts_with(name_char)
                    {
                        candidate.mentioned = true;
                    }
                }
            }
            rest = &rest[part.len()..];
        }
    }

    fn inspect(&mut self, project: &Path, path: &Path) -> Option<()> {
        let Some(text) = read_text(path).ok()? else {
            return Some(());
        };
        let file = path.strip_prefix(project).ok()?;
        self.mentions(file, &text);
        for name in ["import", "require"] {
            for (start, _) in text.match_indices(name) {
                if let Some(prefix) = computed_prefix(&text[..start], &text[start + name.len()..]) {
                    let folder = prefix.rsplit_once('/').unwrap_or(("", "")).0;
                    self.protected.extend(relative_path(file.to_str()?, folder));
                }
            }
        }
        Some(())
    }

    fn finish(self) -> Vec<String> {
        let mut paths = Vec::new();
        for candidate in self.by_first_word.into_values().flatten() {
            if !candidate.mentioned && !protected(&candidate.path, &self.protected) {
                paths.push(candidate.display.to_owned());
            }
        }
        paths.sort();
        paths
    }
}

fn protected(path: &Path, folders: &BTreeSet<PathBuf>) -> bool {
    for dir in path.ancestors() {
        if folders.contains(dir) {
            return true;
        }
    }
    false
}

fn read_text(path: &Path) -> io::Result<Option<String>> {
    if !engine::project_file(path) || fs::metadata(path)?.len() > MAX_BYTES {
        return Ok(None);
    }
    let bytes = fs::read(path)?;
    if bytes.contains(&0) {
        return Ok(None);
    }
    Ok(String::from_utf8(bytes).ok())
}

fn candidates<'a>(base: &Path, files: &'a [FileReport], modules: &Modules) -> Option<Search<'a>> {
    let mut search = Search::default();
    for file in files {
        if !file.exports {
            continue;
        }
        let Some(deps) = modules.javascript_and_typescript.get(&file.path) else {
            continue;
        };
        let path = base.join(&file.path);
        if deps.fan_in == 0 && !entry_point(&path) {
            search.add(&file.path, path)?;
        }
    }
    (!search.by_first_word.is_empty()).then_some(search)
}

pub(super) fn find(
    scan: &ScanRoot,
    files: &[FileReport],
    modules: &Modules,
) -> Option<Vec<String>> {
    let root = scan.path.as_ref()?.canonicalize().ok()?;
    let project = project_root(&root)?;
    let mut search = candidates(root.strip_prefix(project).ok()?, files, modules)?;
    if scan.snapshot {
        search_repository(project, &mut search)?;
    } else {
        search_project(project, &mut search)?;
    }
    Some(search.finish())
}

fn search_repository(project: &Path, search: &mut Search) -> Option<()> {
    let mut walk = RepositoryWalk::for_project(project).ok()?;
    let mut depth = 1;
    loop {
        let mut more = false;
        for entry in walk.level(depth).ok()? {
            let entry = entry.ok()?;
            if entry.error().is_some() {
                return None;
            }
            if entry.depth() == depth {
                more |= inspect_entry(project, search, &mut walk, &entry)?;
            }
        }
        if !more {
            return Some(());
        }
        depth += 1;
    }
}

fn inspect_entry(
    project: &Path,
    search: &mut Search,
    walk: &mut RepositoryWalk<'_>,
    entry: &ignore::DirEntry,
) -> Option<bool> {
    let kind = entry.file_type()?;
    if kind.is_dir() {
        return walk.descend(entry.path().strip_prefix(project).ok()?).ok();
    }
    if kind.is_file() {
        search.inspect(project, entry.path())?;
    }
    Some(false)
}

fn search_project(project: &Path, search: &mut Search) -> Option<()> {
    for entry in discovery_walker(project).build() {
        let entry = entry.ok()?;
        if entry.error().is_some() {
            return None;
        }
        if entry.file_type()?.is_file() {
            search.inspect(project, entry.path())?;
        }
    }
    Some(())
}

fn skip_trivia(mut text: &str) -> Option<&str> {
    loop {
        text = text.trim_start();
        if let Some(comment) = text.strip_prefix("/*") {
            text = comment.split_once("*/")?.1;
        } else if let Some(comment) = text.strip_prefix("//") {
            text = comment.split_once('\n')?.1;
        } else {
            return Some(text);
        }
    }
}

fn computed_prefix<'a>(before: &str, after: &'a str) -> Option<&'a str> {
    if before.ends_with(identifier_char) {
        return None;
    }
    let args = skip_trivia(after)?.strip_prefix('(')?;
    let mut args = skip_trivia(args)?;
    let mut depth = 0;
    while let Some(inner) = args.strip_prefix('(') {
        args = skip_trivia(inner)?;
        depth += 1;
    }
    argument_prefix(args, depth)
}

fn argument_prefix(args: &str, depth: usize) -> Option<&str> {
    let quote = match args.chars().next()? {
        ')' => return None,
        quote @ ('\'' | '"' | '`') => quote,
        _ => return Some(""),
    };
    let literal = &args[1..];
    let (value, tail) = literal.split_once(quote)?;
    let (tail, open_groups) = after_grouping(tail, depth)?;
    if open_groups > 0 && tail.starts_with(',') {
        return Some("");
    }
    if quote == '`'
        && let Some((prefix, _)) = value.split_once("${")
    {
        return Some(prefix);
    }
    (!tail.starts_with([')', ','])).then_some(value)
}

fn after_grouping(tail: &str, mut depth: usize) -> Option<(&str, usize)> {
    let mut tail = skip_trivia(tail)?;
    while depth > 0
        && let Some(rest) = tail.strip_prefix(')')
    {
        tail = skip_trivia(rest)?;
        depth -= 1;
    }
    Some((tail, depth))
}

#[cfg(test)]
mod tests {
    use super::{Search, computed_prefix};

    #[test]
    fn a_missing_file_stops_the_orphan_search() {
        let project = tempfile::tempdir().unwrap();
        let missing = project.path().join("loader.js");
        assert_eq!(Search::default().inspect(project.path(), &missing), None);
    }

    #[test]
    fn grouping_the_prefix_preserves_the_computed_path() {
        let call = "((/* folder */ ('../rates/') /* suffix */) + name)";
        assert_eq!(computed_prefix("", call), Some("../rates/"));
    }

    #[test]
    fn grouping_a_literal_keeps_it_static() {
        assert_eq!(computed_prefix("", "(('./a.js')) + name"), None);
        assert_eq!(computed_prefix("", "(('./a.js'), options)"), None);
    }

    #[test]
    fn a_grouped_comma_discards_the_first_prefix() {
        assert_eq!(
            computed_prefix("", "((('./lang/') /* skip */, name))"),
            Some("")
        );
        assert_eq!(computed_prefix("", "((`./lang/${id}`, name))"), Some(""));
    }
}
