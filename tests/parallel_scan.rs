//! Purpose: Test that a directory scan shares its files between cores and still reports them in order.
//! Invariants: Two runs give the same bytes. Files and errors follow the path order.
//! Verify: cargo test --locked --test parallel_scan

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn json(root: &Path, path: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args([path, "--json"])
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn fastest(root: &Path, path: &str) -> Duration {
    let run = |_| {
        let start = Instant::now();
        json(root, path);
        start.elapsed()
    };
    (0..3).map(run).min().unwrap()
}

fn long(functions: usize) -> String {
    let body = "  if (a) { b(); }\n  for (const x of a) { c(x); }\n  return a;\n";
    (0..functions)
        .map(|n| format!("function f{n}(a) {{\n{body}}}\n"))
        .collect()
}

#[test]
fn cr070_several_files_take_less_than_one_after_another() {
    if std::thread::available_parallelism().is_ok_and(|n| n.get() < 4) {
        return;
    }
    let dir = tempdir().unwrap();
    for n in 0..8 {
        fs::write(dir.path().join(format!("f{n}.js")), long(1500)).unwrap();
    }
    let one = fastest(dir.path(), "f0.js");
    let all = fastest(dir.path(), ".");
    assert!(all < one * 5, "{all:?} for eight files, {one:?} for one");
}

#[test]
fn cr070_the_report_keeps_the_path_order() {
    let dir = tempdir().unwrap();
    let mut names = Vec::new();
    for n in 0..60 {
        let name = format!("d{}/f{n:02}.js", n % 3);
        let path = dir.path().join(&name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Early files take longer, so a scan that reports them as they finish loses the order.
        let code = if n % 10 == 7 {
            "function (".to_string()
        } else {
            long(200 - 3 * n) + &format!("const deep = {}1{};\n", "(".repeat(200), ")".repeat(200))
        };
        fs::write(path, code).unwrap();
        let reported = name.replace('/', std::path::MAIN_SEPARATOR_STR);
        names.push((reported, n % 10 == 7));
    }
    names.sort();
    let first = json(dir.path(), ".");
    assert_eq!(first, json(dir.path(), "."));
    let report: Value = serde_json::from_str(&first).unwrap();
    let files = report["files"].as_array().unwrap().iter();
    let files: Vec<_> = files.map(|f| f["path"].as_str().unwrap()).collect();
    let good = names.iter().filter(|(_, broken)| !broken);
    assert_eq!(files, good.map(|(name, _)| name).collect::<Vec<_>>());
    let errors = report["errors"].as_array().unwrap().iter();
    let errors: Vec<_> = errors
        .map(|e| e.as_str().unwrap().split(':').next().unwrap())
        .collect();
    let broken = names.iter().filter(|(_, broken)| *broken);
    assert_eq!(errors, broken.map(|(name, _)| name).collect::<Vec<_>>());
}

/// Workers need as much stack as the main thread, or one nested file ends the whole scan.
#[test]
fn cr070_deep_files_behave_as_they_do_alone() {
    let dir = tempdir().unwrap();
    for n in 0..12 {
        let depth = if n % 2 == 0 { 80 } else { 20_000 };
        let code = format!(
            "function f(a) {{ {}{} }}\n",
            "if (a) { ".repeat(depth),
            "}".repeat(depth)
        );
        fs::write(dir.path().join(format!("f{n:02}.js")), code).unwrap();
    }
    let report: Value = serde_json::from_str(&json(dir.path(), ".")).unwrap();
    assert_eq!(report["files"].as_array().unwrap().len(), 6);
    let errors = report["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 6);
    for error in errors {
        assert!(error.as_str().unwrap().contains("exceeds depth"), "{error}");
    }
}
