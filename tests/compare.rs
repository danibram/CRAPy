//! Purpose: Test comparisons of individual functions and source changes.
//! Invariants: Comparisons preserve raw measurements and report missing evidence.
//! Verify: cargo test --locked --test compare

use crapy::{
    Bound, ComparisonSide, Function, Measurement, MissingMeasurement, Policy, analyze,
    compare_function,
};
use std::fs;

fn function(parameters: usize) -> Function {
    let mut f = Function::default();
    f.name = "cost".into();
    f.line = 10;
    f.parameters = parameters;
    f
}

fn assert_missing(errors: &[MissingMeasurement], expected: &[(ComparisonSide, &str)]) {
    assert_eq!(errors.len(), expected.len());
    for (error, &(side, metric)) in errors.iter().zip(expected) {
        assert_eq!(error.side, side);
        assert_eq!(error.metric, metric);
    }
}

#[test]
fn cr001_analyzed_pair_worsens_at_candidate_line() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("cost.ts");
    let policy = Policy::strict();
    fs::write(&source, "function cost(a, b, c, d, e) { return a; }").unwrap();
    let base = analyze(&source, policy.clone(), None).unwrap();
    fs::write(&source, "\nfunction cost(a, b, c, d, e, f) { return a; }").unwrap();
    let candidate = analyze(&source, policy, None).unwrap();

    assert_eq!(base.verdict, "continue");
    assert_eq!(candidate.verdict, "review");
    let result = compare_function(
        Some(&base.files[0].functions[0]),
        &candidate.files[0].functions[0],
        &candidate.policy,
    )
    .unwrap();
    assert_eq!(result.verdict, "review");
    assert!(result.errors.is_empty());
    assert_eq!(result.worsenings.len(), 1);
    let worsening = &result.worsenings[0];
    assert_eq!(worsening.metric, "parameters");
    assert_eq!(worsening.before, Some(Measurement::Count(5)));
    assert_eq!(worsening.after, Measurement::Count(6));
    assert_eq!(worsening.limit, Measurement::Count(5));
    assert_eq!(worsening.bound, Bound::Max);
    assert_eq!(worsening.line, 2);
}

#[test]
fn cr001_equality_and_improvement_do_not_increase_excess() {
    let policy = Policy::strict();
    for (before, after) in [(4, 5), (5, 5), (6, 6), (7, 6), (6, 4)] {
        let result = compare_function(Some(&function(before)), &function(after), &policy).unwrap();
        assert_eq!(result.verdict, "continue", "{before} to {after}");
        assert!(result.worsenings.is_empty());
        assert!(result.errors.is_empty());
    }
}

#[test]
fn cr001_existing_debt_can_worsen() {
    let result = compare_function(Some(&function(6)), &function(7), &Policy::strict()).unwrap();
    assert_eq!(result.verdict, "review");
    assert_eq!(result.worsenings.len(), 1);
    assert_eq!(result.worsenings[0].before, Some(Measurement::Count(6)));
    assert_eq!(result.worsenings[0].after, Measurement::Count(7));
}

#[test]
fn cr001_improvement_cannot_cancel_another_rule() {
    let mut base = function(5);
    base.nesting = 15;
    let mut candidate = function(5);
    candidate.identical_branches = 1;
    candidate.identical_branch_lines = vec![14];

    let result = compare_function(Some(&base), &candidate, &Policy::default()).unwrap();
    assert_eq!(result.verdict, "review");
    assert_eq!(result.worsenings.len(), 1);
    let worsening = &result.worsenings[0];
    assert_eq!(worsening.metric, "identical_branches");
    assert_eq!(worsening.before, Some(Measurement::Count(0)));
    assert_eq!(worsening.after, Measurement::Count(1));
    assert_eq!(worsening.limit, Measurement::Count(0));
    assert_eq!(worsening.bound, Bound::Max);
    assert_eq!(worsening.line, 14);
}

#[test]
fn cr001_minimum_uses_raw_values() {
    let policy = Policy {
        min_maintainability: Some(80),
        ..Policy::default()
    };
    let mut base = function(5);
    let mut candidate = function(5);
    for (before, after, verdict) in [
        (81.0, 80.0, "continue"),
        (79.9999, 79.9998, "review"),
        (79.9998, 79.9999, "continue"),
        (f64::EPSILON, 0.0, "review"),
    ] {
        base.maintainability = Some(before);
        candidate.maintainability = Some(after);
        let result = compare_function(Some(&base), &candidate, &policy).unwrap();
        assert_eq!(result.verdict, verdict, "{before} to {after}");
        if verdict == "review" {
            assert_eq!(result.worsenings.len(), 1);
            let worsening = &result.worsenings[0];
            assert_eq!(worsening.metric, "maintainability");
            assert_eq!(worsening.before, Some(Measurement::Value(before)));
            assert_eq!(worsening.after, Measurement::Value(after));
            assert_eq!(worsening.limit, Measurement::Value(80.0));
            assert_eq!(worsening.bound, Bound::Min);
            assert_eq!(worsening.line, candidate.line);
        } else {
            assert!(result.worsenings.is_empty());
        }
    }
}

#[test]
fn cr001_missing_required_data_takes_precedence_on_either_side() {
    let policy = Policy {
        max_crap: Some(5),
        ..Policy::strict()
    };
    let mut base = function(5);
    let mut candidate = function(6);
    let missing_base = (ComparisonSide::Base, "crap");
    let missing_candidate = (ComparisonSide::Candidate, "crap");
    for (before, after, expected) in [
        (None, Some(9.0), &[missing_base][..]),
        (Some(4.0), None, &[missing_candidate][..]),
        (None, None, &[missing_base, missing_candidate][..]),
    ] {
        base.crap = before;
        candidate.crap = after;
        let result = compare_function(Some(&base), &candidate, &policy).unwrap();
        assert_eq!(result.verdict, "unverified");
        assert_eq!(result.worsenings.len(), 1);
        assert_eq!(result.worsenings[0].metric, "parameters");
        assert_missing(&result.errors, expected);
    }
}

#[test]
fn cr001_nonfinite_base_measurement_is_missing() {
    let policy = Policy {
        max_crap: Some(5),
        ..Policy::default()
    };
    let mut base = function(5);
    let mut candidate = function(5);
    candidate.crap = Some(9.0);

    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        base.crap = Some(value);
        let result = compare_function(Some(&base), &candidate, &policy).unwrap();
        assert_eq!(result.verdict, "unverified", "base CRAP {value}");
        assert!(result.worsenings.is_empty());
        assert_missing(&result.errors, &[(ComparisonSide::Base, "crap")]);
    }
}

#[test]
fn cr001_nonfinite_candidate_measurement_is_missing() {
    let policy = Policy {
        max_crap: Some(5),
        ..Policy::default()
    };
    let mut base = function(5);
    let mut candidate = function(5);
    base.crap = Some(4.0);

    for value in [f64::INFINITY, f64::NAN, f64::NEG_INFINITY] {
        candidate.crap = Some(value);
        let result = compare_function(Some(&base), &candidate, &policy).unwrap();
        assert_eq!(result.verdict, "unverified", "candidate CRAP {value}");
        assert!(result.worsenings.is_empty());
        assert_missing(&result.errors, &[(ComparisonSide::Candidate, "crap")]);
    }
}

#[test]
fn cr001_nonfinite_measurements_on_both_sides_take_precedence() {
    let policy = Policy {
        max_crap: Some(5),
        ..Policy::strict()
    };
    let mut base = function(5);
    let mut candidate = function(6);
    base.crap = Some(f64::NEG_INFINITY);
    candidate.crap = Some(f64::NAN);

    let result = compare_function(Some(&base), &candidate, &policy).unwrap();
    assert_eq!(result.verdict, "unverified");
    assert_eq!(result.worsenings.len(), 1);
    assert_eq!(result.worsenings[0].metric, "parameters");
    assert_missing(
        &result.errors,
        &[
            (ComparisonSide::Base, "crap"),
            (ComparisonSide::Candidate, "crap"),
        ],
    );
}

#[test]
fn cr001_new_function_reports_nonfinite_optional_measurements_as_missing() {
    let policy = Policy {
        min_maintainability: Some(80),
        max_halstead_volume: Some(100),
        max_halstead_difficulty: Some(10),
        max_crap: Some(5),
        ..Policy::default()
    };
    let mut candidate = function(5);
    let expected_errors = [
        (ComparisonSide::Candidate, "maintainability"),
        (ComparisonSide::Candidate, "halstead_volume"),
        (ComparisonSide::Candidate, "halstead_difficulty"),
        (ComparisonSide::Candidate, "crap"),
    ];

    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        candidate.maintainability = Some(value);
        candidate.halstead_volume = Some(value);
        candidate.halstead_difficulty = Some(value);
        candidate.crap = Some(value);

        let result = compare_function(None, &candidate, &policy).unwrap();
        assert_eq!(result.verdict, "unverified", "new measurements {value}");
        assert!(result.worsenings.is_empty());
        assert_missing(&result.errors, &expected_errors);
    }
}

#[test]
fn cr001_new_function_starts_with_zero_excess() {
    let policy = Policy {
        max_crap: Some(5),
        ..Policy::default()
    };
    let mut candidate = function(5);
    candidate.crap = Some(5.0);
    let result = compare_function(None, &candidate, &policy).unwrap();
    assert_eq!(result.verdict, "continue");
    assert!(result.worsenings.is_empty());
    assert!(result.errors.is_empty());

    candidate.crap = Some(5.25);
    let result = compare_function(None, &candidate, &policy).unwrap();
    assert_eq!(result.verdict, "review");
    assert_eq!(result.worsenings.len(), 1);
    let worsening = &result.worsenings[0];
    assert_eq!(worsening.metric, "crap");
    assert_eq!(worsening.before, None);
    assert_eq!(worsening.after, Measurement::Value(5.25));
    assert_eq!(worsening.limit, Measurement::Value(5.0));
    assert_eq!(worsening.bound, Bound::Max);
    assert_eq!(worsening.line, candidate.line);
    assert!(result.errors.is_empty());

    candidate.crap = None;
    let result = compare_function(None, &candidate, &policy).unwrap();
    assert_eq!(result.verdict, "unverified");
    assert_missing(&result.errors, &[(ComparisonSide::Candidate, "crap")]);
}

#[test]
fn cr001_disabled_limits_ignore_missing_and_present_values() {
    let base = function(4);
    let mut candidate = function(5);
    candidate.exits = 100;
    candidate.fan_out = 100;
    candidate.crap = Some(100.0);
    let result = compare_function(Some(&base), &candidate, &Policy::default()).unwrap();
    assert_eq!(result.verdict, "continue");
    assert!(result.worsenings.is_empty());
    assert!(result.errors.is_empty());
}

#[test]
fn cr001_disabled_limits_ignore_nonfinite_measurements() {
    let policy = Policy::default();
    let mut base = function(5);
    let mut candidate = function(5);

    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        base.crap = Some(value);
        candidate.crap = Some(value);
        let result = compare_function(Some(&base), &candidate, &policy).unwrap();
        assert_eq!(result.verdict, "continue", "disabled CRAP {value}");
        assert!(result.worsenings.is_empty());
        assert!(result.errors.is_empty());
    }
}

#[test]
fn cr001_warning_only_increase_continues() {
    let policy = Policy {
        warn: Some([("parameters".into(), 3)].into()),
        ..Policy::strict()
    };
    let result = compare_function(Some(&function(3)), &function(4), &policy).unwrap();
    assert_eq!(result.verdict, "continue");
    assert!(result.worsenings.is_empty());
    assert!(result.errors.is_empty());
}

#[test]
#[cfg(target_pointer_width = "64")]
fn cr001_count_comparison_preserves_integer_precision() {
    let count = 1usize << 53;
    let mut base = function(count);
    base.exits = count;
    let mut candidate = function(count + 1);
    candidate.exits = count + 1;
    let policy = Policy {
        parameters: Some(count),
        exits: Some(count),
        ..Policy::default()
    };
    let result = compare_function(Some(&base), &candidate, &policy).unwrap();
    assert_eq!(result.verdict, "review");
    assert_eq!(result.worsenings.len(), 2);
    assert_eq!(result.worsenings[0].metric, "exits");
    assert_eq!(result.worsenings[1].metric, "parameters");
    for worsening in result.worsenings {
        assert_eq!(worsening.before, Some(Measurement::Count(count)));
        assert_eq!(worsening.after, Measurement::Count(count + 1));
        assert_eq!(worsening.limit, Measurement::Count(count));
    }
}

#[test]
fn cr001_invalid_policy_is_rejected() {
    let policy = Policy {
        min_maintainability: Some(101),
        ..Policy::default()
    };
    assert!(compare_function(None, &function(5), &policy).is_err());
}

fn cr002_reports(old: &str, new: &str) -> (crapy::Report, crapy::Report) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("changes.ts");
    let scan = |source| {
        fs::write(&path, source).unwrap();
        analyze(&path, Policy::default(), None).unwrap()
    };
    (scan(old), scan(new))
}

fn cr002_hunk(old: (usize, usize), new: (usize, usize)) -> crapy::ChangedHunk {
    crapy::ChangedHunk {
        old: crapy::LineChange {
            start: old.0,
            count: old.1,
        },
        new: crapy::LineChange {
            start: new.0,
            count: new.1,
        },
    }
}

#[test]
fn cr002_header_insertion_and_deletion_use_each_sides_lines() {
    let source = "function removed() { return 1; }\nfunction stays() { return 2; }";
    let (old, new) = cr002_reports(source, &format!("// Header\n{source}"));
    let old = &old.files[0];
    let new = &new.files[0];
    let touched = crapy::touched_functions(old, new, &[cr002_hunk((1, 0), (1, 1))]).unwrap();
    assert!(touched.old.is_empty());
    assert!(touched.new.is_empty());

    let (old, new) = cr002_reports(source, "function stays() { return 2; }");
    let old = &old.files[0];
    let new = &new.files[0];
    let touched = crapy::touched_functions(old, new, &[cr002_hunk((1, 1), (1, 0))]).unwrap();
    assert_eq!(touched.old.len(), 1);
    assert_eq!(touched.old[0].name, "removed");
    assert!(touched.new.is_empty());
}

#[test]
fn cr002_nested_and_enclosing_functions_appear_once_in_source_order() {
    let old_source = "function outer() {\n  function inner() {\n    return 1;\n  }\n  return inner();\n}\nfunction sibling() {}\nfunction last() {}";
    let (old, new) = cr002_reports(old_source, &old_source.replace("return 1", "return 2"));
    let old = &old.files[0];
    let new = &new.files[0];
    let hunks = [
        cr002_hunk((8, 1), (8, 1)),
        cr002_hunk((3, 1), (3, 1)),
        cr002_hunk((1, 1), (1, 1)),
        cr002_hunk((3, 2), (3, 2)),
    ];
    let touched = crapy::touched_functions(old, new, &hunks).unwrap();
    for (file, functions) in [(old, touched.old), (new, touched.new)] {
        assert_eq!(
            functions
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            ["outer", "inner", "last"]
        );
        for (function, index) in functions.into_iter().zip([0, 1, 3]) {
            assert!(std::ptr::eq(function, &file.functions[index]));
        }
    }
}

#[test]
fn cr002_empty_changes_and_end_of_file_gaps_touch_nothing() {
    let (old, new) = cr002_reports("function last() {}", "");
    let old = &old.files[0];
    let new = &new.files[0];
    for hunks in [&[][..], &[cr002_hunk((2, 0), (1, 0))][..]] {
        let touched = crapy::touched_functions(old, new, hunks).unwrap();
        assert!(touched.old.is_empty());
        assert!(touched.new.is_empty());
    }
}

#[test]
fn cr002_rejects_malformed_ranges_on_either_side() {
    let (old, new) = cr002_reports("function f() {}\n\n", "function f() {}");
    let old = &old.files[0];
    let new = &new.files[0];
    for (hunk, side, reason) in [
        (cr002_hunk((0, 1), (1, 1)), "old", "one-based"),
        (cr002_hunk((1, 1), (0, 0)), "new", "one-based"),
        (cr002_hunk((3, 1), (1, 1)), "old", "file"),
        (cr002_hunk((1, 3), (1, 1)), "old", "file"),
        (cr002_hunk((1, 1), (3, 0)), "new", "file"),
        (cr002_hunk((1, 1), (2, usize::MAX)), "new", "overflow"),
    ] {
        let error = crapy::touched_functions(old, new, &[cr002_hunk((1, 1), (1, 1)), hunk])
            .unwrap_err()
            .to_string();
        assert!(error.contains("hunk 2"), "{error}");
        assert!(error.contains(side), "{error}");
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn cr003_scopes_and_explicit_rename() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let old = [measure_source(
        "old.ts",
        "
class A { run() { return 1; } }
class B { run() { return 2; } }
function first() { function inner() { return 3; } }
function second() { function inner() { return 4; } }
",
    )
    .unwrap()];
    let new = [measure_source(
        "new.ts",
        "
function second() { function inner() { return 14; } }
function first() { function inner() { return 13; } }
class B { run() { return 12; } }
class A { run() { return 11; } }
",
    )
    .unwrap()];
    let results = match_functions(&old, &new, &[("old.ts", "new.ts")]);
    assert_eq!(results.len(), 6);
    for result in results {
        let FunctionMatch::Matched { old, new } = result else {
            panic!("{result:?}")
        };
        assert_eq!(old.function.name, new.function.name);
        assert_eq!(old.function.line + new.function.line, 7);
    }
}

#[test]
fn cr003_moves_additions_removals_and_duplicate_fingerprints() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let old = [
        measure_source(
            "a.ts",
            "function moved() { return 1; }\nfunction removed() { return 2; }",
        )
        .unwrap(),
        measure_source("b.ts", "function duplicate() { return 3; }").unwrap(),
        measure_source("c.ts", "function duplicate() { return 3; }").unwrap(),
    ];
    let new = [
        measure_source(
            "x.ts",
            "function added() { return 4; }\nfunction duplicate() { return 3; }",
        )
        .unwrap(),
        measure_source("y.ts", "function moved() { return 1; }").unwrap(),
    ];
    let results = match_functions(&old, &new, &[]);
    assert_eq!(results.len(), 6);
    assert!(
        results
            .iter()
            .any(|r| matches!(r, FunctionMatch::Matched { old, new }
        if old.path == "a.ts" && new.path == "y.ts"))
    );
    assert!(
        results
            .iter()
            .any(|r| matches!(r, FunctionMatch::Added(f) if f.function.name == "added"))
    );
    assert!(
        results
            .iter()
            .any(|r| matches!(r, FunctionMatch::Removed(f) if f.function.name == "removed"))
    );
    let candidates = results
        .iter()
        .find_map(|r| match r {
            FunctionMatch::Unverified {
                side: ComparisonSide::Candidate,
                candidates,
                ..
            } => Some(candidates),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        candidates.iter().map(|f| f.path).collect::<Vec<_>>(),
        ["b.ts", "c.ts"]
    );
}

#[test]
fn cr003_one_sided_deletion_excludes_untouched_overloads() {
    use crapy::{FunctionMatch, match_functions, touched_functions};
    let (old, new) = cr002_reports(
        "function changed() {\n  log();\n  return 1;\n}\nfunction overloaded(x: number) { return x; }\nfunction overloaded(x: string) { return x; }",
        "function changed() {\n  return 1;\n}\nfunction overloaded(x: number) { return -x; }\nfunction overloaded(x: string) { return x.length; }",
    );
    let results = match_functions(&old.files, &new.files, &[]);
    let touched =
        touched_functions(&old.files[0], &new.files[0], &[cr002_hunk((2, 1), (2, 0))]).unwrap();
    assert!(touched.new.is_empty());
    let selected: Vec<_> = results.iter().filter(|r| r.is_touched(&touched)).collect();
    assert!(
        matches!(selected.as_slice(), [FunctionMatch::Matched { new, .. }] if new.function.name == "changed")
    );
    assert_eq!(results.iter().filter(|r| matches!(r, FunctionMatch::Unverified { candidates, .. } if candidates.len() == 2)).count(), 4);
}

#[test]
fn cr003_nested_names_under_overloaded_parents_are_unverified() {
    use crapy::{FunctionMatch, match_functions};
    let (old, new) = cr002_reports(
        "function outer() { function inner() { return 1; } }\nfunction outer(x: number) {}",
        "function outer() {}\nfunction outer(x: number) { function inner() { return 2; } }",
    );
    let results = match_functions(&old.files, &new.files, &[]);
    assert_eq!(
        results
            .iter()
            .filter(|result| matches!(result,
                FunctionMatch::Unverified { function, candidates, .. }
                    if function.function.name == "inner" && candidates.len() == 1
            ))
            .count(),
        2
    );
}

#[test]
fn cr003_edited_move_lists_unmatched_candidates_in_path_order() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let old = [
        measure_source("b.ts", "function run() { return 2; }").unwrap(),
        measure_source("a.ts", "function run() { return 1; }").unwrap(),
        measure_source("keep.ts", "function run() { return 4; }").unwrap(),
        measure_source("move.ts", "function run() { return 5; }").unwrap(),
    ];
    let new = [
        measure_source("c.ts", "function run() { return 3; }").unwrap(),
        measure_source("keep.ts", "function run() { return 14; }").unwrap(),
        measure_source("exact.ts", "function run() { return 5; }").unwrap(),
    ];
    let results = match_functions(&old, &new, &[]);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, FunctionMatch::Matched { .. }))
            .count(),
        2
    );
    assert_eq!(results.len(), 5);
    assert!(
        results.iter().any(|result| matches!(result,
            FunctionMatch::Unverified { side: ComparisonSide::Candidate, function, candidates }
                if function.path == "c.ts"
                    && candidates.iter().map(|f| f.path).eq(["a.ts", "b.ts"])
        )),
        "{results:?}"
    );
}

#[test]
fn cr003_rust_modules_qualify_function_identity() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let old = [measure_source("lib.rs", "mod a { mod inner { fn run() { foo(); } } }").unwrap()];
    for (module, inner, matched) in [
        ("a", "inner", true),
        ("b", "inner", false),
        ("a", "other", false),
    ] {
        let source = format!("mod {module} {{ mod {inner} {{ fn run() {{ bar(); }} }} }}");
        let new = [measure_source("lib.rs", &source).unwrap()];
        let results = match_functions(&old, &new, &[]);
        if matched {
            assert!(
                matches!(results.as_slice(), [FunctionMatch::Matched { .. }]),
                "{results:?}"
            );
        } else {
            assert!(
                results
                    .iter()
                    .all(|r| matches!(r, FunctionMatch::Unverified { .. })),
                "{results:?}"
            );
            assert_eq!(results.len(), 2);
        }
    }
}

#[test]
fn cr003_go_receiver_type_qualifies_method_identity() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let old = [measure_source("main.go", "package main\nfunc (a *A) Run() { foo() }\n").unwrap()];
    let renamed =
        [measure_source("main.go", "package main\nfunc (b *A) Run() { bar() }\n").unwrap()];
    let results = match_functions(&old, &renamed, &[]);
    assert!(
        matches!(results.as_slice(), [FunctionMatch::Matched { .. }]),
        "{results:?}"
    );
    let other = [measure_source("main.go", "package main\nfunc (b *B) Run() { bar() }\n").unwrap()];
    let results = match_functions(&old, &other, &[]);
    assert_eq!(results.len(), 2, "{results:?}");
    assert!(
        results
            .iter()
            .all(|r| matches!(r, FunctionMatch::Unverified { .. })),
        "{results:?}"
    );
}

#[test]
fn cr003_anonymous_duplicates_are_ambiguous() {
    use crapy::{FunctionMatch, match_functions};
    let (old, new) = cr002_reports("call(() => 1);\ncall(() => 2);", "call(() => 3);");
    let results = match_functions(&old.files, &new.files, &[]);
    assert!(
        results.iter().any(|r| matches!(r,
            FunctionMatch::Unverified { side: ComparisonSide::Candidate, function, candidates }
                if function.function.name == "<anonymous>"
                    && candidates.iter().map(|f| f.function.line).eq([1, 2])
        )),
        "{results:?}"
    );
}

#[test]
fn cr003_anonymous_edited_moves_respect_local_evidence() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let old = [
        measure_source("a.ts", "call(() => 1);\ncall(() => 2);").unwrap(),
        measure_source("keep.ts", "call(() => 10);").unwrap(),
    ];
    let new = [
        measure_source("b.ts", "call(() => 3);").unwrap(),
        measure_source("keep.ts", "call(() => 11);").unwrap(),
    ];
    let results = match_functions(&old, &new, &[]);
    assert_eq!(results.len(), 5);
    for result in &results {
        let FunctionMatch::Unverified {
            function,
            candidates,
            ..
        } = result
        else {
            panic!("{results:?}");
        };
        match function.path {
            "a.ts" => assert!(candidates.iter().map(|f| f.path).eq(["b.ts"])),
            "b.ts" => assert!(
                candidates
                    .iter()
                    .map(|f| (f.path, f.function.line))
                    .eq([("a.ts", 1), ("a.ts", 2)])
            ),
            "keep.ts" => assert!(candidates.iter().map(|f| f.path).eq(["keep.ts"])),
            _ => panic!("{result:?}"),
        }
    }
}

#[test]
fn cr082_method_keys_match_across_spellings() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    for (path, before, after) in [
        (
            "a.ts",
            r"class Api {
                static get slot() { return 1; }
                static set slot(v) { use(v, 1); }
                get slot() { return 1; }
            }",
            r"class Api {
                static get ['sl\x6ft']() { return 2; }
                static set 'slot'(v) { use(v, 2); }
                get ['slot' as const]() { return 2; }
            }",
        ),
        (
            "a.js",
            "const api = { get slot() { return 1; }, set slot(v) { use(v, 1); }, [slot]() { return 1; } };",
            "const api = { get 'slot'() { return 2; }, set ['slot'](v) { use(v, 2); }, [slot]() { return 2; } };",
        ),
        (
            "a.js",
            r"const api = { 42() { return 1; }, '\uD800'() { return 1; }, ''() { return 1; } };",
            r"const api = { [0x2an]() { return 2; }, ['\uD800']() { return 2; }, [``]() { return 2; } };",
        ),
        (
            "a.tsx",
            r"const api = { sl\u006ft() { function inner() { return 1; } } };",
            r"const api = { ['slot']() { function inner() { return 2; } } };",
        ),
    ] {
        let old = [measure_source(path, before).unwrap()];
        let new = [measure_source(path, after).unwrap()];
        if path == "a.ts" {
            for function in old[0].functions.iter().chain(&new[0].functions) {
                assert_eq!(function.name, "slot");
            }
        }
        let matches = match_functions(&old, &new, &[]);
        assert!(!matches.is_empty());
        assert!(
            matches
                .iter()
                .all(|m| matches!(m, FunctionMatch::Matched { .. })),
            "{path}: {matches:?}"
        );
    }
}

#[test]
fn cr085_pairs_exact_kinds_before_the_remaining_method_and_its_children() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let before = "class A {
        get slot() { function run() { return 1; } }
        set slot(v) { function run() { return 2; } }
    }";
    let after = "class A {
        static ['slot']() { function run() { return 3; } }
        get 'slot'() { function run() { return 4; } }
    }";
    let old = [measure_source("a.ts", before).unwrap()];
    let new = [measure_source("a.ts", after).unwrap()];
    for (base, candidate) in [(&old, &new), (&new, &old)] {
        let pairs = match_functions(base, candidate, &[]);
        assert_eq!(pairs.len(), 4);
        for pair in pairs {
            let FunctionMatch::Matched { old, new } = pair else {
                panic!("{pair:?}");
            };
            assert_eq!(old.function.name, new.function.name);
            assert_eq!(old.function.line + new.function.line, 5);
        }
    }
}

#[test]
fn cr085_a_nested_function_cannot_switch_between_paired_accessors() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let before = "class A { get slot() { function run() { return 1; } } set slot(v) {} }";
    let after = "class A { get slot() {} set slot(v) { function run() { return 2; } } }";
    let old = [measure_source("a.ts", before).unwrap()];
    let new = [measure_source("a.ts", after).unwrap()];
    let pairs = match_functions(&old, &new, &[]);
    assert_eq!(pairs.len(), 4);
    for pair in pairs {
        match pair {
            FunctionMatch::Matched { new, .. } => assert_eq!(new.function.name, "slot"),
            FunctionMatch::Unverified { function, .. } => assert_eq!(function.function.name, "run"),
            _ => panic!("{pair:?}"),
        }
    }
}

#[test]
fn cr085_intact_callbacks_follow_a_change_of_method_kind() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let before = "class A { slot() { call(() => 1); } }";
    let after = "class A { static slot() { call(() => 1); } }";
    let old = [measure_source("a.ts", before).unwrap()];
    let new = [measure_source("a.ts", after).unwrap()];
    let pairs = match_functions(&old, &new, &[]);
    assert_eq!(pairs.len(), 2);
    for pair in pairs {
        assert!(matches!(pair, FunctionMatch::Matched { .. }), "{pair:?}");
    }
}

#[test]
fn cr082_distinct_method_keys_do_not_match() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    for (left, right) in [
        ("[slot]", "'slot'"),
        ("[slot]", "'[slot]'"),
        ("#slot", "'#slot'"),
        (r"'\uD800'", r"'\uD801'"),
        ("get slot", "'get slot'"),
    ] {
        let before = format!("class Api {{ {left}() {{ return 1; }} }}");
        let after = format!("class Api {{ {right}() {{ return 2; }} }}");
        let old = [measure_source("a.js", &before).unwrap()];
        let new = [measure_source("a.js", &after).unwrap()];
        assert!(
            matches!(
                match_functions(&old, &new, &[]).as_slice(),
                [FunctionMatch::Removed(_), FunctionMatch::Added(_)]
            ),
            "{left} and {right}"
        );
    }
}

#[test]
fn cr003_edited_methods_and_functions_require_the_same_owner() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    for (path, old, same, other) in [
        (
            "a.ts",
            "namespace A { export function run() { return 1; } }",
            "namespace A { export function run() { return 2; } }",
            "namespace B { export function run() { return 2; } }",
        ),
        (
            "a.ts",
            "const a = { run() { return 1; } };",
            "const a = { run() { return 2; } };",
            "const b = { run() { return 2; } };",
        ),
        (
            "lib.rs",
            "impl A for S { fn run(&self) { foo(); } }",
            "impl A for S { fn run(&self) { bar(); } }",
            "impl B for S { fn run(&self) { bar(); } }",
        ),
    ] {
        let old = [measure_source(path, old).unwrap()];
        let same = [measure_source(path, same).unwrap()];
        let other = [measure_source(path, other).unwrap()];
        let paired = match_functions(&old, &same, &[]);
        assert!(
            matches!(paired.as_slice(), [FunctionMatch::Matched { .. }]),
            "{path}: {paired:?}"
        );
        let unresolved = match_functions(&old, &other, &[]);
        assert!(
            matches!(
                unresolved.as_slice(),
                [
                    FunctionMatch::Unverified { .. },
                    FunctionMatch::Unverified { .. }
                ]
            ),
            "{path}: {unresolved:?}"
        );
    }
}

#[test]
fn cr003_rust_qualified_function_parents_are_unique() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let old = [measure_source(
        "lib.rs",
        "mod a { fn outer() { fn inner() { foo(); } } } mod b { fn outer() {} }",
    )
    .unwrap()];
    let new = [measure_source(
        "lib.rs",
        "mod a { fn outer() { fn inner() { bar(); } } } mod b { fn outer() {} }",
    )
    .unwrap()];
    let results = match_functions(&old, &new, &[]);
    assert_eq!(results.len(), 3, "{results:?}");
    assert!(
        results
            .iter()
            .all(|r| matches!(r, FunctionMatch::Matched { .. })),
        "{results:?}"
    );
}

#[test]
fn cr003_rust_split_impl_blocks_share_an_owner() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let old = [measure_source(
        "lib.rs",
        "impl S { fn f(&self) { a(); } } impl S { fn g(&self) { b(); } }",
    )
    .unwrap()];
    let new = [measure_source(
        "lib.rs",
        "impl S { fn f(&self) { c(); } } impl S { fn g(&self) { d(); } }",
    )
    .unwrap()];
    let results = match_functions(&old, &new, &[]);
    assert_eq!(results.len(), 2, "{results:?}");
    assert!(
        results
            .iter()
            .all(|r| matches!(r, FunctionMatch::Matched { .. })),
        "{results:?}"
    );
}

#[test]
fn cr003_anonymous_split_and_join_keep_reciprocal_candidates() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let joined = [
        measure_source("a.ts", "call(() => 1);\ncall(() => 2);").unwrap(),
        measure_source("keep.ts", "call(() => 10);").unwrap(),
    ];
    let split = [
        measure_source("a.ts", "call(() => 3);").unwrap(),
        measure_source("b.ts", "call(() => 4);").unwrap(),
        measure_source("keep.ts", "call(() => 11);").unwrap(),
    ];
    for (old, new, joined_side) in [
        (&joined[..], &split[..], ComparisonSide::Base),
        (&split[..], &joined[..], ComparisonSide::Candidate),
    ] {
        let results = match_functions(old, new, &[]);
        assert_eq!(results.len(), 6);
        for result in &results {
            let FunctionMatch::Unverified {
                side,
                function,
                candidates,
            } = result
            else {
                panic!("{result:?}");
            };
            let locations = candidates.iter().map(|f| (f.path, f.function.line));
            match function.path {
                "a.ts" if *side == joined_side => {
                    assert!(locations.eq([("a.ts", 1), ("b.ts", 1)]));
                }
                "a.ts" | "b.ts" => assert!(locations.eq([("a.ts", 1), ("a.ts", 2)])),
                "keep.ts" => assert!(locations.eq([("keep.ts", 1)])),
                _ => panic!("{result:?}"),
            }
        }
    }
}

#[test]
fn cr003_unnamed_blocks_do_not_establish_identity() {
    use crapy::{FunctionMatch, match_functions};
    for (before, after) in [
        (
            "const a = { run() { return 1; } };",
            "for (const a = { run() { return 2; } }; false;) {}",
        ),
        (
            "const a = { run() { return 1; } };",
            "{ const a = { run() { return 2; } }; }",
        ),
        (
            "if(x){const a={run(){return 1;}};}else{}",
            "if(x){}else{const a={run(){return 2;}};}",
        ),
        (
            "function run() { return 1; }",
            "{ function run() { return 2; } }",
        ),
        (
            "switch(x){case 1: const a={run(){return 1;}};}",
            "switch(x){default: const a={run(){return 2;}};}",
        ),
    ] {
        let (old, new) = cr002_reports(before, after);
        let results = match_functions(&old.files, &new.files, &[]);
        assert!(
            matches!(
                results.as_slice(),
                [
                    FunctionMatch::Unverified { .. },
                    FunctionMatch::Unverified { .. }
                ]
            ),
            "{before}: {results:?}"
        );
    }
}

#[test]
fn cr003_unknown_owner_keeps_cross_file_candidates() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let joined = [measure_source(
        "a.ts",
        "function a(){call(()=>1)}\nfunction b(){call(()=>2)}\n{call(()=>3)}",
    )
    .unwrap()];
    let split = [
        measure_source(
            "a.ts",
            "function a(){call(()=>4)}\nfunction b(){call(()=>5)}",
        )
        .unwrap(),
        measure_source("b.ts", "call(()=>6)").unwrap(),
    ];
    for (old, new) in [(&joined[..], &split[..]), (&split[..], &joined[..])] {
        let results = match_functions(old, new, &[]);
        for (path, line, peer_path, peer_line) in [("a.ts", 3, "b.ts", 1), ("b.ts", 1, "a.ts", 3)] {
            assert!(
                results.iter().any(|result| matches!(result,
                    FunctionMatch::Unverified { function, candidates, .. }
                        if (function.path, function.function.line) == (path, line)
                            && candidates.iter().any(|peer|
                                (peer.path, peer.function.line) == (peer_path, peer_line))
                )),
                "{results:?}"
            );
        }
    }
}

#[test]
fn cr003_exports_and_nested_bindings_keep_their_owner() {
    use crapy::{FunctionMatch, match_functions};
    let (old, new) = cr002_reports(
        "export function outer() { const a = { run() { return 1; } }; }",
        "export function outer() { const a = { run() { return 2; } }; }",
    );
    let results = match_functions(&old.files, &new.files, &[]);
    assert_eq!(results.len(), 2);
    assert!(
        results
            .iter()
            .all(|result| matches!(result, FunctionMatch::Matched { .. })),
        "{results:?}"
    );
}

#[test]
fn cr003_named_expression_bindings() {
    for (path, source) in [
        ("a.ts", "const A = class Inner { run() { return 1; } };"),
        ("a.js", "const A = function inner() { return 1; };"),
        (
            "a.ts",
            "const obj = { A: class Inner { run() { return 1; } } };",
        ),
    ] {
        assert_cr003_owner(path, source);
    }
}

#[test]
fn cr003_cpp_union_owner() {
    assert_cr003_owner("a.cpp", "union A { int run() { return 1; } };");
}

#[test]
fn cr003_known_owner_controls() {
    for (path, source) in [
        ("a.cpp", "struct A { int run() { return 1; } };"),
        ("a.py", "class A:\n    def run(self):\n        return 1\n"),
        ("A.java", "class A { int run() { return 1; } }"),
        ("a.rs", "trait A { fn run() -> i32 { return 1; } }"),
        ("a.php", "<?php trait A { function run() { return 1; } }"),
    ] {
        assert_cr003_owner(path, source);
    }
}

#[test]
fn long_class_names_that_differ_at_the_end_keep_distinct_owners() {
    let prefix = "x".repeat(65_535);
    let source = format!("class {prefix}A {{ run() {{ return 1; }} }}");
    assert_cr003_owner("a.js", &source);
}

#[test]
fn duplicate_long_class_names_still_make_the_owner_ambiguous() {
    let name = "x".repeat(1024);
    let old = format!("class {name}:\n    def run(self): return 1\nclass {name}: pass\n");
    let new = format!("class {name}:\n    def run(self): return 2\n");
    assert_cr003_ambiguous_owner("a.py", &old, &new);
}

#[test]
fn long_php_namespace_matches_across_declaration_styles() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let name = "x".repeat(128);
    let old = format!("<?php namespace {name}; function run() {{ return 1; }}");
    let new = format!("<?php namespace {name} {{ function run() {{ return 2; }} }}");
    let before = [measure_source("a.php", &old).unwrap()];
    let after = [measure_source("a.php", &new).unwrap()];
    let results = match_functions(&before, &after, &[]);
    assert!(matches!(
        results.as_slice(),
        [FunctionMatch::Matched { .. }]
    ));
}

#[test]
fn cr003_php_file_owner() {
    assert_cr003_owner("a.php", "<?php namespace A; function run() { return 1; }");
}

#[test]
fn cr003_go_file_owner() {
    assert_cr003_owner("x.go", "package A\nfunc run() int {return 1}");
}

#[test]
fn cr003_java_file_owner() {
    assert_cr003_owner("X.java", "package A; class X { int run() { return 1; } }");
}

#[test]
fn cr003_kotlin_file_owner() {
    assert_cr003_owner("x.kt", "package A\nfun run(): Int { return 1 }");
}

#[test]
fn cr003_csharp_file_owner() {
    assert_cr003_owner("x.cs", "namespace A; class X { int run() { return 1; } }");
}

#[test]
fn cr003_perl_file_owner() {
    assert_cr003_owner("x.pl", "package A; sub run {return 1;}");
}

#[test]
fn cr003_php_sequential_namespaces_apply_by_position() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let old = [measure_source(
        "a.php",
        "<?php namespace A; function first() { return 1; }
         namespace C; function second() { return 1; }",
    )
    .unwrap()];
    let new = [measure_source(
        "a.php",
        "<?php namespace A; function first() { return 2; }
         namespace D; function second() { return 2; }",
    )
    .unwrap()];
    let results = match_functions(&old, &new, &[]);
    assert_eq!(results.len(), 3, "{results:?}");
    assert!(results.iter().any(|result| matches!(result,
        FunctionMatch::Matched { old, new }
            if old.function.name == "first" && new.function.name == "first"
    )));
    for (files, peers) in [(&old, &new), (&new, &old)] {
        assert!(results.iter().any(|result| matches!(result,
            FunctionMatch::Unverified { function, candidates, .. }
                if std::ptr::eq(function.function, &files[0].functions[1])
                    && matches!(candidates.as_slice(), [peer]
                        if std::ptr::eq(peer.function, &peers[0].functions[1]))
        )));
    }
}

#[test]
fn cr003_php_braced_namespace_stays_inside_its_body() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    assert_cr003_owner(
        "a.php",
        "<?php namespace A { function run() { return 1; } }",
    );
    let old =
        [measure_source("a.php", "<?php namespace A {} function run() { return 1; }").unwrap()];
    let new =
        [measure_source("a.php", "<?php namespace B {} function run() { return 2; }").unwrap()];
    let results = match_functions(&old, &new, &[]);
    assert!(matches!(
        results.as_slice(),
        [FunctionMatch::Matched { .. }]
    ));
}

fn assert_cr003_owner(path: &str, source: &str) {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let old = [measure_source(path, source).unwrap()];
    let body_edit = source.replace("return 1", "return 2");
    let stable = [measure_source(path, &body_edit).unwrap()];
    let renamed = [measure_source(path, &body_edit.replacen('A', "B", 1)).unwrap()];

    let results = match_functions(&old, &stable, &[]);
    assert!(
        matches!(results.as_slice(), [FunctionMatch::Matched { .. }]),
        "{source}: {results:?}"
    );
    let results = match_functions(&old, &renamed, &[]);
    assert_eq!(results.len(), 2, "{source}: {results:?}");
    for (files, peers) in [(&old, &renamed), (&renamed, &old)] {
        assert!(
            results.iter().any(|result| matches!(result,
                FunctionMatch::Unverified { function, candidates, .. }
                    if std::ptr::eq(function.function, &files[0].functions[0])
                        && matches!(candidates.as_slice(), [peer]
                            if std::ptr::eq(peer.function, &peers[0].functions[0]))
            )),
            "{source}: {results:?}"
        );
    }
}

#[test]
fn cr003_unknown_non_js_owner_is_uncertain() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let old = [measure_source("a.py", "if enabled:\n    def run():\n        return 1\n").unwrap()];
    let new = [measure_source("a.py", "if enabled:\n    def run():\n        return 2\n").unwrap()];
    let results = match_functions(&old, &new, &[]);
    assert!(
        matches!(results.as_slice(), [
            FunctionMatch::Unverified { candidates: old, .. },
            FunctionMatch::Unverified { candidates: new, .. }
        ] if old.len() == 1 && new.len() == 1),
        "{results:?}"
    );
}

#[test]
fn cr003_duplicate_rust_module_owners() {
    assert_cr003_ambiguous_owner(
        "lib.rs",
        "#[cfg(unix)] mod a { fn run() { foo(); } } #[cfg(not(unix))] mod a {}",
        "#[cfg(unix)] mod a {} #[cfg(not(unix))] mod a { fn run() { bar(); } }",
    );
}

#[test]
fn cr003_duplicate_python_class_owners() {
    let old = "class A:\n    def run(self): return 1\nFirst = A\nclass A: pass\n";
    let new = "class A: pass\nFirst = A\nclass A:\n    def run(self): return 2\n";
    assert_cr003_ambiguous_owner("a.py", old, new);
    assert_cr003_ambiguous_owner("a.py", old, "class A:\n    def run(self): return 2\n");
    assert_cr003_ambiguous_owner("a.py", "class A:\n    def run(self): return 1\n", new);
}

#[test]
fn cr003_duplicate_js_binding_owners() {
    assert_cr003_ambiguous_owner(
        "a.js",
        "var A = {run(){return 1;}}; const first=A; var A={};",
        "var A = {}; const first=A; var A={run(){return 2;}};",
    );
}

#[test]
fn cr003_duplicate_python_class_owners_in_function() {
    assert_cr003_ambiguous_owner(
        "a.py",
        "def outer():\n    class A:\n        def run(self): return 1\n    First = A\n    class A: pass\n",
        "def outer():\n    class A: pass\n    First = A\n    class A:\n        def run(self): return 2\n",
    );
}

#[test]
fn cr003_duplicate_js_binding_owners_in_function() {
    assert_cr003_ambiguous_owner(
        "a.js",
        "function outer() { var A = {run(){return 1;}}; const first=A; var A={}; }",
        "function outer() { var A = {}; const first=A; var A={run(){return 2;}}; }",
    );
}

#[test]
fn cr003_same_owner_names_under_distinct_functions_match() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    for (path, source) in [
        (
            "a.py",
            "def left():\n    class A:\n        def run(self): return 1\ndef right():\n    class A: pass\n",
        ),
        (
            "a.js",
            "function left() { var A = {run(){return 1;}}; } function right() { var A = {}; }",
        ),
    ] {
        let old = [measure_source(path, source).unwrap()];
        let new = [measure_source(path, &source.replace("return 1", "return 2")).unwrap()];
        let results = match_functions(&old, &new, &[]);
        assert_eq!(results.len(), 3, "{results:?}");
        assert!(
            results.iter().all(|result| matches!(result,
                FunctionMatch::Matched { old, new } if old.function.name == new.function.name
            )),
            "{results:?}"
        );
    }
}

fn assert_cr003_ambiguous_owner(path: &str, old: &str, new: &str) {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let old = [measure_source(path, old).unwrap()];
    let new = [measure_source(path, new).unwrap()];
    let results = match_functions(&old, &new, &[]);
    let nested = old[0].functions[0].name == "outer";
    assert_eq!(results.len(), 2 + usize::from(nested), "{results:?}");
    if nested {
        assert!(
            results.iter().any(|result| matches!(result,
                FunctionMatch::Matched { old, new }
                    if old.function.name == "outer" && new.function.name == "outer"
            )),
            "{results:?}"
        );
    }
    for (files, peers) in [(&old, &new), (&new, &old)] {
        assert!(
            results.iter().any(|result| matches!(result,
                FunctionMatch::Unverified { function, candidates, .. }
                    if function.function.name == "run"
                        && std::ptr::eq(function.function, &files[0].functions[usize::from(nested)])
                        && matches!(candidates.as_slice(), [peer]
                            if std::ptr::eq(peer.function, &peers[0].functions[usize::from(nested)]))
            )),
            "{results:?}"
        );
    }
}

#[test]
fn cr003_same_container_names_under_distinct_parents_match() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let source = "class Left:\n    class A:\n        def run(self): return 1\nclass Right:\n    class A: pass\n";
    let old = [measure_source("a.py", source).unwrap()];
    let new = [measure_source("a.py", &source.replace("return 1", "return 2")).unwrap()];
    let results = match_functions(&old, &new, &[]);
    assert!(
        matches!(results.as_slice(), [FunctionMatch::Matched { .. }]),
        "{results:?}"
    );
}

#[test]
fn cr003_csharp_overloaded_type_owners() {
    assert_cr003_ambiguous_owner(
        "a.cs",
        "class A { int run() { return 1; } } class A<T> {}",
        "class A {} class A<T> { int run() { return 2; } }",
    );
}

#[test]
fn cr003_csharp_type_owner_arity_changes() {
    for kind in ["class", "struct", "interface", "record"] {
        for (old_parameters, new_parameters) in [("", "<T>"), ("<T>", "<T, U>")] {
            assert_cr003_ambiguous_owner(
                "a.cs",
                &format!("{kind} A{old_parameters} {{ int run() {{ return 1; }} }}"),
                &format!("{kind} A{new_parameters} {{ int run() {{ return 2; }} }}"),
            );
        }
    }
}

#[test]
fn cr003_csharp_nested_owner_arity_changes() {
    assert_cr003_ambiguous_owner(
        "a.cs",
        "class A<T> { class B { int run() { return 1; } } }",
        "class A<T, U> { class B { int run() { return 2; } } }",
    );
}

#[test]
fn cr003_csharp_same_type_owner_arity_matches() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    for (old, new) in [
        (
            "class A<T /* , U */> { int run() { return 1; } } class A {}",
            "class A<U> { int run() { return 2; } } class A {}",
        ),
        (
            "partial class A<T> {} partial class A<T> { class B { int run() { return 1; } } }",
            "partial class A<U> { class B { int run() { return 2; } } } partial class A<U> {}",
        ),
    ] {
        let old = [measure_source("a.cs", old).unwrap()];
        let new = [measure_source("a.cs", new).unwrap()];
        let results = match_functions(&old, &new, &[]);
        assert!(
            matches!(results.as_slice(), [FunctionMatch::Matched { .. }]),
            "{results:?}"
        );
    }
}

#[path = "compare/report.rs"]
mod report;

#[test]
fn cr003_b26_intact_move_uses_resolved_binding_and_excludes_consumed_candidates() {
    use crapy::{FunctionMatch, match_functions, measure_source};
    let moved = measure_source("moved.ts", "const cost = (a,b,c,d,e,f) => { return 1; };").unwrap();
    let renamed = measure_source(
        "renamed.ts",
        "const retired = (a,b,c,d,e,f) => { return 1; };",
    )
    .unwrap();
    let intact = measure_source(
        "intact.ts",
        "const cost = (a, b, c, d, e, f) => { /* moved */ return 1; };",
    )
    .unwrap();
    let edited = measure_source("edited.ts", "const cost = (a,b,c,d,e) => { return 2; };").unwrap();
    let old = [renamed, intact, edited];
    let new = [moved];
    let results = match_functions(&old, &new, &[]);
    assert!(
        matches!(
            results.as_slice(),
            [
                FunctionMatch::Removed(edited),
                FunctionMatch::Matched { old, new },
                FunctionMatch::Removed(renamed),
            ] if edited.path == "edited.ts" && old.path == "intact.ts"
                && new.path == "moved.ts" && renamed.path == "renamed.ts"
        ),
        "{results:?}"
    );

    let results = match_functions(&new, &old, &[]);
    assert!(matches!(
        results.as_slice(),
        [FunctionMatch::Matched { old, new }, FunctionMatch::Added(edited), FunctionMatch::Added(renamed)]
            if old.path == "moved.ts" && new.path == "intact.ts"
                && edited.path == "edited.ts" && renamed.path == "renamed.ts"
    ));
}

#[test]
fn cr004_b26_uncertain_owner_keeps_reciprocal_inner_candidates() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let source = "function owner() { function inner(a,b,c,d,e,f) { return 1; } }";
    let anonymous = "(function () { function inner(a,b,c,d,e,f) { return 1; } })();";
    let duplicate = format!("{source}\nfunction owner() {{}}");
    for (a, b) in [(duplicate.as_str(), source), (anonymous, anonymous)] {
        let uncertain = [measure_source("a.ts", a).unwrap()];
        let stable = [measure_source("b.ts", b).unwrap()];
        for (old, new) in [(&uncertain, &stable), (&stable, &uncertain)] {
            let results = match_functions(old, new, &[]);
            for (file, peer) in [(old, new), (new, old)] {
                assert!(results.iter().any(|result| matches!(result,
                    FunctionMatch::Unverified { function, candidates, .. }
                        if function.path == file[0].path && function.function.name == "inner"
                            && matches!(candidates.as_slice(), [candidate]
                                if candidate.path == peer[0].path && candidate.function.name == "inner")
                )), "{results:?}");
            }
        }
    }
}

#[test]
fn cr086_identical_callbacks_follow_their_nested_methods_across_a_rename() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let before = "class A { slot() { class B {
        get value() { use(x => x); }
        set value(v) { use(x => x); }
    } } }";
    let after = "class A { static slot() { class B {
        static value() { use(x => x); }
        get value() { use(x => x); }
    } } }";
    let old = [measure_source("a.ts", before).unwrap()];
    let new = [measure_source("b.ts", after).unwrap()];
    let pairs = match_functions(&old, &new, &[("a.ts", "b.ts")]);
    assert_eq!(pairs.len(), 5);
    for pair in pairs {
        let FunctionMatch::Matched { old, new } = pair else {
            panic!("{pair:?}");
        };
        assert_eq!(old.function.name, new.function.name);
        if old.function.name != "slot" {
            assert_eq!(old.function.line + new.function.line, 5);
        }
    }
}

#[test]
fn cr086_an_intact_callback_cannot_establish_a_match_between_unpaired_methods() {
    use crapy::{FunctionMatch, match_functions, measure_source};

    let before = "class A { slot() { use(x => x); return 1; } }";
    let after = "class A { slot() { use(x => x); return 2; } }";
    let old = [measure_source("a.ts", before).unwrap()];
    let new = [measure_source("b.ts", after).unwrap()];
    let pairs = match_functions(&old, &new, &[]);
    assert_eq!(pairs.len(), 4);
    for pair in pairs {
        assert!(matches!(pair, FunctionMatch::Unverified { .. }), "{pair:?}");
    }
}
