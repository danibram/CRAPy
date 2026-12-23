//! Purpose: Test everyday TypeScript and JSX that the grammar rejects without help.
//! Invariants: Lines and metrics match the same file without the construct. Broken code stays unverified.
//! Verify: cargo test --locked --test parse_typescript

use serde_json::Value;
use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};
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
fn cr067_an_imported_type_can_be_a_type_argument() {
    for code in [
        "const m = await original<typeof import(\"std-env\")>();",
        "const m = { ...(await original<typeof import('../../src/utils/dep.ts')>()), a: 1 };",
        "const m = original<\n  typeof import('node:fs')\n>();",
        "const m = original<typeof import('x').default>();",
        "const m = original<import('x').Options>();",
        "const a = original<typeof import('x')>(), b = original<typeof import('y')>();",
    ] {
        adapted("a.ts", code);
        adapted("a.tsx", code);
    }
}

#[test]
fn cr067_a_tagged_template_can_take_any_type() {
    for code in [
        "const r = sql<{ id: string }>`select ${1}`;",
        "const r = await sql<{\n  id: string\n  name: string\n}>`select a from b where c = ${1}`.execute(1);",
        "const r = sql<string[]>`a`.as('x');",
        "const r = db.sql<{ café: string }>`a`;",
        "const r = sql<Array<{ id: string }>>`a`;",
    ] {
        adapted("a.ts", code);
        adapted("a.tsx", code);
    }
}

#[test]
fn cr067_a_reexport_can_have_import_attributes() {
    for code in [
        "export { default as text } from './a.txt' with { type: 'text' };",
        "export * from './a.json' with { type: 'json' };",
        "export { default as text } from './a.js' with /* data */ {\n  type: 'text',\n};",
    ] {
        adapted("a.ts", code);
        adapted("a.js", code);
    }
}

#[test]
fn cr067_an_abstract_field_can_override() {
    for code in [
        "abstract class A { abstract override kind: string }",
        "abstract class A { protected abstract override readonly kind: string }",
    ] {
        adapted("a.ts", code);
    }
}

#[test]
fn cr067_jsx_can_hold_a_bare_ampersand() {
    for code in [
        "const a = <a href=\"/?a=1&utm_medium=x&b=2\">x</a>;",
        "const a = <a href='/new?labels=bug&projects=&template=bug.yml'>x</a>;",
        "const a = <p>Terms & conditions</p>;",
        "const a = <p>\n  R&D &amp; sales {1 & 2} && more\n</p>;",
        "const a = (1 & 2) ? <Link to=\"/?a=1&b=2\" on={3 & 4} /> : null;",
    ] {
        adapted("a.tsx", code);
        adapted("a.jsx", code);
        adapted("a.js", code);
    }
}

#[test]
fn cr067_several_constructs_work_in_one_file() {
    adapted(
        "a.tsx",
        "export { x } from './x' with { type: 'text' };\nconst m = await original<typeof import('x')>();\nconst r = sql<{ id: string }>`a`;\nconst a = <a href=\"/?a=1&b=2\">Q&A</a>;",
    );
}

#[test]
fn cr067_a_long_union_is_not_deep_nesting() {
    let members: String = (0..4000).map(|i| format!("  | 'key.{i}'\n")).collect();
    let started = Instant::now();
    accepted("a.ts", &format!("export type Key =\n{members};"));
    assert!(started.elapsed() < Duration::from_secs(20));
    let deep = format!("const a = {}1{};", "(".repeat(300), ")".repeat(300));
    assert_eq!(
        scan("a.ts", &format!("{deep}\n{AFTER}"))["verdict"],
        "unverified"
    );
}

#[test]
fn cr067_valid_code_is_left_alone() {
    for (name, code) in [
        (
            "a.ts",
            "type M = typeof import('x');\nimport t from './a.txt' with { type: 'text' };\nconst r = sql<string>`a`;",
        ),
        (
            "a.tsx",
            "const a = <a title=\"a &amp; b\">&copy; {1 & 2}</a>;",
        ),
    ] {
        let report = accepted(name, code);
        assert!(
            report["files"][0].get("syntax_adaptations").is_none(),
            "{code}"
        );
    }
}

#[test]
fn cr067_broken_code_stays_unverified() {
    for (name, code) in [
        ("a.ts", "const m = original<typeof import('x'>();"),
        ("a.ts", "const m = original<typeof import()>();"),
        ("a.ts", "const r = sql<{ id: string }`a`;"),
        ("a.ts", "export { x } from './x' with type;"),
        ("a.ts", "const a = 1 & ;"),
        ("a.tsx", "const a = <a href=\"/?a=1&b=2>x</a>;"),
        ("a.tsx", "const view = <any>x;"),
        ("a.tsx", "const a = <p>Terms & {conditions</p>;"),
    ] {
        let report = scan(name, &format!("{code}\n{AFTER}"));
        assert_eq!(report["verdict"], "unverified", "{name}: {code}");
    }
}

#[test]
fn erased_type_comments_count_once_and_stay_out_of_code_lines() {
    let source = "function outer() {
        function inner() {
            return sql<{
                // TODO fix
                /* FIXME
                   HACK */
                id: 'TODO'
            }[]>`select *`;
        }
        return inner();
    }";
    let report = crapy::measure_source("a.ts", source).unwrap();
    assert_eq!(report.syntax_adaptations, ["typescript_tagged_template"]);
    assert_eq!(report.todo_comments, 2);
    assert_eq!(report.functions[0].code_lines, 3);
    assert_eq!(report.functions[1].code_lines, 5);
    assert_eq!(report.functions[0].tokens, 7);
    assert_eq!(report.functions[1].tokens, 19);
}

#[test]
fn erased_types_ignore_formatting_and_comments_in_branch_comparisons() {
    let source = "function f(b: boolean) {
        if (b) { return sql<{ /* FIXME */ id: string }[]>`a`; }
        else { return sql<{id:string}[]>`a`; }
    }";
    let report = crapy::measure_source("a.ts", source).unwrap();
    assert_eq!(report.todo_comments, 1);
    assert_eq!(report.functions[0].identical_branches, 1);
}

#[test]
fn import_types_keep_each_token_and_ignore_comments_between_tokens() {
    let source = "function f() { if (b) { return original<typeof import('x y')>(); } }";
    let spaced = source.replace("import('x y')", "import(\n // TODO\n 'x y' /* FIXME */\n)");
    let compact = crapy::measure_source("a.ts", source).unwrap();
    let report = crapy::measure_source("a.ts", &spaced).unwrap();
    let different = crapy::measure_source("a.ts", &source.replace("x y", "xy")).unwrap();
    let f = &report.functions[0];
    assert_eq!(report.todo_comments, 2);
    assert_eq!(f.code_lines, 3);
    assert_eq!(f.calls, 1);
    assert_eq!(f.tokens, 22);
    assert_eq!(f.tokens, compact.functions[0].tokens);
    assert_eq!(
        f.body_fingerprint(),
        compact.functions[0].body_fingerprint()
    );
    assert_ne!(
        f.body_fingerprint(),
        different.functions[0].body_fingerprint()
    );
}

#[test]
fn computed_imports_keep_type_arguments_inside_their_module_expression() {
    let source = "function load(x) {
        const name = import(resolve<import('./types').Name>(x)) + x;
        return import(x as import('./paths').Path, { with: { type: 'json' } });
    }";
    for path in ["a.ts", "a.tsx"] {
        let file = crapy::measure_source(path, source).unwrap();
        assert_eq!(file.imports, ["./types".into(), "./paths".into()].into());
        assert_eq!(file.functions[0].calls, 3);
        assert_eq!(file.functions[0].fan_out, 2);
    }
}

#[test]
fn imports_on_both_sides_of_an_assertion_have_different_roles() {
    let source = "function load() {
        return import('./runtime') as Promise<import('./types').Row<string>>;
    }";
    for path in ["a.ts", "a.tsx"] {
        let file = crapy::measure_source(path, source).unwrap();
        assert_eq!(file.imports, ["./types".into()].into());
        assert_eq!(file.functions[0].calls, 1);
    }
}

#[test]
fn invalid_import_types_in_clean_trees_stay_unverified() {
    for source in [
        "type Bad = import(path).Row;",
        "interface Bad { x: typeof import('a', 'b') }",
        "function f(x) { return x as import().Row; }",
    ] {
        let error = crapy::measure_source("a.ts", source).unwrap_err();
        assert!(error.contains("parser rejected"), "{source}: {error}");
    }
}

#[test]
fn nested_runtime_imports_do_not_cancel_a_type_in_another_argument() {
    let source = "function f(x) {
        return use(import(import(import('./runtime'))), read<import('./types').Row>(x));
    }";
    let file = crapy::measure_source("a.ts", source).unwrap();
    assert_eq!(file.imports, ["./types".into()].into());
    assert_eq!(file.functions[0].calls, 5);
    assert_eq!(file.functions[0].fan_out, 3);
}

#[test]
fn generic_imports_on_both_sides_of_an_arrow_signature_keep_their_modules() {
    let source = "function f() {
        return (a: import('./a').Row<C>): import('./b').Row<C> => a;
    }";
    for path in ["a.ts", "a.tsx"] {
        let file = crapy::measure_source(path, source).unwrap();
        assert_eq!(file.imports, ["./a".into(), "./b".into()].into());
        assert_eq!(file.functions.len(), 2);
        assert_eq!(file.functions[0].calls, 0);
    }
}
