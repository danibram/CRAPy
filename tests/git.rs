//! Purpose: Test Git snapshots, change comparisons and pull request comments.
//! Invariants: Tests use temporary repositories and a stand-in for the GitHub CLI.
//! Verify: cargo test --locked --test git

use crapy::git::read_snapshots;
use crapy::{Measurement, Policy, Scan, analyze, compare_changes};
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

fn tree_bytes(root: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            files.extend(tree_bytes(&entry.path()));
        } else if entry.file_type().unwrap().is_symlink() {
            files.push((
                entry.path(),
                fs::read_link(entry.path())
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            ));
        } else if entry.file_type().unwrap().is_file() {
            files.push((entry.path(), fs::read(entry.path()).unwrap()));
        }
    }
    files.sort();
    files
}

#[test]
fn cr005_dirty_subdirectory_compares_immutable_base() {
    let repo = fixture();
    let root = repo.path();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let cost = src.join("my cost.ts");
    let five = "function cost(a,b,c,d,e) {\n  const unused = 1;\n  return a;\n}\n";
    let six = "function cost(a,b,c,d,e,f) {\n  return a;\n}\n";
    fs::write(&cost, five).unwrap();
    fs::write(src.join("move.ts"), "function move() { return 1; }\n").unwrap();
    fs::write(
        src.join("deleted.ts"),
        "function deleted(x) { return x * 2 + 5; }\n",
    )
    .unwrap();
    fs::write(src.join(".gitignore"), "ignored.ts\n").unwrap();
    fs::write(
        src.join("later ignored.ts"),
        "function hidden(x) { if (x) return 7; return 3; }\n",
    )
    .unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "base"]);
    let old = git(root, &["rev-parse", "HEAD"]);
    fs::write(root.join("outside.ts"), "function outside() {}").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "outside selection"]);
    fs::write(&cost, five.replace("return a", "return b")).unwrap();
    fs::write(src.join("staged.ts"), "function staged() {}\n").unwrap();
    git(root, &["add", "src/my cost.ts", "src/staged.ts"]);
    fs::write(&cost, six).unwrap();
    fs::remove_file(src.join("deleted.ts")).unwrap();
    fs::rename(src.join("move.ts"), src.join("new name.ts")).unwrap();
    fs::write(src.join("fresh.ts"), "function fresh() {}\n").unwrap();
    fs::write(src.join("ignored.ts"), "function ignored() {}").unwrap();

    fs::write(src.join(".gitignore"), "ignored.ts\nlater ignored.ts\n").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("../outside.ts", src.join("alias.ts")).unwrap();
    let before = tree_bytes(root);
    let snapshots = read_snapshots(root, Some(&old), Path::new("src")).unwrap();
    assert_eq!(snapshots.base_sha(), old);
    assert_eq!(
        fs::read(snapshots.base_path().join("my cost.ts")).unwrap(),
        five.as_bytes()
    );
    assert_eq!(
        fs::read(snapshots.candidate_path().join("my cost.ts")).unwrap(),
        six.as_bytes()
    );
    assert!(!snapshots.candidate_path().join("ignored.ts").exists());
    assert!(
        snapshots
            .candidate_exclusions()
            .contains(&"ignored.ts".into())
    );
    assert!(snapshots.base_path().join("later ignored.ts").is_file());
    assert!(!snapshots.candidate_path().join("later ignored.ts").exists());
    assert!(!snapshots.candidate_path().join("alias.ts").exists());
    let edits = snapshots.edits();
    assert!(
        edits
            .iter()
            .any(|e| e.old_path == Some("move.ts") && e.new_path == Some("new name.ts"))
    );
    assert!(
        edits
            .iter()
            .any(|e| e.old_path.is_none() && e.new_path == Some("fresh.ts"))
    );
    assert!(
        edits
            .iter()
            .any(|e| e.old_path.is_none() && e.new_path == Some("staged.ts"))
    );
    assert!(
        edits
            .iter()
            .any(|e| e.old_path == Some("deleted.ts") && e.new_path.is_none())
    );
    let base = analyze(snapshots.base_path(), Policy::strict(), None).unwrap();
    let candidate = analyze(snapshots.candidate_path(), Policy::strict(), None).unwrap();
    let report = compare_changes(
        Scan {
            revision: snapshots.base_sha(),
            scope: "src",
            report: &base,
        },
        Scan {
            revision: snapshots.candidate_id(),
            scope: "src",
            report: &candidate,
        },
        &edits,
    );
    assert_eq!(report.verdict, "review", "{:?}", report.errors);
    assert!(
        report
            .changes
            .iter()
            .any(|change| change.metric == "parameters" && change.worsened)
    );
    assert_eq!(tree_bytes(root), before);
    assert_eq!(fs::read(cost).unwrap(), six.as_bytes());
}

#[test]
fn cr005_deletion_gap_and_invalid_ref() {
    let repo = fixture();
    let root = repo.path();
    let path = root.join("a.ts");
    fs::write(&path, "function a() {\n  return 1;\n}\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "base"]);
    fs::write(&path, "function a() {\n}\n").unwrap();
    let before = tree_bytes(root);
    let bytes = fs::read(&path).unwrap();
    let snapshots = read_snapshots(root, None, Path::new(".")).unwrap();
    let edits = snapshots.edits();
    assert_eq!(edits[0].hunks[0].old.count, 1);
    assert_eq!(edits[0].hunks[0].new.count, 0);
    assert_eq!(edits[0].hunks[0].new.start, 2);
    assert!(read_snapshots(root, Some("--help"), Path::new(".")).is_err());
    assert!(read_snapshots(root, None, Path::new("..")).is_err());
    assert_eq!(tree_bytes(root), before);
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn cr005_candidate_matches_discovery_when_git_ignores_sources() {
    for (ignore, rule, override_rule, scope) in [
        (".git/info/exclude", "cost.ts\n", None, "."),
        (".gitignore", "/src/\n", None, "src"),
        (".gitignore", "cost.ts\n", Some("!cost.ts\n"), "."),
    ] {
        let repo = fixture();
        let root = repo.path();
        let source = root.join(scope);
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("base.ts"), "function baseline() {}\n").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-m", "base"]);
        let ignore = root.join(ignore);
        fs::create_dir_all(ignore.parent().unwrap()).unwrap();
        fs::write(&ignore, rule).unwrap();
        if let Some(rule) = override_rule {
            fs::write(root.join(".ignore"), rule).unwrap();
        }
        fs::write(
            source.join("cost.ts"),
            "function cost(a,b,c,d,e,f) { return a; }\n",
        )
        .unwrap();
        assert_eq!(
            git(root, &["ls-files", "--others", "--exclude-standard"])
                .lines()
                .filter(|path| path.ends_with("cost.ts"))
                .count(),
            0
        );

        let before = tree_bytes(root);
        let full = analyze(&source, Policy::strict(), None).unwrap();
        assert_eq!(full.verdict, "review", "{ignore:?} {scope}");
        let snapshots = read_snapshots(root, None, Path::new(scope)).unwrap();
        let base = analyze(snapshots.base_path(), Policy::strict(), None).unwrap();
        let candidate = analyze(snapshots.candidate_path(), Policy::strict(), None).unwrap();
        assert_eq!(
            serde_json::to_value(&candidate).unwrap(),
            serde_json::to_value(&full).unwrap(),
            "{ignore:?} {scope}",
        );
        assert!(!snapshots.candidate_exclusions().contains(&"cost.ts".into()));
        let report = compare_changes(
            Scan {
                revision: snapshots.base_sha(),
                scope,
                report: &base,
            },
            Scan {
                revision: snapshots.candidate_id(),
                scope,
                report: &candidate,
            },
            &snapshots.edits(),
        );
        assert_eq!(report.verdict, "review", "{:?}", report.errors);
        assert!(
            report
                .changes
                .iter()
                .any(|change| change.metric == "parameters" && change.worsened)
        );
        assert_eq!(tree_bytes(root), before);
    }
}

#[test]
fn cr005_hidden_sources_keep_selection_rules() {
    for (scope, rule_path, rule, name, tracked) in [
        (".", ".ignore", "!.cost.ts\n", ".cost.ts", false),
        (".", ".gitignore", "!.cost.ts\n", ".cost.ts", false),
        (
            "src",
            "nested/.ignore",
            "!.cost.ts\n",
            "nested/.cost.ts",
            true,
        ),
        (".", ".ignore", "!.visible/\n", ".visible/cost.ts", false),
    ] {
        let repo = fixture();
        let root = repo.path();
        let source = root.join(scope);
        let cost = source.join(name);
        fs::create_dir_all(cost.parent().unwrap()).unwrap();
        fs::write(source.join("base.ts"), "function baseline() {}\n").unwrap();
        let rules = source.join(rule_path);
        fs::write(&rules, rule).unwrap();
        if tracked {
            fs::write(&cost, "function cost(a) { return a; }\n").unwrap();
        }
        git(root, &["add", "."]);
        git(root, &["commit", "-m", "base"]);
        let direct_base = analyze(&source, Policy::strict(), None).unwrap();
        fs::write(&cost, "function cost(a,b,c,d,e,f) { return a; }\n").unwrap();
        fs::create_dir(source.join(".ignored")).unwrap();
        fs::write(source.join(".ignored/a.ts"), "function ignored() {}").unwrap();

        let before = tree_bytes(root);
        let direct = analyze(&source, Policy::strict(), None).unwrap();
        assert_eq!(direct.verdict, "review", "{rule_path} {name}");
        let snapshots = read_snapshots(root, None, Path::new(scope)).unwrap();
        assert!(!snapshots.candidate_path().join(".ignored").exists());
        assert_eq!(
            fs::read_to_string(snapshots.candidate_path().join(rule_path)).unwrap(),
            rule
        );
        let base = analyze(snapshots.base_path(), Policy::strict(), None).unwrap();
        let candidate = analyze(snapshots.candidate_path(), Policy::strict(), None).unwrap();
        assert_eq!(
            serde_json::to_value(&base).unwrap(),
            serde_json::to_value(&direct_base).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&candidate).unwrap(),
            serde_json::to_value(&direct).unwrap()
        );
        let report = compare_changes(
            Scan {
                revision: snapshots.base_sha(),
                scope,
                report: &base,
            },
            Scan {
                revision: snapshots.candidate_id(),
                scope,
                report: &candidate,
            },
            &snapshots.edits(),
        );
        let direct_report = compare_changes(
            Scan {
                revision: snapshots.base_sha(),
                scope,
                report: &direct_base,
            },
            Scan {
                revision: snapshots.candidate_id(),
                scope,
                report: &direct,
            },
            &snapshots.edits(),
        );
        assert_eq!(report.verdict, "review", "{:?}", report.errors);
        assert_eq!(format!("{report:?}"), format!("{direct_report:?}"));
        assert_eq!(tree_bytes(root), before);
    }
}

#[test]
fn cr005_resolves_reference_before_peeling_commit() {
    let repo = fixture();
    let root = repo.path();
    fs::create_dir(root.join("dir^{commit}")).unwrap();
    let code = "function a() { return 1; }\n";
    fs::write(root.join("dir^{commit}/a.ts"), code).unwrap();
    fs::write(root.join("a.ts"), code).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "base"]);
    git(root, &["tag", "-a", "fixture", "-m", "fixture"]);
    let head = git(root, &["rev-parse", "HEAD"]);
    let before = tree_bytes(root);
    for reference in [
        "HEAD:dir",
        "HEAD:dir^{commit}",
        "HEAD:a.ts",
        "missing",
        "--help",
    ] {
        assert!(
            read_snapshots(root, Some(reference), Path::new(".")).is_err(),
            "{reference}"
        );
    }
    for reference in [None, Some(head.as_str()), Some("fixture")] {
        assert_eq!(
            read_snapshots(root, reference, Path::new("."))
                .unwrap()
                .base_sha(),
            head
        );
    }
    assert_eq!(tree_bytes(root), before);
}

#[cfg(unix)]
#[test]
fn cr005_native_filename_punctuation() {
    let repo = fixture();
    let root = repo.path();
    let name = "cost:literal\\name.ts";
    fs::write(root.join(name), "function cost(a) { return a; }\n").unwrap();
    fs::write(root.join("junk:notes.txt"), "notes").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "base"]);
    fs::write(
        root.join(name),
        "function cost(a,b,c,d,e,f) { return a; }\n",
    )
    .unwrap();
    let before = tree_bytes(root);
    let snapshots = read_snapshots(root, None, Path::new(".")).unwrap();
    let edits = snapshots.edits();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].old_path, Some(name));
    assert_eq!(edits[0].new_path, Some(name));
    assert!(
        snapshots
            .candidate_exclusions()
            .contains(&"junk:notes.txt".into())
    );
    let base = analyze(snapshots.base_path(), Policy::strict(), None).unwrap();
    let candidate = analyze(snapshots.candidate_path(), Policy::strict(), None).unwrap();
    let report = compare_changes(
        Scan {
            revision: snapshots.base_sha(),
            scope: ".",
            report: &base,
        },
        Scan {
            revision: snapshots.candidate_id(),
            scope: ".",
            report: &candidate,
        },
        &edits,
    );
    assert_eq!(report.verdict, "review", "{:?}", report.errors);
    assert!(
        report
            .changes
            .iter()
            .any(|change| change.metric == "parameters" && change.worsened)
    );
    assert_eq!(tree_bytes(root), before);
}

#[cfg(unix)]
#[test]
fn cr005_rule_links_use_each_snapshot() {
    use std::os::unix::fs::symlink;

    for (name, link, replace, hidden) in [
        (".ignore", "rules", false, true),
        (".gitignore", "../rules", false, true),
        (".ignore", "chain", true, true),
        (".ignore", "rules", false, false),
    ] {
        let repo = fixture();
        let root = repo.path();
        let src = root.join("src/nested");
        fs::create_dir_all(&src).unwrap();
        let file = if hidden { ".cost.ts" } else { "cost.ts" };
        let old = "function cost(a) { return a; }\n";
        let new = "function cost(a,b,c,d,e,f) { return a; }\n";
        let rule = if hidden { "!.cost.ts\n" } else { "cost.ts\n" };
        let rule_target = if link == "rules" {
            src.join("rules")
        } else {
            root.join("src/rules")
        };
        fs::write(&rule_target, rule).unwrap();
        if link == "chain" {
            symlink("../rules", src.join("chain")).unwrap();
        }
        symlink(link, src.join(name)).unwrap();
        fs::write(src.join("anchor.ts"), "function anchor() {}\n").unwrap();
        fs::write(src.join(file), old).unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-m", "base"]);
        if replace {
            fs::remove_file(src.join(name)).unwrap();
            fs::write(src.join(name), rule).unwrap();
            fs::remove_file(&rule_target).unwrap();
        }
        fs::write(src.join(file), new).unwrap();
        let before = tree_bytes(root);
        let snapshots = read_snapshots(root, None, Path::new("src")).unwrap();
        for (path, code) in [
            (snapshots.base_path().join("nested"), old),
            (snapshots.candidate_path().join("nested"), new),
        ] {
            assert!(fs::symlink_metadata(path.join(name)).unwrap().is_file());
            assert_eq!(fs::read_to_string(path.join(name)).unwrap(), rule);
            if hidden {
                assert_eq!(fs::read_to_string(path.join(file)).unwrap(), code);
            }
        }
        let edits = snapshots.edits();
        if hidden {
            assert_eq!(edits.len(), 1);
            assert_eq!(
                (edits[0].old_path, edits[0].new_path),
                (Some("nested/.cost.ts"), Some("nested/.cost.ts"))
            );
            assert_eq!(edits[0].hunks.len(), 1);
            let base = analyze(snapshots.base_path(), Policy::strict(), None).unwrap();
            let candidate = analyze(snapshots.candidate_path(), Policy::strict(), None).unwrap();
            let report = compare_changes(
                Scan {
                    revision: snapshots.base_sha(),
                    scope: "src",
                    report: &base,
                },
                Scan {
                    revision: snapshots.candidate_id(),
                    scope: "src",
                    report: &candidate,
                },
                &edits,
            );
            assert!(
                report.changes.iter().any(|change| {
                    change.metric == "parameters"
                        && change.before == Some(Measurement::Count(1))
                        && change.after == Some(Measurement::Count(6))
                        && change.worsened
                }),
                "{report:?}"
            );
        } else {
            assert!(edits.is_empty());
            let excluded = Path::new("nested/cost.ts").to_owned();
            assert!(snapshots.base_exclusions().contains(&excluded));
            assert!(snapshots.candidate_exclusions().contains(&excluded));
            assert!(!snapshots.candidate_path().join(excluded).exists());
        }
        assert_eq!(tree_bytes(root), before);
    }
}

#[test]
fn cr005_deleted_paths_are_edits_before_and_after_staging() {
    let repo = fixture();
    let root = repo.path();
    for path in ["removed", "replaced"] {
        fs::create_dir(root.join(path)).unwrap();
    }
    let files = ["cost.ts", "removed/cost.ts", "replaced/cost.ts"];
    for path in files {
        fs::write(root.join(path), "function cost(a) { return a; }\n").unwrap();
    }
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "base"]);
    for path in files {
        fs::remove_file(root.join(path)).unwrap();
    }
    fs::remove_dir(root.join("removed")).unwrap();
    fs::remove_dir(root.join("replaced")).unwrap();
    fs::write(root.join("replaced"), "replacement").unwrap();

    for staged in [false, true] {
        if staged {
            git(root, &["add", "-u"]);
        }
        let before = tree_bytes(root);
        let snapshots = read_snapshots(root, None, Path::new(".")).unwrap();
        assert_eq!(snapshots.candidate_exclusions(), &[Path::new("replaced")]);
        let edits = snapshots.edits();
        assert_eq!(edits.len(), files.len());
        for (edit, path) in edits.iter().zip(files) {
            assert_eq!((edit.old_path, edit.new_path), (Some(path), None));
        }
        assert_eq!(tree_bytes(root), before);
    }
}

#[cfg(unix)]
#[test]
fn cr005_unsupported_rule_links_fail_closed() {
    use std::os::unix::fs::symlink;

    let repo = fixture();
    let root = repo.path();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(root.join("rules"), "!.cost.ts\n").unwrap();
    fs::write(src.join("anchor.ts"), "function anchor() {}\n").unwrap();
    let rule = src.join(".ignore");
    symlink("missing", &rule).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "dangling rule"]);
    let dangling = git(root, &["rev-parse", "HEAD"]);
    fs::write(src.join("missing"), "!.cost.ts\n").unwrap();
    let before = tree_bytes(root);
    assert!(read_snapshots(root, Some(&dangling), Path::new("src")).is_err());
    assert_eq!(tree_bytes(root), before);

    fs::remove_file(&rule).unwrap();
    git(root, &["add", "-u"]);
    git(root, &["commit", "-m", "remove rule"]);
    for target in [
        Path::new("../rules"),
        root.join("rules").as_path(),
        Path::new(".ignore"),
    ] {
        symlink(target, &rule).unwrap();
        let before = tree_bytes(root);
        assert!(read_snapshots(root, None, Path::new("src")).is_err());
        assert_eq!(tree_bytes(root), before);
        fs::remove_file(&rule).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn cr005_pruned_directories_do_not_resolve_rule_links() {
    use std::os::unix::fs::symlink;

    for dir in ["target", "vendor", "node_modules", ".hidden", "skip"] {
        let repo = fixture();
        let root = repo.path();
        fs::write(root.join("base.ts"), "function baseline() {}\n").unwrap();
        fs::write(root.join(".gitignore"), "skip/\n").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-m", "base"]);
        fs::create_dir(root.join(dir)).unwrap();
        let rule = root.join(dir).join(".ignore");
        symlink("missing", &rule).unwrap();
        let ignored_source = root.join(dir).join("ignored.ts");
        fs::write(&ignored_source, "function ignored() {}\n").unwrap();
        let full = analyze(root, Policy::default(), None).unwrap();
        assert_eq!(full.files.len(), 1);
        assert_eq!(full.files[0].path, "base.ts");
        for committed in [false, true] {
            if committed {
                git(root, &["add", "-f", "--", dir]);
                git(root, &["commit", "-m", "pruned rule"]);
                fs::remove_file(&rule).unwrap();
                fs::remove_file(&ignored_source).unwrap();
                fs::remove_dir(root.join(dir)).unwrap();
            }
            let snapshots = read_snapshots(root, None, Path::new("."))
                .unwrap_or_else(|error| panic!("{dir}, committed={committed}: {error}"));
            assert!(snapshots.edits().is_empty());
            for path in [snapshots.base_path(), snapshots.candidate_path()] {
                assert!(!path.join(dir).exists());
                let report = analyze(path, Policy::default(), None).unwrap();
                assert_eq!(
                    serde_json::to_value(report).unwrap(),
                    serde_json::to_value(&full).unwrap()
                );
            }
        }
    }
}

#[test]
fn cr005_snapshot_preserves_case_distinct_paths_or_reports_collision() {
    let repo = fixture();
    let root = repo.path();
    git(root, &["config", "core.ignorecase", "false"]);
    let upper = root.join("A.ts");
    let five = "function cost(a,b,c,d,e) { return a; }\n";
    let six = "function cost(a,b,c,d,e,f) { return a; }\n";
    fs::write(&upper, five).unwrap();
    let aliases = root.join("a.ts").exists();
    git(root, &["add", "A.ts"]);
    fs::write(&upper, six).unwrap();
    let oid = git(root, &["hash-object", "-w", "A.ts"]);
    git(
        root,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("100644,{oid},a.ts"),
        ],
    );
    git(root, &["commit", "-m", "base"]);
    assert_eq!(git(root, &["ls-tree", "--name-only", "HEAD"]), "A.ts\na.ts");

    let before = tree_bytes(root);
    let result = read_snapshots(root, None, Path::new("."));
    if aliases {
        let error = result.err().expect("expected a snapshot path collision");
        assert!(
            error.contains("collision") && error.contains("a.ts"),
            "{error}"
        );
    } else {
        let snapshots = result.unwrap();
        assert_eq!(
            fs::read_to_string(snapshots.base_path().join("A.ts")).unwrap(),
            five
        );
        assert_eq!(
            fs::read_to_string(snapshots.base_path().join("a.ts")).unwrap(),
            six
        );
        assert_eq!(
            fs::read_to_string(snapshots.candidate_path().join("A.ts")).unwrap(),
            six
        );
        assert!(
            snapshots
                .edits()
                .iter()
                .any(|edit| { edit.old_path == Some("A.ts") && edit.new_path == Some("A.ts") })
        );
    }
    assert_eq!(tree_bytes(root), before);
}

#[test]
fn cr005_rule_case_and_literal_git_directory_match_scan() {
    for (rule, contents, name, tracked) in [
        (".IGNORE", "!.cost.ts\n", ".cost.ts", false),
        (".GitIgnore", "!.cost.ts\n", ".cost.ts", true),
        ("Nested/.IGNORE", "!.cost.ts\n", "Nested/.cost.ts", true),
        (".IGNORE", "cost.ts\n", "cost.ts", true),
        (".ignore", "!.GIT/\n", ".GIT/cost.ts", false),
    ] {
        let repo = fixture();
        let root = repo.path();
        let source = root.join("Src");
        let cost = source.join(name);
        fs::create_dir_all(source.join(rule).parent().unwrap()).unwrap();
        fs::write(source.join("base.ts"), "function baseline() {}\n").unwrap();
        fs::write(source.join(rule), contents).unwrap();
        if tracked {
            fs::write(&cost, "function cost(a) { return a; }\n").unwrap();
        }
        git(root, &["add", "-f", "."]);
        git(root, &["commit", "-m", "base"]);
        let direct_base = analyze(&source, Policy::default(), None).unwrap();

        fs::create_dir_all(cost.parent().unwrap()).unwrap();
        fs::write(&cost, "function cost(a,b,c,d,e,f) { return a; }\n").unwrap();
        let snapshots = read_snapshots(root, None, Path::new("Src")).unwrap();
        if rule == ".IGNORE" {
            let rule_names: Vec<_> = fs::read_dir(snapshots.candidate_path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .filter(|name| name.eq_ignore_ascii_case(".ignore"))
                .collect();
            if source.join(".ignore").exists() {
                assert_eq!(rule_names, [".ignore"]);
            } else {
                assert!(rule_names.is_empty());
            }
        }
        for (path, direct) in [
            (snapshots.base_path(), direct_base),
            (
                snapshots.candidate_path(),
                analyze(&source, Policy::default(), None).unwrap(),
            ),
        ] {
            let actual = analyze(path, Policy::default(), None).unwrap();
            assert_eq!(
                serde_json::to_value(actual).unwrap(),
                serde_json::to_value(direct).unwrap(),
                "{rule} {name}"
            );
        }
    }
}

#[test]
fn cr005_selection_uses_literal_directory_names() {
    let repo = fixture();
    let root = repo.path();
    let source = root.join("Src/Nested");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("cost.ts"),
        "function cost(a,b,c,d,e,f) { return a; }\n",
    )
    .unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "base"]);

    for scope in ["src", "Src/nESTed"] {
        let selected = root.join(scope);
        let result = read_snapshots(root, None, Path::new(scope));
        if !selected.exists() {
            assert!(result.is_err(), "{scope}");
            continue;
        }
        let snapshots = result.unwrap();
        assert!(snapshots.edits().is_empty(), "{scope}");
        let direct = analyze(&selected, Policy::default(), None).unwrap();
        let base = analyze(snapshots.base_path(), Policy::default(), None).unwrap();
        let candidate = analyze(snapshots.candidate_path(), Policy::default(), None).unwrap();
        assert_eq!(
            serde_json::to_value(&base).unwrap(),
            serde_json::to_value(direct).unwrap()
        );
        assert_eq!(
            compare_changes(
                Scan {
                    revision: snapshots.base_sha(),
                    scope,
                    report: &base
                },
                Scan {
                    revision: snapshots.candidate_id(),
                    scope,
                    report: &candidate
                },
                &snapshots.edits(),
            )
            .verdict,
            "continue"
        );
    }
    assert!(read_snapshots(root, None, Path::new(".GIT")).is_err());
}

#[cfg(unix)]
#[test]
fn cr005_rule_link_case_and_git_metadata() {
    use std::os::unix::fs::symlink;

    let repo = fixture();
    let root = repo.path();
    fs::write(root.join("base.ts"), "function baseline() {}\n").unwrap();
    fs::write(root.join("rules"), "!.cost.ts\n").unwrap();
    fs::write(
        root.join(".cost.ts"),
        "function cost(a,b,c,d,e,f) { return a; }\n",
    )
    .unwrap();
    symlink("rules", root.join(".IGNORE")).unwrap();
    git(root, &["add", "-f", "."]);
    git(root, &["commit", "-m", "base"]);
    let direct = analyze(root, Policy::default(), None).unwrap();
    let snapshots = read_snapshots(root, None, Path::new(".")).unwrap();
    for path in [snapshots.base_path(), snapshots.candidate_path()] {
        let actual = analyze(path, Policy::default(), None).unwrap();
        assert_eq!(actual.verdict, direct.verdict);
        assert_eq!(actual.summary.files, direct.summary.files);
    }

    fs::remove_file(root.join(".IGNORE")).unwrap();
    symlink(".GIT/HEAD", root.join(".ignore")).unwrap();
    let before = tree_bytes(root);
    assert!(read_snapshots(root, None, Path::new(".")).is_err());
    assert_eq!(tree_bytes(root), before);
}

#[test]
fn cr005_rejects_selected_metadata_at_either_root() {
    let repo = fixture();
    let root = repo.path();
    let source = root.join("src");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("base.ts"), "function baseline() {}\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "base"]);
    fs::create_dir(source.join(".git")).unwrap();
    fs::write(
        source.join(".git/cost.ts"),
        "function cost(a,b,c,d,e,f) { return a; }\n",
    )
    .unwrap();
    for scope in ["src", "."] {
        assert!(read_snapshots(root, None, Path::new(scope)).is_ok());
    }
    fs::write(source.join(".ignore"), "!.git/\n").unwrap();
    for scope in ["src", "."] {
        let direct = analyze(&root.join(scope), Policy::default(), None).unwrap();
        assert!(
            direct
                .files
                .iter()
                .any(|file| Path::new(&file.path).ends_with(".git/cost.ts"))
        );
        let result = read_snapshots(root, None, Path::new(scope));
        assert!(
            result.err().is_some_and(|error| error.contains(".git")),
            "{scope}"
        );
    }
}

#[cfg(windows)]
#[test]
fn cr005_windows_hidden_attribute_controls_candidate_selection() {
    let repo = fixture();
    let root = repo.path();
    fs::write(root.join("base.ts"), "function baseline() {}\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "base"]);
    let cost = root.join("cost.ts");
    fs::write(&cost, "function cost(a,b,c,d,e,f) { return a; }\n").unwrap();
    assert!(
        Command::new("attrib")
            .arg("+H")
            .arg(&cost)
            .status()
            .unwrap()
            .success()
    );

    for included in [false, true] {
        if included {
            fs::write(root.join(".ignore"), "!cost.ts\n").unwrap();
        }
        let direct = analyze(root, Policy::default(), None).unwrap();
        assert_eq!(
            direct.files.iter().any(|file| file.path == "cost.ts"),
            included
        );
        let snapshots = read_snapshots(root, None, Path::new(".")).unwrap();
        assert_eq!(
            snapshots.candidate_path().join("cost.ts").exists(),
            included
        );
        assert_eq!(
            snapshots.candidate_exclusions().contains(&"cost.ts".into()),
            !included
        );
    }
}

#[test]
fn cr005_missing_case_evidence_fails_closed() {
    for variant in [".IGNORE", ".GitIgnore"] {
        let repo = fixture();
        let root = repo.path();
        let nested = root.join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(root.join("anchor.ts"), "function anchor() {}\n").unwrap();
        fs::write(
            nested.join(".cost.ts"),
            "function cost(a,b,c,d,e,f) { return a; }\n",
        )
        .unwrap();
        fs::write(nested.join(variant), "!.cost.ts\n").unwrap();
        git(root, &["add", "-f", "."]);
        git(root, &["commit", "-m", "base"]);
        fs::remove_file(nested.join(variant)).unwrap();

        let error = read_snapshots(root, None, Path::new(".")).err().unwrap();
        assert!(
            error.contains("Cannot establish source rule lookup"),
            "{error}"
        );
    }
}

#[test]
fn cr005_candidate_canonical_rule_does_not_activate_committed_variant() {
    for (variant, canonical) in [(".IGNORE", ".ignore"), (".GitIgnore", ".gitignore")] {
        let repo = fixture();
        let root = repo.path();
        let nested = root.join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(root.join("anchor.ts"), "function anchor() {}\n").unwrap();
        fs::write(
            nested.join(".cost.ts"),
            "function cost(a,b,c,d,e,f) { return a; }\n",
        )
        .unwrap();
        fs::write(nested.join(variant), "!.cost.ts\n").unwrap();
        git(root, &["add", "-f", "."]);
        git(root, &["commit", "-m", "base"]);
        let sensitive = !nested.join(canonical).exists();
        fs::write(nested.join(canonical), "!.cost.ts\n").unwrap();
        let snapshots = read_snapshots(root, None, Path::new(".")).unwrap();
        assert_eq!(
            snapshots
                .base_exclusions()
                .contains(&"nested/.cost.ts".into()),
            sensitive
        );
        let base = analyze(snapshots.base_path(), Policy::strict(), None).unwrap();
        let candidate = analyze(snapshots.candidate_path(), Policy::strict(), None).unwrap();
        let report = compare_changes(
            Scan {
                revision: snapshots.base_sha(),
                scope: ".",
                report: &base,
            },
            Scan {
                revision: snapshots.candidate_id(),
                scope: ".",
                report: &candidate,
            },
            &snapshots.edits(),
        );
        if sensitive {
            assert_eq!(report.verdict, "review", "{:?}", report.errors);
        }
    }
}

const FIVE: &str = "function cost(a,b,c,d,e) {\n  return a;\n}\n";
const SIX: &str = "function cost(a,b,c,d,e,f) {\n  return a;\n}\n";

fn commit_file(root: &Path, name: &str, body: &str) {
    fs::write(root.join(name), body).unwrap();
    git(root, &["add", name]);
    git(root, &["commit", "-m", name]);
}

#[cfg(unix)]
#[test]
fn cr033_git_paths_preserve_whitespace_and_compose_with_selection() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("répo \n");
    let folder = root.join(" área\nweb \n");
    let source = folder.join("core");
    fs::create_dir_all(&source).unwrap();
    git(&root, &["init", "--template="]);
    commit_file(&source, "cost.ts", FIVE);
    fs::write(source.join("cost.ts"), SIX).unwrap();

    let snapshots = read_snapshots(&folder, None, Path::new("core")).unwrap();
    let base = snapshots.base_path().join("cost.ts");
    let candidate = snapshots.candidate_path().join("cost.ts");
    assert_eq!(fs::read_to_string(base).unwrap(), FIVE);
    assert_eq!(fs::read_to_string(candidate).unwrap(), SIX);
    let files = &snapshots.churn().files;
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "cost.ts");
    assert_eq!(files[0].base_path.as_deref(), Some("cost.ts"));
    assert_eq!(files[0].commits, Some(1));
}

#[test]
fn cr033_nested_selection_rejects_metadata_and_escapes() {
    let repo = fixture();
    let root = repo.path();
    let folder = root.join("app");
    fs::create_dir(&folder).unwrap();
    commit_file(&folder, "cost.ts", FIVE);
    for selection in [Path::new(".."), root, Path::new(".git")] {
        assert!(read_snapshots(&folder, None, selection).is_err());
    }
    for metadata in [root.join(".git/objects"), folder.join(".git/data")] {
        fs::create_dir_all(&metadata).unwrap();
        assert!(read_snapshots(&metadata, None, Path::new(".")).is_err());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root, folder.join("alias")).unwrap();
        assert!(read_snapshots(&folder, None, Path::new("alias/app")).is_err());
    }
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

/// Commits each file in the given order, touched `extra` more times, then edits
/// every file and adds one untracked file in the working tree.
fn churn_fixture(order: &[(&str, usize)]) -> tempfile::TempDir {
    let repo = fixture();
    let root = repo.path();
    for (name, extra) in order {
        commit_file(root, name, FIVE);
        for n in 0..*extra {
            let body = format!("{FIVE}// touch {n}\n");
            commit_file(root, name, &body);
        }
    }
    for (name, _) in order {
        fs::write(root.join(name), SIX).unwrap();
    }
    fs::write(root.join("added.ts"), FIVE).unwrap();
    repo
}

fn hotspots(json: &serde_json::Value) -> Vec<(String, u64)> {
    json["churn"]["hotspots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["path"].as_str().unwrap().into(),
                h["commits"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn pairs(items: &[(&str, u64)]) -> Vec<(String, u64)> {
    items.iter().map(|(p, n)| ((*p).into(), *n)).collect()
}

#[test]
fn cr009_ranks_by_churn_without_changing_verdicts() {
    let forward = churn_fixture(&[("a.ts", 0), ("b.ts", 2), ("c.ts", 2), ("d.ts", 1)]);
    let reverse = churn_fixture(&[("d.ts", 1), ("c.ts", 2), ("b.ts", 2), ("a.ts", 0)]);
    let (one, code_one) = crapy(forward.path(), &["--diff"]);
    let (two, code_two) = crapy(reverse.path(), &["--diff"]);
    let expected = pairs(&[
        ("b.ts", 3),
        ("c.ts", 3),
        ("d.ts", 2),
        ("a.ts", 1),
        ("added.ts", 0),
    ]);
    assert_eq!(hotspots(&one), expected);
    assert_eq!(hotspots(&two), expected);
    assert_eq!((code_one, code_two), (1, 1));
    assert_eq!(one["churn"]["inspected"], 9);
    assert_eq!(one["churn"]["shallow"], false);
    assert_eq!(one["churn"]["diagnostics"], serde_json::json!([]));
    let added = one["churn"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == "added.ts")
        .unwrap();
    assert_eq!(added["commits"], 0);
    assert!(added["base_path"].is_null());
    assert_eq!(one["verdict"], two["verdict"]);
    assert_eq!(one["comparison"]["verdict"], two["comparison"]["verdict"]);
    assert_eq!(one["comparison"]["changes"], two["comparison"]["changes"]);

    // Negative control: ranking is stable for any input order.
    let snapshots = read_snapshots(forward.path(), None, Path::new(".")).unwrap();
    let files = &snapshots.churn().files;
    assert_eq!(
        files
            .iter()
            .map(|file| (file.path.as_str(), file.base_path.as_deref(), file.commits))
            .collect::<Vec<_>>(),
        [
            ("added.ts", None, Some(0)),
            ("a.ts", Some("a.ts"), Some(1)),
            ("b.ts", Some("b.ts"), Some(3)),
            ("c.ts", Some("c.ts"), Some(3)),
            ("d.ts", Some("d.ts"), Some(2)),
        ]
    );
    let mut flipped = files.clone();
    flipped.reverse();
    let ranked = crapy::git::rank_hotspots(files);
    assert_eq!(ranked, crapy::git::rank_hotspots(&flipped));
    assert_eq!(
        ranked,
        [
            ("b.ts", 3),
            ("c.ts", 3),
            ("d.ts", 2),
            ("a.ts", 1),
            ("added.ts", 0)
        ]
    );
}

#[test]
fn cr009_shallow_history_changes_only_churn() {
    let origin = churn_fixture(&[("a.ts", 0), ("b.ts", 2)]);
    let (full, full_code) = crapy(origin.path(), &["--diff", "--ratchet"]);
    // The clone starts from the same committed tree, then gets the same edits.
    let parent = tempfile::tempdir().unwrap();
    let clone = parent.path().join("clone");
    let url = format!("file://{}", origin.path().display());
    git(
        parent.path(),
        &["clone", "--depth", "1", &url, clone.to_str().unwrap()],
    );
    for name in ["a.ts", "b.ts"] {
        fs::write(clone.join(name), SIX).unwrap();
    }
    fs::write(clone.join("added.ts"), FIVE).unwrap();
    let (shallow, shallow_code) = crapy(&clone, &["--diff", "--ratchet"]);
    assert_eq!(full_code, shallow_code);
    assert_eq!(full["verdict"], shallow["verdict"]);
    assert_eq!(
        full["comparison"]["changes"],
        shallow["comparison"]["changes"]
    );
    assert_eq!(full["churn"]["inspected"], 4);
    assert_eq!(full["churn"]["shallow"], false);
    assert_eq!(shallow["churn"]["inspected"], 1);
    assert_eq!(shallow["churn"]["shallow"], true);
    assert!(
        !shallow["churn"]["diagnostics"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        hotspots(&shallow),
        pairs(&[("a.ts", 1), ("b.ts", 1), ("added.ts", 0)])
    );
}

#[test]
fn cr009_window_stops_at_one_hundred_first_parent_commits() {
    let repo = fixture();
    let root = repo.path();
    commit_file(root, "old.ts", FIVE);
    commit_file(root, "hot.ts", FIVE);
    for n in 0..98 {
        let message = format!("filler {n}");
        git(root, &["commit", "--allow-empty", "-m", &message]);
    }
    commit_file(root, "hot.ts", &format!("{FIVE}// again\n"));
    // 101 commits exist, so the oldest falls outside the window.
    fs::write(root.join("old.ts"), SIX).unwrap();
    fs::write(root.join("hot.ts"), SIX).unwrap();
    let (json, code) = crapy(root, &["--diff"]);
    assert_eq!(code, 1);
    assert_eq!(json["churn"]["inspected"], 100);
    assert_eq!(json["churn"]["window"], 100);
    assert_eq!(hotspots(&json), pairs(&[("hot.ts", 2), ("old.ts", 0)]));
}

#[test]
fn cr009_unavailable_history_is_null_and_keeps_the_verdict() {
    let repo = fixture();
    let root = repo.path();
    commit_file(root, "a.ts", FIVE);
    commit_file(root, "b.ts", FIVE);
    fs::write(root.join("a.ts"), SIX).unwrap();
    fs::write(root.join("new.ts"), FIVE).unwrap();
    let (intact, intact_code) = crapy(root, &["--diff", "--ratchet"]);
    // Remove the parent commit object so the walk from the base fails.
    let parent = git(root, &["rev-parse", "HEAD^"]);
    let object = root
        .join(".git/objects")
        .join(&parent[..2])
        .join(&parent[2..]);
    let mut mode = fs::metadata(&object).unwrap().permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        mode.set_mode(mode.mode() | 0o200);
    }
    #[cfg(not(unix))]
    mode.set_readonly(false);
    fs::set_permissions(&object, mode).unwrap();
    fs::remove_file(object).unwrap();
    let (broken, broken_code) = crapy(root, &["--diff", "--ratchet"]);
    assert_eq!(intact_code, broken_code);
    assert_eq!(intact["verdict"], broken["verdict"]);
    assert_eq!(
        intact["comparison"]["changes"],
        broken["comparison"]["changes"]
    );
    let files = broken["churn"]["files"].as_array().unwrap();
    let a = files.iter().find(|f| f["path"] == "a.ts").unwrap();
    let new = files.iter().find(|f| f["path"] == "new.ts").unwrap();
    assert!(a["commits"].is_null());
    assert_eq!(new["commits"], 0);
    assert!(
        !broken["churn"]["diagnostics"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(hotspots(&broken), pairs(&[("new.ts", 0)]));
}

#[test]
fn cr009_follows_first_parent_and_stops_at_the_explicit_base() {
    let repo = fixture();
    let root = repo.path();
    commit_file(root, "a.ts", FIVE);
    let main = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]);
    git(root, &["checkout", "-b", "side"]);
    commit_file(root, "a.ts", &format!("{FIVE}// side 1\n"));
    commit_file(root, "a.ts", &format!("{FIVE}// side 2\n"));
    commit_file(root, "side.ts", FIVE);
    git(root, &["checkout", &main]);
    commit_file(root, "other.ts", FIVE);
    git(root, &["merge", "--no-ff", "side", "-m", "merge"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    // Commits after the selected base must not count.
    commit_file(root, "a.ts", &format!("{FIVE}// after 1\n"));
    commit_file(root, "a.ts", &format!("{FIVE}// after 2\n"));
    fs::write(root.join("a.ts"), SIX).unwrap();
    fs::write(root.join("other.ts"), SIX).unwrap();
    let (json, code) = crapy(root, &[&format!("--diff={base}")]);
    assert_eq!(code, 1);
    assert_eq!(json["comparison"]["base"], base.as_str());
    // First parent from the base: merge, other.ts and the first a.ts commit.
    assert_eq!(json["churn"]["inspected"], 3);
    // a.ts: its first commit plus the merge that brings the side work in. Not the
    // side commits and not the two commits after the base.
    assert_eq!(hotspots(&json), pairs(&[("a.ts", 2), ("other.ts", 1)]));

    // Negative control: the default base (HEAD) sees the later commits.
    let (later, _) = crapy(root, &["--diff"]);
    assert_eq!(later["churn"]["inspected"], 5);
    assert_eq!(hotspots(&later), pairs(&[("a.ts", 4), ("other.ts", 1)]));
}

// CR-010: local and CI checks agree, and comment state never decides.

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

fn fresh_checkout(origin: &Path, parent: &Path, branch: &str) -> std::path::PathBuf {
    let clone = parent.join("ci");
    let url = format!("file://{}", origin.display());
    git(
        parent,
        &["clone", "--no-local", &url, clone.to_str().unwrap()],
    );
    git(&clone, &["checkout", branch]);
    clone
}

#[test]
fn cr010_fresh_checkout_with_explicit_merge_base_matches_local() {
    let repo = fixture();
    let root = repo.path();
    commit_file(root, "a.ts", FIVE);
    let main = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]);
    git(root, &["checkout", "-b", "feature"]);

    // Local: the edit is still uncommitted.
    fs::write(root.join("a.ts"), SIX).unwrap();
    let (local, local_code) = crapy(root, &["--diff=HEAD", "--ratchet"]);
    assert_eq!(local_code, 1);
    assert_eq!(local["verdict"], "review");

    // CI: the same tree arrives as a committed PR head and the base moved on.
    git(root, &["add", "a.ts"]);
    git(root, &["commit", "-m", "edit"]);
    git(root, &["checkout", &main]);
    commit_file(root, "unrelated.ts", FIVE);
    let merge_base = git(root, &["merge-base", &main, "feature"]);
    let parent = tempfile::tempdir().unwrap();
    let ci = fresh_checkout(root, parent.path(), "feature");
    let before = tree_bytes(&ci);
    let base_arg = format!("--diff={merge_base}");
    let (remote, remote_code) = crapy(&ci, &[&base_arg, "--ratchet"]);
    assert_eq!(remote_code, local_code);
    assert_eq!(remote["comparison"]["base"], merge_base.as_str());
    assert_eq!(remote["verdict"], local["verdict"]);
    assert_eq!(
        remote["comparison"]["changes"],
        local["comparison"]["changes"]
    );
    assert_eq!(before, tree_bytes(&ci));

    // Negative control: restoring five parameters clears both checks.
    git(root, &["checkout", "feature"]);
    fs::write(root.join("a.ts"), FIVE).unwrap();
    let (fixed_local, fixed_local_code) = crapy(root, &["--diff=HEAD", "--ratchet"]);
    git(root, &["add", "a.ts"]);
    git(root, &["commit", "-m", "restore"]);
    let parent = tempfile::tempdir().unwrap();
    let ci = fresh_checkout(root, parent.path(), "feature");
    let (fixed_remote, fixed_remote_code) = crapy(&ci, &[&base_arg, "--ratchet"]);
    assert_eq!((fixed_local_code, fixed_remote_code), (0, 0));
    assert_eq!(fixed_local["verdict"], "continue");
    assert_eq!(fixed_remote["verdict"], "continue");

    // A base that cannot be resolved never falls back to a passing scan.
    let missing = format!("--diff={}", "0".repeat(40));
    let (lost, lost_code) = crapy(&ci, &[&missing, "--ratchet"]);
    assert_eq!(lost_code, 2);
    assert_eq!(lost["verdict"], "unverified");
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
