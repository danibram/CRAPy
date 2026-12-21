//! Purpose: Proof of CR-016, slice 1: the release ships the CLI path that E1 and E1b support, and keeps
//!   the MCP prototype behind the off-by-default `mcp` Cargo feature.
//! Invariants: A default build never starts an MCP server: `crapy mcp` says how to get it and exits 2
//!   without reading stdin, and `--help` does not mention it. `crapy ./mcp` still scans that path.
//! Verify: cargo test --locked --test agent_path

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Command;

fn crapy(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_crapy"));
    command.current_dir(dir).args(args);
    command
}

fn manifest() -> toml::Value {
    let text =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    toml::from_str(&text).unwrap()
}

#[test]
fn cr016_mcp_is_an_optional_feature_that_is_off_by_default() {
    let manifest = manifest();
    let features = manifest["features"]
        .as_table()
        .expect("Cargo.toml declares [features]");
    assert_eq!(features["mcp"], toml::Value::Array(vec![]), "mcp = []");
    let default = features
        .get("default")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    assert!(
        !default.iter().any(|f| f.as_str() == Some("mcp")),
        "mcp is not a default feature"
    );
}

#[test]
fn cr016_the_mcp_proof_only_builds_with_the_feature() {
    let text =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mcp.rs")).unwrap();
    assert!(
        text.contains("#![cfg(feature = \"mcp\")]"),
        "tests/mcp.rs is gated on the mcp feature"
    );
}

/// What a default build does with `crapy mcp`; with the feature on, tests/mcp.rs covers the server.
#[cfg(not(feature = "mcp"))]
mod default_build {
    use super::crapy;
    use std::process::{Command, Output, Stdio};
    use std::thread;
    use std::time::Duration;

    /// Runs a command with stdin left open and empty, and kills it if it has not ended in 20 s.
    fn run_open(mut command: Command) -> Output {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id().to_string();
        let stdin = child.stdin.take().unwrap();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(20));
            drop(stdin);
            let _ = Command::new("kill").args(["-9", &pid]).status();
        });
        child.wait_with_output().unwrap()
    }

    #[test]
    fn cr016_a_default_build_does_not_serve_mcp() {
        let dir = tempfile::tempdir().unwrap();
        let out = run_open(crapy(dir.path(), &["mcp"]));
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(
            out.stdout.is_empty(),
            "nothing on stdout: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("--features mcp"), "{err}");
        assert!(err.contains("docs/agents.md"), "{err}");
    }

    #[test]
    fn cr016_help_does_not_offer_mcp() {
        let dir = tempfile::tempdir().unwrap();
        let out = crapy(dir.path(), &["--help"]).output().unwrap();
        assert!(out.status.success());
        assert!(
            !String::from_utf8_lossy(&out.stdout)
                .to_lowercase()
                .contains("mcp")
        );
    }
}

#[test]
fn cr016_a_folder_named_mcp_is_still_scanned() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("mcp")).unwrap();
    let mut file = fs::File::create(dir.path().join("mcp/add.py")).unwrap();
    writeln!(file, "def add(a, b):\n    return a + b").unwrap();
    let out = crapy(dir.path(), &["./mcp", "--json"]).output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["summary"]["files"], 1, "{report}");
}
