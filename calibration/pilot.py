# Purpose: Build the CR-021 pilot lock from verified archives.
# Invariants: Freeze all eligible files before scanning. Count novel bodies in project and file order.
# Verify: python3 -I tests/acceptance/cr021.py
"""Regenerate the CR-021 input lock from verified offline data."""

import argparse
import csv
import hashlib
import json
import re
import sys
import tarfile
from collections import Counter, defaultdict
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import corpus

BASE = corpus.BASE
SEED = 437
IDENTITIES = "f342acf9d005b3104f24d233dd56657d78068ec23144d32045dd2b4aba56f9b5"
SPECS = [
    ("typescript", "kysely-org/kysely", "ed80b2c83e179a1eed486a4a7483a5785eeff776", "src", 305, "d1285f51f8316f595fcaeb0d1e544cd537c8e49f3e90fab8a8f982209ef459a1"),
    ("typescript", "unjs/ofetch", "1dbc37fd1ceab832fc7c90cad81b1091c95ba563", "src", 7, "f649576fa797ea7bc289f387d319f760da6e54a68630732773fa9d10de0dd8fb"),
    ("python", "fastapi/typer", "22c3b597b15ea3d154108adaff709ac3de299fcb", "typer", 34, "a3807632a6aa80f14130cd3e7fcc88ad0c72353f432f55daba7f5f859d72a47e"),
    ("go", "charmbracelet/lipgloss", "86d5f7af77b19fd9900cbc6d46ea23dd40ea0d55", ".", 37, "18bc33b024b631914c9de689658a91a9e72fbf5467b41964c200579c33d59207"),
    ("rust", "sharkdp/hyperfine", "c5161524980522320c7d3425e714cc0965a869a5", "src", 40, "91995eb206df2d2e3292927f1e7acb14d7fb7586cea3b6f5ff8ac8723b6f97cf"),
]
MANIFESTS = [f"calibration/{name}.tsv" for name in (
    "ai-strict", "confirmation", "corpus", "warning-followup", "warning-study", "warning-typescript"
)]
AUDITS = [f"research/{name}.json" for name in ("review-observations", "review-requests")]
LANGUAGES = {spec[0] for spec in SPECS}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(value):
    return hashlib.sha256(json.dumps(value, separators=(",", ":"), sort_keys=True).encode()).hexdigest()


def checked(path, expected):
    require(corpus.sha(path) == expected, f"Digest mismatch: {path.name}")
    return path


def manifest_history():
    names = set()
    archives = []
    archive_ids = set()
    revisions = set()
    for name in MANIFESTS:
        with (BASE / name).open() as stream:
            for row in csv.DictReader(stream, delimiter="\t"):
                project = row["project"].casefold()
                if "/" in project:
                    names.add(project)
                archive_ids.add(row["sha256"])
                revisions.add(row["version"].casefold())
                if row["language"] in LANGUAGES:
                    archives.append(row)
    return names, archives, archive_ids, revisions


def history():
    names, archives, archive_ids, revisions = manifest_history()
    indexes = defaultdict(set)
    for name in AUDITS:
        for case in json.loads((BASE / name).read_text())["cases"]:
            project = case["project"] if "project" in case else "/".join(case["task"].split("__")[1:3])
            names.add(project.casefold())
            if case["language"] in LANGUAGES and case["body"]:
                indexes[case["language"]].add(case["body"])
    require(len(archives) == len({row["sha256"] for row in archives}) == 144, "Prior archive count")
    return names, archives, indexes, archive_ids, revisions


def identities(path, names):
    records = json.loads(checked(path, IDENTITIES).read_text())
    require(set(records) == names and len(names) == 549, "Prior repository coverage")
    ids = set()
    aliases = set(names)
    for record in records.values():
        parent = record["parent"]
        require(record["isFork"] == bool(parent), "Prior parent missing")
        for identity in (record, parent):
            if identity:
                ids.add(identity["databaseId"])
                aliases.add(identity["nameWithOwner"].casefold())
    require(len({record["databaseId"] for record in records.values()}) == 549, "Prior repository IDs")
    return records, ids, aliases


def eligible_files(members, language, roots):
    for path, size, read in members:
        if size <= corpus.MAX_FILE and corpus.eligible(path, language, roots):
            raw = read()
            if not corpus.GENERATED.search(raw[:1024]):
                yield path, raw


def pilot_archive(path, name, revision):
    with tarfile.open(path, "r:gz", stream=True) as archive:
        require(archive.pax_headers.get("comment") == revision, "Archive PAX commit mismatch")
        root = None
        for member in archive:
            prefix, _, relative = member.name.partition("/")
            if root is None:
                root = prefix
                require(root.casefold() == name.replace("/", "-") + "-" + revision[:7], "Archive root commit mismatch")
            require(prefix == root, "Multiple archive roots")
            if member.isfile():
                yield relative, member.size, lambda: archive.extractfile(member).read()


def scan(engine, language, path, raw):
    try:
        source = raw.decode("utf-8")
    except UnicodeDecodeError:
        return "utf8", [], []
    result = engine.scan(path, source)
    if "error" in result:
        require(result["error"] != "Engine panic", f"Engine panic: {path}")
        return "parser", [], []
    require(result["language"] in (("typescript", "tsx") if language == "typescript" else (language,)),
            f"Wrong measurement language: {path}")
    rows = sorted([start, end, body, counts[3]] for start, end, body, *counts in result["rows"])
    return "parsed", result["syntax_adaptations"], rows


def verify_archives(archives_dir, archives):
    prior_archives = []
    for row in archives:
        sha = row["sha256"]
        require(re.fullmatch(r"[a-f0-9]{64}", sha), "Invalid archive digest")
        prior_archives.append(checked(archives_dir / sha, sha))
    return prior_archives


def freeze_files(archive, spec):
    language, name, revision, root, count, file_hash = spec
    files = sorted(eligible_files(pilot_archive(archive, name, revision), language, [root]))
    pairs = [[path, hashlib.sha256(raw).hexdigest()] for path, raw in files]
    require(len(files) == len({path for path, _ in files}) == count
            and digest(pairs) == file_hash, f"Eligible file lock: {name}")
    return files, pairs


def freeze_projects(inputs, ids, aliases, archive_ids, revisions):
    projects = []
    frozen = []
    for spec in SPECS:
        language, name, revision, root, _, file_hash = spec
        metadata = json.loads((inputs / f"{revision}.json").read_text())
        repo = metadata["repository"]
        require(metadata["language"] == language and metadata["commit"]["sha"] == revision
                and repo["full_name"].casefold() == name, f"Candidate provenance: {name}")
        independent = not repo["fork"] and repo["parent_id"] is None and repo["source_id"] is None
        require(independent and name not in aliases and repo["id"] not in ids, f"Candidate identity: {name}")
        ids.add(repo["id"])
        aliases.add(name)
        sha = metadata["sha256"]
        require(sha not in archive_ids and revision not in revisions, f"Repeated archive or commit: {name}")
        archive_ids.add(sha)
        revisions.add(revision)
        archive = checked(inputs / revision / "source.tar.gz", sha)
        files, pairs = freeze_files(archive, spec)
        frozen.append(files)
        projects.append({"root": root, "provenance": metadata, "eligible_sha256": file_hash,
                         "files": pairs})
    return projects, frozen


def index_archives(engine, archives, prior_archives, indexes):
    for row, archive in zip(archives, prior_archives, strict=True):
        language = row["language"]
        for path, raw in eligible_files(corpus.members(archive), language, row["roots"].split(",")):
            _, _, rows = scan(engine, language, path, raw)
            indexes[language].update(body for _, _, body, lines in rows if body and lines)
    return {lang: {"count": len(indexes[lang]), "sha256": digest(sorted(indexes[lang]))}
            for lang in sorted(LANGUAGES)}


def measure_project(engine, project, files, indexes, seen):
    language = project["provenance"]["language"]
    matches = set()
    stats = Counter(eligible=len(files))
    for file_record, (path, raw) in zip(project["files"], files, strict=True):
        status, adaptations, rows = scan(engine, language, path, raw)
        file_record.extend([status, adaptations, rows])
        stats[status] += 1
        stats["adapted"] += bool(adaptations)
        for _, _, body, lines in rows:
            if not body or not lines:
                stats["unfingerprinted"] += 1
            elif body in indexes[language]:
                matches.add(body)
                stats["prior"] += 1
            elif body in seen[language]:
                stats["repeat"] += 1
            else:
                seen[language].add(body)
                stats["novel"] += 1
    require(stats["novel"] > 0, "Candidate needs replacement")
    project.update(matched_prior=sorted(matches), totals=dict(stats))


def regenerate(inputs, archives_dir, measure):
    lock = corpus.study_lock()
    history_hashes = {name: corpus.sha(BASE / name) for name in MANIFESTS + AUDITS}
    names, archives, indexes, archive_ids, revisions = history()
    records, ids, aliases = identities(inputs / "identities.json", names)
    prior_archives = verify_archives(archives_dir, archives)
    projects, frozen = freeze_projects(inputs, ids, aliases, archive_ids, revisions)

    engine = corpus.Engine()
    engine.command = [measure]
    with engine:
        prior = index_archives(engine, archives, prior_archives, indexes)
        seen = defaultdict(set)
        for project, files in zip(projects, frozen, strict=True):
            measure_project(engine, project, files, indexes, seen)
    return {"seed": SEED, "study_lock_sha256": corpus.sha(lock), "history": history_hashes,
            "identities_sha256": IDENTITIES, "identities": records, "prior_index": prior,
            "prior_archives": len(archives), "measure_sha256": corpus.sha(measure),
            "measure_header": engine.header, "projects": projects}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("inputs", "archives", "measure"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    data = regenerate(args.inputs.resolve(), args.archives.resolve(), args.measure.resolve())
    with (BASE / "calibration/pilot.tsv").open("w") as stream:
        writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
        writer.writerow(["language", "project", "version", "roots", "url", "sha256"])
        for project in data["projects"]:
            meta = project["provenance"]
            name, revision = meta["repository"]["full_name"], meta["commit"]["sha"]
            writer.writerow([meta["language"], name, revision, project["root"],
                             f"https://api.github.com/repos/{name}/tarball/{revision}", meta["sha256"]])
    fields = {key: value for key, value in data.items() if key != "projects"}
    with (BASE / "research/pilot-inputs.json").open("w") as stream:
        stream.write(json.dumps(fields, sort_keys=True, indent=2)[:-2] + ',\n  "projects": [\n')
        stream.write(",\n".join(
            json.dumps(project, sort_keys=True, separators=(",", ":")) for project in data["projects"]
        ))
        stream.write("\n  ]\n}\n")


if __name__ == "__main__":
    main()
