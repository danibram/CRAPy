//! Purpose: Read-only MCP server over stdio for `crapy mcp`.
//! Invariants: stdout carries only JSON-RPC messages, one per line; diagnostics go to stderr.
//!   A bad line gets an error response and the session continues; EOF on stdin ends it with 0.
//! Verify: cargo test --locked --test mcp cr011_

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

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

fn dispatch(method: &str, params: Option<&Value>, id: Value) -> Value {
    let checked = match method {
        "initialize" => check_initialize(params),
        "ping" => check_optional(params, false),
        "tools/list" => check_optional(params, true),
        _ => return error(id, -32601, "Method not found"),
    };
    if let Err(problem) = checked {
        return error(id, INVALID_PARAMS, &format!("Invalid params: {problem}"));
    }
    match method {
        "initialize" => ok(id, initialize(params.unwrap_or(&Value::Null))),
        "ping" => ok(id, json!({})),
        _ => ok(id, json!({"tools": []})),
    }
}

/// Returns the response for one input line, or `None` when it needs none.
fn handle(line: &[u8]) -> Option<Value> {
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
    Some(dispatch(method, object.get("params"), id))
}

fn serve_on(mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        if let Some(response) = handle(&line) {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
}

pub fn serve() -> ExitCode {
    match serve_on(io::stdin().lock(), io::stdout().lock()) {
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

    fn run(lines: &[&str]) -> Vec<Value> {
        let input = lines.join("\n") + "\n";
        let mut out = Vec::new();
        serve_on(input.as_bytes(), &mut out).unwrap();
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
        serve_on(&input[..], &mut out).unwrap();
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
