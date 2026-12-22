//! Purpose: Test comparisons between scan reports.
//! Invariants: Both snapshots use the same policy unless the test checks incompatibility.
//! Verify: cargo test --locked --test compare

#[path = "ambiguity.rs"]
mod ambiguity;

use super::cr002_hunk as hunk;
use crapy::{
    Bound, ChangeReport, ChangeStatus, ComparisonError, ComparisonSide, Measurement, PathEdit,
    Policy, Report, Scan, analyze, compare_changes,
};
use std::fs;

const SHIPPING: &str = include_str!("../../examples/review/shipping.ts");

fn scan(files: &[(&str, &str)], mut policy: Policy, coverage: Option<&str>) -> Report {
    let dir = tempfile::tempdir().unwrap();
    for (name, source) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
    }
    let coverage = coverage.map(|coverage| {
        let path = dir.path().join("coverage.info");
        fs::write(&path, coverage).unwrap();
        path
    });
    policy.parameters.get_or_insert(5);
    analyze(dir.path(), policy, coverage.as_deref()).unwrap()
}

fn review_scan(path: &str, source: &str) -> Report {
    scan(
        &[("shipping.ts", SHIPPING), (path, source)],
        Policy::default(),
        None,
    )
}

fn compare<'a>(
    base: &'a Report,
    candidate: &'a Report,
    edits: &[PathEdit<'_>],
) -> ChangeReport<'a> {
    compare_changes(
        Scan {
            revision: "base",
            scope: "repo",
            report: base,
        },
        Scan {
            revision: "candidate",
            scope: "repo",
            report: candidate,
        },
        edits,
    )
}

fn cost(count: usize) -> String {
    let params = (0..count)
        .map(|i| format!("p{i}: number"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("function cost({params}) {{ return p0; }}")
}

#[test]
fn cr004_parameter_table_and_raw_values() {
    for (before, after, verdict) in [
        (4, 5, "continue"),
        (5, 6, "review"),
        (6, 7, "review"),
        (7, 6, "continue"),
        (6, 6, "continue"),
    ] {
        let base = review_scan("cost.ts", &cost(before));
        let candidate = review_scan("cost.ts", &cost(after));
        let report = compare(
            &base,
            &candidate,
            &[PathEdit {
                old_path: Some("cost.ts"),
                new_path: Some("cost.ts"),
                hunks: &[hunk((1, 1), (1, 1))],
            }],
        );
        assert_eq!(
            (
                report.base_verdict,
                report.candidate_verdict,
                report.verdict
            ),
            ("review", "review", verdict)
        );
        assert_eq!(
            (report.base_revision, report.candidate_revision),
            ("base", "candidate")
        );
        let row = report
            .changes
            .iter()
            .find(|row| row.metric == "parameters")
            .unwrap();
        assert_eq!(row.before, Some(Measurement::Count(before)));
        assert_eq!(row.after, Some(Measurement::Count(after)));
        assert_eq!(row.limit, Measurement::Count(5));
        assert_eq!(row.bound, Bound::Max);
        assert!(
            report
                .changes
                .iter()
                .all(|row| row.location.function.name == "cost")
        );
        assert_eq!(compare(&base, &base, &[]).verdict, "continue");
    }
}

#[test]
fn cr004_add_remove_and_move_files() {
    let base = scan(&[("shipping.ts", SHIPPING)], Policy::default(), None);
    let with_cost = review_scan("cost.ts", &cost(6));
    let moved = review_scan("moved.ts", &cost(6));
    let add = PathEdit {
        old_path: None,
        new_path: Some("cost.ts"),
        hunks: &[hunk((1, 0), (1, 1))],
    };
    let remove = PathEdit {
        old_path: Some("cost.ts"),
        new_path: None,
        hunks: &[hunk((1, 1), (1, 0))],
    };
    let report = compare(&base, &with_cost, &[add]);
    assert_eq!(report.verdict, "review");
    assert!(
        report
            .changes
            .iter()
            .all(|row| row.status == ChangeStatus::Added && row.before.is_none())
    );
    let report = compare(&with_cost, &base, &[remove]);
    assert_eq!(report.verdict, "continue");
    assert!(
        report
            .changes
            .iter()
            .all(|row| row.status == ChangeStatus::Removed && row.after.is_none())
    );
    let report = compare(
        &with_cost,
        &moved,
        &[PathEdit {
            old_path: Some("cost.ts"),
            new_path: Some("moved.ts"),
            hunks: &[hunk((1, 1), (1, 1))],
        }],
    );
    assert_eq!(report.verdict, "continue");
    assert!(
        report
            .changes
            .iter()
            .all(|row| row.status == ChangeStatus::Matched && row.location.path == "moved.ts")
    );
    assert!(!report.changes.is_empty());
}

#[test]
fn cr004_parse_and_coverage_errors_override_review() {
    let source = cost(6);
    let base = review_scan("cost.ts", &source);
    let broken = review_scan("cost.ts", "function cost( {");
    let report = compare(&base, &broken, &[]);
    assert_eq!(
        (report.candidate_verdict, report.verdict),
        ("unverified", "unverified")
    );
    assert!(!broken.findings.is_empty());
    assert!(report.errors.iter().any(|error| matches!(
        error,
        ComparisonError::Scan {
            side: ComparisonSide::Candidate,
            ..
        }
    )));

    let policy = Policy {
        max_crap: Some(20),
        ..Policy::default()
    };
    let files = [("cost.ts", source.as_str()), ("shipping.ts", SHIPPING)];
    let base = scan(&files, policy.clone(), None);
    let candidate = scan(
        &files,
        policy,
        Some(
            "SF:cost.ts\nDA:1,1\nend_of_record\nSF:shipping.ts\nDA:2,1\nDA:3,1\nDA:5,1\nend_of_record\n",
        ),
    );
    let report = compare(
        &base,
        &candidate,
        &[PathEdit {
            old_path: Some("cost.ts"),
            new_path: Some("cost.ts"),
            hunks: &[hunk((1, 1), (1, 1))],
        }],
    );
    assert_eq!(
        (
            report.base_verdict,
            report.candidate_verdict,
            report.verdict
        ),
        ("unverified", "review", "unverified")
    );
    let row = report
        .changes
        .iter()
        .find(|row| row.metric == "crap")
        .unwrap();
    assert_eq!(row.before, None);
    assert!(row.after.is_some());
}

#[test]
fn cr004_ambiguity_only_affects_touched_functions() {
    let debt = cost(6);
    let base_source = format!(
        "{debt}\nfunction overloaded(x: number) {{ return x; }}\nfunction overloaded(x: string) {{ return x; }}"
    );
    let base = review_scan("cost.ts", &base_source);
    let debt_edit = review_scan("cost.ts", &base_source.replace("return p0", "return p1"));
    let overload_edit = review_scan(
        "cost.ts",
        &base_source.replacen("return x;", "return -x;", 1),
    );
    for (candidate, range, verdict) in [
        (&debt_edit, (1, 1), "continue"),
        (&overload_edit, (2, 1), "unverified"),
    ] {
        let report = compare(
            &base,
            candidate,
            &[PathEdit {
                old_path: Some("cost.ts"),
                new_path: Some("cost.ts"),
                hunks: &[hunk(range, range)],
            }],
        );
        assert_eq!(report.verdict, verdict);
        if range.0 == 2 {
            assert_eq!(report.errors.len(), 2);
            for error in &report.errors {
                let ComparisonError::Ambiguous {
                    candidates, total, ..
                } = error
                else {
                    panic!("{error}");
                };
                assert_eq!(*total, 1);
                assert!(matches!(candidates.as_slice(), [peer] if peer.function.line == 2));
            }
        }
    }
}

#[test]
fn cr004_empty_edits_and_zero_functions() {
    let full = review_scan("cost.ts", &cost(6));
    let zero = scan(&[("cost.ts", "const value = 1;")], Policy::default(), None);
    assert_eq!(compare(&full, &full, &[]).verdict, "continue");
    for (base, candidate) in [(&full, &zero), (&zero, &full), (&zero, &zero)] {
        assert_eq!(compare(base, candidate, &[]).verdict, "unverified");
    }
}

#[test]
fn cr004_incompatible_scans() {
    let base = review_scan("cost.ts", &cost(6));
    let old = Scan {
        revision: "base",
        scope: "repo",
        report: &base,
    };
    let mut candidate = review_scan("cost.ts", &cost(6));
    assert_eq!(
        compare_changes(
            old,
            Scan {
                revision: "candidate",
                scope: "other",
                report: &candidate
            },
            &[]
        )
        .verdict,
        "unverified"
    );
    candidate.policy.parameters = Some(6);
    candidate.engine = "other";
    candidate.health_model = "other";
    let report = compare(&base, &candidate, &[]);
    assert_eq!(report.verdict, "unverified");
    assert_eq!(report.errors.len(), 3);
}

#[test]
fn cr004_policy_and_nested_deletion_controls() {
    let old = "function cost(x: number) { if (x > 0) { if (x > 1) { return x; } } return 0; }";
    let new = "function cost(x: number) { if (x > 0) { return x; } else { return x; } }";
    let policy = Policy {
        nesting: 1,
        ..Policy::default()
    };
    let base = scan(
        &[("shipping.ts", SHIPPING), ("cost.ts", old)],
        policy.clone(),
        None,
    );
    let candidate = scan(&[("shipping.ts", SHIPPING), ("cost.ts", new)], policy, None);
    let edit = PathEdit {
        old_path: Some("cost.ts"),
        new_path: Some("cost.ts"),
        hunks: &[hunk((1, 1), (1, 1))],
    };
    let report = compare(&base, &candidate, &[edit]);
    assert_eq!(report.verdict, "review");
    assert!(report.changes.iter().any(|row| row.metric == "nesting"
        && row.before == Some(Measurement::Count(2))
        && row.after == Some(Measurement::Count(1))));
    assert!(
        report
            .changes
            .iter()
            .any(|row| row.metric == "identical_branches"
                && row.after == Some(Measurement::Count(1)))
    );

    let old = "function outer(x: number) {\n function inner() {\n  if (x) { return 1; }\n  return 0;\n }\n return inner();\n}\nfunction sibling(a,b,c,d,e,f) { return a; }";
    let new = old.replace("  if (x) { return 1; }\n", "");
    let base = review_scan("cost.ts", old);
    let candidate = review_scan("cost.ts", &new);
    let report = compare(
        &base,
        &candidate,
        &[PathEdit {
            hunks: &[hunk((3, 1), (3, 0))],
            ..edit
        }],
    );
    assert_eq!(report.verdict, "continue");
    let names = report
        .changes
        .iter()
        .map(|row| row.location.function.name.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(names, ["inner", "outer"].into_iter().collect());
}

#[test]
fn cr004_minimum_and_warning() {
    let simple = "function cost(x: number) { return x; }";
    let complex = "function cost(x: number) { if (x > 10) { return x * 2 + 11; } return x - 5; }";
    let edit = PathEdit {
        old_path: Some("cost.ts"),
        new_path: Some("cost.ts"),
        hunks: &[hunk((1, 1), (1, 1))],
    };
    let policy = Policy {
        min_maintainability: Some(100),
        ..Policy::default()
    };
    let base = scan(
        &[("shipping.ts", SHIPPING), ("cost.ts", simple)],
        policy.clone(),
        None,
    );
    let candidate = scan(
        &[("shipping.ts", SHIPPING), ("cost.ts", complex)],
        policy,
        None,
    );
    let report = compare(&base, &candidate, &[edit]);
    let row = report
        .changes
        .iter()
        .find(|row| row.metric == "maintainability")
        .unwrap();
    assert_eq!(row.bound, Bound::Min);
    assert!(
        matches!((row.before, row.after), (Some(Measurement::Value(before)), Some(Measurement::Value(after))) if after < before)
    );
    assert_eq!(report.verdict, "review");

    let policy = Policy {
        warn: Some([("cyclomatic".into(), 1)].into()),
        ..Policy::default()
    };
    let base = scan(
        &[("shipping.ts", SHIPPING), ("cost.ts", simple)],
        policy.clone(),
        None,
    );
    let candidate = scan(
        &[("shipping.ts", SHIPPING), ("cost.ts", complex)],
        policy,
        None,
    );
    assert!(
        candidate
            .warnings
            .iter()
            .any(|row| row.function == "cost" && row.metric == "cyclomatic")
    );
    assert_eq!(compare(&base, &candidate, &[edit]).verdict, "continue");
}

#[test]
fn cr004_malformed_edits_and_stable_order() {
    let source = cost(6);
    let base = scan(
        &[
            ("shipping.ts", SHIPPING),
            ("a.ts", &source),
            ("b.ts", "function other() {}"),
        ],
        Policy::default(),
        None,
    );
    let a = PathEdit {
        old_path: Some("a.ts"),
        new_path: Some("a.ts"),
        hunks: &[hunk((1, 1), (1, 1))],
    };
    let b = PathEdit {
        old_path: Some("b.ts"),
        new_path: Some("b.ts"),
        ..a
    };
    let forward = compare(&base, &base, &[a, b]);
    let reverse = compare(&base, &base, &[b, a]);
    let keys = |report: &ChangeReport<'_>| {
        report
            .changes
            .iter()
            .map(|row| {
                (
                    row.location.path.to_owned(),
                    row.location.function.line,
                    row.metric,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(forward.verdict, "continue");
    assert_eq!(keys(&forward), keys(&reverse));
    assert!(keys(&forward).windows(2).all(|pair| pair[0] < pair[1]));

    let invalid = PathEdit {
        hunks: &[hunk((0, 1), (1, 1))],
        ..a
    };
    let missing = PathEdit {
        old_path: Some("missing.ts"),
        ..b
    };
    let forward = compare(&base, &base, &[invalid, missing]);
    let reverse = compare(&base, &base, &[missing, invalid]);
    assert_eq!(forward.verdict, "unverified");
    assert!(forward.errors.len() >= 2);
    assert_eq!(
        format!("{:?}", forward.errors),
        format!("{:?}", reverse.errors)
    );

    for malformed in [
        vec![a, a],
        vec![PathEdit {
            old_path: None,
            new_path: None,
            ..a
        }],
        vec![PathEdit {
            old_path: Some("../a.ts"),
            ..a
        }],
        vec![PathEdit {
            old_path: Some("missing.ts"),
            ..a
        }],
        vec![PathEdit {
            new_path: Some("b.ts"),
            ..a
        }],
        vec![PathEdit {
            hunks: &[hunk((0, 1), (1, 1))],
            ..a
        }],
        vec![PathEdit {
            hunks: &[hunk((1, 0), (1, 0))],
            ..a
        }],
        vec![PathEdit {
            hunks: &[hunk((1, 2), (1, 1))],
            ..a
        }],
    ] {
        assert_eq!(compare(&base, &base, &malformed).verdict, "unverified");
    }
    let absent = scan(&[("shipping.ts", SHIPPING)], Policy::default(), None);
    for gap in [(2, 0), (1, 1)] {
        let report = compare(
            &absent,
            &base,
            &[
                PathEdit {
                    old_path: None,
                    hunks: &[hunk(gap, (1, 1))],
                    ..a
                },
                PathEdit {
                    old_path: None,
                    ..b
                },
            ],
        );
        assert_eq!(report.verdict, "unverified");
    }
}

#[test]
fn cr004_header_shift_touches_no_functions_and_evidence_can_precede_edit() {
    let source = "function cost(a,b,c,d,e,f) {\n return a;\n}";
    let base = review_scan("cost.ts", source);
    let shifted = review_scan("cost.ts", &format!("// Header\n{source}"));
    let edit = PathEdit {
        old_path: Some("cost.ts"),
        new_path: Some("cost.ts"),
        hunks: &[hunk((1, 0), (1, 1))],
    };
    let report = compare(&base, &shifted, &[edit]);
    assert_eq!(report.verdict, "continue");
    assert!(report.changes.is_empty());

    let changed = review_scan("cost.ts", &source.replace("return a", "return b"));
    let report = compare(
        &base,
        &changed,
        &[PathEdit {
            hunks: &[hunk((2, 1), (2, 1))],
            ..edit
        }],
    );
    let row = report
        .changes
        .iter()
        .find(|row| row.metric == "parameters")
        .unwrap();
    assert_eq!(row.line, 1);
    assert_eq!(row.before, row.after);
    assert!(!row.worsened);
}

#[test]
fn cr004_comment_delimiters_change_function_membership() {
    let source = "function cost(a,b,c,d,e,f) { return a; }";
    let commented = review_scan("cost.ts", &format!("/*\n{source}\n*/"));
    let exposed = review_scan("cost.ts", source);
    for (base, candidate, hunks, verdict, status) in [
        (
            &commented,
            &exposed,
            [hunk((1, 1), (1, 0)), hunk((3, 1), (2, 0))],
            "review",
            ChangeStatus::Added,
        ),
        (
            &exposed,
            &commented,
            [hunk((1, 0), (1, 1)), hunk((2, 0), (3, 1))],
            "continue",
            ChangeStatus::Removed,
        ),
    ] {
        let report = compare(
            base,
            candidate,
            &[PathEdit {
                old_path: Some("cost.ts"),
                new_path: Some("cost.ts"),
                hunks: &hunks,
            }],
        );
        assert_eq!(report.verdict, verdict);
        assert!(report.errors.is_empty());
        assert!(
            report
                .changes
                .iter()
                .all(|row| row.location.path == "cost.ts")
        );
        let row = report
            .changes
            .iter()
            .find(|row| row.metric == "parameters")
            .unwrap();
        assert_eq!(row.status, status);
        let six = Measurement::Count(6);
        assert_eq!(row.before, (status == ChangeStatus::Removed).then_some(six));
        assert_eq!(row.after, (status == ChangeStatus::Added).then_some(six));
    }
}

#[test]
fn cr004_comment_delimiters_switch_matched_function_membership() {
    let base = scan(
        &[(
            "cost.ts",
            "function cost(a,b,c,d,e) { return a; }\n/*\nfunction cost(a,b,c,d,e,f) { return a; }\n*/\n",
        )],
        Policy::default(),
        None,
    );
    let candidate = scan(
        &[(
            "cost.ts",
            "/*\nfunction cost(a,b,c,d,e) { return a; }\n*/\nfunction cost(a,b,c,d,e,f) { return a; }\n",
        )],
        Policy::default(),
        None,
    );
    assert_eq!(base.verdict, "continue");
    assert_eq!(candidate.verdict, "review");
    let report = compare(
        &base,
        &candidate,
        &[PathEdit {
            old_path: Some("cost.ts"),
            new_path: Some("cost.ts"),
            hunks: &[
                hunk((1, 0), (1, 1)),
                hunk((2, 1), (3, 1)),
                hunk((4, 1), (5, 0)),
            ],
        }],
    );
    assert!(report.errors.is_empty());
    assert_eq!(report.verdict, "review");
    let row = report
        .changes
        .iter()
        .find(|row| row.metric == "parameters")
        .unwrap();
    assert_eq!(row.status, ChangeStatus::Matched);
    assert_eq!(row.before, Some(Measurement::Count(5)));
    assert_eq!(row.after, Some(Measurement::Count(6)));
    assert!(row.worsened);
}

#[test]
fn cr004_exposed_callback_is_new_beside_an_untouched_copy() {
    let callback = "items.map(function (x) { return x; });";
    let commented = review_scan("cost.ts", &format!("{callback}\n/*\n{callback}\n*/"));
    let exposed = review_scan("cost.ts", &format!("{callback}\n{callback}"));
    let report = compare(
        &commented,
        &exposed,
        &[PathEdit {
            old_path: Some("cost.ts"),
            new_path: Some("cost.ts"),
            hunks: &[hunk((2, 1), (2, 0)), hunk((4, 1), (3, 0))],
        }],
    );
    assert_only_added_callback(&report, &exposed.files[0].functions[1]);
}

fn assert_only_added_callback(report: &ChangeReport<'_>, added: &crapy::Function) {
    assert_eq!(report.verdict, "continue");
    assert!(report.errors.is_empty());
    assert!(!report.changes.is_empty());
    for row in &report.changes {
        assert_eq!(row.status, ChangeStatus::Added);
        assert!(std::ptr::eq(row.location.function, added));
    }
}

#[test]
fn cr004_same_line_matched_membership_switch() {
    let source =
        "function cost(a,b,c,d,e) { return a; } // */ function cost(a,b,c,d,e,f) { return a; }";
    let scan_cost = |header| {
        scan(
            &[("cost.ts", &format!("{header}\n{source}"))],
            Policy::default(),
            None,
        )
    };
    let base = scan_cost("//");
    let candidate = scan_cost("/*");
    assert_eq!(base.verdict, "continue");
    assert_eq!(candidate.verdict, "review");
    let report = compare(
        &base,
        &candidate,
        &[first_line_edit(&[hunk((1, 1), (1, 1))])],
    );
    assert!(report.errors.is_empty());
    assert_eq!(report.verdict, "review");
    assert!(report.changes.iter().any(|row| {
        row.status == ChangeStatus::Matched
            && row.metric == "parameters"
            && row.before == Some(Measurement::Count(5))
            && row.after == Some(Measurement::Count(6))
            && row.worsened
    }));
}

fn first_line_edit(hunks: &[crapy::ChangedHunk]) -> PathEdit<'_> {
    PathEdit {
        old_path: Some("cost.ts"),
        new_path: Some("cost.ts"),
        hunks,
    }
}

#[test]
fn cr004_same_line_callback_membership() {
    let callback = "items.map(function (x) { return x; });";
    let source = format!("{callback} /* */ {callback}");
    let commented = review_scan("cost.ts", &format!("/*\n{source}"));
    let exposed = review_scan("cost.ts", &format!("//\n{source}"));
    let control = review_scan("cost.ts", &format!("// Header\n{source}"));
    let report = compare(
        &exposed,
        &control,
        &[first_line_edit(&[hunk((1, 1), (1, 1))])],
    );
    assert_eq!(report.verdict, "continue");
    assert!(report.errors.is_empty());
    assert!(report.changes.is_empty());

    let report = compare(
        &commented,
        &exposed,
        &[first_line_edit(&[hunk((1, 1), (1, 1))])],
    );
    assert_only_added_callback(&report, &exposed.files[0].functions[0]);
}

#[test]
fn cr089_a_gap_inside_a_callback_keeps_its_other_side_available() {
    let source = "call(() => {\n  return 1;\n});\ncall(() => 1);\n";
    let before = review_scan("cost.ts", source);
    let after = review_scan(
        "cost.ts",
        &source.replace("  return", "  // note\n  return"),
    );
    for (base, candidate, counts, side) in [
        (&before, &after, (0, 1), ComparisonSide::Candidate),
        (&after, &before, (1, 0), ComparisonSide::Base),
    ] {
        let report = compare(
            base,
            candidate,
            &[first_line_edit(&[hunk((2, counts.0), (2, counts.1))])],
        );
        assert_eq!(report.verdict, "unverified");
        assert!(matches!(
            report.errors.as_slice(),
            [ComparisonError::Ambiguous { side: actual, function, candidates, total: 1 }]
                if *actual == side && function.function.line == 1
                    && matches!(candidates.as_slice(), [peer] if peer.function.line == 1)
        ));
    }
}

#[test]
fn cr004_zero_functions_with_matching_paths() {
    let full = scan(&[("cost.ts", &cost(6))], Policy::default(), None);
    let zero = scan(&[("cost.ts", "const value = 1;")], Policy::default(), None);
    for (base, candidate) in [(&full, &zero), (&zero, &full), (&zero, &zero)] {
        let report = compare(base, candidate, &[]);
        assert_eq!(report.verdict, "unverified");
        assert!(matches!(
            report.errors.as_slice(),
            [ComparisonError::Scan { .. }, ..]
        ));
        assert!(
            report
                .errors
                .iter()
                .all(|error| matches!(error, ComparisonError::Scan { .. }))
        );
    }
}

#[test]
fn cr004_external_coverage_does_not_select_untouched_function() {
    let policy = Policy {
        max_crap: Some(20),
        ..Policy::default()
    };
    let source = cost(5);
    let base = scan(
        &[("cost.ts", &format!("// Base\n{source}"))],
        policy.clone(),
        Some("SF:cost.ts\nDA:2,1\nend_of_record\n"),
    );
    let candidate = scan(
        &[("cost.ts", &format!("// Candidate\n{source}"))],
        policy,
        Some("SF:cost.ts\nDA:2,0\nend_of_record\n"),
    );
    let before = &base.files[0].functions[0];
    let after = &candidate.files[0].functions[0];
    assert!(matches!((before.crap, after.crap), (Some(old), Some(new)) if old < new));
    let report = compare(
        &base,
        &candidate,
        &[first_line_edit(&[hunk((1, 1), (1, 1))])],
    );
    assert_eq!(report.verdict, "continue");
    assert!(report.errors.is_empty());
    assert!(report.changes.is_empty());
}

#[test]
fn cr004_omitted_broken_file_retains_regression() {
    let replace = &[hunk((1, 1), (1, 1))];
    let edits = [
        PathEdit {
            old_path: Some("cost.ts"),
            new_path: Some("cost.ts"),
            hunks: replace,
        },
        PathEdit {
            old_path: Some("broken.ts"),
            new_path: Some("broken.ts"),
            hunks: replace,
        },
    ];
    for side in [ComparisonSide::Base, ComparisonSide::Candidate] {
        let snapshot = |count, current| {
            scan(
                &[
                    ("shipping.ts", SHIPPING),
                    ("cost.ts", &cost(count)),
                    (
                        "broken.ts",
                        if side == current {
                            "function ok( {"
                        } else {
                            "function ok() {}"
                        },
                    ),
                ],
                Policy::default(),
                None,
            )
        };
        let base = snapshot(5, ComparisonSide::Base);
        let candidate = snapshot(6, ComparisonSide::Candidate);
        let report = compare(&base, &candidate, &edits);
        assert_eq!(report.verdict, "unverified");
        assert!(report.errors.iter().any(|error| matches!(
            error,
            ComparisonError::Scan { side: actual, message }
                if *actual == side && message.contains("broken.ts")
        )));
        assert!(
            report
                .changes
                .iter()
                .all(|row| row.location.path == "cost.ts")
        );
        assert!(report.changes.iter().any(|row| {
            row.status == ChangeStatus::Matched
                && row.metric == "parameters"
                && row.before == Some(Measurement::Count(5))
                && row.after == Some(Measurement::Count(6))
                && row.worsened
        }));

        for invalid in [
            vec![edits[0], edits[1], edits[1]],
            vec![
                edits[0],
                PathEdit {
                    hunks: &[hunk((0, 1), (1, 1))],
                    ..edits[1]
                },
            ],
            vec![
                edits[0],
                PathEdit {
                    old_path: Some("missing.ts"),
                    ..edits[1]
                },
            ],
            vec![
                edits[0],
                PathEdit {
                    new_path: Some("../broken.ts"),
                    ..edits[1]
                },
            ],
        ] {
            let report = compare(&base, &candidate, &invalid);
            assert_eq!(report.verdict, "unverified");
            assert!(report.changes.is_empty());
            assert!(report.errors.iter().any(|error| {
                matches!(
                    error,
                    ComparisonError::Path { .. } | ComparisonError::Edit { .. }
                )
            }));
        }
    }
}

#[test]
fn cr004_language_changing_rename_without_hunks() {
    let source = "function cost(a,b,c,d,e,f) { return a; }";
    let base = review_scan("cost.php", source);
    let candidate = review_scan("cost.ts", source);
    let report = compare(
        &base,
        &candidate,
        &[PathEdit {
            old_path: Some("cost.php"),
            new_path: Some("cost.ts"),
            hunks: &[],
        }],
    );
    assert_eq!(report.verdict, "review");
    assert!(report.errors.is_empty());
    assert!(report.changes.iter().any(|row| {
        row.status == ChangeStatus::Added
            && row.location.path == "cost.ts"
            && row.metric == "parameters"
            && row.before.is_none()
            && row.after == Some(Measurement::Count(6))
            && row.worsened
    }));
}

#[test]
fn cr004_ambiguity_retains_confirmed_regression() {
    let overloaded = "function overloaded(x: number) { return x; }\nfunction overloaded(x: string) { return x; }";
    let base = review_scan("cost.ts", &format!("{}\n{overloaded}", cost(5)));
    let candidate = review_scan(
        "cost.ts",
        &format!(
            "{}\n{}",
            cost(6),
            overloaded.replacen("return x;", "return -x;", 1)
        ),
    );
    let report = compare(
        &base,
        &candidate,
        &[PathEdit {
            old_path: Some("cost.ts"),
            new_path: Some("cost.ts"),
            hunks: &[hunk((1, 2), (1, 2))],
        }],
    );
    assert_eq!(report.verdict, "unverified");
    assert!(
        report
            .errors
            .iter()
            .any(|error| matches!(error, ComparisonError::Ambiguous { .. }))
    );
    assert!(report.changes.iter().any(|row| {
        row.status == ChangeStatus::Matched
            && row.metric == "parameters"
            && row.before == Some(Measurement::Count(5))
            && row.after == Some(Measurement::Count(6))
            && row.worsened
    }));
}

#[test]
fn cr004_move_from_healthy_base_with_broken_candidate() {
    assert_move_across_broken_edit(false, false);
}

#[test]
fn cr004_move_to_healthy_candidate_with_broken_base() {
    assert_move_across_broken_edit(true, false);
}

#[test]
fn cr004_edited_move_across_broken_edit_is_ambiguous() {
    assert_move_across_broken_edit(false, true);
}

fn assert_move_across_broken_edit(reverse: bool, edited: bool) {
    let healthy = scan(
        &[
            ("shipping.ts", SHIPPING),
            (
                "a.ts",
                "function cost(a,b,c,d,e,f) { return a; } function unrelated(a,b,c,d,e,f) { return e; }",
            ),
            (
                "c.ts",
                if reverse {
                    "function extra(a,b,c,d,e,f) { return 45; }"
                } else {
                    "function extra(a,b,c,d,e) { return 45; }"
                },
            ),
        ],
        Policy::default(),
        None,
    );
    let broken = scan(
        &[
            ("shipping.ts", SHIPPING),
            ("a.ts", "function broken( {"),
            (
                "b.ts",
                if edited {
                    "function cost(a,b,c,d,e,f) { return b; }"
                } else {
                    "function cost(a,b,c,d,e,f) { return a; }"
                },
            ),
            (
                "c.ts",
                if reverse {
                    "function extra(a,b,c,d,e) { return 45; }"
                } else {
                    "function extra(a,b,c,d,e,f) { return 45; }"
                },
            ),
        ],
        Policy::default(),
        None,
    );
    let replace = [hunk((1, 1), (1, 1))];
    let movement = [if reverse {
        hunk((1, 1), (1, 0))
    } else {
        hunk((1, 0), (1, 1))
    }];
    let edits = [
        PathEdit {
            old_path: Some("a.ts"),
            new_path: Some("a.ts"),
            hunks: &replace,
        },
        PathEdit {
            old_path: reverse.then_some("b.ts"),
            new_path: (!reverse).then_some("b.ts"),
            hunks: &movement,
        },
        PathEdit {
            old_path: Some("c.ts"),
            new_path: Some("c.ts"),
            hunks: &replace,
        },
    ];
    let (base, candidate) = if reverse {
        (&broken, &healthy)
    } else {
        (&healthy, &broken)
    };
    let report = compare(base, candidate, &edits);
    let broken_side = if reverse {
        ComparisonSide::Base
    } else {
        ComparisonSide::Candidate
    };
    assert_eq!(report.verdict, "unverified");
    assert!(report.errors.iter().any(|error| matches!(error,
        ComparisonError::Scan { side, message }
            if *side == broken_side && message.contains("a.ts")
    )));
    assert_eq!(
        report.errors.len(),
        if edited { 2 } else { 1 },
        "{:?}",
        report.errors
    );
    assert!(report.changes.iter().any(|row| {
        row.location.path == "c.ts"
            && row.status == ChangeStatus::Matched
            && row.metric == "parameters"
            && row.before == Some(Measurement::Count(5))
            && row.after == Some(Measurement::Count(6))
            && row.worsened
    }));
    let moved: Vec<_> = report
        .changes
        .iter()
        .filter(|row| row.location.path != "c.ts")
        .collect();
    if edited {
        assert!(moved.is_empty());
        assert!(report.errors.iter().any(|error| matches!(error,
            ComparisonError::Ambiguous { function, candidates, .. }
                if function.path == "b.ts" && candidates.len() == 1 && candidates[0].path == "a.ts"
        )));
    } else {
        assert!(moved.iter().any(|row| row.metric == "parameters"
            && row.before == Some(Measurement::Count(6))
            && row.after == Some(Measurement::Count(6))));
        assert!(moved.iter().all(|row| row.status == ChangeStatus::Matched
            && row.location.function.name == "cost"
            && !row.worsened));
    }
}

#[test]
fn cr004_rename_chain_with_broken_candidate() {
    assert_rename_chain_regression(
        &[
            ("a.ts", "function cost(a,b,c,d,e) { return a; }"),
            ("b.ts", "function cost() { return 0; }"),
        ],
        &[
            ("b.ts", "function cost(a,b,c,d,e,f) { return a; }"),
            ("c.ts", "function cost( {"),
        ],
        ComparisonSide::Candidate,
        "c.ts",
        ("a.ts", "b.ts"),
    );
}

#[test]
fn cr004_rename_chain_with_broken_base() {
    assert_rename_chain_regression(
        &[
            ("a.ts", "function cost( {"),
            ("b.ts", "function cost(a,b,c,d,e) { return a; }"),
        ],
        &[
            ("b.ts", "function cost() { return 0; }"),
            ("c.ts", "function cost(a,b,c,d,e,f) { return a; }"),
        ],
        ComparisonSide::Base,
        "a.ts",
        ("b.ts", "c.ts"),
    );
}

fn assert_rename_chain_regression(
    base: &[(&str, &str)],
    candidate: &[(&str, &str)],
    broken_side: ComparisonSide,
    broken_path: &str,
    matched_paths: (&str, &str),
) {
    let base = scan(base, Policy::default(), None);
    let candidate = scan(candidate, Policy::default(), None);
    let hunks = &[hunk((1, 1), (1, 1))];
    let edits = [("a.ts", "b.ts"), ("b.ts", "c.ts")].map(|(old_path, new_path)| PathEdit {
        old_path: Some(old_path),
        new_path: Some(new_path),
        hunks,
    });
    let report = compare(&base, &candidate, &edits);
    assert_eq!(report.verdict, "unverified");
    assert!(
        matches!(
            report.errors.as_slice(),
            [ComparisonError::Scan { side, message }]
                if *side == broken_side && message.contains(broken_path)
        ),
        "{:?}",
        report.errors
    );
    assert!(report.changes.iter().any(|row| {
        row.status == ChangeStatus::Matched
            && row.metric == "parameters"
            && row.before == Some(Measurement::Count(5))
            && row.after == Some(Measurement::Count(6))
            && row.worsened
    }));
    assert!(report.changes.iter().all(|row| {
        row.base_location.map(|location| location.path) == Some(matched_paths.0)
            && row.location.path == matched_paths.1
    }));
}

#[test]
fn cr004_nested_native_scans() {
    let base = review_scan("src/cost.ts", &cost(5));
    let native = std::path::Path::new("src").join("cost.ts");
    assert!(
        base.files
            .iter()
            .any(|file| file.path == native.to_str().unwrap())
    );
    assert_eq!(compare(&base, &base, &[]).verdict, "continue");

    let hunks = [hunk((1, 1), (1, 1))];
    let edits = [PathEdit {
        old_path: Some("src/cost.ts"),
        new_path: Some("lib/cost.ts"),
        hunks: &hunks,
    }];
    let candidate = review_scan("lib/cost.ts", &cost(6));
    let report = compare(&base, &candidate, &edits);
    assert_eq!(report.verdict, "review");
    assert!(
        report
            .changes
            .iter()
            .any(|row| row.status == ChangeStatus::Matched && row.worsened)
    );

    let incomplete = scan(
        &[
            ("shipping.ts", SHIPPING),
            ("lib/cost.ts", &cost(6)),
            ("src/broken.ts", "function ok( {"),
        ],
        Policy::default(),
        None,
    );
    let report = compare(
        &base,
        &incomplete,
        &[
            edits[0],
            PathEdit {
                old_path: None,
                new_path: Some("src/broken.ts"),
                hunks: &[hunk((1, 0), (1, 1))],
            },
        ],
    );
    assert_eq!(report.verdict, "unverified");
    assert!(matches!(
        report.errors.as_slice(),
        [ComparisonError::Scan { .. }]
    ));
    assert!(
        report
            .changes
            .iter()
            .any(|row| row.status == ChangeStatus::Matched && row.worsened)
    );
}

#[test]
fn cr004_report_version_mismatch() {
    let base = review_scan("cost.ts", &cost(5));
    let mut candidate = review_scan("cost.ts", &cost(5));
    candidate.version = "different";
    let report = compare(&base, &candidate, &[]);
    assert_eq!(report.verdict, "unverified");
    assert!(matches!(
        report.errors.as_slice(),
        [ComparisonError::Incompatible { field: "engine" }]
    ));
}

#[cfg(unix)]
#[test]
fn cr004_unix_literal_filenames() {
    for path in [
        "src/cost:legacy.ts",
        "src/cost: legacy.ts",
        r"src/cost\legacy.ts",
    ] {
        let snapshot = |count, source: &str| {
            scan(
                &[("cost.ts", &cost(count)), (path, source)],
                Policy::default(),
                None,
            )
        };
        let base = snapshot(5, &cost(5));
        let candidate = snapshot(6, &cost(6));
        let empty = compare(&base, &base, &[]);
        let hunks = [hunk((1, 1), (1, 1))];
        let cost_edit = PathEdit {
            old_path: Some("cost.ts"),
            new_path: Some("cost.ts"),
            hunks: &hunks,
        };
        let literal_edit = PathEdit {
            old_path: Some(path),
            new_path: Some(path),
            hunks: &hunks,
        };
        let changed = compare(&base, &candidate, &[cost_edit, literal_edit]);
        let broken = snapshot(6, "function legacy( {");
        let incomplete = compare(&base, &broken, &[cost_edit, literal_edit]);

        assert_eq!(empty.verdict, "continue", "{path}: {:?}", empty.errors);
        assert!(empty.changes.is_empty());
        assert_eq!(changed.verdict, "review", "{path}: {:?}", changed.errors);
        assert!(changed.changes.iter().any(|row| {
            row.location.path == path
                && row.status == ChangeStatus::Matched
                && row.metric == "parameters"
                && row.before == Some(Measurement::Count(5))
                && row.after == Some(Measurement::Count(6))
                && row.worsened
        }));
        assert_eq!(incomplete.verdict, "unverified");
        assert!(matches!(
            incomplete.errors.as_slice(),
            [ComparisonError::Scan { side: ComparisonSide::Candidate, message }]
                if message.strip_prefix(path).is_some_and(|detail| detail.starts_with(": "))
        ));
        for report in [changed, incomplete] {
            assert!(report.changes.iter().any(|row| {
                row.location.path == "cost.ts" && row.metric == "parameters" && row.worsened
            }));
        }
    }

    let base = review_scan(r"src/cost\legacy.ts", &cost(5));
    let wrong = PathEdit {
        old_path: Some("src/cost/legacy.ts"),
        new_path: Some("src/cost/legacy.ts"),
        hunks: &[],
    };
    let report = compare(&base, &base, &[wrong]);
    assert!(matches!(
        report.errors.as_slice(),
        [
            ComparisonError::Path {
                reason: "path is missing from the scan",
                ..
            },
            ComparisonError::Path {
                reason: "path is missing from the scan",
                ..
            }
        ]
    ));
}

#[cfg(unix)]
#[test]
fn cr004_unix_omission_does_not_match_path_prefix() {
    let short = "src/cost.ts";
    let long = "src/cost.ts: legacy.ts";
    let base = review_scan(short, &cost(5));
    let candidate = review_scan(long, "function legacy( {");
    let edits = [
        PathEdit {
            old_path: Some(short),
            new_path: Some(short),
            hunks: &[hunk((1, 1), (1, 1))],
        },
        PathEdit {
            old_path: None,
            new_path: Some(long),
            hunks: &[hunk((1, 0), (1, 1))],
        },
    ];
    let report = compare(&base, &candidate, &edits);
    assert!(matches!(
        report.errors.as_slice(),
        [
            ComparisonError::Scan { .. },
            ComparisonError::Path {
                side: ComparisonSide::Candidate,
                path,
                reason: "path is missing from the scan",
            },
        ] if path == short
    ));
}

#[test]
fn cr004_b26_move_requires_intact_declaration_to_resolve_competition() {
    for (name, parameters, intact) in [
        ("retired", "a,b,c,d,e,f,g", false),
        ("cost", "a,b,c,d,e,f,g", false),
        ("cost", "b,a,c,d,e,f", false),
        ("cost", "a,b,c,d,e,f", true),
    ] {
        let source = format!(
            "function {name}({parameters}) {{ return 1; }}\nfunction cost(a,b,c,d,e) {{ return 2; }}"
        );
        let a = review_scan("a.ts", &source);
        let b = review_scan("b.ts", "function cost(a,b,c,d,e,f) { return 1; }");
        for reverse in [false, true] {
            let (base, candidate, from, to, deleted, added) = if reverse {
                (&b, &a, "b.ts", "a.ts", 1, 2)
            } else {
                (&a, &b, "a.ts", "b.ts", 2, 1)
            };
            let report = compare(
                base,
                candidate,
                &[
                    PathEdit {
                        old_path: Some(from),
                        new_path: None,
                        hunks: &[hunk((1, deleted), (1, 0))],
                    },
                    PathEdit {
                        old_path: None,
                        new_path: Some(to),
                        hunks: &[hunk((1, 0), (1, added))],
                    },
                ],
            );
            if intact {
                assert_eq!(report.verdict, "continue");
                assert!(report.errors.is_empty());
                assert!(
                    report
                        .changes
                        .iter()
                        .any(|row| row.status == ChangeStatus::Matched
                            && row.metric == "parameters"
                            && row.before == Some(Measurement::Count(6))
                            && row.after == Some(Measurement::Count(6)))
                );
                continue;
            }

            assert_eq!(
                report.verdict, "unverified",
                "{name}({parameters}), reverse={reverse}"
            );
            assert!(report.changes.is_empty());
            assert_eq!(report.errors.len(), 3);
            let (a_side, b_side) = if reverse {
                (ComparisonSide::Candidate, ComparisonSide::Base)
            } else {
                (ComparisonSide::Base, ComparisonSide::Candidate)
            };
            for (line, origin) in [(1, name), (2, "cost")] {
                assert!(report.errors.iter().any(|error| matches!(error,
                    ComparisonError::Ambiguous { side, function, candidates, .. }
                        if *side == a_side && function.path == "a.ts"
                            && function.function.line == line && function.function.name == origin
                            && matches!(candidates.as_slice(), [peer] if peer.path == "b.ts")
                )));
            }
            assert!(report.errors.iter().any(|error| matches!(error,
                ComparisonError::Ambiguous { side, function, candidates, .. }
                    if *side == b_side && function.path == "b.ts"
                        && candidates.iter().map(|peer| (peer.path, peer.function.line))
                            .eq([("a.ts", 1), ("a.ts", 2)])
            )));
        }
    }
}

#[test]
fn cr004_b26_intact_inner_move_requires_same_external_owner() {
    for declaration in [
        "const OWNER = function inner(PARAMS) { return BODY; };",
        "const OWNER = { inner(PARAMS) { return BODY; } };",
        "class OWNER { inner(PARAMS) { return BODY; } }",
        "function OWNER() { function inner(PARAMS) { return BODY; } }",
        "namespace OWNER { export function inner(PARAMS) { return BODY; } }",
    ] {
        let render = |owner, params, body| {
            declaration
                .replace("OWNER", owner)
                .replace("PARAMS", params)
                .replace("BODY", body)
        };
        let b = review_scan("b.ts", &render("cost", "a,b,c,d,e,f", "1"));
        for owner in ["retired", "cost"] {
            let competitor = if owner == "cost" { "retired" } else { "cost" };
            let source = format!(
                "{}\n{}",
                render(owner, "a,b,c,d,e,f", "1"),
                render(competitor, "a,b,c,d,e", "2")
            );
            let a = review_scan("a.ts", &source);
            for reverse in [false, true] {
                let (base, candidate, from, to, deleted, added, a_side, b_side) = if reverse {
                    (
                        &b,
                        &a,
                        "b.ts",
                        "a.ts",
                        1,
                        2,
                        ComparisonSide::Candidate,
                        ComparisonSide::Base,
                    )
                } else {
                    (
                        &a,
                        &b,
                        "a.ts",
                        "b.ts",
                        2,
                        1,
                        ComparisonSide::Base,
                        ComparisonSide::Candidate,
                    )
                };
                let report = compare(
                    base,
                    candidate,
                    &[
                        PathEdit {
                            old_path: Some(from),
                            new_path: None,
                            hunks: &[hunk((1, deleted), (1, 0))],
                        },
                        PathEdit {
                            old_path: None,
                            new_path: Some(to),
                            hunks: &[hunk((1, 0), (1, added))],
                        },
                    ],
                );
                let context = format!("{declaration}, owner={owner}, reverse={reverse}");
                if owner == "cost" {
                    assert_eq!(report.verdict, "continue", "{context}");
                    assert!(report.errors.is_empty(), "{context}");
                    assert!(
                        report
                            .changes
                            .iter()
                            .any(|row| row.location.function.name == "inner"
                                && row.status == ChangeStatus::Matched
                                && row.metric == "parameters"
                                && row.before == Some(Measurement::Count(6))
                                && row.after == Some(Measurement::Count(6))),
                        "{context}"
                    );
                    continue;
                }

                assert_eq!(report.verdict, "unverified", "{context}");
                for (side, path, line, expected) in [
                    (a_side, "a.ts", 1, &[("b.ts", 1)][..]),
                    (a_side, "a.ts", 2, &[("b.ts", 1)][..]),
                    (b_side, "b.ts", 1, &[("a.ts", 1), ("a.ts", 2)][..]),
                ] {
                    assert!(report.errors.iter().any(|error| matches!(error,
                        ComparisonError::Ambiguous { side: actual, function, candidates, .. }
                            if *actual == side && function.path == path
                                && function.function.line == line && function.function.name == "inner"
                                && candidates.iter().all(|peer| peer.function.name == "inner")
                                && candidates.iter().map(|peer| (peer.path, peer.function.line))
                                    .eq(expected.iter().copied())
                    )), "{context}, {path}:{line}");
                }
            }
        }
    }
}

#[test]
fn cr004_b27_multiline_owner_edits_preserve_ambiguity() {
    for wrapper in ["", "{", "if (true) {", "while (true) {", "outer"] {
        check_multiline_owner_edits(wrapper);
    }
}

fn check_multiline_owner_edits(wrapper: &str) {
    let offset = usize::from(!wrapper.is_empty()) + usize::from(wrapper == "outer");
    for declaration in [
        "const OWNER =\nfunction inner(a,b,c,d,e,f) { return 1; };",
        "const OWNER =\n(a,b,c,d,e,f) => { return 1; };",
        "class OWNER {\ninner(a,b,c,d,e,f) { return 1; } }",
        "namespace OWNER {\nexport function inner(a,b,c,d,e,f) { return 1; } }",
    ] {
        let source = |first, second, outer| {
            let declarations = format!(
                "{}\n{}",
                declaration.replace("OWNER", first),
                declaration.replace("OWNER", second)
            );
            match wrapper {
                "" => declarations,
                "outer" => format!("namespace {outer} {{\n{{\n{declarations}\n}}\n}}"),
                _ => format!("{wrapper}\n{declarations}\n}}"),
            }
        };
        let original = source("cost", "retired", "Before");
        let base = review_scan("cost.ts", &original);
        let edit = PathEdit {
            old_path: Some("cost.ts"),
            new_path: Some("cost.ts"),
            hunks: if wrapper == "outer" {
                &[hunk((1, 1), (1, 1))]
            } else {
                &[
                    hunk((1 + offset, 1), (1 + offset, 1)),
                    hunk((3 + offset, 1), (3 + offset, 1)),
                ]
            },
        };
        let shifted = review_scan("cost.ts", &format!("// Header\n{original}"));
        let report = compare(
            &base,
            &shifted,
            &[PathEdit {
                hunks: &[hunk((1, 0), (1, 1))],
                ..edit
            }],
        );
        assert_eq!(report.verdict, "continue", "{declaration}");
        assert!(report.errors.is_empty(), "{declaration}");
        assert!(report.changes.is_empty(), "{declaration}");

        let duplicates = source("cost", "cost", "Before");
        let before = review_scan("cost.ts", &format!("// Base\n{duplicates}"));
        let after = review_scan("cost.ts", &format!("// Candidate\n{duplicates}"));
        let report = compare(
            &before,
            &after,
            &[PathEdit {
                hunks: &[hunk((1, 1), (1, 1))],
                ..edit
            }],
        );
        assert_eq!(report.verdict, "continue", "{declaration}");
        assert!(report.errors.is_empty(), "{declaration}");
        assert!(report.changes.is_empty(), "{declaration}");

        let after = review_scan("cost.ts", &format!("{original}\n// Unrelated"));
        let report = compare(
            &base,
            &after,
            &[PathEdit {
                hunks: &[hunk(
                    (original.lines().count() + 1, 0),
                    (original.lines().count() + 1, 1),
                )],
                ..edit
            }],
        );
        assert_eq!(report.verdict, "continue", "{wrapper}, {declaration}");
        assert!(report.errors.is_empty());
        assert!(report.changes.is_empty());

        let renamed = if wrapper == "outer" {
            source("cost", "retired", "After")
        } else {
            source("first", "second", "Before")
        };
        let renamed = review_scan("cost.ts", &renamed);
        let report = compare(&base, &renamed, &[edit]);
        assert_eq!(report.verdict, "unverified", "{wrapper}, {declaration}");
        assert_eq!(report.errors.len(), 4, "{declaration}");
        assert!(report.changes.is_empty(), "{declaration}");
        for side in [ComparisonSide::Base, ComparisonSide::Candidate] {
            for line in [2 + offset, 4 + offset] {
                assert!(
                    report.errors.iter().any(|error| matches!(error,
                        ComparisonError::Ambiguous { side: actual, function, candidates, .. }
                            if *actual == side && function.path == "cost.ts"
                                && function.function.line == line
                                && candidates.iter().map(|peer| (peer.path, peer.function.line))
                                    .eq([("cost.ts", 2 + offset), ("cost.ts", 4 + offset)])
                    )),
                    "{declaration}, {side:?}, line {line}: {:?}",
                    report.errors
                );
            }
        }
    }
}

#[test]
fn cr004_b27_unresolved_binding_target_edits_preserve_ambiguity() {
    for extension in ["ts", "tsx", "js"] {
        for (prefix, function, suffix) in [
            (
                "const [OWNER = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "}] = [];",
            ),
            (
                "const {OWNER = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "}} = {};",
            ),
            (
                "const { key: OWNER = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "}} = {};",
            ),
            (
                "const { OWNER: local = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "}} = {};",
            ),
            (
                "function outer(OWNER = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "}) {}",
            ),
            (
                "const [OWNER, local = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "}] = [];",
            ),
            (
                "const { run: OWNER } = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
            ),
            (
                "const [OWNER] = [",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "];",
            ),
            (
                "const obj = { [OWNER]:",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "};",
            ),
            (
                "obj.OWNER =",
                "function inner(a,b,c,d,e,f) { return 1; }",
                ";",
            ),
            (
                "class C { OWNER =",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "; }",
            ),
        ] {
            let path = format!("cost.{extension}");
            let context = format!("{path}, {prefix}");
            let source = |first, second| {
                let first = prefix.replace("OWNER", first);
                let second = prefix.replace("OWNER", second);
                format!("{{\n{first}\n{function}\n{suffix}\n{second}\n{function}\n{suffix}\n}}")
            };
            let original = source("cost", "retired");
            let base = review_scan(&path, &original);
            let edit = PathEdit {
                old_path: Some(&path),
                new_path: Some(&path),
                hunks: &[hunk((2, 1), (2, 1)), hunk((5, 1), (5, 1))],
            };
            let spaced = review_scan(&path, &source(" cost ", " retired "));
            let shifted = review_scan(&path, &format!("// Header\n{original}"));
            for (spacing_only, candidate, edits) in [
                (true, &spaced, edit),
                (
                    false,
                    &shifted,
                    PathEdit {
                        hunks: &[hunk((1, 0), (1, 1))],
                        ..edit
                    },
                ),
            ] {
                let report = compare(&base, candidate, &[edits]);
                if spacing_only && prefix.starts_with("function outer") {
                    assert!(
                        report.errors.iter().all(|error| matches!(error,
                            ComparisonError::Ambiguous { function, .. }
                                if function.function.name == "outer"
                        )),
                        "{context}: {:?}",
                        report.errors
                    );
                } else {
                    assert_eq!(report.verdict, "continue", "{context}");
                    assert!(report.errors.is_empty(), "{context}");
                }
                assert!(report.changes.is_empty(), "{context}");
            }

            let renamed = review_scan(&path, &source("first", "second"));
            let report = compare(&base, &renamed, &[edit]);
            if prefix.starts_with("const [OWNER,") {
                assert_eq!(report.verdict, "continue", "{context}");
                assert!(report.errors.is_empty(), "{context}");
                assert!(report.changes.is_empty(), "{context}");
                continue;
            }

            let function_name = if function.starts_with("run") {
                "run"
            } else {
                "inner"
            };
            assert_eq!(report.verdict, "unverified", "{context}");
            if !prefix.starts_with("function outer") {
                assert_eq!(report.errors.len(), 4, "{context}");
            }
            assert!(report.changes.is_empty(), "{context}");
            for side in [ComparisonSide::Base, ComparisonSide::Candidate] {
                for line in [3, 6] {
                    assert!(
                        report.errors.iter().any(|error| matches!(error,
                            ComparisonError::Ambiguous { side: actual, function, candidates, .. }
                                if *actual == side && function.path == path
                                    && function.function.name == function_name
                                    && function.function.line == line
                                    && candidates.iter().all(|peer| peer.function.name == function_name)
                                    && candidates.iter().map(|peer| (peer.path, peer.function.line))
                                        .eq([(path.as_str(), 3), (path.as_str(), 6)])
                        )),
                        "{context}, {side:?}, line {line}: {:?}",
                        report.errors
                    );
                }
            }
        }
    }
}

#[test]
fn cr004_b27_rhs_destructuring_selects_the_function_binding() {
    for extension in ["js", "ts", "tsx"] {
        let path = format!("cost.{extension}");
        let mut cases = vec![
            (
                "const {",
                "run: local, ...rest",
                "} = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
            ),
            (
                "const { ns: {",
                "run: local, ...rest",
                "}, ...remaining } = { ns: {",
                "run(a,b,c,d,e,f) { return 1; }",
                "} };",
            ),
            (
                "const {",
                "run: local",
                "} = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
            ),
            (
                "const {",
                "run: local",
                "} = {",
                "run: function inner(a,b,c,d,e,f) { return 1; }",
                "};",
            ),
            (
                "const [",
                "local",
                "] = [null,",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "];",
            ),
            (
                "const { ns: [",
                "local",
                "] } = { ns: [null,",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "] };",
            ),
            (
                "const [",
                ",local",
                "] = [null,,",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "];",
            ),
            (
                "const {",
                r#""run": local"#,
                "} = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
            ),
            (
                "const {",
                "run: local",
                "} = {",
                r#""run"(a,b,c,d,e,f) { return 1; }"#,
                "};",
            ),
            (
                "const { ns: [",
                "local",
                "] = [] } = { ns: [null,",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "] };",
            ),
        ];
        cases.extend([
            (
                "const {",
                " 1: local",
                "} = [\n undefined,",
                " function inner(a,b,c,d,e,f) { return 1; }",
                "];",
            ),
            (
                "const {",
                "'2': [local]",
                "} = [, , [",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "], ...tail];",
            ),
            (
                "const {",
                "['run']: local, ...rest",
                "} = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
            ),
            (
                "const {",
                "run: local",
                "} = {",
                "[`run`](a,b,c,d,e,f) { return 1; }",
                "};",
            ),
        ]);
        if extension != "js" {
            cases.push((
                "const {",
                "run: local",
                "} = ({",
                "run(a,b,c,d,e,f) { return 1; }",
                "} as const)!;",
            ));
            cases.push((
                "const {",
                "run: local",
                "} = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "} satisfies Record<string, unknown>;",
            ));
        }
        if extension == "ts" {
            cases.push((
                "const {",
                "run: local",
                "} = <Record<string, unknown>>{",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
            ));
        }
        let function = "function inner(a,b,c,d,e,f) { return 1; }";
        let unresolved = [
            ("const {", "1: local", "} = [...items,", function, "];"),
            ("const {", "[key]: local", "} = [undefined,", function, "];"),
            (
                "const [",
                ",local",
                "] = {",
                "1: function inner(a,b,c,d,e,f) { return 1; }",
                "};",
            ),
        ];
        let cases = cases
            .into_iter()
            .map(|case| (case, true))
            .chain(unresolved.into_iter().map(|case| (case, false)));
        for ((opening, binding, initializer, function, closing), resolved) in cases {
            let prefixes = if initializer.starts_with("} = [") {
                &[" 0: ", r#" "01": "#][..]
            } else if matches!(opening, "const {" | "const { ns: {") {
                &[
                    "",
                    r#"["other"]: "#,
                    "[42]: ",
                    "[`other`]: ",
                    "[('other' /* key */)]: ",
                    r#"["\u006fther"]: "#,
                ][..]
            } else {
                &[""][..]
            };
            for prefix in prefixes {
                let source = |sibling: &str, binding: &str| {
                    format!(
                        "{opening}\n{prefix}{sibling},\n{binding}\n{initializer}\n{function}\n{closing}\n"
                    )
                };
                let base = review_scan(&path, &source("other = 1", binding));
                let sibling_verdict = if resolved { "continue" } else { "unverified" };
                for (sibling, local, line, verdict) in [
                    ("other = 2", binding.to_owned(), 2, sibling_verdict),
                    ("sibling = 1", binding.to_owned(), 2, sibling_verdict),
                    (" other  =  1 ", binding.to_owned(), 2, "continue"),
                    (
                        "other = 1",
                        binding.replace("local", " local "),
                        3,
                        "continue",
                    ),
                    (
                        "other = 1",
                        binding.replace("local", "renamed"),
                        3,
                        "unverified",
                    ),
                ] {
                    let candidate = review_scan(&path, &source(sibling, &local));
                    let report = compare(
                        &base,
                        &candidate,
                        &[PathEdit {
                            old_path: Some(&path),
                            new_path: Some(&path),
                            hunks: &[hunk((line, 1), (line, 1))],
                        }],
                    );
                    let context = format!(
                        "{path}, {opening}, {binding}, {function}, {prefix}{sibling}, {local}"
                    );
                    assert_eq!(report.verdict, verdict, "{context}: {:?}", report.errors);
                    assert!(report.changes.is_empty(), "{context}");
                    if verdict == "continue" {
                        assert!(report.errors.is_empty(), "{context}");
                    } else {
                        assert_eq!(report.errors.len(), 2, "{context}");
                        for side in [ComparisonSide::Base, ComparisonSide::Candidate] {
                            assert!(
                                report.errors.iter().any(|error| matches!(error,
                                    ComparisonError::Ambiguous { side: actual, function, .. }
                                        if *actual == side && function.path == path
                                            && function.function.line == 5 + initializer.matches('\n').count()
                                )),
                                "{context}, {side:?}: {:?}",
                                report.errors
                            );
                        }
                    }
                }
            }
        }
        for (opening, initializer, function, closing, verdict) in [
            (
                "const {",
                "} = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
                "continue",
            ),
            (
                "const [",
                "] = [null,",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "];",
                "continue",
            ),
            (
                "const {",
                ", [key]: local } = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
                "unverified",
            ),
            (
                "const {",
                ", [`r${suffix}`]: local } = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
                "unverified",
            ),
            (
                "const {",
                ", [getKey()]: local } = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
                "unverified",
            ),
            (
                "const {",
                ", [(key)]: local } = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
                "unverified",
            ),
            (
                "const {",
                ", ...rest } = {",
                "run(a,b,c,d,e,f) { return 1; }",
                "};",
                "unverified",
            ),
            (
                "const [",
                "] = [...items,",
                "function inner(a,b,c,d,e,f) { return 1; }",
                "];",
                "unverified",
            ),
        ] {
            let source = |sibling: &str| {
                format!(
                    "{opening}
{sibling}
{initializer}
{function}
{closing}
"
                )
            };
            let base = review_scan(&path, &source("other = 1"));
            for sibling in ["other = 2", "sibling = 1"] {
                let candidate = review_scan(&path, &source(sibling));
                let report = compare(
                    &base,
                    &candidate,
                    &[PathEdit {
                        old_path: Some(&path),
                        new_path: Some(&path),
                        hunks: &[hunk((2, 1), (2, 1))],
                    }],
                );
                assert_eq!(
                    report.verdict, verdict,
                    "{path}, {initializer}, {function}, {sibling}: {:?}",
                    report.errors
                );
                assert!(report.changes.is_empty());
            }
        }
    }
}

#[test]
fn cr004_b27_initializer_functions_project_through_defaults() {
    for extension in ["js", "ts", "tsx"] {
        let path = format!("cost.{extension}");
        for (opening, target, closing, renamed) in [
            ("const {", "run: local", "} = {", "run: changed"),
            ("const {", "run", "} = {", "run: changed"),
            ("const [", "local", "] = [", "changed"),
            (
                "const { ns: {",
                "run: local",
                "} } = { ns: {",
                "run: changed",
            ),
            ("({", "run: obj.local", "} = {", "run: obj.changed"),
        ] {
            let (function, end) = match opening {
                "const [" => ("function inner(a,b,c,d,e,f) { return 1; }", "];"),
                "const { ns: {" => ("run(a,b,c,d,e,f) { return 1; }", "} };"),
                "({" => ("run(a,b,c,d,e,f) { return 1; }", "});"),
                _ => ("run(a,b,c,d,e,f) { return 1; }", "};"),
            };
            let scan = |binding: &str| {
                review_scan(
                    &path,
                    &format!("{opening}\n{binding}\n{closing}\n{function}\n{end}\n"),
                )
            };
            let base = scan(&format!("{target} = 1"));
            for (binding, verdict, errors) in [
                (format!("{target} = 2"), "continue", 0),
                (target.to_owned(), "continue", 0),
                (format!("{renamed} = 1"), "unverified", 2),
            ] {
                let candidate = scan(&binding);
                let report = compare(
                    &base,
                    &candidate,
                    &[PathEdit {
                        old_path: Some(&path),
                        new_path: Some(&path),
                        hunks: &[hunk((2, 1), (2, 1))],
                    }],
                );
                let context = format!("{path}, {opening}, {target}, {binding}");
                assert_eq!(report.verdict, verdict, "{context}: {:?}", report.errors);
                assert!(report.changes.is_empty(), "{context}");
                assert_eq!(report.errors.len(), errors, "{context}");
                if errors > 0 {
                    for side in [ComparisonSide::Base, ComparisonSide::Candidate] {
                        assert!(
                            report.errors.iter().any(|error| matches!(error,
                                ComparisonError::Ambiguous { side: actual, function, .. }
                                    if *actual == side && function.path == path
                                        && function.function.line == 4
                            )),
                            "{context}: {:?}",
                            report.errors
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn cr004_b27_static_property_key_spellings() {
    for (path, sibling_key, pattern_key, method_key, sibling_verdict) in [
        ("cost.js", r"['\u006fther']", "run", "run", "continue"),
        ("cost.js", "[0x2a]", "run", "run", "continue"),
        (
            "cost.js",
            r"[`\x6fther`]",
            r"r\u{75}n",
            r"['r\x75n']",
            "continue",
        ),
        (
            "cost.js",
            r#""\nother""#,
            r#"["\uD83D\uDE00"]"#,
            r"[`\u{1f600}`]",
            "continue",
        ),
        ("cost.js", "[0b10_1011]", "[4.2e1]", "[0o52n]", "continue"),
        ("cost.js", "[0o53]", "[0x2A]", "[0b10_1010]", "continue"),
        (
            "cost.js",
            "[1e-7]",
            "'18446744073709551616'",
            "[0x1_0000_0000_0000_0000n]",
            "continue",
        ),
        ("cost.js", "[42n]", "'0.5'", "[5e-1]", "continue"),
        (
            "cost.ts",
            "[('other' as const)!]",
            "['run' satisfies string]",
            "run",
            "continue",
        ),
        ("cost.js", "[true]", "run", "run", "continue"),
        ("cost.js", "[false]", "run", "run", "continue"),
        ("cost.js", "[null]", "run", "run", "continue"),
        ("cost.js", "other", "[true]", "'true'", "continue"),
        ("cost.js", "other", "'false'", "[false]", "continue"),
        ("cost.js", "other", "[null]", "'null'", "continue"),
        ("cost.js", "[undefined]", "run", "run", "unverified"),
        ("cost.js", "[NaN]", "run", "run", "unverified"),
        ("cost.js", "[Infinity]", "run", "run", "unverified"),
        ("cost.js", "[key]", "run", "run", "unverified"),
        ("cost.js", "[key()]", "run", "run", "unverified"),
        ("cost.js", "[`oth${key}er`]", "run", "run", "unverified"),
        (
            "cost.js",
            "[42.000000000000001]",
            "run",
            "run",
            "unverified",
        ),
        ("cost.js", "[9007199254740993]", "run", "run", "unverified"),
        ("cost.js", r"['r\x75n']", "run", "run", "unverified"),
    ] {
        let source = |sibling: &str, local: &str| {
            format!(
                "const {{\n{sibling_key}: {sibling},\n{pattern_key}: {local}, ...rest\n}} = {{\n{method_key}(a,b,c,d,e,f) {{ return 1; }}\n}};\n"
            )
        };
        let base = review_scan(path, &source("other = 1", "local"));
        for (sibling, local, line, verdict) in [
            ("other = 2", "local", 2, sibling_verdict),
            ("renamed = 1", "local", 2, sibling_verdict),
            ("other = 1", "renamed", 3, "unverified"),
        ] {
            let candidate = review_scan(path, &source(sibling, local));
            let report = compare(
                &base,
                &candidate,
                &[PathEdit {
                    old_path: Some(path),
                    new_path: Some(path),
                    hunks: &[hunk((line, 1), (line, 1))],
                }],
            );
            let context = (path, sibling_key, pattern_key, method_key, line);
            assert_eq!(report.verdict, verdict, "{context:?}: {:?}", report.errors);
            assert!(report.changes.is_empty(), "{context:?}");
            assert_eq!(
                report.errors.len(),
                if verdict == "continue" { 0 } else { 2 },
                "{context:?}"
            );
        }
    }
}

#[test]
fn cr075_untouched_overloads_follow_a_rename_and_multiple_hunks() {
    let policy = Policy {
        max_crap: Some(1),
        ..Policy::default()
    };
    let overloads =
        "function cost(x: number) { return x; }\nfunction cost(x: string) { return x; }\n";
    let base = scan(
        &[("cost.ts", &format!("// old\n{overloads}"))],
        policy.clone(),
        Some("SF:cost.ts\nDA:2,0\nDA:3,1\nend_of_record\n"),
    );
    let moved = overloads.replace("}\nfunction", "}\n// added\n// more\nfunction");
    let candidate = scan(
        &[("moved.ts", &moved)],
        policy,
        Some("SF:moved.ts\nDA:1,0\nDA:4,0\nend_of_record\n"),
    );
    let edits = [PathEdit {
        old_path: Some("cost.ts"),
        new_path: Some("moved.ts"),
        hunks: &[hunk((1, 1), (1, 0)), hunk((3, 0), (2, 2))],
    }];
    let report = compare(&base, &candidate, &edits);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.verdict, "review");
    let [row] = report.changes.as_slice() else {
        panic!("Expected one coverage regression");
    };
    let old = row.base_location.unwrap();
    assert_eq!((old.path, old.function.line), ("cost.ts", 3));
    assert_eq!((row.location.path, row.line), ("moved.ts", 4));
    assert_eq!(row.status, ChangeStatus::Matched);
    assert_eq!(row.metric, "crap");
    assert!(row.worsened);
}

#[test]
fn cr075_coverage_pairs_preserve_ambiguity_for_edited_callbacks() {
    let policy = Policy {
        max_crap: Some(1),
        ..Policy::default()
    };
    let base = scan(
        &[("cost.ts", "call(() => 1);\ncall(() => 1);\n")],
        policy.clone(),
        Some("SF:cost.ts\nDA:1,1\nDA:2,1\nend_of_record\n"),
    );
    let candidate = scan(
        &[("cost.ts", "call(() => 2);\ncall(() => 1);\n")],
        policy,
        Some("SF:cost.ts\nDA:1,1\nDA:2,0\nend_of_record\n"),
    );
    let report = compare(
        &base,
        &candidate,
        &[first_line_edit(&[hunk((1, 1), (1, 1))])],
    );
    assert_eq!(report.verdict, "unverified");
    assert_eq!(report.errors.len(), 2);
    for error in &report.errors {
        let ComparisonError::Ambiguous {
            function,
            candidates,
            total,
            ..
        } = error
        else {
            panic!("{error}");
        };
        assert_eq!(function.function.line, 1);
        assert_eq!(*total, 1);
        assert!(matches!(candidates.as_slice(), [peer] if peer.function.line == 1));
    }
    let [row] = report.changes.as_slice() else {
        panic!("Expected one coverage regression");
    };
    assert_eq!((row.metric, row.line), ("crap", 2));
    assert!(row.worsened);
}

#[test]
fn cr086_coverage_follows_repeated_callbacks_after_a_method_becomes_static() {
    let policy = Policy {
        max_crap: Some(1),
        ..Policy::default()
    };
    let source = "class A { slot() {\nuse(x => x);\nuse(x => x);\n} }\n";
    let base = scan(
        &[("cost.ts", source)],
        policy.clone(),
        Some("SF:cost.ts\nDA:1,1\nDA:2,1\nDA:3,1\nend_of_record\n"),
    );
    let candidate = scan(
        &[("cost.ts", &source.replace("slot", "static slot"))],
        policy,
        Some("SF:cost.ts\nDA:1,1\nDA:2,1\nDA:3,0\nend_of_record\n"),
    );
    let report = compare(
        &base,
        &candidate,
        &[first_line_edit(&[hunk((1, 1), (1, 1))])],
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let mut callbacks = Vec::new();
    for row in &report.changes {
        if row.location.function.name == "<anonymous>" && row.worsened {
            callbacks.push((
                row.metric,
                row.base_location.unwrap().function.line,
                row.line,
            ));
        }
    }
    assert_eq!(callbacks, [("crap", 3, 3)]);
}
