//! Purpose: Test more everyday TypeScript that the grammar rejects, found by scanning real projects.
//! Invariants: Lines and metrics match the same file without the construct. Broken code stays unverified.
//! Verify: cargo test --locked --test parse_typescript_2

use serde_json::Value;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

const AFTER: &str = "export function pick(a, b) {\n  if (a && b) {\n    for (const x of a) {\n      if (x & b) return x;\n    }\n  }\n  return null;\n}\n";

fn scan(name: &str, code: &str) -> Value {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join(name), code).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(dir.path())
        .args([name, "--json", "--functions"])
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap()
}

fn function(report: &Value, name: &str) -> Value {
    let list = report["files"][0]["functions"].as_array().unwrap();
    list.iter().find(|f| f["name"] == name).unwrap().clone()
}

/// The code before `pick` must not change where it is or how it measures.
fn accepted(name: &str, code: &str) -> Value {
    let report = scan(name, &format!("{code}\n{AFTER}"));
    assert_eq!(report["errors"], serde_json::json!([]), "{name}: {code}");
    assert_eq!(report["verdict"], "continue", "{name}: {code}");
    let plain = scan(name, AFTER);
    let (here, alone) = (function(&report, "pick"), function(&plain, "pick"));
    let moved = code.lines().count() as u64;
    assert_eq!(
        here["line"],
        alone["line"].as_u64().unwrap() + moved,
        "{code}"
    );
    for metric in [
        "cognitive",
        "cyclomatic",
        "nesting",
        "code_lines",
        "tokens",
        "parameters",
    ] {
        assert_eq!(here[metric], alone[metric], "{metric}: {code}");
    }
    report
}

fn adapted(name: &str, code: &str) {
    let report = accepted(name, code);
    let labels = report["files"][0]["syntax_adaptations"].as_array();
    assert!(labels.is_some_and(|l| !l.is_empty()), "{name}: {code}");
}

#[test]
fn cr068_an_imported_type_can_have_a_suffix_or_a_modifier() {
    for code in [
        "interface A { p: import('./d').P[]; }",
        "const k: import('./d').P[] = [];",
        "let s: Awaited<ReturnType<import('p').B['s']>> | undefined;",
        "interface A { readonly c: readonly import('@e/p').R[]; }",
        "const x = r.c as unknown as import('@/l').C[];",
        "function f(a: import('x').A[]): import('x').B[] { return []; }",
        "const m: Record<string, import('x').A[]> = {};",
    ] {
        adapted("a.ts", code);
        adapted("a.tsx", code);
    }
}

#[test]
fn cr068_text_can_hold_a_null_character() {
    for code in [
        "const k = a.join('\0');",
        "const k = `${a}\0${b}`;",
        "// a\0b",
        "const k = \"a\0b\"; const m = /a\0b/;",
    ] {
        for name in ["a.ts", "a.tsx", "a.js"] {
            adapted(name, code);
        }
    }
}

#[test]
fn cr068_as_can_be_a_variable() {
    adapted("a.ts", "let as = 1; as = 2;");
}

#[test]
fn cr068_a_comparison_with_a_negative_number_can_precede_a_comma() {
    for code in [
        "const r = { a: s !== 'x' && c < -12, b: 1 };",
        "const r = { a: c < -12, b: d > 1 };",
        "const r = [c < -12, d > 1];",
        "f(c < -0.5, d > 1);",
    ] {
        adapted("a.ts", code);
        adapted("a.tsx", code);
    }
}

#[test]
fn cr068_a_property_named_in_can_follow_a_line_without_a_semicolon() {
    for code in [
        "interface P {\n  point: V\n  in: V\n  out: V\n}",
        "interface P {\n  a: V\n  /** b */\n  in?: V\n}",
        "type P = {\n  a: V\n  in: V\n}",
    ] {
        adapted("a.ts", code);
        adapted("a.tsx", code);
    }
}

#[test]
fn cr068_several_constructs_work_in_one_file() {
    adapted(
        "a.tsx",
        "interface P {\n  a: V\n  in: V\n}\nconst k: import('./d').P[] = [];\nconst j = a.join('\0');\nconst r = { a: c < -12, b: d > 1 };\nlet as = 1;\nconst v = <p>Q&A</p>;",
    );
}

#[test]
fn cr068_valid_code_is_left_alone() {
    for code in [
        "const a = c < -12 && 'in' in b; const x = b as string;",
        "const m = import('x'); const g = f<-1, 2>(1);",
        "for (const k in b) { use(k); }",
        "interface P { in: V; as: V; out: V }",
        "const as = who(); use(as, x as string);",
        "f(c < -0.5, d > (1));",
        "type T = Map<unique symbol, 1>; const b = i > unique.length;",
    ] {
        let report = accepted("a.ts", code);
        assert!(
            report["files"][0].get("syntax_adaptations").is_none(),
            "{code}"
        );
    }
}

#[test]
fn cr068_broken_code_stays_unverified() {
    for (name, code) in [
        ("a.ts", "const k: import('./d'.P[] = [];"),
        ("a.ts", "const k: import().P[] = [];"),
        ("a.ts", "let as = ;"),
        ("a.ts", "const r = { a: c < -, b: 1 };"),
        ("a.ts", "interface P { a: V in: V }"),
        ("a.ts", "const a\0b = 1;"),
        ("a.ts", "const a = 1;\0"),
    ] {
        let report = scan(name, &format!("{code}\n{AFTER}"));
        assert_eq!(report["verdict"], "unverified", "{name}: {code}");
    }
}

#[test]
fn cr068_a_type_query_import_needs_no_semicolon() {
    for call in [
        "f<typeof import('x')>()",
        "f<import('x').T>(1)",
        "f<typeof import('x')>(z)",
    ] {
        let code = format!("g(async (f) => {{\n  const m = await {call}\n  return {{ ...m }}\n}})");
        adapted("a.ts", &code);
        adapted("a.tsx", &code);
    }
}

#[test]
fn cr068_unique_can_be_a_variable_in_a_comparison() {
    for code in [
        "for (let i = 0; i < unique.length; i++) { g(i); }",
        "const b = i < unique;",
        "const b = i < unique[0] && unique.length < 2;",
    ] {
        adapted("a.ts", code);
        adapted("a.tsx", code);
    }
}

#[test]
fn cr068_an_ampersand_can_share_its_text_with_parentheses() {
    adapted(
        "a.tsx",
        "function x() {\n  return (\n    <m.div>\n      <div>\n        <aside>\n          x{y}\n          {z}\n          x<div>\n            <p>\n              a & b (c). d\n            </p>\n          </div>\n        </aside>\n      </div>\n    </m.div>\n  );\n}",
    );
}
