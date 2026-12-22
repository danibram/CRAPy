//! Purpose: Check that the retry keeps runtime expressions, names and original source text.
//! Invariants: Only confirmed syntax adaptations may affect the measured tree.
//! Verify: cargo test --locked --lib engine::compat

use super::{LANG, parse};
use crate::measure_source;

#[test]
fn keeps_runtime_imports_in_comparisons_and_indexed_accesses() {
    let code = "type T = readonly import('x').P[];\n\
        type U = import('x').P /* index */ ['s'];\n\
        function f(x) { return x < import('y').B['s'] > (1); }\n\
        function g() { return import('z').B['s']; }";
    let file = measure_source("a.ts", code).unwrap();
    assert_eq!(file.syntax_adaptations, ["typescript_import_type"]);
    assert_eq!(file.functions[0].calls, 1);
    assert_eq!(file.functions[1].calls, 1);
}

#[test]
fn preserves_generic_calls_with_negative_type_arguments() {
    // In an argument list, `c < -1, d > (1)` can parse cleanly as a single generic call.
    // Spaces around both operators do not distinguish it from `c<-1, D>(1)`.
    let code = "function f(c, d) { return use(c<-1, T>(1), c < -0.5, d > (1)); }";
    let file = measure_source("a.ts", code).unwrap();
    assert!(file.syntax_adaptations.is_empty());
    assert_eq!(file.functions[0].calls, 3);
    let (ast, _) = parse("a.ts", code, LANG::Typescript).unwrap();
    assert_eq!(ast.source(), code.as_bytes());
}

#[test]
fn keeps_clean_names_and_type_arguments_during_a_comparison_retry() {
    let code = "type T = Map<unique symbol, 1>; const as = who();\n\
        function f(i, unique) { return i < unique.length - 1 && use(i < -1, T > (1)); }";
    let (ast, labels) = parse("a.ts", code, LANG::Typescript).unwrap();
    assert_eq!(labels, ["typescript_unique_name"]);
    assert_eq!(ast.source(), code.as_bytes());
    let file = measure_source("a.ts", code).unwrap();
    assert_eq!(file.functions[0].calls, 2);
}

#[test]
fn recovers_both_imports_when_the_error_follows_the_last_declarator() {
    let code = "async function f() {\n\
        const a = await g<typeof import('a')>(), b = await g<import('b').T>()\n}";
    let file = measure_source("a.ts", code).unwrap();
    assert_eq!(file.syntax_adaptations, ["typescript_import_type"]);
    assert_eq!(file.functions[0].calls, 2);
}

#[test]
fn keeps_runtime_comparisons_beside_an_awaited_type_query() {
    let code = "async function f(x) {\n\
        const a = await x < import('a').T > (1)\n\
        const b = await x<typeof import('b')>(1)\n\
        return { a, b }\n}";
    let (ast, labels) = parse("a.ts", code, LANG::Typescript).unwrap();
    assert_eq!(labels, ["typescript_import_type"]);
    assert_eq!(ast.source(), code.as_bytes());
    let tree = ast.as_tree_sitter().root_node();
    let first = code.find("import").unwrap();
    let last = code.rfind("import").unwrap();
    assert_eq!(
        tree.descendant_for_byte_range(first, first + 6)
            .unwrap()
            .kind(),
        "import"
    );
    assert_eq!(
        tree.descendant_for_byte_range(last, last + 6)
            .unwrap()
            .kind(),
        "identifier"
    );
}

#[test]
fn restores_bindings_and_leaves_assertions_and_membership_tests_intact() {
    let code = "interface P {\n a: T\n /* input */ in?: V\n}\n\
        let as = () => 1;\n\
        function f(x) { return use(as(), x as number, 'in' in x); }";
    let file = measure_source("a.tsx", code).unwrap();
    assert_eq!(
        file.syntax_adaptations,
        ["typescript_as_name", "typescript_in_property"]
    );
    assert_eq!(file.functions[0].name, "as");
    assert_eq!(file.functions[1].calls, 2);
    let (ast, _) = parse("a.tsx", code, LANG::Tsx).unwrap();
    assert_eq!(ast.source(), code.as_bytes());
}

#[test]
fn restores_null_bytes_in_text() {
    let code = "/* a\0b */ function f(x) { return /[\0]/.test(`${x}\0`); }";
    let (ast, labels) = parse("a.js", code, LANG::Javascript).unwrap();
    assert_eq!(labels, ["null_in_text"]);
    assert_eq!(ast.source(), code.as_bytes());
}

#[test]
fn rejects_null_bytes_in_expressions_even_beside_literal_text() {
    for name in ["a.ts", "a.tsx", "a.js"] {
        for code in ["const a = `x${y\0}z`;", "const s = 'x\0';\0"] {
            assert!(measure_source(name, code).is_err(), "{name}: {code}");
        }
    }
}

#[test]
fn rejects_incomplete_types_and_runtime_array_suffixes() {
    for code in [
        "const k: import(x).P[] = [];",
        "const k: import('x', 'y').P[] = [];",
        "const k: import('x').P[ = [];",
        "const k = import('x').P[];",
        "interface P { a: V in?: V }",
    ] {
        assert!(measure_source("a.ts", code).is_err(), "{code}");
    }
}

#[test]
fn recovers_consecutive_comparisons_in_one_array() {
    let code = "const x = [a < -1, b < -2, c > 3];\nfunction f() { return x; }";
    let file = measure_source("a.ts", code).unwrap();
    assert_eq!(file.syntax_adaptations, ["typescript_negative_comparison"]);
    assert_eq!(file.functions[0].name, "f");
}
