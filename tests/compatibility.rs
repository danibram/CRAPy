//! Purpose: Hold the CLI to the contract of the last published release, recorded from its own binary.
//! Invariants: With the strict policy, every field of 0.2.1 keeps its value. Additions are listed here.
//! Verify: cargo test --locked --test compatibility

use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const RECORD: &str = "tests/contracts/cli-0.2.1.json";
const DIGEST: &str = "bd4d0a10b2196b42b42c4ccded55f4ee7f64e941e674042cad8e3f86ac60db79";
/// Fields that 0.2.1 did not print. Adding one here is a decision, not a fix for a failing test.
const ADDED: [&str; 3] = [
    ".policy.code_lines_min_cognitive",
    ".policy.warn",
    ".warnings",
];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn crapy(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root())
        .args(args)
        .output()
        .unwrap()
}

fn record() -> Value {
    let text = fs::read(root().join(RECORD)).unwrap();
    assert_eq!(blake3::hash(&text).to_hex().as_str(), DIGEST);
    serde_json::from_slice(&text).unwrap()
}

fn differences(old: &Value, new: &Value, path: &str, found: &mut BTreeSet<String>) {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            for key in old.keys().chain(new.keys()) {
                let path = format!("{path}.{key}");
                match (old.get(key), new.get(key)) {
                    (Some(old), Some(new)) => differences(old, new, &path, found),
                    (None, _) => {
                        found.insert(format!("added {path}"));
                    }
                    _ => {
                        found.insert(format!("removed {path}"));
                    }
                }
            }
        }
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() => {
            for (old, new) in old.iter().zip(new) {
                differences(old, new, &format!("{path}[]"), found);
            }
        }
        // Linux and macOS can round the last digit of a logarithm differently.
        (Value::Number(old), Value::Number(new))
            if old.is_f64()
                && new.is_f64()
                && (old.as_f64().unwrap() - new.as_f64().unwrap()).abs() < 1e-9 => {}
        _ if old == new => {}
        _ => {
            found.insert(format!("changed {path} from {old} to {new}"));
        }
    }
}

#[test]
fn cr051_the_json_report_only_grew_since_the_last_release() {
    let expected: BTreeSet<_> = ADDED.iter().map(|path| format!("added {path}")).collect();
    let record = record();
    let scans = record["scans"].as_array().unwrap();
    assert_eq!(scans.len(), 13);
    for scan in scans {
        let recorded = scan["args"].as_array().unwrap().iter();
        let mut args: Vec<_> = recorded.map(|arg| arg.as_str().unwrap()).collect();
        args.extend(["--json", "--config", "examples/strict.toml"]);
        let output = crapy(&args);
        let mut report: Value = serde_json::from_slice(&output.stdout).unwrap();
        // The version changes with every release. Everything else is the contract.
        report["version"] = scan["report"]["version"].clone();
        assert_eq!(output.status.code().unwrap(), scan["exit"], "{args:?}");
        let mut found = BTreeSet::new();
        differences(&scan["report"], &report, "", &mut found);
        assert_eq!(found, expected, "{args:?}");
    }
}

#[test]
fn cr051_every_option_of_the_last_release_still_works() {
    let help = String::from_utf8(crapy(&["--help"]).stdout).unwrap();
    let words: BTreeSet<_> = help
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .collect();
    for option in record()["options"].as_array().unwrap() {
        assert!(words.contains(option.as_str().unwrap()), "{option}\n{help}");
    }
    for args in [["--version", "--json"], ["--help", "--json"]] {
        assert_eq!(crapy(&args).status.code(), Some(0), "{args:?}");
    }
}

#[test]
fn cr051_each_exit_code_keeps_its_meaning() {
    for (code, verdict, args) in [
        (
            0,
            "continue",
            &["examples/review/shipping-fixed.ts", "--json"][..],
        ),
        (1, "review", &["examples/review/shipping.ts", "--json"][..]),
        (2, "unverified", &["examples/missing", "--json"][..]),
        (2, "unverified", &["LICENSE", "--json"][..]),
    ] {
        let output = crapy(args);
        assert_eq!(output.status.code(), Some(code), "{args:?}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["verdict"], verdict, "{args:?}");
    }
    let wrong = crapy(&["src", "--no-such-option"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(wrong.stdout.is_empty());
    assert!(!wrong.stderr.is_empty());
}

#[test]
fn cr051_the_default_model_and_analyzer_are_named() {
    let output = crapy(&["examples/review/shipping.ts", "--json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["health_model"], "crapy-structural-v2");
    assert_eq!(report["engine"], "big-code-analysis 2.6.0");
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn cr051_the_reference_says_what_stays_stable() {
    let text = fs::read_to_string(root().join("docs/reference.md")).unwrap();
    let start = text.find("\n## What stays stable\n").unwrap() + 1;
    let section = &text[start..];
    let end = section[3..].find("\n## ").map_or(section.len(), |n| n + 3);
    let section = &section[..end];
    for word in [
        "exit code",
        "JSON",
        "`--",
        "Rust",
        "hints",
        "v2",
        "parser",
        "0.2.1",
    ] {
        assert!(section.contains(word), "{word}\n{section}");
    }
}
