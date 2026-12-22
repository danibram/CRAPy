//! Purpose: Check the locations, counts and messages for unresolved comparisons.
//! Invariants: Overlapping evidence counts once and the sample follows source order.
//! Verify: cargo test --locked --test compare report::ambiguity

use super::{compare, first_line_edit, hunk, scan};
use crapy::{ComparisonError, ComparisonSide, FunctionMatch, Policy, match_functions};

#[test]
fn cr075_counts_distinct_matches_before_sampling_both_sides() {
    let old = "function run() { return 1; }\n".repeat(20);
    let new = format!("function other() {{ return 1; }}\n{old}");
    let base = scan(&[("cost.ts", &old)], Policy::default(), None);
    let candidate = scan(&[("cost.ts", &new)], Policy::default(), None);
    let changes = compare(
        &base,
        &candidate,
        &[first_line_edit(&[hunk((1, 20), (1, 21))])],
    );
    assert!(changes.errors.is_empty());
    assert_eq!(changes.unmatched.len(), 41);
    let matches = match_functions(&base.files, &candidate.files, &[]);
    assert_eq!(matches.len(), changes.unmatched.len());
    for (message, full) in changes.unmatched.iter().zip(matches) {
        let ComparisonError::Ambiguous {
            side,
            candidates,
            total,
            ..
        } = message
        else {
            panic!("{message}");
        };
        let FunctionMatch::Unverified {
            candidates: all, ..
        } = full
        else {
            panic!("Expected an unresolved match");
        };
        let expected = if *side == ComparisonSide::Base {
            21
        } else {
            20
        };
        assert_eq!(*total, expected);
        assert_eq!(all.len(), expected);
        assert_eq!(candidates.len(), 20);
        for (index, site) in candidates.iter().enumerate() {
            assert_eq!(site.function.line, index + 1);
            assert!(std::ptr::eq(site.function, all[index].function));
        }
    }
    assert_eq!(
        changes.unmatched[0].to_string(),
        "cost.ts:1 The function run in the base has 21 possible matches in the candidate, including cost.ts:1, cost.ts:2, cost.ts:3."
    );
}

#[test]
fn cr075_one_possible_match_can_still_be_ambiguous() {
    let base = scan(&[("cost.ts", "call(() => 1);\n")], Policy::default(), None);
    let candidate = scan(&[("cost.ts", "call(() => 2);\n")], Policy::default(), None);
    let changes = compare(
        &base,
        &candidate,
        &[first_line_edit(&[hunk((1, 1), (1, 1))])],
    );
    assert_eq!(
        changes.unmatched[1].to_string(),
        "cost.ts:1 The unnamed function in the candidate has 1 possible match in the base at cost.ts:1."
    );
    let ComparisonError::Ambiguous { function, .. } = changes.unmatched[1] else {
        panic!("Expected an unresolved callback");
    };
    let missing = ComparisonError::MissingMeasurement {
        side: ComparisonSide::Candidate,
        function,
        metric: "crap",
    };
    assert_eq!(
        missing.to_string(),
        "cost.ts:1 The unnamed function in the candidate has no crap measurement."
    );
}

#[test]
fn cr090_only_the_callback_above_the_crap_limit_blocks() {
    let policy = Policy {
        max_crap: Some(1),
        ..Policy::default()
    };
    let base = scan(
        &[("cost.ts", "call(() => 1);\ncall(() => 2);\n")],
        policy.clone(),
        Some("SF:cost.ts\nDA:1,0\nDA:2,1\nend_of_record\n"),
    );
    let candidate = scan(
        &[("cost.ts", "call(() => 3);\ncall(() => 4);\n")],
        policy,
        Some("SF:cost.ts\nDA:1,1\nDA:2,0\nend_of_record\n"),
    );
    let report = compare(
        &base,
        &candidate,
        &[first_line_edit(&[hunk((1, 2), (1, 2))])],
    );
    assert_eq!(report.verdict, "unverified");
    assert!(report.changes.is_empty());
    assert!(matches!(
        report.errors.as_slice(),
        [ComparisonError::Ambiguous { side: ComparisonSide::Candidate, function, total: 2, .. }]
            if function.function.line == 2
    ));
    assert_eq!(report.unmatched.len(), 3);
    assert!(matches!(
        report.unmatched[2],
        ComparisonError::Ambiguous { side: ComparisonSide::Candidate, function, total: 2, .. }
            if function.function.line == 1
    ));
}

#[test]
fn cr075_other_errors_identify_the_problem() {
    use ComparisonError::{Edit, Hunk, Incompatible, Path, Scan};
    use ComparisonSide::{Base, Candidate};
    let cases = [
        (
            Incompatible { field: "engine" },
            "The base and candidate scans have incompatible engine settings.",
        ),
        (
            Scan {
                side: Candidate,
                message: "a.js: parse error".into(),
            },
            r#"The candidate scan reported "a.js: parse error"."#,
        ),
        (
            Path {
                side: Base,
                path: "a.js".into(),
                reason: "duplicate scan path",
            },
            r#"The base scan rejected "a.js" with the error "duplicate scan path"."#,
        ),
        (
            Edit {
                old_path: None,
                new_path: None,
                reason: "an edit needs at least one path",
            },
            "Cannot compare the edit because an edit needs at least one path.",
        ),
        (
            Hunk {
                side: Candidate,
                path: Some("a.js".into()),
                index: 2,
                reason: "a gap outside the file",
            },
            "Hunk 2 in a.js on the candidate side has a gap outside the file.",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected);
    }
}

#[test]
fn cr076_owner_keys_preserve_individual_utf16_units() {
    let old = [crapy::measure_source(
        "a.js",
        r#"const api = { "\uD800": { run() { return 1; } }, "\uD801": {} };"#,
    )
    .unwrap()];
    let new = [crapy::measure_source(
        "a.js",
        r#"const api = { "\uD801": {}, ['\uD800']: { run() { return 2; } } };"#,
    )
    .unwrap()];
    assert!(matches!(
        match_functions(&old, &new, &[]).as_slice(),
        [FunctionMatch::Matched { .. }]
    ));
}

#[test]
fn cr076_duplicate_owner_in_one_revision_prevents_a_match() {
    let old = [crapy::measure_source(
        "a.ts",
        "const api = { 42: { run() { return 1; } }, [0x2an]: {} };",
    )
    .unwrap()];
    let new = [
        crapy::measure_source("a.ts", "const api = { '42': { run() { return 2; } } };").unwrap(),
    ];
    assert!(matches!(
        match_functions(&old, &new, &[]).as_slice(),
        [
            FunctionMatch::Unverified {
                side: ComparisonSide::Base,
                ..
            },
            FunctionMatch::Unverified {
                side: ComparisonSide::Candidate,
                ..
            },
        ]
    ));
}
