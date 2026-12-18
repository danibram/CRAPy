"""Measure live parser coverage separately from the original ranking population."""

import argparse
import json
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

from confirmation import SOURCES, projects
from corpus import BASE, MANIFEST, manifest, measure_project, sha, study_lock
from language_profiles import LANGUAGES, REPORT, save
from review import OBSERVATIONS

OUTPUT = BASE / "research/parser-quality.json"
MIN_PERCENT = 99


def verify_project(spec):
    result = measure_project(spec, published_sample=False)
    stats = result["stats"]
    eligible = (
        stats["eligible_files"] - stats.get("generated", 0) - stats.get("oversize", 0)
    )
    if eligible != stats["parsed_files"] + stats["rejected_files"]:
        raise ValueError(f"Unaccounted files in {spec['project']}")
    return {
        "eligible": eligible,
        "parsed": stats["parsed_files"],
        "adapted": stats.get("adapted_files", 0),
        "functions": stats["functions"],
        "adapted_functions": stats.get("adapted_functions", 0),
        "errors": result["errors"],
    }


def coverage(projects):
    totals = Counter()
    for result in projects.values():
        totals.update({k: v for k, v in result.items() if k != "errors"})
    return {
        **totals,
        "passes": bool(
            totals["eligible"]
            and 100 * totals["parsed"] >= MIN_PERCENT * totals["eligible"]
        ),
        "projects": projects,
    }


def measure(specs, old=None):
    by_language = {lang: {} for lang in LANGUAGES}
    with ThreadPoolExecutor(3) as pool:
        for spec, result in zip(specs, pool.map(verify_project, specs), strict=True):
            lang, name = spec["language"], spec["project"]
            if old is not None:
                baseline = old[lang + "/" + name]["stats"]
                if (
                    result["parsed"] - result["adapted"] != baseline["parsed_files"]
                    or result["functions"] - result["adapted_functions"]
                    != baseline["functions"]
                ):
                    raise ValueError(f"Original measurements changed in {name}")
            by_language[lang][name] = result
    return {lang: coverage(group) for lang, group in by_language.items()}


def run():
    specs = [
        s for s in manifest() if s["split"] == "holdout" and s["language"] in LANGUAGES
    ]
    old = json.loads(REPORT.read_text())["projects"]
    confirmation = projects(json.loads(OBSERVATIONS.read_text())["cases"])
    return {
        "inputs": {
            p.name: sha(p)
            for p in (study_lock(), MANIFEST, REPORT, SOURCES, OBSERVATIONS)
        },
        "minimum_percent": MIN_PERCENT,
        "languages": measure(specs, old),
        "confirmation": measure(confirmation),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    report = run()
    save(OUTPUT, report, args.check)
    for group in ("languages", "confirmation"):
        for language, result in report[group].items():
            if not result["passes"]:
                raise SystemExit(f"Parser coverage below target for {group}/{language}")
