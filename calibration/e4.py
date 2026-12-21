# Purpose: Scan the CR-021 pilot with the published release and each E4 candidate.
# Invariants: Verify every locked file before scanning. Keep parser rejections in coverage.
# Verify: python3 -I tests/acceptance/cr022_draw.py Draw Scan
"""Reproduce the E4 scan from local archives and a trusted candidate binary."""

import argparse
import csv
import hashlib
import json
import re
import subprocess
import sys
import tarfile
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests/acceptance"))
from cr022_draw import (
    BASE, BASELINE, CANDIDATES, RELEASE, SCAN, check, coverage, lock, population, replay_scan,
)

sys.path.insert(0, str(BASE / "calibration"))
from corpus import sha
from pilot import checked, digest, pilot_archive


def unpack_project(archive, row, project, dest):
    pairs = [file[:2] for file in project["files"]]
    check(digest(pairs) == project["eligible_sha256"], f"Changed file list for {row['project']}")
    expected = dict(pairs)
    check(len(expected) == len(pairs), "Duplicate locked path")
    for path, _, read in pilot_archive(archive, row["project"], row["version"]):
        if path not in expected:
            continue
        check(not Path(path).is_absolute() and ".." not in Path(path).parts, f"Unsafe path {path}")
        data = read()
        check(hashlib.sha256(data).hexdigest() == expected.pop(path), f"Digest mismatch for {path}")
        target = dest / path
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as stream:
            stream.write(data)
    check(not expected, f"Missing locked files in {row['project']}: {sorted(expected)}")


def unpack_sources(archives, projects, dest):
    with (BASE / "calibration/pilot.tsv").open() as stream:
        rows = csv.DictReader(stream, delimiter="\t")
        for index, (row, project) in enumerate(zip(rows, projects, strict=True)):
            checksum = row["sha256"]
            check(checksum == project["provenance"]["sha256"], f"Wrong archive for {row['project']}")
            archive = checked(archives / f"{checksum}.tar.gz", checksum)
            unpack_project(archive, row, project, dest / str(index))


def unpack_release(path, dest):
    binary = dest / "crapy"
    data = path.read_bytes()
    check(hashlib.sha256(data).hexdigest() == RELEASE, "Release archive digest mismatch")
    with tarfile.open(fileobj=BytesIO(data), mode="r:gz") as archive:
        member = archive.getmember("crapy")
        check(member.isfile(), "Expected a regular crapy binary")
        binary.write_bytes(archive.extractfile(member).read())
    binary.chmod(0o700)
    return binary


def binary_info(binary, cwd, **identity):
    version = subprocess.check_output([binary, "--version"], cwd=cwd, text=True).strip()
    return {"version": version, **identity, "binary_sha256": sha(binary)}


def rejection(errors, source):
    rejected = []
    for error in errors:
        if "parser rejected" in error:
            rejected.append(error.removeprefix(f"{source}: "))
        elif error != "No supported functions found":
            raise ValueError(f"{source} failed analysis: {error}")
    return " | ".join(rejected)


def scan_file(binary, model, cwd, root, path):
    source = root / path
    command = [binary, source, "--json", "--health-model", model]
    result = subprocess.run(command, cwd=cwd, capture_output=True, text=True)
    check(result.returncode in (0, 1, 2) and result.stdout,
          f"{path} exited with {result.returncode}: {result.stderr}")
    report = json.loads(result.stdout)
    error = rejection(report["errors"], source)
    check(result.returncode != 2 or report["errors"], f"Unexplained scan failure for {path}")
    check(report["health_model"] == f"crapy-structural-{model}", f"Wrong model for {path}")
    if not error:
        check([f["path"] for f in report["files"]] == [str(source)], f"Wrong file set for {path}")
    findings = [
        [path, f["function"], f["line"], f["metric"], f["value"], f["limit"]]
        for f in report["findings"]
    ]
    return path, error, findings


def scan_project(pool, scan, project):
    rejected, findings = [], []
    for path, error, rows in pool.map(scan, (file[0] for file in project["files"])):
        if error:
            rejected.append([path, error])
        findings.extend(rows)
    return {
        "project": project["project"],
        "eligible_sha256": project["eligible_sha256"],
        "rejected": sorted(rejected),
        "findings": sorted(findings),
    }


def scan_candidate(spec, binary, projects, sources, cwd):
    name, model = spec
    scanned = []
    with ThreadPoolExecutor(max_workers=6) as pool:
        for index, project in enumerate(projects):
            scan = partial(scan_file, binary, model, cwd, sources / str(index))
            scanned.append(scan_project(pool, scan, project))
    candidate = {"projects": scanned}
    return {
        "name": name,
        "health_model": model,
        "coverage": coverage(candidate, projects),
        "population": len(population(candidate, projects)),
        "projects": scanned,
    }


def run_pilot_scan(args):
    check(re.fullmatch("[0-9a-f]{40}", args.revision), "Expected a full candidate revision")
    projects = lock()
    candidate = args.candidate.resolve()
    with TemporaryDirectory() as sources, TemporaryDirectory() as tools, TemporaryDirectory() as cwd:
        unpack_sources(args.archives, projects, Path(sources))
        release = unpack_release(args.release, Path(tools))
        binaries = {
            BASELINE: binary_info(release, cwd, archive_sha256=RELEASE),
            "v0.3": binary_info(candidate, cwd, revision=args.revision),
        }
        candidates = [
            scan_candidate(spec, release if spec[0] == BASELINE else candidate, projects, Path(sources), cwd)
            for spec in CANDIDATES
        ]
    record = {"binaries": binaries, "candidates": candidates}
    replay_scan(record, projects)
    return record


def render(value, indent=""):
    """Keep each rejection, finding and coverage pair on one line."""
    child = indent + "  "
    if isinstance(value, dict):
        left, right = "{", "}"
        rows = [f"{json.dumps(key)}: {render(item, child)}" for key, item in value.items()]
    elif isinstance(value, list) and value and isinstance(value[0], (dict, list)):
        left, right = "[", "]"
        rows = [render(item, child) for item in value]
    else:
        return json.dumps(value, allow_nan=False)
    return left + "\n" + ",\n".join(child + row for row in rows) + "\n" + indent + right


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    command = parser.add_subparsers(required=True).add_parser("scan")
    for name in ("archives", "release", "candidate"):
        command.add_argument(f"--{name}", type=Path, required=True)
    command.add_argument("--revision", required=True)
    command.add_argument("--check", action="store_true")
    args = parser.parse_args()
    data = (render(run_pilot_scan(args)) + "\n").encode()
    output = BASE / SCAN
    if args.check:
        if not output.is_file() or output.read_bytes() != data:
            raise SystemExit(f"{SCAN} differs from the reproduced scan")
    else:
        output.write_bytes(data)


if __name__ == "__main__":
    main()
