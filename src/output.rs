//! Purpose: Print one line of metrics per function and the scan's extraction advice.
//! Invariants: Evidence lines can differ from the function's first line. Only worsening edits get advice.
//! Verify: cargo test --locked --test hints_output --test cli

use crapy::hints::{Hint, Measures};
use crapy::{ChangeReport, Finding, MetricChange, Report};
use std::collections::{BTreeSet, HashMap};
use std::io::{self, Write};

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

fn print_hint(out: &mut dyn Write, hint: &Hint) -> io::Result<()> {
    for spot in &hint.hotspots {
        writeln!(
            out,
            "  Lines {}-{} contribute {} cognitive points.",
            spot.line, spot.end, spot.cognitive
        )?;
    }
    let Some(block) = &hint.extract else {
        writeln!(out, "  No suitable block to extract.")?;
        return Ok(());
    };
    print_extraction(out, block)
}

fn print_extraction(out: &mut dyn Write, block: &crapy::hints::Extract) -> io::Result<()> {
    writeln!(
        out,
        "  Extract lines {}-{} with {}. This leaves cognitive {}.",
        block.line,
        block.end,
        values("input", &block.inputs),
        block.remaining.cognitive
    )?;
    writeln!(
        out,
        "  The caller keeps {} code lines and nesting {}.",
        block.remaining.code_lines, block.remaining.nesting
    )?;
    let control = if block.returns {
        "and can return early. Preserve that exit in the caller."
    } else {
        "and no early return."
    };
    writeln!(
        out,
        "  The block has {} {control}",
        values("output", &block.outputs)
    )?;
    writeln!(
        out,
        "  The extracted function has {}.",
        measures(block.extracted)
    )?;
    if block.enough {
        writeln!(
            out,
            "  Both functions meet the cognitive, nesting and length limits. Stop here."
        )?;
    } else {
        writeln!(
            out,
            "  The caller still exceeds a limit. Run CRAPy again after the change."
        )?;
    }
    Ok(())
}

fn evidence(out: &mut dyn Write, line: usize, start: usize) -> io::Result<()> {
    if line != start {
        write!(out, " at line {line}")?;
    }
    Ok(())
}

fn print_metrics(out: &mut dyn Write, items: &[&Finding], start: usize) -> io::Result<()> {
    for item in items {
        write!(
            out,
            "  {} {:.2} ({} {})",
            item.metric, item.value, item.bound, item.limit
        )?;
        evidence(out, item.line, start)?;
    }
    writeln!(out)?;
    Ok(())
}

fn print_group(
    out: &mut dyn Write,
    items: &[&Finding],
    prefix: &str,
    hint: Option<&Hint>,
) -> io::Result<()> {
    let Some(first) = items.first() else {
        return Ok(());
    };
    write!(
        out,
        "{prefix}{}:{} {}",
        first.file, first.line, first.function
    )?;
    print_metrics(out, items, first.line)?;
    if let Some(hint) = hint {
        print_hint(out, hint)?;
    }
    Ok(())
}

pub fn print_findings(out: &mut dyn Write, report: &Report) -> io::Result<()> {
    for file in &report.files {
        for f in &file.functions {
            print_group(out, &report.findings_for(f), "", report.hint_for(f))?;
        }
    }
    for file in &report.files {
        for f in &file.functions {
            print_group(out, &report.warnings_for(f), "Warning  ", None)?;
        }
    }
    Ok(())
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

    pub fn print(&self, out: &mut dyn Write) -> io::Result<()> {
        let f = self.location.function;
        let line = self.first_worsening.unwrap_or(f.line);
        write!(out, "  {}:{line} {}", self.location.path, f.name)?;
        for row in &self.rows {
            write!(
                out,
                "  {} {} -> {} (limit {})",
                row.metric,
                super::measurement(row.before),
                super::measurement(row.after),
                super::measurement(Some(row.limit))
            )?;
            evidence(out, row.line, line)?;
        }
        writeln!(out)?;
        if let Some(hint) = self.hint {
            print_hint(out, hint)?;
        }
        Ok(())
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
