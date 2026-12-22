//! Purpose: Proof of CR-018, written from the ticket before the guide changes: the English and Spanish
//!   guides lead with the installer that needs no Rust, offer a pinned option for CI, keep Cargo and Windows,
//!   show the real PR #2 review with alt text and a source link, and replay the shipping examples they cite.
//! Invariants: Every check is a pure function over guide text with a negative control on a changed copy.
//!   The screenshot is pinned by its BLAKE3 digest, so only the captured image passes.
//! Verify: cargo test --locked --test guide cr018_
//! Verify: cargo test --locked --test guide cr065_ checks how both guides enable extraction hints.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCREENSHOT_BLAKE3: &str = "28bd0d6c592c44558fd77e551673c6f9271fca934ee9a521ef5a166375a398e6";
const COMMENT: &str = "https://github.com/danibram/CRAPy/pull/2#issuecomment-7838296875";
const GUIDES: [(&str, &str); 2] = [
    ("README.md", "docs/images/discount.png"),
    ("docs/es.md", "images/discount.png"),
];
const RAW: &str = "https://raw.githubusercontent.com/danibram/CRAPy/";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("missing {path}: {e}"))
}

/// The bodies of fenced code blocks, in order.
fn blocks(text: &str) -> Vec<String> {
    text.split("```")
        .skip(1)
        .step_by(2)
        .map(|b| b.split_once('\n').map_or("", |(_, body)| body).to_owned())
        .collect()
}

/// The installer that needs no Rust appears before the Cargo install.
fn installer_first(text: &str) -> Result<(), String> {
    let installer = text
        .find("install.sh")
        .ok_or("no install.sh instructions")?;
    let cargo = text
        .find("cargo install crapy")
        .ok_or("no Cargo instructions")?;
    if installer < cargo {
        Ok(())
    } else {
        Err(format!(
            "Cargo at byte {cargo} comes before the installer at {installer}"
        ))
    }
}

/// A CI option that downloads the installer from a fixed commit, keeps it as a file and pins the version.
/// Returns the pinned commit.
fn pinned_ci(text: &str) -> Result<String, String> {
    for block in blocks(text) {
        let Some(start) = block.find(RAW) else {
            continue;
        };
        let rest = &block[start + RAW.len()..];
        let sha = rest.get(..40).unwrap_or("");
        let fixed = sha
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            && sha.len() == 40
            && rest[40..].starts_with("/install.sh");
        let piped = block.contains("| sh") || block.contains("| bash");
        let version = block.lines().any(|line| {
            line.contains("install-crapy.sh")
                && line.split_whitespace().any(|w| {
                    w.strip_prefix('v').is_some_and(|v| {
                        v.split('.').count() == 3
                            && v.split('.')
                                .all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
                    })
                })
        });
        if fixed && !piped && version {
            return Ok(sha.to_owned());
        }
    }
    Err("no code block downloads install.sh from a 40-character commit, keeps it as a file and passes a vX.Y.Z version".into())
}

/// The section with the screenshot has alt text naming the change and links the source comment.
fn screenshot(text: &str, image: &str) -> Result<(), String> {
    let target = format!("]({image})");
    let at = text.find(&target).ok_or(format!("no image {image}"))?;
    let open = text[..at].rfind("![").ok_or("the image has no alt text")?;
    let alt = &text[open + 2..at];
    for word in ["discount", "12", "3"] {
        if !alt.contains(word) {
            return Err(format!("alt text {alt:?} does not mention {word}"));
        }
    }
    let begin = text[..at].rfind("\n## ").unwrap_or(0);
    let end = text[at..].find("\n## ").map_or(text.len(), |n| at + n);
    if text[begin..end].contains(COMMENT) {
        Ok(())
    } else {
        Err("the screenshot's section does not link the PR #2 comment".into())
    }
}

/// Relative links and images that point to no file, resolved from the guide's folder.
fn broken(guide: &str, text: &str) -> Vec<String> {
    let dir: PathBuf = root().join(guide).parent().unwrap().into();
    text.match_indices("](")
        .filter_map(|(i, _)| text[i + 2..].split_once(')').map(|(target, _)| target))
        .filter(|t| !t.starts_with("http") && !t.starts_with('#') && !t.starts_with("mailto:"))
        .map(|t| t.split('#').next().unwrap())
        .filter(|t| !dir.join(t).exists())
        .map(str::to_owned)
        .collect()
}

#[test]
fn cr018_both_guides_lead_with_the_installer() {
    for (guide, _) in GUIDES {
        let text = read(guide);
        installer_first(&text).unwrap_or_else(|e| panic!("{guide}: {e}"));
        let control = format!("```sh\ncargo install crapy --locked\n```\n{text}");
        assert!(
            installer_first(&control).is_err(),
            "{guide}: the check must fail when Cargo comes first"
        );
    }
}

#[test]
fn cr018_both_guides_offer_the_same_pinned_ci_install() {
    let shas: Vec<String> = GUIDES
        .iter()
        .map(|(g, _)| pinned_ci(&read(g)).unwrap_or_else(|e| panic!("{g}: {e}")))
        .collect();
    assert_eq!(shas[0], shas[1], "both guides pin the same reviewed commit");
    let text = read("README.md");
    assert!(
        pinned_ci(&text.replace(&shas[0], "main")).is_err(),
        "a branch name is not a pin"
    );
    let piped = format!(
        "```sh\ncurl -fsSL {RAW}{}/install.sh | sh -s v0.2.1\n```\n",
        shas[0]
    );
    assert!(
        pinned_ci(&piped).is_err(),
        "piping to sh is not inspectable"
    );
}

#[test]
fn cr018_guides_show_the_real_review_with_alt_text_and_source() {
    let png = fs::read(root().join("docs/images/discount.png")).expect("docs/images/discount.png");
    assert!(
        png.starts_with(b"\x89PNG\r\n\x1a\n"),
        "the screenshot is a PNG"
    );
    assert_eq!(
        blake3::hash(&png).to_hex().as_str(),
        SCREENSHOT_BLAKE3,
        "only the captured PR #2 screenshot passes"
    );
    for (guide, image) in GUIDES {
        let text = read(guide);
        screenshot(&text, image).unwrap_or_else(|e| panic!("{guide}: {e}"));
        assert!(
            screenshot(&text.replace(COMMENT, "https://example.com"), image).is_err(),
            "{guide}: the link is required"
        );
    }
    assert!(
        screenshot(
            "## A\n![](docs/images/discount.png)\n",
            "docs/images/discount.png"
        )
        .is_err(),
        "empty alt text fails"
    );
}

#[test]
fn cr018_relative_links_and_images_resolve() {
    for (guide, _) in GUIDES {
        let text = read(guide);
        assert_eq!(
            broken(guide, &text),
            Vec::<String>::new(),
            "{guide} has broken links"
        );
        assert_eq!(
            broken(guide, &format!("{text}\n[x](missing/file.md)\n")),
            vec!["missing/file.md"],
            "{guide}: the control link is caught"
        );
    }
}

#[test]
fn cr018_releases_keeps_cargo_and_windows_and_both_guides_link_it() {
    let releases = read("docs/releases.md");
    for heading in ["## Cargo", "## Windows x64", "## macOS and Linux"] {
        assert!(
            releases.lines().any(|l| l == heading),
            "docs/releases.md keeps {heading}"
        );
    }
    assert!(
        read("README.md").contains("](docs/releases.md"),
        "README links the installation guide"
    );
    assert!(
        read("docs/es.md").contains("](releases.md"),
        "docs/es.md links the installation guide"
    );
}

#[test]
fn cr018_shipping_examples_replay_as_the_guides_say() {
    let run = |file: &str| {
        Command::new(env!("CARGO_BIN_EXE_crapy"))
            .current_dir(root())
            .arg(file)
            .output()
            .unwrap()
    };
    let original = run("examples/review/shipping.ts");
    let text = String::from_utf8_lossy(&original.stdout);
    assert_eq!(
        original.status.code(),
        Some(1),
        "the original needs review: {text}"
    );
    let shown = read("README.md");
    let line = shown
        .lines()
        .find(|l| l.starts_with("examples/review/shipping.ts:2 "))
        .expect("README shows the finding line");
    let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        text.lines().any(|l| squeeze(l) == squeeze(line)),
        "README's finding line matches the CLI: {line:?} in {text}"
    );
    let fixed = run("examples/review/shipping-fixed.ts");
    assert_eq!(
        fixed.status.code(),
        Some(0),
        "the fix continues: {}",
        String::from_utf8_lossy(&fixed.stdout)
    );
}

fn explains_optional_hints(text: &str, study: &str) -> bool {
    let advice = [
        "Extract lines",
        "cognitive points.",
        "Stop here.",
        "No suitable block",
    ];
    for phrase in advice {
        if text.contains(phrase) {
            return false;
        }
    }
    text.contains("hints = true")
        && text.contains("--config policy.toml")
        && text.contains(&format!("]({study})"))
}

#[test]
fn cr065_both_guides_explain_how_to_enable_hints_without_quoting_one() {
    for (guide, study) in [
        ("README.md", "research/feedback.md"),
        ("docs/es.md", "../research/feedback.md"),
    ] {
        let text = read(guide);
        assert!(explains_optional_hints(&text, study), "{guide}");
        for required in ["hints = true", "--config policy.toml", study] {
            let changed = text.replace(required, "");
            assert!(
                !explains_optional_hints(&changed, study),
                "{guide}: {required}"
            );
        }
        let quoted = format!("{text}\n```text\n  Extract lines 97-102 with 4 inputs.\n```");
        assert!(!explains_optional_hints(&quoted, study), "{guide}");
    }
}
