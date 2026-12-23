//! Purpose: Proof of CR-014, written from the ticket before the templates: the Skill and the copyable
//!   AGENTS.md and CLAUDE.md recipes carry the agent instruction and a CLI check that needs no MCP.
//! Invariants: Each recipe's single `sh` block runs through bash with the built `crapy` first on PATH, in a
//!   throwaway Git repo and with an empty HOME, and must exit 0 on a passing edit, 1 on a failing edit and
//!   2 on incomplete evidence. Running a recipe never writes outside the fixture repo.
//! Verify: cargo test --locked --test agents cr014_

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const INSTRUCTION: &str = "Check the edited path against the base before and after your edit. Explain the first new violation at its evidence line. Fix the behavior, run the relevant tests and compare again. If the check is unverified, report the missing evidence. Do not relax the policy to pass.";
const TEMPLATES: [&str; 3] = [
    "examples/agents/SKILL.md",
    "examples/agents/AGENTS.md",
    "examples/agents/CLAUDE.md",
];
const COST: &str = "export function cost(a: number): number {\n  return a + 1;\n}\n";
const COST_FAILING: &str = "export function cost(a: number, b: boolean): number {\n  if (b) {\n    return a + 1;\n  } else {\n    return a + 1;\n  }\n}\n";
const COST_PASSING: &str =
    "export function cost(a: number, b: boolean): number {\n  return b ? a + 1 : a;\n}\n";

fn manifest() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(template: &str) -> String {
    fs::read_to_string(manifest().join(template))
        .unwrap_or_else(|e| panic!("missing {template}: {e}"))
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The bodies of the fenced blocks whose info string is exactly `sh`.
fn sh_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<Vec<&str>> = None;
    for line in text.lines() {
        let fence = line.trim_start();
        match current.as_mut() {
            None if fence.starts_with("```") => {
                current = (fence.trim_start_matches('`').trim() == "sh")
                    .then(Vec::new)
                    .or(Some(vec!["\u{0}"]));
            }
            Some(body) if fence.starts_with("```") => {
                if body.first() != Some(&"\u{0}") {
                    blocks.push(body.join("\n"));
                }
                current = None;
            }
            Some(body) => body.push(line),
            None => {}
        }
    }
    blocks
}

fn recipe(template: &str) -> String {
    let blocks = sh_blocks(&read(template));
    assert_eq!(
        blocks.len(),
        1,
        "{template} needs exactly one sh block with the CLI check: {blocks:?}"
    );
    blocks.into_iter().next().unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=proof",
            "-c",
            "user.email=proof@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// A repo whose base commit holds shipping.ts, as unchanged debt, and cost.ts.
fn repo(commit: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    fs::copy(
        manifest().join("examples/review/shipping.ts"),
        dir.path().join("shipping.ts"),
    )
    .unwrap();
    fs::write(dir.path().join("cost.ts"), COST).unwrap();
    if commit {
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "-qm", "base"]);
    }
    dir
}

/// Runs a recipe in `dir` with the built crapy first on PATH and an empty HOME; returns output and HOME.
fn run(script: &str, dir: &Path) -> (Output, tempfile::TempDir) {
    let home = tempfile::tempdir().unwrap();
    let bin: PathBuf = Path::new(env!("CARGO_BIN_EXE_crapy"))
        .parent()
        .unwrap()
        .into();
    let mut bash;
    if cfg!(windows) {
        // Plain `bash` can start the Windows Subsystem for Linux, which has no crapy.
        bash = Command::new(r"C:\Program Files\Git\bin\bash.exe");
        let path = std::env::var_os("PATH").unwrap();
        let path = std::iter::once(bin).chain(std::env::split_paths(&path));
        bash.env("PATH", std::env::join_paths(path).unwrap());
    } else {
        bash = Command::new("bash");
        bash.env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    }
    let out = bash
        .current_dir(dir)
        .args(["-c", script])
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join(".config"))
        .output()
        .unwrap();
    (out, home)
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

#[test]
fn cr014_each_template_carries_the_instruction_and_one_cli_check_without_mcp() {
    for template in TEMPLATES {
        let body = read(template);
        assert!(
            words(&body).contains(INSTRUCTION),
            "{template} must carry the instruction word for word"
        );
        let script = recipe(template);
        assert!(script.contains("crapy"), "{template}: {script}");
        assert!(
            script.contains("--diff"),
            "{template} compares against the base: {script}"
        );
        assert!(
            !script.contains("mcp"),
            "{template}'s check is the CLI fallback, without MCP: {script}"
        );
        for relax in ["--config", "--warn", "max_"] {
            assert!(
                !script.contains(relax),
                "{template} must not change the policy ({relax}): {script}"
            );
        }
    }
}

#[test]
fn cr014_the_skill_declares_its_name_and_when_to_use_it() {
    let skill = read("examples/agents/SKILL.md");
    let mut lines = skill.lines();
    assert_eq!(
        lines.next(),
        Some("---"),
        "SKILL.md starts with frontmatter"
    );
    let header: Vec<&str> = lines.by_ref().take_while(|l| *l != "---").collect();
    assert!(
        header.iter().any(|l| l.trim() == "name: crapy"),
        "{header:?}"
    );
    let description = header
        .iter()
        .find_map(|l| l.strip_prefix("description:"))
        .map(str::trim)
        .unwrap_or("");
    assert!(
        description.len() >= 40,
        "the description says when to use the Skill: {header:?}"
    );
}

#[test]
fn cr014_recipes_pass_fail_and_stay_unverified_like_the_cli() {
    for template in TEMPLATES {
        let script = recipe(template);

        let dir = repo(true);
        fs::write(dir.path().join("cost.ts"), COST_PASSING).unwrap();
        let (passing, _) = run(&script, dir.path());
        assert_eq!(
            passing.status.code(),
            Some(0),
            "{template} on a passing edit: {}",
            text(&passing)
        );

        // Negative control: the same recipe on an edit that adds identical branches.
        fs::write(dir.path().join("cost.ts"), COST_FAILING).unwrap();
        let (failing, _) = run(&script, dir.path());
        assert_eq!(
            failing.status.code(),
            Some(1),
            "{template} on a failing edit: {}",
            text(&failing)
        );
        let output = text(&failing);
        assert!(
            output.contains("cost.ts:2") && output.contains("identical_branches"),
            "{template} shows the evidence line: {output}"
        );
        assert!(
            !output.contains("shipping.ts:2"),
            "{template} must not report unchanged debt as new: {output}"
        );

        let empty = repo(false);
        let (incomplete, _) = run(&script, empty.path());
        assert_eq!(
            incomplete.status.code(),
            Some(2),
            "{template} without a base: {}",
            text(&incomplete)
        );
        assert!(
            text(&incomplete).to_lowercase().contains("unverified"),
            "{template}: {}",
            text(&incomplete)
        );
    }
}

#[test]
fn cr014_running_a_recipe_changes_no_configuration() {
    for template in TEMPLATES {
        let script = recipe(template);
        let dir = repo(true);
        fs::write(dir.path().join("cost.ts"), COST_FAILING).unwrap();
        let (_, home) = run(&script, dir.path());
        let written: Vec<_> = fs::read_dir(home.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(written.is_empty(), "{template} wrote to HOME: {written:?}");
        assert_eq!(
            git(dir.path(), &["status", "--porcelain", "--ignored"]).trim(),
            "M cost.ts",
            "{template} wrote into the repo"
        );
    }
}

#[test]
fn cr014_the_agent_guide_links_the_templates_and_the_fallback() {
    let guide = read("docs/agents.md");
    for template in ["SKILL.md", "AGENTS.md", "CLAUDE.md"] {
        assert!(
            guide.contains(&format!("../examples/agents/{template}")),
            "docs/agents.md links {template}"
        );
    }
    assert!(
        words(&guide).contains(INSTRUCTION),
        "docs/agents.md quotes the instruction"
    );
}
