//! Purpose: Measure source files and apply the scan policy.
//! Invariants: Each report records the warning limits used to evaluate its functions.
//! Verify: cargo test --locked --test defaults --test cli

mod cohesion;
mod compare;
pub use compare::{
    ChangeReport, ChangeStatus, ComparisonError, MetricChange, PathEdit, Scan, compare_changes,
};
pub use compare::{ChangedHunk, LineChange, TouchedFunctions, touched_functions};
pub use compare::{
    ComparisonSide, FunctionComparison, MissingMeasurement, RuleWorsening, compare_function,
};
pub use compare::{FunctionLocation, FunctionMatch, match_functions};
mod coverage;
mod dimensions;
pub use dimensions::Dimension;
mod engine;
mod experimental;
pub use experimental::Experimental;
pub mod git;
mod graph;
mod health;
pub mod hints;
pub use health::{Bound, Measurement};
mod scan;
mod scoring;
mod syntax;
pub use scoring::{Contribution, Estimate, HealthModel};

use big_code_analysis::FuncSpace;
use coverage::Reports as CoverageReports;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LengthWarning {
    pub code_lines: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_cyclomatic: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_cognitive: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_nesting: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub cyclomatic: Option<usize>,
    pub cognitive: usize,
    pub parameters: Option<usize>,
    pub code_lines: usize,
    pub code_lines_min_cognitive: usize,
    pub nesting: usize,
    pub max_boolean_operators: Option<usize>,
    pub identical_branches: usize,
    pub exits: Option<usize>,
    pub fan_out: Option<usize>,
    pub min_maintainability: Option<u32>,
    pub max_crap: Option<u32>,
    pub max_halstead_volume: Option<u32>,
    pub max_halstead_difficulty: Option<u32>,
    pub clone_min_tokens: usize,
    pub review_clones: bool,
    pub review_cycles: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hints: bool,
    /// An explicit table replaces all built-in warning limits, even when empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warn: Option<BTreeMap<String, usize>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub length_warnings: BTreeMap<String, LengthWarning>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            cyclomatic: None,
            cognitive: 20,
            parameters: None,
            code_lines: 80,
            code_lines_min_cognitive: 6,
            nesting: 4,
            max_boolean_operators: None,
            identical_branches: 0,
            exits: None,
            fan_out: None,
            min_maintainability: None,
            max_crap: None,
            max_halstead_volume: None,
            max_halstead_difficulty: None,
            clone_min_tokens: 40,
            review_clones: false,
            review_cycles: false,
            hints: false,
            warn: None,
            length_warnings: BTreeMap::new(),
        }
    }
}

impl Policy {
    const STRICT_CYCLOMATIC: usize = 10;
    const STRICT_COGNITIVE: usize = 15;
    const STRICT_PARAMETERS: usize = 5;
    const STRICT_BOOLEAN_OPERATORS: usize = 3;

    /// Review all seven structural metrics at their original limits.
    pub fn strict() -> Self {
        Self {
            cyclomatic: Some(Self::STRICT_CYCLOMATIC),
            cognitive: Self::STRICT_COGNITIVE,
            parameters: Some(Self::STRICT_PARAMETERS),
            code_lines: 60,
            code_lines_min_cognitive: 0,
            max_boolean_operators: Some(Self::STRICT_BOOLEAN_OPERATORS),
            ..Self::default()
        }
    }

    fn applies(&self, metric: &str, f: &Function) -> bool {
        metric != "code_lines" || f.cognitive >= self.code_lines_min_cognitive
    }

    fn with_warnings(mut self) -> Self {
        if self.warn.is_some() {
            return self;
        }
        let mut warnings = BTreeMap::new();
        for (metric, warning, review) in [
            ("cyclomatic", Self::STRICT_CYCLOMATIC, self.cyclomatic),
            ("cognitive", Self::STRICT_COGNITIVE, Some(self.cognitive)),
            ("parameters", Self::STRICT_PARAMETERS, self.parameters),
            (
                "max_boolean_operators",
                Self::STRICT_BOOLEAN_OPERATORS,
                self.max_boolean_operators,
            ),
        ] {
            if matches!(review, Some(limit) if warning >= limit) {
                continue;
            }
            warnings.insert(metric.to_owned(), warning);
        }
        self.warn = Some(warnings);
        self
    }

    fn validate(&self) -> Result<(), String> {
        if self.review_clones || self.review_cycles {
            return Err("Project-wide clone and cycle checks are advisory. Remove review_clones and review_cycles from the policy.".into());
        }
        if self.clone_min_tokens == 0 || self.min_maintainability.is_some_and(|v| v > 100) {
            return Err(
                "clone_min_tokens must be positive and min_maintainability cannot exceed 100"
                    .into(),
            );
        }
        health::validate_warnings(self)
    }
}

// Each function and its rows keep the same allocation alive, even across vector moves.
#[derive(Clone, Debug, Default)]
struct FunctionId(Arc<()>);

impl PartialEq for FunctionId {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Default, Debug, Serialize)]
#[non_exhaustive]
pub struct Function {
    #[serde(skip)]
    id: FunctionId,
    pub verdict: &'static str,
    #[serde(serialize_with = "serialize_health")]
    pub structural_health: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub health_points_lost: Vec<Contribution>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub health_dimensions: Vec<Dimension>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applied_health_model: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub estimates: Vec<Estimate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experimental: Option<Experimental>,
    pub smells: Vec<&'static str>,
    pub identical_branches: usize,
    pub identical_branch_lines: Vec<usize>,
    pub max_boolean_line: Option<usize>,
    pub name: String,
    pub line: usize,
    pub end: usize,
    pub cyclomatic: usize,
    pub cyclomatic_modified: usize,
    pub cognitive: usize,
    pub parameters: usize,
    pub exits: usize,
    pub max_boolean_operators: usize,
    pub code_lines: usize,
    pub nesting: usize,
    pub calls: usize,
    pub fan_out: usize,
    pub tokens: usize,
    pub maintainability: Option<f64>,
    pub halstead_volume: Option<f64>,
    pub halstead_effort: Option<f64>,
    pub halstead_difficulty: Option<f64>,
    pub line_coverage: Option<f64>,
    pub statement_coverage: Option<f64>,
    pub crap: Option<f64>,
    #[serde(skip)]
    fingerprint: Option<String>,
    #[serde(skip)]
    signature_fingerprint: Option<String>,
    #[serde(skip)]
    span_columns: Option<(usize, usize)>,
    #[serde(skip)]
    scope_evidence: ScopeEvidence,
    #[serde(skip)]
    ambiguous_owner: bool,
    #[serde(skip)]
    hint_index: Option<usize>,
    #[serde(skip)]
    findings: std::ops::Range<usize>,
    #[serde(skip)]
    warnings: std::ops::Range<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ScopeEvidence {
    parts: Vec<ScopePart>,
    complete: bool,
}

const METHOD_KIND: &str = "method_kind";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ScopePart {
    Function(String),
    Container(&'static str, String),
}

fn serialize_health<S: serde::Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    if value.fract() == 0.0 {
        serializer.serialize_u8(*value as u8)
    } else {
        serializer.serialize_f64(*value)
    }
}

impl Function {
    fn select_rows<'a>(&self, rows: &'a [Finding]) -> Vec<&'a Finding> {
        let mut selected = Vec::new();
        for row in rows {
            if row.owner == self.id {
                selected.push(row);
            }
        }
        selected
    }

    fn lexical_scope(&self) -> Option<&[ScopePart]> {
        self.scope_evidence
            .complete
            .then_some(&self.scope_evidence.parts)
    }

    pub fn body_fingerprint(&self) -> Option<&str> {
        self.fingerprint.as_deref()
    }

    fn evidence_line(&self, metric: &str) -> usize {
        match metric {
            "max_boolean_operators" => self.max_boolean_line,
            "identical_branches" => self.identical_branch_lines.first().copied(),
            _ => None,
        }
        .unwrap_or(self.line)
    }
}

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct FileReport {
    pub path: String,
    pub language: String,
    pub engine: &'static str,
    pub grammar_version: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub syntax_adaptations: Vec<&'static str>,
    pub lines: usize,
    pub imports: BTreeSet<String>,
    #[serde(skip)]
    exports: bool,
    pub cohesion: Vec<cohesion::Cohesion>,
    pub todo_comments: usize,
    pub functions: Vec<Function>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub estimates: Vec<Estimate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bca: Option<FuncSpace>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub objective_estimates: Vec<Estimate>,
}

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Finding {
    #[serde(skip)]
    owner: FunctionId,
    pub file: String,
    pub line: usize,
    pub function: String,
    pub metric: &'static str,
    pub value: f64,
    pub bound: &'static str,
    pub limit: f64,
}

#[derive(Default, Debug, Serialize)]
#[non_exhaustive]
pub struct Summary {
    pub languages: BTreeMap<String, usize>,
    pub files: usize,
    pub functions: usize,
    pub lines: usize,
    pub todo_comments: usize,
    pub functions_with_coverage: usize,
    pub duplicate_functions: Option<usize>,
    pub flagged_functions: usize,
    pub distributions: BTreeMap<&'static str, Distribution>,
}

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Distribution {
    pub measured: usize,
    pub mean: f64,
    pub p95: f64,
    pub min: f64,
    pub max: f64,
}

#[derive(Debug)]
struct ScanRoot {
    path: Option<PathBuf>,
    snapshot: bool,
}

#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Report {
    pub engine: &'static str,
    pub health_model: &'static str,
    pub version: &'static str,
    pub verdict: &'static str,
    pub policy: Policy,
    pub summary: Summary,
    pub findings: Vec<Finding>,
    pub warnings: Vec<Finding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hints: Option<Vec<hints::Hint>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clones: Vec<Vec<String>>,
    #[serde(skip_serializing_if = "graph::Modules::is_empty")]
    pub modules: graph::Modules,
    #[serde(skip)]
    scan_root: ScanRoot,
    pub errors: Vec<String>,
    pub files: Vec<FileReport>,
}

impl Report {
    fn index_hints(&mut self, scanned: engine::ScannedFile) -> FileReport {
        let mut file = scanned.file;
        if let Some(hints) = &mut self.hints {
            for hint in scanned.hints {
                file.functions[hint.function_index].hint_index = Some(hints.len());
                hints.push(hint);
            }
        }
        file
    }

    /// Returns this function's hint if it remains in the report.
    pub fn hint_for(&self, function: &Function) -> Option<&hints::Hint> {
        let hints = self.hints.as_ref()?;
        let original = function.hint_index?;
        for index in std::iter::once(original).chain(0..hints.len()) {
            if let Some(hint) = hints.get(index)
                && hint.owner == function.id
            {
                return Some(hint);
            }
        }
        None
    }

    // Callers can move rows between the two vectors. Check both ranges before
    // trusting either, including an empty range. Only the scan can create rows.
    fn indexed_rows(&self, function: &Function) -> Option<(&[Finding], &[Finding])> {
        let findings = self.findings.get(function.findings.clone())?;
        let warnings = self.warnings.get(function.warnings.clone())?;
        for row in findings.iter().chain(warnings) {
            if row.owner != function.id {
                return None;
            }
        }
        Some((findings, warnings))
    }

    /// Returns this function's findings in the current order of `self.findings`.
    pub fn findings_for(&self, function: &Function) -> Vec<&Finding> {
        match self.indexed_rows(function) {
            Some((rows, _)) => rows.iter().collect(),
            None => function.select_rows(&self.findings),
        }
    }

    /// Returns this function's warnings in the current order of `self.warnings`.
    pub fn warnings_for(&self, function: &Function) -> Vec<&Finding> {
        match self.indexed_rows(function) {
            Some((_, rows)) => rows.iter().collect(),
            None => function.select_rows(&self.warnings),
        }
    }

    /// Use the original project directory for orphan checks on a candidate snapshot.
    pub fn with_context_at(mut self, root: &Path) -> Self {
        self.scan_root.path = std::path::absolute(root).ok();
        self.with_context()
    }

    pub fn with_context(mut self) -> Self {
        self.modules = graph::analyze(&self.files, &self.scan_root);
        self.clones = clone_groups(&self.files, &self.policy);
        self.summary.duplicate_functions = Some(self.clones.iter().map(Vec::len).sum());
        self
    }

    pub fn exit_code(&self) -> u8 {
        match self.verdict {
            "continue" => 0,
            "review" => 1,
            _ => 2,
        }
    }
}

fn distribution(mut values: Vec<f64>) -> Option<Distribution> {
    values.sort_by(f64::total_cmp);
    let measured = values.len();
    let max = *values.last()?;
    Some(Distribution {
        measured,
        min: values[0],
        mean: values.iter().sum::<f64>() / measured as f64,
        p95: values[(measured * 95).div_ceil(100) - 1],
        max,
    })
}

fn summarize(files: &[FileReport]) -> Summary {
    let mut s = Summary {
        files: files.len(),
        ..Default::default()
    };
    for f in files {
        *s.languages.entry(f.language.clone()).or_default() += 1;
        s.lines += f.lines;
        s.todo_comments += f.todo_comments;
    }
    let functions = files.iter().flat_map(|f| &f.functions).collect::<Vec<_>>();
    s.functions = functions.len();
    s.functions_with_coverage = functions.iter().filter(|f| f.crap.is_some()).count();
    macro_rules! metric {
        ($name:ident, $get:expr) => {
            if let Some(stats) = distribution(functions.iter().filter_map($get).collect()) {
                s.distributions.insert(stringify!($name), stats);
            }
        };
    }
    macro_rules! counts {
        ($($name:ident),*) => { $(metric!($name,|f| Some(f.$name as f64));)* };
    }
    counts!(
        cyclomatic,
        cyclomatic_modified,
        cognitive,
        parameters,
        code_lines,
        nesting,
        max_boolean_operators,
        identical_branches,
        exits,
        calls,
        fan_out,
        tokens
    );
    metric!(structural_health, |f| Some(f.structural_health));
    metric!(maintainability, |f| f.maintainability);
    metric!(line_coverage, |f| f.line_coverage);
    metric!(statement_coverage, |f| f.statement_coverage);
    metric!(halstead_volume, |f| f.halstead_volume);
    metric!(halstead_effort, |f| f.halstead_effort);
    metric!(halstead_difficulty, |f| f.halstead_difficulty);
    metric!(crap, |f| f.crap);
    s
}

fn clone_groups(files: &[FileReport], p: &Policy) -> Vec<Vec<String>> {
    let mut clones = BTreeMap::<_, Vec<_>>::new();
    for file in files {
        for f in &file.functions {
            let at = format!("{}:{} {}", file.path, f.line, f.name);
            if f.tokens >= p.clone_min_tokens
                && let Some(hash) = &f.fingerprint
            {
                clones.entry((&file.language, hash)).or_default().push(at);
            }
        }
    }
    clones.into_values().filter(|v| v.len() > 1).collect()
}

fn evaluate(report: &mut Report, model: HealthModel) {
    let mut flagged = 0;
    for file in &mut report.files {
        health::score_file(file, &report.policy, model);
        let length = report
            .policy
            .length_warnings
            .get(match file.language.as_str() {
                "tsx" => "typescript",
                language => language,
            });
        for f in &mut file.functions {
            let before = report.findings.len();
            let warned = report.warnings.len();
            health::evaluate(
                f,
                &report.policy,
                length,
                &file.path,
                &mut report.findings,
                &mut report.warnings,
                &mut report.errors,
            );
            f.findings = before..report.findings.len();
            f.warnings = warned..report.warnings.len();
            flagged += usize::from(!f.findings.is_empty());
        }
    }
    report.summary = summarize(&report.files);
    report.summary.flagged_functions = flagged;
    if report.summary.functions == 0 {
        report.errors.push("No supported functions found".into());
    }
    report.verdict = health::verdict(!report.errors.is_empty(), !report.findings.is_empty());
}

fn discovery_walker(root: &Path) -> WalkBuilder {
    let mut walker = WalkBuilder::new(root);
    walker
        .require_git(false)
        .git_global(false)
        .git_exclude(false)
        .parents(false)
        .filter_entry(|e| {
            e.depth() == 0
                || !matches!(
                    e.file_name().to_str(),
                    Some(
                        "node_modules"
                            | "target"
                            | "dist"
                            | "build"
                            | "coverage"
                            | "vendor"
                            | "__pycache__"
                    )
                )
        });
    walker
}

fn discover(root: &Path, errors: &mut Vec<String>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for entry in discovery_walker(root).build() {
        match entry {
            Err(e) => errors.push(e.to_string()),
            Ok(e) if e.file_type().is_some_and(|t| t.is_file()) && engine::supported(e.path()) => {
                paths.push(e.into_path())
            }
            _ => {}
        }
    }
    paths.sort();
    paths
}

pub fn measure_source(name: &str, code: &str) -> Result<FileReport, String> {
    let source = engine::Source {
        path: name,
        policy: None,
    };
    Ok(engine::scan(&source, code)?.file)
}

fn source_path<'a>(directory: Option<&Path>, path: &'a Path) -> &'a Path {
    match directory {
        Some(root) => path.strip_prefix(root).unwrap_or(path),
        None => path,
    }
}

fn scan_sources(directory: Option<&Path>, policy: &Policy, queue: &scan::Queue) {
    while let Some(job) = queue.next() {
        let path = &job.path;
        let relative = source_path(directory, path);
        let Some(display) = relative.to_str() else {
            job.finish(Err(format!("Non-UTF-8 source path {relative:?}")));
            continue;
        };
        let name = engine::Source {
            path: display,
            policy: policy.hints.then_some(policy),
        };
        let scanned = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|code| {
                std::panic::catch_unwind(|| engine::scan(&name, &code))
                    .map_err(|_| "Analyzer failed while processing source".to_string())?
            });
        match scanned {
            Ok(file) => job.finish(Ok(file)),
            Err(e) => job.finish(Err(format!("{display}: {e}"))),
        }
    }
}

fn scan_into_report(
    root: &Path,
    paths: Vec<PathBuf>,
    coverage: &mut CoverageReports,
    report: &mut Report,
) {
    let queue = scan::Queue::new(paths);
    let directory = root.is_dir().then_some(root);
    queue.run(|| scan_sources(directory, &report.policy, &queue));

    for (path, scanned) in queue.into_results() {
        match scanned {
            Ok(scanned) => {
                let mut file = report.index_hints(scanned);
                if let Err(e) = coverage.apply(&path, &mut file) {
                    report.errors.push(format!("{}: {e}", file.path));
                }
                report.files.push(file)
            }
            Err(e) => report.errors.push(e),
        }
    }
}

pub fn analyze(
    root: &Path,
    policy: Policy,
    coverage_path: Option<&Path>,
) -> Result<Report, String> {
    analyze_with_model(root, policy, coverage_path, HealthModel::default())
}

pub fn analyze_with_model(
    root: &Path,
    policy: Policy,
    coverage_path: Option<&Path>,
    model: HealthModel,
) -> Result<Report, String> {
    let paths = coverage_path
        .into_iter()
        .map(Path::to_path_buf)
        .collect::<Vec<_>>();
    analyze_with_coverages(root, policy, &paths, model)
}

pub fn analyze_with_coverages(
    root: &Path,
    policy: Policy,
    coverage_paths: &[PathBuf],
    model: HealthModel,
) -> Result<Report, String> {
    analyze_files(root, policy, coverage_paths, model, None)
}

fn analyze_files(
    root: &Path,
    policy: Policy,
    coverage_paths: &[PathBuf],
    model: HealthModel,
    snapshot: Option<coverage::Snapshot<'_>>,
) -> Result<Report, String> {
    policy.validate()?;
    let mut errors = Vec::new();
    let paths = discover(root, &mut errors);
    let mut coverage = CoverageReports::read(coverage_paths, &paths, snapshot)?;
    let mut report = Report {
        engine: engine::ENGINE,
        health_model: model.id(),
        version: env!("CARGO_PKG_VERSION"),
        verdict: "unverified",
        hints: policy.hints.then(Vec::new),
        policy: policy.with_warnings(),
        summary: Summary::default(),
        findings: vec![],
        warnings: vec![],
        clones: vec![],
        modules: graph::Modules::default(),
        scan_root: ScanRoot {
            path: std::path::absolute(root).ok(),
            snapshot: snapshot.is_some(),
        },
        errors,
        files: vec![],
    };
    scan_into_report(root, paths, &mut coverage, &mut report);
    report.errors.extend(coverage.errors());
    evaluate(&mut report, model);
    Ok(report)
}

#[cfg(unix)]
#[test]
fn scan_rejects_each_non_utf8_path_before_reading_it() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let root = Path::new("src");
    let queue = scan::Queue::new(vec![
        root.join(OsStr::from_bytes(b"x\xff.js")),
        root.join(OsStr::from_bytes(b"x\xfe.js")),
    ]);
    scan_sources(Some(root), &Policy::default(), &queue);
    let mut errors = Vec::new();
    for (_, result) in queue.into_results() {
        let error = result.err().unwrap();
        assert!(error.contains("UTF-8"));
        errors.push(error);
    }
    assert_eq!(errors.len(), 2);
    assert_ne!(errors[0], errors[1]);
}

#[test]
fn lookups_follow_rows_moved_between_findings_and_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let code = "function f(x) { if (x) { return 1; } else { return 1; } }";
    std::fs::write(dir.path().join("a.js"), code).unwrap();
    let policy = Policy {
        cognitive: 0,
        hints: true,
        ..Policy::default()
    };
    let mut report = analyze(dir.path(), policy, None).unwrap();
    let function = &report.files[0].functions[0];
    assert_eq!(report.findings_for(function).len(), 2);
    assert!(report.warnings_for(function).is_empty());

    report.warnings.push(report.findings.remove(0));
    let findings = report.findings_for(function);
    let warnings = report.warnings_for(function);
    assert_eq!(findings.len(), 1);
    assert_eq!(warnings.len(), 1);
    assert!(std::ptr::eq(findings[0], &report.findings[0]));
    assert!(std::ptr::eq(warnings[0], &report.warnings[0]));

    let json = serde_json::to_value(&report).unwrap();
    assert!(json["files"][0]["functions"][0].get("id").is_none());
    for key in ["findings", "warnings", "hints"] {
        assert!(json[key][0].is_object());
        assert!(json[key][0].get("owner").is_none());
    }
}
