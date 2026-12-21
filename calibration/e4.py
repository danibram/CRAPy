# Purpose: Scan the CR-021 pilot and draw blind review forms for E4.
# Invariants: Verify every locked file before scanning. Keep parser rejections in coverage.
# Verify: E4_PACKET=/path/to/packet.jsonl python3 -I tests/acceptance/cr022_draw.py
"""Reproduce the E4 scan and seeded sample from local inputs."""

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
    BASE, BASELINE, CANDIDATES, FORM, RELEASE, SAMPLE, SCAN, SEED,
    body_of, check, coverage, draw, lock, population, read, replay_scan,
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
    roots = {}
    with (BASE / "calibration/pilot.tsv").open() as stream:
        rows = csv.DictReader(stream, delimiter="\t")
        for index, (row, project) in enumerate(zip(rows, projects, strict=True)):
            checksum = row["sha256"]
            check(checksum == project["provenance"]["sha256"], f"Wrong archive for {row['project']}")
            archive = checked(archives / f"{checksum}.tar.gz", checksum)
            root = dest / str(index)
            unpack_project(archive, row, project, root)
            roots[row["project"]] = root
    return roots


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


def measurements(scan):
    """Use the first reporting candidate in the fixed comparison order."""
    measured = {}
    for candidate in scan["candidates"]:
        for project in candidate["projects"]:
            for path, function, line, rule, value, limit in project["findings"]:
                key = project["project"], path, function, line, rule
                measured.setdefault(key, (value, limit))
    return measured


def draw_sample(projects):
    scan = read(SCAN)
    raised = replay_scan(scan, projects)
    measured = measurements(scan)
    ranges = {
        (project["project"], path): [(start, end) for start, end, _, _ in functions]
        for project in projects for path, _, _, _, functions in project["files"]
    }
    items = []
    for number, key in enumerate(draw(raised), 1):
        language, project, path, function, line, rule = key
        start, end = body_of(ranges[project, path], line)
        value, limit = measured[key[1:]]
        items.append({
            "id": f"E4-{number:03d}", "language": language, "project": project,
            "path": path, "function": function, "line": line, "start": start, "end": end,
            "rule": rule, "value": value, "limit": limit, "raised_by": raised[key],
        })
    return {"seed": SEED, "findings": items}


def blind_form(item, root):
    lines = (root / item["path"]).read_text(encoding="utf-8").splitlines()
    first = max(1, item["start"] - 20)
    last = min(len(lines), item["end"] + 20)
    form = {key: value for key, value in item.items() if key in FORM}
    form["source"] = "\n".join(f"{n}|{lines[n - 1]}" for n in range(first, last + 1))
    return form


def packet_path(value):
    packet = Path(value).resolve()
    if not packet.parent.is_dir():
        raise argparse.ArgumentTypeError("choose an existing output directory")
    if packet.is_relative_to(BASE) or any(parent.samefile(BASE) for parent in packet.parents):
        raise argparse.ArgumentTypeError("choose a file outside the repository")
    return packet


def write_packet(packet, items, roots):
    with TemporaryDirectory(dir=packet.parent) as temp:
        output = Path(temp) / "packet.jsonl"
        with output.open("w", encoding="utf-8") as stream:
            for item in items:
                form = blind_form(item, roots[item["project"]])
                stream.write(json.dumps(form, allow_nan=False) + "\n")
        output.replace(packet)


def run_sample(args):
    projects = lock()
    sample = draw_sample(projects)
    with TemporaryDirectory() as sources:
        roots = unpack_sources(args.archives, projects, Path(sources))
        record(SAMPLE, sample, args.check)
        if args.packet:
            write_packet(args.packet, sample["findings"], roots)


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


def record(name, value, check_only):
    data = (render(value) + "\n").encode()
    output = BASE / name
    if check_only:
        if not output.is_file() or output.read_bytes() != data:
            raise SystemExit(f"{name} differs from the reproduced record")
    else:
        output.write_bytes(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    scan = commands.add_parser("scan")
    sample = commands.add_parser("sample")
    for command in (scan, sample):
        command.add_argument("--archives", type=Path, required=True)
        command.add_argument("--check", action="store_true")
    scan.add_argument("--release", type=Path, required=True)
    scan.add_argument("--candidate", type=Path, required=True)
    scan.add_argument("--revision", required=True)
    sample.add_argument("--packet", type=packet_path, metavar="FILE",
                        help="Write blind JSONL forms outside the repository")
    args = parser.parse_args()
    if args.command == "sample":
        run_sample(args)
    else:
        record(SCAN, run_pilot_scan(args), args.check)


if __name__ == "__main__":
    main()
