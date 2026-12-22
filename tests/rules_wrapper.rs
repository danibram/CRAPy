//! Purpose: Test the opt-in rule for private functions that only forward their arguments.
//! Invariants: A name used outside the file, a second use or any added behavior keeps the rule silent.
//! Verify: cargo test --locked --test rules_wrapper

use serde_json::{Value, json};
use std::fs;
use std::process::Command;
use tempfile::tempdir;

fn scan(name: &str, code: &str, config: &str) -> (i32, Value) {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join(name), code).unwrap();
    fs::write(dir.path().join("crapy.toml"), config).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(dir.path())
        .args([name, "--json", "--config", "crapy.toml"])
        .output()
        .unwrap();
    let report = serde_json::from_slice(&output.stdout).unwrap();
    (output.status.code().unwrap(), report)
}

fn found(name: &str, code: &str, rule: &str) -> Vec<(String, u64)> {
    let (exit, report) = scan(name, code, &format!("[rules]\n{rule} = \"warn\"\n"));
    assert_eq!(exit, 0, "{code}\n{report}");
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

const RULE: &str = "redundant_wrapper";

/// Puts one definition of `total` on line 2 of a module that calls it once.
fn module(definition: &str) -> String {
    format!(
        "import {{ sum, prices }} from './prices.js';\n{definition}\nexport function bill(items, tax) {{\n  return total(items, tax) + 1;\n}}\n"
    )
}

#[test]
fn cr029_a_private_forwarder_used_once_is_redundant() {
    for definition in [
        "function total(items, tax) {\n  return sum(items, tax);\n}",
        "function total(items, tax) { sum(items, tax); }",
        "const total = (items, tax) => sum(items, tax);",
        "const total = (items, tax) => {\n  return sum(items, tax);\n};",
        "const total = function (items, tax) { return (sum(items, tax)); };",
        "const total = (...parts) => sum(...parts);",
    ] {
        let code = module(definition);
        assert_eq!(found("a.js", &code, RULE), at("total", 2), "{definition}");
        assert_eq!(found("a.ts", &code, RULE), at("total", 2), "{definition}");
    }
    let typed = "const total = (items: number[], tax: number): number => sum(items, tax);";
    assert_eq!(found("a.ts", &module(typed), RULE), at("total", 2));
}

#[test]
fn cr029_a_forwarder_inside_another_function_is_private_too() {
    let code = "function bill(items) {\n  const total = (list) => sum(list);\n  return total(items) + 1;\n}\n";
    assert_eq!(found("a.js", code, RULE), at("total", 2));
}

#[test]
fn cr029_a_function_that_adds_something_is_not_a_wrapper() {
    for definition in [
        "function total(items, tax) {\n  if (!items) throw new Error('No items');\n  return sum(items, tax);\n}",
        "const total = (items, tax) => sum(tax, items);",
        "const total = (items, tax) => sum(items);",
        "const total = (items, tax) => sum(items, tax, 2);",
        "const total = (items, tax) => sum(items, tax) + 1;",
        "const total = (items, tax = 1) => sum(items, tax);",
        "const total = ({ items }, tax) => sum(items, tax);",
        "const total = async (items, tax) => sum(items, tax);",
        "function* total(items, tax) { return sum(items, tax); }",
        "const total = (items, tax) => new sum(items, tax);",
        "const total = (items, tax) => prices.sum(items, tax);",
        "const total = (items, tax) => prices()(items, tax);",
        "const total = (items, tax) => prices[tax](items, tax);",
        "function total(items, tax) { return total(items, tax); }",
        "function total(items, tax) {\n  // The API swaps these two on purpose.\n  return sum(items, tax);\n}",
    ] {
        assert_eq!(found("a.js", &module(definition), RULE), [], "{definition}");
    }
    for definition in [
        "const total = (items: unknown, tax: number): items is string => sum(items, tax);",
        "const total = <T,>(items: T, tax: number) => sum(items, tax);",
        "const total = (items: number[], tax: number) => sum(items, tax) as number;",
    ] {
        assert_eq!(found("a.ts", &module(definition), RULE), [], "{definition}");
    }
    let called = "function each(items, run) {\n  const one = (item) => run(item);\n  return one(items);\n}\n";
    assert_eq!(found("a.js", called, RULE), at("one", 2));
    let given = "function each(items) {\n  const one = (run, item) => run(run, item);\n  return one(items, 1);\n}\n";
    assert_eq!(found("a.js", given, RULE), [], "the callee is a parameter");
}

#[test]
fn cr029_exports_second_uses_and_references_protect_a_forwarder() {
    let forwarder = "const total = (items) => sum(items);";
    for rest in [
        "export { total };\nexport const a = total([1]);",
        "export default total;\nexport const a = total([1]);",
        "module.exports = { total };\nconst a = total([1]);",
        "exports.total = total;\nconst a = total([1]);",
        "export const a = total([1]) + total([2]);",
        "export const a = [[1]].map(total);",
        "export const a = 1;",
        "export const a = { total };",
    ] {
        let code = format!("{forwarder}\n{rest}\n");
        assert_eq!(found("a.js", &code, RULE), [], "{rest}");
    }
    let exported = "export const total = (items) => sum(items);\nexport const a = total([1]);\n";
    assert_eq!(found("a.js", exported, RULE), []);
    // Without imports or exports this is a script, and another script can call the global.
    let script = "function total(items) { return sum(items); }\nshow(total([1]));\n";
    assert_eq!(found("a.js", script, RULE), []);
    let method = "export class Bill {\n  total(items) { return sum(items); }\n  pay(items) { return this.total(items); }\n}\n";
    assert_eq!(found("a.js", method, RULE), []);
    let property = "import { sum } from './sum.js';\nconst total = (items) => sum(items);\nexport const a = (bill) => bill.total + total(bill.items);\n";
    assert_eq!(
        found("a.js", property, RULE),
        at("total", 2),
        "a property is not a use"
    );
}

#[test]
fn cr029_the_rule_starts_off_and_is_unavailable_elsewhere() {
    let code = module("const total = (items, tax) => sum(items, tax);");
    let (_, plain) = scan("a.js", &code, "");
    assert!(plain.get("diagnostics").is_none());
    let (exit, go) = scan(
        "a.go",
        "package a\nfunc total(a int) int { return sum(a) }\nfunc B() int { return total(1) }\n",
        "[rules]\nredundant_wrapper = \"warn\"\n",
    );
    assert_eq!(exit, 0);
    assert_eq!(go["diagnostics"], json!([]));
    assert_eq!(
        go["rules_unavailable"],
        json!([{"rule": "redundant_wrapper", "language": "go"}])
    );
}
