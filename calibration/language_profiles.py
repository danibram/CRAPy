"""Export v3 references for each target language and replay the reserved projects."""

import argparse
import json
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor

import numpy as np
from check_v3 import GROUPS, losses
from corpus import (
    BASE,
    CACHE,
    MANIFEST,
    METRICS,
    manifest,
    measure_project,
    sha,
    study_lock,
)
from fit import prepare, read_project
from scales_v3 import EXTRA, OUTPUT, V2
from scipy.stats import spearmanr

LANGUAGES = ("javascript", "typescript", "go", "python", "rust")
PROFILE = BASE / "profiles/models-v3-language.json"
REFERENCE = BASE / "research/v3-scales.json"
REPORT = BASE / "research/language-results.json"


def export():
    source = json.loads(REFERENCE.read_text())
    training = {
        s["language"] + "/" + s["project"] for s in manifest() if s["split"] == "train"
    }
    if (
        source["manifest_sha256"] != sha(MANIFEST)
        or source["lock_sha256"] != sha(study_lock())
        or set(source["training"]) != training
        or json.loads(OUTPUT.read_text())["reference_sha256"] != sha(REFERENCE)
    ):
        raise ValueError("Rebuild v3 reference counts")
    metrics = [key for group in GROUPS.values() for key in group]
    profiles = {}
    for language in LANGUAGES:
        counts = source["p90"][language]
        profiles[language] = {
            "scales": {
                key: max(
                    counts[key], 2 if key in ("cyclomatic", "simple_statements") else 1
                )
                for key in metrics
            }
        }
    return {
        "id": "crapy-structural-v3-language",
        "reference_sha256": sha(REFERENCE),
        "languages": profiles,
    }


def compare(spec, seen, profiles):
    data = measure_project(spec, experimental=True)
    for row in data["rows"]:
        extra = row.pop()
        row.extend(extra[key] for key in EXTRA)
    values, _, stats = prepare(data, seen, metrics=METRICS + EXTRA)
    rows = [
        [*row[: len(METRICS)], dict(zip(EXTRA, row[len(METRICS) :], strict=True))]
        for row in values
    ]
    global_loss = losses(rows, *profiles[:2])["v3"]
    local_loss = losses(rows, profiles[0], profiles[2])["v3"]
    return {
        "stats": stats,
        "v3_mean_health": round(float(100 - global_loss.mean()), 6),
        "language_mean_health": round(float(100 - local_loss.mean()), 6),
        "mean_absolute_change": round(
            float(np.abs(global_loss - local_loss).mean()), 6
        ),
        "rank_correlation": round(
            float(spearmanr(global_loss, local_loss).statistic), 6
        ),
    }


def training_bodies():
    seen = defaultdict(set)
    for spec in manifest():
        if spec["split"] != "train" or spec["language"] not in LANGUAGES:
            continue
        path = CACHE / "rows" / (spec["sha256"] + ".json")
        data = read_project(spec) if path.exists() else measure_project(spec)
        seen[spec["language"]].update(row[2] for row in data["rows"] if row[2])
    return seen


def holdouts():
    seen = training_bodies()
    v2, v3, local = [json.loads(p.read_text()) for p in (V2, OUTPUT, PROFILE)]
    specs = [
        s for s in manifest() if s["split"] == "holdout" and s["language"] in LANGUAGES
    ]

    def project(s):
        lang = s["language"]
        return compare(s, seen[lang], [v2, v3, local["languages"][lang]])

    with ThreadPoolExecutor(3) as pool:
        results = dict(
            zip(
                [s["language"] + "/" + s["project"] for s in specs],
                pool.map(project, specs),
                strict=True,
            )
        )
    return {
        "inputs": {p.name: sha(p) for p in (PROFILE, OUTPUT, MANIFEST, study_lock())},
        "projects": results,
    }


def save(path, data, check):
    content = json.dumps(data, sort_keys=True, indent=2, allow_nan=False) + "\n"
    if check:
        if path.read_text() != content:
            raise SystemExit(f"{path.name} changed")
    else:
        path.write_text(content)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    save(PROFILE, export(), args.check)
    save(REPORT, holdouts(), args.check)
