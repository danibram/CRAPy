//! Purpose: Test the CRAPy command line.
//! Invariants: Tests run the compiled binary and check its output and exit status.
//! Verify: cargo test --locked --test cli

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

const STRICT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/strict.toml");

fn run(root: &Path, args: &[&str], exit: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    let json: Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}"));
    assert_eq!(
        output.status.code(),
        Some(exit),
        "{:?} {:?}",
        json["errors"],
        json["findings"]
    );
    assert_eq!(
        json["verdict"],
        ["continue", "review", "unverified"][exit as usize]
    );
    json
}

#[test]
fn language_matrix_and_complete_native_metrics() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let report = run(dir, &["examples/mixed"], 0);
    assert_eq!(report["summary"]["functions"], 8);
    for f in report["files"].as_array().unwrap() {
        let path = f["path"].as_str().unwrap();
        let function = &f["functions"][0];
        let count = match path {
            "sum.go" | "total.cpp" | "pick.c" => 2,
            _ => 1,
        };
        assert_eq!(function["parameters"], count, "{path}");
        assert!(function["crap"].is_null());
        if path == "sum.go" {
            assert_eq!(function["cyclomatic"], 3);
            assert_eq!(function["cognitive"], 2);
            assert!(function["maintainability"].is_number());
            assert!(function["halstead_volume"].is_number());
        }
        assert_eq!(f["engine"], "big-code-analysis 2.6.0");
        assert!(f["grammar_version"].is_string());
        {
            for metric in [
                "nom",
                "loc",
                "mi",
                "halstead",
                "nargs",
                "nexits",
                "abc",
                "cyclomatic",
                "cognitive",
            ] {
                assert!(
                    f["bca"]["metrics"][metric].is_object(),
                    "{metric} missing for {path}"
                );
            }
        }
        if path == "Size.java" {
            for metric in ["wmc", "npa", "npm"] {
                assert!(f["bca"]["metrics"][metric].is_object());
            }
        }
    }
}

#[test]
fn language_rules_preserve_scores_verdicts_and_exit_codes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("a.py"),
        "def _total(x): return sum(x)\nbill = _total(items)\n",
    )
    .unwrap();
    fs::write(
        root.join("a.go"),
        "package a\nfunc save() { if err := write(); err != nil {} }\n",
    )
    .unwrap();
    fs::write(root.join("a.rs"), "fn pay() { todo!() }\n").unwrap();
    let rules = r#"
[rules]
swallowed_error = "warn"
stub = "warn"
redundant_wrapper = "warn"
"#;
    for (limits, exit) in [("", 0), ("cyclomatic = 1", 1), ("", 2)] {
        if exit == 2 {
            fs::write(root.join("broken.rs"), "fn lost() { todo!() }\nfn broken( ").unwrap();
        }
        fs::write(root.join("plain.toml"), limits).unwrap();
        fs::write(root.join("rules.toml"), format!("{limits}{rules}")).unwrap();
        let plain = run(root, &[".", "--config", "plain.toml"], exit);
        let warned = run(root, &[".", "--config", "rules.toml"], exit);
        assert_eq!(warned["diagnostics"].as_array().unwrap().len(), 3);
        for key in ["files", "summary", "findings", "verdict"] {
            assert_eq!(plain[key], warned[key], "{key}");
        }
    }
}

#[test]
fn equality_passes_and_one_excess_stops_the_whole_tree() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("f.py"),
        "def f(a, b):\n    if a:\n        return b\n    return a\n",
    )
    .unwrap();
    fs::write(root.join("tiny.toml"), "parameters=2\ncyclomatic=2").unwrap();
    run(root, &["f.py", "--config", "tiny.toml"], 0);
    fs::write(root.join("tiny.toml"), "parameters=1\ncyclomatic=1").unwrap();
    let report = run(root, &[".", "--config", "tiny.toml"], 1);
    assert_eq!(report["findings"].as_array().unwrap().len(), 2);
    assert_eq!(report["summary"]["flagged_functions"], 1);
    assert_eq!(report["findings"][0]["function"], "f");
    assert_eq!(report["findings"][0]["line"], 1);
    assert_eq!(report["findings"][0]["value"], 2.0);
    assert_eq!(report["findings"][0]["limit"], 1.0);
}

#[test]
fn broken_source_prevents_approval_even_with_a_valid_file() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    run(root, &["."], 2);
    fs::write(root.join("ok.ts"), "function ok() {return true;}").unwrap();
    fs::write(root.join("bad.ts"), "function ( { if }").unwrap();
    let r = run(root, &["."], 2);
    assert_eq!(r["summary"]["functions"], 1);
    assert!(r["errors"][0].as_str().unwrap().contains("bad.ts"));
    fs::write(root.join(".gitignore"), "bad.ts\n").unwrap();
    run(root, &["."], 0);
    fs::write(root.join("bad.toml"), "cylcomatic=17").unwrap();
    run(root, &["ok.ts", "--config", "bad.toml"], 2);
}

#[test]
fn clone_detection_ignores_comments_but_preserves_literals() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("f.js"),"function a(n){return n+1;} function b(n){ /* TODO */ return n + 1; } function c(n){return n+2;}").unwrap();
    fs::write(root.join("p.toml"), "clone_min_tokens=5").unwrap();
    let r = run(root, &[".", "--config", "p.toml", "--context"], 0);
    assert_eq!(r["summary"]["duplicate_functions"], 2);
    assert_eq!(r["summary"]["todo_comments"], 1);
    assert_eq!(r["clones"][0][1], "f.js:1 b");
}

#[test]
fn coverage_is_optional_and_uses_executable_lines_only() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("a.ts"),
        "function f(x:number){\nif(x) return 1;\nreturn 2;\n}\nfunction g(){return 1;}",
    )
    .unwrap();
    fs::write(
        root.join("lcov.info"),
        "SF:a.ts\nDA:2,1\nDA:3,0\nend_of_record\n",
    )
    .unwrap();
    let r = run(root, &[".", "--lcov", "lcov.info"], 0);
    let fs = &r["files"][0]["functions"];
    assert_eq!(fs[0]["line_coverage"], 50.0);
    assert_eq!(fs[0]["crap"], 2.5);
    assert_eq!(fs[1]["crap"], Value::Null);
    fs::write(root.join("p.toml"), "max_crap=2").unwrap();
    let r = run(root, &[".", "--lcov", "lcov.info", "--config", "p.toml"], 2);
    assert_eq!(r["findings"][0]["metric"], "crap");
    assert!(
        r["errors"][0]
            .as_str()
            .unwrap()
            .contains("g: required metric")
    );
    fs::write(
        root.join("lcov.info"),
        "SF:a.ts\nDA:2,1\nDA:3,0\nDA:5,1\nend_of_record\n",
    )
    .unwrap();
    run(root, &[".", "--lcov", "lcov.info", "--config", "p.toml"], 1);
}

#[test]
fn reject_ambiguous_stale_or_invalid_coverage() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for sub in ["a", "b"] {
        fs::create_dir(root.join(sub)).unwrap();
        fs::write(root.join(sub).join("x.js"), "function f(){return 1;}").unwrap();
    }
    for lcov in [
        "SF:x.js\nDA:1,1",
        "SF:b/x.js\nDA:99,1",
        "SF:a/x.js\nDA:1,bad",
        "SF:other.js\nDA:1,1",
    ] {
        fs::write(root.join("lcov.info"), lcov).unwrap();
        run(root, &[".", "--lcov", "lcov.info"], 2);
    }
}

#[test]
fn local_cycles_have_stable_members_and_separate_incoming_and_outgoing_counts() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.ts"), "import './b'; export function a(){}").unwrap();
    fs::write(root.join("b.ts"), "export { a } from './a.ts';").unwrap();
    fs::write(root.join("c.ts"), "import './a';").unwrap();
    fs::write(root.join("p.toml"), "review_cycles=true").unwrap();
    let plain = run(root, &["."], 0);
    assert!(plain.get("modules").is_none());
    let result = run(root, &[".", "--context"], 0);
    assert_eq!(plain["files"], result["files"]);
    assert_eq!(result, run(root, &[".", "--context"], 0));
    let graph = &result["modules"];
    assert_eq!(graph["cycles"], serde_json::json!([["a.ts", "b.ts"]]));
    assert_eq!(graph["javascript_and_typescript"]["a.ts"]["fan_in"], 2);
    assert_eq!(graph["javascript_and_typescript"]["a.ts"]["fan_out"], 1);
    run(root, &[".", "--config", "p.toml"], 2);
}

#[test]
fn nested_functions_keep_their_own_calls() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("a.tsx"),
        "export function List(){ return items.map(x => format(x) + format(x)); }",
    )
    .unwrap();
    let result = run(root, &["."], 0);
    let fs = &result["files"][0]["functions"];
    assert_eq!(fs[0]["calls"], 1);
    assert_eq!(fs[1]["calls"], 2);
    assert_eq!(fs[1]["fan_out"], 1);
    assert_eq!(fs[1]["parameters"], 1);
}

#[test]
fn explicit_receiver_members_connect_related_methods() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("box.ts"), "class Box { read(){return this.x;} reset(){this.x=0;} last(){return this.read();} label(){return this.y;} }").unwrap();
    let result = run(root, &["."], 0);
    let group = &result["files"][0]["cohesion"][0];
    assert_eq!(group["name"], "Box");
    assert_eq!(group["connected_groups"], 2);
    assert_eq!(group["shared_member_pairs"], 1);
    assert_eq!(group["total_pairs"], 6);
}

#[test]
fn review_thresholds_do_not_hide_missing_metrics() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("a.go"),
        "package a\nfunc Get() int { return 1 }\n",
    )
    .unwrap();
    fs::write(root.join("p.toml"), "min_maintainability=100\nmax_crap=30").unwrap();
    let r = run(root, &[".", "--config", "p.toml"], 2);
    assert!(r["errors"][0].as_str().unwrap().contains("crap"));
    assert_eq!(r["findings"][0]["metric"], "maintainability");
    assert_eq!(r["files"][0]["functions"][0]["verdict"], "unverified");
}

#[test]
fn istanbul_counts_separate_statements_on_the_same_line() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("a.ts"),
        "function f(x:number){if(x) return 1; return 2;}",
    )
    .unwrap();
    let coverage = root.join("coverage-final.json");
    fs::write(&coverage, r#"{"a.ts":{"statementMap":{"0":{"start":{"line":1}},"1":{"start":{"line":1}}},"s":{"0":3,"1":0}}}"#).unwrap();
    let result = run(root, &[".", "--coverage", "coverage-final.json"], 0);
    let f = &result["files"][0]["functions"][0];
    assert_eq!(f["statement_coverage"], 50.0);
    assert_eq!(f["line_coverage"], Value::Null);
    assert_eq!(f["crap"], 2.5);
    fs::write(
        &coverage,
        r#"{"a.ts":{"statementMap":{"0":{"start":{"line":1}}},"s":{}}}"#,
    )
    .unwrap();
    run(root, &[".", "--coverage", "coverage-final.json"], 2);
}

#[test]
fn esm_imports_resolve_source_extensions() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.ts"), "import './b.js'; export function a(){}").unwrap();
    fs::write(root.join("b.tsx"), "import './a.js';").unwrap();
    let result = run(root, &[".", "--context"], 0);
    assert_eq!(
        result["modules"]["cycles"],
        serde_json::json!([["a.ts", "b.tsx"]])
    );
}

#[test]
fn more_grammars_use_the_same_engine_and_report() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let r = run(dir, &["examples/languages"], 0);
    assert_eq!(r["summary"]["files"], 11);
    for f in r["files"].as_array().unwrap() {
        let functions = f["functions"].as_array().unwrap();
        assert_eq!(functions.len(), 1, "{}", f["path"]);
        let health = functions[0]["structural_health"].as_f64().unwrap();
        assert_eq!(health == 100.0, functions[0]["parameters"] == 0);
        assert!(health > 0.0 && health <= 100.0);
        assert_eq!(functions[0]["verdict"], "continue");
        assert_eq!(functions[0]["cyclomatic_modified"], 1);
    }
}

#[test]
fn local_signals_use_fixed_limits_and_keep_expressions_separate() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("checks.ts"),
        r#"
function simple(x:boolean) { if (x && x) return true; return x && !x; }
function chain(x:boolean){ return x && (x || !x) && x || x; }
function same(x:number) { if (x){return 1;} else { /* TODO */ return 1;} }
function different(x:number) { return x ? "a && b" : "a || b"; }
function outer(){ return () => true && true && false && true && true; }
"#,
    )
    .unwrap();
    let r = run(
        root,
        &["checks.ts", "--health-model", "v1", "--config", STRICT],
        1,
    );
    let fs = &r["files"][0]["functions"];
    assert_eq!(r["health_model"], "crapy-structural-v1");
    assert_eq!(fs[0]["max_boolean_operators"], 1);
    assert_eq!(fs[0]["structural_health"], 100);
    assert_eq!(fs[1]["max_boolean_operators"], 4);
    assert_eq!(fs[1]["structural_health"], 95);
    assert_eq!(fs[1]["smells"], serde_json::json!(["complex_condition"]));
    assert_eq!(fs[1]["verdict"], "review");
    assert_eq!(fs[2]["identical_branches"], 1);
    assert_eq!(fs[2]["structural_health"], 85);
    assert_eq!(fs[3]["structural_health"], 100);
    assert_eq!(fs[4]["max_boolean_operators"], 0);
    assert_eq!(fs[5]["max_boolean_operators"], 4);
    std::fs::write(
        root.join("p.toml"),
        "max_boolean_operators=4\nidentical_branches=1",
    )
    .unwrap();
    run(root, &[".", "--config", "p.toml"], 0);
}

#[test]
fn health_survives_relocation_git_metadata_duplicate_files_and_unrelated_violations() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let code = "export function fixed(x: boolean){return x && x && x && x && x;}";
    fs::write(a.path().join("fixed.ts"), code).unwrap();
    let original = run(a.path(), &["fixed.ts", "--config", STRICT], 1);
    let root = b.path();
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join(".git/HEAD"), "invalid").unwrap();
    fs::write(root.join("moved.ts"), code).unwrap();
    fs::write(root.join("clone.ts"), code).unwrap();
    fs::write(
        root.join("other.ts"),
        "function other(a,b,c,d,e,f,g,h,i,j){return 0;}",
    )
    .unwrap();
    fs::write(
        root.join("p.toml"),
        "clone_min_tokens=5\nmax_boolean_operators=3\nparameters=5",
    )
    .unwrap();
    let changed = run(root, &[".", "--config", "p.toml"], 1);
    assert!(changed["summary"]["duplicate_functions"].is_null());
    assert!(changed.get("clones").is_none());
    let context = run(root, &[".", "--config", "p.toml", "--context"], 1);
    assert_eq!(context["summary"]["duplicate_functions"], 2);
    assert_eq!(context["files"], changed["files"]);
    let moved = changed["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == "moved.ts")
        .unwrap();
    assert_eq!(original["files"][0]["functions"], moved["functions"]);
    assert_eq!(changed, run(root, &[".", "--config", "p.toml"], 1));
}

#[test]
fn modern_typescript_is_accepted_but_a_recovered_parse_is_not() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("ok.ts"), "export type { Request } from './a.js';\nexport type Info = { new: number; };\nexport function ok(x:boolean){return x;}").unwrap();
    run(root, &["."], 0);
    fs::write(
        root.join("text.ts"),
        "function check(x:string) { return x === '\0'; }",
    )
    .unwrap();
    let text = run(root, &["text.ts"], 0);
    assert_eq!(text["files"][0]["syntax_adaptations"][0], "null_in_text");
    fs::write(
        root.join("bad.ts"),
        "function bad(x:string) { return x === \0''; }",
    )
    .unwrap();
    let r = run(root, &["."], 2);
    assert!(r["errors"][0].as_str().unwrap().contains("bad.ts"));
}

#[test]
fn large_classes_need_multiple_receiver_groups_for_the_advisory() {
    let dir = tempdir().unwrap();
    let methods = (0..10)
        .map(|i| format!("m{i}(){{return this.x{};}}", i % 2))
        .collect::<String>();
    let code = format!(
        "class Split{{{methods}}} class Related{{{}}}",
        methods.replace("x1", "x0")
    );
    fs::write(dir.path().join("classes.ts"), code).unwrap();
    let r = run(dir.path(), &["."], 0);
    let c = &r["files"][0]["cohesion"];
    assert_eq!(c[0]["groups_using_receiver"], 2);
    assert_eq!(c[0]["large_disconnected"], true);
    assert_eq!(c[1]["large_disconnected"], false);
}

#[test]
fn optional_coverage_can_trigger_review_without_changing_structural_health() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("f.go"),
        "package p\nfunc Get() int { return 1 }\n",
    )
    .unwrap();
    fs::write(root.join("c.info"), "SF:f.go\nDA:2,0\nend_of_record\n").unwrap();
    fs::write(root.join("p.toml"), "max_crap=1").unwrap();
    let r = run(
        root,
        &[".", "--coverage", "c.info", "--config", "p.toml"],
        1,
    );
    let f = &r["files"][0]["functions"][0];
    assert_eq!(f["structural_health"], 100);
    assert_eq!(f["verdict"], "review");
    assert_eq!(f["crap"], 2.0);
}

#[test]
fn branches_preserve_indentation_and_report_the_actual_condition_line() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("nested.py"),"def check(x):\n    if x:\n        if x:\n            first()\n        second()\n    else:\n        if x:\n            first()\n            second()\n").unwrap();
    run(dir.path(), &["."], 0);
    fs::write(dir.path().join("branches.ts"),"function equal(x:boolean) {\n  if (x && x && x && x && x) {\n    return 3;\n  } else { return 3; }\n}").unwrap();
    let r = run(dir.path(), &["branches.ts", "--config", STRICT], 1);
    assert_eq!(r["findings"].as_array().unwrap().len(), 2);
    assert_eq!(r["findings"][0]["line"], 2);
    assert_eq!(r["findings"][1]["line"], 2);
}

#[test]
fn continuous_health_changes_below_limits_and_survives_policy_changes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.ts"),"function a(){return 1;}\nfunction b(x){return x;}\nfunction c(x){if(x) return x; return 0;}").unwrap();
    let scan = run(root, &["a.ts"], 0);
    assert_eq!(scan["health_model"], "crapy-structural-v2");
    let fs = &scan["files"][0]["functions"];
    assert_eq!(fs[0]["structural_health"], 100);
    let b = fs[1]["structural_health"].as_f64().unwrap();
    let c = fs[2]["structural_health"].as_f64().unwrap();
    assert!(100.0 > b && b > c);
    assert!(fs[2].get("estimates").is_none());
    fs::write(root.join("p.toml"), "parameters=0\ncyclomatic=1").unwrap();
    let strict = run(root, &["a.ts", "--config", "p.toml"], 1);
    let old = run(
        root,
        &["a.ts", "--config", "p.toml", "--health-model", "v1"],
        1,
    );
    assert_eq!(strict["findings"], old["findings"]);
    for i in 0..3 {
        let changed = &strict["files"][0]["functions"][i];
        assert_eq!(fs[i]["structural_health"], changed["structural_health"]);
        assert_eq!(fs[i]["health_points_lost"], changed["health_points_lost"]);
    }
    assert_eq!(old["files"][0]["functions"][1]["structural_health"], 85);
}

#[test]
fn estimates_respect_units_and_do_not_change_verdicts() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let method = "int F(int x){ if(x>0) return x; return 0; }";
    for ext in ["java", "cs"] {
        let path = format!("Demo.{ext}");
        fs::write(root.join(&path), format!("class Demo {{ {method} }}")).unwrap();
        let initial = run(root, &[&path], 0);
        let file = &initial["files"][0];
        let f = &file["functions"][0];
        if ext == "java" {
            assert_eq!(file["estimates"].as_array().unwrap().len(), 2);
            assert!(f.get("estimates").is_none());
        } else {
            assert!(file.get("estimates").is_none());
            assert_eq!(
                f["estimates"][0]["model"],
                "priority.long_method_priority.v1"
            );
        }
        fs::write(
            root.join(&path),
            format!("class Demo {{ {method} int G(int n){{while(n>1) n--; return n;}} }}"),
        )
        .unwrap();
        let updated = run(root, &[&path], 0);
        let after = &updated["files"][0];
        assert_eq!(f, &after["functions"][0]);
        if ext == "java" {
            assert_ne!(file["estimates"], after["estimates"]);
        }
        let legacy = run(root, &[&path, "--health-model", "v1"], 0);
        assert!(legacy["files"][0].get("estimates").is_none());
        assert!(
            legacy["files"][0]["functions"][0]
                .get("estimates")
                .is_none()
        );
    }
}

#[test]
fn explanations_and_coverage_are_independent() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let plain = run(dir, &["examples/mixed/hello.ts"], 0);
    let covered = run(
        dir,
        &[
            "examples/mixed/hello.ts",
            "--coverage",
            "examples/coverage.info",
        ],
        0,
    );
    for key in ["structural_health", "health_points_lost"] {
        assert_eq!(
            plain["files"][0]["functions"][0][key],
            covered["files"][0]["functions"][0][key]
        );
    }
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(dir)
        .args(["examples/mixed/hello.ts", "--explain"])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Structural points lost") && text.contains("greet"));
}

#[test]
fn v3_keeps_policy_estimates_and_function_scope_separate() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("strict.toml"), "parameters=0").unwrap();
    for path in ["Review.cs", "Review.java"] {
        fs::write(
            root.join(path),
            "class Review { int f(int x){ int y = x + 1; y *= 2; if(y > 0) return y; return 0; } }",
        )
        .unwrap();
        let base = run(root, &[path], 0);
        let v3 = run(root, &[path, "--health-model", "v3"], 0);
        let strict = run(
            root,
            &[path, "--health-model", "v3", "--config", "strict.toml"],
            1,
        );
        assert_eq!(v3["health_model"], "crapy-structural-v3");
        let file = &v3["files"][0];
        let f = &file["functions"][0];
        let before = &base["files"][0]["functions"][0];
        assert_eq!(f["applied_health_model"], v3["health_model"]);
        assert!(before.get("applied_health_model").is_none());
        assert!(before.get("health_dimensions").is_none());
        assert_eq!(file["estimates"], base["files"][0]["estimates"]);
        assert_eq!(f["estimates"], before["estimates"]);
        let dimensions = f["health_dimensions"].as_array().unwrap();
        assert_eq!(dimensions.len(), 5);
        for key in [
            "health_dimensions",
            "structural_health",
            "health_points_lost",
        ] {
            assert_eq!(f[key], strict["files"][0]["functions"][0][key]);
        }
        let score = f["structural_health"].as_f64().unwrap();
        for (key, points) in [
            ("health_dimensions", "points_lost"),
            ("health_points_lost", "points"),
        ] {
            let loss: f64 = f[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t[points].as_f64().unwrap())
                .sum();
            assert!((loss + score - 100.0).abs() < 1e-10);
        }
    }
}

#[test]
fn v3_identifies_v2_fallback_in_mixed_scans() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.rb"), "def f(x)\n x + 1\nend").unwrap();
    fs::write(root.join("b.py"), "def f(x): return x + 1").unwrap();
    let v2 = run(root, &["."], 0);
    let v3 = run(root, &[".", "--health-model", "v3"], 0);
    let f = &v3["files"][0]["functions"][0];
    assert_eq!(f["applied_health_model"], v2["health_model"]);
    assert_eq!(
        f["structural_health"],
        v2["files"][0]["functions"][0]["structural_health"]
    );
    assert!(f.get("health_dimensions").is_none());
    assert_eq!(
        v3["files"][1]["functions"][0]["applied_health_model"],
        v3["health_model"]
    );
    let text = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args([".", "--health-model", "v3", "--explain"])
        .output()
        .unwrap();
    let output = String::from_utf8(text.stdout).unwrap();
    assert!(output.contains("using v2") && output.contains("control_flow"));
}

#[test]
fn java_objectives_are_file_scoped_advisory_and_opt_in() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let source = include_str!("../examples/Shipping.java");
    fs::write(root.join("Shipping.java"), source).unwrap();
    fs::write(
        root.join("Other.java"),
        "class Other { int f(){return 1;} }",
    )
    .unwrap();
    fs::write(root.join("Other.cs"), "class Other { int F(){return 1;} }").unwrap();
    fs::write(root.join("Empty.java"), "class Empty {}").unwrap();
    fs::write(root.join("strict.toml"), "parameters=0").unwrap();
    for model in ["v1", "v2"] {
        let old = run(root, &["Shipping.java", "--health-model", model], 0);
        assert!(old["files"][0].get("objective_estimates").is_none());
    }
    let report = run(root, &["Shipping.java", "--health-model", "v3"], 0);
    let estimates = &report["files"][0]["objective_estimates"];
    assert_eq!(estimates.as_array().unwrap().len(), 3);
    for e in estimates.as_array().unwrap() {
        let value = e["value"].as_f64().unwrap();
        assert!((0.0..=1.0).contains(&value));
        let points: f64 = e["contributions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["points"].as_f64().unwrap())
            .sum();
        assert!(
            (value - (points + e["intercept"].as_f64().unwrap()).clamp(0.0, 1.0)).abs() < 1e-10
        );
    }
    let strict = run(
        root,
        &[".", "--health-model", "v3", "--config", "strict.toml"],
        1,
    );
    let files = strict["files"].as_array().unwrap();
    assert_eq!(files.len(), 4);
    for file in files {
        if file["path"] == "Shipping.java" {
            assert_eq!(file["objective_estimates"], *estimates);
        } else if file["path"] == "Other.java" {
            assert_ne!(file["objective_estimates"], *estimates);
            assert!(file["objective_estimates"].is_array());
        } else {
            assert!(file.get("objective_estimates").is_none());
        }
        for f in file["functions"].as_array().unwrap() {
            assert!(f.get("objective_estimates").is_none());
        }
    }
}

#[test]
fn language_profiles_select_the_right_grammar_and_keep_decisions() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let js = "export const probe = (n) => n > 0 ? n + 1 : 0;";
    let ts = "export const probe = (n: number) => n > 0 ? n + 1 : 0;";
    let py = "def probe(n):\n    return n + 1 if n > 0 else 0\n";
    for (ext, source) in [
        ("js", js),
        ("mjs", js),
        ("cjs", js),
        ("jsx", js),
        ("ts", ts),
        ("mts", ts),
        ("cts", ts),
        ("tsx", ts),
        ("py", py),
        ("pyw", py),
        (
            "rs",
            "fn probe(n: i32) -> i32 { if n > 0 { n + 1 } else { 0 } }",
        ),
        (
            "go",
            "package sample\nfunc Probe(n int) int { if n > 0 { return n+1 }; return 0 }",
        ),
        ("rb", "def probe(n)\n n + 1\nend"),
        ("java", include_str!("../examples/Shipping.java")),
    ] {
        fs::write(root.join(format!("probe.{ext}")), source).unwrap();
    }
    fs::write(root.join("limits.toml"), "parameters=0").unwrap();
    let v3 = run(
        root,
        &[".", "--config", "limits.toml", "--health-model", "v3"],
        1,
    );
    let local = run(
        root,
        &[
            ".",
            "--config",
            "limits.toml",
            "--health-model",
            "v3-language",
        ],
        1,
    );
    assert_eq!(local["health_model"], "crapy-structural-v3-language");
    assert_eq!(local["findings"], v3["findings"]);
    assert_eq!(local["summary"]["files"], 14);
    for (i, file) in local["files"].as_array().unwrap().iter().enumerate() {
        let old = &v3["files"][i];
        let f = &file["functions"][0];
        let name = file["path"].as_str().unwrap();
        if matches!(name, "probe.java" | "probe.rb") {
            assert_eq!(file, old);
            continue;
        }
        assert_eq!(f["applied_health_model"], local["health_model"], "{name}");
        assert_eq!(f["health_dimensions"].as_array().unwrap().len(), 5);
        assert_ne!(
            f["structural_health"], old["functions"][0]["structural_health"],
            "{name}"
        );
        let single = run(root, &[name, "--health-model", "v3-language"], 0);
        assert_eq!(
            f["structural_health"],
            single["files"][0]["functions"][0]["structural_health"]
        );
    }
}

#[test]
fn go_coverage_weights_statements_and_resolves_module_paths() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("pkg")).unwrap();
    fs::write(root.join("go.mod"), "module example.com/thing\n").unwrap();
    fs::write(
        root.join("pkg/a.go"),
        "package pkg\nfunc Probe(n int) int {\n n++\n if n > 0 { return n }\n return 0\n}",
    )
    .unwrap();
    let profile = "example.com/thing/pkg/a.go:2.23,4.10 2 0\nexample.com/thing/pkg/a.go:2.23,4.10 2 1\nexample.com/thing/pkg/a.go:4.10,4.22 1 1\nexample.com/thing/pkg/a.go:5.2,5.10 1 0";
    for mode in ["count", "atomic", "set"] {
        fs::write(root.join("go.out"), format!("mode: {mode}\n{profile}\n")).unwrap();
        let report = run(
            root,
            &[
                "pkg",
                "--health-model",
                "v3-language",
                "--coverage",
                "go.out",
            ],
            0,
        );
        let f = &report["files"][0]["functions"][0];
        assert_eq!(f["statement_coverage"], 75.0);
        assert_eq!(f["line_coverage"], Value::Null);
        assert_eq!(f["crap"], 2.0625);
    }
    for bad in [
        "a.go:1.0,2.4 1 1",
        "a.go:3.1,2.4 1 1",
        "a.go:3.1,9.1 1 0",
        "a.go:3.1,3.8 1 1\na.go:3.1,3.8 2 1",
        "a.go:3.1,3.8 0 1",
        "a.go:3.1,3.8 1 -1",
    ] {
        fs::write(root.join("go.out"), format!("mode: set\n{bad}")).unwrap();
        run(root, &["pkg/a.go", "--coverage", "go.out"], 2);
    }
}

#[test]
fn python_coverage_uses_executable_lines_and_rejects_conflicts() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("a.py"),
        "def probe(n):\n    if n: return 1\n    return 0",
    )
    .unwrap();
    for (missing, exit) in [(3, 0), (2, 2), (4, 2), (0, 2)] {
        let data = serde_json::json!({"meta":{"format":3},"files":{"a.py":{"executed_lines":[2],"missing_lines":[missing],"excluded_lines":[1]}}});
        fs::write(root.join("coverage.json"), data.to_string()).unwrap();
        let report = run(
            root,
            &[
                "a.py",
                "--coverage",
                "coverage.json",
                "--health-model",
                "v3-language",
            ],
            exit,
        );
        if exit == 0 {
            let f = &report["files"][0]["functions"][0];
            assert_eq!(f["line_coverage"], 50.0);
            assert_eq!(f["statement_coverage"], Value::Null);
            assert_eq!(f["crap"], 2.5);
        }
    }
}

#[test]
fn one_scan_can_require_coverage_across_all_five_languages() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for name in ["sign.js", "hello.ts", "label.py", "sum.go", "clamp.rs"] {
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("examples/mixed")
                .join(name),
            root.join(name),
        )
        .unwrap();
    }
    fs::write(root.join("p.toml"), "max_crap=3").unwrap();
    fs::write(root.join("istanbul.json"),r#"{"sign.js":{"statementMap":{"0":{"start":{"line":1}}},"s":{"0":1}},"hello.ts":{"statementMap":{"0":{"start":{"line":2}}},"s":{"0":1}}}"#).unwrap();
    fs::write(
        root.join("py.json"),
        r#"{"files":{"label.py":{"executed_lines":[2],"missing_lines":[]}}}"#,
    )
    .unwrap();
    fs::write(root.join("go.out"), "mode: count\nsum.go:3.24,4.22 1 4\n").unwrap();
    fs::write(
        root.join("rust.info"),
        "SF:clamp.rs\nDA:2,1\nend_of_record\n",
    )
    .unwrap();
    let mut args = vec![
        ".",
        "--config",
        "p.toml",
        "--health-model",
        "v3-language",
        "--coverage",
        "istanbul.json",
        "--coverage",
        "go.out",
        "--coverage",
        "py.json",
        "--lcov",
        "rust.info",
    ];
    let result = run(root, &args, 0);
    assert_eq!(result["summary"]["functions_with_coverage"], 5);
    for file in result["files"].as_array().unwrap() {
        let f = &file["functions"][0];
        assert_eq!(f["crap"].as_f64(), f["cyclomatic"].as_f64());
    }
    args.extend(["--coverage", "extra.info"]);
    for source in ["sign.js", "missing.rs"] {
        fs::write(root.join("extra.info"), format!("SF:{source}\nDA:1,1\n")).unwrap();
        run(root, &args, 2);
    }
}

#[test]
fn grammar_retry_keeps_offsets_imports_and_function_bodies() {
    let dir = tempdir().unwrap();
    let ts = "export type * from './api';\r\ninterface Get {\r\n  <A>(x: A): A\r\n  <B>(y: B): B\r\n}\r\nexport function get(x: number) { return x; }";
    let rs = "macro_rules! accept { ($) => {1}; (~) => {2}; }\nfn value() -> i32 { accept!(~) }";
    fs::write(dir.path().join("types.ts"), ts).unwrap();
    fs::write(dir.path().join("tokens.rs"), rs).unwrap();
    let result = run(dir.path(), &[".", "--health-model", "v3-language"], 0);
    let files = result["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    let rust = &files[0];
    assert_eq!(rust["syntax_adaptations"][0], "rust_macro_punctuation");
    assert_eq!(rust["functions"][0]["line"], 2);
    let typescript = &files[1];
    assert_eq!(
        typescript["syntax_adaptations"].as_array().unwrap().len(),
        2
    );
    assert_eq!(typescript["imports"][0], "./api");
    assert_eq!(typescript["functions"][0]["line"], 6);
    assert_eq!(typescript["functions"][0]["name"], "get");
    assert_eq!(typescript["functions"][0]["parameters"], 1);
    assert_eq!(fs::read_to_string(dir.path().join("types.ts")).unwrap(), ts);
}

#[test]
fn grammar_retry_cannot_cover_up_other_errors() {
    let dir = tempdir().unwrap();
    for (name, code) in [
        ("fail.ts", "export type * from './a'; function bad( {"),
        (
            "broken.ts",
            "interface A {\n  <T>(x:T): T\n  <U>(: U): U\n}",
        ),
        ("bad.rs", "fn bad() { call!(~); let x = ; }"),
        ("tilde.rs", "fn f() { let x = ~3; }"),
    ] {
        fs::write(dir.path().join(name), code).unwrap();
        let report = run(dir.path(), &[name], 2);
        assert!(report["errors"][0].as_str().unwrap().starts_with(name));
    }
}

#[test]
fn same_review_boundary_and_evidence_in_all_five_languages() {
    let dir = tempdir().unwrap();
    let cases = [
        (
            "condition.js",
            "function check(x) {\n  if (x) { return 1; } else { return 1; }\n}",
        ),
        (
            "condition.ts",
            "function check(x: boolean) {\n  if (x) { return 1; } else { return 1; }\n}",
        ),
        (
            "condition.go",
            "package p\nfunc check(x bool) int { if x { return 1 } else { return 1 } }",
        ),
        (
            "condition.py",
            "def check(x):\n    if x: return 1\n    else: return 1\n",
        ),
        (
            "condition.rs",
            "fn check(x: bool) -> i32 {\n  if x { return 1; } else { return 1; }\n}",
        ),
    ];
    for (name, code) in cases {
        fs::write(dir.path().join(name), code).unwrap();
    }
    let report = run(dir.path(), &[".", "--health-model", "v3-language"], 1);
    assert_eq!(report["summary"]["flagged_functions"], 5);
    assert_eq!(report["findings"].as_array().unwrap().len(), 5);
    for finding in report["findings"].as_array().unwrap() {
        assert_eq!(finding["metric"], "identical_branches");
        assert_eq!(finding["line"], 2);
    }
    for (name, code) in cases {
        fs::write(
            dir.path().join(name),
            code.replacen("return 1", "return 2", 1),
        )
        .unwrap();
    }
    let changed = run(dir.path(), &[".", "--health-model", "v3-language"], 0);
    assert_eq!(changed["summary"]["functions"], 5);
    assert_eq!(changed["summary"]["flagged_functions"], 0);
}

#[test]
fn compatibility_keeps_jsx_and_original_macro_text_separate() {
    let dir = tempdir().unwrap();
    let jsx =
        "export type * from './types';\nexport function Card(){ return (\n  <span>yes</span>\n); }";
    fs::write(dir.path().join("card.tsx"), jsx).unwrap();
    let report = run(dir.path(), &["card.tsx"], 0);
    assert_eq!(report["files"][0]["functions"][0]["name"], "Card");
    let tilde = crapy::measure_source("m.rs", "fn f() { lookup!(~); }").unwrap();
    let at = crapy::measure_source("m.rs", "fn f() { lookup!(@); }").unwrap();
    assert!(at.syntax_adaptations.is_empty());
    assert_ne!(
        tilde.functions[0].body_fingerprint(),
        at.functions[0].body_fingerprint()
    );
}

#[test]
fn rust_repetition_spacing_keeps_the_original_file_and_function_lines() {
    let dir = tempdir().unwrap();
    let source =
        "macro_rules! say { ($ ( $  a:tt )*) => { $( $\ta )* } }\r\nfn ok() -> u8 { say!(1) }";
    let path = dir.path().join("sample.rs");
    fs::write(&path, source).unwrap();
    let report = run(dir.path(), &["sample.rs"], 0);
    let file = &report["files"][0];
    assert_eq!(file["syntax_adaptations"][0], "rust_macro_spacing");
    assert_eq!(file["functions"][0]["line"], 2);
    assert_eq!(file["functions"][0]["name"], "ok");
    assert_eq!(fs::read_to_string(path).unwrap(), source);
    let broken = format!("{source}\nfn bad() {{ let n = ; }}");
    assert!(crapy::measure_source("bad.rs", &broken).is_err());
    assert!(crapy::measure_source("bad.rs", "fn bad() { let n = $ x; }").is_err());
}

#[test]
fn redundant_wrapper_only_adds_a_diagnostic() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let args = ["a.js", "--config", "policy.toml"];
    let policy = root.join("policy.toml");
    fs::write(
        root.join("a.js"),
        "const sum = require('./sum');\nconst total = (a, b) => sum(a, b);\nshow(total(1, 2));",
    )
    .unwrap();
    for (limits, exit) in [("", 0), ("parameters = 1", 1)] {
        fs::write(&policy, limits).unwrap();
        let plain = run(root, &args, exit);
        fs::write(
            &policy,
            format!("{limits}\n[rules]\nredundant_wrapper = 'warn'"),
        )
        .unwrap();
        let mut warned = run(root, &args, exit);
        let hits = warned
            .as_object_mut()
            .unwrap()
            .remove("diagnostics")
            .unwrap();
        assert_eq!(hits.as_array().unwrap().len(), 1);
        assert_eq!(hits[0]["rule"], "redundant_wrapper");
        assert_eq!(hits[0]["line"], 2);
        warned["policy"].as_object_mut().unwrap().remove("rules");
        assert_eq!(warned, plain);
    }
}

#[test]
fn advisory_limits_leave_verdict_findings_and_scores_unchanged() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("a.js"),
        "function sum(a,b,c,d) { return a+b+c+d; }",
    )
    .unwrap();
    fs::write(
        root.join("warn.toml"),
        "[warn]\nparameters = 3\ncyclomatic = 1\n",
    )
    .unwrap();
    for model in ["v1", "v2", "v3", "v3-language"] {
        let mut baseline = run(root, &["a.js", "--health-model", model], 0);
        assert_eq!(baseline["warnings"], serde_json::json!([]));
        baseline.as_object_mut().unwrap().remove("warnings");
        baseline["policy"].as_object_mut().unwrap().remove("warn");
        let mut report = run(
            root,
            &["a.js", "--health-model", model, "--config", "warn.toml"],
            0,
        );
        let warnings = report.as_object_mut().unwrap().remove("warnings").unwrap();
        assert_eq!(warnings.as_array().unwrap().len(), 1);
        assert_eq!(warnings[0]["metric"], "parameters");
        assert_eq!(warnings[0]["value"], 4.0);
        assert_eq!(warnings[0]["limit"], 3.0);
        assert_eq!(warnings[0]["line"], 1);
        assert_eq!(warnings[0]["function"], "sum");
        assert_eq!(report["policy"]["warn"]["parameters"], 3);
        report["policy"].as_object_mut().unwrap().remove("warn");
        assert_eq!(report, baseline);
    }
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(["a.js", "--config", "warn.toml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("Warning  a.js:1 sum  parameters 4.00 (max 3)")
    );
}

#[test]
fn advisory_limits_only_report_passing_functions() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.py"), "def f(a,b,c,d):\n    return a\n").unwrap();
    let policy = root.join("config.toml");
    let args = ["a.py", "--config", "config.toml"];
    for config in ["parameters = 3", "exits = 0"] {
        fs::write(&policy, format!("{config}\n[warn]\nparameters = 2")).unwrap();
        let report = run(root, &args, 1);
        assert_eq!(report["warnings"], serde_json::json!([]));
        assert_eq!(report["summary"]["flagged_functions"], 1);
    }
    fs::write(&policy, "max_crap = 20\n[warn]\nparameters = 2").unwrap();
    assert_eq!(run(root, &args, 2)["warnings"], serde_json::json!([]));
    for bad in ["parameters = 5", "parameters = 6", "typo = 1", "exits = 1"] {
        fs::write(&policy, format!("parameters = 5\n[warn]\n{bad}")).unwrap();
        let report = run(root, &args, 2);
        assert!(report["errors"][0].as_str().unwrap().contains("warn"));
    }
}

#[test]
fn language_length_warnings_override_only_length_and_include_tsx() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let code = "function f(a, b) {\n  if (a) return b;\n  return a;\n}\n";
    for ext in ["js", "ts", "tsx"] {
        fs::write(root.join(format!("f.{ext}")), code).unwrap();
    }
    let baseline = run(root, &["."], 0);
    let lines = baseline["files"][0]["functions"][0]["code_lines"]
        .as_u64()
        .unwrap();
    assert!(lines > 1);
    let policy = root.join("rules.toml");
    let rules = format!(
        "[warn]\ncode_lines = 0\nparameters = 1\n\
         [length_warnings]\njavascript = {{code_lines = {lines}}}\n\
         typescript = {{code_lines = 1, min_cyclomatic = 2, min_cognitive = 1, min_nesting = 1}}"
    );
    fs::write(&policy, rules).unwrap();
    let report = run(root, &[".", "--config", "rules.toml"], 0);
    assert_eq!(report["files"], baseline["files"]);
    assert_eq!(report["summary"], baseline["summary"]);
    let warnings = report["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 5);
    for file in ["f.ts", "f.tsx"] {
        assert!(
            warnings
                .iter()
                .any(|w| w["file"] == file && w["metric"] == "code_lines" && w["limit"] == 1.0)
        );
    }
    assert_eq!(
        warnings
            .iter()
            .filter(|w| w["metric"] == "parameters")
            .count(),
        3
    );
    for key in ["min_cyclomatic", "min_cognitive", "min_nesting"] {
        let config = format!(
            "[warn]\ncode_lines = 0\n[length_warnings]\njavascript = {{code_lines = 1, {key} = 3}}"
        );
        fs::write(&policy, config).unwrap();
        assert_eq!(
            run(root, &["f.js", "--config", "rules.toml"], 0)["warnings"],
            serde_json::json!([])
        );
    }
}

#[test]
fn language_length_rules_reject_typos_and_impossible_thresholds() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.py"), "def f(a):\n    return a\n").unwrap();
    for invalid in [
        "py = {code_lines = 40}",
        "python = {code_lines = 60}",
        "python = {code_lines = 40, min_depth = 3}",
        "python = {code_lines = 40, min_cognitive = 16}",
    ] {
        fs::write(
            root.join("config.toml"),
            format!("code_lines = 60\ncognitive = 15\n[length_warnings]\n{invalid}"),
        )
        .unwrap();
        run(root, &["a.py", "--config", "config.toml"], 2);
    }
}

fn cr006_git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "core.hooksPath=/dev/null", "-c", "user.name=Fixture"])
        .args(["-c", "user.email=fixture@example.invalid"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

fn cr006_repo() -> tempfile::TempDir {
    let repo = tempdir().unwrap();
    let root = repo.path();
    cr006_git(root, &["init", "--template="]);
    fs::write(
        root.join("cost.ts"),
        "export function cost(a: number, b: number, c: number, d: number, e: number, f: number) {\n  return a + b + c + d + e + f;\n}\n",
    )
    .unwrap();
    cr006_git(root, &["add", "."]);
    cr006_git(root, &["commit", "-m", "base"]);
    repo
}

#[test]
fn cr006_diff_reports_candidate_and_comparison_and_keeps_unchanged_debt_at_one() {
    let repo = cr006_repo();
    let root = repo.path();
    let plain = run(root, &[".", "--config", STRICT], 1);
    assert!(plain.get("mode").is_none() && plain.get("comparison").is_none());
    for flag in ["--diff", "--diff=HEAD"] {
        let diff = run(root, &[".", flag, "--config", STRICT], 1);
        assert_eq!(diff["mode"], "diff");
        assert_eq!(diff["candidate"], plain);
        assert_eq!(diff["comparison"]["candidate_verdict"], "review");
        assert_eq!(diff["comparison"]["verdict"], "continue");
    }
    assert_eq!(run(root, &[".", "--config", STRICT], 1), plain);
    let status = Command::new("git")
        .current_dir(root)
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    assert!(status.stdout.is_empty());
}

#[test]
fn cr006_diff_invalid_base_returns_two() {
    let repo = cr006_repo();
    let root = repo.path();
    let missing = run(root, &[".", "--diff=no-such-ref"], 2);
    assert_eq!(missing["verdict"], "unverified");
    assert!(missing["errors"][0].as_str().unwrap().contains("Git"));
    run(root, &[".", "--diff=--help"], 2);
}

#[cfg(unix)]
#[test]
fn cr006_diff_invalid_base_never_contacts_a_remote() {
    use std::os::unix::fs::PermissionsExt;
    let repo = cr006_repo();
    let root = repo.path();
    let remote = tempdir().unwrap();
    cr006_git(
        root,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    let shim = tempdir().unwrap();
    let log = shim.path().join("calls.log");
    let real = [
        "/usr/bin/git",
        "/usr/local/bin/git",
        "/opt/homebrew/bin/git",
    ]
    .into_iter()
    .find(|p| Path::new(p).exists())
    .expect("real git");
    let script = shim.path().join("git");
    let body = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\nexec '{real}' \"$@\"\n",
        log.display()
    );
    fs::write(&script, body).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        shim.path().display(),
        std::env::var("PATH").unwrap()
    );
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .env("PATH", path)
        .args(["--json", ".", "--diff=origin/missing"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let calls = fs::read_to_string(&log).expect("shim must observe git calls");
    assert!(calls.contains("rev-parse"), "detector inactive: {calls}");
    for word in ["fetch", "pull", "clone", "ls-remote", "remote update"] {
        assert!(!calls.contains(word), "network git call {word}: {calls}");
    }
}

fn cr007_cost(params: usize) -> String {
    let names = ["a", "b", "c", "d", "e", "f"];
    let list: Vec<String> = names[..params]
        .iter()
        .map(|n| format!("{n}: number"))
        .collect();
    format!(
        "export function cost({}) {{\n  return {};\n}}\n",
        list.join(", "),
        names[..params].join(" + ")
    )
}

fn cr007_repo() -> tempfile::TempDir {
    let repo = tempdir().unwrap();
    let root = repo.path();
    cr006_git(root, &["init", "--template="]);
    let shipping = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/review/shipping.ts");
    fs::copy(&shipping, root.join("shipping.ts")).unwrap();
    fs::write(root.join("cost.ts"), cr007_cost(5)).unwrap();
    cr006_git(root, &["add", "."]);
    cr006_git(root, &["commit", "-m", "base"]);
    repo
}

fn cr007_exits(root: &Path, ratchet_exit: i32) -> [Value; 3] {
    [
        run(root, &[".", "--config", STRICT], 1),
        run(root, &[".", "--config", STRICT, "--diff"], 1),
        run(
            root,
            &[".", "--config", STRICT, "--diff=HEAD", "--ratchet"],
            ratchet_exit,
        ),
    ]
}

#[test]
fn cr007_ratchet_exits_one_for_a_new_breach_and_zero_after_the_revert() {
    let repo = cr007_repo();
    let root = repo.path();
    fs::write(root.join("cost.ts"), cr007_cost(6)).unwrap();
    let [plain, diff, ratchet] = cr007_exits(root, 1);
    assert!(plain.get("mode").is_none());
    assert_eq!(diff["mode"], "diff");
    assert_eq!(ratchet["mode"], "ratchet");
    assert_eq!(ratchet["verdict"], "review");
    assert_eq!(ratchet["candidate"]["verdict"], "review");
    fs::write(root.join("cost.ts"), cr007_cost(5)).unwrap();
    let [_, diff, ratchet] = cr007_exits(root, 0);
    assert_eq!(diff["verdict"], "review");
    assert_eq!(ratchet["verdict"], "continue");
    assert_eq!(ratchet["candidate"]["verdict"], "review");
    assert_eq!(ratchet["comparison"]["verdict"], "continue");
}

#[test]
fn cr007_ratchet_without_diff_is_a_usage_error() {
    let repo = cr007_repo();
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(repo.path())
        .args([".", "--ratchet", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--diff"));
}

#[test]
fn cr007_ratchet_with_incomplete_inputs_is_unverified() {
    let repo = cr007_repo();
    let root = repo.path();
    run(root, &[".", "--diff=no-such-ref", "--ratchet"], 2);
    fs::write(root.join("broken.ts"), "export function (((\n").unwrap();
    let broken = run(root, &[".", "--diff", "--ratchet"], 2);
    assert_eq!(broken["mode"], "ratchet");
    let plain = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(tempdir().unwrap().path())
        .args([".", "--diff", "--ratchet"])
        .output()
        .unwrap();
    assert_eq!(plain.status.code(), Some(2));
}

const CR008_POLICY: &str = "max_crap = 6\n";

fn cr008_repo() -> tempfile::TempDir {
    let repo = tempdir().unwrap();
    let root = repo.path();
    cr006_git(root, &["init", "--template="]);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pull-requests");
    fs::copy(dir.join("discount.js"), root.join("discount.js")).unwrap();
    fs::write(root.join("p.toml"), CR008_POLICY).unwrap();
    cr006_git(root, &["add", "."]);
    cr006_git(root, &["commit", "-m", "base"]);
    let edited = fs::read_to_string(root.join("discount.js"))
        .unwrap()
        .replace("  return 0;", "  if (total > 50) return 5;\n  return 0;");
    fs::write(root.join("discount.js"), edited).unwrap();
    fs::write(
        root.join("base.info"),
        "SF:discount.js\nDA:2,3\nDA:3,2\nDA:4,1\nend_of_record\n",
    )
    .unwrap();
    fs::write(
        root.join("cand.info"),
        "SF:discount.js\nDA:2,1\nDA:3,0\nDA:4,0\nDA:5,0\nend_of_record\n",
    )
    .unwrap();
    repo
}

fn cr008_args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![".", "--diff", "--config", "p.toml"];
    args.extend_from_slice(extra);
    args
}

#[test]
fn cr008_base_and_candidate_coverage_stay_separate() {
    let repo = cr008_repo();
    let root = repo.path();
    let mut args = cr008_args(&["--coverage", "cand.info", "--base-coverage", "base.info"]);
    args.push("--ratchet");
    let out = run(root, &args, 1);
    let changes = out["comparison"]["changes"].as_array().unwrap();
    let crap = changes.iter().find(|c| c["metric"] == "crap").unwrap();
    assert_eq!(crap["before"], 3.0);
    assert!(crap["after"].as_f64().unwrap() > 6.0);
    assert_eq!(crap["worsened"], true);
}

#[test]
fn cr008_negative_control_swapped_reports_move_the_values() {
    let repo = cr008_repo();
    let root = repo.path();
    let mut args = cr008_args(&["--coverage", "base.info", "--base-coverage", "cand.info"]);
    args.push("--ratchet");
    let out = run(root, &args, 0);
    assert_eq!(out["comparison"]["base_verdict"], "review");
    assert_eq!(out["comparison"]["candidate_verdict"], "continue");
    let changes = out["comparison"]["changes"].as_array().unwrap();
    assert!(changes.iter().all(|c| c["worsened"] == false));
}

#[test]
fn cr008_missing_evidence_on_either_side_is_unverified() {
    let repo = cr008_repo();
    let root = repo.path();
    for extra in [
        &["--coverage", "cand.info"][..],
        &["--base-coverage", "base.info"][..],
        &[][..],
    ] {
        let mut args = cr008_args(extra);
        args.push("--ratchet");
        run(root, &args, 2);
    }
    run(root, &[".", "--diff", "--ratchet"], 0);
}

#[test]
fn cr008_repeated_base_reports_each_contribute_without_candidate_leaks() {
    let repo = cr008_repo();
    let root = repo.path();
    let other = "export function other(a) {\n  if (a) return 1;\n  return 0;\n}\n";
    fs::write(root.join("other.js"), other).unwrap();
    cr006_git(root, &["add", "other.js"]);
    cr006_git(root, &["commit", "-m", "other"]);
    fs::write(
        root.join("other.js"),
        other.replace("return 0;", "return 0 + 0;"),
    )
    .unwrap();
    let report = |name: &str, hits: &str| {
        let text = format!("SF:other.js\nDA:2,1\nDA:3,{hits}\nend_of_record\n");
        fs::write(root.join(name), text).unwrap();
    };
    report("base2.info", "1");
    report("cand2.info", "0");
    let mut args = cr008_args(&[
        "--coverage",
        "cand.info",
        "--coverage",
        "cand2.info",
        "--base-coverage",
        "base.info",
        "--base-coverage",
        "base2.info",
    ]);
    args.push("--ratchet");
    let out = run(root, &args, 1);
    let changes = out["comparison"]["changes"].as_array().unwrap();
    let crap = |function: &str| {
        changes
            .iter()
            .find(|c| c["metric"] == "crap" && c["function"] == function)
            .unwrap_or_else(|| panic!("no crap change for {function}"))
    };
    // Both base reports apply; neither candidate report reaches the base.
    assert_eq!(crap("discount")["before"], 3.0);
    assert_eq!(crap("other")["before"], 2.0);
    assert_eq!(crap("other")["after"], 2.5);
}

#[test]
fn cr008_rejects_ambiguous_or_misplaced_reports() {
    let repo = cr008_repo();
    let root = repo.path();
    let both = run(
        root,
        &cr008_args(&["--coverage", "cand.info", "--base-coverage", "./cand.info"]),
        2,
    );
    assert!(both["errors"][0].as_str().unwrap().contains("both"));
    fs::write(
        root.join("dup.info"),
        "SF:discount.js\nDA:2,1\nend_of_record\n",
    )
    .unwrap();
    fs::write(
        root.join("other.info"),
        "SF:other.js\nDA:2,1\nend_of_record\n",
    )
    .unwrap();
    for bad in ["dup.info", "other.info"] {
        let args = cr008_args(&[
            "--coverage",
            "cand.info",
            "--base-coverage",
            "base.info",
            "--base-coverage",
            bad,
        ]);
        run(root, &args, 2);
    }
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args([".", "--base-coverage", "base.info", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--diff"));
}

#[test]
fn cr064_v1_scores_use_configured_limits_and_fall_back_to_strict() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.js"), "function f(a,b,c,d,e,f) { return a; }").unwrap();
    let default = run(root, &["a.js", "--health-model", "v1"], 0);
    assert_eq!(default["files"][0]["functions"][0]["structural_health"], 97);
    assert_eq!(default["warnings"][0]["metric"], "parameters");

    fs::write(
        root.join("limits.toml"),
        "parameters = 7\ncognitive = 14\ncyclomatic = 10\nmax_boolean_operators = 2",
    )
    .unwrap();
    let custom = run(
        root,
        &["a.js", "--health-model", "v1", "--config", "limits.toml"],
        0,
    );
    assert_eq!(custom["files"][0]["functions"][0]["structural_health"], 100);
    assert_eq!(
        custom["policy"]["warn"],
        serde_json::json!({"parameters": 5})
    );
    assert_eq!(custom["warnings"], default["warnings"]);
}

#[test]
fn cr064_ratchet_preserves_both_line_counts_when_the_exemption_ends() {
    let repo = tempdir().unwrap();
    let root = repo.path();
    cr006_git(root, &["init", "--template="]);
    let path = root.join("a.js");
    let calls = "  b();\n".repeat(75);
    let branches = "  if (a) b();\n".repeat(5);
    let prefix = format!("function f(a) {{\n{calls}{branches}");
    fs::write(&path, format!("{prefix}  b();\n  b();\n}}\n")).unwrap();
    cr006_git(root, &["add", "a.js"]);
    cr006_git(root, &["commit", "-m", "Record the exempt function"]);
    fs::write(path, format!("{prefix}  if (a) b();\n}}\n")).unwrap();
    let report = run(root, &[".", "--diff=HEAD", "--ratchet"], 1);
    let comparison = &report["comparison"];
    assert_eq!(comparison["base_verdict"], "continue");
    assert_eq!(comparison["candidate_verdict"], "review");
    assert_eq!(report["candidate"]["findings"][0]["metric"], "code_lines");
    let mut worsened = Vec::new();
    for change in comparison["changes"].as_array().unwrap() {
        if change["worsened"] == true {
            worsened.push(change);
        }
    }
    assert_eq!(worsened.len(), 1);
    assert_eq!(worsened[0]["metric"], "code_lines");
    assert_eq!(worsened[0]["before"], 84);
    assert_eq!(worsened[0]["after"], 83);
}

#[test]
fn cr065_same_name_functions_keep_their_own_metrics_and_evidence() {
    let dir = tempdir().unwrap();
    let code = "class A { cost(a,b,c,d,e,f) {
  return a && b && c && d && e;
} }
class B { cost(a,b,c,d,e,f,g) { return a; } }
";
    fs::write(dir.path().join("cost.js"), code).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(dir.path())
        .arg(".")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.matches("Warning  cost.js:").count(), 2, "{text}");
    assert!(text.contains("Warning  cost.js:1 cost  parameters 6.00 (max 5)  max_boolean_operators 4.00 (max 3) at line 2"), "{text}");
    assert!(
        text.contains("Warning  cost.js:4 cost  parameters 7.00 (max 5)\n"),
        "{text}"
    );
}

#[test]
fn cr065_diff_points_to_the_worsened_condition() {
    let repo = cr006_repo();
    let root = repo.path();
    let code = "export function cost(a: number) {
  if (a) { return a; } else { return a; }
}
";
    fs::write(root.join("cost.ts"), code).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args([".", "--diff=HEAD", "--ratchet"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert_eq!(text.matches("cost.ts:").count(), 1, "{text}");
    assert!(text.contains("cost.ts:2 cost"), "{text}");
    assert!(
        text.contains("identical_branches 0 -> 1 (limit 0)"),
        "{text}"
    );
}

#[test]
fn orphan_candidates_need_real_exports_and_leave_review_unchanged() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for (name, code) in [
        ("read.js", "const value = module.exports;"),
        ("empty.ts", "export { /* empty */ };"),
        (
            "literal.js",
            "const text = 'exports.x = 1'; // export default x",
        ),
        ("named.ts", "const x = 1; export { x };"),
        (
            "fn.cjs",
            "exports.run = function run(a, b) { return a + b; };",
        ),
    ] {
        fs::write(root.join(name), code).unwrap();
    }
    fs::write(root.join("p.toml"), "parameters = 1").unwrap();
    let plain = run(root, &[".", "--config", "p.toml"], 1);
    let context = run(root, &[".", "--config", "p.toml", "--context"], 1);
    assert_eq!(
        context["modules"]["possible_orphans"],
        serde_json::json!(["fn.cjs", "named.ts"])
    );
    for field in ["files", "verdict", "findings", "warnings", "errors"] {
        assert_eq!(context[field], plain[field]);
    }
}

#[test]
fn orphan_search_respects_ignore_rules_size_binary_content_and_name_boundaries() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("café.ts"), "export function run() {}").unwrap();
    fs::write(root.join("old.name.ts"), "export default 1;").unwrap();
    fs::write(
        root.join("page.html"),
        "écafé café2 café$ $café café- café_ old.nameX",
    )
    .unwrap();
    fs::write(root.join(".gitignore"), "ignored.txt").unwrap();
    fs::write(root.join("ignored.txt"), "café").unwrap();
    fs::write(root.join("README.md"), "Use import() or require().").unwrap();
    fs::write(root.join("binary.dat"), "café\0").unwrap();
    fs::write(
        root.join("large.txt"),
        format!("café{}", " ".repeat(2 * 1024 * 1024)),
    )
    .unwrap();
    let report = run(root, &[".", "--context"], 0);
    assert_eq!(
        report["modules"]["possible_orphans"],
        serde_json::json!(["café.ts", "old.name.ts"])
    );
    fs::write(root.join("page.html"), "src/old.name.js café").unwrap();
    let report = run(root, &[".", "--context"], 0);
    assert!(report["modules"].get("possible_orphans").is_none());
}

#[test]
fn computed_paths_outside_the_scan_resolve_from_the_caller() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join(".git"), "gitdir: elsewhere").unwrap();
    fs::create_dir(root.join("ui")).unwrap();
    fs::write(
        root.join("ui/View.vue"),
        "import(/* chunk */ '../src/parts/' + id)",
    )
    .unwrap();
    for folder in ["parts/deep", "parts-old", "app"] {
        let path = root.join("src").join(folder);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("item.js"), "export function render() {}").unwrap();
    }
    let report = run(root, &["src", "--context"], 0);
    assert_eq!(
        report["modules"]["possible_orphans"],
        serde_json::json!(["parts-old/item.js"])
    );
}

#[test]
fn unavailable_source_keeps_the_same_unverified_verdict_with_context() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("broken.ts"), "function bad( {").unwrap();
    fs::write(root.join("old.js"), "export function run() {}").unwrap();
    let plain = run(root, &["."], 2);
    let context = run(root, &[".", "--context"], 2);
    assert_eq!(context["errors"], plain["errors"]);
    assert_eq!(context["files"], plain["files"]);
    assert_eq!(
        context["modules"]["possible_orphans"],
        serde_json::json!(["old.js"])
    );
}

#[cfg(unix)]
#[test]
fn unreadable_project_text_suppresses_every_orphan() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("old.js"), "export function run() {}").unwrap();
    fs::write(root.join("other.ts"), "export default 1;").unwrap();
    let reference = root.join("references.html");
    fs::write(&reference, "").unwrap();
    let before = run(root, &[".", "--context"], 0);
    assert_eq!(
        before["modules"]["possible_orphans"],
        serde_json::json!(["old.js", "other.ts"])
    );
    fs::set_permissions(&reference, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&reference).is_err() {
        let after = run(root, &[".", "--context"], 0);
        assert!(after["modules"].get("possible_orphans").is_none());
        assert_eq!(before["errors"], after["errors"]);
    }
}
