"""Reproduce the two blind panels for optional function length warnings."""

import argparse
import csv
import json
import random
from collections import Counter

import ai_strict
from ai_review import original_key
from ballot import consensus, holdout, packet_contents
from confirmation import projects, replay
from corpus import BASE, METRICS, Engine, manifest, sha, study_lock
from language_profiles import LANGUAGES, save
from review import OBSERVATIONS
from review_data import ROOT
from review_pairs import key_digest

KIT = ROOT / "tune"
SOURCES = BASE / "calibration/warning-study.tsv"
PROTOCOL = BASE / "research/warning-sample.json"
SPLITS = ("train", "test")
SEED = 438
N = 7
ROLES = {"train": ("iris", "jade", "opal"), "test": ("mint", "plum", "ruby")}
GRID = {
    "code_lines": [42, 44, 46, 48, 50],
    "cyclomatic": [3, 5, 7],
    "cognitive": [3, 6, 9],
    "nesting": [1, 2],
}
BASELINE = 40


PANELS = {
    **ROLES,
    "followup": ("onyx", "sage", "pearl"),
    "typescript": ("topaz", "amber", "cobalt"),
}


def reviewers(split):
    return PANELS[split]


def sources():
    cases = json.loads(OBSERVATIONS.read_text())["cases"]
    seen = {c["project"].lower() for c in cases}
    seen.update(
        s["project"].lower() for s in manifest() + projects(cases) + ai_strict.sources()
    )
    with SOURCES.open() as stream:
        rows = list(csv.DictReader(stream, delimiter="\t"))
    if Counter((s["language"], s["split"]) for s in rows) != {
        (l, split): 3 for l in LANGUAGES for split in SPLITS
    }:
        raise ValueError("Expected three new repositories per language and split")
    for row in rows:
        name = row["project"].lower()
        if name in seen:
            raise ValueError(f"Repeated project {name}")
        seen.add(name)
    return rows


def prior_bodies():
    path = ai_strict.KIT / "key.json"
    previous = json.loads(path.read_text()) if path.exists() else ai_strict.draw()[1]
    save(ai_strict.PROTOCOL, ai_strict.freeze(previous), True)
    bodies = {c["body"] for c in json.loads(OBSERVATIONS.read_text())["cases"]}
    for key in (previous, original_key()):
        bodies.update(c["body"] for c in key["cases"].values())
    return bodies


def is_warning(counts, policy):
    return counts[METRICS.index("code_lines")] > BASELINE and all(
        v <= policy[k] for k, v in zip(METRICS, counts, strict=True)
    )


def candidates(spec, engine, seen):
    pool = holdout(spec, engine, seen, published_sample=False)
    eligible = [
        c
        for c in pool
        if len(c["source"]) <= 6500 and not c["path"].endswith(("_test.ts", "_test.js"))
    ]
    warnings = [c for c in eligible if is_warning(c["counts"], engine.header["policy"])]
    controls = [c for c in eligible if 16 <= c["counts"][3] <= BASELINE]
    return len(pool), warnings, controls


def draw():
    seen = prior_bodies()
    rng = random.Random(SEED)
    panels = {s: [] for s in SPLITS}
    populations = {}
    with Engine() as engine:
        if engine.header != json.loads(OBSERVATIONS.read_text())["header"]:
            raise ValueError("Unexpected analyzer")
        for spec in sources():
            count, warnings, controls = candidates(spec, engine, seen)
            if len(warnings) < N or not controls:
                raise ValueError(
                    f"Insufficient sample in {spec['project']}: {len(warnings)}"
                )
            populations[spec["project"]] = {
                "pool": count,
                "warnings": len(warnings),
            }
            panels[spec["split"]].extend(
                [*rng.sample(warnings, N), rng.choice(controls)]
            )
    for sample in panels.values():
        rng.shuffle(sample)
    return {s: packet_contents(sample) for s, sample in panels.items()}, populations


def freeze(panels, populations):
    return {
        "inputs": {
            p.name: sha(p)
            for p in (SOURCES, OBSERVATIONS, ai_strict.PROTOCOL, study_lock())
        },
        "seed": SEED,
        "length_limit": BASELINE,
        "warnings_per_project": N,
        "controls_per_project": 1,
        "reviewer_type": "ai",
        "reviewers": ROLES,
        "grid": GRID,
        "consensus": "three submissions, two matching decisions and no opposition",
        "trial_definition": "One extra requirement per language. Body lines must exceed the specified limit or a single secondary metric must reach the specified minimum. All trials require a baseline warning.",
        "grid_order": list(GRID),
        "selection": "Remove most false positives retaining at least 80% of requested warnings. Break ties by retaining more requests then grid order. Keep baseline if no gain.",
        "adoption": "Fewer false positives and at least 80% retained requests in test, both labels in at least two projects. Otherwise keep baseline.",
        "samples": {
            s: {
                "study": key["study"],
                "key_sha256": key_digest(key),
                "tasks": len(tasks),
            }
            for s, (tasks, key) in panels.items()
        },
        "populations": populations,
    }


def prepare():
    panels, populations = draw()
    save(PROTOCOL, freeze(panels, populations), PROTOCOL.exists())
    write_packets(panels)


def write_packets(panels):
    for split, (tasks, key) in panels.items():
        dest = KIT / split
        dest.mkdir(exist_ok=True, parents=True)
        (dest / "key.json").write_text(json.dumps(key))
        for role in reviewers(split):
            ordered = tasks.copy()
            random.Random(role).shuffle(ordered)
            form = dest / role
            form.mkdir(exist_ok=True)
            (form / "packet.json").write_text(
                json.dumps({"study": key["study"], "tasks": ordered})
            )


VOTES = {s: BASE / f"calibration/warning-{s}-votes.jsonl" for s in PANELS}
FIT = BASE / "research/warning-fit.json"
OUTPUT = BASE / "research/warning-results.json"
PROFILE = BASE / "research/warning-first.toml"


def verify_panel(key, split, forms):
    expected = {}
    for role in reviewers(split):
        items = list(key["cases"])
        random.Random(role).shuffle(items)
        for i in range(0, len(items), 5):
            expected["ai-" + role, i // 5 + 1] = items[i : i + 5]
    for form in forms:
        group = (form["reviewer"], form["batch"])
        if expected.pop(group, None) != [v["id"] for v in form["votes"]]:
            raise ValueError(f"Unexpected or repeated AI form {group}")
    if expected:
        raise ValueError(f"Missing {len(expected)} AI forms")
    return consensus(key, forms, reviewer_type="ai")


def decisions(key, split, collect=False):
    archive = VOTES[split]
    if collect:
        forms = [
            json.loads(p.read_text())
            for p in sorted((KIT / split).glob("*/*.json"))
            if p.name != "packet.json"
        ]
    else:
        forms = [json.loads(line) for line in archive.read_text().splitlines()]
    summary, agreed = verify_panel(key, split, forms)
    if collect:
        with archive.open("x") as stream:
            for form in forms:
                print(
                    json.dumps(form, sort_keys=True, separators=(",", ":")), file=stream
                )
    policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
    rows = {
        lang: [
            r
            for r in agreed
            if r["language"] == lang and is_warning(r["counts"], policy)
        ]
        for lang in LANGUAGES
    }
    return {
        **summary,
        "reviewer_type": "ai",
        "human_votes": 0,
        "study": key["study"],
        "votes_sha256": sha(archive),
    }, rows


def retain(counts, rule):
    if rule is None:
        return True
    metric, threshold = rule
    value = counts[METRICS.index(metric)]
    return value > threshold if metric == "code_lines" else value >= threshold


def tally(rows, rule):
    kept = Counter(r["assessment"] for r in rows if retain(r["counts"], rule))
    return {"useful": kept["review"], "false_positives": kept["continue"]}


def keeps_requests(before, after):
    return before["useful"] > 0 and 5 * after["useful"] >= 4 * before["useful"]


def fit(rows, grid=GRID):
    baseline = tally(rows, None)
    best = baseline
    selected = None
    for metric, thresholds in grid.items():
        for threshold in thresholds:
            rule = [metric, threshold]
            current = tally(rows, rule)
            if not keeps_requests(baseline, current):
                continue
            if (current["false_positives"], -current["useful"]) < (
                best["false_positives"],
                -best["useful"],
            ):
                selected, best = rule, current
    return {"baseline": baseline, "rule": selected, "candidate": best}


def evaluate(rows, rule):
    before, after = tally(rows, None), tally(rows, rule)
    supported = all(
        len({r["project"] for r in rows if r["assessment"] == decision}) >= 2
        for decision in ("review", "continue")
    )
    if rule is None:
        status = "no_training_gain"
    elif not supported:
        status = "insufficient_projects"
    elif not keeps_requests(before, after):
        status = "lost_requests"
    elif after["false_positives"] >= before["false_positives"]:
        status = "no_test_gain"
    else:
        status = "adopt"
    chosen = rule if status == "adopt" else None
    return {
        "baseline": before,
        "rule": rule,
        "candidate": after,
        "status": status,
        "selected": chosen,
        "final": tally(rows, chosen),
        "projects": {
            p: {"baseline": tally(group, None), "candidate": tally(group, rule)}
            for p in sorted({r["project"] for r in rows})
            if (group := [r for r in rows if r["project"] == p])
        },
    }


def train(key, collect=False):
    panel, rows = decisions(key, "train", collect)
    result = {
        **panel,
        "protocol_sha256": sha(PROTOCOL),
        "languages": {lang: fit(group) for lang, group in rows.items()},
    }
    save(FIT, result, not collect)
    return result


def frozen_key(split, protocol=PROTOCOL):
    key = json.loads((KIT / split / "key.json").read_text())
    if (
        key_digest(key)
        != json.loads(protocol.read_text())["samples"][split]["key_sha256"]
    ):
        raise ValueError("Changed blind sample")
    return key


def profile(languages):
    lines = ["[length_warnings]"]
    for lang in LANGUAGES:
        rule = languages[lang]["selected"]
        values = {"code_lines": BASELINE}
        if rule is not None:
            metric, threshold = rule
            values[metric if metric == "code_lines" else "min_" + metric] = threshold
        fields = ", ".join(f"{key} = {n}" for key, n in values.items())
        lines.append(f"{lang} = {{ {fields} }}")
    return "\n".join(lines) + "\n"


def run(collect=False):
    if collect:
        keys = {split: frozen_key(split) for split in SPLITS}
    else:
        panels, populations = draw()
        save(PROTOCOL, freeze(panels, populations), True)
        keys = {split: key for split, (_, key) in panels.items()}
    trained = train(keys["train"])
    summary, rows = decisions(keys["test"], "test", collect)
    languages = {
        lang: evaluate(rows[lang], trained["languages"][lang]["rule"])
        for lang in LANGUAGES
    }
    text = profile(languages)
    if collect:
        PROFILE.parent.mkdir(exist_ok=True, parents=True)
        PROFILE.write_text(text)
    if PROFILE.read_text() != text:
        raise ValueError("Warning profile differs from validated rules")
    save(
        OUTPUT,
        {
            **summary,
            "fit_sha256": sha(FIT),
            "profile_sha256": sha(PROFILE),
            "languages": languages,
        },
        not collect,
    )
    verify_cli(keys, sources(), PROFILE)
    return keys


def verify_cli(keys, specs, profile_path):
    policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
    sample = [
        {
            **c,
            "code_lines": c["counts"][3],
            "additional": is_warning(c["counts"], policy),
        }
        for key in keys.values()
        for c in key["cases"].values()
    ]
    replay(sample, specs, ai_strict.CHECKS, warn_config=profile_path)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", action="store_true")
    mode.add_argument("--fit", action="store_true")
    mode.add_argument("--collect", action="store_true")
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.prepare:
        prepare()
    elif args.fit:
        train(frozen_key("train"), True)
    else:
        run(args.collect)
