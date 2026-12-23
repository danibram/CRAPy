//! Purpose: Check extraction boundaries, scope and the candidate budget.
//! Invariants: Fixtures use the same policy and source path for the original and both edits.
//! Verify: cargo test --locked --lib hints

mod captures;
mod closures;
mod names;

use super::{Extract, Hint};
use crate::{Policy, engine};

fn hints(path: &str, code: &str, policy: &Policy) -> Vec<Hint> {
    let source = engine::Source {
        path,
        policy: Some(policy),
    };
    engine::scan(&source, code).unwrap().hints
}

fn javascript(body: &str, policy: &Policy) -> Hint {
    let code = format!("function f(a, b) {{\n{body}\n}}\n");
    let mut result = hints("f.js", &code, policy);
    assert_eq!(result.len(), 1);
    result.remove(0)
}

#[test]
fn hints_follow_same_line_callbacks_after_edits_to_the_report() {
    let dir = tempfile::tempdir().unwrap();
    let callback = "(x) => { if (x) { return 1; } }";
    let code = format!("call({callback}, {callback});");
    std::fs::write(dir.path().join("a.js"), code).unwrap();
    let policy = Policy {
        hints: true,
        cognitive: 0,
        ..Policy::default()
    };
    let mut report = crate::analyze(dir.path(), policy.clone(), None).unwrap();
    let other = crate::analyze(dir.path(), policy, None).unwrap();
    let functions = &report.files[0].functions;
    let (first, second) = (&functions[0], &functions[1]);
    assert_eq!((&first.name, first.line), (&second.name, second.line));
    assert!(other.hint_for(first).is_none());

    report.hints.as_mut().unwrap().reverse();
    let hints = report.hints.as_ref().unwrap();
    assert!(std::ptr::eq(report.hint_for(first).unwrap(), &hints[1]));
    assert!(std::ptr::eq(report.hint_for(second).unwrap(), &hints[0]));
    report.hints.as_mut().unwrap().remove(0);
    assert!(report.hint_for(second).is_none());
    assert!(report.hint_for(first).is_some());
    report.hints.as_mut().unwrap().clear();
    assert!(report.hint_for(first).is_none());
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
fn a_later_declaration_rules_out_only_the_block_that_needs_it() {
    let policy = Policy {
        cognitive: 4,
        ..Policy::default()
    };
    let branch = "if (a) {
    if (b) { run(() => late); }
}";
    let body = format!("{branch}\nconst late = 1;\n{branch}");
    let block = javascript(&body, &policy).extract.unwrap();
    assert_eq!(block.line, 6);
    assert_eq!(block.inputs, ["a", "b", "late"].map(String::from).into());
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

#[test]
fn python_extracts_the_whole_elif_chain_and_excludes_the_docstring() {
    let flat = "    if a: go()\n".repeat(14);
    let branch = "        if a.z:\n            go(a)\n".repeat(4);
    let code = format!(
        "def f(a, b):\n    'doc'\n{flat}    if b.x:\n        go()\n    elif a.y:\n{branch}"
    );
    let hint = hints("f.py", &code, &Policy::default()).remove(0);
    let block = hint.extract.unwrap();
    assert_eq!((block.line, block.end), (17, 27));
    assert_eq!(
        block.remaining,
        super::Measures {
            cognitive: 14,
            code_lines: 15,
            nesting: 1
        }
    );
    assert_eq!(
        block.extracted,
        super::Measures {
            cognitive: 10,
            code_lines: 11,
            nesting: 2
        }
    );
}

#[test]
fn an_else_if_can_still_be_a_hotspot() {
    let flat = "  if (a) { go(); }\n".repeat(14);
    let branch = "    if (a.z) {\n      go(a);\n    }\n".repeat(4);
    let body = format!("{flat}  if (b.x) {{\n    go();\n  }} else if (a.y) {{\n{branch}  }}");
    for (path, head) in [
        ("f.js", "function f(a, b)"),
        ("f.c", "void f(int a, int b)"),
        ("f.cpp", "void f(int a, int b)"),
    ] {
        let code = format!("{head} {{\n{body}\n}}\n");
        let hint = hints(path, &code, &Policy::default()).remove(0);
        let spot = &hint.hotspots[0];
        assert_eq!((spot.line, spot.end, spot.cognitive), (18, 31, 8), "{path}");
        let block = hint.extract.unwrap();
        assert_eq!((block.line, block.end), (16, 31), "{path}");
    }
}

#[test]
fn nested_bundle_edits_match_measurements_in_the_whole_file() {
    fn bundle(body: &str) -> String {
        let padding = " ".repeat(20_000);
        format!(
            "load('café',{padding}[,,{padding}{{before,{padding}run: function (a) {{\n{body}}}, ...rest}}, 1,], last,);"
        )
    }

    fn measure(body: &str) -> super::Measures {
        let file = crate::measure_source("a.js", &bundle(body)).unwrap();
        super::Measures::from(&file.functions[0])
    }

    let step = "for (const x of a) {\n  if (x) {\n    if (x.y) { go(x); }\n  }\n}\n";
    let code = bundle(&step.repeat(4));
    let hint = hints("a.js", &code, &Policy::default()).remove(0);
    let block = hint.extract.unwrap();
    assert_eq!((block.line, block.end), (2, 6));
    assert_eq!(block.remaining, measure(&format!(";\n{}", step.repeat(3))));
    assert_eq!(block.extracted, measure(step));
}

#[test]
fn oversized_edit_sources_keep_the_hint_without_a_proposal() {
    let step = "if (a) {\n  if (b) { if (a) { go(); } }\n}\n".repeat(4);
    let padding = " ".repeat(100_000);
    for prefix in ["", "other();\n"] {
        let code = format!("{prefix}function f(a, b) {{\n{padding}{step}}}\n");
        let hint = hints("a.js", &code, &Policy::default()).remove(0);
        assert_eq!(hint.measures.cognitive, 24);
        assert!(hint.extract.is_none());
        assert!(hint.hotspots.is_empty());
    }
}

#[test]
fn rust_doc_comment_keeps_the_next_function_on_its_own_line() {
    let flat = "    if a { go(); }\n".repeat(16);
    let code = format!(
        "fn before() {{\n    go();\n}}\n    /// Café\nfn f(a: bool) {{
{flat}    if a {{
        if a {{
            if a {{ go(); }}
        }}
    }}
}}\n"
    );
    let hint = hints("f.rs", &code, &Policy::default()).remove(0);
    let block = hint.extract.unwrap();
    assert_eq!((hint.line, block.line, block.end), (5, 22, 26));
    assert_eq!(
        block.remaining,
        super::Measures {
            cognitive: 16,
            code_lines: 19,
            nesting: 1
        }
    );
    assert_eq!(
        block.extracted,
        super::Measures {
            cognitive: 6,
            code_lines: 7,
            nesting: 3
        }
    );
}

#[test]
fn a_parse_error_outside_the_edited_function_rejects_the_candidate() {
    let body = "if (a) { go(); }\n".repeat(21);
    let hint = javascript(&body, &Policy::default());
    let code = format!("function f(a, b) {{\n{body}\n}}\n");
    let start = big_code_analysis::tree_sitter::Point::new(0, 0);
    assert_eq!(
        engine::measure_edit(&hint, start, &code),
        Some(hint.measures)
    );
    assert_eq!(
        engine::measure_edit(&hint, start, &(code + "function broken(")),
        None
    );
}
