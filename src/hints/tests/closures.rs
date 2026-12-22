//! Purpose: Check which names cross the boundary of a block containing closures.
//! Invariants: Only the middle conditional qualifies for extraction.
//! Verify: cargo test --locked --lib hints::tests::closures

use super::{Extract, nested_extract};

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
fn defaults_read_outer_names_before_parameters_hide_them() {
    let block = javascript("", "run(({scale = total}) => scale);", "");
    assert_eq!(block.inputs, ["total".to_owned()].into());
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
