"""Freeze structural scales and scope-specific human models for the Rust binary."""

import json
from statistics import median

from corpus import BASE, METRICS, sha, study_lock

OUTPUT = BASE / "profiles" / "models-v2.json"
THRESHOLDS = BASE / "research" / "threshold-results.json"
HUMAN = BASE / "research" / "human-results.json"


def export():
    benchmark = json.loads(THRESHOLDS.read_text())
    human = json.loads(HUMAN.read_text())
    for report in [benchmark, human]:
        if report["cargo_lock_sha256"] != sha(study_lock()):
            raise ValueError("Recheck the analyzer version before exporting models")
    projects = benchmark["languages"].values()
    scales = [
        max(1, median(p["measurements"][m]["quantiles"]["p90"] for p in projects))
        for m in METRICS
    ]

    def fitted(study, outcome):
        experiment = human["experiments"][study]
        result = experiment["outcomes"][outcome]
        fit = result["raw_without_identical_refit"]
        if (
            result["macro_mae"]["raw_without_identical"]
            >= result["macro_mae"]["body_lines"]
        ):
            raise ValueError(f"{outcome} no longer improves on body lines")
        return {
            "id": f"{study}.{outcome}.v1",
            "intercept": fit["intercept"],
            "slopes": [fit["slopes"][m] for m in METRICS],
        }

    return {
        "metrics": list(METRICS),
        "scales": scales,
        "thresholds_sha256": sha(THRESHOLDS),
        "human_sha256": sha(HUMAN),
        "csharp_method": fitted("priority", "long_method_priority"),
        "java_file": [
            fitted("maintainability", task)
            for task in ["maintenance_difficulty", "split_class"]
        ],
    }


if __name__ == "__main__":
    OUTPUT.write_text(json.dumps(export(), indent=2, allow_nan=False) + "\n")
