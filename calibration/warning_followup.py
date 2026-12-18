"""One independent retest of languages that kept their original warning."""

import argparse
import csv
import json
import random
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

import warning_study as initial
from ballot import packet_contents
from corpus import BASE, Engine, measure_project, sha
from fit import prepare
from language_profiles import save
from review import OBSERVATIONS
from review_pairs import key_digest

NAME = "followup"
LANGS = ("javascript", "go", "python")
SOURCES = BASE / "calibration/warning-followup.tsv"
PROTOCOL = BASE / "research/warning-followup.json"
OUTPUT = BASE / "research/warning-validation.json"
PROFILE = BASE / "research/warning-second.toml"
GRID = {**initial.GRID, "code_lines": [41, *initial.GRID["code_lines"]]}
SEED = 439


def sources():
    with SOURCES.open() as stream:
        rows = list(csv.DictReader(stream, delimiter="\t"))
    if Counter(s["language"] for s in rows) != dict.fromkeys(LANGS, 4):
        raise ValueError("Expected four new projects per language")
    prior = {
        s["project"].lower()
        for s in initial.sources() + initial.ai_strict.sources() + initial.manifest()
    }
    cases = json.loads(OBSERVATIONS.read_text())["cases"]
    prior.update(s["project"].lower() for s in initial.projects(cases) + cases)
    for s in rows:
        name = s["project"].lower()
        if name in prior:
            raise ValueError(f"Duplicate project {name}")
        prior.add(name)
    return rows


def refit(keys):
    previous = json.loads(initial.OUTPUT.read_text())
    if {
        lang for lang, r in previous["languages"].items() if r["status"] != "adopt"
    } != set(LANGS):
        raise ValueError("Previous selection changed")
    samples = [initial.decisions(key, split)[1] for split, key in keys.items()]
    return {
        lang: initial.fit([r for sample in samples for r in sample[lang]], GRID)
        for lang in LANGS
    }


def draw(keys):
    rng = random.Random(SEED)
    seen = initial.prior_bodies()
    for key in keys.values():
        seen.update(c["body"] for c in key["cases"].values())
    sample = []
    counts = {}
    with Engine() as engine:
        if engine.header != json.loads(OBSERVATIONS.read_text())["header"]:
            raise ValueError("Unexpected analyzer")
        for spec in sources():
            count, warnings, controls = initial.candidates(spec, engine, seen)
            n = min(9, len(warnings))
            if n < 5:
                raise ValueError(f"Too few warnings in {spec['project']}: {n}")
            sample.extend(rng.sample(warnings, n) + rng.sample(controls, 10 - n))
            counts[spec["project"]] = {
                "pool": count,
                "warnings": len(warnings),
                "sampled": n,
            }
    rng.shuffle(sample)
    return packet_contents(sample), counts


def freeze(keys, prepare=False):
    (tasks, key), populations = draw(keys)
    record = {
        "inputs": {
            p.name: sha(p)
            for p in (
                SOURCES,
                initial.OUTPUT,
                initial.PROTOCOL,
                initial.FIT,
                *[initial.VOTES[s] for s in initial.SPLITS],
            )
        },
        "seed": SEED,
        "grid": GRID,
        "grid_order": list(GRID),
        "reviewers": initial.reviewers(NAME),
        "reviewer_type": "ai",
        "selection": "Refit on the two earlier samples combined. Add 41 lines to the original grid. Use the same selection and adoption criteria once on new projects.",
        "samples": {
            NAME: {
                "study": key["study"],
                "key_sha256": key_digest(key),
                "tasks": len(tasks),
            }
        },
        "populations": populations,
        "languages": refit(keys),
    }
    save(PROTOCOL, record, not prepare or PROTOCOL.exists())
    if prepare:
        initial.write_packets({NAME: (tasks, key)})
    return key, record


def workload(languages, specs):
    header = json.loads(OBSERVATIONS.read_text())["header"]

    def scan(spec):
        result = measure_project(spec, published_sample=False)
        if result["header"] != header:
            raise ValueError("Unexpected analyzer")
        counts, _, stats = prepare(result, set())
        warned = [row for row in counts if initial.is_warning(row, header["policy"])]
        rule = languages[spec["language"]]["selected"]
        return {
            "language": spec["language"],
            "parsed_files": stats["parsed_files"],
            "rejected_files": stats["rejected_files"],
            "functions": len(counts),
            "baseline": len(warned),
            "final": sum(bool(initial.retain(row, rule)) for row in warned),
        }

    with ThreadPoolExecutor(3) as pool:
        return {
            s["project"]: data
            for s, data in zip(specs, pool.map(scan, specs), strict=True)
        }


def run(collect=False):
    if collect:
        keys = {s: initial.frozen_key(s) for s in initial.SPLITS}
        key = initial.frozen_key(NAME, PROTOCOL)
        protocol = json.loads(PROTOCOL.read_text())
        if refit(keys) != protocol["languages"]:
            raise ValueError("Refit changed")
    else:
        keys = initial.run()
        key, protocol = freeze(keys)
    summary, rows = initial.decisions(key, NAME, collect)
    languages = json.loads(initial.OUTPUT.read_text())["languages"]
    for lang in LANGS:
        languages[lang] = initial.evaluate(
            rows[lang], protocol["languages"][lang]["rule"]
        )
    for lang, item in languages.items():
        item["split"] = NAME if lang in LANGS else "test"
    text = initial.profile(languages)
    if collect:
        PROFILE.parent.mkdir(exist_ok=True, parents=True)
        PROFILE.write_text(text)
    if text != PROFILE.read_text():
        raise ValueError("Language warnings differ from final selection")
    report = {
        "followup_panel": summary,
        "protocol_sha256": sha(PROTOCOL),
        "profile_sha256": sha(PROFILE),
        "languages": languages,
        "workload": workload(languages, initial.sources() + sources()),
    }
    save(OUTPUT, report, not collect)
    initial.verify_cli({**keys, NAME: key}, initial.sources() + sources(), PROFILE)
    return {**keys, NAME: key}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", action="store_true")
    mode.add_argument("--collect", action="store_true")
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.prepare:
        freeze({s: initial.frozen_key(s) for s in initial.SPLITS}, True)
    else:
        run(args.collect)
