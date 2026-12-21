//! Purpose: Test the default policy that CR-064 confirmed on fresh projects.
//! Invariants: Only the confirmed rules block. The other limits warn until a policy file sets them, and the
//!   earlier limits stay available as one policy.
//! Verify: cargo test --locked --test defaults

use crapy::{Function, Policy, compare_function, measure_source};
use serde_json::Value;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

fn scan(code: &str, config: Option<&str>) -> (i32, Value) {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.js"), code).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_crapy"));
    command.current_dir(dir.path()).args(["a.js", "--json"]);
    if let Some(text) = config {
        fs::write(dir.path().join("crapy.toml"), text).unwrap();
        command.args(["--config", "crapy.toml"]);
    }
    let output = command.output().unwrap();
    let report = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    (output.status.code().unwrap(), report)
}

fn rules(report: &Value, list: &str) -> Vec<(String, f64, f64)> {
    let mut rows: Vec<_> = report[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["metric"].as_str().unwrap().to_owned(),
                f["value"].as_f64().unwrap(),
                f["limit"].as_f64().unwrap(),
            )
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows
}

fn row(metric: &str, value: usize, limit: usize) -> (String, f64, f64) {
    (metric.to_owned(), value as f64, limit as f64)
}

/// A function with this many separate conditions and lines of code.
fn flat(conditions: usize, lines: usize) -> String {
    let branches = "  if (a) { b(); }\n".repeat(conditions);
    let calls = "  c();\n".repeat(lines - conditions - 2);
    format!("function f(a) {{\n{branches}{calls}}}\n")
}

fn arguments(count: usize) -> String {
    let names: Vec<_> = (0..count).map(|n| format!("a{n}")).collect();
    format!("function f({}) {{ return a0; }}\n", names.join(", "))
}

const CONDITION: &str = "function f(a) { return a && b && c && d && e && g; }\n";
const DEEP: &str = "function f(a) { while (a) { while (b) { while (c) { while (d) { while (e) { g(); } } } } } }\n";
const SAME: &str = "function f(a) { if (a) { return b(); } else { return b(); } }\n";

#[test]
fn cr064_the_confirmed_rules_block() {
    for (code, expected) in [
        (flat(21, 40), row("cognitive", 21, 20)),
        (flat(6, 81), row("code_lines", 81, 80)),
        (DEEP.into(), row("nesting", 5, 4)),
        (SAME.into(), row("identical_branches", 1, 0)),
    ] {
        let (exit, report) = scan(&code, None);
        assert_eq!(exit, 1, "{code}");
        assert_eq!(rules(&report, "findings"), [expected], "{code}");
    }
}

#[test]
fn cr064_the_other_limits_only_warn() {
    for (code, expected) in [
        (
            flat(20, 40),
            vec![row("cognitive", 20, 15), row("cyclomatic", 21, 10)],
        ),
        (
            flat(16, 40),
            vec![row("cognitive", 16, 15), row("cyclomatic", 17, 10)],
        ),
        (arguments(9), vec![row("parameters", 9, 5)]),
        (CONDITION.into(), vec![row("max_boolean_operators", 5, 3)]),
        (flat(5, 120), vec![row("code_lines", 120, 80)]),
        (flat(0, 120), vec![row("code_lines", 120, 80)]),
        (flat(6, 80), vec![]),
        (arguments(5), vec![]),
    ] {
        let (exit, report) = scan(&code, None);
        assert_eq!(exit, 0, "{code}");
        assert_eq!(rules(&report, "findings"), [], "{code}");
        assert_eq!(rules(&report, "warnings"), expected, "{code}");
    }
}

#[test]
fn cr064_a_policy_file_makes_a_limit_block_again() {
    for (config, code, expected) in [
        ("parameters = 4", arguments(5), row("parameters", 5, 4)),
        ("cyclomatic = 10", flat(12, 40), row("cyclomatic", 13, 10)),
        (
            "max_boolean_operators = 3",
            CONDITION.into(),
            row("max_boolean_operators", 5, 3),
        ),
        ("cognitive = 10", flat(11, 40), row("cognitive", 11, 10)),
        (
            "code_lines = 60\ncode_lines_min_cognitive = 0",
            flat(0, 61),
            row("code_lines", 61, 60),
        ),
    ] {
        let (exit, report) = scan(&code, Some(config));
        assert_eq!(exit, 1, "{config}");
        assert_eq!(rules(&report, "findings"), [expected], "{config}");
    }
}

#[test]
fn cr064_a_warn_table_replaces_the_built_in_warnings() {
    let (exit, report) = scan(&arguments(9), Some("[warn]\ncode_lines = 40"));
    assert_eq!(exit, 0);
    assert_eq!(rules(&report, "warnings"), []);
    let (exit, report) = scan(&arguments(9), Some("warn = {}"));
    assert_eq!((exit, rules(&report, "warnings")), (0, vec![]));
    let (exit, _) = scan(
        &arguments(1),
        Some("cognitive = 10\n[warn]\ncognitive = 12"),
    );
    assert_eq!(
        exit, 2,
        "a written warning must stay below its review limit"
    );
}

#[test]
fn cr064_the_report_shows_the_limits_it_applied() {
    let (_, report) = scan(&arguments(1), None);
    let policy = &report["policy"];
    assert_eq!(policy["cognitive"], 20);
    assert_eq!(policy["code_lines"], 80);
    assert_eq!(policy["code_lines_min_cognitive"], 6);
    assert_eq!(policy["nesting"], 4);
    assert_eq!(
        policy["warn"],
        serde_json::json!({"cognitive": 15, "cyclomatic": 10, "max_boolean_operators": 3, "parameters": 5})
    );
}

#[test]
fn cr064_the_example_files_are_the_built_in_policies() {
    let read = |name: &str| -> Policy {
        let path = format!("{}/examples/{name}", env!("CARGO_MANIFEST_DIR"));
        toml::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    };
    assert_eq!(read("strict.toml"), Policy::strict());
    let shown = |policy: &Policy| serde_json::to_value(policy).unwrap();
    assert_eq!(shown(&read("policy.toml")), shown(&Policy::default()));
    let strict = shown(&Policy::strict());
    for (metric, limit) in [
        ("cyclomatic", 10),
        ("cognitive", 15),
        ("parameters", 5),
        ("code_lines", 60),
        ("code_lines_min_cognitive", 0),
        ("nesting", 4),
        ("max_boolean_operators", 3),
        ("identical_branches", 0),
    ] {
        assert_eq!(strict[metric], limit, "{metric}");
    }
}

fn function(code: &str) -> Function {
    measure_source("a.js", code).unwrap().functions.remove(0)
}

fn verdict(before: &str, after: &str, policy: &Policy) -> &'static str {
    compare_function(Some(&function(before)), &function(after), policy)
        .unwrap()
        .verdict
}

#[test]
fn cr064_the_comparison_follows_the_same_rules() {
    let default = Policy::default();
    assert_eq!(verdict(&arguments(5), &arguments(9), &default), "continue");
    assert_eq!(
        verdict(&arguments(5), &arguments(9), &Policy::strict()),
        "review"
    );
    assert_eq!(verdict(&flat(0, 90), &flat(0, 99), &default), "continue");
    assert_eq!(
        verdict(&flat(5, 90), &flat(6, 90), &default),
        "review",
        "the exemption ends"
    );
    assert_eq!(verdict(&flat(6, 99), &flat(6, 90), &default), "continue");
    assert_eq!(verdict(&flat(20, 40), &flat(21, 40), &default), "review");
    assert_eq!(verdict(&flat(25, 40), &flat(24, 40), &default), "continue");
}
