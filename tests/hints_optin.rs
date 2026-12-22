//! Purpose: Test that extraction hints appear only when a policy asks for them.
//! Invariants: The finding, verdict and exit code are the same with and without hints.
//! Verify: cargo test --locked --features mcp --test hints_optin

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::{TempDir, tempdir};

const STEP: &str = "  for (const x of a) {\n    if (x.p) {\n      if (x.q) { go(x); }\n      if (x.r) { go(x); }\n    }\n  }\n";

fn project(code: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.js"), code).unwrap();
    fs::write(dir.path().join("on.toml"), "hints = true\n").unwrap();
    fs::write(dir.path().join("off.toml"), "hints = false\n").unwrap();
    dir
}

fn crapy(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
    )
}

fn json(root: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&crapy(root, args).1).unwrap()
}

#[test]
fn cr069_a_plain_run_reports_the_finding_without_advice() {
    let dir = project(&format!("function big(a) {{\n{}}}\n", STEP.repeat(4)));
    for args in [&["a.js"][..], &["a.js", "--config", "off.toml"][..]] {
        let (code, text) = crapy(dir.path(), args);
        assert_eq!(code, Some(1));
        assert!(text.contains("a.js:1 big"), "{text}");
        for word in ["Extract lines", "contribute", "Stop here", "No suitable"] {
            assert!(!text.contains(word), "{text}");
        }
        let report = json(dir.path(), &[args, &["--json"]].concat());
        assert!(report.get("hints").is_none());
        assert!(report["policy"].get("hints").is_none());
    }
}

#[test]
fn cr069_a_policy_turns_the_hints_on_without_changing_the_result() {
    let dir = project(&format!("function big(a) {{\n{}}}\n", STEP.repeat(4)));
    let (code, text) = crapy(dir.path(), &["a.js", "--config", "on.toml"]);
    assert_eq!(code, Some(1));
    assert!(text.contains("  Lines "), "{text}");
    let with = json(dir.path(), &["a.js", "--config", "on.toml", "--json"]);
    let plain = json(dir.path(), &["a.js", "--json"]);
    assert_eq!(with["hints"].as_array().unwrap().len(), 1);
    for field in ["findings", "warnings", "files", "summary", "verdict"] {
        assert_eq!(with[field], plain[field], "{field}");
    }
}

#[test]
fn cr069_a_comparison_follows_the_policy() {
    let dir = project("function big(a) { return a; }\n");
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .current_dir(dir.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap()
            .status;
        assert!(status.success());
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "base"]);
    let code = format!("function big(a) {{\n{}}}\n", STEP.repeat(4));
    fs::write(dir.path().join("a.js"), code).unwrap();
    let plain = json(dir.path(), &[".", "--diff", "--json"]);
    assert!(plain["comparison"].get("hints").is_none());
    assert!(plain["candidate"].get("hints").is_none());
    let with = json(
        dir.path(),
        &[".", "--diff", "--json", "--config", "on.toml"],
    );
    assert_eq!(with["comparison"]["hints"].as_array().unwrap().len(), 1);
}

/// Asks the MCP server to explain the only function, with or without a policy file.
#[cfg(feature = "mcp")]
fn explained(root: &Path, config: Option<&str>) -> Value {
    use std::io::Write;
    use std::process::Stdio;

    let mut arguments = serde_json::json!({"path": "a.js", "line": 1});
    if let Some(config) = config {
        arguments["config"] = config.into();
    }
    let call = serde_json::json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "explain_function", "arguments": arguments},
    });
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"proof","version":"0"}}}"#;
    let ready = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    let mut server = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    input
        .write_all(format!("{init}\n{ready}\n{call}\n").as_bytes())
        .unwrap();
    drop(input);
    let output = server.wait_with_output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let response: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    let result = &response["result"]["structuredContent"];
    assert_eq!(result["function"]["name"], "big", "{response}");
    result.clone()
}

#[cfg(feature = "mcp")]
#[test]
fn cr069_the_mcp_server_follows_the_policy() {
    let dir = project(&format!("function big(a) {{\n{}}}\n", STEP.repeat(4)));
    assert!(explained(dir.path(), None).get("hint").is_none());
    assert!(
        explained(dir.path(), Some("off.toml"))
            .get("hint")
            .is_none()
    );
    let with = explained(dir.path(), Some("on.toml"));
    assert_eq!(with["hint"]["function"], "big", "{with}");
}
