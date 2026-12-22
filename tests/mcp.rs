#![cfg(feature = "mcp")]

//! Purpose: Proof of CR-011 to CR-013, written from the tickets before the code: `crapy mcp` speaks MCP
//!   over stdio and its read-only tools give the same evidence as the CLI.
//! Invariants: Each case drives the real binary through stdin and stdout and checks its exit status.
//!   Every stdout line must be a JSON-RPC 2.0 message; diagnostics may only go to stderr. Tool results
//!   are compared with `crapy <path> --json --explain`, or `crapy <path> --diff=<base> --json` for
//!   compare_changes, run in the same folder.
//! Verify: cargo test --locked --test mcp

use serde_json::{Value, json};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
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
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn crapy(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_crapy"));
    command.current_dir(dir).args(args);
    command
}

/// Every stdout line as JSON-RPC 2.0; a line that is not fails the test.
#[rustfmt::skip]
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
    let out = session(
        crapy(dir.path(), &["mcp"]),
        &lines(&[INIT, INITIALIZED, LIST]),
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let got = messages(&out);
    assert_eq!(
        got.len(),
        2,
        "one response per request and none for a notification: {got:?}"
    );
    let init = answer(&got, json!(1));
    assert!(init["result"]["protocolVersion"].is_string(), "{init}");
    assert_eq!(init["result"]["serverInfo"]["name"], "crapy", "{init}");
    assert!(
        init["result"]["capabilities"]["tools"].is_object(),
        "{init}"
    );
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
    assert!(
        answer(&got, json!(2))["result"]["tools"].is_array(),
        "the session must survive bad input"
    );
    assert_eq!(got.len(), 5, "{got:?}");
}

#[test]
fn cr011_a_directory_named_mcp_is_still_scanned_with_a_path() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("mcp")).unwrap();
    fs::write(
        dir.path().join("mcp/demo.py"),
        "def cost(x):\n    return x\n",
    )
    .unwrap();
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
    let bin = Path::new(env!("CARGO_BIN_EXE_cargo-crapy"))
        .parent()
        .unwrap();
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

// CR-012 · analyze_path and explain_function

const SHIPPING: &str = "export function shippingCost(total: number, express: boolean): number {\n  if (express) {\n    return total >= 100 ? 0 : 5;\n  } else {\n    return total >= 100 ? 0 : 5;\n  }\n}\n";
const SHIPPING_FIXED: &str = "export function shippingCost(total: number, express: boolean): number {\n  if (express) {\n    return 10;\n  }\n  return total >= 100 ? 0 : 5;\n}\n";
const NESTED: &str = "export function outer(a: number): number {\n  function inner(b: number): number {\n    if (b > 1) { return b; }\n    return 0;\n  }\n  return inner(a) + 1;\n}\nexport const left = (x: number) => x + 1, right = (y: number) => y * 2;\n";

/// One `crapy mcp` session driven request by request, so files can change between requests.
struct Live {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: i64,
}

impl Live {
    fn start(dir: &Path) -> Live {
        let mut child = crapy(dir, &["mcp"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id().to_string();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(60));
            let _ = Command::new("kill").args(["-9", &pid]).status();
        });
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut live = Live {
            child,
            input,
            output,
            next: 100,
        };
        let init = live.request(INIT);
        assert!(init["result"].is_object(), "{init}");
        writeln!(live.input, "{INITIALIZED}").unwrap();
        live
    }

    /// Sends one request line and returns the response with its id; every line read must be JSON-RPC.
    fn request(&mut self, line: &str) -> Value {
        let sent: Value = serde_json::from_str(line).unwrap();
        writeln!(self.input, "{line}").unwrap();
        loop {
            let mut text = String::new();
            assert!(
                self.output.read_line(&mut text).unwrap() > 0,
                "the server closed stdout"
            );
            #[rustfmt::skip]
            let message: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("not JSON ({e}): {text}"));
            assert_eq!(message["jsonrpc"], "2.0", "{text}");
            if message["id"] == sent["id"] {
                return message;
            }
        }
    }

    /// Calls a tool and returns the whole JSON-RPC response.
    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        self.next += 1;
        let line = json!({"jsonrpc": "2.0", "id": self.next, "method": "tools/call", "params": {"name": tool, "arguments": arguments}});
        self.request(&line.to_string())
    }

    /// Calls a tool that must succeed and returns its structured result.
    fn result(&mut self, tool: &str, arguments: Value) -> Value {
        let response = self.call(tool, arguments.clone());
        let result = &response["result"];
        assert!(result.is_object(), "{tool} {arguments} gave {response}");
        assert_ne!(
            result["isError"], true,
            "{tool} {arguments} gave {response}"
        );
        assert!(result["content"].is_array(), "{response}");
        result["structuredContent"].clone()
    }

    fn end(mut self) {
        drop(self.input);
        assert_eq!(self.child.wait().unwrap().code(), Some(0));
    }
}

/// `crapy <path> --json --explain` from the same folder, as the CLI's evidence.
fn cli_json(dir: &Path, path: &str) -> Value {
    let out = session(crapy(dir, &[path, "--json", "--explain"]), "");
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"))
}

/// CLI findings in the tool's shape: `metric` is called `rule`.
fn cli_findings(report: &Value) -> Vec<Value> {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| json!({"file": f["file"], "function": f["function"], "line": f["line"], "rule": f["metric"], "value": f["value"], "bound": f["bound"], "limit": f["limit"]}))
        .collect()
}

fn findings(result: &Value) -> Vec<Value> {
    result["findings"].as_array().unwrap().clone()
}

#[rustfmt::skip]
fn names(list: &Value) -> Vec<String> {
    list.as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn cr012_both_tools_are_listed_with_an_input_schema() {
    let dir = tempfile::tempdir().unwrap();
    let out = session(
        crapy(dir.path(), &["mcp"]),
        &lines(&[INIT, INITIALIZED, LIST]),
    );
    let tools = answer(&messages(&out), json!(2))["result"]["tools"].clone();
    let listed = names(&tools);
    assert!(listed.iter().any(|n| n == "analyze_path"), "{tools}");
    assert!(listed.iter().any(|n| n == "explain_function"), "{tools}");
    for tool in tools.as_array().unwrap() {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert_eq!(
            tool["inputSchema"]["properties"]["config"]["type"],
            "string"
        );
    }
}

#[test]
fn cr012_analyze_path_gives_the_cli_verdict_and_findings_for_shipping_cost() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("shipping.ts"), SHIPPING).unwrap();
    let cli = cli_json(dir.path(), "shipping.ts");
    let mut live = Live::start(dir.path());
    let result = live.result("analyze_path", json!({"path": "shipping.ts"}));
    assert_eq!(result["verdict"], "review");
    assert_eq!(result["verdict"], cli["verdict"]);
    assert_eq!(findings(&result), cli_findings(&cli));
    assert_eq!(result["counts"]["files"], cli["summary"]["files"]);
    assert_eq!(result["counts"]["functions"], cli["summary"]["functions"]);
    assert_eq!(
        result["counts"]["flagged"],
        cli["summary"]["flagged_functions"]
    );
    assert_eq!(result["errors"], cli["errors"]);
    assert!(result["next_cursor"].is_null(), "{result}");
    live.end();
}

#[test]
fn cr012_explain_function_gives_the_cli_explanation_for_shipping_cost() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("shipping.ts"), SHIPPING).unwrap();
    let cli = cli_json(dir.path(), "shipping.ts");
    let function = &cli["files"][0]["functions"][0];
    let mut live = Live::start(dir.path());
    let result = live.result(
        "explain_function",
        json!({"path": "shipping.ts", "line": 3}),
    );
    assert_eq!(result["function"]["name"], "shippingCost");
    assert_eq!(result["function"]["line"], 1);
    assert_eq!(result["model"], cli["health_model"]);
    assert_eq!(result["verdict"], function["verdict"]);
    assert_eq!(result["health"], function["structural_health"]);
    assert_eq!(result["points_lost"], function["health_points_lost"]);
    let violations = result["violations"].as_array().unwrap();
    assert!(
        violations
            .iter()
            .any(|v| v["rule"] == "identical_branches" && v["line"] == 2),
        "{result}"
    );
    assert_eq!(result["alternatives"], json!([]));
    // Negative control: a line outside every function is a tool error, not a protocol error.
    let outside = live.call(
        "explain_function",
        json!({"path": "shipping.ts", "line": 40}),
    );
    assert_eq!(outside["result"]["isError"], true, "{outside}");
    live.end();
}

#[test]
fn cr012_explain_function_picks_the_innermost_function_and_reports_ties() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("nested.ts"), NESTED).unwrap();
    let mut live = Live::start(dir.path());
    assert_eq!(
        live.result("explain_function", json!({"path": "nested.ts", "line": 3}))["function"]["name"],
        "inner"
    );
    assert_eq!(
        live.result("explain_function", json!({"path": "nested.ts", "line": 6}))["function"]["name"],
        "outer"
    );
    let tie = live.result("explain_function", json!({"path": "nested.ts", "line": 8}));
    let mut both = vec![tie["function"]["name"].as_str().unwrap().to_owned()];
    both.extend(names(&tie["alternatives"]));
    both.sort();
    assert_eq!(both, ["left", "right"], "{tie}");
    live.end();
}

#[test]
fn cr065_explain_function_returns_the_selected_hint_or_null() {
    let dir = tempfile::tempdir().unwrap();
    let code = format!(
        "class A {{ cost(x) {{ return x; }} }}\nclass B {{ cost(x) {{\n{}  if (x) {{\n    if (x.y) {{\n      if (x.z) {{ go(); }}\n    }}\n  }}\n}} }}\n",
        "  if (x) { go(); }\n".repeat(16)
    );
    fs::write(dir.path().join("cost.js"), code).unwrap();
    fs::write(dir.path().join("policy.toml"), "hints = true\n").unwrap();
    let cli = cli_diff(
        dir.path(),
        &["cost.js", "--explain", "--config", "policy.toml"],
    );
    let hint = &cli["hints"][0];
    assert!(hint["extract"].is_object(), "{hint}");
    let mut live = Live::start(dir.path());
    let flagged = live.result(
        "explain_function",
        json!({"path": "cost.js", "line": 5, "config": "policy.toml"}),
    );
    assert_eq!(flagged.get("hint"), Some(hint));
    let clean = live.result(
        "explain_function",
        json!({"path": "cost.js", "line": 1, "config": "policy.toml"}),
    );
    assert_eq!(clean.get("hint"), Some(&Value::Null));
    live.end();
}

#[test]
fn cr012_pages_never_change_the_decision() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    for name in ["a.ts", "b.ts", "c.ts"] {
        fs::write(dir.path().join("src").join(name), SHIPPING).unwrap();
    }
    let cli = cli_json(dir.path(), "src");
    let mut live = Live::start(dir.path());
    let whole = live.result("analyze_path", json!({"path": "src"}));
    assert_eq!(findings(&whole).len(), 3);
    let mut pages = Vec::new();
    let mut page = live.result("analyze_path", json!({"path": "src", "limit": 1}));
    loop {
        assert_eq!(
            page["verdict"], cli["verdict"],
            "a page changed the decision: {page}"
        );
        assert_eq!(
            page["counts"]["flagged"],
            cli["summary"]["flagged_functions"]
        );
        assert!(findings(&page).len() <= 1, "{page}");
        pages.extend(findings(&page));
        if page["next_cursor"].is_null() {
            break;
        }
        assert!(page["next_cursor"].is_string(), "{page}");
        let cursor = page["next_cursor"].clone();
        page = live.result(
            "analyze_path",
            json!({"path": "src", "limit": 1, "cursor": cursor}),
        );
    }
    assert_eq!(pages, findings(&whole));
    assert_eq!(pages, cli_findings(&cli));
    live.end();
}

#[test]
fn cr012_a_partial_scan_is_unverified_and_not_a_protocol_error() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/shipping.ts"), SHIPPING).unwrap();
    fs::write(dir.path().join("src/bad.py"), "def broken(:\n  pass\n").unwrap();
    let cli = cli_json(dir.path(), "src");
    let mut live = Live::start(dir.path());
    let result = live.result("analyze_path", json!({"path": "src"}));
    assert_eq!(result["verdict"], "unverified");
    assert_eq!(result["verdict"], cli["verdict"]);
    assert_eq!(result["errors"], cli["errors"]);
    assert_eq!(findings(&result), cli_findings(&cli));
    live.end();
}

#[test]
fn cr012_an_edit_during_the_session_is_read_on_the_next_request() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shipping.ts");
    fs::write(&file, SHIPPING).unwrap();
    let mut live = Live::start(dir.path());
    assert_eq!(
        live.result("analyze_path", json!({"path": "shipping.ts"}))["verdict"],
        "review"
    );
    fs::write(&file, SHIPPING_FIXED).unwrap();
    let after = live.result("analyze_path", json!({"path": "shipping.ts"}));
    assert_eq!(
        after["verdict"],
        cli_json(dir.path(), "shipping.ts")["verdict"]
    );
    assert_eq!(after["verdict"], "continue");
    assert_eq!(findings(&after), Vec::<Value>::new());
    let explained = live.result(
        "explain_function",
        json!({"path": "shipping.ts", "line": 2}),
    );
    assert_eq!(explained["violations"], json!([]));
    live.end();
}

#[test]
fn cr012_paths_outside_the_root_are_rejected_as_tool_errors() {
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("shipping.ts"), SHIPPING).unwrap();
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("shipping.ts"), SHIPPING).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("escape")).unwrap();
    let mut live = Live::start(dir.path());
    let parent = format!(
        "../{}/shipping.ts",
        outside.path().file_name().unwrap().to_str().unwrap()
    );
    for path in [
        parent.as_str(),
        "escape/shipping.ts",
        "escape",
        outside.path().to_str().unwrap(),
        "missing.ts",
    ] {
        for tool in ["analyze_path", "explain_function"] {
            let response = live.call(tool, json!({"path": path, "line": 1}));
            assert_eq!(
                response["result"]["isError"], true,
                "{tool} {path} must be refused: {response}"
            );
        }
    }
    let unknown = live.call("rewrite_code", json!({"path": "shipping.ts"}));
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
    // Negative control: the same file inside the root is analyzed.
    assert_eq!(
        live.result("analyze_path", json!({"path": "shipping.ts"}))["verdict"],
        "review"
    );
    live.end();
}

#[test]
fn cr024_both_tools_apply_the_requested_policy_for_one_call() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("cost.js"),
        "function cost(a, b) { try { return a(b); } catch {} }\n",
    )
    .unwrap();
    fs::write(dir.path().join("policy.toml"), "parameters = 1\n").unwrap();
    let cli = cli_diff(dir.path(), &["cost.js", "--config", "policy.toml"]);
    assert_eq!(cli["verdict"], "review");
    let mut live = Live::start(dir.path());
    for tool in ["analyze_path", "explain_function"] {
        let mut args = json!({"path": "cost.js"});
        if tool == "explain_function" {
            args["line"] = json!(1);
        }
        let plain = live.result(tool, args.clone());
        assert_eq!(plain["verdict"], "continue");
        assert!(plain.get("diagnostics").is_none());
        assert!(plain.get("rules_unavailable").is_none());
        let mut configured = args.clone();
        configured["config"] = json!("policy.toml");
        let result = live.result(tool, configured);
        assert_eq!(result["verdict"], cli["verdict"]);
        assert!(result.get("diagnostics").is_none());
        assert!(result.get("rules_unavailable").is_none());
        assert_eq!(live.result(tool, args), plain);
    }
    live.end();
}

#[test]
fn cr024_both_tools_reject_configs_outside_the_root() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("cost.ts"), COST).unwrap();
    let policy = dir.path().join("policy.toml");
    fs::write(&policy, "parameters = 1").unwrap();
    std::os::unix::fs::symlink(&policy, root.join("link.toml")).unwrap();
    let mut live = Live::start(&root);
    for config in ["../policy.toml", "link.toml"] {
        for tool in ["analyze_path", "explain_function"] {
            let args = json!({"path": "cost.ts", "line": 1, "config": config});
            let response = live.call(tool, args);
            assert_eq!(response["result"]["isError"], true, "{tool} {config}");
        }
    }
    live.end();
}

// CR-013 · compare_changes

const COST: &str = "export function cost(a: number): number {\n  return a + 1;\n}\n";
const COST_BROKEN: &str = "export function cost(a: number, b: boolean): number {\n  if (b) {\n    return a + 1;\n  } else {\n    return a + 1;\n  }\n}\n";
const COST_REPAIRED: &str =
    "export function cost(a: number, b: boolean): number {\n  return b ? a + 1 : a;\n}\n";
const DISCOUNT: &str =
    "export function discount(total, member) {\n  if (total >= 100) return 20;\n  return 0;\n}\n";
const DISCOUNT_EDIT: &str = "export function discount(total, member) {\n  if (total >= 100) return 20;\n  if (member) return 10;\n  if (member && total > 5) return 7;\n  return 0;\n}\n";

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=proof",
            "-c",
            "user.email=proof@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

/// A Git repo whose base commit holds shipping.ts, as unchanged debt, and cost.ts.
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    fs::write(dir.path().join("shipping.ts"), SHIPPING).unwrap();
    fs::write(dir.path().join("cost.ts"), COST).unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "base"]);
    dir
}

/// `crapy <args> --json` from the same folder: the CLI's evidence for a comparison.
fn cli_diff(dir: &Path, args: &[&str]) -> Value {
    let mut full = args.to_vec();
    full.push("--json");
    let out = session(crapy(dir, &full), "");
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"))
}

#[rustfmt::skip]
fn worsened(result: &Value) -> Vec<String> {
    result["comparison"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["worsened"] == true)
        .map(|c| format!("{} {}", c["function"].as_str().unwrap(), c["metric"].as_str().unwrap()))
        .collect()
}

#[test]
fn cr013_compare_changes_is_listed_with_its_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let out = session(
        crapy(dir.path(), &["mcp"]),
        &lines(&[INIT, INITIALIZED, LIST]),
    );
    let tools = answer(&messages(&out), json!(2))["result"]["tools"].clone();
    let mut listed = names(&tools);
    listed.sort();
    assert_eq!(
        listed,
        ["analyze_path", "compare_changes", "explain_function"]
    );
    #[rustfmt::skip]
    let compare = tools.as_array().unwrap().iter().find(|t| t["name"] == "compare_changes").unwrap();
    let properties = &compare["inputSchema"]["properties"];
    for input in ["path", "base", "coverage", "base_coverage", "config"] {
        assert!(
            properties[input].is_object(),
            "compare_changes needs an input {input}: {compare}"
        );
    }
}

#[test]
fn cr069_compare_changes_distinguishes_disabled_hints_from_empty_lists() {
    let dir = repo();
    fs::write(dir.path().join("policy.toml"), "hints = true\n").unwrap();
    let mut live = Live::start(dir.path());
    let plain = live.result("compare_changes", json!({"path": "."}));
    let enabled = live.result(
        "compare_changes",
        json!({"path": ".", "config": "policy.toml"}),
    );
    assert_eq!(enabled["candidate"]["policy"]["hints"], true);
    for section in ["candidate", "comparison"] {
        assert!(plain[section].get("hints").is_none());
        assert_eq!(enabled[section]["hints"], json!([]));
    }
    live.end();
}

#[test]
fn cr013_a_failing_edit_and_its_repair_match_the_cli_in_one_session() {
    let dir = repo();
    let mut live = Live::start(dir.path());
    let clean = live.result("compare_changes", json!({"path": "."}));
    assert_eq!(clean, cli_diff(dir.path(), &[".", "--diff"]));
    assert_eq!(clean["comparison"]["verdict"], "continue", "{clean}");

    fs::write(dir.path().join("cost.ts"), COST_BROKEN).unwrap();
    let broken = live.result("compare_changes", json!({"path": ".", "base": "HEAD"}));
    assert_eq!(broken, cli_diff(dir.path(), &[".", "--diff=HEAD"]));
    assert_eq!(broken["comparison"]["verdict"], "review", "{broken}");
    assert!(broken["comparison"].get("diagnostics").is_none());
    assert_eq!(worsened(&broken), ["cost identical_branches"]);
    // Unchanged debt in shipping.ts is not a regression.
    assert_eq!(broken["comparison"]["base_verdict"], "review");

    fs::write(dir.path().join("cost.ts"), COST_REPAIRED).unwrap();
    let repaired = live.result("compare_changes", json!({"path": "."}));
    assert_eq!(repaired, cli_diff(dir.path(), &[".", "--diff"]));
    assert_eq!(repaired["comparison"]["verdict"], "continue", "{repaired}");
    assert_eq!(worsened(&repaired), Vec::<String>::new());
    live.end();
}

#[test]
fn cr013_an_older_base_ref_is_compared_like_the_cli() {
    let dir = repo();
    fs::write(dir.path().join("cost.ts"), COST_BROKEN).unwrap();
    git(dir.path(), &["commit", "-qam", "break cost"]);
    let mut live = Live::start(dir.path());
    let result = live.result("compare_changes", json!({"path": ".", "base": "HEAD~1"}));
    assert_eq!(result, cli_diff(dir.path(), &[".", "--diff=HEAD~1"]));
    assert_eq!(worsened(&result), ["cost identical_branches"]);
    // Negative control: against HEAD the committed edit is no change.
    let same = live.result("compare_changes", json!({"path": "."}));
    assert_eq!(worsened(&same), Vec::<String>::new());
    live.end();
}

#[test]
fn cr033_compare_changes_scopes_the_report_to_the_requested_folder() {
    let dir = repo();
    let api = dir.path().join("api");
    fs::create_dir(&api).unwrap();
    fs::write(api.join("cost.ts"), COST).unwrap();
    git(dir.path(), &["add", "api"]);
    git(dir.path(), &["commit", "-qm", "add api"]);
    fs::write(api.join("cost.ts"), COST_BROKEN).unwrap();
    fs::write(dir.path().join("cost.ts"), COST_BROKEN).unwrap();
    let mut live = Live::start(dir.path());
    let result = live.result("compare_changes", json!({"path": "api"}));
    assert_eq!(result, cli_diff(dir.path(), &["api", "--diff"]));
    assert_eq!(worsened(&result), ["cost identical_branches"]);
    assert_eq!(result["comparison"]["changes"][0]["path"], "cost.ts");
    live.end();
}

#[test]
fn cr013_a_missing_ref_or_a_folder_without_functions_is_unverified_not_an_error() {
    let dir = repo();
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::create_dir(dir.path().join("new")).unwrap();
    fs::write(dir.path().join("new/cost.ts"), COST).unwrap();
    let mut live = Live::start(dir.path());
    for (arguments, cli) in [
        (
            json!({"path": ".", "base": "no-such-ref"}),
            vec![".", "--diff=no-such-ref"],
        ),
        (json!({"path": "sub"}), vec!["sub", "--diff"]),
        (json!({"path": "new"}), vec!["new", "--diff"]),
        (json!({"path": ".git"}), vec![".git", "--diff"]),
    ] {
        let response = live.call("compare_changes", arguments.clone());
        assert!(
            response["error"].is_null(),
            "{arguments} must not be a protocol error: {response}"
        );
        assert_ne!(
            response["result"]["isError"], true,
            "{arguments} is a domain result: {response}"
        );
        let result = &response["result"]["structuredContent"];
        assert_eq!(result["verdict"], "unverified", "{response}");
        assert!(
            !result["errors"].as_array().unwrap().is_empty(),
            "{response}"
        );
        assert_eq!(*result, cli_diff(dir.path(), &cli));
    }
    live.end();
}

#[test]
fn cr013_coverage_for_each_revision_is_passed_like_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    fs::write(dir.path().join("discount.js"), DISCOUNT).unwrap();
    fs::write(dir.path().join("policy.toml"), "max_crap = 3\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "base"]);
    fs::write(dir.path().join("discount.js"), DISCOUNT_EDIT).unwrap();
    fs::create_dir(dir.path().join("coverage")).unwrap();
    fs::write(
        dir.path().join("coverage/after.info"),
        "SF:discount.js\nDA:2,3\nDA:3,0\nDA:4,0\nDA:5,1\nend_of_record\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("coverage/before.info"),
        "SF:discount.js\nDA:2,1\nDA:3,1\nend_of_record\n",
    )
    .unwrap();
    let mut live = Live::start(dir.path());

    let candidate_only = live.result(
        "compare_changes",
        json!({"path": ".", "config": "policy.toml", "coverage": ["coverage/after.info"]}),
    );
    #[rustfmt::skip]
    assert_eq!(candidate_only, cli_diff(dir.path(), &[".", "--diff", "--config", "policy.toml", "--coverage", "coverage/after.info"]));
    assert_eq!(
        candidate_only["comparison"]["verdict"], "unverified",
        "the base has no coverage: {candidate_only}"
    );

    let both = live.result(
        "compare_changes",
        json!({"path": ".", "config": "policy.toml", "coverage": ["coverage/after.info"], "base_coverage": ["coverage/before.info"]}),
    );
    let cli = cli_diff(
        dir.path(),
        &[
            ".",
            "--diff",
            "--config",
            "policy.toml",
            "--coverage",
            "coverage/after.info",
            "--base-coverage",
            "coverage/before.info",
        ],
    );
    assert_eq!(both, cli);
    #[rustfmt::skip]
    let crap = both["comparison"]["changes"].as_array().unwrap().iter().find(|c| c["metric"] == "crap").unwrap().clone();
    assert!(
        crap["before"].is_number() && crap["after"].is_number(),
        "both revisions measured: {both}"
    );
    // Negative control: the candidate's report never stands in for the base.
    assert_ne!(both["comparison"], candidate_only["comparison"]);
    live.end();
}

#[test]
fn cr013_inputs_outside_the_root_are_tool_errors() {
    let outside = tempfile::tempdir().unwrap();
    fs::write(
        outside.path().join("after.info"),
        "SF:cost.ts\nDA:1,1\nend_of_record\n",
    )
    .unwrap();
    let dir = repo();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("escape")).unwrap();
    let mut live = Live::start(dir.path());
    let parent = format!(
        "../{}",
        outside.path().file_name().unwrap().to_str().unwrap()
    );
    for arguments in [
        json!({"path": parent}),
        json!({"path": "escape"}),
        json!({"path": ".", "coverage": ["escape/after.info"]}),
        json!({"path": ".", "base_coverage": [outside.path().join("after.info").to_str().unwrap()]}),
        json!({"path": ".", "config": "escape/after.info"}),
        json!({"path": ".", "base": 7}),
    ] {
        let response = live.call("compare_changes", arguments.clone());
        assert_eq!(
            response["result"]["isError"], true,
            "{arguments} must be refused: {response}"
        );
    }
    // Negative control: the same request inside the root is compared.
    assert_eq!(
        live.result("compare_changes", json!({"path": "."}))["comparison"]["verdict"],
        "continue"
    );
    live.end();
}
