import json
import subprocess
import unittest

from check_v3 import GROUPS, losses
from corpus import BASE, MANIFEST, METRICS, manifest, sha, study_lock
from language_profiles import LANGUAGES, PROFILE, REPORT, export
from scales_v3 import OUTPUT, V2


class LanguageProfileTests(unittest.TestCase):
    def test_holdout_integrity(self):
        self.assertEqual(json.loads(PROFILE.read_text()), export())
        report = json.loads(REPORT.read_text())
        self.assertEqual(
            report["inputs"],
            {p.name: sha(p) for p in (PROFILE, OUTPUT, MANIFEST, study_lock())},
        )
        self.assertEqual(
            set(report["projects"]),
            {
                s["language"] + "/" + s["project"]
                for s in manifest()
                if s["language"] in LANGUAGES and s["split"] == "holdout"
            },
        )
        for project in report["projects"].values():
            stats = project["stats"]
            self.assertEqual(
                stats["functions"],
                sum(
                    stats.get(k, 0)
                    for k in (
                        "retained",
                        "zero_lines",
                        "duplicate_body",
                        "training_overlap",
                    )
                ),
            )
            self.assertGreater(stats["retained"], 0)

    def test_each_language_matches_release_cli(self):
        profile = json.loads(PROFILE.read_text())
        v2 = json.loads(V2.read_text())
        report = json.loads(
            subprocess.check_output(
                [
                    BASE / "target/release/crapy",
                    BASE / "examples/mixed",
                    "--health-model",
                    "v3-language",
                    "--json",
                ]
            )
        )
        self.assertEqual(report["health_model"], profile["id"])
        seen = set()
        for file in report["files"]:
            language = file["language"]
            if language not in LANGUAGES:
                continue
            seen.add(language)
            for f in file["functions"]:
                self.assertEqual(f["applied_health_model"], profile["id"])
                row = [*(f[k] for k in METRICS), f["experimental"]]
                predicted = losses([row], v2, profile["languages"][language])
                self.assertAlmostEqual(
                    f["structural_health"], 100 - predicted["v3"][0], places=10
                )
                dimensions = {d["name"]: d["health"] for d in f["health_dimensions"]}
                for key in GROUPS:
                    self.assertAlmostEqual(
                        dimensions[key], 100 - predicted[key][0], places=10
                    )
        self.assertEqual(seen, set(LANGUAGES))
