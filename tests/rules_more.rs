//! Purpose: Test the opt-in rules for unfinished functions and for casts that switch type checking off.
//! Invariants: Comments and strings alone never count as code. Each cast gives one diagnostic.
//! Verify: cargo test --locked --test rules_more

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

fn found(name: &str, code: &str, rule: &str) -> Vec<(String, u64)> {
    let (exit, report) = scan(name, code, &format!("[rules]\n{rule} = \"warn\"\n"));
    assert_eq!(exit, 0, "{report}");
    let list = report["diagnostics"].as_array().unwrap();
    assert!(list.iter().all(|d| d["rule"] == rule));
    list.iter()
        .map(|d| {
            (
                d["function"].as_str().unwrap_or("-").to_owned(),
                d["line"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn at(function: &str, line: u64) -> Vec<(String, u64)> {
    vec![(function.to_owned(), line)]
}

#[test]
fn cr026_a_body_with_only_a_placeholder_is_a_stub() {
    for body in [
        "throw new Error('Not implemented');",
        "throw new Error(\"not yet implemented: refunds\");",
        "throw new Error(`TODO`);",
        "// TODO: charge the card",
        "/* FIXME write this */",
        "// TODO first\n  throw new TypeError('Unimplemented');",
    ] {
        let code = format!("function pay(card) {{\n  {body}\n}}\n");
        assert_eq!(found("a.js", &code, "stub"), at("pay", 1), "{body}");
        assert_eq!(found("a.ts", &code, "stub"), at("pay", 1), "{body}");
    }
    let nested = "function outer() {\n  const inner = () => {\n    throw new Error('not implemented');\n  };\n  return inner;\n}\n";
    assert_eq!(found("a.js", nested, "stub"), at("inner", 2));
}

#[test]
fn cr026_finished_abstract_and_empty_functions_are_not_stubs() {
    for code in [
        "function pay(card) {\n  // TODO: retry\n  return card.charge();\n}\n",
        "function pay(card) {\n  if (!card) { throw new Error('not implemented'); }\n  return card.charge();\n}\n",
        "function pay(card) {\n  throw new Error('Card declined');\n}\n",
        "function pay() {\n  return 'TODO: not implemented';\n}\n",
        "function noop() {}\n",
        "function noop() {\n  // Nothing to release here.\n}\n",
    ] {
        assert_eq!(found("a.js", code, "stub"), [], "{code}");
    }
    let abstracts = "abstract class A {\n  // TODO: document\n  abstract pay(): void;\n}\ninterface B {\n  pay(): void;\n}\nfunction pay(a: A) {\n  return a.pay();\n}\n";
    assert_eq!(found("a.ts", abstracts, "stub"), []);
}

#[test]
fn cr027_each_cast_to_any_is_reported_once() {
    let code = "function read(x: unknown, y: unknown) {\n  const a = x as any;\n  return [\n    a,\n    (y as any).name,\n    (x as any) as string,\n  ];\n}\nexport const z = (globalThis as any).z;\n";
    let expected: Vec<_> = [("read", 2), ("read", 5), ("read", 6), ("-", 9)]
        .map(|(f, l)| (f.to_owned(), l))
        .to_vec();
    assert_eq!(found("a.ts", code, "unsafe_cast"), expected);
    assert_eq!(found("a.tsx", code, "unsafe_cast"), expected);
    let old = "function read(x: unknown) {\n  return <any>x;\n}\n";
    assert_eq!(found("a.ts", old, "unsafe_cast"), at("read", 2));
    let twice = "function read(x: unknown) {\n  return (x as any) + (x as any);\n}\n";
    assert_eq!(found("a.ts", twice, "unsafe_cast").len(), 2);
}

#[test]
fn cr027_other_uses_of_the_word_pass() {
    let code = "// x as any\nconst any = 1;\nfunction f(x: unknown, list: any[]) {\n  const text = 'x as any';\n  const a = x as unknown;\n  const b = x as string;\n  const c = x as Company;\n  const d = { any: any } as const;\n  const e = x satisfies unknown;\n  return `${text} as any`;\n}\n";
    assert_eq!(found("a.ts", code, "unsafe_cast"), []);
    let (_, report) = scan(
        "a.js",
        "function f() { return 1; }\n",
        "[rules]\nunsafe_cast = \"warn\"\n",
    );
    assert_eq!(
        report["rules_unavailable"],
        json!([{"rule": "unsafe_cast", "language": "javascript"}])
    );
}
