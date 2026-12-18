import json
import subprocess
import tempfile
import unittest
from pathlib import Path

import numpy as np
from check_v2 import RESULT, health
from corpus import BASE, METRICS, sha
from export_models import OUTPUT, export


class ScoringTests(unittest.TestCase):
    def test_artifacts_match_research(self):
        params = json.loads(OUTPUT.read_text())
        self.assertEqual(params, export())
        report = json.loads(RESULT.read_text())
        self.assertEqual(report["profile_sha256"], sha(OUTPUT))
        self.assertEqual(
            report["mlcq_lock_sha256"], sha(BASE / "calibration/mlcq-lock.tsv")
        )
        self.assertEqual(report["model"], "crapy-structural-v2")
        for model in [params["csharp_method"], *params["java_file"]]:
            self.assertEqual(model["slopes"][METRICS.index("identical_branches")], 0)

    def test_rust_matches_offline_models(self):
        params = export()
        source = """class Demo {
            int Merge(int x, int y, int z) {
                if (x > 0 && y > 0 || z > 0) {
                    if (y > x) { return x; } else { return x; }
                }
                return y;
            }
            int Twice(int x) { return x + x; }
        }"""
        with tempfile.TemporaryDirectory() as folder:
            for ext in ["cs", "java"]:
                (Path(folder) / f"Demo.{ext}").write_text(source)
            run = subprocess.run(
                [BASE / "target/release/crapy", folder, "--json"],
                capture_output=True,
                check=False,
            )
            self.assertEqual(run.returncode, 1)
            report = json.loads(run.stdout)
        self.assertEqual(report["health_model"], "crapy-structural-v2")
        self.assertEqual(len(report["files"]), 2)
        for file in report["files"]:
            functions = file["functions"]
            x = np.array([[f[k] for k in METRICS] for f in functions])
            self.assertTrue(np.all(x[0] > 0))
            expected = health(x, params["scales"])
            for index, f in enumerate(functions):
                self.assertAlmostEqual(
                    f["structural_health"], expected[index], places=10
                )
                terms = f["health_points_lost"]
                self.assertAlmostEqual(
                    sum(t["points"] for t in terms), 100 - expected[index], places=10
                )
                if file["language"] == "csharp":
                    self.check_estimate(
                        f["estimates"][0], params["csharp_method"], x[index]
                    )
            if file["language"] == "java":
                for estimate, model in zip(
                    file["estimates"], params["java_file"], strict=True
                ):
                    self.check_estimate(estimate, model, x.sum(axis=0))

    def check_estimate(self, estimate, model, values):
        self.assertEqual(estimate["model"], model["id"])
        terms = np.log1p(values) * model["slopes"]
        result = np.clip(model["intercept"] + terms.sum(), 0, 1)
        self.assertAlmostEqual(estimate["value"], result, places=10)
        contributed = {
            item["metric"]: item["points"] for item in estimate["contributions"]
        }
        np.testing.assert_allclose([contributed.get(k, 0) for k in METRICS], terms)
