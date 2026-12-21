//! Purpose: Test that TypeScript variance annotations do not make a file unreadable.
//! Invariants: Only `in` and `out` before a type parameter of a class, interface or type alias are adapted, and
//!   names, lines and text still come from the original file.
//! Verify: cargo test --locked --test type_variance

use crapy::measure_source;

const LABEL: &str = "typescript_variance";

#[test]
fn cr063_variance_annotations_parse() {
    for (name, head) in [
        ("a.ts", "export interface A<out T> { x: T }"),
        ("a.ts", "interface A<in T> { x: T }"),
        ("a.ts", "type A<in out T> = { x: T }"),
        ("a.ts", "class A<out T> { x?: T }"),
        (
            "a.ts",
            "export abstract class A<K, out V extends string = never> extends B<V> { x?: V }",
        ),
        (
            "a.ts",
            "export interface A<\n  DB,\n  out O = undefined,\n  out B extends string = never,\n> extends C<O> {\n  x: B\n}",
        ),
        ("a.ts", "interface A<out\tT> { x: T }"),
        ("a.ts", "interface A<out out> { x: out }"),
        ("a.tsx", "interface A<out T> { x: T }"),
    ] {
        let code = format!("{head}\nexport function f(out: number) {{ return out; }}\n");
        let file = measure_source(name, &code).unwrap_or_else(|e| panic!("{head}: {e}"));
        assert_eq!(file.syntax_adaptations, [LABEL], "{head}");
        let f = &file.functions[0];
        assert_eq!(
            (f.name.as_str(), f.line),
            ("f", head.lines().count() + 1),
            "{head}"
        );
    }
}

#[test]
fn cr063_methods_of_an_annotated_class_keep_their_measures() {
    let body = "<T> {\n  get(a: T, b: T) {\n    if (a) { return a; }\n    return b;\n  }\n}\n";
    let plain = measure_source("a.ts", &format!("class A{body}")).unwrap();
    let code = format!("class A{}", body.replacen("<T>", "<out T>", 1));
    let annotated = measure_source("a.ts", &code).unwrap();
    let (a, b) = (&plain.functions[0], &annotated.functions[0]);
    assert_eq!((&a.name, a.line, a.end), (&b.name, b.line, b.end));
    assert_eq!(
        (a.cyclomatic, a.code_lines, a.parameters),
        (b.cyclomatic, b.code_lines, b.parameters)
    );
    assert_eq!(a.body_fingerprint(), b.body_fingerprint());
}

#[test]
fn cr063_variance_combines_with_the_other_adaptations() {
    let code = "export type * from './api';\ninterface A<out T> {\n  <X>(x: X): T\n  <Y>(y: Y): T\n}\nfunction f() { return 1; }\n";
    let file = measure_source("a.ts", code).unwrap();
    assert_eq!(file.syntax_adaptations.len(), 3);
    assert!(file.syntax_adaptations.contains(&LABEL));
}

#[test]
fn cr063_text_that_only_looks_like_variance_is_left_alone() {
    let code = "// <out T>\nconst s = '<out T, in U>';\ninterface A<out T> { x: T }\nfunction f() { for (const k in s) { return k; } }\n";
    let file = measure_source("a.ts", code).unwrap();
    assert_eq!(file.syntax_adaptations, [LABEL]);
    let clean = "type A<out> = { x: out };\nfunction f() { return '<out T>'; }\n";
    assert!(
        measure_source("a.ts", clean)
            .unwrap()
            .syntax_adaptations
            .is_empty()
    );
}

#[test]
fn cr063_misplaced_variance_and_other_errors_still_reject_the_file() {
    for code in [
        "function f<out T>(x: T) { return x; }\n",
        "class A { m<in T>(x: T) { return x; } }\n",
        "const f = <out T>(x: T) => x;\n",
        "let out T = 1;\nfunction f() { return 1; }\n",
        "interface A<out T> { x: T }\nfunction f() { let n = ; }\n",
        "interface A<out out T> { x: T }\nfunction f() { return 1; }\n",
        "interface A<out> { x: out }\nfunction f<out T>(x: T) { return x; }\n",
    ] {
        assert!(measure_source("a.ts", code).is_err(), "{code}");
    }
}
