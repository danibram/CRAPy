"""Reconstruct the repeated-review subset of MLCQ 1.1 from public snapshots."""

import csv
import hashlib
import re
import subprocess
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import quote

CACHE = Path(__file__).resolve().parents[1] / "target/calibration"
CSV_SHA = "8e05db55150a984f0b08ab211f5f612374790ea918ba08afc290cf122b63551b"
CSV_URL = "https://zenodo.org/records/3666840/files/MLCQCodeSmellSamples.csv?download=1"


def download(url, path):
    return (
        subprocess.run(
            [
                "curl",
                "-fsL",
                "--proto",
                "=https",
                "--max-time",
                "25",
                "--max-filesize",
                "5000000" if path.suffix == ".java" else "9000000",
                "-o",
                str(path),
                url,
            ],
            check=False,
        ).returncode
        == 0
    )


def selected():
    CACHE.mkdir(parents=True, exist_ok=True)
    path = CACHE / "mlcq.csv"
    if not path.exists():
        tmp = path.with_suffix(".partial.csv")
        if (
            not download(CSV_URL, tmp)
            or hashlib.sha256(tmp.read_bytes()).hexdigest() != CSV_SHA
        ):
            raise ValueError("Unable to download verified MLCQ data")
        tmp.replace(path)
    if hashlib.sha256(path.read_bytes()).hexdigest() != CSV_SHA:
        raise ValueError("MLCQ checksum mismatch")
    samples = defaultdict(list)
    with path.open(encoding="utf-8") as file:
        for row in csv.DictReader(file, delimiter=";"):
            if row["smell"] == "long method" and row["type"] == "function":
                samples[row["sample_id"]].append(row)
    for sid, rows in sorted(samples.items()):
        votes = {r["reviewer_id"]: r["severity"] != "none" for r in rows}
        if len(votes) < 2 or 2 * sum(votes.values()) == len(votes):
            continue
        row = rows[0]
        repo = row["repository"].removeprefix("git@github.com:").removesuffix(".git")
        rev = row["commit_hash"]
        path = row["path"].lstrip("/")
        if not (
            re.fullmatch(r"[\w.-]+/[\w.-]+", repo)
            and re.fullmatch("[a-f0-9]{40}", rev)
            and ".." not in path.split("/")
            and sid.isdigit()
        ):
            raise ValueError(f"Bad path at sample {sid}")
        url = f"https://raw.githubusercontent.com/{repo}/{rev}/{quote(path)}"
        yield (
            sid,
            repo,
            url,
            int(row["start_line"]),
            int(row["end_line"]),
            int(2 * sum(votes.values()) > len(votes)),
        )


def locked():
    with Path(__file__).with_name("mlcq-lock.tsv").open() as file:
        expected = dict(csv.reader(file, delimiter="\t"))
    samples = list(selected())
    if set(expected) != {row[0] for row in samples}:
        raise ValueError("MLCQ selection changed")
    return [(*row, expected[row[0]]) for row in samples]


def fetch(sample):
    sid, _, url, _, _, _, digest = sample
    if digest == "unavailable":
        return
    path = CACHE / "java" / (sid + ".java")
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists():
        tmp = path.with_suffix(".partial.java")
        if (
            not download(url, tmp)
            or hashlib.sha256(tmp.read_bytes()).hexdigest() != digest
        ):
            raise ValueError(f"Cannot reproduce MLCQ sample {sid}")
        tmp.replace(path)
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(f"MLCQ source hash mismatch for {sid}")


if __name__ == "__main__":
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(fetch, locked()))
