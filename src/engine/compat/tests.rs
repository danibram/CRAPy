//! Purpose: Check that the retry keeps runtime expressions, names and original source text.
//! Invariants: Only confirmed syntax adaptations may affect the measured tree.
//! Verify: cargo test --locked --lib engine::compat

use super::{LANG, Parsed, parse};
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
    assert_eq!(file.imports, ["x".into()].into());
}

#[test]
fn preserves_generic_calls_with_negative_type_arguments() {
    // In an argument list, `c < -1, d > (1)` can parse cleanly as a single generic call.
    // Spaces around both operators do not distinguish it from `c<-1, D>(1)`.
    let code = "function f(c, d) { return use(c<-1, T>(1), c < -0.5, d > (1)); }";
    let file = measure_source("a.ts", code).unwrap();
    assert!(file.syntax_adaptations.is_empty());
    assert_eq!(file.functions[0].calls, 3);
    let Parsed { ast, .. } = parse("a.ts", code, LANG::Typescript).unwrap();
    assert_eq!(ast.source(), code.as_bytes());
}

#[test]
fn keeps_clean_names_and_type_arguments_during_a_comparison_retry() {
    let code = "type T = Map<unique symbol, 1>; const as = who();\n\
        function f(i, unique) { return i < unique.length - 1 && use(i < -1, T > (1)); }";
    let Parsed { ast, labels, .. } = parse("a.ts", code, LANG::Typescript).unwrap();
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
    assert_eq!(file.imports, ["a".into(), "b".into()].into());
}

#[test]
fn keeps_the_type_dependency_when_the_closing_bracket_starts_a_line() {
    let code = "async function f(x) {\r\n\
        return await load<import('./schema').Row\r\n    >(x)\r\n}";
    let file = measure_source("a.cts", code).unwrap();
    assert_eq!(file.imports, ["./schema".into()].into());
    assert_eq!(file.functions[0].calls, 1);
}

#[test]
fn comments_before_type_argument_delimiters_preserve_calls_and_todos() {
    let code = "function f() {\n\
        read<import('./schema').Row // TODO\n, number>();\n\
        return load<typeof import('./db') /* > */ /* FIXME */>();\n}";
    let file = measure_source("a.ts", code).unwrap();
    assert_eq!(file.functions[0].calls, 2);
    assert_eq!(file.todo_comments, 2);
    assert_eq!(file.imports, ["./schema".into(), "./db".into()].into());
}

#[test]
fn comments_after_an_imported_type_keep_the_awaited_call() {
    let code = "async function f(x) {\n\
        return await load<import('./schema').Row/* TODO */ // FIXME\n>(x)\n}";
    let file = measure_source("a.tsx", code).unwrap();
    assert_eq!(file.syntax_adaptations, ["typescript_import_type"]);
    assert_eq!(file.imports, ["./schema".into()].into());
    assert_eq!(file.functions[0].calls, 1);
    assert_eq!(file.todo_comments, 2);
}

#[test]
fn keeps_runtime_comparisons_beside_an_awaited_type_query() {
    let code = "async function f(x) {\n\
        const a = await x < import('a').T > (1)\n\
        const b = await x<typeof import('b')>(1)\n\
        return { a, b }\n}";
    let Parsed { ast, labels, .. } = parse("a.ts", code, LANG::Typescript).unwrap();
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
    let Parsed { ast, .. } = parse("a.tsx", code, LANG::Tsx).unwrap();
    assert_eq!(ast.source(), code.as_bytes());
}

#[test]
fn restores_null_bytes_in_text() {
    let code = "/* a\0b */ function f(x) { return /[\0]/.test(`${x}\0`); }";
    let Parsed { ast, labels, .. } = parse("a.js", code, LANG::Javascript).unwrap();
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

#[test]
fn restores_go_calls_and_keeps_allocations_of_types() {
    let code = "package p\r\nfunc (a *A) pick[T any](x T) {\r\n\
        _ = new([]int)\r\n_ = new(f(1))\r\n}";
    let Parsed { ast, labels, .. } = parse("a.go", code, LANG::Go).unwrap();
    assert!(labels.contains(&"go_method_type_parameters"));
    assert!(labels.contains(&"go_new_expression"));
    assert_eq!(ast.source(), code.as_bytes());
    let root = ast.as_tree_sitter().root_node();
    let pos = code.find("[]int").unwrap();
    assert_eq!(
        root.descendant_for_byte_range(pos, pos + 5).unwrap().kind(),
        "slice_type"
    );
    let file = measure_source("a.go", code).unwrap();
    assert_eq!(file.functions[0].calls, 3);
}

#[test]
fn keeps_rust_comparisons_and_restores_each_attribute() {
    let code = "fn f(#[first] #[second] x: i32) {\n\
        let S { #[cfg(test)] b, .. } = c;\n\
        if x < -1 { C::<i8, -2>::n(); }\n}";
    let Parsed { ast, labels, .. } = parse("a.rs", code, LANG::Rust).unwrap();
    assert!(labels.contains(&"rust_parameter_attributes"));
    assert!(labels.contains(&"rust_pattern_attributes"));
    assert!(labels.contains(&"rust_negative_const_argument"));
    assert_eq!(ast.source(), code.as_bytes());
    let root = ast.as_tree_sitter().root_node();
    let pos = code.find("-1").unwrap();
    assert_eq!(
        root.descendant_for_byte_range(pos, pos + 2).unwrap().kind(),
        "unary_expression"
    );
}

#[test]
fn distinguishes_type_namespace_exports_from_star_exports() {
    let code = "export type * from 'a'; export type * as B from 'b';";
    let Parsed { ast, labels, .. } = parse("a.ts", code, LANG::Typescript).unwrap();
    assert!(labels.contains(&"typescript_type_export"));
    assert!(labels.contains(&"typescript_type_namespace_export"));
    assert_eq!(ast.source(), code.as_bytes());
}

#[test]
fn exported_imports_keep_the_export_and_the_original_source() {
    let code = "export /* TODO */ import Db = require(/* source */ './db');\n\
        function f() { return load<typeof import('./types')>(); }";
    for name in ["a.ts", "a.tsx"] {
        let file = measure_source(name, code).unwrap();
        assert!(file.exports);
        assert_eq!(file.imports, ["./db".into(), "./types".into()].into());
        assert_eq!(file.todo_comments, 1);
        assert_eq!(file.functions[0].calls, 1);
    }
    let plain = "export import X = require('./x');\nconst result = a\n  < b;";
    let Parsed { ast, labels, .. } = parse("a.ts", plain, LANG::Typescript).unwrap();
    assert_eq!(labels, ["typescript_export_import"]);
    assert_eq!(ast.source(), plain.as_bytes());
}

#[test]
fn a_line_break_before_the_arguments_does_not_end_an_exported_require() {
    let code = "export import Db = require // TODO\n('./db');\n\
        export import Alias = Space.require\n('./other');\n\
        export import Local = require;\n('./local');";
    for name in ["a.ts", "a.tsx"] {
        let file = measure_source(name, code).unwrap();
        assert_eq!(file.imports, ["./db".into()].into());
        assert_eq!(file.todo_comments, 1);
        assert!(file.exports);
    }
}

#[test]
fn exported_imports_require_a_complete_static_assignment() {
    for code in [
        "export import X = other('./x');",
        "export import X = require\n(path);",
        "export import X = require\n('./x', './y');",
        "export import X = require('./x') with { type: 'json' };",
        "export import X = require('./x').member;",
        "export import X = require('./x'); export import Y = require(path);",
    ] {
        assert!(measure_source("a.ts", code).is_err(), "{code}");
    }
}

#[test]
fn rejects_edits_that_would_hide_invalid_syntax() {
    for (name, code) in [
        ("a.go", "package p\nfunc (a *A) f[T + U](x T) {}"),
        ("a.go", "package p\nfunc (a *A) f[T any][K any](x T) {}"),
        ("a.go", "package p\nfunc (a *A) f[T any]\n(x T) {}"),
        ("a.go", "package p\nfunc (a *A) f\n[T any](x T) {}"),
        ("a.go", "package p\nfunc f() { _ = new(1, 2) }"),
        ("a.go", "package p\nfunc f() { _ = new(xs...) }"),
        ("a.rs", "fn f() { let S { #[cfg(test)] } = c; }"),
        ("a.rs", "fn f(#[a] #[b + c] x: i32) {}"),
        ("a.rs", "fn f(#[a] #[b] x) {}"),
        ("a.rs", "fn f(x: C<i8, -T>) {}"),
        ("a.ts", "export type * as A from;"),
    ] {
        assert!(measure_source(name, code).is_err(), "{code}");
    }
}
