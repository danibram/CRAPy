//! Purpose: Read-only MCP server over stdio for `crapy mcp`.
//! Invariants: stdout carries only JSON-RPC messages, one per line; diagnostics go to stderr.
//!   A bad line gets an error response and the session continues; EOF on stdin ends it with 0.
//! Verify: cargo test --locked --test mcp cr011_

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

const LATEST: &str = "2025-06-18";
const SUPPORTED: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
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

/// Returns the response for one input line, or `None` when it needs none.
fn handle(line: &[u8]) -> Option<Value> {
    let Ok(message) = serde_json::from_slice::<Value>(line) else {
        return Some(error(Value::Null, -32700, "Parse error"));
    };
    let Some(object) = message.as_object() else {
        return Some(error(Value::Null, -32600, "Invalid Request"));
    };
    let id = object.get("id").cloned();
    if id
        .as_ref()
        .is_some_and(|i| !(i.is_string() || i.is_number() || i.is_null()))
    {
        return Some(error(Value::Null, -32600, "Invalid Request"));
    }
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        // A response from the client carries a result or error, not a method.
        if object.contains_key("result") || object.contains_key("error") {
            return None;
        }
        return Some(error(id.unwrap_or(Value::Null), -32600, "Invalid Request"));
    };
    let id = id?;
    let params = object.get("params").unwrap_or(&Value::Null);
    Some(match method {
        "initialize" => ok(id, initialize(params)),
        "ping" => ok(id, json!({})),
        "tools/list" => ok(id, json!({"tools": []})),
        _ => error(id, -32601, "Method not found"),
    })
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
