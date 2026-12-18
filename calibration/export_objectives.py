"""Freeze the three exploratory Java file regressions for v3 reports."""

import json
import math

from corpus import BASE, sha
from objectives import DESIGNS, RESULT, inputs

OUTPUT = BASE / "profiles/java-objectives.json"
OUTCOMES = ("maintenance_difficulty", "perceived_difficulty", "split_class")


def export():
    report = json.loads(RESULT.read_text())
    if report["inputs"] != inputs():
        raise ValueError("Recheck the objective models against the pinned inputs")
    models = []
    for name in OUTCOMES:
        outcome = report["outcomes"][name]
        if (outcome["language"], outcome["scope"]) != ("java", "file"):
            raise ValueError(f"Unexpected scope for {name}")
        models_by_design = outcome["models"]
        combined = models_by_design["combined"]
        if any(
            combined["macro_mae"] >= models_by_design[k]["macro_mae"]
            for k in ("body_lines", "v2", "v3", "counts")
        ):
            raise ValueError(f"Review the held-out results for {name}")
        fit = combined["refit"]
        if (
            set(fit["slopes"]) != set(DESIGNS["combined"])
            or not math.isfinite(fit["intercept"])
            or any(not math.isfinite(v) or v < 0 for v in fit["slopes"].values())
        ):
            raise ValueError(f"Invalid coefficients for {name}")
        models.append({"id": f"java_file.{name}.v1", **fit})
    return {"results_sha256": sha(RESULT), "models": models}


if __name__ == "__main__":
    OUTPUT.write_text(json.dumps(export(), indent=2, allow_nan=False) + "\n")
