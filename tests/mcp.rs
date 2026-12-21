//! Purpose: Proof of CR-011, written from the ticket before the code: `crapy mcp` speaks MCP over stdio.
//! Invariants: Each case drives the real binary through stdin and stdout and checks its exit status.
//!   Every stdout line must be a JSON-RPC 2.0 message; diagnostics may only go to stderr.
//! Verify: cargo test --locked --test mcp cr011_

use serde_json::{Value, json};
use std::env;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Duration;

const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"proof","version":"0"}}}"#;
const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
const LIST: &str = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;

/// Runs a command with the given stdin, closes it, and kills the command if it has not ended in 30 s.
fn session(mut command: Command, input: &str) -> Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id().to_string();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(30));
        let _ = Command::new("kill").args(["-9", &pid]).status();
    });
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn crapy(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_crapy"));
    command.current_dir(dir).args(args);
    command
}

/// Every stdout line as JSON-RPC 2.0; a line that is not fails the test.
fn messages(out: &Output) -> Vec<Value> {
    String::from_utf8(out.stdout.clone())
        .unwrap()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let message: Value = serde_json::from_str(line)
                .unwrap_or_else(|e| panic!("stdout line is not JSON ({e}): {line}"));
            assert_eq!(message["jsonrpc"], "2.0", "stdout line is not JSON-RPC 2.0: {line}");
            message
        })
        .collect()
}

fn answer(messages: &[Value], id: Value) -> &Value {
    messages
        .iter()
        .find(|m| m["id"] == id)
        .unwrap_or_else(|| panic!("no response with id {id} in {messages:?}"))
}

fn lines(items: &[&str]) -> String {
    items.join("\n") + "\n"
}

#[test]
fn cr011_initialize_then_list_tools() {
    let dir = tempfile::tempdir().unwrap();
    let out = session(crapy(dir.path(), &["mcp"]), &lines(&[INIT, INITIALIZED, LIST]));
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let got = messages(&out);
    assert_eq!(got.len(), 2, "one response per request and none for a notification: {got:?}");
    let init = answer(&got, json!(1));
    assert!(init["result"]["protocolVersion"].is_string(), "{init}");
    assert_eq!(init["result"]["serverInfo"]["name"], "crapy", "{init}");
    assert!(init["result"]["capabilities"]["tools"].is_object(), "{init}");
    assert!(answer(&got, json!(2))["result"]["tools"].is_array());
}

#[test]
fn cr011_malformed_requests_get_errors_and_the_session_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let input = lines(&[
        INIT,
        INITIALIZED,
        "this is not json",
        r#"{"jsonrpc":"2.0","id":3,"method":"no/such/method"}"#,
        r#"{"jsonrpc":"2.0","id":4}"#,
        LIST,
    ]);
    let out = session(crapy(dir.path(), &["mcp"]), &input);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let got = messages(&out);
    assert_eq!(answer(&got, Value::Null)["error"]["code"], -32700);
    assert_eq!(answer(&got, json!(3))["error"]["code"], -32601);
    assert_eq!(answer(&got, json!(4))["error"]["code"], -32600);
    assert!(answer(&got, json!(2))["result"]["tools"].is_array(), "the session must survive bad input");
    assert_eq!(got.len(), 5, "{got:?}");
}

#[test]
fn cr011_a_directory_named_mcp_is_still_scanned_with_a_path() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("mcp")).unwrap();
    fs::write(dir.path().join("mcp/demo.py"), "def cost(x):\n    return x\n").unwrap();
    let scan = session(crapy(dir.path(), &["./mcp", "--json"]), "");
    assert_eq!(scan.status.code(), Some(0), "{scan:?}");
    let report: Value = serde_json::from_slice(&scan.stdout).unwrap();
    assert_eq!(report["verdict"], "continue");
    assert!(report.get("jsonrpc").is_none());
    // Negative control: the bare word starts the server, which ends quietly when stdin closes.
    let server = session(crapy(dir.path(), &["mcp"]), "");
    assert_eq!(server.status.code(), Some(0), "{server:?}");
    assert!(server.stdout.is_empty(), "{server:?}");
}

#[test]
fn cr011_the_cargo_wrapper_starts_the_same_server() {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let bin = Path::new(env!("CARGO_BIN_EXE_cargo-crapy")).parent().unwrap();
    let mut paths = vec![bin.to_owned()];
    paths.extend(env::split_paths(&env::var_os("PATH").unwrap()));
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .current_dir(dir.path())
        .env("PATH", env::join_paths(paths).unwrap())
        .env("CARGO_HOME", home.path())
        .args(["crapy", "mcp"]);
    let input = lines(&[INIT, INITIALIZED, LIST]);
    let via_cargo = session(cargo, &input);
    let direct = session(crapy(dir.path(), &["mcp"]), &input);
    assert_eq!(via_cargo.status.code(), Some(0), "{via_cargo:?}");
    assert_eq!(messages(&via_cargo), messages(&direct));
    assert_eq!(messages(&direct).len(), 2);
}
