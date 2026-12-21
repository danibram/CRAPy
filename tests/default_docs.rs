//! Purpose: Test that the guides describe the default limits the binary applies.
//! Invariants: The numbers come from the built-in policy, so a changed limit fails here.
//! Verify: cargo test --locked --test default_docs

use crapy::Policy;
use std::fs;

fn read(name: &str) -> String {
    fs::read_to_string(format!("{}/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn cr064_the_reference_lists_blocking_and_warning_limits() {
    let text = read("docs/reference.md");
    let policy = Policy::default();
    for (label, limit) in [
        ("Cognitive complexity", policy.cognitive),
        ("Body lines containing code", policy.code_lines),
        ("Control flow nesting", policy.nesting),
        (
            "Conditionals with identical branches",
            policy.identical_branches,
        ),
    ] {
        assert!(text.contains(&format!("| {label} | {limit} |")), "{label}");
    }
    for word in [
        "code_lines_min_cognitive",
        "examples/strict.toml",
        "recalibration.md",
    ] {
        assert!(text.contains(word), "{word}");
    }
    assert!(!text.contains("| Parameters | 5 |\n| Body lines containing code | 60 |"));
}

#[test]
fn cr064_both_readmes_state_the_new_defaults() {
    for name in ["README.md", "docs/es.md"] {
        let text = read(name);
        assert!(!text.contains("stays at 60"), "{name}");
        assert!(text.contains("80"), "{name}");
        assert!(text.contains("strict.toml"), "{name}");
    }
}

#[test]
fn cr064_the_migration_guide_says_how_to_keep_the_old_limits() {
    let text = read("docs/migration.md");
    for word in [
        "examples/strict.toml",
        "Policy::strict()",
        "parameters",
        "cyclomatic",
        "max_boolean_operators",
        "76",
    ] {
        assert!(text.contains(word), "{word}");
    }
}
