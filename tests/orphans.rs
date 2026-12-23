//! Purpose: Test the list of modules that no other file imports or names.
//! Invariants: The list never changes a verdict. Any mention elsewhere in the project protects a module.
//! Verify: cargo test --locked --test orphans

use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::{TempDir, tempdir};

const MODULE: &str = "export function run(a) { return a; }\n";

fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn crapy(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{args:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn json(root: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&crapy(root, args)).unwrap()
}

/// Reports write paths with the separator of the system they run on.
fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

fn orphans(files: &[(&str, &str)]) -> Value {
    let dir = project(files);
    json(dir.path(), &[".", "--context", "--json"])["modules"]["possible_orphans"].take()
}

#[test]
fn cr030_a_module_nobody_imports_or_names_is_a_possible_orphan() {
    let dir = project(&[
        (
            "src/index.js",
            "import { run } from './used.js';\nexport { run };\n",
        ),
        ("src/used.js", MODULE),
        (
            "src/old-parser.ts",
            "// old-parser: kept for v1\nexport const parse = (a: string) => a.trim();\n",
        ),
        (
            "src/legacy.cjs",
            "module.exports = { run(a) { return a; } };\n",
        ),
    ]);
    let plain = json(dir.path(), &[".", "--json"]);
    let context = json(dir.path(), &[".", "--context", "--json"]);
    let expected = json!([native("src/legacy.cjs"), native("src/old-parser.ts")]);
    assert_eq!(context["modules"]["possible_orphans"], expected);
    assert!(plain.get("modules").is_none());
    for field in ["verdict", "files", "findings", "warnings"] {
        assert_eq!(plain[field], context[field], "{field}");
    }
    let text = crapy(dir.path(), &[".", "--context"]);
    assert!(
        text.contains(&native("Possible orphan  src/old-parser.ts")),
        "{text}"
    );
    assert!(!crapy(dir.path(), &["."]).contains("Possible orphan"));
}

#[test]
fn cr030_imports_and_mentions_in_any_file_protect_a_module() {
    let list = orphans(&[
        ("package.json", "{\"main\": \"lib/start.js\"}"),
        ("lib/start.js", MODULE),
        (
            "src/index.js",
            "export * from './shared.js';\nconst later = () => import('./lazy.js');\nconst alias = require('@/aliased');\nexport { later, alias };\n",
        ),
        ("src/shared.js", MODULE),
        ("src/lazy.js", MODULE),
        ("src/aliased.js", MODULE),
        ("src/widget.ts", MODULE),
        (
            "src/App.vue",
            "<script>import { run } from './widget'</script>\n",
        ),
        ("src/keyboard.js", MODULE),
        (
            "server.py",
            "def page(ui):\n    return ui.load('keyboard.js')\n",
        ),
        ("src/table/index.js", MODULE),
        ("src/unused.js", MODULE),
    ]);
    assert_eq!(list, json!([native("src/unused.js")]));
}

#[test]
fn cr030_part_of_a_longer_word_is_not_a_mention() {
    let list = orphans(&[
        (
            "src/index.js",
            "import './parser-new.js';\nexport const reparser = 'my_parser';\n",
        ),
        ("src/parser-new.js", MODULE),
        ("src/parser.js", MODULE),
    ]);
    assert_eq!(list, json!([native("src/parser.js")]));
}

#[test]
fn cr030_entry_points_and_files_without_exports_are_not_claimed() {
    let list = orphans(&[
        ("src/main.ts", MODULE),
        ("src/start.js", "run(1);\nfunction run(a) { return a; }\n"),
        (
            "tool.js",
            "#!/usr/bin/env node\nexport function run(a) { return a; }\n",
        ),
        ("vite.config.ts", MODULE),
        ("src/bill.test.js", MODULE),
        ("src/bill.stories.tsx", MODULE),
        ("test/helper.js", MODULE),
        ("scripts/build.mjs", MODULE),
        ("examples/demo.js", MODULE),
        ("src/pages/about.tsx", MODULE),
        ("src/routes/users.ts", MODULE),
        ("tools.py", "def run(a):\n    return a\n"),
    ]);
    assert_eq!(list, Value::Null, "an empty list is left out");
}

#[test]
fn cr030_a_computed_import_protects_the_folder_it_can_reach() {
    let list = orphans(&[
        (
            "src/index.js",
            "export const load = (name) => import(`./plugins/${name}.js`);\nexport const read = (name) => require('./locales/' + name);\n",
        ),
        ("src/plugins/chart.js", MODULE),
        ("src/locales/es/words.js", MODULE),
        ("src/other/lonely.js", MODULE),
        (
            "tasks/run.js",
            "export const load = (path) => import(path);\n",
        ),
        ("tasks/daily/clean.js", MODULE),
    ]);
    assert_eq!(list, json!([native("src/other/lonely.js")]));
}

#[test]
fn cr086_an_absolute_import_protects_only_its_subtree_in_a_partial_scan() {
    let dir = project(&[
        ("src/lang/locale-es/greeting.js", MODULE),
        ("src/lang-old/unused.js", MODULE),
    ]);
    fs::create_dir(dir.path().join(".git")).unwrap();
    let prefix = dir.path().join("src/lang/locale-");
    let loader = format!("const load = name => import({} + name);\n", json!(prefix));
    fs::write(dir.path().join("loader.js"), loader).unwrap();

    let report = json(dir.path(), &["src", "--context", "--json"]);
    assert_eq!(
        report["modules"]["possible_orphans"],
        json!([native("lang-old/unused.js")])
    );
}

#[cfg(unix)]
#[test]
fn cr086_the_filesystem_root_does_not_protect_the_callers_folder() {
    let list = orphans(&[
        (
            "src/loader.js",
            "const load = name => require('/' + name);\n",
        ),
        ("src/unused.js", MODULE),
    ]);
    assert_eq!(list, json!([native("src/unused.js")]));
}

#[test]
fn cr030_a_partial_scan_looks_at_the_whole_repository() {
    let dir = project(&[
        ("main.js", "import { run } from './src/api.js';\nrun(1);\n"),
        ("src/api.js", MODULE),
        ("src/unused.js", MODULE),
    ]);
    fs::create_dir(dir.path().join(".git")).unwrap();
    let report = json(dir.path(), &["src", "--context", "--json"]);
    assert_eq!(report["modules"]["possible_orphans"], json!(["unused.js"]));
    fs::remove_dir(dir.path().join(".git")).unwrap();
    let file = json(dir.path(), &["src/unused.js", "--context", "--json"]);
    assert_eq!(
        file["modules"]["possible_orphans"],
        Value::Null,
        "one file is no evidence"
    );
}
