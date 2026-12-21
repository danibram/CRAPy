//! Purpose: Proof of CR-016, slice 2: the agent guide documents the CLI with the Skill as the supported path,
//!   with the E1 and E1b evidence, and every MCP tool the prototype exposes is documented as outside the release.
//! Invariants: Reads repository files and, with the `mcp` feature, asks the built server for its tools.
//!   Nothing here installs hooks or changes any configuration.
//! Verify: cargo test --locked --test agent_docs && cargo test --locked --features mcp --test agent_docs

use std::fs;
use std::path::Path;

fn read(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

#[test]
fn cr016_the_guide_leads_with_the_skill_and_cites_both_studies() {
    let guide = read("docs/agents.md");
    let first_mcp = guide.find("MCP").unwrap_or(guide.len());
    assert!(
        guide[..first_mcp].contains("examples/agents/SKILL.md"),
        "the Skill comes before any MCP text"
    );
    assert!(guide.contains("../research/e1.md"), "links E1");
    assert!(guide.contains("../research/e1b.md"), "links E1b");
}

#[test]
fn cr016_the_guide_says_mcp_is_outside_the_release_and_how_to_build_it() {
    let guide = read("docs/agents.md");
    assert!(
        guide.contains("cargo build --locked --features mcp"),
        "names the build that includes the prototype"
    );
    let section = &guide[guide
        .find("MCP")
        .expect("the guide still mentions the prototype")..];
    assert!(
        section.to_lowercase().contains("not part of the release"),
        "says the prototype is not released"
    );
}

#[test]
fn cr016_the_verify_steps_build_the_prototype_too() {
    let reference = read("docs/reference.md");
    assert!(
        reference.contains("cargo clippy --locked --all-targets --features mcp -- -D warnings")
    );
    assert!(reference.contains("cargo test --locked --features mcp --bins --test mcp"));
}

#[test]
fn cr016_nothing_shipped_installs_a_hook() {
    for path in [
        "examples/agents/SKILL.md",
        "examples/agents/AGENTS.md",
        "examples/agents/CLAUDE.md",
        "docs/agents.md",
    ] {
        let text = read(path);
        for word in ["PostToolUse", "settings.json", "\"hooks\""] {
            assert!(!text.contains(word), "{path} mentions {word}");
        }
    }
    let manifest: toml::Value = toml::from_str(&read("Cargo.toml")).unwrap();
    let include = manifest["package"]["include"].as_array().unwrap();
    assert!(
        !include
            .iter()
            .any(|p| p.as_str().unwrap().contains("benchmark")),
        "the E1 hook prototype stays out of the package"
    );
}

#[cfg(feature = "mcp")]
#[test]
fn cr016_every_tool_the_prototype_exposes_is_documented() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_crapy"))
        .arg("mcp")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"proof","version":"0"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n",
    );
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let list = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .find(|m| m["id"] == 2)
        .expect("tools/list answered");
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(!tools.is_empty());
    let guide = read("docs/agents.md");
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(
            guide.contains(&format!("`{name}`")),
            "{name} is exposed but not documented"
        );
    }
}
