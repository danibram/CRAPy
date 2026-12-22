//! Purpose: Test that extraction hints stay cheap in long files and name blocks a person can cut out.
//! Invariants: The cost follows the flagged functions, not the length of the file around them.
//! Verify: cargo test --locked --test hints_cost

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use tempfile::tempdir;

const HIGH_LIMITS: &str = "cognitive = 100000\ncode_lines = 100000\nnesting = 100000\n[warn]\n";

fn scan(root: &Path, limits: &str) -> (Duration, Value) {
    fs::write(root.join("policy.toml"), format!("hints = true\n{limits}")).unwrap();
    let mut best = None;
    for _ in 0..3 {
        let start = Instant::now();
        let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
            .current_dir(root)
            .args(["a.js", "--config", "policy.toml"])
            .arg("--json")
            .output()
            .unwrap();
        let time = start.elapsed();
        if best.as_ref().is_none_or(|(least, _)| time < *least) {
            best = Some((time, serde_json::from_slice(&output.stdout).unwrap()));
        }
    }
    best.unwrap()
}

/// A long file of short functions around a few that need a hint.
fn long_file(short: usize, flagged: usize) -> String {
    let small = "  if (a) { b(); }\n  c();\n  d();\n  e();\n  return a;\n";
    let step = "  for (const x of a) {\n    if (x.p) {\n      if (x.q) { go(x); }\n      if (x.r) { go(x); }\n    }\n  }\n";
    let mut code = String::new();
    for n in 0..short {
        code += &format!("function small{n}(a) {{\n{}}}\n", small.repeat(2));
        if n % (short / flagged) == 0 {
            code += &format!("function big{n}(a) {{\n{}}}\n", step.repeat(4));
        }
    }
    code
}

#[test]
fn cr065_hints_do_not_multiply_the_scan() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.js"), long_file(800, 16)).unwrap();
    let (plain, without) = scan(dir.path(), HIGH_LIMITS);
    let (hinted, with) = scan(dir.path(), "");
    assert!(without["hints"].as_array().unwrap().is_empty());
    assert_eq!(with["hints"].as_array().unwrap().len(), 16);
    assert!(
        hinted < plain * 3,
        "{hinted:?} with hints and {plain:?} without"
    );
}

#[test]
fn cr065_an_else_if_branch_is_not_a_block_to_extract() {
    let flat = "  if (a) { go(); }\n".repeat(14);
    let small = "    if (a.z) {\n      go(a);\n    }\n".repeat(4);
    let code = format!(
        "function f(a, b) {{\n{flat}  if (b.x) {{\n    go();\n  }} else if (a.y) {{\n{small}  }}\n}}\n"
    );
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.js"), &code).unwrap();
    let (_, report) = scan(dir.path(), "");
    let hint = &report["hints"][0];
    let line = hint["extract"]["line"].as_u64().unwrap() as usize;
    let first = code.lines().nth(line - 1).unwrap().trim_start();
    assert!(
        !first.starts_with('}') && !first.starts_with("else"),
        "{hint}"
    );
}
