"""Join human assessments to measurements of pinned source snapshots."""

import csv
import re
import subprocess
import zipfile
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from statistics import mean

import openpyxl
from corpus import CACHE, members, sha

ROOT = CACHE / "human"
LOCK = Path(__file__).with_name("human-lock.tsv")


def files():
    with LOCK.open(encoding="utf-8") as file:
        entries = list(csv.DictReader(file, delimiter="\t"))
    if len({r["file"] for r in entries}) != len(entries):
        raise ValueError("Repeated file in lock")
    return entries


def fetch(entry, *, max_bytes=180000000, timeout=180):
    name = entry["file"]
    if not re.fullmatch(r"[\w-]+\.\w+", name):
        raise ValueError("Invalid cache name")
    path = ROOT / name
    if not path.exists():
        tmp = path.with_suffix(".partial")
        subprocess.run(
            [
                "curl",
                "-fsSL",
                "--proto",
                "=https",
                "--max-filesize",
                str(max_bytes),
                "--max-time",
                str(timeout),
                "--retry",
                "2",
                "-o",
                str(tmp),
                entry["url"],
            ],
            check=True,
        )
        if sha(tmp) != entry["sha256"]:
            raise ValueError(f"Download hash mismatch for {name}")
        tmp.replace(path)
    if sha(path) != entry["sha256"]:
        raise ValueError(f"Cache hash mismatch for {name}")


def download():
    ROOT.mkdir(exist_ok=True, parents=True)
    with ThreadPoolExecutor(3) as pool:
        list(pool.map(fetch, files()))


def match(rows, start, end):
    hits = [r for r in rows if r[:2] == [start, end]]
    return hits[0] if len(hits) == 1 else None


def comprehension(engine):
    labels = defaultdict(list)
    for row in csv_rows("understandability.csv"):
        labels[row["snippet_signature"]].append(row)
    count = sum(map(len, labels.values()))
    data = []
    seen = set()
    for entry in files():
        sig = entry["signature"]
        if not sig:
            continue
        ratings = labels.pop(sig)
        source = (ROOT / entry["file"]).read_bytes().decode("utf-8")
        result = engine.scan("Source.java", source)
        row = match(result["rows"], int(entry["start"]), int(entry["end"]))
        if (
            not row
            or row[2] in seen
            or any(int(r["#parameters"]) != row[5] for r in ratings)
        ):
            raise ValueError(f"Check Java method alignment for {sig}")
        seen.add(row[2])
        data.append(
            (
                ratings[0]["system_name"],
                [row],
                {
                    "verification_error": 1 - mean(float(r["AU"]) for r in ratings),
                    "self_reported_difficulty": 1
                    - mean(int(r["PBU"]) for r in ratings),
                },
            )
        )
    if labels:
        raise ValueError("Unmatched Java methods")
    return data, {"ratings": count}


def csv_rows(name):
    with (ROOT / name).open(encoding="utf-8") as f:
        yield from csv.DictReader(f)


def difficulty(value, reverse=False):
    p = [float(x) for x in value.strip("{}").split(",")]
    if len(p) != 4 or not all(0 <= x <= 1 for x in p) or abs(sum(p) - 1) > 1e-4:
        raise ValueError("Invalid rating probabilities")
    score = sum(i * x for i, x in enumerate(p)) / (3 * sum(p))
    return 1 - score if reverse else score


def measured(engine, name, raw, stats):
    try:
        source = raw.decode("utf-8-sig")
    except UnicodeDecodeError:
        stats["invalid_utf8_files"] += 1
        return []
    result = engine.scan(name, source)
    if "error" in result:
        stats["rejected_files"] += 1
        return []
    if not result["rows"]:
        stats["no_methods_files"] += 1
    return result["rows"]


def maintainability(engine):
    pending = {r["path"].replace("\\", "/").lower(): r for r in csv_rows("labels.csv")}
    data = []
    stats = Counter(labelled_files=len(pending))
    for entry in files():
        if not entry["file"].endswith(".zip"):
            continue
        with zipfile.ZipFile(ROOT / entry["file"]) as z:
            for name in z.namelist():
                label = pending.pop(name.lower(), None)
                if label is None:
                    continue
                rows = measured(engine, name, z.read(name), stats)
                if rows:
                    data.append(
                        (
                            label["projectname"],
                            rows,
                            {
                                "maintenance_difficulty": difficulty(label["overall"]),
                                "perceived_difficulty": difficulty(
                                    label["understandability"]
                                ),
                                "split_class": difficulty(
                                    label["modularization"], reverse=True
                                ),
                            },
                        )
                    )
    if pending:
        raise ValueError("Unmatched class paths")
    return data, dict(stats)


def csharp_labels():
    book = openpyxl.load_workbook(ROOT / "long.xlsx", read_only=True, data_only=True)
    try:
        for r in book.active.iter_rows(min_row=3, values_only=True):
            project, rev = r[3].removeprefix("https://github.com/").split("/tree/")
            path, start, end = re.fullmatch(
                r"(.+)#L(\d+)-L(\d+)",
                r[1].replace("/blob/", "/tree/", 1).removeprefix(r[3] + "/"),
            ).groups()
            if r[22] not in range(4) or r[2] != "Long Method":
                raise ValueError("Unexpected C# label")
            yield (
                f"https://codeload.github.com/{project}/tar.gz/{rev}",
                path,
                project,
                int(start),
                int(end),
                int(r[22]),
            )
    finally:
        book.close()


def priority(engine):
    pending = defaultdict(list)
    for url, path, project, start, end, label in csharp_labels():
        pending[url, path].append((project, start, end, label))
    data = []
    stats = Counter(
        labelled_methods=sum(map(len, pending.values())), labelled_files=len(pending)
    )
    seen = set()
    for entry in files():
        if not entry["file"].endswith(".tgz"):
            continue
        for path, _, read in members(ROOT / entry["file"]):
            labels = pending.pop((entry["url"], path), None)
            if not labels:
                continue
            rows = measured(engine, path, read(), stats)
            for project, start, end, label in labels:
                row = match(rows, start, end)
                if not rows:
                    stats["unmeasured_methods"] += 1
                elif not row:
                    stats["range_mismatch"] += 1
                elif row[2] in seen:
                    stats["duplicate_methods"] += 1
                else:
                    seen.add(row[2])
                    data.append((project, [row], {"long_method_priority": label / 3}))
    if any(not path.startswith("https://github.com/") for _, path in pending):
        raise ValueError("Missing C# file in pinned project")
    stats["different_revision"] = sum(map(len, pending.values()))
    return data, dict(stats)
