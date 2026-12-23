//! Purpose: Test the extraction hint that goes with each function over a review limit.
//! Invariants: Every figure in a hint can be reproduced by editing the source and measuring it again.
//!   Hints never change findings, verdicts or scores.
//! Verify: cargo test --locked --test hints

use crapy::{Function, measure_source};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn output(root: &Path, args: &[&str]) -> (i32, String) {
    fs::write(root.join("policy.toml"), "hints = true\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(args)
        .args(["--config", "policy.toml"])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    (output.status.code().unwrap(), text)
}

fn scan(name: &str, code: &str) -> Value {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join(name), code).unwrap();
    serde_json::from_str(&output(dir.path(), &[name, "--json"]).1).unwrap()
}

fn hint(name: &str, code: &str) -> Value {
    let report = scan(name, code);
    assert_eq!(report["hints"].as_array().unwrap().len(), 1, "{report}");
    report["hints"][0].clone()
}

fn first(name: &str, code: &str) -> Function {
    measure_source(name, code).unwrap().functions.remove(0)
}

fn measures(f: &Function) -> Value {
    json!({"cognitive": f.cognitive, "code_lines": f.code_lines, "nesting": f.nesting})
}

fn span(block: &Value) -> (usize, usize) {
    let line = |key: &str| block[key].as_u64().unwrap() as usize;
    (line("line"), line("end"))
}

/// Replaces whole lines with one placeholder statement and leaves the rest of the file in place.
fn without(code: &str, (line, end): (usize, usize), placeholder: &str) -> String {
    let mut lines: Vec<_> = code.lines().map(str::to_owned).collect();
    let indent = lines[line - 1].len() - lines[line - 1].trim_start().len();
    lines[line - 1] = format!("{}{placeholder}", " ".repeat(indent));
    lines[line..end].fill(String::new());
    lines.join("\n") + "\n"
}

fn alone(code: &str, (line, end): (usize, usize), open: &str, close: &str) -> String {
    let body: Vec<_> = code.lines().skip(line - 1).take(end + 1 - line).collect();
    format!("{open}\n{}\n{close}\n", body.join("\n"))
}

const JS: &str = "function report(rows, limit, out) {
  let total = 0;
  if (!rows) { return out; }
  if (limit < 0) { limit = 0; }
  for (const row of rows) {
    if (row.open) {
      if (row.value > limit) {
        total += row.value;
      } else if (row.value < 0) {
        total -= 1;
      }
    }
    if (row.closed) { total += 2; }
  }
  if (out.verbose) {
    for (const row of rows) {
      if (row.name) {
        if (row.value) { out.push(row.name); }
      }
    }
  }
  return total;
}
";

const PY: &str = "def report(rows, limit, out):
    total = 0
    if not rows:
        return out
    if limit < 0:
        limit = 0
    for row in rows:
        if row.open:
            if row.value > limit:
                total += row.value
            elif row.value < 0:
                total -= 1
        if row.closed:
            total += 2
    if out.verbose:
        for row in rows:
            if row.name:
                if row.value:
                    out.append(row.name)
    return total
";

const GO: &str = "package a

func report(rows []Row, limit int, out *Out) int {
    total := 0
    if rows == nil {
        return 0
    }
    if limit < 0 {
        limit = 0
    }
    for _, row := range rows {
        if row.open {
            if row.value > limit {
                total += row.value
            } else if row.value < 0 {
                total -= 1
            }
        }
        if row.closed {
            total += 2
        }
    }
    if out.verbose {
        for _, row := range rows {
            if row.name != \"\" {
                if row.value > 0 {
                    out.push(row.name)
                }
            }
        }
    }
    return total
}
";

const RS: &str = "fn report(rows: &[Row], mut limit: i32, out: &mut Out) -> i32 {
    let mut total = 0;
    if rows.is_empty() {
        return 0;
    }
    if limit < 0 {
        limit = 0;
    }
    for row in rows {
        if row.open {
            if row.value > limit {
                total += row.value;
            } else if row.value < 0 {
                total -= 1;
            }
        }
        if row.closed {
            total += 2;
        }
    }
    if out.verbose {
        for row in rows {
            if row.named {
                if row.value > 0 {
                    out.push(row.value);
                }
            }
        }
    }
    total
}
";

fn typescript() -> String {
    JS.replace(
        "rows, limit, out)",
        "rows: Row[], limit: number, out: Out): number",
    )
}

#[test]
fn cr065_the_figures_repeat_when_the_block_is_removed_or_measured_alone() {
    let ts = typescript();
    for (name, code, placeholder, open, close) in [
        ("a.js", JS, ";", "function g() {", "}"),
        ("a.ts", ts.as_str(), ";", "function g() {", "}"),
        ("a.py", PY, "pass", "def g():", ""),
        ("a.go", GO, ";", "package a\nfunc g() {", "}"),
        ("a.rs", RS, ";", "fn g() {", "}"),
    ] {
        let hint = hint(name, code);
        let now = first(name, code);
        assert_eq!(hint["measures"], measures(&now), "{name}");
        let block = &hint["extract"];
        let left = first(name, &without(code, span(block), placeholder));
        assert_eq!(block["remaining"], measures(&left), "{name} {block}");
        let moved = first(name, &alone(code, span(block), open, close));
        assert_eq!(block["extracted"], measures(&moved), "{name} {block}");
        assert_eq!(block["enough"], true, "{name}");
        assert!(left.cognitive <= 20 && moved.cognitive <= 20);
        for spot in hint["hotspots"].as_array().unwrap() {
            let rest = first(name, &without(code, span(spot), placeholder));
            assert_eq!(
                spot["cognitive"],
                now.cognitive - rest.cognitive,
                "{name} {spot}"
            );
        }
    }
}

#[test]
fn cr065_the_block_with_the_fewest_values_wins() {
    let block = &hint("a.js", JS)["extract"];
    assert_eq!(span(block), (15, 21));
    assert_eq!(block["inputs"], json!(["out", "rows"]));
    assert_eq!(block["outputs"], json!([]));
    assert_eq!(block["returns"], false);
}

/// Seven separate conditions, a block and three more nested conditions, for a cognitive value over 20.
fn around(block: &str) -> String {
    let flat = "  if (a) { go(); }\n".repeat(14);
    format!("function f(a, list) {{\n{flat}{block}  return a;\n}}\n")
}

#[test]
fn cr065_outputs_returns_and_this_are_reported() {
    let changed = around(
        "  let sum = 0;\n  for (const x of list) {\n    if (x) {\n      if (x.y) { sum += x; }\n    }\n    if (x.z) { sum += 2; }\n  }\n  go(sum);\n",
    );
    let block = &hint("a.js", &changed)["extract"];
    assert_eq!(span(block), (17, 22));
    assert_eq!(block["inputs"], json!(["list", "sum"]));
    assert_eq!(block["outputs"], json!(["sum"]));

    let returning = around(
        "  for (const x of list) {\n    if (x) {\n      if (x.y) { return this.name; }\n    }\n    if (x.z) { go(); }\n  }\n",
    );
    let block = &hint("a.js", &returning)["extract"];
    assert_eq!(block["inputs"], json!(["list", "this"]));
    assert_eq!(block["returns"], true);

    let declared = "fn f(a: bool, list: &[X]) -> i32 {\n".to_owned()
        + &"    if a { go(); }\n".repeat(20)
        + "    let best = match list.first() {\n        Some(x) => {\n            if x.a {\n                if x.b { 1 } else { 2 }\n            } else { 3 }\n        }\n        None => 0,\n    };\n    best\n}\n";
    let block = &hint("a.rs", &declared)["extract"];
    assert_eq!(span(block), (22, 29));
    assert_eq!(block["outputs"], json!(["best"]));
}

#[test]
fn cr065_a_block_that_jumps_out_or_does_too_little_is_not_proposed() {
    let jumping = "function f(rows) {\n  for (const r of rows) {\n    if (r.a) {\n      if (r.b) {\n        if (r.c) { continue; }\n        if (r.d) { go(); }\n      }\n      if (r.e) {\n        if (r.f) { break; }\n      }\n    }\n    if (r.g) { continue; }\n  }\n}\n";
    let result = hint("a.js", jumping);
    assert_eq!(result["extract"], Value::Null, "{result}");
    assert!(!result["hotspots"].as_array().unwrap().is_empty());

    let small = "def f(rows):\n    while a:\n        while b:\n            while c:\n                while d:\n                    for x in rows:\n                        go(x)\n                        go(x)\n";
    let result = hint("a.py", small);
    assert_eq!(result["measures"]["nesting"], 5);
    if let Some(block) = result["extract"].as_object() {
        assert!(block["extracted"]["cognitive"].as_u64().unwrap() >= 3);
    }

    let flat = "function f(a) {\n".to_owned() + &"  if (a) { go(); }\n".repeat(22) + "}\n";
    assert_eq!(hint("a.js", &flat)["extract"], Value::Null);
}

#[test]
fn cr065_a_partial_step_says_it_is_not_enough() {
    let step = "  for (const x of list) {\n    if (x) {\n      if (x.y) {\n        if (x.z) { go(); }\n      }\n    }\n  }\n";
    let hint = hint("a.js", &around(&step.repeat(3)));
    let block = &hint["extract"];
    assert_eq!(block["enough"], false);
    assert_eq!(block["extracted"]["cognitive"], 10);
    assert_eq!(block["remaining"]["cognitive"], 34);
}

#[test]
fn cr065_hotspots_point_at_the_inner_lines() {
    let nested = "function f(rows) {\n  for (const r of rows) {\n    go(r);\n    if (r.a) {\n      if (r.b) {\n        while (r.c) {\n          if (r.d) { go(); }\n        }\n      }\n    }\n    go(r);\n    go(r);\n    go(r);\n    if (r.e) {\n      if (r.f) {\n        if (r.g) { go(); }\n      }\n    }\n  }\n}\n";
    let spots = hint("a.js", nested)["hotspots"].clone();
    let spots = spots.as_array().unwrap();
    assert!((1..=3).contains(&spots.len()));
    let mut spans: Vec<_> = spots.iter().map(span).collect();
    assert!(
        !spans.contains(&(2, 19)),
        "the outer loop is the whole function"
    );
    spans.sort_unstable();
    assert!(
        spans.windows(2).all(|pair| pair[0].1 < pair[1].0),
        "{spans:?}"
    );
    let costs: Vec<_> = spots.iter().map(|s| s["cognitive"].as_u64()).collect();
    assert!(costs.is_sorted_by(|a, b| a >= b));
}

#[test]
fn cr065_only_functions_over_a_shape_limit_get_a_hint() {
    let passing = scan("a.js", "function f(a) { return a; }\n");
    assert_eq!(passing["hints"], json!([]));
    let branches = "function f(a) {\n  if (a) { return b(); } else { return b(); }\n}\n";
    let report = scan("a.js", branches);
    assert_eq!(report["findings"][0]["metric"], "identical_branches");
    assert_eq!(report["hints"], json!([]));
}

#[test]
fn cr078_gaps_between_siblings_preserve_every_hint_and_original_line() {
    let method = JS.trim_start_matches("function ");
    let python = PY.trim_end().replace('\n', "\n    ");
    let go = GO.trim_start_matches("package a\n");
    let gap = " ".repeat(20_000);
    for (name, code) in [
        (
            "a.js",
            format!("class A {{\n{method}GAP\n{method}}}\nGAP\n{JS}"),
        ),
        (
            "a.py",
            format!("class A:\n    {python}\nGAP\n    {python}\nGAP\n{PY}"),
        ),
        (
            "a.go",
            format!("// Café\npackage a\n{go}GAP\n{go}GAP\n{go}"),
        ),
    ] {
        let expected = scan(name, &code.replace("GAP", ""))["hints"].clone();
        assert_eq!(expected.as_array().unwrap().len(), 3, "{name}");
        for hint in expected.as_array().unwrap() {
            assert!(hint["extract"].is_object(), "{name} {hint}");
        }
        let padded = scan(name, &code.replace("GAP", &gap));
        assert_eq!(padded["hints"], expected, "{name}");
    }
}
