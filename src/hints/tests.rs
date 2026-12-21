//! Purpose: Check extraction boundaries, scope and the candidate budget.
//! Invariants: Fixtures use the same policy and source path for the original and both edits.
//! Verify: cargo test --locked --lib hints

use super::{Extract, Hint};
use crate::{Policy, engine};

fn hints(path: &str, code: &str, policy: &Policy) -> Vec<Hint> {
    let source = engine::Source {
        path,
        policy: Some(policy),
    };
    engine::scan(&source, code).unwrap().1
}

fn javascript(body: &str, policy: &Policy) -> Hint {
    let code = format!("function f(a, b) {{\n{body}\n}}\n");
    let mut result = hints("f.js", &code, policy);
    assert_eq!(result.len(), 1);
    result.remove(0)
}

fn review_nested(body: &str) -> Option<Extract> {
    let policy = Policy {
        nesting: 3,
        ..Policy::default()
    };
    javascript(body, &policy).extract
}

fn nested_extract(path: &str, code: &str) -> Extract {
    let policy = Policy {
        cognitive: 5,
        ..Policy::default()
    };
    hints(path, code, &policy).remove(0).extract.unwrap()
}

#[test]
fn python_inputs_include_aliases_and_named_expressions() {
    for header in [
        "try:\n        read(path)\n    except OSError as value:",
        "with open(path) as value:",
        "with pair(path) as (value, other):",
        "if (value := read(path)):",
    ] {
        let code = format!(
            "def f(path):
    {header}
        if ready():
            if value:
                if valid(value):
                    save(value)
"
        );
        let block = nested_extract("f.py", &code);
        assert_eq!(block.inputs, ["value".to_owned()].into(), "{header}");
    }
}

#[test]
fn python_exception_alias_expires_but_other_bindings_survive() {
    let code = "def f(path):
    with open(path) as stream:
        line = stream.readline()
    try:
        read(path)
    except OSError as error:
        log(error)
    if (value := parse(line)):
        if ready():
            error = validate(value)
            if error:
                log(stream.name, error)
";
    let block = nested_extract("f.py", code);
    assert_eq!(
        block.inputs,
        ["stream".to_owned(), "value".to_owned()].into()
    );
}

#[test]
fn rust_question_mark_can_return_from_the_function() {
    let code = "fn f(a: bool) -> Option<()> {
    if a {
        if ready() {
            if valid() { save()?; }
        }
    }
    Some(())
}";
    let block = nested_extract("f.rs", code);
    assert_eq!(block.line, 3);
    assert!(block.returns);
    for local in [
        "let _ = || { save()?; Some(()) };",
        "let _ = async { save()?; Some(()) };",
        "let _: Option<()> = try { save()?; };",
    ] {
        let nested = nested_extract("f.rs", &code.replace("save()?;", local));
        assert!(!nested.returns, "{local}");
    }
}

#[test]
fn carries_an_update_to_the_next_iteration() {
    let block = review_nested(
        "let count = 0;
for (const x of a) {
    use(count);
    if (b) {
        if (x.ok) {
            if (x.ready) { count = 1; }
        }
    }
}",
    )
    .unwrap();
    assert_eq!(block.line, 6);
    assert_eq!(block.outputs, ["count".to_owned()].into());
    assert_eq!(block.inputs, ["count".to_owned(), "x".to_owned()].into());
}

#[test]
fn ignores_a_sibling_loop_and_shadowed_names() {
    let block = review_nested(
        "let n = 0;
for (const x of b) { use(x); }
while (a) {
    if (b) {
        let n = 0;
        if (x) {
            if (b) { n++; }
        }
    }
}
use(n);",
    )
    .unwrap();
    assert_eq!(block.inputs, ["b".to_owned()].into());
    assert!(block.outputs.is_empty());
}

#[test]
fn labels_and_nested_returns_have_distinct_owners() {
    let body = "outer: while (a) {
    if (b) {
        while (a) {
            if (b) { break outer; }
            run(() => { return 1; });
        }
    }
}";
    assert!(review_nested(body).is_none());
    let local = review_nested(&body.replace("break outer;", "break;")).unwrap();
    assert!(!local.returns);
}

#[test]
fn counts_receivers_in_methods_and_keeps_source_lines() {
    for (path, ty) in [("A.java", "boolean"), ("A.cs", "bool")] {
        let code = format!(
            "class A {{
    int other() {{ return 1; }}
    int f({ty} a) {{
        if (a) {{
            if (a) {{
                if (a) {{ return this.other(); }}
            }}
        }}
        return 0;
    }}
}}"
        );
        let policy = Policy {
            cognitive: 5,
            ..Policy::default()
        };
        let block = hints(path, &code, &policy).remove(0).extract.unwrap();
        assert_eq!(
            block.inputs,
            ["a".to_owned(), "this".to_owned()].into(),
            "{path}"
        );
        assert_eq!((block.line, block.end), (5, 7));
    }
}

#[test]
fn only_the_first_twenty_equal_length_statements_are_measured() {
    let small = "if (a) {\n    go();\n}\n".repeat(20);
    let useful = "if (a) {\n    if (b) { if (a) { go(); } }\n}\n";
    let policy = Policy::default();
    assert!(
        javascript(&format!("{small}{useful}"), &policy)
            .extract
            .is_none()
    );
    assert!(
        javascript(&format!("{useful}{small}"), &policy)
            .extract
            .unwrap()
            .enough
    );
}

#[test]
fn line_warnings_and_unsupported_languages_have_no_hints() {
    let mut policy = Policy {
        code_lines: 1,
        ..Policy::default()
    };
    let code = "function f(a) {\n    if (a) { go(); }\n}\n";
    assert!(hints("f.js", code, &policy).is_empty());
    policy.code_lines_min_cognitive = 0;
    assert_eq!(hints("f.js", code, &policy).len(), 1);
    assert!(hints("f.rb", "def f(a)\n  go(a)\n  go(a)\nend\n", &policy).is_empty());
}
