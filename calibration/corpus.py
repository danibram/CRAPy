"""Measure pinned public source snapshots without extracting or running them."""

import csv
import hashlib
import json
import re
import subprocess
import tarfile
import tomllib
import zipfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path, PurePosixPath

BASE = Path(__file__).resolve().parents[1]
CACHE = BASE / "target/calibration"
MANIFEST = BASE / "calibration/corpus.tsv"
MEASURE = BASE / "target/release/examples/measure"
METRICS = (
    "cyclomatic",
    "cognitive",
    "parameters",
    "code_lines",
    "nesting",
    "max_boolean_operators",
    "identical_branches",
)
EXT = {
    "typescript": (".ts", ".mts", ".cts", ".tsx"),
    "javascript": (".js", ".cjs", ".mjs", ".jsx"),
    "rust": (".rs",),
    "python": (".py",),
    "java": (".java",),
    "go": (".go",),
}
SKIP = {
    "node_modules",
    "vendor",
    "third_party",
    "third-party",
    "target",
    "build",
    "dist",
    "generated",
    "fixtures",
    "test",
    "tests",
    "testing",
    "testdata",
    "test_data",
    "test-data",
    "__tests__",
    "examples",
    "demo",
    "demos",
    "docs",
    "benchmarks",
    "benches",
    "__snapshots__",
    "snapshots",
    "__mocks__",
    "integration_tests",
    "unit_tests",
    "test_cases",
    "fuzz",
    "fuzzers",
    "samples",
    "mocks",
    "integration",
    "e2e",
    "playground",
    "__fixtures__",
}
GENERATED = re.compile(
    rb"(?i)(@generated\b|code generated .*do not edit|automatically generated|auto-generated file)"
)
MAX_FILE = 1_000_000


def dependency_graph(path):
    data = tomllib.loads(path.read_text())
    (root,) = (p for p in data["package"] if p["name"] == "crapy" and "source" not in p)
    del root["version"]
    return data


def study_lock():
    """Only the CLI release number may differ from the study dependency graph."""
    pinned = BASE / "calibration/study/Cargo.lock"
    if dependency_graph(BASE / "Cargo.lock") != dependency_graph(pinned):
        raise ValueError("Dependencies differ from the calibration study")
    return pinned


def sha(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def manifest():
    with MANIFEST.open() as file:
        rows = list(csv.DictReader(file, delimiter="\t"))
    keys = [(r["language"], r["project"]) for r in rows]
    if len(set(keys)) != len(keys) or any(
        r["split"] not in ("train", "holdout") for r in rows
    ):
        raise ValueError("Duplicate project or invalid split")
    return rows


def snapshot(row):
    digest = row["sha256"]
    if not re.fullmatch("[0-9a-f]{64}", digest):
        raise ValueError("Expected SHA-256")
    archive = CACHE / "archives" / digest
    if not archive.exists():
        archive.parent.mkdir(parents=True, exist_ok=True)
        tmp = archive.with_suffix(".partial")
        subprocess.run(
            [
                "curl",
                "-fsSL",
                "--proto",
                "=https",
                "--max-time",
                "120",
                "--retry",
                "2",
                "--max-filesize",
                "140000000",
                "-o",
                str(tmp),
                row["url"],
            ],
            check=True,
        )
        if sha(tmp) != digest:
            raise ValueError(f"Unexpected download for {row['project']}")
        tmp.replace(archive)
    if sha(archive) != digest:
        raise ValueError(f"Corrupt snapshot for {row['project']}")
    return archive


def members(path):
    if zipfile.is_zipfile(path):
        with zipfile.ZipFile(path) as archive:
            for info in archive.infolist():
                if not info.is_dir():
                    yield (
                        info.filename,
                        info.file_size,
                        lambda info=info: archive.read(info),
                    )
        return
    with tarfile.open(path, "r:gz", stream=True) as archive:
        for info in archive:
            if info.isfile():
                yield (
                    info.name.partition("/")[2],
                    info.size,
                    lambda info=info: archive.extractfile(info).read(),
                )


def eligible(path, lang, roots):
    p = PurePosixPath(path)
    if p.is_absolute() or ".." in p.parts:
        return False
    if not any(root == "." or path.startswith(root + "/") for root in roots):
        return False
    if any(part.lower() in SKIP or part.startswith(".") for part in p.parts):
        return False
    return (
        p.suffix in EXT[lang]
        and not p.name.endswith(
            (
                ".d.ts",
                ".d.mts",
                ".d.cts",
                "_test.go",
                ".pb.go",
                ".min.js",
                "_test.py",
                "_test.rs",
                "Test.java",
                "Tests.java",
            )
        )
        and not p.name.startswith("test_")
        and not re.search(r"\.(spec|test|generated)\.", p.name)
    )


class Engine:
    def __init__(self, *, experimental=False):
        self.command = [MEASURE, "--experimental"] if experimental else [MEASURE]

    def __enter__(self):
        self.proc = subprocess.Popen(
            self.command,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            encoding="utf-8",
        )
        self.header = json.loads(self.proc.stdout.readline())
        return self

    def scan(self, path, source):
        print(
            json.dumps([path, source], ensure_ascii=False),
            file=self.proc.stdin,
            flush=True,
        )
        return json.loads(self.proc.stdout.readline())

    def __exit__(self, kind, value, trace):
        self.proc.stdin.close()
        self.proc.stdout.close()
        if self.proc.wait() and kind is None:
            raise RuntimeError("CRAPy measurement process failed")


def measure_project(row, *, experimental=False, published_sample=True):
    lang = row["language"]
    stats = Counter()
    versions = set()
    rows = []
    errors = []
    path = snapshot(row)
    with Engine(experimental=experimental) as engine:
        for file, size, read in members(path):
            if not eligible(file, lang, row["roots"].split(",")):
                continue
            stats["eligible_files"] += 1
            if size > MAX_FILE:
                stats["oversize"] += 1
                continue
            raw = read()
            if GENERATED.search(raw[:1024]):
                stats["generated"] += 1
                continue
            try:
                result = engine.scan(file, raw.decode("utf-8"))
            except UnicodeDecodeError:
                errors.append([file, "Invalid UTF-8"])
                continue
            if "error" in result:
                errors.append([file, result["error"]])
                continue
            if result["syntax_adaptations"]:
                if published_sample:
                    errors.append([file, "Outside original grammar sample"])
                    continue
                stats["adapted_files"] += 1
                stats["adapted_functions"] += len(result["rows"])
            if result["language"] != lang and not (
                lang == "typescript" and result["language"] == "tsx"
            ):
                raise ValueError(f"Unexpected language for {file}")
            versions.add((result["engine"], result["language"], result["grammar"]))
            stats["parsed_files"] += 1
            rows.extend(result["rows"])
    stats["rejected_files"] = len(errors)
    stats["functions"] = len(rows)
    data = {
        "cargo_lock": sha(study_lock()),
        "snapshot": row,
        "header": engine.header,
        "versions": sorted(versions),
        "stats": stats,
        "errors": errors,
        "rows": rows,
    }
    return data


def extract(row):
    data = measure_project(row)
    output = CACHE / "rows" / (row["sha256"] + ".json")
    tmp = output.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, separators=(",", ":")))
    tmp.replace(output)
    print(
        row["project"],
        len(data["rows"]),
        "functions,",
        len(data["errors"]),
        "errors",
        flush=True,
    )


def collect():
    (CACHE / "rows").mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor(3) as pool:
        list(pool.map(extract, manifest()))


if __name__ == "__main__":
    collect()
