//! Purpose: Compare the Cargo subcommand with the standalone CLI.
//! Invariants: Both commands use the same inputs and must agree on output and exit status.
//! Verify: cargo test --locked --test cargo

use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn cargo_subcommand_matches_the_cli_outside_a_rust_project() {
    let root = tempdir().unwrap();
    let bin = Path::new(env!("CARGO_BIN_EXE_cargo-crapy"))
        .parent()
        .unwrap();
    let mut paths = vec![bin.to_owned()];
    paths.extend(env::split_paths(&env::var_os("PATH").unwrap()));
    let path = env::join_paths(paths).unwrap();
    let home = tempdir().unwrap();
    fs::create_dir(root.path().join("crapy")).unwrap();
    fs::write(
        root.path().join("crapy/demo.py"),
        "def cost(x):\n    return x\n",
    )
    .unwrap();
    fs::write(root.path().join("limits.toml"), "parameters = 0").unwrap();
    for (args, exit) in [
        (vec!["--version"], 0),
        (vec!["--help"], 0),
        (vec!["--json"], 0),
        (vec!["crapy", "--functions"], 0),
        (vec!["crapy", "--config", "limits.toml", "--json"], 1),
        (vec!["missing", "--json"], 2),
        (vec!["crapy", "--ratchet", "--json"], 2),
    ] {
        let direct = Command::new(env!("CARGO_BIN_EXE_crapy"))
            .current_dir(root.path())
            .args(&args)
            .output()
            .unwrap();
        let via_cargo = Command::new(env!("CARGO"))
            .current_dir(root.path())
            .env("PATH", &path)
            .env("CARGO_HOME", home.path())
            .arg("crapy")
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(direct.status.code(), Some(exit));
        assert_eq!(via_cargo.status.code(), Some(exit), "{via_cargo:?}");
        assert_eq!(via_cargo.stdout, direct.stdout, "{args:?}");
    }
}

fn cr007_git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "core.hooksPath=/dev/null", "-c", "user.name=Fixture"])
        .args(["-c", "user.email=fixture@example.invalid"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

fn cr007_cost(params: usize) -> String {
    let names = ["a", "b", "c", "d", "e", "f"];
    let list: Vec<String> = names[..params]
        .iter()
        .map(|n| format!("{n}: number"))
        .collect();
    format!(
        "export function cost({}) {{\n  return {};\n}}\n",
        list.join(", "),
        names[..params].join(" + ")
    )
}

#[test]
fn cr007_cargo_subcommand_matches_the_cli_for_the_ratchet() {
    let repo = tempdir().unwrap();
    let root = repo.path();
    let bin = Path::new(env!("CARGO_BIN_EXE_cargo-crapy"))
        .parent()
        .unwrap();
    let mut paths = vec![bin.to_owned()];
    paths.extend(env::split_paths(&env::var_os("PATH").unwrap()));
    let path = env::join_paths(paths).unwrap();
    let home = tempdir().unwrap();
    cr007_git(root, &["init", "--template="]);
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/review/shipping.ts"),
        root.join("shipping.ts"),
    )
    .unwrap();
    fs::write(root.join("cost.ts"), cr007_cost(5)).unwrap();
    cr007_git(root, &["add", "."]);
    cr007_git(root, &["commit", "-m", "base"]);
    let check = |args: &[&str], exit: i32| {
        let direct = Command::new(env!("CARGO_BIN_EXE_crapy"))
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        let via_cargo = Command::new(env!("CARGO"))
            .current_dir(root)
            .env("PATH", &path)
            .env("CARGO_HOME", home.path())
            .arg("crapy")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(direct.status.code(), Some(exit), "{args:?} {direct:?}");
        assert_eq!(via_cargo.status.code(), Some(exit), "{via_cargo:?}");
        assert_eq!(via_cargo.stdout, direct.stdout, "{args:?}");
    };
    let strict = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/strict.toml");
    let plain = ["--json", ".", "--config", strict];
    let diff = ["--json", ".", "--diff", "--config", strict];
    let ratchet = [
        "--json",
        ".",
        "--diff=HEAD",
        "--ratchet",
        "--config",
        strict,
    ];
    fs::write(root.join("cost.ts"), cr007_cost(6)).unwrap();
    check(&plain, 1);
    check(&diff, 1);
    check(&ratchet, 1);
    fs::write(root.join("cost.ts"), cr007_cost(5)).unwrap();
    check(&plain, 1);
    check(&diff, 1);
    check(&ratchet, 0);
    check(&["--json", ".", "--diff=no-such-ref", "--ratchet"], 2);
    fs::write(root.join("broken.ts"), "export function (((\n").unwrap();
    check(&ratchet, 2);
}
