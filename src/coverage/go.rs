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

pub(super) fn module_path(file: &Path) -> Option<PathBuf> {
    for directory in file.parent()?.ancestors() {
        let manifest = directory.join("go.mod");
        if !manifest.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(manifest).ok()?;
        for line in text.lines() {
            let mut fields = line.split_whitespace();
            if fields.next() == Some("module") {
                let module = fields.next()?.trim_matches('"');
                return Some(Path::new(module).join(file.strip_prefix(directory).ok()?));
            }
        }
        break;
    }
    None
}
