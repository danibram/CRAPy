//! Purpose: Check which writes can reach a closure after extraction.
//! Invariants: Each fixture exceeds the caller's cognitive limit.
//! Verify: cargo test --locked --lib hints::tests::captures

use super::{Extract, hints};
use crate::Policy;

fn proposal(path: &str, code: &str) -> Option<Extract> {
    let policy = Policy {
        cognitive: 5,
        ..Policy::default()
    };
    hints(path, code, &policy).remove(0).extract
}

#[test]
fn only_the_capture_before_the_write_rules_out_a_candidate() {
    let code = "function f(late) {
    if (ready()) {
        if (open()) { save(() => late); }
    }
    late++;
    if (ready()) {
        if (open()) { save(() => late); }
    }
}";
    let block = proposal("f.js", code).unwrap();
    assert_eq!(block.line, 6);
    assert_eq!(block.inputs, ["late".to_owned()].into());
}

#[test]
fn only_repeated_writes_to_a_shared_loop_binding_can_reach_the_closure() {
    for (header, eligible) in [
        ("var late of xs", false),
        ("let late of xs", true),
        ("var late = 0; ready(); late++", false),
        ("let late = 0; ready(); late++", true),
        ("var late = 0; ready(); step()", true),
    ] {
        let code = format!(
            "function f(xs) {{
    for ({header}) {{
        if (ready()) {{
            if (open()) {{ save(() => late); }}
        }}
    }}
}}"
        );
        assert_eq!(proposal("f.js", &code).is_some(), eligible, "{header}");
    }
}

#[test]
fn an_earlier_write_matters_only_when_the_caller_can_repeat_it() {
    let code = "function f(late) {
    while (more()) {
        late++;
        if (ready()) {
            if (open()) { save(() => late); }
        }
    }
}";
    assert!(proposal("f.js", code).is_none());
    let once = code.replace("while", "if");
    assert!(proposal("f.js", &once).is_some());
}

#[test]
fn a_bare_var_redeclaration_keeps_the_captured_value() {
    let code = "function f(late) {
    save(() => late);
    if (ready()) {
        if (valid()) {
            if (open()) { save((x = late) => x); }
        }
    }
    var late;
}";
    assert!(proposal("f.ts", code).is_some());
    let changed = code.replace("var late;", "var late = 1;");
    assert!(proposal("f.ts", &changed).is_none());
}

#[test]
fn python_loop_targets_change_but_defaults_keep_their_value() {
    let code = "def f(xs):
    for late in xs:
        if ready():
            if open():
                save(lambda: late)
";
    assert!(proposal("f.py", code).is_none());
    let fixed = code.replace("lambda: late", "lambda x=late: x");
    let block = proposal("f.py", &fixed).unwrap();
    assert_eq!(block.inputs, ["late".to_owned()].into());
}

#[test]
fn only_a_nonlocal_write_in_an_earlier_function_changes_the_capture() {
    let code = "def f(late):
    def update():
        nonlocal late
        late = 3
    if ready():
        if valid():
            if open():
                save(lambda: late)
    update()
";
    assert!(proposal("f.py", code).is_none());
    let local = code.replace("nonlocal late", "pass");
    assert!(proposal("f.py", &local).is_some());
    let immediate = code
        .replace("def update():", "class Update:")
        .replace("update()", "pass");
    assert!(proposal("f.py", &immediate).is_some());
}
