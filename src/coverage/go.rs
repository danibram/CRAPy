//! Purpose: Parse Go coverprofiles and resolve import paths through go.mod.
//! Invariants: Each block contributes its statement count once at its starting line.
//! Verify: cargo test --locked --test cli go_coverage

use super::Coverage;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

type Position = (usize, usize);

fn position(text: &str) -> Option<Position> {
    let (line, column) = text.split_once('.')?;
    let point = (line.parse().ok()?, column.parse().ok()?);
    (point.0 > 0 && point.1 > 0).then_some(point)
}

struct Block<'a> {
    file: &'a str,
    start: Position,
    end: Position,
    statements: u32,
    hit: bool,
}

fn block(line: &str) -> Option<Block<'_>> {
    let (rest, count) = line.rsplit_once(' ')?;
    let (rest, statements) = rest.rsplit_once(' ')?;
    let (file, range) = rest.rsplit_once(':')?;
    let (start, end) = range.split_once(',')?;
    let start = position(start)?;
    let end = position(end)?;
    if !file.ends_with(".go") || end < start {
        return None;
    }
    Some(Block {
        file,
        start,
        end,
        statements: statements.parse().ok()?,
        hit: count.parse::<u64>().ok()? > 0,
    })
}

pub(super) fn parse(text: &str) -> Result<Coverage, String> {
    let mut lines = text.lines();
    if !matches!(
        lines.next(),
        Some("mode: set" | "mode: count" | "mode: atomic")
    ) {
        return Err("Invalid Go coverage mode".into());
    }
    let mut blocks = BTreeMap::new();
    for (i, line) in lines.enumerate() {
        let b = block(line).ok_or_else(|| format!("Invalid Go coverage at line {}", i + 2))?;
        let (size, hit) = blocks
            .entry((b.file, b.start, b.end))
            .or_insert((b.statements, false));
        if *size != b.statements {
            return Err(format!("Conflicting statement counts at line {}", i + 2));
        }
        *hit |= b.hit;
    }
    let mut data = Coverage {
        statements: true,
        ..Default::default()
    };
    for ((file, start, end), (size, hit)) in blocks {
        let lines = data.records.entry(file.into()).or_default();
        lines.entry(end.0).or_default();
        let count = lines.entry(start.0).or_default();
        count.total += u64::from(size);
        if hit {
            count.hit += u64::from(size);
        }
    }
    Ok(data)
}

fn manifest_path(file: &Path, root: Option<&Path>) -> Option<PathBuf> {
    for directory in file.parent()?.ancestors() {
        if root.is_some_and(|root| !directory.starts_with(root)) {
            break;
        }
        let manifest = directory.join("go.mod");
        if !manifest.is_file() {
            continue;
        }
        if let Some(root) = root
            && !manifest.canonicalize().ok()?.starts_with(root)
        {
            return None;
        }
        return Some(manifest);
    }
    None
}

pub(super) fn module_path(file: &Path, root: Option<&Path>) -> Option<PathBuf> {
    let manifest = manifest_path(file, root)?;
    let text = std::fs::read_to_string(&manifest).ok()?;
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        if fields.next() == Some("module") {
            let module = fields.next()?.trim_matches('"');
            return Some(Path::new(module).join(file.strip_prefix(manifest.parent()?).ok()?));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::module_path;
    use std::{fs, path::PathBuf};

    #[test]
    fn module_lookup_respects_the_server_root() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().canonicalize().unwrap();
        let root = parent.join("server");
        fs::create_dir(&root).unwrap();
        let file = root.join("pkg/deleted.go");
        let manifest = parent.join("go.mod");
        fs::write(&manifest, "module example.com/outer\n").unwrap();
        assert_eq!(module_path(&file, Some(&root)), None);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&manifest, root.join("go.mod")).unwrap();
            assert_eq!(module_path(&file, Some(&root)), None);
            fs::remove_file(root.join("go.mod")).unwrap();
        }
        fs::write(root.join("go.mod"), "module example.com/inner\n").unwrap();
        assert_eq!(
            module_path(&file, Some(&root)),
            Some(PathBuf::from("example.com/inner/pkg/deleted.go"))
        );
    }
}
