//! Purpose: Test templates whose tag takes an array type, as Prisma and postgres.js queries do.
//! Invariants: Lines and metrics match the same file without the construct. Comparisons stay comparisons.
//! Verify: cargo test --locked --test parse_templates

use serde_json::Value;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

const AFTER: &str = "export function pick(a, b) {\n  if (a && b) {\n    for (const x of a) {\n      if (x & b) return x;\n    }\n  }\n  return null;\n}\n";

fn scan(name: &str, code: &str) -> Value {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join(name), code).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(dir.path())
        .args([name, "--json", "--functions"])
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap()
}

fn function(report: &Value, name: &str) -> Value {
    let list = report["files"][0]["functions"].as_array().unwrap();
    list.iter().find(|f| f["name"] == name).unwrap().clone()
}

/// The code before `pick` must not change where it is or how it measures.
fn accepted(name: &str, code: &str) -> Value {
    let report = scan(name, &format!("{code}\n{AFTER}"));
    assert_eq!(report["errors"], serde_json::json!([]), "{name}: {code}");
    assert_eq!(report["verdict"], "continue", "{name}: {code}");
    let plain = scan(name, AFTER);
    let (here, alone) = (function(&report, "pick"), function(&plain, "pick"));
    let moved = code.lines().count() as u64;
    assert_eq!(
        here["line"],
        alone["line"].as_u64().unwrap() + moved,
        "{code}"
    );
    for metric in [
        "cognitive",
        "cyclomatic",
        "nesting",
        "code_lines",
        "tokens",
        "parameters",
    ] {
        assert_eq!(here[metric], alone[metric], "{metric}: {code}");
    }
    report
}

fn adapted(name: &str, code: &str) {
    let report = accepted(name, code);
    let labels = report["files"][0]["syntax_adaptations"].as_array();
    assert!(labels.is_some_and(|l| !l.is_empty()), "{name}: {code}");
}

#[test]
fn cr068_a_tag_can_take_an_array_type() {
    for code in [
        "const r = p.$q<T[]>`a`;",
        "const r = q<T[]>`a ${b} c`;",
        "const r = q<T[], U>`a`;",
        "const r = q<T[][]>`a`;",
        "const r = q<string[]>`a`;",
        "const r = q<A.B[]>`a`;",
        "run(q<T[]>`a`, s<U[]>`b`);",
        "const r = z\n  ? []\n  : await p.$q<{ id: string; ok: boolean }[]>`\n  a ${b}\n`;",
        "const [a, b] = await Promise.all([\n  p.$q<{ id: string; at: Date }[]>`\n  a\n`,\n  p.$q<Row[]>`b`,\n]);",
    ] {
        adapted("a.ts", code);
        adapted("a.tsx", code);
    }
}

#[test]
fn cr068_a_comparison_before_a_template_is_left_alone() {
    for code in [
        "const r = a < b[0] ? `x` : `y`;",
        "const r = q<T[]>; const t = `a`;",
        "const r = a[0] > `x` && a < b[1];",
    ] {
        let report = accepted("a.ts", code);
        let file = &report["files"][0];
        assert!(file.get("syntax_adaptations").is_none(), "{code}");
    }
}

#[test]
fn cr068_a_broken_tag_stays_unverified() {
    for code in [
        "const r = q<T[>`a`;",
        "const r = q<T[]]>`a`;",
        "const r = q<[]T>`a`;",
    ] {
        let report = scan("a.ts", &format!("{code}\n{AFTER}"));
        assert_eq!(report["verdict"], "unverified", "{code}");
    }
}
