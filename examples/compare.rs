use crapy::{ChangedHunk, LineChange, PathEdit, Policy, Scan, analyze, compare_changes};
use std::{error::Error, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let base = tempfile::tempdir()?;
    let candidate = tempfile::tempdir()?;
    fs::write(
        base.path().join("cost.ts"),
        "function cost(a,b,c,d,e) { return a; }",
    )?;
    fs::write(
        candidate.path().join("cost.ts"),
        "function cost(a,b,c,d,e,f) { return a; }",
    )?;
    let base = analyze(base.path(), Policy::default(), None)?;
    let candidate = analyze(candidate.path(), Policy::default(), None)?;
    let line = LineChange { start: 1, count: 1 };
    let report = compare_changes(
        Scan {
            revision: "before",
            scope: "example",
            report: &base,
        },
        Scan {
            revision: "after",
            scope: "example",
            report: &candidate,
        },
        &[PathEdit {
            old_path: Some("cost.ts"),
            new_path: Some("cost.ts"),
            hunks: &[ChangedHunk {
                old: line,
                new: line,
            }],
        }],
    );
    println!(
        "{} to {}: {}",
        report.base_revision, report.candidate_revision, report.verdict
    );
    if report.verdict == "unverified" {
        for error in &report.errors {
            eprintln!("{error:?}");
        }
    }
    for change in report.changes.iter().filter(|change| change.worsened) {
        println!(
            "{}:{} {} {:?} -> {:?}",
            change.location.path, change.line, change.metric, change.before, change.after
        );
    }
    Ok(())
}
