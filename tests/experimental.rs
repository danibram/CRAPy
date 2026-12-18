use crapy::{Experimental, measure_source};

fn metrics(path: &str, code: &str) -> Experimental {
    measure_source(path, code)
        .unwrap()
        .functions
        .remove(0)
        .experimental
        .unwrap()
}

#[test]
fn branches_add_while_independent_decisions_multiply() {
    let nested = metrics("f.ts", "function f(a,b){if(a){if(b){use();}}}");
    let independent = metrics("f.ts", "function f(a,b){if(a){use();} if(b){use();}}");
    assert_eq!(nested.npath, Some(3));
    assert_eq!(independent.npath, Some(4));
    assert_eq!(independent.local_duplicate_statements, 1);
    let alternative = metrics(
        "f.py",
        "def f(a,b):\n    if a: return 1\n    elif b: return 2\n    else: return 3\n",
    );
    assert_eq!(alternative.npath, Some(3));
    let mixed = metrics("f.ts", "function f(a,b){if(a && b){ use(); }}");
    assert_eq!(mixed.npath, Some(3));
    assert_eq!(mixed.control_kind_entropy_bits, 1.0);
    assert_eq!(mixed.boolean_operators, 1);
}

#[test]
fn npath_abstains_instead_of_wrapping_or_guessing() {
    let big = format!("function many(x){{ {} }}", "if(x){{use();}}".repeat(53));
    let overflow = metrics("f.ts", &big);
    assert_eq!(overflow.npath, None);
    assert_eq!(overflow.npath_unavailable, Some("overflow"));
    let unknown = metrics(
        "f.py",
        "def f(x):\n    try: return x()\n    except ValueError: return 0\n",
    );
    assert_eq!(unknown.npath, None);
    assert_eq!(unknown.npath_unavailable, Some("unsupported"));
    assert!(unknown.nesting_area > 0);
}

#[test]
fn nested_functions_are_measured_separately() {
    let f = measure_source(
        "f.ts",
        "function f(x){const inner=()=>{if(x&&x)use();use();};return x;}",
    )
    .unwrap();
    let outer = f.functions[0].experimental.as_ref().unwrap();
    let inner = f.functions[1].experimental.as_ref().unwrap();
    assert_eq!(outer.npath, Some(1));
    assert_eq!(outer.local_reads, 1);
    assert_eq!(outer.nesting_area, 0);
    assert_eq!(outer.boolean_operators, 0);
    assert_eq!(outer.local_duplicate_statements, 0);
    assert_eq!(inner.local_duplicate_statements, 1);
    assert_eq!(inner.npath, Some(3));
    assert_eq!(inner.tracked_variables, 0);
}

#[test]
fn layout_and_comments_do_not_add_work_to_expressions_or_variables() {
    let a = metrics(
        "f.py",
        "def f(x,y):\n    a = x + y\n    b = a * a\n    b += x\n    return b\n",
    );
    let b = metrics(
        "f.py",
        "def f(x,y):\n    a = x + y # inputs\n    # square\n    b = a * a\n    b += x\n    return b\n",
    );
    assert_eq!(a.max_variable_lifetime_tokens, 13);
    assert_eq!(a.max_variable_span_tokens, 10);
    assert_eq!(a.max_live_variables, 3);
    assert_eq!(a.simple_statements, 4);
    assert_eq!(
        serde_json::to_value(a).unwrap(),
        serde_json::to_value(b).unwrap()
    );
    let expr = metrics("f.ts", "function f(x,y,z){return (x+y)*z > 0 && x!=y;}");
    assert_eq!(expr.max_expression_operators, 5);
    let duplicate = metrics("f.ts", "function f(){use(1);use( /*a*/ 1);use(2);use(1);}");
    assert_eq!(duplicate.local_duplicate_statements, 2);
}

#[test]
fn simple_assignments_match_across_languages() {
    let cases = [
        (
            "py",
            "def f(x,y):\n    a = x + y\n    b = a*a\n    b += x\n    return b\n",
        ),
        (
            "ts",
            "function f(x:number,y:number){const a=x+y;let b=a*a;b+=x;return b;}",
        ),
        (
            "js",
            "function f(x,y){const a=x+y;let b=a*a;b+=x;return b;}",
        ),
        (
            "cs",
            "class X{int F(int x,int y){int a=x+y;int b=a*a;b+=x;return b;}}",
        ),
        (
            "java",
            "class X{int F(int x,int y){int a=x+y;int b=a*a;b+=x;return b;}}",
        ),
        (
            "go",
            "package p\nfunc f(x,y int) int { a:=x+y; b:=a*a; b+=x; return b }",
        ),
        (
            "rs",
            "fn f(x:i32, y:i32) -> i32 {let a=x+y; let mut b=a*a;b+=x;b}",
        ),
        (
            "c",
            "int f(int x,int y){int a=x+y;int b=a*a;b+=x;return b;}",
        ),
        (
            "cpp",
            "int f(int x,int y){int a=x+y;int b=a*a;b+=x;return b;}",
        ),
    ];
    for (ext, code) in cases {
        let v = metrics(&format!("f.{ext}"), code);
        assert_eq!(
            (
                v.tracked_variables,
                v.local_reads,
                v.local_reassignments,
                v.local_dependency_edges
            ),
            (4, 7, 1, 4),
            "{ext}"
        );
    }
}

#[test]
fn ambiguous_names_and_unsupported_grammars_are_not_guesses() {
    let v = metrics("f.ts", "function f(x){let z=x;{let z=2;use(z);}return z;}");
    assert_eq!(v.tracked_variables, 1);
    assert_eq!(v.local_dependency_edges, 0);
    let file = measure_source("a.rb", "def f(x)\n x + 1\nend").unwrap();
    assert!(file.functions[0].experimental.is_none());
}
