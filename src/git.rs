//! Purpose: Build snapshots of a Git revision and the working tree for comparison.
//! Invariants: Reads leave the checkout and index untouched. Churn affects ranking only.
//! Verify: cargo test --locked --test git

mod rules;

use crate::{ChangedHunk, LineChange, PathEdit, discover, discovery_walker, engine};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

type Result<T> = std::result::Result<T, String>;

pub struct Snapshots {
    _storage: TempDir,
    source: PathBuf,
    base: PathBuf,
    candidate: PathBuf,
    base_sha: String,
    candidate_id: String,
    base_exclusions: Vec<PathBuf>,
    candidate_exclusions: Vec<PathBuf>,
    edits: Vec<Edit>,
    churn: Churn,
}

/// Commits inspected for churn, counted back from the base along the first parent.
pub const CHURN_WINDOW: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FileChurn {
    /// Candidate path, or the base path for a deleted file.
    pub path: String,
    pub base_path: Option<String>,
    /// `None` when history for the base path is unavailable.
    pub commits: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Churn {
    pub inspected: usize,
    pub shallow: bool,
    pub files: Vec<FileChurn>,
    pub diagnostics: Vec<String>,
}

impl Churn {
    fn from_window(base_sha: &str, window: &Result<Vec<String>>, shallow: bool) -> Self {
        let mut diagnostics = Vec::new();
        let inspected = match window {
            Ok(window) => window.len(),
            Err(error) => {
                diagnostics.push(format!("History unavailable at {base_sha}. {error}"));
                0
            }
        };
        if shallow {
            diagnostics.push("Shallow history. Counts cover only the commits present.".into());
        }
        Self {
            inspected,
            shallow,
            files: Vec::new(),
            diagnostics,
        }
    }

    /// Highest count first, then path. Unavailable history is left out.
    pub fn hotspots(&self) -> Vec<(&str, usize)> {
        rank_hotspots(&self.files)
    }
}

/// Orders by descending count, then path, whatever the input order.
pub fn rank_hotspots(files: &[FileChurn]) -> Vec<(&str, usize)> {
    let mut ranked: Vec<_> = files
        .iter()
        .filter_map(|file| file.commits.map(|n| (file.path.as_str(), n)))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    ranked
}

struct Edit {
    old: Option<String>,
    new: Option<String>,
    hunks: Vec<ChangedHunk>,
}

impl Snapshots {
    /// Scan one copy with coverage paths relative to the selected working directory.
    /// Set `module_root` to a canonical directory to confine Go manifest reads to it.
    pub fn analyze(
        &self,
        side: crate::ComparisonSide,
        policy: crate::Policy,
        coverage_paths: &[PathBuf],
        model: crate::HealthModel,
        module_root: Option<&Path>,
    ) -> Result<crate::Report> {
        let root = match side {
            crate::ComparisonSide::Base => self.base_path(),
            crate::ComparisonSide::Candidate => self.candidate_path(),
        };
        let snapshot = crate::coverage::Snapshot {
            root,
            source: &self.source,
            module_root,
        };
        crate::analyze_files(root, policy, coverage_paths, model, Some(snapshot))
    }

    pub fn base_path(&self) -> &Path {
        &self.base
    }

    pub fn candidate_path(&self) -> &Path {
        &self.candidate
    }

    pub fn base_sha(&self) -> &str {
        &self.base_sha
    }

    pub fn candidate_id(&self) -> &str {
        &self.candidate_id
    }

    pub fn base_exclusions(&self) -> &[PathBuf] {
        &self.base_exclusions
    }

    pub fn candidate_exclusions(&self) -> &[PathBuf] {
        &self.candidate_exclusions
    }

    pub fn churn(&self) -> &Churn {
        &self.churn
    }

    pub fn edits(&self) -> Vec<PathEdit<'_>> {
        self.edits
            .iter()
            .map(|edit| PathEdit {
                old_path: edit.old.as_deref(),
                new_path: edit.new.as_deref(),
                hunks: &edit.hunks,
            })
            .collect()
    }
}

fn io<T>(result: std::io::Result<T>) -> Result<T> {
    result.map_err(|error| error.to_string())
}

fn utf8(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes).map_err(|error| error.to_string())
}

fn git(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command.current_dir(dir);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
        ])
        .env("LC_ALL", "C")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        );
    command
}

fn failed(output: Output) -> String {
    format!(
        "Git exited with {}. {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    )
}

fn checked(command: &mut Command) -> Result<Vec<u8>> {
    let output = io(command.output())?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failed(output))
    }
}

fn resolve_object(repo: &Path, revision: &str) -> Result<String> {
    let output = checked(git(repo).args(["rev-parse", "--verify", "--end-of-options", revision]))?;
    let oid = utf8(&output)?.trim();
    if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Git returned an invalid object ID".into());
    }
    Ok(oid.to_owned())
}

fn safe_path(path: &Path) -> Result<()> {
    for component in path.components() {
        match component {
            Component::Normal(name)
                if name != ".git"
                    && (!cfg!(windows) || !name.to_string_lossy().contains(['\\', ':'])) => {}
            _ => return Err(format!("Unsafe snapshot path {path:?}")),
        }
    }
    if path.as_os_str().is_empty() {
        return Err("Empty snapshot path".into());
    }
    Ok(())
}

fn relative_name(path: &Path) -> Result<String> {
    safe_path(path)?;
    path.iter()
        .map(|part| {
            part.to_str()
                .ok_or_else(|| format!("Non-UTF-8 snapshot path {path:?}"))
        })
        .collect::<Result<Vec<_>>>()
        .map(|parts| parts.join("/"))
}

fn native_path(raw: &[u8]) -> Result<&Path> {
    #[cfg(windows)]
    if raw.iter().any(|byte| matches!(byte, b'\\' | b':')) {
        return Err(format!(
            "Unsafe Git path {:?}",
            String::from_utf8_lossy(raw)
        ));
    }
    os_path(raw)
}

fn os_path(raw: &[u8]) -> Result<&Path> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(Path::new(std::ffi::OsStr::from_bytes(raw)))
    }
    #[cfg(not(unix))]
    Ok(Path::new(utf8(raw)?))
}

fn tree_path(raw: &[u8]) -> Result<&Path> {
    let path = native_path(raw)?;
    safe_path(path)?;
    // Git paths use canonical slash-separated components.
    if raw
        .split(|&byte| byte == b'/')
        .any(|part| matches!(part, b"" | b"." | b".."))
    {
        return Err(format!("Unsafe Git path {path:?}"));
    }
    Ok(path)
}

fn records(bytes: &[u8]) -> Result<impl Iterator<Item = &[u8]>> {
    let bytes = if bytes.is_empty() {
        bytes
    } else {
        bytes
            .strip_suffix(b"\0")
            .ok_or("Missing Git path terminator")?
    };
    Ok(bytes
        .split(|&byte| byte == 0)
        .filter(|record| !record.is_empty()))
}

fn populate_snapshot(
    root: &Path,
    mut populate: impl FnMut(&Path, &mut BTreeSet<PathBuf>) -> Result<Vec<PathBuf>>,
) -> Result<BTreeSet<PathBuf>> {
    let mut inventory = BTreeSet::new();
    let mut frontier = vec![PathBuf::new()];
    let mut depth = 1;
    while !frontier.is_empty() {
        let mut children = BTreeSet::new();
        for parent in frontier {
            for child in populate(&parent, &mut inventory)? {
                fs::create_dir(root.join(&child))
                    .map_err(|error| snapshot_create_error(&child, error))?;
                children.insert(child);
            }
        }
        if children.is_empty() {
            break;
        }

        // The depth limit lets the walker select child directories before they need rules.
        frontier = Vec::new();
        for entry in discovery_walker(root).max_depth(Some(depth)).build() {
            let entry = entry.map_err(|error| error.to_string())?;
            if entry.depth() == depth && entry.file_type().is_some_and(|kind| kind.is_dir()) {
                let child = entry
                    .path()
                    .strip_prefix(root)
                    .map_err(|error| error.to_string())?;
                children.remove(child);
                frontier.push(child.to_owned());
            }
        }
        for child in children {
            io(fs::remove_dir(root.join(&child)))?;
            inventory.insert(child);
        }
        depth += 1;
    }
    Ok(inventory)
}

fn snapshot_create_error(path: &Path, error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::AlreadyExists {
        return format!(
            "Snapshot path collision at {path:?}. Use a temporary filesystem that can represent both paths."
        );
    }
    format!("Cannot create snapshot entry {path:?}. {error}")
}

fn create_snapshot_file(root: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = fs::File::create_new(root.join(path))
        .map_err(|error| snapshot_create_error(path, error))?;
    io(file.write_all(bytes))
}

fn read_blob(input: &mut impl Write, output: &mut impl BufRead, oid: &str) -> Result<Vec<u8>> {
    io(writeln!(input, "{oid}"))?;
    let mut header = String::new();
    io(output.read_line(&mut header))?;
    let fields: Vec<_> = header.split_whitespace().collect();
    let [actual, "blob", size] = fields.as_slice() else {
        return Err(format!("Cannot read Git blob {oid}. {header:?}"));
    };
    if *actual != oid {
        return Err(format!("Unexpected Git blob {actual} for {oid}"));
    }
    let size = size.parse::<usize>().map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    io(output.take(size as u64).read_to_end(&mut bytes))?;
    let mut separator = [0];
    io(output.read_exact(&mut separator))?;
    if bytes.len() != size || separator != [b'\n'] {
        return Err(format!("Incomplete Git blob {oid}"));
    }
    Ok(bytes)
}

fn base_files(
    repo: &Path,
    sha: &str,
    selection: &Path,
    source: &Path,
    base: &Path,
) -> Result<BTreeSet<PathBuf>> {
    let tree = checked(git(repo).args(["ls-tree", "-r", "-t", "-z", "--full-tree", sha]))?;
    let mut entries = BTreeMap::new();
    let mut children = BTreeMap::<_, Vec<_>>::new();
    for record in records(&tree)? {
        let tab = record
            .iter()
            .position(|&byte| byte == b'\t')
            .ok_or("Invalid tree record")?;
        let path = tree_path(&record[tab + 1..])?;
        let mut metadata = utf8(&record[..tab])?.split(' ');
        let mode = metadata.next().ok_or("Missing tree mode")?;
        let kind = metadata.next().ok_or("Missing tree object type")?;
        let oid = metadata.next().ok_or("Missing tree object ID")?;
        let Ok(relative) = path.strip_prefix(selection) else {
            continue;
        };
        if entries.insert(relative, (mode, kind, oid)).is_some() {
            return Err(format!("Duplicate tree path {path:?}"));
        }
        if let Some(parent) = relative.parent() {
            children.entry(parent).or_default().push(relative);
        }
    }

    let mut batch = io(git(repo)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn())?;
    let mut input = batch.stdin.take().expect("piped Git input");
    let mut output = BufReader::new(batch.stdout.take().expect("piped Git output"));
    let mut blob = |oid| read_blob(&mut input, &mut output, oid);
    let result = populate_snapshot(base, |parent, inventory| {
        let mut dirs = Vec::new();
        for path in children.get(parent).into_iter().flatten().copied() {
            let (mode, kind, oid) = entries[path];
            if kind == "tree" {
                dirs.push(path.to_owned());
                continue;
            }
            inventory.insert(path.to_owned());
            let rule = rules::lookup_name(path);
            let mut rule_file = match rule {
                Some(name) if matches!(mode, "100644" | "100755" | "120000") && kind == "blob" => {
                    let file = fs::File::create_new(base.join(path))
                        .map_err(|error| snapshot_create_error(path, error))?;
                    let loaded = base_rule_is_loaded(source, base, parent, path, name)?;
                    if mode == "120000" && !loaded {
                        continue;
                    }
                    Some(file)
                }
                _ => None,
            };
            let oid = match (mode, kind) {
                ("100644" | "100755", "blob") if rule_file.is_some() || engine::supported(path) => {
                    oid
                }
                ("120000", "blob") if rule_file.is_some() => rules::resolve(path, |target| {
                    Ok(match entries.get(target).copied() {
                        Some(("040000", "tree", _)) => rules::Entry::Directory,
                        Some(("100644" | "100755", "blob", oid)) => rules::Entry::File(oid),
                        Some(("120000", "blob", oid)) => {
                            rules::Entry::Link(native_path(&blob(oid)?)?.to_owned())
                        }
                        _ => rules::Entry::Unsupported,
                    })
                })?,
                _ => continue,
            };
            let bytes = blob(oid)?;
            if let Some(file) = &mut rule_file {
                io(file.write_all(&bytes))?;
            } else {
                create_snapshot_file(base, path, &bytes)?;
            }
        }
        Ok(dirs)
    });
    drop(input);
    drop(output);
    let status = io(batch.wait());
    let inventory = result?;
    if !status?.success() {
        return Err("Git blob reader failed".into());
    }
    Ok(inventory)
}

fn discover_paths(root: &Path) -> Result<BTreeSet<PathBuf>> {
    let mut errors = Vec::new();
    let paths = discover(root, &mut errors);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    paths
        .into_iter()
        .map(|path| {
            path.strip_prefix(root)
                .map(Path::to_owned)
                .map_err(|error| error.to_string())
        })
        .collect()
}

fn literal_entry(requested: &Path, metadata: &fs::Metadata) -> Result<PathBuf> {
    let parent = requested.parent().ok_or("Missing lookup parent")?;
    let name = requested.file_name().ok_or("Missing lookup name")?;
    let mut entries = Vec::new();
    for entry in io(fs::read_dir(parent))? {
        let entry = io(entry)?;
        if entry.file_name() == name {
            return Ok(entry.path());
        }
        entries.push(entry.path());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let mut alias = None;
        for entry in entries {
            if entry.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            let other = io(fs::symlink_metadata(&entry))?;
            if (other.dev(), other.ino()) == (metadata.dev(), metadata.ino()) {
                if alias.is_some() {
                    return Err(format!("Ambiguous lookup for {requested:?}"));
                }
                alias = Some(entry);
            }
        }
        if let Some(alias) = alias {
            return Ok(alias);
        }
    }
    #[cfg(not(unix))]
    if !metadata.is_symlink() {
        let resolved = io(requested.canonicalize())?;
        if entries.contains(&resolved) {
            return Ok(resolved);
        }
    }
    Err(format!("Cannot find literal entry for {requested:?}"))
}

fn literal_lookup(requested: &Path) -> Result<Option<PathBuf>> {
    match fs::symlink_metadata(requested) {
        Ok(metadata) => Ok(Some(literal_entry(requested, &metadata)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn base_rule_is_loaded(
    source: &Path,
    base: &Path,
    parent: &Path,
    path: &Path,
    canonical: &str,
) -> Result<bool> {
    let variant = path.file_name().ok_or("Missing rule name")?;
    if variant == canonical {
        return Ok(true);
    }
    let mut source_parent = source.to_owned();
    for part in parent {
        let literal = io(fs::read_dir(&source_parent))?
            .map(io)
            .find(|entry| {
                entry.as_ref().is_err()
                    || entry.as_ref().is_ok_and(|entry| entry.file_name() == part)
            })
            .transpose()?;
        let Some(literal) = literal else {
            return Err(format!("Cannot establish source rule lookup for {path:?}"));
        };
        if !io(literal.file_type())?.is_dir() {
            return Err(format!(
                "Source rule parent is not a real directory at {:?}",
                literal.path()
            ));
        }
        source_parent = literal.path();
    }
    let canonical_lookup = literal_lookup(&source_parent.join(canonical))?;
    let variant_lookup = literal_lookup(&source_parent.join(variant))?;
    let temporary_lookup = literal_lookup(&base.join(parent).join(canonical))?;
    rules::check_variant(
        path,
        canonical,
        canonical_lookup.as_deref().and_then(Path::file_name),
        variant_lookup.as_deref().and_then(Path::file_name),
        temporary_lookup.as_deref() == Some(base.join(path).as_path()),
    )
}

fn directory(repo: &Path, selection: &Path) -> Result<PathBuf> {
    let mut root = repo.to_owned();
    for part in selection {
        let requested = root.join(part);
        let metadata = io(fs::symlink_metadata(&requested))?;
        if !metadata.is_dir() {
            return Err(format!(
                "Selection is not a real directory at {requested:?}"
            ));
        }
        root = literal_entry(&requested, &metadata)?;
        safe_path(Path::new(root.file_name().ok_or("Missing directory name")?))?;
    }
    Ok(root)
}

fn copy_candidate_rules(source: &Path, candidate: &Path, parent: &Path) -> Result<()> {
    for name in [".gitignore", ".ignore"] {
        let path = parent.join(name);
        match fs::symlink_metadata(source.join(&path)) {
            Ok(metadata) if metadata.is_dir() => continue,
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.to_string()),
        }
        let rule = rules::resolve(&path, |path| {
            let file = source.join(path);
            let metadata = io(fs::symlink_metadata(&file))?;
            let file = literal_entry(&file, &metadata)?;
            safe_path(Path::new(
                file.file_name().ok_or("Missing literal rule target name")?,
            ))?;
            Ok(if metadata.is_dir() {
                rules::Entry::Directory
            } else if metadata.is_symlink() {
                rules::Entry::Link(io(fs::read_link(file))?)
            } else if metadata.is_file() {
                rules::Entry::File(file)
            } else {
                rules::Entry::Unsupported
            })
        })?;
        create_snapshot_file(candidate, &path, &io(fs::read(rule))?)?;
    }
    Ok(())
}

fn candidate_inventory(
    source: &Path,
    candidate: &Path,
    frontier: &[PathBuf],
    inventory: &mut BTreeSet<PathBuf>,
) -> Result<()> {
    for parent in frontier {
        copy_candidate_rules(source, candidate, parent)?;
        for entry in io(fs::read_dir(source.join(parent)))? {
            let name = io(entry)?.file_name();
            if name != ".git" {
                let path = parent.join(name);
                safe_path(&path)?;
                inventory.insert(path);
            }
        }
    }

    Ok(())
}

fn nested_repository(root: &Path, path: &Path) -> Result<bool> {
    let marker = root.join(path).join(".git");
    if literal_lookup(&marker)?.as_deref() != Some(&marker) {
        return Ok(false);
    }
    // Git creates HEAD even before the first commit. A stray .git directory
    // still needs the metadata check when a rule makes it visible.
    if io(fs::symlink_metadata(&marker))?.is_dir()
        && let Err(error) = fs::symlink_metadata(marker.join("HEAD"))
        && error.kind() == std::io::ErrorKind::NotFound
    {
        check_metadata_rules(root, &marker)?;
    }
    Ok(true)
}

fn metadata_rule(root: &Path, dir: &Path, name: &str) -> Option<ignore::gitignore::Gitignore> {
    let mut path = dir.join(name);
    // The walk can prune this directory before copy_candidate_rules checks the link.
    if fs::symlink_metadata(&path).ok()?.is_symlink() {
        if fs::read_link(&path).ok()?.is_absolute() {
            return None;
        }
        path = path.canonicalize().ok()?;
        safe_path(path.strip_prefix(root).ok()?).ok()?;
    }
    if !path.is_file() {
        return None;
    }
    let mut rules = ignore::gitignore::GitignoreBuilder::new(dir);
    rules.add(path);
    rules.build().ok()
}

fn check_metadata_rules(root: &Path, marker: &Path) -> Result<()> {
    for name in [".ignore", ".gitignore"] {
        for dir in marker.ancestors().skip(1) {
            if !dir.starts_with(root) {
                break;
            }
            let Some(rules) = metadata_rule(root, dir, name) else {
                continue;
            };
            match rules.matched(marker, true) {
                ignore::Match::Whitelist(_) => {
                    return Err(format!("Unsafe snapshot path {marker:?}"));
                }
                ignore::Match::Ignore(_) => return Ok(()),
                ignore::Match::None => {}
            }
        }
    }
    Ok(())
}

// The walker revisits earlier levels. Prune the literal directory on every later pass.
fn exclude_repository(
    overrides: &mut ignore::overrides::OverrideBuilder,
    path: &Path,
) -> Result<()> {
    let mut pattern = String::from("!/");
    for ch in relative_name(path)?.chars() {
        if matches!(ch, '\\' | '*' | '?' | '[' | ']' | '{' | '}') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('/');
    overrides.add(&pattern).map_err(walk_error)?;
    Ok(())
}

fn walk_error(error: ignore::Error) -> String {
    error.to_string()
}

fn is_tab(byte: &u8) -> bool {
    *byte == b'\t'
}

fn gitlinks(repo: &Path, selection: &Path) -> Result<BTreeSet<PathBuf>> {
    let index = checked(git(repo).args(["ls-files", "--stage", "-z"]))?;
    let mut links = BTreeSet::new();
    for record in records(&index)? {
        if !record.starts_with(b"160000 ") {
            continue;
        }
        let raw = record
            .splitn(2, is_tab)
            .nth(1)
            .ok_or("Invalid Git index record")?;
        let path = tree_path(raw)?;
        if selection.starts_with(path) {
            return Err(format!("Selection is inside submodule {path:?}"));
        }
        if let Ok(relative) = path.strip_prefix(selection) {
            links.insert(relative.to_owned());
        }
    }
    Ok(links)
}

pub(crate) struct RepositoryWalk<'a> {
    root: &'a Path,
    gitlinks: BTreeSet<PathBuf>,
    overrides: ignore::overrides::OverrideBuilder,
}

impl<'a> RepositoryWalk<'a> {
    fn new(root: &'a Path, gitlinks: BTreeSet<PathBuf>) -> Self {
        Self {
            root,
            gitlinks,
            overrides: ignore::overrides::OverrideBuilder::new(root),
        }
    }

    pub(crate) fn for_project(root: &'a Path) -> Result<Self> {
        let links = if io(root.join(".git").try_exists())? {
            gitlinks(root, Path::new(""))?
        } else {
            BTreeSet::new()
        };
        Ok(Self::new(root, links))
    }

    pub(crate) fn level(&self, depth: usize) -> Result<ignore::Walk> {
        let exclusions = self.overrides.build().map_err(walk_error)?;
        Ok(discovery_walker(self.root)
            .overrides(exclusions)
            .max_depth(Some(depth))
            .build())
    }

    pub(crate) fn descend(&mut self, path: &Path) -> Result<bool> {
        // We prune nested repositories before reaching their .git directory.
        // At the walk root an allowlist can expose .git itself on every pass.
        if path == Path::new(".git") && fs::symlink_metadata(self.root.join(".git/HEAD")).is_ok() {
            self.overrides.add("!/.git/").map_err(walk_error)?;
            return Ok(false);
        }
        safe_path(path)?;
        if self.gitlinks.contains(path) || nested_repository(self.root, path)? {
            exclude_repository(&mut self.overrides, path)?;
            return Ok(false);
        }
        Ok(true)
    }
}

fn candidate_files(
    mut walk: RepositoryWalk<'_>,
    candidate: &Path,
) -> Result<(BTreeSet<PathBuf>, Vec<PathBuf>)> {
    let source = walk.root;
    let mut inventory = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut frontier = vec![PathBuf::new()];
    let mut depth = 1;
    while !frontier.is_empty() {
        candidate_inventory(source, candidate, &frontier, &mut inventory)?;
        frontier = Vec::new();
        for entry in walk.level(depth)? {
            let entry = entry.map_err(|error| error.to_string())?;
            if entry.depth() != depth {
                continue;
            }
            let path = entry
                .path()
                .strip_prefix(source)
                .map_err(|error| error.to_string())?;
            let Some(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if walk.descend(path)? {
                    frontier.push(path.to_owned());
                }
            } else if kind.is_file() && engine::supported(path) {
                safe_path(path)?;
                paths.insert(path.to_owned());
            }
        }
        for path in &frontier {
            fs::create_dir(candidate.join(path))
                .map_err(|error| snapshot_create_error(path, error))?;
            inventory.remove(path);
        }
        depth += 1;
    }

    for path in &paths {
        create_snapshot_file(candidate, path, &io(fs::read(source.join(path)))?)?;
    }
    let excluded = inventory.difference(&paths).cloned().collect();
    Ok((paths, excluded))
}

fn parse_range(field: &str, prefix: char) -> Result<LineChange> {
    let field = field.strip_prefix(prefix).ok_or("Invalid Git hunk side")?;
    let (start, count) = field.split_once(',').unwrap_or((field, "1"));
    let start = start.parse::<usize>().map_err(|error| error.to_string())?;
    let count = count.parse::<usize>().map_err(|error| error.to_string())?;
    Ok(LineChange {
        start: start
            .checked_add(usize::from(count == 0))
            .ok_or("Git hunk start overflow")?,
        count,
    })
}

fn hunks(scratch: &Path, old: &[u8], new: &[u8]) -> Result<Vec<ChangedHunk>> {
    if old == new {
        return Ok(Vec::new());
    }
    io(fs::write(scratch.join("old"), old))?;
    io(fs::write(scratch.join("new"), new))?;
    let output = io(git(scratch)
        .env(
            "GIT_CEILING_DIRECTORIES",
            scratch.parent().ok_or("Missing diff directory parent")?,
        )
        .args([
            "-c",
            "core.attributesFile=/dev/null",
            "diff",
            "--no-index",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-renames",
            "--text",
            "--unified=0",
            "--inter-hunk-context=0",
            "--",
            "old",
            "new",
        ])
        .output())?;
    if output.status.code() != Some(1) || !output.stderr.is_empty() {
        return Err(failed(output));
    }
    let mut changes = Vec::new();
    for line in output.stdout.split(|&byte| byte == b'\n') {
        if line.starts_with(b"@@ ") {
            let mut fields = line.split(|&byte| byte == b' ');
            fields.next();
            let old = parse_range(
                utf8(fields.next().ok_or("Missing old Git hunk range")?)?,
                '-',
            )?;
            let new = parse_range(
                utf8(fields.next().ok_or("Missing new Git hunk range")?)?,
                '+',
            )?;
            if fields.next() != Some(b"@@".as_slice()) {
                return Err("Invalid Git hunk header".into());
            }
            changes.push(ChangedHunk { old, new });
        }
    }
    if changes.is_empty() {
        return Err("Git returned no hunks for different file bytes".into());
    }
    Ok(changes)
}

fn digest_index(
    root: &Path,
    paths: &BTreeSet<PathBuf>,
) -> Result<BTreeMap<[u8; 32], Vec<PathBuf>>> {
    let mut index = BTreeMap::<_, Vec<_>>::new();
    for path in paths {
        let digest = blake3::hash(&io(fs::read(root.join(path)))?);
        index
            .entry(*digest.as_bytes())
            .or_default()
            .push(path.clone());
    }
    Ok(index)
}

fn edits(
    base: &Path,
    candidate: &Path,
    old: &BTreeSet<PathBuf>,
    new: &BTreeSet<PathBuf>,
    scratch: &Path,
) -> Result<Vec<Edit>> {
    let mut removed: BTreeSet<_> = old.difference(new).cloned().collect();
    let mut added: BTreeSet<_> = new.difference(old).cloned().collect();
    let old_content = digest_index(base, &removed)?;
    let new_content = digest_index(candidate, &added)?;
    let mut pairs = Vec::new();
    for (hash, old_paths) in old_content {
        if let [old_path] = old_paths.as_slice()
            && let Some([new_path]) = new_content.get(&hash).map(Vec::as_slice)
            && io(fs::read(base.join(old_path)))? == io(fs::read(candidate.join(new_path)))?
        {
            removed.remove(old_path);
            added.remove(new_path);
            pairs.push((Some(old_path.clone()), Some(new_path.clone())));
        }
    }
    pairs.extend(
        old.intersection(new)
            .map(|path| (Some(path.clone()), Some(path.clone()))),
    );
    pairs.extend(removed.into_iter().map(|path| (Some(path), None)));
    pairs.extend(added.into_iter().map(|path| (None, Some(path))));
    pairs.sort();

    let mut edits = Vec::new();
    for (old, new) in pairs {
        let old_bytes = old
            .as_ref()
            .map(|path| fs::read(base.join(path)))
            .transpose();
        let new_bytes = new
            .as_ref()
            .map(|path| fs::read(candidate.join(path)))
            .transpose();
        let old_bytes = io(old_bytes)?.unwrap_or_default();
        let new_bytes = io(new_bytes)?.unwrap_or_default();
        if old == new && old_bytes == new_bytes {
            continue;
        }
        edits.push(Edit {
            old: old.as_deref().map(relative_name).transpose()?,
            new: new.as_deref().map(relative_name).transpose()?,
            hunks: hunks(scratch, &old_bytes, &new_bytes)?,
        });
    }
    Ok(edits)
}

fn count_commits(repo: &Path, window: &[String], path: &str) -> Result<usize> {
    let tip = window.first().ok_or("No history window")?;
    let mut args = vec![
        "--literal-pathspecs".to_owned(),
        "rev-list".into(),
        "--first-parent".into(),
        "--count".into(),
        tip.clone(),
    ];
    if let (true, Some(oldest)) = (window.len() == CHURN_WINDOW, window.last()) {
        let parent = format!("{oldest}^1");
        let has_parent = git(repo)
            .args([
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                &parent,
            ])
            .output()
            .is_ok_and(|output| output.status.success());
        if has_parent {
            args.extend(["--not".into(), parent]);
        }
    }
    args.extend(["--".into(), path.to_owned()]);
    let output = checked(git(repo).args(&args))?;
    utf8(&output)?
        .trim()
        .parse()
        .map_err(|error: std::num::ParseIntError| error.to_string())
}

/// Ranking input only. Nothing here reaches a verdict, so a failure becomes a diagnostic.
/// Git writes `/` on every system, but reports use the system's separator.
fn report_path(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

fn read_churn(repo: &Path, base_sha: &str, selection: &Path, edits: &[Edit]) -> Churn {
    let window = checked(git(repo).args([
        "rev-list",
        "--first-parent",
        &format!("--max-count={CHURN_WINDOW}"),
        base_sha,
    ]))
    .and_then(|out| utf8(&out).map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>()));
    let shallow = checked(git(repo).args(["rev-parse", "--is-shallow-repository"]))
        .is_ok_and(|out| out == b"true\n");
    let mut churn = Churn::from_window(base_sha, &window, shallow);
    let window = window.ok();
    for edit in edits {
        let Some(path) = edit.new.as_ref().or(edit.old.as_ref()) else {
            continue;
        };
        let commits = match (&edit.old, &window) {
            (None, _) => Some(0),
            (Some(old), Some(window)) => {
                let full = selection.join(old);
                match relative_name(&full).and_then(|name| count_commits(repo, window, &name)) {
                    Ok(n) => Some(n),
                    Err(error) => {
                        churn
                            .diagnostics
                            .push(format!("History for {}. {error}", report_path(old)));
                        None
                    }
                }
            }
            (Some(old), None) => {
                churn
                    .diagnostics
                    .push(format!("History for {} is unavailable.", report_path(old)));
                None
            }
        };
        churn.files.push(FileChurn {
            path: report_path(path),
            base_path: edit.old.as_deref().map(report_path),
            commits,
        });
    }
    churn
}

fn candidate_id(candidate: &Path, paths: &BTreeSet<PathBuf>) -> Result<String> {
    let mut digest = blake3::Hasher::new();
    for path in paths {
        let name = relative_name(path)?;
        digest.update(&(name.len() as u64).to_le_bytes());
        digest.update(name.as_bytes());
        digest.update(blake3::hash(&io(fs::read(candidate.join(path)))?).as_bytes());
    }
    Ok(format!("working:{}", digest.finalize()))
}

fn git_directory(dir: &Path, option: &str) -> Result<PathBuf> {
    // Each path can contain newlines. Remove only Git's final line feed.
    let output = checked(git(dir).args(["rev-parse", option]))?;
    let raw = output
        .strip_suffix(b"\n")
        .ok_or("Missing Git path terminator")?;
    Ok(os_path(raw)?.to_owned())
}

fn working_tree(repo: &Path) -> Result<(PathBuf, PathBuf)> {
    let repo = io(repo.canonicalize())?;
    let root = io(git_directory(&repo, "--show-toplevel")?.canonicalize())?;
    let prefix = git_directory(&repo, "--show-prefix")?;
    if !prefix.as_os_str().is_empty() {
        safe_path(&prefix)?;
    }
    if io(root.join(&prefix).canonicalize())? != repo {
        return Err("Git prefix does not match the requested directory".into());
    }
    Ok((root, prefix))
}

fn selected_directory(repo: &Path, selection: &Path) -> Result<(PathBuf, PathBuf)> {
    let (repo, mut prefix) = working_tree(repo)?;
    if selection != Path::new(".") && !selection.as_os_str().is_empty() {
        safe_path(selection)?;
        prefix.push(selection);
    }
    let source = directory(&repo, &prefix)?;
    Ok((repo, source))
}

/// Reads a commit and the current working bytes under a directory relative to `repo`.
/// `repo` can be any directory in the working tree.
/// The returned paths remain available for the lifetime of the snapshots.
pub fn read_snapshots(repo: &Path, reference: Option<&str>, selection: &Path) -> Result<Snapshots> {
    let (repo, source) = selected_directory(repo, selection)?;
    let oid = resolve_object(&repo, reference.unwrap_or("HEAD"))?;
    let base_sha = resolve_object(&repo, &format!("{oid}^{{commit}}"))?;

    let temp_parent = io(std::env::temp_dir().canonicalize())?;
    if temp_parent.starts_with(&repo) {
        return Err("Temporary storage is inside the working tree".into());
    }
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let storage = io(builder.tempdir_in(temp_parent))?;
    let base = storage.path().join("base");
    let candidate = storage.path().join("candidate");
    let scratch = storage.path().join("diff");
    for path in [&base, &candidate, &scratch] {
        io(fs::create_dir(path))?;
    }
    let selection = source
        .strip_prefix(&repo)
        .map_err(|error| error.to_string())?;
    let walk = RepositoryWalk::new(&source, gitlinks(&repo, selection)?);
    let base_inventory = base_files(&repo, &base_sha, selection, &source, &base)?;
    let old = discover_paths(&base)?;
    let base_exclusions = base_inventory.difference(&old).cloned().collect();
    let (new, candidate_exclusions) = candidate_files(walk, &candidate)?;
    if discover_paths(&candidate)? != new {
        return Err("Candidate snapshot discovery differs from native discovery".into());
    }

    let candidate_id = candidate_id(&candidate, &new)?;
    let edits = edits(&base, &candidate, &old, &new, &scratch)?;
    let churn = read_churn(&repo, &base_sha, selection, &edits);

    Ok(Snapshots {
        _storage: storage,
        source,
        base,
        candidate,
        base_sha,
        candidate_id,
        base_exclusions,
        candidate_exclusions,
        edits,
        churn,
    })
}
