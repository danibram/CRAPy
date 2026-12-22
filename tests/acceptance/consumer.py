# Purpose: Build a clean downstream crate against the packaged library and check the Rust contract.
# Invariants: Works offline from the package cargo would publish, never from the checkout's own sources.
#   Inputs can be written as literals. Results cannot, so a minor release may add fields to them.
# Verify: python3 -I tests/acceptance/consumer.py -v
"""Check the packaged Rust API from a separate crate."""

import json
import os
import re
import shutil
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
USE = """
use crapy::{ChangedHunk, HealthModel, LineChange, PathEdit, Policy, Scan};
use std::path::Path;

fn main() {
    let policy = Policy { cognitive: 1, ..Policy::default() };
    let old = crapy::analyze(Path::new("old"), policy.clone(), None).unwrap();
    let new = crapy::analyze_with_model(Path::new("new"), policy, None, HealthModel::default()).unwrap();
    let line = LineChange { start: 1, count: 1 };
    let changes = crapy::compare_changes(
        Scan { revision: "old", scope: "consumer", report: &old },
        Scan { revision: "new", scope: "consumer", report: &new },
        &[PathEdit {
            old_path: Some("a.js"),
            new_path: Some("a.js"),
            hunks: &[ChangedHunk { old: line, new: line }],
        }],
    );
    let function = &new.files[0].functions[0];
    println!(
        "{} {} {} {} {} {}",
        old.exit_code(), new.exit_code(), new.verdict, changes.verdict,
        function.name, new.findings_for(function)[0].metric,
    );
    assert_eq!(crapy::measure_source("a.js", "function f() {}").unwrap().functions.len(), 1);
    assert!(crapy::git::read_snapshots(Path::new("missing"), None, Path::new(".")).is_err());
    assert!(Policy::strict().cyclomatic.is_some());
}
"""
CLOSED = [
    "ChangeReport", "Contribution", "Dimension", "Distribution", "Estimate", "Experimental", "FileReport",
    "Finding", "Function", "FunctionComparison", "MetricChange", "MissingMeasurement", "Report",
    "RuleWorsening", "Summary", "git::Churn", "git::FileChurn", "hints::Extract", "hints::Hint", "hints::Hotspot", "hints::Measures",
]
OPEN = ["ChangedHunk", "LengthWarning", "LineChange", "Policy"]
ENUMS = {
    "ChangeStatus": ["Matched", "Added", "Removed"],
    "HealthModel": ["V1", "V2", "V3", "V3Language"],
    "ComparisonError<'_>": [
        "Incompatible { .. }", "Scan { .. }", "Path { .. }", "Edit { .. }", "Hunk { .. }", "Ambiguous { .. }", "MissingMeasurement { .. }",
    ],
}


class Consumer(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.folder.cleanup)
        cls.work = Path(cls.folder.name)
        cls.cargo("package", "--locked", "--no-verify", "--allow-dirty", cwd=ROOT)
        version = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
        with tarfile.open(TARGET / f"package/crapy-{version}.crate") as package:
            package.extractall(cls.work, filter="data")
        (cls.work / f"crapy-{version}").rename(cls.work / "crapy")
        app = cls.app = cls.work / "app"
        (app / "src").mkdir(parents=True)
        (app / "Cargo.toml").write_text(
            '[package]\nname = "consumer"\nversion = "0.0.0"\nedition = "2024"\n\n'
            '[dependencies]\ncrapy = { path = "../crapy" }\n')
        shutil.copy(ROOT / "Cargo.lock", app / "Cargo.lock")
        shutil.copy(ROOT / "rust-toolchain.toml", cls.work)
        for name, body in (("old", "return a;"), ("new", "if (a) { if (a.b) { return a; } }")):
            (app / name).mkdir()
            (app / name / "a.js").write_text(f"function f(a) {{ {body} }}\n")

    @classmethod
    def cargo(cls, command, *args, cwd=None, check=True):
        env = os.environ | {"CARGO_TARGET_DIR": str(TARGET), "CARGO_NET_OFFLINE": "true"}
        run = subprocess.run(["cargo", command, "--offline", *args], cwd=cwd or cls.app, env=env, capture_output=True, text=True)
        if check and run.returncode:
            raise AssertionError(run.stderr[-3000:])
        return run

    def errors(self, source):
        (self.app / "src/main.rs").write_text(source)
        run = self.cargo("check", "--message-format=json", check=False)
        messages = [json.loads(line) for line in run.stdout.splitlines()]
        found = [m["message"] for m in messages if m["reason"] == "compiler-message" and m["message"]["level"] == "error"]
        return [m for m in found if m["spans"]]

    def test_a_consumer_compares_two_folders(self):
        (self.app / "src/main.rs").write_text(USE)
        run = self.cargo("run", "--quiet")
        self.assertEqual(run.stdout, "0 1 review review f cognitive\n")

    def test_results_may_gain_fields_and_inputs_can_be_written(self):
        lines = [f"    let _ = |x: crapy::{name}| {{ let crapy::{name} {{}} = x; }};" for name in CLOSED]
        lines = [line.replace("ChangeReport|", "ChangeReport<'_>|").replace("MetricChange|", "MetricChange<'_>|") for line in lines]
        found = self.errors("fn main() {\n" + "\n".join(lines) + "\n}\n")
        for number, name in enumerate(CLOSED, 2):
            text = " ".join(m["rendered"] for m in found if m["spans"][0]["line_start"] == number)
            self.assertRegex(text, "non-exhaustive|private field|inaccessible field", name)
        for name in OPEN:
            text = "".join(m["rendered"] for m in self.errors(f"fn main() {{ let _ = |x: crapy::{name}| {{ let crapy::{name} {{}} = x; }}; }}"))
            self.assertIn("pattern does not mention", text, name)
            self.assertNotRegex(text, "non-exhaustive|private field|inaccessible field")

    def test_enums_may_gain_variants(self):
        for name, variants in ENUMS.items():
            plain = name.split("<")[0]
            arms = "".join(f"crapy::{plain}::{variant} => (), " for variant in variants)
            source = f"fn main() {{ let _ = |x: &crapy::{name}| match x {{ {arms}}}; }}"
            text = "".join(m["rendered"] for m in self.errors(source))
            self.assertIn("marked as non-exhaustive", text, name)
            self.assertEqual(self.errors(source.replace("}; }", "_ => () }; }")), [], name)


if __name__ == "__main__":
    unittest.main()
