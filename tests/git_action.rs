//! Purpose: Test pull request comments and demo scans for the GitHub Action.
//! Invariants: Tests read the repository's Action and run its comment script with a stand-in for gh.
//! The Action supports Linux and macOS runners, so Windows skips this file.
//! Verify: cargo test --locked --test git_action
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "core.hooksPath=/dev/null", "-c", "user.name=Fixture"])
        .args(["-c", "user.email=fixture@example.invalid"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    String::from_utf8(output.stdout).unwrap().trim().into()
}

fn fixture() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "--template="]);
    repo
}

const FIVE: &str = "function cost(a,b,c,d,e) {\n  return a;\n}\n";
const SIX: &str = "function cost(a,b,c,d,e,f) {\n  return a;\n}\n";

fn commit_file(root: &Path, name: &str, body: &str) {
    fs::write(root.join(name), body).unwrap();
    git(root, &["add", name]);
    git(root, &["commit", "-m", name]);
}

const STRICT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/strict.toml");

fn crapy(root: &Path, args: &[&str]) -> (serde_json::Value, i32) {
    let output = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(root)
        .args(["--json", "--config", STRICT])
        .args(args)
        .output()
        .unwrap();
    let json = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}"));
    (json, output.status.code().unwrap())
}

fn crapy_raw(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_crapy"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn comparable(json: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "mode": json["mode"],
        "verdict": json["verdict"],
        "errors": json["errors"],
        "changes": json["comparison"]["changes"],
        "comparison": json["comparison"]["verdict"],
    })
}

const FAKE_GH: &str = r#"#!/bin/sh
echo "$*" >> "$GH_LOG"
case "$*" in
  *--input*) cat > "$GH_BODY" ;;
  *--paginate*) [ -f "$GH_COMMENTS" ] && cat "$GH_COMMENTS" ;;
esac
exit 0
"#;

struct Comment {
    dir: tempfile::TempDir,
}

impl Comment {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let gh = dir.path().join("gh");
        fs::write(&gh, FAKE_GH).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let event = serde_json::json!({"pull_request": {"number": 7, "head": {"sha": "abc1234"}}});
        fs::write(dir.path().join("event.json"), event.to_string()).unwrap();
        Comment { dir }
    }

    fn file(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(name)
    }

    /// Runs the real comment script against a stand-in `gh` and returns the
    /// body it wrote, if any.
    fn run(&self, checkout: &Path, report: &Path, existing: Option<&str>) -> Option<String> {
        let _ = fs::remove_file(self.file("body"));
        match existing {
            Some(body) => {
                let line = serde_json::json!([1, body]).to_string();
                fs::write(self.file("comments"), line + "\n").unwrap();
            }
            None => {
                let _ = fs::remove_file(self.file("comments"));
            }
        }
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/scripts/comment.py");
        let path = format!(
            "{}:{}",
            self.dir.path().display(),
            std::env::var("PATH").unwrap()
        );
        let output = Command::new("python3")
            .current_dir(checkout)
            .env_clear()
            .env("PATH", path)
            .env("GITHUB_REPOSITORY", "owner/repo")
            .env("GITHUB_SERVER_URL", "https://github.example")
            .env("GITHUB_RUN_ID", "9")
            .env("GITHUB_EVENT_PATH", self.file("event.json"))
            .env("INPUT_PATH", ".")
            .env("INPUT_COMMENT", "per-commit")
            .env("REPORT", report)
            .env("GH_LOG", self.file("log"))
            .env("GH_BODY", self.file("body"))
            .env("GH_COMMENTS", self.file("comments"))
            .args(["-I", script.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let raw = fs::read_to_string(self.file("body")).ok()?;
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        Some(json["body"].as_str().unwrap().to_string())
    }

    fn log(&self) -> String {
        fs::read_to_string(self.file("log")).unwrap_or_default()
    }
}

fn comment_step_condition(action: &str) -> String {
    let start = action
        .find("name: Post the CRAPy report on the pull request")
        .expect("comment step");
    let rest = &action[start..];
    let rest = &rest[rest.find("if: >-").expect("comment step has an if") + 6..];
    let end = rest.find("shell:").unwrap();
    rest[..end].split_whitespace().collect::<Vec<_>>().join(" ")
}

fn eval_condition(condition: &str, ctx: &[(&str, String)], cancelled: bool) -> bool {
    let inner = condition
        .trim()
        .strip_prefix("${{")
        .and_then(|c| c.strip_suffix("}}"))
        .expect("expression")
        .trim();
    let value = |operand: &str| -> String {
        let operand = operand.trim();
        if let Some(lit) = operand
            .strip_prefix('\'')
            .and_then(|o| o.strip_suffix('\''))
        {
            return lit.to_string();
        }
        ctx.iter()
            .find(|(k, _)| *k == operand)
            .unwrap_or_else(|| panic!("unknown context {operand}"))
            .1
            .clone()
    };
    inner.split("&&").all(|clause| {
        let clause = clause.trim();
        if clause == "!cancelled()" {
            return !cancelled;
        }
        if let Some((l, r)) = clause.split_once("!=") {
            return value(l) != value(r);
        }
        let (l, r) = clause.split_once("==").expect("clause");
        value(l) == value(r)
    })
}

#[test]
fn cr010_comment_state_never_decides_the_check() {
    let repo = fixture();
    let root = repo.path();
    commit_file(root, "a.ts", FIVE);
    fs::write(root.join("a.ts"), SIX).unwrap();
    let (first, first_code) = crapy(root, &["--diff", "--ratchet"]);
    assert_eq!(first_code, 1);

    // Fork gate: GitHub evaluates the `if:` of the comment step, so read it
    // from action.yml and evaluate it for a same-repo and a fork event.
    let action =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("action.yml")).unwrap();
    let condition = comment_step_condition(&action);
    let ctx = |head: &str| -> Vec<(&'static str, String)> {
        vec![
            ("steps.check.outputs.report", "/tmp/report.json".into()),
            ("inputs.comment", "true".into()),
            ("github.event_name", "pull_request".into()),
            ("github.event.pull_request.head.repo.full_name", head.into()),
            ("github.repository", "acme/app".into()),
            ("github.actor", "dev".into()),
        ]
    };
    assert!(eval_condition(&condition, &ctx("acme/app"), false));
    assert!(!eval_condition(&condition, &ctx("fork/app"), false));
    // The check step has no `if:`: it runs on the fork and decides the same.
    let (fork, fork_code) = crapy(root, &["--diff", "--ratchet"]);
    assert_eq!(fork_code, first_code);
    assert_eq!(comparable(&fork), comparable(&first));
    let gate = Comment::new();

    // The report the Action publishes comes from the plain full scan.
    let report = gate.file("report.json");
    let plain = crapy_raw(root, &["--json", ".", "--config", STRICT]);
    assert_eq!(plain.status.code(), Some(1));
    fs::write(&report, &plain.stdout).unwrap();

    // First run writes, a rerun updates the same comment.
    let posted = gate
        .run(root, &report, None)
        .expect("first run posts a comment");
    assert!(gate.log().contains("--method POST"));
    let again = gate
        .run(root, &report, Some(&posted))
        .expect("rerun updates the comment");
    assert!(gate.log().contains("--method PATCH"));
    assert!(again.contains("<!-- crapy-metrics-v1 "));
    let (rerun, rerun_code) = crapy(root, &["--diff", "--ratchet"]);
    assert_eq!(rerun_code, first_code);
    assert_eq!(comparable(&rerun), comparable(&first));

    // Truncated comment: the hidden state is cut off. The comment is rewritten
    // with complete state and the check does not change.
    let head = posted.rsplit_once('\n').unwrap().0;
    let cut = format!("{head}\n<!-- crapy-metrics-v1 [{{\"sha\":\"ab");
    let healed = gate
        .run(root, &report, Some(&cut))
        .expect("truncated comment is rewritten");
    assert!(healed.trim_end().ends_with(" -->"));
    assert!(!healed.contains("\"sha\":\"ab\n"));
    let (after, after_code) = crapy(root, &["--diff", "--ratchet"]);
    assert_eq!(after_code, first_code);
    assert_eq!(comparable(&after), comparable(&first));

    // Negative control: a source fix changes the decision, a comment cannot.
    fs::write(root.join("a.ts"), FIVE).unwrap();
    let (fixed, fixed_code) = crapy(root, &["--diff", "--ratchet"]);
    assert_eq!(fixed_code, 0);
    assert_eq!(fixed["verdict"], "continue");
}

fn demo_scenarios() -> [(&'static str, Vec<String>, i32, &'static str); 6] {
    let pr = "examples/pull-requests";
    [
        (
            "typescript",
            vec!["examples/review/shipping.ts".into()],
            1,
            "review",
        ),
        (
            "javascript",
            vec![
                format!("{pr}/discount.js"),
                "--coverage".into(),
                format!("{pr}/discount.info"),
                "--config".into(),
                format!("{pr}/risk.toml"),
            ],
            0,
            "continue",
        ),
        (
            "go",
            vec![
                format!("{pr}/shipping.go"),
                "--config".into(),
                "examples/advisory.toml".into(),
            ],
            0,
            "continue",
        ),
        ("python", vec![format!("{pr}/invoice.py")], 0, "continue"),
        (
            "rust",
            vec![
                format!("{pr}/stock.rs"),
                "--coverage".into(),
                format!("{pr}/stock.info"),
                "--config".into(),
                format!("{pr}/risk.toml"),
            ],
            0,
            "continue",
        ),
        (
            "cycle",
            vec![format!("{pr}/modules"), "--context".into()],
            0,
            "continue",
        ),
    ]
}

#[test]
fn cr010_action_release_is_unchanged_and_demos_run_without_flags() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let action = fs::read_to_string(manifest.join("action.yml")).unwrap();
    for word in ["--diff", "--ratchet", "--base-coverage"] {
        assert!(!action.contains(word), "action.yml must not use {word}");
    }

    for (name, args, code, verdict) in demo_scenarios() {
        for arg in args.iter().filter(|a| a.contains('/')) {
            assert!(manifest.join(arg).exists(), "{name}: missing fixture {arg}");
        }
        let mut full = vec!["--json"];
        full.extend(args.iter().map(String::as_str));
        let output = crapy_raw(manifest, &full);
        let json: serde_json::Value =
            serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{name}: {output:?}"));
        assert_eq!(json["verdict"], verdict, "{name}");
        assert_eq!(output.status.code(), Some(code), "{name}");
        assert!(
            json.get("mode").is_none() && json.get("comparison").is_none(),
            "{name}"
        );
    }

    // Negative control: a missing fixture is an error, never a pass.
    let output = crapy_raw(manifest, &["--json", "examples/pull-requests/absent.js"]);
    assert_ne!(output.status.code(), Some(0));
}
