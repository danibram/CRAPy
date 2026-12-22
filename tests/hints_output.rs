//! Purpose: Test how the text report and the comparison show findings and extraction hints.
//! Invariants: One line per function and list. Text, JSON and comparison give the same advice.
//! Verify: cargo test --locked --test hints_output

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn output(root: &Path, args: &[&str]) -> (i32, String) {
    let dir = tempdir().unwrap();
    let policy = dir.path().join("policy.toml");
    fs::write(&policy, "hints = true\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(args)
        .arg("--config")
        .arg(policy)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    (output.status.code().unwrap(), text)
}

#[test]
fn cr069_the_reference_quotes_the_complete_opted_in_hint_for_draw() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = "tests/acceptance/cr064.py";
    let (code, text) = output(root, &[path]);
    assert_eq!(code, 1);
    let start = text.find(path).expect("a finding for draw");
    let mut expected = String::new();
    for line in text[start..].split_inclusive('\n') {
        if !expected.is_empty() && !line.starts_with("  ") {
            break;
        }
        expected.push_str(line);
    }
    assert!(
        expected.contains(" draw ") && expected.contains("Extract lines"),
        "{text}"
    );
    let example = format!("```text\n{expected}```");
    let reference = fs::read_to_string(root.join("docs/reference.md")).unwrap();
    assert!(reference.contains(&example), "{example}");
    assert!(
        !reference
            .replace("Extract lines", "Extract other lines")
            .contains(&example)
    );
}

fn span(block: &Value) -> (usize, usize) {
    let line = |key: &str| block[key].as_u64().unwrap() as usize;
    (line("line"), line("end"))
}

const JS: &str = "function report(rows, limit, out) {
  let total = 0;
  if (!rows) { return out; }
  if (limit < 0) { limit = 0; }
  for (const row of rows) {
    if (row.open) {
      if (row.value > limit) {
        total += row.value;
      } else if (row.value < 0) {
        total -= 1;
      }
    }
    if (row.closed) { total += 2; }
  }
  if (out.verbose) {
    for (const row of rows) {
      if (row.name) {
        if (row.value) { out.push(row.name); }
      }
    }
  }
  return total;
}
";

#[test]
fn cr065_the_text_groups_each_function_and_shows_the_hint() {
    let dir = tempdir().unwrap();
    let nested = JS.replace(
        "out.push(row.name);",
        "while (row.a) { while (row.b) { go(); } }",
    );
    fs::write(dir.path().join("a.js"), &nested).unwrap();
    let warned = format!(
        "function g({}) {{ return a && b && c && d && e; }}\n",
        "a,b,c,d,e,f"
    );
    fs::write(dir.path().join("b.js"), warned).unwrap();
    let report: Value = serde_json::from_str(&output(dir.path(), &[".", "--json"]).1).unwrap();
    assert!(report["findings"].as_array().unwrap().len() > 1);
    assert!(report["warnings"].as_array().unwrap().len() > 1);
    let (code, text) = output(dir.path(), &["."]);
    assert_eq!(code, 1);
    let about = |name: &str| {
        text.lines()
            .filter(|l| l.contains(name))
            .collect::<Vec<_>>()
    };
    let review = about("a.js:");
    assert_eq!(review.len(), 1, "{text}");
    assert!(review[0].contains("cognitive") && review[0].contains("nesting"));
    let warning = about("b.js:");
    assert_eq!(warning.len(), 1, "{text}");
    assert!(warning[0].starts_with("Warning"));
    assert!(warning[0].contains("parameters") && warning[0].contains("max_boolean_operators"));
    let block = &report["hints"][0]["extract"];
    let (line, end) = span(block);
    let advice = text
        .lines()
        .find(|l| l.contains(&format!("Extract lines {line}-{end}")))
        .unwrap();
    assert!(advice.contains(&format!(
        "leaves cognitive {}",
        block["remaining"]["cognitive"]
    )));
    for name in block["inputs"].as_array().unwrap() {
        assert!(advice.contains(name.as_str().unwrap()), "{advice}");
    }
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn cr065_the_comparison_shows_the_same_hint_for_a_worsened_function() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "--template="]);
    fs::write(
        root.join("a.js"),
        JS.replace("if (row.closed) { total += 2; }", ""),
    )
    .unwrap();
    fs::write(root.join("old.js"), JS.replace("report", "legacy")).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "base"]);
    let edited = JS.replace(
        "{ total += 2; }",
        "{ if (row.a) { if (row.b) { total += 2; } } }",
    );
    fs::write(root.join("a.js"), edited).unwrap();
    let scanned: Value = serde_json::from_str(&output(root, &["a.js", "--json"]).1).unwrap();
    let (code, text) = output(root, &[".", "--diff=HEAD", "--ratchet", "--json"]);
    assert_eq!(code, 1);
    let compared: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(compared["comparison"]["hints"], scanned["hints"]);
    let block = &scanned["hints"][0]["extract"];
    let (line, end) = span(block);
    let (_, text) = output(root, &[".", "--diff=HEAD", "--ratchet"]);
    assert!(
        text.contains(&format!("Extract lines {line}-{end}")),
        "{text}"
    );
    assert!(
        !text.contains("legacy"),
        "an unchanged function gets no advice"
    );
}
