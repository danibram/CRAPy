# Purpose: Rebuild the CR-064 project lock and four seeded function samples.
# Invariants: Verify every archive and scan only eligible source files with the supplied binary.
# Verify: python3 -I calibration/recalibration.py --archives DIR --metadata DIR --binary BIN --check
"""Reproduce the CR-064 draws from local archives and project metadata."""

import argparse
import hashlib
import json
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from pathlib import Path
from tempfile import NamedTemporaryFile, TemporaryDirectory

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests/acceptance"))
from cr064 import (
    BASE, METRICS, PROJECTS, ROW, SAMPLES, belongs, check, digest, draw,
    draw_hundred, functions_file, read, replay_projects,
)

sys.path.insert(0, str(BASE / "calibration"))
from e4 import rejection
from pilot import checked, eligible_files, pilot_archive


def project_metadata(metadata):
    samples = read("samples.json", metadata)
    projects = []
    for path in metadata.glob("*.json"):
        if path.name == "samples.json":
            continue
        data = read(path.name, metadata)
        repo = data["repository"]
        name = repo["full_name"]
        assignment = samples.pop(name)
        projects.append({
            "language": data["language"],
            "project": name,
            "sample": assignment["sample"],
            "roots": assignment["roots"],
            "repository_id": repo["id"],
            "fork": repo["fork"],
            "license": repo["license"],
            "revision": data["commit"]["sha"],
            "url": data["url"],
            "archive_sha256": data["sha256"],
        })
    check(not samples, f"Missing metadata for {sorted(samples)}")
    return sorted(projects, key=lambda p: (p["language"], p["project"]))


def sources(archives, project):
    checksum = project["archive_sha256"]
    check(re.fullmatch("[0-9a-f]{64}", checksum), "Invalid archive digest")
    archive = checked(archives / f"{checksum}.tar.gz", checksum)
    members = pilot_archive(archive, project["project"], project["revision"])
    files = sorted(eligible_files(members, project["language"], project["roots"]))
    check(len(files) == len({path for path, _ in files}), "Duplicate source path")
    return files


def measure(project, path, lines, function):
    start, end = function["line"], function["end"]
    body = "\n".join(lines[start - 1:end]).encode()
    return {
        "language": project["language"],
        "project": project["project"],
        "path": path,
        "function": function["name"],
        "line": start,
        "end": end,
        "measures": {key: function[key] for key in METRICS},
        "body": hashlib.sha256(body).hexdigest()[:16],
    }


def scan_file(binary, cwd, project, file):
    path, data = file
    with NamedTemporaryFile(suffix=Path(path).suffix) as source:
        source.write(data)
        source.flush()
        result = subprocess.run([binary, source.name, "--json"], cwd=cwd, capture_output=True, text=True)
    check(result.returncode in (0, 1, 2) and result.stdout,
          f"{path} exited with {result.returncode}: {result.stderr}")
    report = json.loads(result.stdout)
    error = rejection(report["errors"], source.name)
    if error:
        return path, error, []
    check(result.returncode != 2 or report["errors"], f"Unexplained scan failure for {path}")
    check([f["path"] for f in report["files"]] == [source.name], f"Wrong file set for {path}")
    lines = data.decode("utf-8").splitlines()
    functions = [measure(project, path, lines, f) for f in report["files"][0]["functions"]]
    return path, "", functions


def scan_project(pool, scan, project, files):
    rejected, functions = [], []
    for path, error, items in pool.map(scan, files):
        if error:
            rejected.append([path, error])
        functions.extend(items)
    pairs = [[path, hashlib.sha256(data).hexdigest()] for path, data in files]
    project.update(eligible=len(files), parsed=len(files) - len(rejected),
                   rejected=rejected, files_sha256=digest(pairs))
    return functions


def scan_all(args, projects):
    populations = {name: [] for name in SAMPLES}
    binary = args.binary.resolve()
    with TemporaryDirectory() as cwd, ThreadPoolExecutor(max_workers=6) as pool:
        for project in projects:
            files = sources(args.archives, project)
            scan = partial(scan_file, binary, cwd, project)
            populations[project["sample"]].extend(scan_project(pool, scan, project, files))
    return populations


def function_row(item):
    measures = [item["measures"][key] for key in METRICS]
    return [measures if key == "measures" else item[key] for key in ROW]


def sample(name, populations):
    pool = populations["confirm-2" if name == "mild" else name]
    candidates = [item for item in pool if belongs(name, item["measures"])]
    if name == "tune":
        picked = draw(candidates, 40)
    elif name == "mild":
        picked = draw(candidates, 8)
    else:
        picked = draw_hundred(candidates)
    check(len(picked) == SAMPLES[name], f"Wrong sample size for {name}")
    return [function_row(item) for item in picked]


def record(name, key, rows, check_only):
    checksum = digest(rows)
    if key == "projects":
        replay_projects({"projects": rows, "projects_sha256": checksum})
    lines = ",\n".join("    " + json.dumps(row, allow_nan=False) for row in rows)
    data = f'{{\n  "{key}": [\n{lines}\n  ],\n  "{key}_sha256": "{checksum}"\n}}\n'.encode()
    path = BASE / name
    if check_only:
        if not path.is_file() or path.read_bytes() != data:
            raise SystemExit(f"{name} differs from the reproduced record")
    else:
        path.write_bytes(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archives", type=Path, required=True)
    parser.add_argument("--metadata", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    projects = project_metadata(args.metadata)
    populations = scan_all(args, projects)
    samples = {functions_file(name): sample(name, populations) for name in SAMPLES}
    record(PROJECTS, "projects", projects, args.check)
    for path, rows in samples.items():
        record(path, "functions", rows, args.check)


if __name__ == "__main__":
    main()
