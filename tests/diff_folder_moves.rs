//! Purpose: Record what happens when code moves between two folders that are checked apart.
//! Invariants: From the root a move is not new debt. A folder run only sees code arrive.
//! Verify: cargo test --locked --test diff_folder_moves

use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

const DEBT: &str = "def moved(a):\n    if a:\n        if a > 1:\n            if a > 2:\n                if a > 3:\n                    if a > 4:\n                        return a\n    return 0\n";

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

fn code(root: &Path, path: &str) -> Option<i32> {
    Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args([path, "--diff", "--ratchet"])
        .output()
        .unwrap()
        .status
        .code()
}

#[test]
fn cr033_old_debt_that_moves_counts_only_where_it_arrives() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for name in ["api", "web"] {
        fs::create_dir(root.join(name)).unwrap();
        fs::write(root.join(name).join("a.py"), "def f(a):\n    return a\n").unwrap();
    }
    fs::write(root.join("api/m.py"), DEBT).unwrap();
    git(root, &["init", "-q"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "base"]);
    fs::rename(root.join("api/m.py"), root.join("web/m.py")).unwrap();
    assert_eq!(code(root, "."), Some(0));
    assert_eq!(code(root, "api"), Some(0));
    assert_eq!(code(root, "web"), Some(1));
}
