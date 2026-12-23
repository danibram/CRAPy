//! Purpose: `crapy` scans a path or compares edits with `--diff`.
//!   Build the optional server with `cargo build --locked --features mcp`.
//! Invariants: Only `crapy mcp` starts the server. Without the feature it exits 2 without reading stdin.
//!   All other arguments, including `./mcp`, go to the scan.
//!   Scan results go to stdout and the exit code carries the verdict.
//! Verify: cargo test --locked

#[cfg(feature = "mcp")]
mod mcp;
mod output;

use clap::Parser;
use crapy::{
    ChangeReport, ComparisonSide, Contribution, Estimate, Experimental, HealthModel, Measurement,
    Policy, Report, Scan, analyze_with_coverages, compare_changes,
};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "CRAPy",
    version,
    about = "Check one source file or directory against explicit maintainability limits"
)]
struct Cli {
    #[arg(default_value = ".")]
    path: PathBuf,
    /// Print machine-readable results with all native metrics
    #[arg(long)]
    json: bool,
    /// Override the built-in policy with a TOML file
    #[arg(long)]
    config: Option<PathBuf>,
    /// Read LCOV, Istanbul JSON, Go coverprofile or coverage.py JSON.
    /// Repeat for reports that cover different files.
    #[arg(long, visible_alias = "lcov")]
    coverage: Vec<PathBuf>,
    /// Show every measured function in the text report
    #[arg(long)]
    functions: bool,
    /// Explain structural point losses and experimental estimates for every function or file
    #[arg(long)]
    explain: bool,
    /// Choose v1 for policy limits, v2 for continuous scoring,
    /// v3 for five structural dimensions or v3-language for
    /// language-specific references in JS, TS, Go, Python and Rust
    #[arg(long, default_value = "v2")]
    health_model: HealthModel,
    /// Include advisory cross-file duplicates and JS/TS dependencies
    #[arg(long)]
    context: bool,
    /// Compare the working tree with HEAD, or with `--diff=<ref>`, without changing the checkout.
    /// The exit code follows the candidate scan unless `--ratchet` is also given.
    #[arg(long, value_name = "REF", num_args = 0..=1, require_equals = true, default_missing_value = "HEAD")]
    diff: Option<String>,
    /// With `--diff`, exit 1 only when the edit makes a limit worse; unchanged debt continues.
    #[arg(long, requires = "diff")]
    ratchet: bool,
    /// With `--diff`, read coverage for the base revision. Repeat as with `--coverage`.
    /// The candidate's `--coverage` reports never apply to the base.
    #[arg(long, requires = "diff")]
    base_coverage: Vec<PathBuf>,
}

impl Cli {
    fn comparison_mode(&self) -> &'static str {
        if self.ratchet { "ratchet" } else { "diff" }
    }

    fn print_details(&self, out: &mut dyn Write, report: &Report) -> io::Result<()> {
        if self.functions || self.explain {
            print_functions(out, report, self.explain)?;
        }
        Ok(())
    }
}

fn print_terms(
    out: &mut dyn Write,
    terms: &[Contribution],
    sign: char,
    digits: usize,
) -> io::Result<()> {
    for term in terms {
        writeln!(out, "    {} {sign}{:.*}", term.metric, digits, term.points)?;
    }
    Ok(())
}

fn print_estimates(
    out: &mut dyn Write,
    estimates: &[Estimate],
    explain: bool,
    location: &str,
) -> io::Result<()> {
    for estimate in estimates {
        writeln!(
            out,
            "  {location}  experimental {}  {:.4}/1",
            estimate.model, estimate.value
        )?;
        if explain {
            writeln!(out, "    intercept {:+.4}", estimate.intercept)?;
            print_terms(out, &estimate.contributions, '+', 4)?;
        }
    }
    Ok(())
}

fn print_experimental(out: &mut dyn Write, m: &Experimental) -> io::Result<()> {
    let npath = m
        .npath
        .map(|v| v.to_string())
        .unwrap_or_else(|| m.npath_unavailable.unwrap_or("n/a").into());
    let density = m
        .cognitive_density
        .map_or_else(|| "n/a".into(), |x| format!("{x:.3}"));
    writeln!(
        out,
        "  Experimental  NPath {npath}  nesting area {}  cognitive density {density}  control mix {:.2} bits",
        m.nesting_area, m.control_kind_entropy_bits
    )?;
    writeln!(
        out,
        "    simple statements {}  repeated {}  max expression operators {}  boolean operators {}",
        m.simple_statements,
        m.local_duplicate_statements,
        m.max_expression_operators,
        m.boolean_operators
    )?;
    writeln!(
        out,
        "    tracked variables {}  reads {}  reassignments {}  dependencies {}  peak live {}",
        m.tracked_variables,
        m.local_reads,
        m.local_reassignments,
        m.local_dependency_edges,
        m.max_live_variables
    )?;
    writeln!(
        out,
        "    longest lifetime {} tokens  largest span {} tokens",
        m.max_variable_lifetime_tokens, m.max_variable_span_tokens
    )?;
    Ok(())
}

fn print_file_details(
    out: &mut dyn Write,
    file: &crapy::FileReport,
    explain: bool,
) -> io::Result<()> {
    print_estimates(out, &file.estimates, explain, &file.path)?;
    if explain && !file.objective_estimates.is_empty() {
        writeln!(out, "  Java file estimates with v3 dimensions")?;
        print_estimates(out, &file.objective_estimates, true, &file.path)?;
    }
    for c in &file.cohesion {
        writeln!(
            out,
            "{}:{} {}  methods {}  connected groups {}  shared pairs {}/{}{}",
            file.path,
            c.line,
            c.name,
            c.methods,
            c.connected_groups,
            c.shared_member_pairs,
            c.total_pairs,
            if c.large_disconnected {
                "  large_disconnected"
            } else {
                ""
            }
        )?;
    }
    Ok(())
}

fn print_health(out: &mut dyn Write, f: &crapy::Function) -> io::Result<()> {
    for d in &f.health_dimensions {
        writeln!(
            out,
            "  {}  {:.2}/100  {:.2} points lost overall",
            d.name, d.health, d.points_lost
        )?;
    }
    if !f.health_points_lost.is_empty() {
        writeln!(out, "  Structural points lost")?;
        print_terms(out, &f.health_points_lost, '-', 2)?;
    }
    Ok(())
}

fn print_functions(out: &mut dyn Write, report: &Report, explain: bool) -> io::Result<()> {
    for file in &report.files {
        print_file_details(out, file, explain)?;
        for f in &file.functions {
            writeln!(
                out,
                "{}:{} {}  CC {}  cognitive {}  depth {}  lines {}  args {}  CRAP {}  health {:.2}/100  {}{}",
                file.path,
                f.line,
                f.name,
                f.cyclomatic,
                f.cognitive,
                f.nesting,
                f.code_lines,
                f.parameters,
                f.crap.map_or_else(|| "n/a".into(), |x| format!("{x:.2}")),
                f.structural_health,
                f.verdict,
                if f.smells.is_empty() {
                    String::new()
                } else {
                    format!("  {}", f.smells.join(", "))
                }
            )?;
            if explain {
                print_health(out, f)?;
            }
            print_estimates(out, &f.estimates, explain, &f.name)?;
            if explain && let Some(metrics) = &f.experimental {
                print_experimental(out, metrics)?;
            }
        }
    }
    Ok(())
}

fn print_header(out: &mut dyn Write, report: &Report) -> io::Result<()> {
    let s = &report.summary;
    writeln!(
        out,
        "CRAPy  {}   {} files   {} functions   {} flagged",
        report.verdict.to_uppercase(),
        s.files,
        s.functions,
        s.flagged_functions
    )?;
    writeln!(out, "{}   {}", report.engine, report.health_model)?;
    Ok(())
}

fn print_distributions(out: &mut dyn Write, report: &Report) -> io::Result<()> {
    let s = &report.summary;
    writeln!(
        out,
        "{:<22} {:>8} {:>10} {:>10} {:>10} {:>10}",
        "Metric", "Count", "Min", "Mean", "P95", "Max"
    )?;
    for (name, d) in &s.distributions {
        writeln!(
            out,
            "{name:<22} {:>8} {:>10.2} {:>10.2} {:>10.2} {:>10.2}",
            d.measured, d.min, d.mean, d.p95, d.max
        )?;
    }
    Ok(())
}

fn print_report(out: &mut dyn Write, report: &Report, cli: &Cli) -> io::Result<()> {
    print_header(out, report)?;
    for file in &report.files {
        if !file.syntax_adaptations.is_empty() {
            writeln!(
                out,
                "{}  grammar compatibility  {}",
                file.path,
                file.syntax_adaptations.join(", ")
            )?;
        }
        if let Some(applied) = file
            .functions
            .iter()
            .filter_map(|f| f.applied_health_model)
            .find(|&m| m != report.health_model)
        {
            writeln!(
                out,
                "{}  {} unavailable for {}, using {}",
                file.path,
                report.health_model.trim_start_matches("crapy-structural-"),
                file.language,
                applied.trim_start_matches("crapy-structural-")
            )?;
        }
    }
    print_distributions(out, report)?;
    print_results(out, report, cli)
}

fn print_results(out: &mut dyn Write, report: &Report, cli: &Cli) -> io::Result<()> {
    cli.print_details(out, report)?;
    output::print_findings(out, report)?;
    print_context(out, report)?;
    for err in &report.errors {
        writeln!(out, "Unverified  {err}")?;
    }
    Ok(())
}

fn print_context(out: &mut dyn Write, report: &Report) -> io::Result<()> {
    for group in &report.clones {
        writeln!(out, "Duplicate body  {}", group.join(" | "))?;
    }
    for group in &report.modules.cycles {
        writeln!(out, "Cyclic imports  {}", group.join(" | "))?;
    }
    for path in &report.modules.possible_orphans {
        writeln!(out, "Possible orphan  {path}")?;
    }
    Ok(())
}

fn measurement(value: Option<Measurement>) -> serde_json::Value {
    match value {
        None => serde_json::Value::Null,
        Some(Measurement::Count(n)) => n.into(),
        Some(Measurement::Value(v)) => v.into(),
    }
}

fn diff_outcome(change: &ChangeReport<'_>, ratchet: bool) -> (&'static str, u8) {
    let verdict = if change.verdict == "unverified" || change.candidate_verdict == "unverified" {
        "unverified"
    } else if ratchet {
        change.verdict
    } else {
        change.candidate_verdict
    };
    let code = match verdict {
        "continue" => 0,
        "review" => 1,
        _ => 2,
    };
    (verdict, code)
}

fn scan_snapshots(
    cli: &Cli,
    reference: &str,
    module_root: Option<&Path>,
) -> Result<(crapy::git::Snapshots, Report, Report), String> {
    let policy = load_policy(cli.config.as_deref())?;
    let snapshots =
        crapy::git::read_snapshots(&cli.path, Some(reference), std::path::Path::new("."))?;
    reject_shared_reports(&cli.coverage, &cli.base_coverage)?;
    let base = snapshots.analyze(
        ComparisonSide::Base,
        policy.clone(),
        &cli.base_coverage,
        cli.health_model,
        module_root,
    )?;
    let candidate = snapshots.analyze(
        ComparisonSide::Candidate,
        policy,
        &cli.coverage,
        cli.health_model,
        module_root,
    )?;
    let candidate = if cli.context {
        candidate.with_context_at(&cli.path)
    } else {
        candidate
    };
    Ok((snapshots, base, candidate))
}

fn comparison_json(
    change: &ChangeReport,
    hint_groups: Option<&[output::FunctionChange]>,
    errors: &[String],
    changes: Vec<serde_json::Value>,
) -> serde_json::Value {
    let mut result = serde_json::json!({
        "base": change.base_revision,
        "candidate": change.candidate_revision,
        "base_verdict": change.base_verdict,
        "candidate_verdict": change.candidate_verdict,
        "verdict": change.verdict,
        "errors": errors,
        "unmatched": change.unmatched.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "changes": changes,
    });
    if let Some(groups) = hint_groups {
        let hints: Vec<_> = groups
            .iter()
            .filter_map(output::FunctionChange::hint)
            .collect();
        result["hints"] = serde_json::json!(hints);
    }
    result
}

/// Scans both snapshots. Text mode prints the comparison and leaves the JSON envelope null.
fn run_diff(
    cli: &Cli,
    reference: &str,
    module_root: Option<&Path>,
) -> Result<(serde_json::Value, u8), String> {
    let (snapshots, base, candidate) = scan_snapshots(cli, reference, module_root)?;
    let scan = |revision, report| Scan {
        revision,
        scope: ".",
        report,
    };
    let change = compare_changes(
        scan(snapshots.base_sha(), &base),
        scan(snapshots.candidate_id(), &candidate),
        &snapshots.edits(),
    );
    let (verdict, code) = diff_outcome(&change, cli.ratchet);
    let churn = snapshots.churn();
    if !cli.json {
        let printed = print_diff(&mut io::stdout().lock(), &change, churn, cli, &candidate);
        return Ok((serde_json::Value::Null, output_code(code, printed)));
    }
    let groups = output::group_changes(&change, &candidate);
    let changes: Vec<_> = change
        .changes
        .iter()
        .map(|c| {
            serde_json::json!({
                "path": c.location.path,
                "function": c.location.function.name,
                "line": c.location.function.line,
                "end": c.location.function.end,
                "status": format!("{:?}", c.status).to_lowercase(),
                "metric": c.metric,
                "before": measurement(c.before),
                "after": measurement(c.after),
                "bound": format!("{:?}", c.bound).to_lowercase(),
                "limit": measurement(Some(c.limit)),
                "evidence_line": c.line,
                "worsened": c.worsened,
            })
        })
        .collect();
    let errors: Vec<String> = change.errors.iter().map(ToString::to_string).collect();
    let file_churn: Vec<_> = churn
        .files
        .iter()
        .map(
            |f| serde_json::json!({"path": f.path, "base_path": f.base_path, "commits": f.commits}),
        )
        .collect();
    let hotspots: Vec<_> = churn
        .hotspots()
        .into_iter()
        .map(|(path, commits)| serde_json::json!({"path": path, "commits": commits}))
        .collect();
    let envelope = serde_json::json!({
        "mode": cli.comparison_mode(),
        "verdict": verdict,
        "errors": errors,
        "churn": {
            "window": crapy::git::CHURN_WINDOW,
            "inspected": churn.inspected,
            "shallow": churn.shallow,
            "files": file_churn,
            "hotspots": hotspots,
            "diagnostics": churn.diagnostics,
        },
        "candidate": serde_json::to_value(&candidate).map_err(|e| e.to_string())?,
        "comparison": comparison_json(&change, candidate.policy.hints.then_some(&groups), &errors, changes),
    });
    Ok((envelope, code))
}

/// One report file cannot describe both revisions.
fn reject_shared_reports(candidate: &[PathBuf], base: &[PathBuf]) -> Result<(), String> {
    #[cfg(unix)]
    fn key(path: impl AsRef<Path>) -> Result<(u64, u64), PathBuf> {
        use std::os::unix::fs::MetadataExt;
        let path = path.as_ref();
        match path.metadata() {
            Ok(meta) => Ok((meta.dev(), meta.ino())),
            Err(_) => Err(path.to_owned()),
        }
    }

    #[cfg(not(unix))]
    let key = |p: &PathBuf| p.canonicalize().unwrap_or_else(|_| p.clone());
    let candidate: Vec<_> = candidate.iter().map(key).collect();
    match base.iter().find(|p| candidate.contains(&key(p))) {
        Some(p) => Err(format!(
            "{}: coverage report given as both --coverage and --base-coverage",
            p.display()
        )),
        None => Ok(()),
    }
}

fn load_policy(config: Option<&Path>) -> Result<Policy, String> {
    match config {
        None => Ok(Policy::default()),
        Some(path) => {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            toml::from_str(&text).map_err(|e| e.to_string())
        }
    }
}

fn run(cli: &Cli) -> Result<Report, String> {
    let policy = match &cli.config {
        None => Policy::default(),
        Some(path) => {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            toml::from_str(&text).map_err(|e| e.to_string())?
        }
    };
    let report = analyze_with_coverages(&cli.path, policy, &cli.coverage, cli.health_model)?;
    Ok(if cli.context {
        report.with_context()
    } else {
        report
    })
}

fn print_diff(
    out: &mut dyn Write,
    change: &ChangeReport,
    churn: &crapy::git::Churn,
    cli: &Cli,
    candidate: &Report,
) -> io::Result<()> {
    writeln!(
        out,
        "Diff {} -> {}  candidate {}  comparison {}",
        change.base_revision, change.candidate_revision, change.candidate_verdict, change.verdict
    )?;
    cli.print_details(out, candidate)?;
    for group in output::group_changes(change, candidate) {
        group.print(out)?;
    }
    print_context(out, candidate)?;
    for (path, commits) in churn.hotspots() {
        writeln!(out, "  Churn {path}  {commits} commits")?;
    }
    print_comparison_messages(out, change)
}

fn print_comparison_messages(out: &mut dyn Write, change: &ChangeReport) -> io::Result<()> {
    let count = change.unmatched.len();
    if count > 0 {
        let phrase = if count == 1 {
            "function has"
        } else {
            "functions have"
        };
        writeln!(
            out,
            "Unmatched  {count} {phrase} no certain match in the other revision. \
             This does not affect the verdict. See --json for the list."
        )?;
    }
    for err in &change.errors {
        writeln!(out, "Unverified  {err}")?;
    }
    Ok(())
}

fn output_code(code: u8, result: io::Result<()>) -> u8 {
    match result {
        Ok(()) => code,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => code,
        Err(error) => {
            let _ = writeln!(io::stderr(), "Cannot write report: {error}");
            2
        }
    }
}

fn print_json(report: &impl serde::Serialize) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut out, report)?;
    writeln!(out)?;
    out.flush()
}

fn diff_file_error(path: &Path) -> String {
    let folder = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    format!(
        "--diff compares folders and `{}` is a file. Compare `{}` instead.",
        path.display(),
        folder.display()
    )
}

fn execute(cli: &Cli) -> Result<u8, String> {
    if let Some(reference) = &cli.diff {
        if cli.path.is_file() {
            return Err(diff_file_error(&cli.path));
        }
        let (envelope, code) = run_diff(cli, reference, None)?;
        if cli.json {
            return Ok(output_code(code, print_json(&envelope)));
        }
        return Ok(code);
    }
    let report = run(cli)?;
    let printed = if cli.json {
        print_json(&report)
    } else {
        print_report(&mut io::stdout().lock(), &report, cli)
    };
    Ok(output_code(report.exit_code(), printed))
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "mcp") && args.next().is_none() {
        #[cfg(feature = "mcp")]
        return mcp::serve();

        #[cfg(not(feature = "mcp"))]
        {
            let _ = writeln!(
                io::stderr(),
                "This build does not include the MCP server. Build it with `cargo build --locked --features mcp`. See docs/agents.md for why."
            );
            return ExitCode::from(2);
        }
    }
    let cli = Cli::parse();
    match execute(&cli) {
        Ok(code) => code.into(),
        Err(e) => {
            if cli.json {
                let mut error = serde_json::json!({"verdict":"unverified","errors":[e]});
                if cli.diff.is_some() {
                    error["mode"] = cli.comparison_mode().into();
                }
                return output_code(2, print_json(&error)).into();
            } else {
                let _ = writeln!(io::stderr(), "Unverified  {e}");
            }
            2.into()
        }
    }
}
