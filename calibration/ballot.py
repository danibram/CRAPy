"""Build a local blind review and evaluate independent votes separately from PR data."""

import argparse
import hashlib
import json
import random
import re
from collections import Counter, defaultdict
from pathlib import Path

from corpus import (
    BASE,
    GENERATED,
    MAX_FILE,
    METRICS,
    Engine,
    eligible,
    manifest,
    members,
    sha,
    snapshot,
)
from language_profiles import LANGUAGES
from review import OBSERVATIONS, SEED, compare, study
from review_data import (
    ROOT,
    candidates,
    enclosing,
    read_lock,
    source_path,
    source_url,
    sources,
)

KIT = ROOT / "blind"
KEY = KIT / "key.json"
TEMPLATE = BASE / "calibration/ballot.html"
DECISIONS = {"continue", "review", "unsure"}
REASONS = {"flow", "reuse", "data", "size", "expression", "other"}


def snippet(code, start, end):
    return "\n".join(code.replace("\r\n", "\n").split("\n")[start - 1 : end])


def holdout(
    spec, engine, seen, *, metric=None, published_sample=True, exclude_adaptations=()
):
    pool = []
    for path, size, read in members(snapshot(spec)):
        if size > MAX_FILE or not eligible(
            path, spec["language"], spec["roots"].split(",")
        ):
            continue
        data = read()
        if GENERATED.search(data[:1024]):
            continue
        try:
            code = data.decode()
        except UnicodeDecodeError:
            continue
        result = engine.scan(path, code)
        if published_sample and result.get("syntax_adaptations"):
            continue
        if any(
            label in result.get("syntax_adaptations", [])
            for label in exclude_adaptations
        ):
            continue
        for start, end, body, *counts in result.get("rows", []):
            if not body or not counts[3] or body in seen:
                continue
            seen.add(body)
            measured = counts.pop() if len(counts) > len(METRICS) else {}
            extra = {} if metric is None else {metric: measured[metric]}
            pool.append(
                {
                    **extra,
                    "project": spec["project"].lower(),
                    "language": spec["language"],
                    "body": body,
                    "counts": counts,
                    "source": snippet(code, start, end),
                    "path": path,
                    "start": start,
                    "end": end,
                    "origin": "corpus",
                    "revision": spec["version"],
                }
            )
    return pool


def draw():
    data = json.loads(OBSERVATIONS.read_text())
    study(data)
    rng = random.Random(SEED)
    sample = []
    seen = {c["body"] for c in data["cases"]}
    archive = candidates()
    locked, _ = read_lock(archive)
    by_id = {r["comment"]: r for r in archive}
    with Engine() as engine:
        if data["header"] != engine.header:
            raise ValueError("Analyzer mismatch")
        for spec in manifest():
            if spec["split"] == "holdout" and spec["language"] in LANGUAGES:
                pool = holdout(spec, engine, seen)
                sample.extend(rng.sample(pool, 2))
        for lang in LANGUAGES:
            pool = [c for c in data["cases"] if c["language"] == lang]
            rng.shuffle(pool)
            used = set()
            for case in pool:
                if case["project"] in used:
                    continue
                raw = by_id[case["comment"]]
                sources([raw], locked)
                code = source_path(source_url(raw)).read_bytes().decode()
                result = engine.scan(raw["path"], code)
                match = enclosing(result["rows"], case["line"])
                if match != [case["start"], case["end"], case["body"], *case["counts"]]:
                    raise ValueError("Different function in archive")
                used.add(case["project"])
                sample.append(
                    {
                        **case,
                        "source": snippet(code, case["start"], case["end"]),
                        "origin": "aidev",
                        "path": raw["path"],
                        "revision": raw["sha"],
                    }
                )
                if len(used) == 6:
                    break
            if len(used) != 6:
                raise ValueError(f"Too few distinct projects for {lang}")
    rng.shuffle(sample)
    return sample


def task_id(case, text):
    identity = json.dumps([case["language"], case["body"], text])
    return hashlib.sha256(identity.encode()).hexdigest()[:20]


def packet_contents(sample):
    tasks = []
    key = {}
    for case in sample:
        text = case["source"]
        item = task_id(case, text)
        if item in key:
            raise ValueError("Repeated ballot task")
        tasks.append({"id": item, "language": case["language"], "source": text})
        key[item] = {k: v for k, v in case.items() if k != "source"}
    study_id = hashlib.sha256(json.dumps(tasks).encode()).hexdigest()
    return tasks, {"study": study_id, "cases": key, "observations": sha(OBSERVATIONS)}


def ballot_html(study, tasks, batch=None):
    data = {"study": study, "tasks": tasks}
    if batch:
        data["batch"] = batch
    packet = json.dumps(data).replace("<", "\\u003c")
    return TEMPLATE.read_text().replace("/*PACKET*/", packet)


def render(sample):
    tasks, key = packet_contents(sample)
    return ballot_html(key["study"], tasks), key


def consensus(key, ballots, *, reviewer_type="human"):
    votes = defaultdict(dict)
    counts = Counter()
    reasons = Counter()
    for ballot in ballots:
        if ballot.get("reviewer_type", "human") != reviewer_type:
            raise ValueError(f"Expected {reviewer_type} votes only")
        reviewer = ballot["reviewer"]
        if ballot["study"] != key["study"] or not re.fullmatch(
            "[a-z0-9_-]{3,32}", reviewer
        ):
            raise ValueError("Different ballot or invalid reviewer alias")
        if not ballot["votes"]:
            raise ValueError("Empty ballot")
        for vote in ballot["votes"]:
            item, decision, reason = vote["id"], vote["decision"], vote["reason"]
            if item not in key["cases"] or reviewer in votes[item]:
                raise ValueError("Unknown task or repeated vote")
            if decision not in DECISIONS or (
                reason not in REASONS if decision == "review" else reason != ""
            ):
                raise ValueError("Invalid decision or missing reason")
            votes[item][reviewer] = decision
            counts[decision] += 1
            if reason:
                reasons[reason] += 1
    agreed = []
    status = Counter()
    for item, case in key["cases"].items():
        tally = Counter(votes[item].values())
        yes, no = tally["review"], tally["continue"]
        if yes and no:
            status["split"] += 1
        elif max(yes, no) < 2:
            status["insufficient"] += 1
        else:
            status["agreed"] += 1
            agreed.append(
                {**case, "item": item, "assessment": "review" if yes else "continue"}
            )
    return {
        "votes": dict(counts),
        "tasks": dict(status),
        "reasons": dict(reasons),
    }, agreed


def write_packet(directory, sample):
    html, key = render(sample)
    directory.mkdir(exist_ok=True, parents=True)
    (directory / "key.json").write_text(json.dumps(key, indent=2) + "\n")
    (directory / "index.html").write_text(html)
    return key


def read_votes(key_path, files):
    key = json.loads(key_path.read_text())
    if key["observations"] != sha(OBSERVATIONS):
        raise ValueError("Regenerate blind tasks against the current observations")
    ballots = [json.loads(path.read_text()) for path in files]
    summary, agreed = consensus(key, ballots)
    return key, summary, agreed


def evaluate_ballots(files):
    key, summary, agreed = read_votes(KEY, files)
    policy = json.loads(OBSERVATIONS.read_text())["header"]["policy"]
    matches = Counter()
    for item in agreed:
        if item["origin"] == "aidev":
            original = key["cases"][item["item"]]["assessment"]
            matches[
                "same"
                if (original == "approval") == (item["assessment"] == "continue")
                else "different"
            ] += 1
    return {
        **summary,
        "study": key["study"],
        "archive_agreement": dict(matches),
        "languages": compare(agreed, policy),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", action="store_true")
    mode.add_argument("--votes", type=Path, nargs="+")
    args = parser.parse_args()
    if args.prepare:
        write_packet(KIT, draw())
        print(KIT / "index.html")
    else:
        print(json.dumps(evaluate_ballots(args.votes), indent=2, allow_nan=False))
