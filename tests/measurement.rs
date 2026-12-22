//! Purpose: Test that nesting and code lines measure what a reader sees.
//! Invariants: An `else if` sits at the level of its `if`, and a docstring is documentation, in every language.
//! Verify: cargo test --locked --test measurement

use crapy::{Function, measure_source};

fn all(name: &str, code: &str) -> Vec<Function> {
    let report = measure_source(name, code).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(!report.functions.is_empty(), "{name}");
    report.functions
}

fn one(name: &str, code: &str) -> Function {
    let mut functions = all(name, code);
    assert_eq!(functions.len(), 1, "{name}");
    functions.remove(0)
}

const BRACES: &str =
    "{ if (a) { return 1; } else if (b) { while (a) { if (b) { return 2; } } } return 3; }";

#[test]
fn cr063_an_else_if_is_not_a_deeper_level() {
    let braces = |head: &str, tail: &str| format!("{head} {BRACES}{tail}");
    let cases = [
        ("a.js", braces("function f(a, b)", "")),
        ("a.ts", braces("function f(a: boolean, b: boolean)", "")),
        ("a.tsx", braces("function f(a: boolean, b: boolean)", "")),
        ("A.java", braces("class A { int f(boolean a, boolean b)", " }")),
        ("A.cs", braces("class A { int F(bool a, bool b)", " }")),
        ("a.c", braces("int f(int a, int b)", "")),
        ("a.cpp", braces("int f(int a, int b)", "")),
        ("a.m", braces("int f(int a, int b)", "")),
        ("a.groovy", braces("int f(boolean a, boolean b)", "")),
        (
            "a.kt",
            "fun f(a: Boolean, b: Boolean): Int {\n if (a) { return 1 } else if (b) { while (a) { if (b) { return 2 } } }\n return 3\n}".into(),
        ),
        (
            "a.go",
            "package p\nfunc f(a, b bool) int {\n if a {\n  return 1\n } else if b {\n  for a {\n   if b {\n    return 2\n   }\n  }\n }\n return 3\n}\n".into(),
        ),
        (
            "a.rs",
            "fn f(a: bool, b: bool) -> i32 { if a { return 1; } else if b { while a { if b { return 2; } } } 3 }".into(),
        ),
        (
            "a.py",
            "def f(a, b):\n    if a:\n        return 1\n    elif b:\n        while a:\n            if b:\n                return 2\n    return 3\n".into(),
        ),
        (
            "a.rb",
            "def f(a, b)\n  if a\n    return 1\n  elsif b\n    while a\n      if b\n        return 2\n      end\n    end\n  end\n  3\nend\n".into(),
        ),
        (
            "a.php",
            "<?php function f($a, $b) { if ($a) { return 1; } else if ($b) { while ($a) { if ($b) { return 2; } } } return 3; }".into(),
        ),
        (
            "b.php",
            "<?php function f($a, $b) { if ($a) { return 1; } elseif ($b) { while ($a) { if ($b) { return 2; } } } return 3; }".into(),
        ),
    ];
    let wrong: Vec<_> = cases
        .iter()
        .map(|(name, code)| (*name, one(name, code).nesting))
        .filter(|(_, nesting)| *nesting != 3)
        .collect();
    assert!(wrong.is_empty(), "expected three levels: {wrong:?}");
}

#[test]
fn cr063_a_long_chain_stays_on_one_level() {
    let links = " else if (a) { b(); }".repeat(9);
    let js = one(
        "a.js",
        &format!("function f(a, b) {{ if (a) {{ b(); }}{links} else {{ a(); }} }}"),
    );
    assert_eq!(js.nesting, 1);
    let links = " else if a { b(); }".repeat(9);
    let rust = one(
        "a.rs",
        &format!("fn f(a: bool) {{ if a {{ b(); }}{links} else {{ c(); }} }}"),
    );
    assert_eq!(rust.nesting, 1);
}

#[test]
fn cr063_real_nesting_still_counts() {
    let cases = [
        (
            "else_block.js",
            "function f(a, b) { if (a) { return 1; } else { if (b) { return 2; } } }",
            2,
        ),
        ("then.js", "function f(a, b) { if (a) if (b) return 2; }", 2),
        (
            "then_chain.js",
            "function f(a, b) { if (a) { if (b) { a(); } else if (a) { b(); } } }",
            2,
        ),
        (
            "else_loop.js",
            "function f(a, b) { if (a) { b(); } else while (b) { a(); } }",
            2,
        ),
        (
            "ternary.js",
            "function f(a, b) { return a ? 1 : b ? 2 : 3; }",
            2,
        ),
        (
            "else_block.rs",
            "fn f(a: bool, b: bool) { if a { c(); } else { if b { d(); } } }",
            2,
        ),
        (
            "else_block.go",
            "package p\nfunc f(a, b bool) {\n if a {\n  c()\n } else {\n  if b {\n   d()\n  }\n }\n}\n",
            2,
        ),
        (
            "else_block.py",
            "def f(a, b):\n    if a:\n        c()\n    else:\n        if b:\n            d()\n",
            2,
        ),
        (
            "else_block.rb",
            "def f(a, b)\n  if a\n    c\n  else\n    if b\n      d\n    end\n  end\nend\n",
            2,
        ),
    ];
    for (name, code, expected) in cases {
        assert_eq!(one(name, code).nesting, expected, "{name}");
    }
}

const PLAIN: &str = "def f(a):\n    b = a\n    return b\n";

#[test]
fn cr063_a_docstring_is_not_code() {
    let plain = one("a.py", PLAIN);
    assert_eq!(plain.code_lines, 2);
    for doc in [
        "\"\"\"One.\"\"\"",
        "\"\"\"One.\n\n    Two.\n    Three.\n    \"\"\"",
        "'one'",
        "('one')",
        "((r'one'))",
        "(\n        # note\n        'one'\n    )",
        "r\"\"\"One \\d.\n    Two.\n    \"\"\"",
        "# note\n    \"\"\"One.\n    Two.\n    \"\"\"",
    ] {
        let code = PLAIN.replacen("    b", &format!("    {doc}\n    b"), 1);
        let documented = one("a.py", &code);
        assert_eq!(documented.code_lines, plain.code_lines, "{doc}");
        assert_ne!(
            documented.body_fingerprint(),
            plain.body_fingerprint(),
            "a changed docstring is still a changed body: {doc}"
        );
    }
}

#[test]
fn cr063_docstrings_of_methods_and_inner_classes_are_not_code() {
    let method = "class A:\n    \"\"\"Outer.\"\"\"\n    async def f(self):\n        \"\"\"One.\n        Two.\n        \"\"\"\n        return 1\n";
    assert_eq!(one("a.py", method).code_lines, 1);
    let inner = "def f():\n    class A:\n        \"\"\"One.\n        Two.\n        \"\"\"\n        x = 1\n    return A\n";
    assert_eq!(one("a.py", inner).code_lines, 3);
}

#[test]
fn cr063_other_strings_are_code() {
    for (code, lines) in [
        ("def f():\n    (('one',))\n    return 1\n", 2),
        ("def f():\n    (('one').strip())\n    return 1\n", 2),
        ("def f():\n    ((f'one'))\n    return 1\n", 2),
        ("def f():\n    (b'one')\n    return 1\n", 2),
        (
            "def f(a):\n    a = 1\n    \"\"\"One.\n    Two.\n    \"\"\"\n    return a\n",
            5,
        ),
        (
            "def f(a):\n    b = \"\"\"One.\n    Two.\n    \"\"\"\n    return b\n",
            4,
        ),
        (
            "def f(a):\n    return \"\"\"One.\n    Two.\n    \"\"\"\n",
            3,
        ),
        (
            "def f(a):\n    f\"\"\"{a}\n    Two.\n    \"\"\"\n    return a\n",
            4,
        ),
        (
            "def f(a):\n    if a:\n        \"\"\"One.\n        Two.\n        \"\"\"\n    return a\n",
            5,
        ),
    ] {
        assert_eq!(one("a.py", code).code_lines, lines, "{code}");
    }
    let js = one("a.js", "function f(a) {\n  'use strict';\n  return a;\n}");
    assert_eq!(js.code_lines, 4);
}

#[test]
fn cr063_a_function_with_only_a_docstring_has_no_code_lines() {
    let f = one("a.py", "def f():\n    \"\"\"One.\n    Two.\n    \"\"\"\n");
    assert_eq!(f.code_lines, 0);
    assert_eq!(f.nesting, 0);
}
