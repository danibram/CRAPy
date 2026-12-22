//! Purpose: Check which names cross the boundary of a block containing closures.
//! Invariants: Only the middle conditional qualifies for extraction.
//! Verify: cargo test --locked --lib hints::tests::closures

use super::{Extract, nested_extract};

#[test]
fn a_closure_cannot_receive_a_later_lexical_binding() {
    let policy = crate::Policy {
        cognitive: 5,
        ..crate::Policy::default()
    };
    for declaration in ["let late = 1;", "const { late } = obj;", "class late {}"] {
        let code = format!(
            "function f() {{
    if (ready()) {{
        if (valid()) {{
            if (open()) {{ run(() => late); }}
        }}
    }}
    {declaration}
}}"
        );
        for path in ["f.js", "f.ts", "f.tsx"] {
            let hint = super::hints(path, &code, &policy).remove(0);
            assert!(hint.extract.is_none(), "{path} {declaration}");
            assert!(!hint.hotspots.is_empty());
        }
    }
}

#[test]
fn a_shadowed_or_unrelated_later_name_does_not_prevent_extraction() {
    let block = javascript(
        "",
        "run(late => late); run(() => obj.late); run(() => { let late = 1; return late; });
         run(class late { read() { return late; } });",
        "class late {}",
    );
    assert!(block.inputs.is_empty());
}

#[test]
fn switch_cases_share_later_declarations_unless_braces_limit_the_scope() {
    let code = "function f(x) {
    switch (x) {
        case 1:
            if (ready()) {
                if (open()) { run(() => late); }
            }
            break;
        default:
            const late = 1;
    }
}";
    let policy = crate::Policy {
        cognitive: 5,
        ..crate::Policy::default()
    };
    let hint = super::hints("f.js", code, &policy).remove(0);
    assert!(hint.extract.is_none());
    let sibling = code.replace("const late = 1;", "{ const late = 1; }");
    let block = nested_extract("f.js", &sibling);
    assert!(block.inputs.is_empty());
}

fn javascript(before: &str, body: &str, after: &str) -> Extract {
    let code = format!(
        "function f(scale, total) {{
    {before}
    if (ready()) {{
        if (valid()) {{
            if (open()) {{ {body} }}
        }}
    }}
    {after}
}}"
    );
    nested_extract("f.js", &code)
}

#[test]
fn shadowing_ends_at_the_closure_boundary() {
    let block = javascript(
        "",
        "run((scale) => () => scale);
        run(function total() { return () => this.rate + total(); });
        run(() => { const read = () => scale; let scale = 1; return read; });",
        "",
    );
    assert!(block.inputs.is_empty());
    let sibling = javascript("", "run(scale => scale); run(() => () => scale);", "");
    assert_eq!(sibling.inputs, ["scale".to_owned()].into());
}

#[test]
fn only_a_read_outside_the_block_can_observe_the_write() {
    let update = "run(() => { total++; });";
    for before in ["", "run(total);", "run(total => total);"] {
        let block = javascript(before, update, "");
        assert_eq!(block.inputs, ["total".to_owned()].into());
        assert!(block.outputs.is_empty(), "{before}");
    }
    let block = javascript("const read = () => total;", update, "return read();");
    assert_eq!(block.outputs, ["total".to_owned()].into());
}

#[test]
fn only_the_instance_field_value_reads_the_updated_binding() {
    let code = "function f(scale, total) {
    class View {
        [scale] = total;
        static value = scale;
        static { log(scale); }
    }
    if (ready()) {
        if (valid()) {
            if (open()) { scale++; total++; }
        }
    }
    return new View();
}";
    for path in ["f.js", "f.ts", "f.tsx"] {
        let block = nested_extract(path, code);
        assert_eq!(block.outputs, ["total".to_owned()].into(), "{path}");
    }
}

#[test]
fn static_elements_keep_the_timing_of_the_enclosing_code() {
    for before in [
        "const make = () => class { static { log(total); } };",
        "class View { static { save(() => total); } }",
        "class View { static read = () => total; }",
    ] {
        let block = javascript(before, "total++;", "");
        assert_eq!(block.outputs, ["total".to_owned()].into(), "{before}");
    }
}

#[test]
fn class_initializers_keep_their_own_this_and_static_block_locals() {
    let block = javascript(
        "",
        "class View {
            [scale] = this.value;
            static value = this;
            static { log(total, this); var total = 1; }
        }",
        "",
    );
    assert_eq!(block.inputs, ["scale".to_owned()].into());
}

#[test]
fn defaults_read_outer_names_before_parameters_hide_them() {
    let python = nested_extract(
        "f.py",
        "def f(scale):
    if ready():
        if valid():
            if open():
                run(lambda scale=scale: scale)
",
    );
    assert_eq!(python.inputs, ["scale".to_owned()].into());
}

#[test]
fn python_assignments_stay_local_unless_declared_nonlocal() {
    let code = "def f(total, scale):
    if ready():
        if valid():
            if open():
                def update():
                    nonlocal total
                    scale = 1
                    total = scale
                update()
    return total
";
    let block = nested_extract("f.py", code);
    assert_eq!(block.inputs, ["total".to_owned()].into());
    assert_eq!(block.outputs, ["total".to_owned()].into());
}

#[test]
fn a_rust_initializer_can_capture_the_name_it_shadows() {
    let block = nested_extract(
        "f.rs",
        "fn f(scale: i32) {
    if ready() {
        if valid() {
            if open() {
                run(|| { let scale = scale + 1; scale });
            }
        }
    }
}",
    );
    assert_eq!(block.inputs, ["scale".to_owned()].into());
}

#[test]
fn python_loop_targets_and_nonlocal_expressions_have_distinct_owners() {
    let code = "def f(total, scale, items):
    if ready():
        if valid():
            if open():
                def update():
                    nonlocal total
                    for scale in items: log(scale)
                    return (total := scale)
                update()
    return total
";
    let block = nested_extract("f.py", code);
    assert_eq!(
        block.inputs,
        ["items".to_owned(), "total".to_owned()].into()
    );
    assert_eq!(block.outputs, ["total".to_owned()].into());
}

fn python_nonlocal_loop(body: &str) -> Extract {
    let code = format!(
        "def f(total, items):
    if ready():
        if valid():
            if open():
                def update():
                    nonlocal total
                    {body}
                update()
    return total
"
    );
    nested_extract("f.py", &code)
}

#[test]
fn python_for_rebinds_a_nonlocal_target() {
    let block = python_nonlocal_loop("for total in items: log(total)");
    assert_eq!(
        block.inputs,
        ["items".to_owned(), "total".to_owned()].into()
    );
    assert_eq!(block.outputs, ["total".to_owned()].into());
}

#[test]
fn python_comprehension_shadows_the_required_nonlocal_binding() {
    let block = python_nonlocal_loop("log([total for total in items])");
    assert_eq!(
        block.inputs,
        ["items".to_owned(), "total".to_owned()].into()
    );
    assert!(block.outputs.is_empty());
}

#[test]
fn a_comprehension_reads_the_iterable_before_binding_its_target() {
    let policy = crate::Policy {
        cognitive: 7,
        ..crate::Policy::default()
    };
    for items in ["items", "scale"] {
        let code = format!(
            "def f(scale, items):
    if ready():
        if valid():
            if open():
                run(lambda: [scale for scale in {items}])
"
        );
        let block = super::hints("f.py", &code, &policy)
            .remove(0)
            .extract
            .unwrap();
        assert_eq!(block.inputs, [items.to_owned()].into());
    }
}

#[test]
fn typescript_defaults_capture_outer_names_but_body_locals_start_later() {
    let code = "function f(total: number, scale: number) {
    function show(value: number = total) { const total = 0; return value; }
    if (ready()) {
        if (valid()) {
            if (open()) {
                run((value: number = scale, scale: number) => value);
                total++;
            }
        }
    }
    return show();
}";
    for path in ["f.ts", "f.tsx"] {
        let block = nested_extract(path, code);
        assert_eq!(block.inputs, ["total".to_owned()].into(), "{path}");
        assert_eq!(block.outputs, ["total".to_owned()].into(), "{path}");
    }
}

#[test]
fn javascript_parameter_patterns_hide_outer_names_throughout_the_list() {
    let outer = javascript("", "run(({scale = total}) => scale);", "");
    assert_eq!(outer.inputs, ["total".to_owned()].into());
    let block = javascript(
        "",
        "run(({scale}, y = scale) => y);
         run(([x = total], total) => x);",
        "",
    );
    assert!(block.inputs.is_empty());
}

#[test]
fn nested_python_defaults_run_when_the_outer_lambda_is_defined() {
    let code = "def f(total):
    show = lambda read=(lambda value=total: value): read()
    if ready():
        if valid():
            if open():
                total += 1
    return show()
";
    let block = nested_extract("f.py", code);
    assert!(block.outputs.is_empty());
    let deferred = code.replace("lambda value=total: value", "lambda: total");
    let block = nested_extract("f.py", &deferred);
    assert_eq!(block.outputs, ["total".to_owned()].into());
}

#[test]
fn python_method_defaults_and_body_look_up_names_in_different_scopes() {
    let code = "def f(scale, total):
    if ready():
        if valid():
            if open():
                class View:
                    scale = 2
                    total = 3
                    first = scale
                    def read(self, value=scale): return value + total
                    last = scale
                run(View)
";
    let block = nested_extract("f.py", code);
    assert_eq!(block.inputs, ["total".to_owned()].into());
}

#[test]
fn python_nonlocal_writes_skip_the_class_namespace() {
    let code = "def f(total):
    if ready():
        if valid():
            if open():
                class View:
                    total = 1
                    def update(self):
                        nonlocal total
                        total = 2
                View().update()
    return total
";
    let block = nested_extract("f.py", code);
    assert_eq!(block.inputs, ["total".to_owned()].into());
    assert_eq!(block.outputs, ["total".to_owned()].into());
}
