import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from statistics import median

from check_v3 import GROUPS, RESULT, losses
from corpus import BASE, MANIFEST, METRICS, manifest, sha, study_lock
from scales_v3 import OUTPUT, V2


class DimensionTests(unittest.TestCase):
    def test_reference_scales_only_use_training_projects(self):
        path = BASE / "research/v3-scales.json"
        reference = json.loads(path.read_text())
        profile = json.loads(OUTPUT.read_text())
        report = json.loads(RESULT.read_text())
        self.assertEqual(report["profile_sha256"], sha(OUTPUT))
        self.assertEqual(report["model"], profile["id"])
        self.assertEqual(profile["v2_sha256"], sha(V2))
        self.assertEqual(profile["reference_sha256"], sha(path))
        self.assertEqual(reference["lock_sha256"], sha(study_lock()))
        self.assertEqual(reference["manifest_sha256"], sha(MANIFEST))
        self.assertEqual(
            set(reference["training"]),
            {
                s["language"] + "/" + s["project"]
                for s in manifest()
                if s["split"] == "train"
            },
        )
        self.assertEqual(
            set(profile["scales"]), {m for terms in GROUPS.values() for m in terms}
        )
        for name, scale in profile["scales"].items():
            self.assertEqual(
                scale, max(1, median(p[name] for p in reference["p90"].values()))
            )

    def test_cli_and_offline_dimensions_agree(self):
        source = """def example(a,b):
    x = a + b
    x += 1
    if a and b or x > 0:
        if b:
            return x
        else:
            return x
    return b

def repeat():
    save()
    save()
    save()

def empty():
    pass
"""
        profile = json.loads(OUTPUT.read_text())
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "probe.py"
            path.write_text(source)
            proc = subprocess.run(
                [BASE / "target/release/crapy", path, "--health-model", "v3", "--json"],
                capture_output=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 1)
            report = json.loads(proc.stdout)
        self.assertEqual(report["health_model"], profile["id"])
        functions = report["files"][0]["functions"]
        self.assertEqual(len(functions), 3)
        rows = [[*(f[k] for k in METRICS), f["experimental"]] for f in functions]
        expected = losses(rows, json.loads(V2.read_text()), profile)
        for i, f in enumerate(functions):
            self.assertAlmostEqual(
                f["structural_health"], 100 - expected["v3"][i], places=10
            )
            dims = {d["name"]: d["health"] for d in f["health_dimensions"]}
            self.assertEqual(set(dims), set(GROUPS))
            for group in GROUPS:
                self.assertAlmostEqual(dims[group], 100 - expected[group][i], places=10)
        self.assertEqual(functions[2]["structural_health"], 100)
        contributors = [
            {t["metric"] for t in f["health_points_lost"]} for f in functions[:2]
        ]
        self.assertIn("identical_branches", contributors[0])
        self.assertNotIn("local_duplicate_statements", contributors[0])
        self.assertIn("local_duplicate_statements", contributors[1])
