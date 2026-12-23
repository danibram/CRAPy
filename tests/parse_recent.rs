//! Purpose: Test recent Go, Rust and TypeScript syntax that the grammars reject, found in real projects.
//! Invariants: Lines and metrics match the same file without the construct. Broken code stays unverified.
//! Verify: cargo test --locked --test parse_recent

use serde_json::Value;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

const GO: &str = "func Pick(a, b int) int {\n\tif a > 0 && b > 0 {\n\t\tfor a < b {\n\t\t\ta++\n\t\t}\n\t}\n\treturn a\n}\n";
const RUST: &str = "pub fn pick(a: i32, b: i32) -> i32 {\n    if a > 0 && b > 0 {\n        while a < b {\n            step();\n        }\n    }\n    a\n}\n";
const TS: &str = "export function pick(a, b) {\n  if (a && b) {\n    for (const x of a) {\n      if (x & b) return x;\n    }\n  }\n  return null;\n}\n";

fn after(name: &str) -> (&'static str, &'static str) {
    match name.rsplit('.').next().unwrap() {
        "go" => ("package p\n", GO),
        "rs" => ("", RUST),
        _ => ("", TS),
    }
}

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

fn whole(name: &str, code: &str) -> Value {
    let (package, tail) = after(name);
    scan(name, &format!("{package}{code}\n{tail}"))
}

fn last(report: &Value) -> Value {
    let functions = report["files"][0]["functions"].as_array().unwrap();
    functions.last().unwrap().clone()
}

/// The function after the construct must not change where it is or how it measures.
fn accepted(name: &str, code: &str) -> Value {
    let report = whole(name, code);
    assert_eq!(report["errors"], serde_json::json!([]), "{name}: {code}");
    let (package, tail) = after(name);
    let (here, alone) = (
        last(&report),
        last(&scan(name, &format!("{package}{tail}"))),
    );
    let moved = code.lines().count() as u64;
    assert_eq!(
        here["line"],
        alone["line"].as_u64().unwrap() + moved,
        "{code}"
    );
    for metric in ["cognitive", "cyclomatic", "nesting", "code_lines", "tokens"] {
        assert_eq!(here[metric], alone[metric], "{metric}: {code}");
    }
    report
}

fn labels(report: &Value) -> Vec<&str> {
    let list = report["files"][0]["syntax_adaptations"].as_array();
    list.into_iter()
        .flatten()
        .map(|label| label.as_str().unwrap())
        .collect()
}

fn adapted(name: &str, code: &str) {
    assert!(!labels(&accepted(name, code)).is_empty(), "{name}: {code}");
}

#[test]
fn cr071_go_can_allocate_the_value_of_an_expression() {
    for code in [
        "var x = new(f(1))",
        "var x = new(\"a\")",
        "var x = new(1)",
        "var x = new(!*b)",
        "var x = new(uint(1))",
        "var x = new(a + b)",
        "var x = new(T{A: 1})",
        "var x = new(a[0])",
        "var x = S{A: new(p.B(c)), D: new(\"e\")}",
    ] {
        adapted("a.go", code);
    }
}

#[test]
fn cr071_a_go_method_can_have_type_parameters() {
    adapted("a.go", "func (a *A) sub[T any](x T) {}");
    adapted(
        "a.go",
        "func (a *A) sub[\n\tK comparable,\n\tV any,\n](x map[K]V) {}",
    );
}

#[test]
fn cr071_rust_attributes_can_repeat_and_sit_in_patterns() {
    for code in [
        "fn f(#[a] #[b] x: i32) {}",
        "fn f(\n    #[future(awt)]\n    #[from(empty)]\n    x: i32,\n    #[c] y: i32,\n) {}",
        "fn f(#[a(1, true)]\n    #[b]\n    #[c] x: i32) {}",
        "fn f() { let S { ref a, #[cfg(test)] ref b } = c; }",
        "fn f() { let S { #[cfg(test)] b, .. } = c; }",
        "fn f() { let S { a, #[cfg(test)] b: _ } = c; }",
    ] {
        adapted("a.rs", code);
    }
}

#[test]
fn cr071_a_const_argument_can_be_negative() {
    adapted("a.rs", "struct S { o: C<i8, -10, 10> }");
    adapted("a.rs", "fn f() { let x = C::<i8, -1>::n(); }");
}

#[test]
fn cr071_a_module_can_reexport_its_types_under_one_name() {
    adapted("a.ts", "export type * as A from 'x';");
    adapted(
        "a.tsx",
        "export type * as A from 'x';\nexport type * as B from \"y\";",
    );
}

#[test]
fn cr071_the_function_around_the_construct_keeps_its_name_and_complexity() {
    let report = accepted(
        "a.go",
        "func (a *A) big[T any](x T) *int {\n\tif a != nil {\n\t\treturn new(a.n())\n\t}\n\treturn nil\n}",
    );
    let first = &report["files"][0]["functions"][0];
    assert_eq!(first["cognitive"], 1);
    assert_eq!(first["cyclomatic"], 2);
    assert!(first["name"].as_str().unwrap().ends_with("big"), "{first}");
}

#[test]
fn cr071_valid_code_is_left_alone() {
    for (name, code) in [
        ("a.go", "var x = new(T)"),
        ("a.go", "var x = new([]int)"),
        ("a.go", "var x = new(p.T)"),
        ("a.go", "func sub[T any](x T) {}"),
        ("a.rs", "fn f(#[a(b)] x: i32, #[c] y: i32) {}"),
        ("a.rs", "fn f() { let x = a < -10; }"),
        ("a.ts", "import type * as A from 'x';"),
    ] {
        assert!(labels(&accepted(name, code)).is_empty(), "{name}: {code}");
    }
}

#[test]
fn cr071_broken_code_stays_unverified() {
    for (name, code) in [
        ("a.go", "var x = new(f(1)"),
        ("a.go", "var x = new(a b)"),
        ("a.go", "func (a *A) sub[T any(x T) {}"),
        ("a.rs", "fn f(#[a] #[b]) {}"),
        ("a.rs", "fn f(#[a] #b] x: i32) {}"),
        ("a.rs", "struct S { o: C<i8, -> }"),
        ("a.ts", "export type * as from 'x';"),
    ] {
        let report = whole(name, code);
        assert_eq!(report["verdict"], "unverified", "{name}: {code}");
    }
}

#[test]
fn a_minus_sign_belongs_to_its_own_const_argument() {
    let source = "fn f() { if b { n::<-1, 1>() } else { n::<1, -1>() } }";
    let report = crapy::measure_source("a.rs", source).unwrap();
    assert_eq!(report.functions[0].identical_branches, 0);
}

#[test]
fn pattern_attributes_affect_only_their_own_body() {
    let source = "fn f() {
        let S {
            #[cfg(
                /* TODO */
                test
            )]
            b, .. } = c;
    }";
    let report = crapy::measure_source("a.rs", source).unwrap();
    let other = crapy::measure_source("a.rs", &source.replace("test", "unix")).unwrap();
    assert_eq!(report.todo_comments, 1);
    assert_eq!(report.functions[0].code_lines, 7);
    assert_ne!(
        report.functions[0].body_fingerprint(),
        other.functions[0].body_fingerprint()
    );
    let alone = crapy::measure_source("a.rs", RUST).unwrap();
    let together = crapy::measure_source("a.rs", &format!("{source}\n{RUST}")).unwrap();
    assert_eq!(
        together.functions[1].body_fingerprint(),
        alone.functions[0].body_fingerprint()
    );
}

#[test]
fn each_negative_argument_adds_one_token_at_its_own_depth() {
    let source = "fn f() { if b { n::<1, 2>(); n::<-1, 2>(); n::<-1, 2>(); } }";
    let plain = crapy::measure_source("a.rs", &source.replace("-1", "1")).unwrap();
    let report = crapy::measure_source("a.rs", source).unwrap();
    let f = &report.functions[0];
    let metrics = f.experimental.as_ref().unwrap();
    assert_eq!(plain.functions[0].tokens, 36);
    assert_eq!(f.tokens, plain.functions[0].tokens + 2);
    assert_eq!(metrics.nesting_area, f.tokens - 2);
    assert_eq!(metrics.local_duplicate_statements, 1);
}

#[test]
fn rust_doc_comments_count_once_per_comment() {
    let source = "//! TODO file\n/// FIXME method\n/** TODO and HACK */\nfn f() {}";
    let report = crapy::measure_source("a.rs", source).unwrap();
    assert_eq!(report.todo_comments, 3);
}
