//! Purpose: Test the opt-in rules on Python, Go and Rust.
//! Invariants: Each language flags only its own equivalent. A rule without one is unavailable, not clean.
//! Verify: cargo test --locked --test rules_languages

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

fn silent(name: &str, rule: &str, cases: &[&str]) {
    for code in cases {
        assert_eq!(found(name, code, rule), [], "{code}");
    }
}

#[test]
fn cr031_python_flags_a_broad_handler_that_does_nothing() {
    for handler in [
        "except:\n        pass",
        "except Exception:\n        pass",
        "except BaseException as error:\n        ...",
    ] {
        let code = format!("def save():\n    try:\n        write()\n    {handler}\n");
        assert_eq!(
            found("a.py", &code, "swallowed_error"),
            at("save", 4),
            "{handler}"
        );
    }
    silent(
        "a.py",
        "swallowed_error",
        &[
            "def save():\n    try:\n        write()\n    except KeyError:\n        pass\n",
            "def save():\n    try:\n        write()\n    except (KeyError, OSError):\n        pass\n",
            "def save():\n    try:\n        write()\n    except Exception:\n        # The cache is optional.\n        pass\n",
            "def save():\n    try:\n        write()\n    except Exception:\n        pass  # The cache is optional.\n",
            "def save():\n    try:\n        write()\n    except Exception:\n        raise\n",
            "def save():\n    try:\n        write()\n    except Exception:\n        return None\n",
            "def save():\n    try:\n        write()\n    except Exception as error:\n        log(error)\n",
        ],
    );
}

#[test]
fn cr031_go_flags_an_empty_error_branch() {
    for (code, line) in [
        (
            "package a\nfunc save() {\n\terr := write()\n\tif err != nil {\n\t}\n}\n",
            4,
        ),
        (
            "package a\nfunc save() {\n\tif err := write(); err != nil {\n\t}\n}\n",
            3,
        ),
        (
            "package a\nfunc save() {\n\twriteErr := write()\n\tif writeErr != nil {\n\t}\n}\n",
            4,
        ),
    ] {
        assert_eq!(
            found("a.go", code, "swallowed_error"),
            at("save", line),
            "{code}"
        );
    }
    silent(
        "a.go",
        "swallowed_error",
        &[
            "package a\nfunc save() {\n\tif err := write(); err != nil {\n\t\t// The cache is optional.\n\t}\n}\n",
            "package a\nfunc save() error {\n\tif err := write(); err != nil {\n\t\treturn err\n\t}\n\treturn nil\n}\n",
            "package a\nfunc save(user *int) {\n\tif user != nil {\n\t}\n}\n",
            "package a\nfunc save() {\n\tif err := write(); err == nil {\n\t}\n}\n",
            "package a\nfunc save() {\n\t_ = write()\n}\n",
        ],
    );
}

#[test]
fn cr031_rust_flags_an_empty_arm_for_any_error() {
    for (body, line) in [
        ("if let Err(_) = write() {}", 2),
        ("if let Err(error) = write() {}", 2),
        (
            "match write() {\n        Ok(n) => show(n),\n        Err(_) => {}\n    }",
            4,
        ),
        (
            "match write() {\n        Ok(n) => show(n),\n        Err(_) => (),\n    }",
            4,
        ),
    ] {
        let code = format!("fn save() {{\n    {body}\n}}\n");
        assert_eq!(
            found("a.rs", &code, "swallowed_error"),
            at("save", line),
            "{body}"
        );
    }
    silent(
        "a.rs",
        "swallowed_error",
        &[
            "fn save() {\n    if let Err(_) = write() {\n        // The cache is optional.\n    }\n}\n",
            "fn save() {\n    if let Err(error) = write() {\n        log(error);\n    }\n}\n",
            "fn save() {\n    match write() {\n        Ok(n) => show(n),\n        Err(Kind::Missing) => {}\n        Err(error) => log(error),\n    }\n}\n",
            "fn save() {\n    let _ = write();\n}\n",
            "fn save() {\n    if let Some(_) = write() {}\n}\n",
        ],
    );
}

#[test]
fn cr031_python_stubs_need_a_marker_or_an_error_outside_a_class() {
    for body in [
        "raise NotImplementedError",
        "raise NotImplementedError(\"refunds\")",
        "raise Exception(\"Not implemented\")",
        "\"\"\"Charge the card.\"\"\"\n    raise NotImplementedError",
        "pass  # TODO charge the card",
        "# TODO charge the card\n    pass",
        "...  # FIXME",
    ] {
        let code = format!("def pay(card):\n    {body}\n");
        assert_eq!(found("a.py", &code, "stub"), at("pay", 1), "{body}");
    }
    silent(
        "a.py",
        "stub",
        &[
            "def pay(card):\n    pass\n",
            "def pay(card):\n    ...\n",
            "def pay(card):\n    # TODO retry\n    return charge(card)\n",
            "def pay(card):\n    return \"TODO\"\n",
            "def pay(card):\n    raise ValueError(card)\n",
            "class Gateway:\n    def pay(self, card):\n        raise NotImplementedError\n",
            "class Gateway(ABC):\n    @abstractmethod\n    def pay(self, card):\n        pass  # TODO document\n",
            "def pay(card):\n    check(card)\n    raise NotImplementedError\n",
        ],
    );
}

#[test]
fn cr031_go_and_rust_stubs_panic_with_a_placeholder() {
    for body in [
        "panic(\"not implemented\")",
        "panic(\"TODO: refunds\")",
        "// TODO charge the card",
    ] {
        let code = format!("package a\nfunc Pay(card string) {{\n\t{body}\n}}\n");
        assert_eq!(found("a.go", &code, "stub"), at("Pay", 2), "{body}");
    }
    silent(
        "a.go",
        "stub",
        &[
            "package a\nfunc Pay(card string) {\n}\n",
            "package a\nfunc Pay(err error) {\n\tpanic(err)\n}\n",
            "package a\nfunc Pay(card string) {\n\tpanic(\"empty card\")\n}\n",
            "package a\ntype Gateway interface {\n\t// TODO document\n\tPay(card string)\n}\n\nfunc Tax() int {\n\treturn 1\n}\n",
            "package a\nfunc Pay(card string) {\n\t// TODO retry\n\tcharge(card)\n}\n",
        ],
    );
    for body in [
        "todo!()",
        "unimplemented!();",
        "unimplemented!(\"refunds\")",
        "panic!(\"not implemented\");",
        "// TODO charge the card",
    ] {
        let code = format!("fn pay(card: &str) {{\n    {body}\n}}\n");
        assert_eq!(found("a.rs", &code, "stub"), at("pay", 1), "{body}");
    }
    silent(
        "a.rs",
        "stub",
        &[
            "fn pay(card: &str) {}\n",
            "fn pay(card: &str) {\n    unreachable!()\n}\n",
            "fn pay(card: &str) {\n    panic!(\"empty card\")\n}\n",
            "fn pay(card: &str) {\n    check(card);\n    todo!()\n}\n",
            "trait Gateway {\n    fn pay(&self) {\n        unimplemented!()\n    }\n}\n",
            "fn pay(card: &str) -> &str {\n    \"todo!()\"\n}\n",
        ],
    );
}

#[test]
fn cr031_python_forwarders_need_a_private_name() {
    let rule = "redundant_wrapper";
    let user = "\n\ndef bill(items):\n    return _total(items) + 1\n";
    let code = format!("def _total(items):\n    return sum_all(items){user}");
    assert_eq!(found("a.py", &code, rule), at("_total", 1));
    let nested = "def bill(items):\n    def total(rows):\n        return sum_all(rows)\n    return total(items) + 1\n";
    assert_eq!(found("a.py", nested, rule), at("total", 2));
    for definition in [
        "@cache\ndef _total(items):\n    return sum_all(items)",
        "async def _total(items):\n    return sum_all(items)",
        "def _total(items, tax=1):\n    return sum_all(items, tax)",
        "def _total(items):\n    return sum_all(items, start=0)",
        "def _total(items):\n    return prices.sum(items)",
        "def _total(items):\n    if not items:\n        raise ValueError\n    return sum_all(items)",
        "def _total(items):\n    \"\"\"Hide the vendor name.\"\"\"\n    return sum_all(items)",
    ] {
        assert_eq!(
            found("a.py", &format!("{definition}{user}"), rule),
            [],
            "{definition}"
        );
    }
    silent(
        "a.py",
        rule,
        &[
            "def total(items):\n    return sum_all(items)\n\n\ndef bill(items):\n    return total(items) + 1\n",
            "def _total(items):\n    return sum_all(items)\n\n\ndef bill(items):\n    return _total(items) + _total([])\n",
            "def _total(items):\n    return sum_all(items)\n\n\ndef bill(items):\n    return map(_total, items)\n",
            "class Bill:\n    def _total(self, items):\n        return sum_all(self, items)\n\n    def pay(self, items):\n        return self._total(items)\n",
        ],
    );
}

#[test]
fn cr031_a_rule_without_an_equivalent_is_unavailable() {
    let config = "[rules]\nswallowed_error = \"warn\"\nstub = \"warn\"\nunsafe_cast = \"warn\"\nredundant_wrapper = \"warn\"\n";
    let all = [
        "swallowed_error",
        "stub",
        "unsafe_cast",
        "redundant_wrapper",
    ];
    for (name, code, language, missing) in [
        (
            "a.js",
            "function f(a) { return a }\n",
            "javascript",
            &all[2..3],
        ),
        ("a.py", "def f(a):\n    return a\n", "python", &all[2..3]),
        (
            "a.go",
            "package a\nfunc F(a int) int { return a }\n",
            "go",
            &all[2..],
        ),
        ("a.rs", "fn f(a: u8) -> u8 { a }\n", "rust", &all[2..]),
        (
            "A.java",
            "class A { int f(int a) { return a; } }\n",
            "java",
            &all[..],
        ),
    ] {
        let (_, report) = scan(name, code, config);
        let expected: Vec<Value> = missing
            .iter()
            .map(|rule| json!({"rule": rule, "language": language}))
            .collect();
        assert_eq!(report["rules_unavailable"], json!(expected), "{name}");
        assert_eq!(report["diagnostics"], json!([]), "{name}");
    }
}
