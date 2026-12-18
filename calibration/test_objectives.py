import json
import subprocess
import unittest

import numpy as np
from corpus import BASE, METRICS
from export_objectives import OUTCOMES, OUTPUT, export
from objectives import DESIGNS, RESULT, features, fit_folds, paired


class ObjectiveTests(unittest.TestCase):
    def test_project_labels_cannot_affect_own_predictions_or_model(self):
        groups = np.repeat(["a", "b", "c"], 2)
        x = np.array(
            [[100, 12], [200, 14], [1, 1], [2, 4], [3, 2], [4, 3]], dtype=float
        )
        y = np.array([0, 1, 0.1, 0.4, 0.7, 0.9])
        predictions, _, slopes = fit_folds(x, y, groups)
        y[:2] = [1, 0]
        changed, _, changed_slopes = fit_folds(x, y, groups)
        np.testing.assert_array_equal(predictions[:2], changed[:2])
        np.testing.assert_array_equal(slopes[0], changed_slopes[0])
        x[:2, :] *= 100
        np.testing.assert_array_equal(slopes[0], fit_folds(x, y, groups)[2][0])
        self.assertTrue(np.all(slopes >= 0))
        with self.assertRaises(ValueError):
            fit_folds(x[:2], y[:2], groups[:2])

    def test_pairing_retains_ties(self):
        same = np.array([0.1, 0.2, 0.3])
        self.assertEqual(paired(same, same)["bootstrap_95"], [0, 0])
        effect = paired(np.array([0.2, 0.2, 0]), same)
        self.assertEqual((effect["improved"], effect["worsened"]), (1, 1))
        self.assertAlmostEqual(effect["delta_mae"], -0.2 / 3)

    def test_missing_data_and_scope_mismatches_fail(self):
        with self.assertRaises(ValueError):
            features([[]], "file")
        with self.assertRaises(ValueError):
            features([[[0] * 7 + [None]]], "method")
        with self.assertRaises(ValueError):
            features([[[], []]], "method")

    def test_reference_cohorts_and_counts(self):
        current = json.loads(RESULT.read_text())["outcomes"]
        previous = json.loads((BASE / "research/human-results.json").read_text())[
            "experiments"
        ]
        for study in previous.values():
            for name, result in study["outcomes"].items():
                row = current[name]
                self.assertEqual(row["observations"], study["observations"])
                self.assertEqual(len(row["project_mae"]), study["projects"])
                self.assertAlmostEqual(
                    row["models"]["counts"]["macro_mae"],
                    result["macro_mae"]["raw_without_identical"],
                    places=5,
                )
        self.assertEqual(current["long_method"]["observations"], 397)
        self.assertEqual(current["long_method"]["projects"], 193)
        self.assertEqual(
            current["long_method_priority"]["models"]["combined"]["eligible_projects"],
            7,
        )

    def test_export_and_rust_contributions(self):
        profile = export()
        self.assertEqual(profile, json.loads(OUTPUT.read_text()))
        proc = subprocess.run(
            [
                BASE / "target/release/crapy",
                BASE / "examples/Shipping.java",
                "--json",
                "--health-model",
                "v3",
            ],
            capture_output=True,
            check=True,
        )
        file = json.loads(proc.stdout)["files"][0]
        rows = [
            [*(f[k] for k in METRICS), f["experimental"]] for f in file["functions"]
        ]
        self.assertEqual(len(rows), 2)
        values = features([rows], "file")["combined"][0]
        inputs = dict(zip(DESIGNS["combined"], values, strict=True))
        self.assertGreater(inputs["duplication"], 0)
        for target, model, estimate in zip(
            OUTCOMES, profile["models"], file["objective_estimates"], strict=True
        ):
            self.assertEqual(estimate["model"], f"java_file.{target}.v1")
            expected = {
                k: v * inputs[k]
                for k, v in model["slopes"].items()
                if v * inputs[k] > 0
            }
            actual = {t["metric"]: t["points"] for t in estimate["contributions"]}
            self.assertEqual(set(actual), set(expected))
            for k, value in expected.items():
                self.assertAlmostEqual(actual[k], value, places=10)
            self.assertAlmostEqual(
                estimate["value"],
                np.clip(model["intercept"] + sum(expected.values()), 0, 1),
                places=10,
            )
