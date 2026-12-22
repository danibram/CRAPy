//! Purpose: Test the opt-in rules about how code is written, starting with swallowed errors.
//! Invariants: Every rule starts off. A diagnostic never changes a score, a verdict, a finding or an exit code.
//! Verify: cargo test --locked --test rules

use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn output(root: &Path, args: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    (output.status.code().unwrap(), text)
}

fn scan(name: &str, code: &str, config: &str) -> (i32, Value) {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join(name), code).unwrap();
    fs::write(dir.path().join("crapy.toml"), config).unwrap();
    let (exit, text) = output(dir.path(), &[name, "--json", "--config", "crapy.toml"]);
    (exit, serde_json::from_str(&text).unwrap())
}

const ON: &str = "[rules]\nswallowed_error = \"warn\"\n";

fn lines(report: &Value) -> Vec<(String, u64)> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            assert_eq!(d["rule"], "swallowed_error");
            assert!(d["message"].as_str().unwrap().len() > 20);
            let function = d["function"].as_str().unwrap_or("-").to_owned();
            (function, d["line"].as_u64().unwrap())
        })
        .collect()
}

const SAVE: &str = "async function save(db, row) {
  try {
    await db.write(row);
  } catch (error) {
  }
}
";

#[test]
fn cr024_rules_are_off_until_a_policy_turns_them_on() {
    for config in ["", "[rules]\n", "[rules]\nswallowed_error = \"off\"\n"] {
        let (exit, report) = scan("a.js", SAVE, config);
        assert_eq!(exit, 0);
        assert!(report.get("diagnostics").is_none(), "{config}");
        assert!(report.get("rules_unavailable").is_none(), "{config}");
    }
    let (exit, report) = scan("a.js", SAVE, ON);
    assert_eq!(exit, 0);
    assert_eq!(lines(&report), [("save".to_owned(), 4)]);
    assert_eq!(report["diagnostics"][0]["file"], "a.js");
    assert_eq!(
        report["policy"]["rules"],
        json!({"swallowed_error": "warn"})
    );
}

#[test]
fn cr024_unknown_rules_and_levels_are_rejected() {
    for config in [
        "[rules]\nswallowed_errors = \"warn\"",
        "[rules]\nswallowed_error = \"error\"",
        "[rules]\nswallowed_error = 1",
        "[rules]\nswallowed_error = true",
        "[warn]\nswallowed_error = 1",
    ] {
        assert_eq!(scan("a.js", SAVE, config).0, 2, "{config}");
    }
}

#[test]
fn cr024_a_diagnostic_changes_nothing_else() {
    let same = "function f(a) { if (a) { return b(); } else { return b(); } }\n";
    for code in [SAVE.to_owned(), format!("{SAVE}{same}")] {
        let (before, mut plain) = scan("a.js", &code, "");
        let (after, mut ruled) = scan("a.js", &code, ON);
        assert_eq!(before, after);
        for report in [&mut plain, &mut ruled] {
            let report = report.as_object_mut().unwrap();
            report.remove("diagnostics");
            report["policy"].as_object_mut().unwrap().remove("rules");
        }
        assert_eq!(plain, ruled);
    }
}

#[test]
fn cr024_a_language_without_the_rule_is_unavailable_and_not_clean() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.js"), SAVE).unwrap();
    fs::write(dir.path().join("b.rb"), "def f\n  1\nend\n").unwrap();
    fs::write(dir.path().join("c.rb"), "def g\n  1\nend\n").unwrap();
    fs::write(dir.path().join("crapy.toml"), ON).unwrap();
    let (_, text) = output(dir.path(), &[".", "--json", "--config", "crapy.toml"]);
    let report: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        report["rules_unavailable"],
        json!([{"rule": "swallowed_error", "language": "ruby"}])
    );
    let (_, text) = output(dir.path(), &[".", "--config", "crapy.toml"]);
    let shown = text.lines().find(|l| l.contains("a.js:4")).unwrap();
    assert!(
        shown.starts_with("Rule") && shown.contains("save") && shown.contains("swallowed_error")
    );
    assert!(
        text.lines()
            .any(|l| l.contains("swallowed_error") && l.contains("ruby")),
        "{text}"
    );
}

#[test]
fn cr025_an_empty_handler_is_reported_where_it_starts() {
    let promise = "function send(api) {\n  return api\n    .post()\n    .catch(() => {});\n}\n";
    let nested = "function outer(db) {\n  const inner = () => {\n    try { db.write(); } catch {}\n  };\n  return inner;\n}\n";
    let top = "try {\n  start();\n} catch {\n}\n";
    for (name, code, expected) in [
        ("a.js", promise, vec![("send", 4)]),
        ("a.ts", promise, vec![("send", 4)]),
        ("a.tsx", SAVE, vec![("save", 4)]),
        ("a.js", nested, vec![("inner", 3)]),
        ("a.js", top, vec![("-", 3)]),
    ] {
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(f, l)| (f.to_owned(), l))
            .collect();
        assert_eq!(lines(&scan(name, code, ON).1), expected, "{name} {code}");
    }
}

#[test]
fn cr025_handlers_that_do_something_or_explain_themselves_pass() {
    for handler in [
        "catch (e) { throw e; }",
        "catch (e) { return null; }",
        "catch (e) { log(e); }",
        "catch { /* The cache is optional, so a failed write is fine. */ }",
        "catch {\n    // Best effort.\n  }",
        "catch (e) { try { undo(); } catch (f) { log(f); } }",
        "finally { close(); }",
    ] {
        let code = format!("function f(db) {{\n  try {{ db.write(); }} {handler}\n}}\n");
        assert_eq!(lines(&scan("a.js", &code, ON).1), [], "{handler}");
    }
    for call in [
        "p.catch(() => null);",
        "p.catch(log);",
        "p.catch(() => { log(); });",
        "p.then(() => {});",
        "catches(() => {});",
    ] {
        let code = format!("function f(p) {{\n  {call}\n}}\n");
        assert_eq!(lines(&scan("a.js", &code, ON).1), [], "{call}");
    }
    let inner = "function f(db) {\n  try { db.write(); } catch (e) {\n    try { undo(); } catch {}\n    throw e;\n  }\n}\n";
    assert_eq!(lines(&scan("a.js", inner, ON).1), [("f".to_owned(), 3)]);
}

#[test]
fn cr024_lines_stay_true_after_a_syntax_adaptation() {
    let code = "export type * from './types';\nexport function save(db: Db) {\n  try {\n    db.write();\n  } catch {}\n}\n";
    let (exit, report) = scan("a.ts", code, ON);
    assert_eq!(exit, 0, "{report}");
    assert_eq!(lines(&report), [("save".to_owned(), 5)]);
}
