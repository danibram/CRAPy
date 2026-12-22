//! Purpose: Print one line of metrics per function and the scan's extraction advice.
//! Invariants: Evidence lines can differ from the function's first line. Only worsening edits get advice.
//! Verify: cargo test --locked --test hints_output --test cli

use crapy::hints::{Hint, Measures};
use crapy::{ChangeReport, Finding, MetricChange, Report};
use std::collections::{BTreeSet, HashMap};

fn values(kind: &str, names: &BTreeSet<String>) -> String {
    let count = names.len();
    if count == 0 {
        return format!("no {kind}s");
    }
    let plural = if count == 1 { "" } else { "s" };
    let list = names
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    format!("{count} {kind}{plural} [{list}]")
}

fn measures(m: Measures) -> String {
    format!(
        "cognitive {}, nesting {}, {} code lines",
        m.cognitive, m.nesting, m.code_lines
    )
}

fn print_hint(hint: &Hint) {
    for spot in &hint.hotspots {
        println!(
            "  Lines {}-{} contribute {} cognitive points.",
            spot.line, spot.end, spot.cognitive
        );
    }
    let Some(block) = &hint.extract else {
        println!("  No suitable block to extract.");
        return;
    };
    println!(
        "  Extract lines {}-{} with {}. This leaves cognitive {}.",
        block.line,
        block.end,
        values("input", &block.inputs),
        block.remaining.cognitive
    );
    println!(
        "  The caller keeps {} code lines and nesting {}.",
        block.remaining.code_lines, block.remaining.nesting
    );
    let control = if block.returns {
        "and can return early. Preserve that exit in the caller."
    } else {
        "and no early return."
    };
    println!(
        "  The block has {} {control}",
        values("output", &block.outputs)
    );
    println!(
        "  The extracted function has {}.",
        measures(block.extracted)
    );
    if block.enough {
        println!("  Both functions meet the cognitive, nesting and length limits. Stop here.");
    } else {
        println!("  The caller still exceeds a limit. Run CRAPy again after the change.");
    }
}

fn evidence(line: usize, start: usize) {
    if line != start {
        print!(" at line {line}");
    }
}

fn print_metrics(items: &[Finding], start: usize) {
    for item in items {
        print!(
            "  {} {:.2} ({} {})",
            item.metric, item.value, item.bound, item.limit
        );
        evidence(item.line, start);
    }
    println!();
}

fn print_group(items: &[Finding], prefix: &str, hint: Option<&Hint>) {
    let Some(first) = items.first() else {
        return;
    };
    print!("{prefix}{}:{} {}", first.file, first.line, first.function);
    print_metrics(items, first.line);
    if let Some(hint) = hint {
        print_hint(hint);
    }
}

pub fn print_findings(report: &Report) {
    for file in &report.files {
        for f in &file.functions {
            print_group(report.findings_for(f), "", report.hint_for(f));
        }
    }
    for file in &report.files {
        for f in &file.functions {
            print_group(report.warnings_for(f), "Warning  ", None);
        }
    }
}

pub fn print_rules<'a>(
    diagnostics: impl Iterator<Item = &'a crapy::Diagnostic>,
    unavailable: &[crapy::UnavailableRule],
) {
    for d in diagnostics {
        let function = d.function.as_deref().unwrap_or("<top level>");
        println!(
            "Rule  {}  {}:{} {}  {}",
            d.rule, d.file, d.line, function, d.message
        );
    }
    for missing in unavailable {
        println!(
            "Rule  {} unavailable for {}",
            missing.rule, missing.language
        );
    }
}

pub struct FunctionChange<'a> {
    location: crapy::FunctionLocation<'a>,
    rows: Vec<&'a MetricChange<'a>>,
    first_worsening: Option<usize>,
    hint: Option<&'a Hint>,
}

impl<'a> FunctionChange<'a> {
    pub fn hint(&self) -> Option<&'a Hint> {
        self.hint
    }

    pub fn print(&self) {
        let f = self.location.function;
        let line = self.first_worsening.unwrap_or(f.line);
        print!("  {}:{line} {}", self.location.path, f.name);
        for row in &self.rows {
            print!(
                "  {} {} -> {} (limit {})",
                row.metric,
                super::measurement(row.before),
                super::measurement(row.after),
                super::measurement(Some(row.limit))
            );
            evidence(row.line, line);
        }
        println!();
        if let Some(hint) = self.hint {
            print_hint(hint);
        }
    }
}

pub fn group_changes<'a>(
    change: &'a ChangeReport,
    candidate: &'a Report,
) -> Vec<FunctionChange<'a>> {
    // The comparison sorts by metric within a source range. Two functions can share that range.
    let mut groups = Vec::new();
    let mut positions = HashMap::new();
    for row in &change.changes {
        let function = row.location.function;
        let index = *positions
            .entry(std::ptr::from_ref(function))
            .or_insert(groups.len());
        if index == groups.len() {
            groups.push(FunctionChange {
                location: row.location,
                rows: Vec::new(),
                first_worsening: None,
                hint: None,
            });
        }
        let group = &mut groups[index];
        group.rows.push(row);
        if row.worsened && group.first_worsening.is_none() {
            group.first_worsening = Some(row.line);
            group.hint = candidate.hint_for(function);
        }
    }
    groups
}
