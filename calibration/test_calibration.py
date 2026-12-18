import json
import subprocess
import tomllib
import unittest

import numpy as np
from corpus import BASE, MANIFEST, METRICS, Engine, eligible, manifest, sha, study_lock
from fit import alerts, curves, cutoff, estimate, prepare
from labels import CSV_SHA
from validate import choose_line_limit, equal_penalty, split_folds


class CalibrationTests(unittest.TestCase):
    def test_equal_project_mass_then_line_weighting(self):
        small = np.array([[1, 0, 1, 1, 0, 0, 0], [3, 0, 1, 3, 0, 0, 0]])
        large = np.tile([7, 0, 1, 100, 0, 0, 0], (500, 1))
        values, h = curves([small, large], 0)
        np.testing.assert_allclose(h.mean(axis=0), [0.125, 0.375, 0.5])
        self.assertEqual(cutoff(values, h.mean(axis=0), 50), 3)
        self.assertEqual(cutoff(values, h.mean(axis=0), 51), 7)
        self.assertEqual(estimate([small, large]), estimate([small, large]))

    def test_duplicate_and_holdout_filtering(self):
        rows = [
            [1, 1, body, 1, 0, 0, lines, 0, 0, 0]
            for body, lines in [("a", 1), ("b", 2), ("a", 1), ("c", 0)]
        ]
        x, seen, stats = prepare({"rows": rows, "stats": {}}, {"b"})
        self.assertEqual(len(x), 1)
        self.assertEqual(seen, {"a"})
        for key in ["training_overlap", "duplicate_body", "zero_lines"]:
            self.assertEqual(stats[key], 1)
        with self.assertRaises(ValueError):
            prepare({"rows": rows, "stats": {}}, {"a", "b"})

    def test_project_grouping(self):
        x = np.arange(100).reshape(50, 2)
        groups = np.repeat(np.arange(25), 2)
        y = np.tile([0, 1], 25)
        tested = []
        for train, test in split_folds(x, y, groups):
            self.assertFalse(set(groups[train]).intersection(groups[test]))
            tested.extend(test)
        self.assertEqual(sorted(tested), list(range(len(y))))

    def test_separate_limit_selection(self):
        self.assertEqual(
            choose_line_limit(np.array([1, 4, 10, 20]), np.array([0, 0, 1, 1])), 4
        )
        matrix = np.array([[1] * 7, [1, 1, 1, 2, 1, 1, 1]])
        self.assertEqual(alerts(matrix, dict.fromkeys(METRICS, 1))["functions"], 1)

    def test_only_selected_production_paths(self):
        for path in [
            "src/test_data/f.ts",
            "src/foo.spec.ts",
            "src/x.d.ts",
            "src/../f.ts",
            "src/examples/f.ts",
            "source/a.ts",
            "src/a.ts.map",
        ]:
            self.assertFalse(eligible(path, "typescript", ["src"]))
        self.assertTrue(eligible("src/api/x.tsx", "typescript", ["src"]))

    def test_summary_matches_policies_and_manifest(self):
        results = json.loads((BASE / "research/threshold-results.json").read_text())
        self.assertEqual(results["manifest_sha256"], sha(MANIFEST))
        self.assertEqual(results["cargo_lock_sha256"], sha(study_lock()))
        self.assertEqual(
            sum(len(x["projects"]) for x in results["languages"].values()),
            len(manifest()),
        )
        for lang, info in results["languages"].items():
            policy = BASE / "profiles/pilot-v1" / (lang + ".toml")
            cli = subprocess.run(
                [
                    BASE / "target/release/crapy",
                    BASE / "examples/mixed",
                    "--config",
                    policy,
                    "--json",
                ],
                capture_output=True,
                check=True,
            )
            data = json.loads(cli.stdout)
            self.assertEqual(info["policy"], {k: data["policy"][k] for k in METRICS})

    def test_java_profile_matches_validation_and_sources(self):
        results = json.loads((BASE / "research/mlcq-results.json").read_text())
        profile = tomllib.loads(
            (BASE / "profiles/mlcq-java-v1/length.toml").read_text()
        )
        self.assertEqual(profile, {"code_lines": results["length_gate"]["refit_all"]})
        self.assertEqual(results["dataset_sha256"], CSV_SHA)
        self.assertEqual(
            results["sources_sha256"], sha(BASE / "calibration/mlcq-lock.tsv")
        )
        for key in ["positives", "projects", "methods"]:
            total = results["observations" if key == "methods" else key]
            self.assertEqual(sum(fold[key] for fold in results["folds"]), total)
        with Engine() as engine:
            self.assertEqual(results["header"], engine.header)
            self.assertEqual(
                json.loads((BASE / "research/threshold-results.json").read_text())[
                    "header"
                ],
                engine.header,
            )

    def test_measurement_and_penalties_match_runtime(self):
        source = "function f(a,b,c,d,e,f){ if(a && b && c && d && e) return 1; else return 1;}"
        import tempfile
        from pathlib import Path

        with tempfile.TemporaryDirectory() as tmp, Engine() as engine:
            path = Path(tmp) / "f.ts"
            path.write_text(source)
            raw = engine.scan("f.ts", source)["rows"][0]
            cli = subprocess.run(
                [BASE / "target/release/crapy", path, "--json", "--health-model", "v1"],
                capture_output=True,
                check=False,
            )
            self.assertEqual(cli.returncode, 1)
            f = json.loads(cli.stdout)["files"][0]["functions"][0]
            self.assertEqual(raw[3:], [f[k] for k in METRICS])
            penalty = equal_penalty(np.array([raw[3:]]), engine.header["policy"])[0, 0]
            self.assertEqual(100 - penalty, f["structural_health"])
