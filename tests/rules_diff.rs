//! Purpose: Test how a comparison reports the opt-in rules.
//! Invariants: Only diagnostics on added or changed lines appear, and they never fail a ratchet.
//! Verify: cargo test --locked --test rules_diff

use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn output(root: &Path, args: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    (output.status.code().unwrap(), text)
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn cr024_a_comparison_shows_only_what_the_change_added() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let old = "function old(db) {\n  try { db.write(); } catch {}\n  return 1;\n}\n";
    fs::write(root.join("a.js"), old).unwrap();
    fs::write(
        root.join("crapy.toml"),
        "[rules]\nswallowed_error = \"warn\"\n",
    )
    .unwrap();
    git(root, &["init", "-q", "--template="]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "base"]);
    let edited = old.replace("return 1", "return 2")
        + "function fresh(db) {\n  try { db.write(); } catch {}\n}\n";
    fs::write(root.join("a.js"), edited).unwrap();
    let args = [".", "--diff=HEAD", "--ratchet", "--config", "crapy.toml"];
    let (exit, text) = output(root, &[&args[..], &["--json"]].concat());
    assert_eq!(exit, 0, "a rule never fails a ratchet");
    let report: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        report["candidate"]["diagnostics"].as_array().unwrap().len(),
        2
    );
    let added = report["comparison"]["diagnostics"].as_array().unwrap();
    assert_eq!(added.len(), 1, "{added:?}");
    assert_eq!(
        (&added[0]["function"], &added[0]["line"]),
        (&json!("fresh"), &json!(6))
    );
    let (_, text) = output(root, &args);
    assert!(
        text.contains("a.js:6") && !text.contains("a.js:2"),
        "{text}"
    );
}
