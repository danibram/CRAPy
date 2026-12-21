//! Purpose: Test that `using` works as an ordinary TypeScript name.
//! Invariants: Declarations such as `using x = open()` are never rewritten, and names come from the original file.
//! Verify: cargo test --locked --test using_name

use crapy::measure_source;

const LABEL: &str = "typescript_using_name";

#[test]
fn cr063_using_is_a_valid_name() {
    for code in [
        "type F = { make(using: number): void };\nfunction f() { return 1; }\n",
        "interface F {\n  make(\n    a: number,\n    using: number,\n  ): void\n}\nfunction f() { return 1; }\n",
        "\nfunction f(using: number) { return using + 1; }\n",
        "\nfunction f(a: number, using?: number) { return a; }\n",
        "\nconst f = (using: number, b: number) => b;\n",
        "\nfunction f(using: number, b: number) { return { using, b, c: g(using) }; }\n",
        "\nfunction f(using: { a: number }) { using.a = 2; return using.a; }\n",
    ] {
        let file = measure_source("a.ts", code).unwrap_or_else(|e| panic!("{code}: {e}"));
        assert_eq!(file.syntax_adaptations, [LABEL], "{code}");
        let f = &file.functions[0];
        assert_eq!(f.name, "f", "{code}");
        assert!(
            code.lines().nth(f.line - 1).unwrap().contains('f'),
            "{code}"
        );
    }
}

#[test]
fn cr063_the_original_name_reaches_the_report() {
    let code =
        "function using(a: number) { return a; }\nfunction f(using: number) { return using; }\n";
    let file = measure_source("a.ts", code).unwrap();
    let names: Vec<_> = file.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["using", "f"]);
}

#[test]
fn cr063_text_with_the_word_using_is_left_alone() {
    let code = "// using: the name\nconst s = 'using: x';\nfunction f(using: number) { return `using ${using} using:`; }\n";
    assert_eq!(
        measure_source("a.ts", code).unwrap().syntax_adaptations,
        [LABEL]
    );
}

#[test]
fn cr063_other_errors_still_reject_the_file() {
    for code in [
        "function f(using: number) { let n = ; }\n",
        "function f(using number) { return 1; }\n",
        "using using using;\nfunction f() { return 1; }\n",
    ] {
        assert!(measure_source("a.ts", code).is_err(), "{code}");
    }
}
