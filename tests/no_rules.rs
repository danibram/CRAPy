//! Purpose: Prove that the four opt-in syntax rules left no trace after CR-034 withdrew them.
//! Invariants: No setting turns them on. Reports carry the fields they had before CR-024.
//! Verify: cargo test --locked --test no_rules

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::tempdir;

const CODE: &str = "export function f(a: string) {\n  try { JSON.parse(a); } catch {}\n  return a as any;\n}\nfunction g() { throw new Error('not implemented'); }\ng();\n";

fn crapy(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn cr034_a_rules_table_is_an_unknown_setting() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.ts"), CODE).unwrap();
    for rule in [
        "swallowed_error",
        "stub",
        "unsafe_cast",
        "redundant_wrapper",
    ] {
        fs::write(
            dir.path().join("crapy.toml"),
            format!("[rules]\n{rule} = \"warn\"\n"),
        )
        .unwrap();
        let output = crapy(dir.path(), &["a.ts", "--config", "crapy.toml"]);
        assert_eq!(output.status.code(), Some(2), "{rule}");
        let text = [output.stdout, output.stderr].concat();
        let text = String::from_utf8(text).unwrap();
        assert!(text.contains("unknown field `rules`"), "{text}");
        assert!(!text.contains("`rules`, `"), "still offered: {text}");
    }
}

#[test]
fn cr034_reports_have_no_rule_fields() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.ts"), CODE).unwrap();
    for args in [
        &["a.ts", "--json"][..],
        &["a.ts", "--json", "--functions"][..],
        &["a.ts", "--json", "--explain"][..],
        &[".", "--json", "--context"][..],
    ] {
        let output = crapy(dir.path(), args);
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        for field in ["diagnostics", "rules_unavailable"] {
            assert!(report.get(field).is_none(), "{args:?} {field}");
        }
        assert!(report["policy"].get("rules").is_none(), "{args:?}");
    }
}

#[test]
fn cr034_docs_and_examples_do_not_offer_the_rules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in [
        "README.md",
        "docs/reference.md",
        "docs/agents.md",
        "docs/es.md",
        "docs/architecture.md",
        "examples/policy.toml",
    ] {
        let text = fs::read_to_string(root.join(file)).unwrap();
        for word in [
            "swallowed_error",
            "unsafe_cast",
            "redundant_wrapper",
            "rules_unavailable",
            "[rules]",
            "optional-syntax-rules",
        ] {
            assert!(!text.contains(word), "{file} still mentions {word}");
        }
    }
    assert!(!root.join("src/rules.rs").exists());
    assert!(!root.join("src/rules").exists());
}
