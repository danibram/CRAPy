//! Purpose: Test that extraction hints stay cheap in a bundle that keeps its modules in one expression.
//! Invariants: The cost follows the flagged functions, not the length of the file around them.
//! Verify: cargo test --locked --test hints_bundle

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use tempfile::{TempDir, tempdir};

const STEP: &str = "  for (const x of a) {\n    if (x.p) {\n      if (x.q) { go(x); }\n      if (x.r) { go(x); }\n    }\n  }\n";
const SMALL: &str = "    if (a) { b(); }\n    c();\n    d();\n    return a;\n";

fn project(code: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.js"), code).unwrap();
    fs::write(dir.path().join("on.toml"), "hints = true\n").unwrap();
    dir
}

fn crapy(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn json(root: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&crapy(root, args)).unwrap()
}

/// A bundle keeps its modules in one array or object, as webpack writes them.
fn bundle(open: &str, close: &str, keyed: bool) -> String {
    let mut code = format!("(function (m) {{ m[0](); }})({open}\n");
    for n in 0..300 {
        let key = if keyed {
            format!("k{n}: ")
        } else {
            String::new()
        };
        let body = if n % 60 == 0 {
            STEP.repeat(5)
        } else {
            SMALL.repeat(6)
        };
        code += &format!("  {key}function (t, e, i) {{\n{body}  }},\n");
    }
    code + close + ");\n"
}

fn fastest(root: &Path, args: &[&str]) -> Duration {
    let run = |_| {
        let start = Instant::now();
        crapy(root, args);
        start.elapsed()
    };
    (0..3).map(run).min().unwrap()
}

#[test]
fn cr069_hints_stay_cheap_in_a_bundle() {
    for (open, close, keyed) in [("[", "]", false), ("{", "}", true)] {
        let dir = project(&bundle(open, close, keyed));
        let report = json(dir.path(), &["a.js", "--json", "--config", "on.toml"]);
        assert_eq!(report["hints"].as_array().map(Vec::len), Some(5));
        let whole = report["hints"].as_array().unwrap();
        assert!(whole.iter().all(|hint| hint["extract"].is_object()));
        let plain = fastest(dir.path(), &["a.js", "--json"]);
        let hinted = fastest(dir.path(), &["a.js", "--json", "--config", "on.toml"]);
        assert!(
            hinted < plain * 4,
            "{hinted:?} with hints, {plain:?} without"
        );
    }
}
