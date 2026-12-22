//! Purpose: Read-only MCP server over stdio for `crapy mcp`, with the `analyze_path`, `explain_function` and `compare_changes` tools.
//!   Build it with `cargo build --locked --features mcp`.
//! Invariants: stdout carries only JSON-RPC messages, one per line; diagnostics go to stderr.
//!   A bad line gets an error response and the session continues; EOF on stdin ends it with 0.
//!   Tools only read files, on every request, under the root where the server started; a path that
//!   leaves the root (links included) or is missing is a tool error, an unknown tool is -32602.
//! Verify: cargo test --locked --features mcp --test mcp

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DEFAULT_LIMIT: usize = 50;

const LATEST: &str = "2025-06-18";
const SUPPORTED: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const INVALID_PARAMS: i64 = -32602;

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn has_string(object: &Value, key: &str) -> bool {
    object.get(key).is_some_and(Value::is_string)
}

/// Checks the initialize parameters MCP requires; returns the problem when one is missing.
fn check_initialize(params: Option<&Value>) -> Result<(), &'static str> {
    let Some(params) = params.filter(|p| p.is_object()) else {
        return Err("initialize needs params");
    };
    if !has_string(params, "protocolVersion") {
        return Err("protocolVersion must be a string");
    }
    if !params.get("capabilities").is_some_and(Value::is_object) {
        return Err("capabilities must be an object");
    }
    let info = params.get("clientInfo").unwrap_or(&Value::Null);
    if !(info.is_object() && has_string(info, "name") && has_string(info, "version")) {
        return Err("clientInfo needs a name and a version");
    }
    Ok(())
}

fn initialize(params: &Value) -> Value {
    let asked = params["protocolVersion"].as_str().unwrap_or("");
    let version = SUPPORTED.iter().find(|v| **v == asked).unwrap_or(&LATEST);
    json!({
        "protocolVersion": version,
        "capabilities": {"tools": {"listChanged": false}},
        "serverInfo": {"name": "crapy", "version": env!("CARGO_PKG_VERSION")}
    })
}

/// Params are optional; when present they must be an object, with an optional string cursor if allowed.
fn check_optional(params: Option<&Value>, cursor: bool) -> Result<(), &'static str> {
    match params {
        None => Ok(()),
        Some(Value::Object(map)) => match map.get("cursor") {
            Some(c) if !cursor || !c.is_string() => Err("unexpected or invalid cursor"),
            _ => Ok(()),
        },
        Some(_) => Err("params must be an object"),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "analyze_path",
            "description": "Analyze a file or folder under the server root, like `crapy <path> --json --explain`: verdict, counts, errors and findings, paged with a cursor that never changes the decision.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File or folder, relative to the server root"},
                    "config": {"type": "string", "description": "TOML policy file relative to the server root"},
                    "limit": {"type": "integer", "minimum": 1, "description": "Findings per page (default 50)"},
                    "cursor": {"type": "string", "description": "next_cursor of the previous page"}
                },
                "required": ["path"]
            },
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "explain_function",
            "description": "Explain the innermost function that contains a line: model, health, point losses, violations and tied alternatives.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Source file, relative to the server root"},
                    "config": {"type": "string", "description": "TOML policy file relative to the server root"},
                    "line": {"type": "integer", "minimum": 1, "description": "1-based line"}
                },
                "required": ["path", "line"]
            },
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "compare_changes",
            "description": "Compare a folder with a Git revision and return the full crapy --diff JSON report. Input paths are relative to the server root. Report paths are relative to the folder.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Folder in a Git working tree, relative to the server root"},
                    "base": {"type": "string", "default": "HEAD", "description": "Git revision"},
                    "coverage": {"type": "array", "items": {"type": "string"}, "description": "Working tree coverage reports"},
                    "base_coverage": {"type": "array", "items": {"type": "string"}, "description": "Base revision coverage reports"},
                    "config": {"type": "string", "description": "TOML policy for both revisions"}
                },
                "required": ["path"]
            },
            "annotations": {"readOnlyHint": true}
        }
    ])
}

fn tool_ok(value: Value) -> Value {
    json!({"content": [{"type": "text", "text": value.to_string()}], "structuredContent": value, "isError": false})
}

fn tool_error(message: impl std::fmt::Display) -> Value {
    json!({"content": [{"type": "text", "text": message.to_string()}], "isError": true})
}

/// Resolves a request path against the root; it must exist and stay inside, links followed.
/// Returns the path relative to the root, the form the CLI would receive from there.
fn resolve(root: &Path, requested: &str) -> Result<PathBuf, String> {
    if requested.is_empty() || Path::new(requested).is_absolute() {
        return Err("expected a nonempty relative path".into());
    }
    let real = root
        .join(requested)
        .canonicalize()
        .map_err(|e| format!("{requested}: {e}"))?;
    let relative = real
        .strip_prefix(root)
        .map_err(|_| format!("{requested}: outside the root"))?;
    Ok(if relative.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        relative.to_path_buf()
    })
}

fn path_argument(root: &Path, args: &Value) -> Result<PathBuf, String> {
    let requested = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or("path must be a string")?;
    resolve(root, requested)
}

/// Scans `relative` under `root` without changing the working directory; names stay as the CLI
/// would print them from the root.
fn scan(root: &Path, relative: &Path, args: &Value) -> Result<crapy::Report, String> {
    let target = root.join(relative);
    let policy = match config_path(root, args)? {
        Some(path) => super::load_policy(Some(&root.join(path)))?,
        None => crapy::Policy::default(),
    };
    let mut report = crapy::analyze(&target, policy, None)?;
    if target.is_file() {
        let (from, to) = (target.to_string_lossy(), relative.to_string_lossy());
        let rename = |name: &mut String| *name = name.replace(&*from, &to);
        report.files.iter_mut().for_each(|f| rename(&mut f.path));
        report.findings.iter_mut().for_each(|f| rename(&mut f.file));
        for diagnostic in report.diagnostics.iter_mut().flatten() {
            rename(&mut diagnostic.file);
        }
        for hint in &mut report.hints {
            rename(&mut hint.file);
        }
        report.errors.iter_mut().for_each(rename);
    }
    Ok(report)
}

fn positive(args: &Value, key: &str) -> Result<Option<usize>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .filter(|n| *n >= 1)
            .map(|n| Some(n as usize))
            .ok_or(format!("{key} must be an integer of at least 1")),
    }
}

fn analyze_path(root: &Path, args: &Value) -> Result<Value, String> {
    let path = path_argument(root, args)?;
    let limit = positive(args, "limit")?.unwrap_or(DEFAULT_LIMIT);
    let start = match args.get("cursor") {
        None | Some(Value::Null) => 0,
        Some(c) => c
            .as_str()
            .and_then(|c| c.parse::<usize>().ok())
            .ok_or("cursor is not one returned by this tool")?,
    };
    let report = scan(root, &path, args)?;
    let all = &report.findings;
    let from = start.min(all.len());
    let to = from.saturating_add(limit).min(all.len());
    let page: Vec<Value> = all[from..to]
        .iter()
        .map(|f| {
            json!({"file": f.file, "function": f.function, "line": f.line, "rule": f.metric,
                   "value": f.value, "bound": f.bound, "limit": f.limit})
        })
        .collect();
    let mut result = json!({
        "verdict": report.verdict,
        "counts": {
            "files": report.summary.files,
            "functions": report.summary.functions,
            "flagged": report.summary.flagged_functions,
        },
        "errors": report.errors,
        "findings": page,
        "next_cursor": (to < all.len()).then(|| to.to_string()),
    });
    if let Some(diagnostics) = &report.diagnostics {
        result["diagnostics"] = json!(diagnostics);
        result["rules_unavailable"] = json!(report.rules_unavailable);
    }
    Ok(result)
}

fn span(f: &crapy::Function) -> usize {
    f.end.saturating_sub(f.line)
}

/// Limits `function` exceeds, from the library's own per-function evaluation, so the evidence
/// belongs to that very function and not to one inferred from a name and lines.
fn violations_of(report: &crapy::Report, function: &crapy::Function) -> Result<Vec<Value>, String> {
    let comparison = crapy::compare_function(None, function, &report.policy)?;
    Ok(comparison
        .worsenings
        .iter()
        .map(|w| json!({"rule": w.metric, "line": w.line}))
        .collect())
}

/// The innermost function holding `line`, plus the other functions tied with it.
fn innermost(
    file: &crapy::FileReport,
    line: usize,
) -> Result<(&crapy::Function, Vec<Value>), String> {
    let inside: Vec<&crapy::Function> = file
        .functions
        .iter()
        .filter(|f| f.line <= line && line <= f.end)
        .collect();
    let Some(best) = inside.iter().map(|f| span(f)).min() else {
        return Err(format!("no function contains line {line}"));
    };
    let mut tied = inside.into_iter().filter(|f| span(f) == best);
    let function = tied.next().expect("a minimum implies a function");
    let alternatives = tied
        .map(|f| json!({"name": f.name, "line": f.line, "end": f.end}))
        .collect();
    Ok((function, alternatives))
}

/// Scans the single source file named by `path`; the report then holds exactly one file.
fn scan_file(root: &Path, args: &Value) -> Result<crapy::Report, String> {
    let path = path_argument(root, args)?;
    if !root.join(&path).is_file() {
        return Err("path must be a source file".into());
    }
    let report = scan(root, &path, args)?;
    if report.files.is_empty() {
        return Err(report.errors.join("; "));
    }
    Ok(report)
}

fn explain_function(root: &Path, args: &Value) -> Result<Value, String> {
    let line = positive(args, "line")?.ok_or("line must be an integer of at least 1")?;
    let report = scan_file(root, args)?;
    let file = &report.files[0];
    let (function, alternatives) = innermost(file, line)?;
    let ambiguous = is_ambiguous(function, &alternatives);
    let (violations, hint, diagnostics) = if ambiguous {
        (Vec::new(), None, Vec::new())
    } else {
        (
            violations_of(&report, function)?,
            report.hint_for(function),
            report.diagnostics_for(file, function),
        )
    };
    let serialized = serde_json::to_value(function).map_err(|e| e.to_string())?;
    let lost = serde_json::to_value(&function.health_points_lost).map_err(|e| e.to_string())?;
    let mut result = json!({
        "function": {"name": function.name, "line": function.line, "end": function.end},
        "model": report.health_model,
        "verdict": function.verdict,
        "health": serialized["structural_health"],
        "points_lost": lost,
        "violations": violations,
        "hint": hint,
        "alternatives": alternatives,
        "ambiguous": ambiguous,
    });
    if report.diagnostics.is_some() {
        result["diagnostics"] = json!(diagnostics);
        result["rules_unavailable"] = json!(report.rules_unavailable);
    }
    Ok(result)
}

/// True when another tied function has the same name and the same first and last line.
fn is_ambiguous(function: &crapy::Function, alternatives: &[Value]) -> bool {
    let twin = json!({"name": function.name, "line": function.line, "end": function.end});
    alternatives.contains(&twin)
}

fn string_input<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    match value.as_str() {
        Some(text) => Ok(text),
        None => Err(format!("{key} must be a string")),
    }
}

fn reports(root: &Path, args: &Value, key: &str) -> Result<Vec<PathBuf>, String> {
    let Some(value) = args.get(key) else {
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        return Err(format!("{key} must be an array of paths"));
    };
    let mut paths = Vec::with_capacity(items.len());
    for item in items {
        paths.push(resolve(root, string_input(item, key)?)?);
    }
    Ok(paths)
}

fn config_path(root: &Path, args: &Value) -> Result<Option<PathBuf>, String> {
    match args.get("config") {
        Some(value) => resolve(root, string_input(value, "config")?).map(Some),
        None => Ok(None),
    }
}

fn compare_changes(root: &Path, args: &Value) -> Result<Value, String> {
    let base = match args.get("base") {
        Some(value) => string_input(value, "base")?,
        None => "HEAD",
    };
    let cli = super::Cli {
        path: path_argument(root, args)?,
        config: config_path(root, args)?,
        coverage: reports(root, args, "coverage")?,
        base_coverage: reports(root, args, "base_coverage")?,
        diff: Some(base.to_owned()),
        json: true,
        health_model: crapy::HealthModel::default(),
        ratchet: false,
        functions: false,
        explain: false,
        context: false,
    };
    Ok(match super::run_diff(&cli, base) {
        Ok((document, _)) => document,
        Err(error) => json!({"mode": "diff", "verdict": "unverified", "errors": [error]}),
    })
}

fn call_tool(root: &Path, params: Option<&Value>) -> Result<Value, String> {
    let params = params
        .filter(|p| p.is_object())
        .ok_or("tools/call needs params")?;
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or("name must be a string")?;
    let args = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(a) if a.is_object() => a.clone(),
        Some(_) => return Err("arguments must be an object".into()),
    };
    let run = match name {
        "analyze_path" => analyze_path,
        "explain_function" => explain_function,
        "compare_changes" => compare_changes,
        _ => return Err(format!("unknown tool: {name}")),
    };
    Ok(run(root, &args).map_or_else(tool_error, tool_ok))
}

fn dispatch(root: &Path, method: &str, params: Option<&Value>, id: Value) -> Value {
    let checked = match method {
        "initialize" => check_initialize(params),
        "ping" => check_optional(params, false),
        "tools/list" => check_optional(params, true),
        "tools/call" => {
            return match call_tool(root, params) {
                Ok(result) => ok(id, result),
                Err(problem) => error(id, INVALID_PARAMS, &format!("Invalid params: {problem}")),
            };
        }
        _ => return error(id, -32601, "Method not found"),
    };
    if let Err(problem) = checked {
        return error(id, INVALID_PARAMS, &format!("Invalid params: {problem}"));
    }
    match method {
        "initialize" => ok(id, initialize(params.unwrap_or(&Value::Null))),
        "ping" => ok(id, json!({})),
        _ => ok(id, json!({"tools": tool_definitions()})),
    }
}

/// Returns the response for one input line, or `None` when it needs none.
fn handle(root: &Path, line: &[u8]) -> Option<Value> {
    let Ok(message) = serde_json::from_slice::<Value>(line) else {
        return Some(error(Value::Null, -32700, "Parse error"));
    };
    let Some(object) = message.as_object() else {
        return Some(error(Value::Null, -32600, "Invalid Request"));
    };
    let id = object.get("id").cloned();
    let valid_id = id
        .as_ref()
        .is_none_or(|i| i.is_string() || i.is_i64() || i.is_u64());
    if !valid_id || object.get("jsonrpc") != Some(&json!("2.0")) {
        let echo = id.filter(|_| valid_id).unwrap_or(Value::Null);
        return Some(error(echo, -32600, "Invalid Request"));
    }
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        // A response from the client carries a result or error, not a method.
        if object.contains_key("result") || object.contains_key("error") {
            return None;
        }
        return Some(error(id.unwrap_or(Value::Null), -32600, "Invalid Request"));
    };
    let id = id?;
    Some(dispatch(root, method, object.get("params"), id))
}

fn serve_on(root: &Path, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        if let Some(response) = handle(root, &line) {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
}

pub fn serve() -> ExitCode {
    let root = match std::env::current_dir().and_then(|d| d.canonicalize()) {
        Ok(root) => root,
        Err(e) => {
            eprintln!("crapy mcp: {e}");
            return ExitCode::from(2);
        }
    };
    match serve_on(&root, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("crapy mcp: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn explain(root: &Path, line: u64) -> Value {
        explain_function(root, &json!({"path": "f.ts", "line": line})).unwrap()
    }

    fn temp_source(source: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f.ts"), source).unwrap();
        let root = dir.path().canonicalize().unwrap();
        (dir, root)
    }

    #[test]
    fn same_named_nested_function_keeps_its_findings() {
        let source = "export function f(a: number): number {\n  function f(b: boolean): number {\n    if (b) { return 1; } else { return 1; }\n  }\n  return f(true) + a;\n}\n";
        let (_dir, root) = temp_source(source);
        let outer = explain(&root, 5);
        assert_eq!(outer["function"]["line"], json!(1));
        assert_eq!(outer["violations"], json!([]));
        let inner = explain(&root, 3);
        assert_eq!(inner["function"]["line"], json!(2));
        assert_eq!(inner["violations"][0]["rule"], "identical_branches");
    }

    #[test]
    fn ambiguous_same_named_functions_get_no_findings() {
        let bad = "if (b) { return 1; } else { return 1; }";
        let outer_bad = format!(
            "export function f(b: boolean) {{ {bad} function f(c: boolean) {{ return c; }} return f(b); }}\n"
        );
        let inner_bad = format!(
            "export function f(b: boolean) {{ function f(b: boolean) {{ {bad} }} return f(b); }}\n"
        );
        let (_dir, root) = temp_source(&outer_bad);
        let out = explain(&root, 1);
        assert_eq!(out["alternatives"].as_array().unwrap().len(), 1);
        assert_eq!(out["ambiguous"], json!(true));
        assert_eq!(out["violations"], json!([]));
        let (_dir, root) = temp_source(&inner_bad);
        assert_eq!(explain(&root, 1)["violations"], json!([]));
    }

    #[test]
    fn ambiguous_only_when_same_name_and_same_lines() {
        let same =
            "export function f(b: boolean) { function f(c: boolean) { return c; } return f(b); }\n";
        let (_dir, root) = temp_source(same);
        assert_eq!(explain(&root, 1)["ambiguous"], json!(true));
        let other = "export function f(b: boolean) { const g = (c: boolean) => c; return g(b); }\n";
        let (_dir, root) = temp_source(other);
        let out = explain(&root, 1);
        assert_eq!(out["ambiguous"], json!(false));
        let nested = "export function f(a: number): number {\n  function f(b: number): number {\n    return b;\n  }\n  return f(a);\n}\n";
        let (_dir, root) = temp_source(nested);
        assert_eq!(explain(&root, 3)["ambiguous"], json!(false));
    }

    fn run(lines: &[&str]) -> Vec<Value> {
        let input = lines.join("\n") + "\n";
        let mut out = Vec::new();
        serve_on(Path::new("."), input.as_bytes(), &mut out).unwrap();
        String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#;
    const LIST: &str = r#"{"jsonrpc":"2.0","id":9,"method":"tools/list"}"#;

    fn code(m: &Value) -> i64 {
        m["error"]["code"].as_i64().unwrap()
    }

    #[test]
    fn bad_envelope_is_invalid_request_and_session_continues() {
        let got = run(&[
            r#"{"id":2,"method":"tools/list"}"#,
            r#"{"jsonrpc":"1.0","id":3,"method":"tools/list"}"#,
            r#"{"jsonrpc":2,"id":4,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":{"a":1},"method":"ping"}"#,
            LIST,
        ]);
        assert_eq!(got.len(), 5);
        assert_eq!((code(&got[0]), &got[0]["id"]), (-32600, &json!(2)));
        assert_eq!((code(&got[1]), &got[1]["id"]), (-32600, &json!(3)));
        assert_eq!((code(&got[2]), &got[2]["id"]), (-32600, &json!(4)));
        assert_eq!((code(&got[3]), &got[3]["id"]), (-32600, &Value::Null));
        assert!(got[4]["result"]["tools"].is_array());
    }

    #[test]
    fn null_and_fractional_ids_are_invalid_request_and_session_continues() {
        let got = run(&[
            r#"{"jsonrpc":"2.0","id":null,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":1.5,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":null,"method":"notifications/initialized"}"#,
            LIST,
        ]);
        assert_eq!(got.len(), 4);
        for m in &got[..3] {
            assert_eq!((code(m), &m["id"]), (-32600, &Value::Null));
        }
        assert!(got[3]["result"]["tools"].is_array());
    }

    #[test]
    fn invalid_utf8_is_parse_error_and_session_continues() {
        let mut input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"\xff\"}\n".to_vec();
        input.extend_from_slice(LIST.as_bytes());
        input.push(b'\n');
        let mut out = Vec::new();
        serve_on(Path::new("."), &input[..], &mut out).unwrap();
        let got: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(got.len(), 2);
        assert_eq!((code(&got[0]), &got[0]["id"]), (-32700, &Value::Null));
        assert!(got[1]["result"]["tools"].is_array());
    }

    #[test]
    fn bad_params_are_invalid_params_and_session_continues() {
        let got = run(&[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t"}}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/list","params":42}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/list","params":{"cursor":7}}"#,
            r#"{"jsonrpc":"2.0","id":6,"method":"ping","params":[]}"#,
            INIT,
            LIST,
        ]);
        assert_eq!(got.len(), 8);
        for m in &got[..6] {
            assert_eq!(code(m), -32602, "{m}");
        }
        assert_eq!(got[6]["result"]["serverInfo"]["name"], "crapy");
        assert!(got[7]["result"]["tools"].is_array());
    }

    #[test]
    fn notifications_get_no_reply_even_when_unknown() {
        let got = run(&[
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","method":"nope"}"#,
            LIST,
        ]);
        assert_eq!(got.len(), 1);
    }
}
