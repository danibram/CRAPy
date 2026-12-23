//! Purpose: Test comparisons limited to one folder of a repository, each with its own policy.
//! Invariants: Paths are relative to the scanned folder. Changes outside it never count.
//! Verify: cargo test --locked --test diff_folder

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::{TempDir, tempdir};

const FLAT: &str = "def f(a):\n    return a\n";
const DEEP: &str = "def f(a):\n    if a:\n        if a > 1:\n            if a > 2:\n                return a\n    return 0\n";

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?} {output:?}");
}

fn repo() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for name in ["api/core", "web app"] {
        fs::create_dir_all(root.join(name)).unwrap();
        fs::write(root.join(name).join("a.py"), FLAT).unwrap();
    }
    fs::write(root.join("strict.toml"), "nesting = 1\n").unwrap();
    git(root, &["init", "-q"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "base"]);
    dir
}

/// Reports write paths with the separator of the system they run on.
fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

fn compare(cwd: &Path, path: &str, extra: &[&str]) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(cwd)
        .args([path, "--diff", "--ratchet", "--json"])
        .args(extra)
        .output()
        .unwrap();
    let json = serde_json::from_slice(&output.stdout).unwrap();
    (output.status.code().unwrap(), json)
}

#[test]
fn cr033_a_folder_is_compared_with_its_own_policy() {
    let dir = repo();
    let root = dir.path();
    fs::write(root.join("api/core/a.py"), DEEP).unwrap();

    let (code, report) = compare(root, "api", &["--config", "strict.toml"]);
    assert_eq!(
        (code, &report["verdict"]),
        (1, &"review".into()),
        "{report}"
    );
    let changes = report["comparison"]["changes"].as_array().unwrap();
    assert!(!changes.is_empty());
    for change in changes {
        assert_eq!(change["path"], native("core/a.py"));
    }
    assert_eq!(report["churn"]["files"][0]["path"], native("core/a.py"));
    assert_eq!(report["churn"]["files"][0]["commits"], 1);

    let (code, report) = compare(root, "api", &[]);
    assert_eq!(
        (code, &report["verdict"]),
        (0, &"continue".into()),
        "{report}"
    );
}

#[test]
fn cr033_changes_outside_the_folder_do_not_count() {
    let dir = repo();
    let root = dir.path();
    fs::write(root.join("api/core/a.py"), DEEP).unwrap();
    let (code, report) = compare(root, "web app", &["--config", "strict.toml"]);
    assert_eq!(
        (code, &report["verdict"]),
        (0, &"continue".into()),
        "{report}"
    );
    assert_eq!(report["comparison"]["changes"], serde_json::json!([]));
    assert_eq!(report["churn"]["files"], serde_json::json!([]));
}

#[test]
fn cr033_the_folder_can_be_the_current_directory() {
    let dir = repo();
    let root = dir.path();
    fs::write(root.join("api/core/a.py"), DEEP).unwrap();
    let policy = root.join("strict.toml");
    let extra = ["--config", policy.to_str().unwrap()];
    let (code, inside) = compare(&root.join("api"), ".", &extra);
    assert_eq!(code, 1, "{inside}");
    let (_, outside) = compare(root, "api", &extra);
    assert_eq!(inside, outside);
}

#[test]
fn cr033_a_folder_without_a_base_or_a_repository_stays_unverified() {
    let dir = repo();
    let root = dir.path();
    fs::create_dir(root.join("new")).unwrap();
    fs::write(root.join("new/a.py"), FLAT).unwrap();
    let (code, report) = compare(root, "new", &[]);
    assert_eq!(
        (code, &report["verdict"]),
        (2, &"unverified".into()),
        "{report}"
    );

    let plain = tempdir().unwrap();
    fs::write(plain.path().join("a.py"), FLAT).unwrap();
    let (code, report) = compare(plain.path(), ".", &[]);
    assert_eq!(
        (code, &report["verdict"]),
        (2, &"unverified".into()),
        "{report}"
    );

    let (code, report) = compare(root, ".git", &[]);
    assert_eq!(
        (code, &report["verdict"]),
        (2, &"unverified".into()),
        "{report}"
    );
}
