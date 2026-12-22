//! Purpose: Check that a function only ever gets its own findings and warnings from a report.
//! Invariants: The report's vectors are public, so callers can sort, filter or clear them.
//! Verify: cargo test --locked --test report_lookup

use crapy::{Function, Policy, Report, analyze};
use std::path::Path;

const BAD: &str = "{ if (x) { return 1; } else { return 1; } }";

fn scan(files: &[(&str, String)]) -> Report {
    let folder = tempfile::tempdir().unwrap();
    for (name, code) in files {
        std::fs::write(folder.path().join(name), code).unwrap();
    }
    analyze(Path::new(folder.path()), Policy::default(), None).unwrap()
}

fn mixed() -> Report {
    let wide = "function wide(a, b, c, d, e, f) { return a; }";
    scan(&[
        ("a.js", format!("function one(x) {BAD}\n{wide}\n")),
        // Both callbacks share a name and a line.
        (
            "b.js",
            format!("call((x) => {BAD}, (x) => {BAD}, (x) => x);\n"),
        ),
    ])
}

fn functions(report: &Report) -> impl Iterator<Item = &Function> {
    report.files.iter().flat_map(|file| &file.functions)
}

fn counts(report: &Report) -> Vec<(String, usize, usize)> {
    functions(report)
        .map(|f| {
            let findings = report.findings_for(f);
            let warnings = report.warnings_for(f);
            assert!(
                findings
                    .iter()
                    .all(|row| row.function == f.name && row.line == f.line)
            );
            assert!(
                warnings
                    .iter()
                    .all(|row| row.function == f.name && row.line == f.line)
            );
            (f.name.clone(), findings.len(), warnings.len())
        })
        .collect()
}

#[test]
fn cr074_each_function_gets_its_own_rows() {
    let report = mixed();
    let found: Vec<_> = counts(&report).iter().map(|(_, f, w)| (*f, *w)).collect();
    assert_eq!(found, [(1, 0), (0, 1), (1, 0), (1, 0), (0, 0)]);
}

#[test]
fn cr074_reordering_or_filtering_the_rows_keeps_the_answer_right() {
    let mut report = mixed();
    let before = counts(&report);
    report.findings.reverse();
    report.warnings.reverse();
    assert_eq!(counts(&report), before);
    report.findings.retain(|row| row.file == "b.js");
    assert_eq!(counts(&report)[0].1, 0);
    assert_eq!(counts(&report)[2..], before[2..]);
    report.findings.clear();
    report.warnings.clear();
    assert!(counts(&report).iter().all(|(_, f, w)| f + w == 0));
}

#[test]
fn cr074_a_function_from_another_report_has_no_rows() {
    let old = mixed();
    for new in [
        mixed(),
        scan(&[("a.js", "function one(x) { return x; }\n".into())]),
    ] {
        for function in functions(&old) {
            assert!(new.findings_for(function).is_empty());
            assert!(new.warnings_for(function).is_empty());
            assert!(new.hint_for(function).is_none());
        }
    }
}
