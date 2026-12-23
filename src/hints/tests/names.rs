//! Purpose: Check which declarations and loop targets cross an extraction boundary.
//! Invariants: Each fixture has one eligible block in the caller.
//! Verify: cargo test --locked --lib hints::tests::names

use super::nested_extract;

#[test]
fn updating_an_underscore_parameter_can_require_both_input_and_output() {
    let python = "def f(_):
    if ready():
        if valid():
            if open():
                _ += 1
    return _
";
    let javascript = "function f(_) {
    if (ready()) {
        if (valid()) {
            if (open()) { _ += 1; }
        }
    }
    return _;
}";
    for (path, code) in [
        ("f.py", python),
        ("f.js", javascript),
        ("f.ts", javascript),
        ("f.tsx", javascript),
    ] {
        let block = nested_extract(path, code);
        assert_eq!(block.inputs, ["_".to_owned()].into(), "{path}");
        assert_eq!(block.outputs, ["_".to_owned()].into(), "{path}");
    }
}

#[test]
fn discards_do_not_reuse_an_unnamed_parameter() {
    let go = "package p
func f(_ int) {
    if ready() {
        if valid() {
            if open() { _ = read() }
        }
    }
}";
    let rust = "fn f(_: i32) {
    if ready() {
        if valid() {
            if open() { _ = read(); }
        }
    }
}";
    for (path, code) in [("f.go", go), ("f.rs", rust)] {
        let block = nested_extract(path, code);
        assert!(block.inputs.is_empty(), "{path}");
        assert!(block.outputs.is_empty(), "{path}");
    }
}

#[test]
fn imports_bind_only_the_names_available_to_the_caller() {
    let code = "def f():
    import os.path, json as codec
    from .tools import read, write as save
    if ready():
        if valid():
            if open():
                run(os, path, json, codec, tools, read, write, save)
";
    let block = nested_extract("f.py", code);
    assert_eq!(
        block.inputs,
        ["os", "codec", "read", "save"].map(String::from).into()
    );
}

#[test]
fn module_paths_are_not_reads_and_imports_can_be_outputs() {
    let code = "def f(tools, read):
    if ready():
        if valid():
            if open():
                from tools import read as load
    return load
";
    let block = nested_extract("f.py", code);
    assert!(block.inputs.is_empty());
    assert_eq!(block.outputs, ["load".to_owned()].into());
}

#[test]
fn class_members_stay_in_the_class() {
    let code = "def f():
    class Reader:
        import json
        def read(self): pass
    if ready():
        if valid():
            if open():
                run(Reader, json, read)
";
    let block = nested_extract("f.py", code);
    assert_eq!(block.inputs, ["Reader".to_owned()].into());
}

#[test]
fn a_class_body_reads_the_current_value_but_a_method_can_read_it_later() {
    let code = "def f(items, key):
    class Snapshot:
        value = key
    if ready():
        for key in items:
            if key:
                run(key)
    return Snapshot
";
    let block = nested_extract("f.py", code);
    assert!(block.outputs.is_empty());
    let method = code.replace("value = key", "def value(self): return key");
    let block = nested_extract("f.py", &method);
    assert_eq!(block.outputs, ["key".to_owned()].into());
}

#[test]
fn a_python_loop_reuses_a_parameter_and_keeps_unpacked_names() {
    let code = "def f(items, key):
    if ready():
        for key, value in items:
            if key:
                run(value)
    return value
";
    let block = nested_extract("f.py", code);
    assert_eq!(block.inputs, ["items", "key"].map(String::from).into());
    assert_eq!(block.outputs, ["value".to_owned()].into());
}

#[test]
fn javascript_functions_are_visible_before_their_declaration() {
    let code = "function f() {
    if (ready()) {
        if (valid()) {
            if (open()) { run(g); }
        }
    }
    function g() { return 1; }
}";
    let block = nested_extract("f.js", code);
    assert_eq!(block.inputs, ["g".to_owned()].into());
}

#[test]
fn destructured_var_names_survive_the_loop_or_branch() {
    let pairs = "function f(pairs) {
    if (ready()) {
        for (var [k, v] of pairs) {
            if (k) { run(v); }
        }
    }
    return v;
}";
    let object = "function f(c, o) {
    if (ready()) {
        if (c) {
            var {a} = o;
            if (a) { run(a); }
        }
    }
    return a;
}";
    for (code, output) in [(pairs, "v"), (object, "a")] {
        let block = nested_extract("f.js", code);
        assert_eq!(block.outputs, [output.to_owned()].into());
        for kind in ["let", "const"] {
            let block = nested_extract("f.js", &code.replace("var", kind));
            assert!(block.outputs.is_empty(), "{kind} {output}");
        }
    }
}

#[test]
fn a_var_loop_updates_the_binding_seen_by_an_earlier_closure() {
    for header in [
        "var x in items",
        "var x of items",
        "var x = 0; x < items.length; x++",
    ] {
        let code = format!(
            "function f(items, x) {{
    const read = () => x;
    if (ready()) {{
        for ({header}) {{
            if (x) {{ run(x); }}
        }}
    }}
    return read();
}}"
        );
        let block = nested_extract("f.js", &code);
        assert_eq!(block.inputs, ["items", "x"].map(String::from).into());
        assert_eq!(block.outputs, ["x".to_owned()].into());
    }
}

fn repeated_var(path: &str, header: &str, before: &str, body: &str) -> super::Extract {
    let code = format!(
        "function f(xs) {{
    var i = 5; log(i);
    for ({header}) {{
        {before}
        if (x) {{
            {body}
        }}
    }}
}}"
    );
    let block = nested_extract(path, &code);
    assert_eq!(block.line, 5);
    block
}

#[test]
fn a_for_initializer_replaces_the_old_value_even_if_the_body_never_runs() {
    for path in ["f.js", "f.ts", "f.tsx"] {
        let block = repeated_var(
            path,
            "const x of xs",
            "",
            "for (var i = 0; i < x; i++) log(i); log(i);",
        );
        assert_eq!(block.inputs, ["x".to_owned()].into(), "{path}");
        assert!(block.outputs.is_empty(), "{path}");
    }
}

#[test]
fn a_read_can_see_the_previous_iteration_before_the_var_initializer() {
    for (before, body) in [
        ("log(i);", "if (ready()) { var i = x; log(i); }"),
        ("", "if (ready()) { var i = x; } log(i);"),
        ("", "if (ready()) { var i; log(i); }"),
        ("", "for (var i = i + 1; i < x; i++) log(i);"),
        (
            "",
            "if (ready()) { read(); var i = x; function read() { return i; } }",
        ),
    ] {
        let block = repeated_var("f.js", "const x of xs", before, body);
        assert_eq!(block.inputs, ["i", "x"].map(String::from).into(), "{body}");
        assert_eq!(block.outputs, ["i".to_owned()].into(), "{body}");
    }
}

#[test]
fn only_the_parts_of_the_loop_header_that_repeat_can_read_the_output() {
    for (header, carried) in [
        ("let x = i; x < xs.length; x++", false),
        ("const x of choose(i, xs)", false),
        ("let x = 0; x < i; x++", true),
        ("let x = 0; x < xs.length; x += i", true),
        ("const [x = i] of xs", true),
    ] {
        let block = repeated_var("f.js", header, "", "if (ready()) { var i = x; log(i); }");
        assert_eq!(block.inputs.contains("i"), carried, "{header}");
        assert_eq!(block.outputs.contains("i"), carried, "{header}");
    }
}

#[test]
fn only_an_initializer_that_runs_before_the_read_resets_a_var() {
    for (header, before, carried) in [
        ("var i = 0; more(); step()", "", true),
        ("const x of xs", "var i;", true),
        ("const x of xs", "var i = next(i);", true),
        ("const x of xs", "if (reset()) { var i = 0; }", true),
        ("const x of xs", "var i = 0;", false),
        ("var i of xs", "", false),
    ] {
        let code = format!(
            "function f(xs) {{
    for ({header}) {{
        {before}
        if (ready()) {{
            if (open()) {{ log(i); i = next(); }}
        }}
    }}
}}"
        );
        let block = nested_extract("f.tsx", &code);
        assert!(block.inputs.contains("i"), "{header} {before}");
        assert_eq!(block.outputs.contains("i"), carried, "{header} {before}");
    }
}

#[test]
fn a_skipped_var_initializer_preserves_the_result_of_an_earlier_pass() {
    let code = "function f(xs) {
    for (const x of xs) {
        if (ready()) {
            if (open()) { var i = x; }
        }
    }
    return i;
}";
    let block = nested_extract("f.js", code);
    assert_eq!(block.inputs, ["i", "x"].map(String::from).into());
    assert_eq!(block.outputs, ["i".to_owned()].into());
}
