mod go;
use crate::FileReport;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Default)]
struct Count {
    hit: u64,
    total: u64,
}

type Lines = BTreeMap<usize, Count>;

#[derive(serde::Deserialize)]
struct IstanbulFile {
    path: Option<PathBuf>,
    #[serde(rename = "statementMap")]
    statements: BTreeMap<String, Statement>,
    s: BTreeMap<String, u64>,
}

#[derive(serde::Deserialize)]
struct Statement {
    start: Location,
}

#[derive(serde::Deserialize)]
struct Location {
    line: usize,
}

#[derive(serde::Deserialize)]
struct PythonFile {
    executed_lines: Vec<usize>,
    missing_lines: Vec<usize>,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum JsonReport {
    Python {
        files: BTreeMap<PathBuf, PythonFile>,
    },
    Istanbul(BTreeMap<String, IstanbulFile>),
}

#[derive(Default)]
struct Coverage {
    records: BTreeMap<PathBuf, Lines>,
    statements: bool,
}

fn parse_line(entry: &str) -> Option<(usize, u64)> {
    let mut fields = entry.split(',');
    let n = fields.next()?.parse().ok()?;
    let hits = fields.next()?.parse().ok()?;
    (n > 0).then_some((n, hits))
}

impl Coverage {
    pub fn read(path: &Path, files: &[PathBuf]) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let text = text.trim_start();
        let go_profile = text.starts_with("mode:");
        let data = if go_profile {
            go::parse(text)?
        } else if text.starts_with('{') {
            match serde_json::from_str(text).map_err(|e| format!("Invalid coverage JSON: {e}"))? {
                JsonReport::Python { files } => Self::python(files)?,
                JsonReport::Istanbul(map) => Self::istanbul(map)?,
            }
        } else {
            Self::lcov(text)?
        };
        if data.records.values().all(Lines::is_empty) {
            return Err("Coverage report has no line or statement records".into());
        }
        data.resolve(files, go_profile)
    }

    fn python(files: BTreeMap<PathBuf, PythonFile>) -> Result<Self, String> {
        let mut data = Self::default();
        for (file, records) in files {
            if file.as_os_str().is_empty() {
                return Err("Empty coverage.py file name".into());
            }
            let lines = data.records.entry(file.clone()).or_default();
            for (hit, numbers) in [(1, records.executed_lines), (0, records.missing_lines)] {
                for n in numbers {
                    if n == 0 || lines.insert(n, Count { hit, total: 1 }).is_some() {
                        return Err(format!(
                            "Invalid coverage.py line {n} in {}",
                            file.display()
                        ));
                    }
                }
            }
        }
        Ok(data)
    }

    fn istanbul(map: BTreeMap<String, IstanbulFile>) -> Result<Self, String> {
        let mut data = Self {
            statements: true,
            ..Default::default()
        };
        for (key, file) in map {
            let path = file.path.unwrap_or_else(|| PathBuf::from(key));
            if path.as_os_str().is_empty() || file.statements.keys().ne(file.s.keys()) {
                return Err(format!("Invalid Istanbul records for {}", path.display()));
            }
            let mut lines = Lines::new();
            for (id, statement) in file.statements {
                let n = statement.start.line;
                if n == 0 {
                    return Err(format!("Invalid statement location in {}", path.display()));
                }
                let count = lines.entry(n).or_default();
                count.total += 1;
                count.hit += u64::from(file.s[&id] > 0);
            }
            if data.records.insert(path, lines).is_some() {
                return Err("Duplicate Istanbul file path".into());
            }
        }
        Ok(data)
    }

    fn lcov(text: &str) -> Result<Self, String> {
        let mut data = Self::default();
        let mut current = None;
        for (i, line) in text.lines().enumerate() {
            let bad = || format!("Invalid LCOV at line {}", i + 1);
            if let Some(name) = line.strip_prefix("SF:") {
                if name.is_empty() {
                    return Err(bad());
                }
                current = Some(data.records.entry(PathBuf::from(name)).or_default());
            } else if let Some(entry) = line.strip_prefix("DA:") {
                let (number, hits) = parse_line(entry).ok_or_else(bad)?;
                let count = current
                    .as_deref_mut()
                    .ok_or_else(bad)?
                    .entry(number)
                    .or_default();
                count.hit |= u64::from(hits > 0);
                count.total = 1;
            } else if line == "end_of_record" {
                current = None;
            }
        }
        Ok(data)
    }

    fn resolve(self, files: &[PathBuf], go_profile: bool) -> Result<Self, String> {
        let mut lookup: BTreeMap<PathBuf, Option<&PathBuf>> = BTreeMap::new();
        for file in files {
            let full = file.canonicalize().map_err(|e| e.to_string())?;
            let mut register = |name| {
                lookup
                    .entry(name)
                    .and_modify(|v| {
                        if *v != Some(file) {
                            *v = None;
                        }
                    })
                    .or_insert(Some(file));
            };
            if go_profile
                && full.extension().is_some_and(|ext| ext == "go")
                && let Some(alias) = go::module_path(&full)
            {
                register(alias);
            }
            let mut suffix = full.components();
            while !suffix.as_path().as_os_str().is_empty() {
                register(suffix.as_path().to_path_buf());
                suffix.next();
            }
        }
        let mut result = Self {
            statements: self.statements,
            ..Default::default()
        };
        for (key, lines) in self.records {
            let normalized = if key.is_absolute() {
                key.canonicalize().unwrap_or(key)
            } else {
                key.strip_prefix(".").unwrap_or(&key).to_path_buf()
            };
            let Some(entry) = lookup.get(&normalized) else {
                continue;
            };
            let file =
                entry.ok_or_else(|| format!("Ambiguous coverage path {}", normalized.display()))?;
            if result.records.insert(file.clone(), lines).is_some() {
                return Err(format!("Multiple coverage paths for {}", file.display()));
            }
        }
        Ok(result)
    }
}

struct FileCoverage<'a> {
    input: &'a Path,
    statements: bool,
    lines: Lines,
}

#[derive(Default)]
pub struct Reports<'a> {
    files: BTreeMap<PathBuf, FileCoverage<'a>>,
    unmatched: BTreeSet<&'a Path>,
}

impl<'a> Reports<'a> {
    pub fn read(inputs: &'a [PathBuf], paths: &[PathBuf]) -> Result<Self, String> {
        let mut reports = Self::default();
        for input in inputs {
            let data = Coverage::read(input, paths)?;
            reports.unmatched.insert(input);
            for (file, lines) in data.records {
                let record = FileCoverage {
                    input,
                    statements: data.statements,
                    lines,
                };
                if reports.files.insert(file.clone(), record).is_some() {
                    return Err(format!("Multiple coverage reports for {}", file.display()));
                }
            }
        }
        Ok(reports)
    }

    pub fn errors(self) -> impl Iterator<Item = String> {
        self.unmatched.into_iter().map(|input| {
            format!(
                "{}: No coverage records matched the measured functions",
                input.display()
            )
        })
    }

    pub fn apply(&mut self, path: &Path, file: &mut FileReport) -> Result<(), String> {
        let Some(record) = self.files.get(path) else {
            return Ok(());
        };
        let lines = &record.lines;
        if lines
            .last_key_value()
            .is_some_and(|(line, _)| *line > file.lines)
        {
            return Err("Coverage mentions a line beyond the end of the source file".into());
        }
        for f in &mut file.functions {
            let mut total = 0;
            let mut hit = 0;
            for (_, covered) in lines.range(f.line..=f.end) {
                hit += covered.hit;
                total += covered.total;
            }
            if total > 0 {
                self.unmatched.remove(record.input);
                let ratio = hit as f64 / total as f64;
                let cc = f.cyclomatic as f64;
                if record.statements {
                    f.statement_coverage = Some(100.0 * ratio);
                } else {
                    f.line_coverage = Some(100.0 * ratio);
                }
                f.crap = Some(cc * cc * (1.0 - ratio).powi(3) + cc);
            }
        }
        Ok(())
    }
}
