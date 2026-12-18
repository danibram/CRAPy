"""Reconstruct line-anchored reviews from a pinned AIDev snapshot."""

import csv
import hashlib
import re
import subprocess
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from urllib.parse import quote

from corpus import BASE, GENERATED, MAX_FILE, Engine, sha, study_lock

ROOT = BASE / "target/reviews"
REVISION = "b8dc67df93e7c11f6f20c84129db7232eb1ec253"
TABLES = {
    "pr_reviews": "e825557fb4913129dea6d76f61c2ba903eb54b26a372945258d25b4fa7a7a67b",
    "pr_review_comments": "40c164f9bc8c7837bd501d19de62b65b46035842a8132a77560c087a896d7b61",
    "pull_request": "a9341e2ef692ae4220830b046da228000becc623a1591c5634728d78c331c32b",
}
STRUCTURE = re.compile(
    r"\b(refactor\w*|extract\w*|simpl(if\w+|er|est)|readab\w*|duplicat\w+|dedup\w*|nest(ed|ing)?|complex\w*|split\w*|repet\w+|re-?us(e|ing|able)|shorter|helper\w*|repeat\w*|factor"
    r" out|same (logic|code|function|thing|pattern)|common (function|method|logic|code)|single "
    r"responsibility|too many|early return\w*|flatten\w*|dry|redundant|too "
    r"(much|long|large|big)|combine|consolidat\w+|break (up|.* up)|guard clause\w*|hard to "
    r"(follow|read|maintain|understand)|easier to (follow|read|maintain|understand)|reduce (the "
    r")?(number|amount|size)|inline (it|this|the)|separate (function|method|helper)|own "
    r"(function|method|helper)|pull .* (out|into)|move .* (function|method|helper)|avoid .* "
    r"(else|if|loop))\b",
    re.IGNORECASE,
)
QUERY = """
select c.id as comment, r.pull_request_review_id as review, r.state,
       p.id as pr, r.submitted_at, c.original_commit_id as sha,
       c.path, c.diff_hunk, c.body, p.agent, lower(r.user) as reviewer,
       regexp_extract(c.pull_request_url,'repos/(.+?)/pulls/',1) as repo
from pr_reviews r
join pr_review_comments c on r.pull_request_review_id=c.pull_request_review_id and r.user=c.user
join pull_request p on r.pr_id=p.id
where c.in_reply_to_id is null and r.state in ('APPROVED','CHANGES_REQUESTED')
and r.user_type='User' and c.user_type='User' and lower(r.user)<>lower(p.user)
and not regexp_matches(lower(r.user),'bot|copilot|claude|devin-ai|coderabbit|[[]')
and string_split(rtrim(c.diff_hunk, chr(10)),chr(10))[-1] like '+%'
and regexp_matches(c.path,'[.](js|jsx|mjs|cjs|ts|tsx|mts|cts|rs|go|py|pyw)$')
order by c.id
"""


def download(url, path, limit, timeout):
    tmp = path.with_suffix(".partial")
    result = subprocess.run(
        [
            "curl",
            "-q",
            "-sSL",
            "--proto",
            "=https",
            "--max-filesize",
            str(limit),
            "--max-time",
            str(timeout),
            "--retry",
            "2",
            "-o",
            str(tmp),
            "-w",
            "%{http_code}",
            url,
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode == 63 or "Maximum file size exceeded" in result.stderr:
        tmp.unlink(missing_ok=True)
        return "oversize"
    result.check_returncode()
    if result.stdout in {"404", "410", "451"}:
        tmp.unlink(missing_ok=True)
        return "unavailable"
    if result.stdout != "200":
        raise RuntimeError(f"Unexpected response {result.stdout} for {url}")
    tmp.replace(path)
    return sha(path)


def inline_reviews():
    import duckdb

    ROOT.mkdir(exist_ok=True, parents=True)
    with duckdb.connect() as db:
        for name, digest in TABLES.items():
            path = ROOT / (name + ".parquet")
            if not path.exists():
                url = f"https://huggingface.co/datasets/hao-li/AIDev/resolve/{REVISION}/{path.name}"
                download(url, path, 370000000, 900)
            if sha(path) != digest:
                raise ValueError(f"Check AIDev table {name}")
            db.read_parquet(str(path)).create_view(name)
        data = db.execute(QUERY)
        keys = [field[0] for field in data.description]
        rows = [dict(zip(keys, row, strict=True)) for row in data.fetchall()]
    if len({r["comment"] for r in rows}) != len(rows):
        raise ValueError("Repeated review comment")
    return rows


def candidates(rows=None):
    if rows is None:
        rows = inline_reviews()
    return [r for r in rows if r["state"] == "APPROVED" or STRUCTURE.search(r["body"])]


def source_url(row):
    repo, commit, file = row["repo"], row["sha"], row["path"]
    if (
        not re.fullmatch(r"[\w.-]+/[\w.-]+", repo)
        or not re.fullmatch("[0-9a-f]{40}", commit)
        or any(p in {"", ".", ".."} for p in (repo + "/" + file).split("/"))
    ):
        raise ValueError("Invalid source location")
    return f"https://raw.githubusercontent.com/{repo}/{commit}/{quote(file)}"


def source_path(url):
    return ROOT / "sources" / hashlib.sha256(url.encode()).hexdigest()


def sources(rows, locked=None):
    (ROOT / "sources").mkdir(exist_ok=True, parents=True)
    urls = sorted({source_url(r) for r in rows})

    def fetch(url):
        path = source_path(url)
        expected = locked[path.name] if locked is not None else None
        if expected in ("unavailable", "oversize"):
            return path.name, expected
        digest = sha(path) if path.exists() else download(url, path, 8 * MAX_FILE, 60)
        if path.exists() and path.stat().st_size > MAX_FILE:
            digest = "oversize"
        if expected is not None and digest != expected:
            raise ValueError(f"Source mismatch for {path.name}")
        return path.name, digest

    with ThreadPoolExecutor(4) as pool:
        return dict(pool.map(fetch, urls))


def anchor(hunk, source):
    header, _, patch = hunk.replace("\r\n", "\n").partition("\n")
    match = re.match(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@", header)
    lines = patch.split("\n")
    if (
        not match
        or not lines[-1].startswith("+")
        or any(line[:1] not in ("+", "-", " ") for line in lines)
    ):
        return None
    start = int(match[1]) - 1
    shown = [line[1:] for line in lines if line[0] != "-"]
    end = start + len(shown)
    if (
        start < 0
        or len(shown) > int(match[2] or 1)
        or source.replace("\r\n", "\n").split("\n")[start:end] != shown
    ):
        return None
    return end


def enclosing(rows, line):
    hits = [r for r in rows if r[0] <= line <= r[1]]
    inner = [
        r for r in hits if all(other[0] <= r[0] and r[1] <= other[1] for other in hits)
    ]
    return inner[0] if len(inner) == 1 else None


LOCK = BASE / "calibration/review-lock.tsv"
REQUESTS = {"simplify", "decompose", "reuse"}


def read_lock(rows):
    with LOCK.open() as stream:
        entries = list(csv.DictReader(stream, delimiter="\t"))
    if [int(e["comment"]) for e in entries] != [r["comment"] for r in rows]:
        raise ValueError("AIDev selection changed")
    hashes = {}
    labels = {}
    for entry, row in zip(entries, rows, strict=True):
        key = source_path(source_url(row)).name
        digest = entry["source_sha256"]
        if (
            not re.fullmatch(r"[a-f0-9]{64}|unavailable|oversize", digest)
            or hashes.setdefault(key, digest) != digest
        ):
            raise ValueError("Invalid source lock")
        label = entry["assessment"]
        if label == "approval":
            valid = row["state"] == "APPROVED"
        elif label in REQUESTS | {"omit"}:
            valid = row["state"] == "CHANGES_REQUESTED"
        else:
            valid = label == "unaligned"
        if not valid:
            raise ValueError("Assessment inconsistent with review state")
        labels[row["comment"]] = label
    return hashes, labels


def match_group(engine, group, digest):
    first = group[0]
    if digest in {"oversize", "unavailable"}:
        return digest, []
    try:
        code = source_path(source_url(first)).read_bytes().decode("utf-8")
    except UnicodeDecodeError:
        return "encoding", []
    result = engine.scan(first["path"], code)
    if "error" in result:
        return "parser", []
    language = result["language"]
    if language == "tsx":
        language = "typescript"
    matches = []
    for r in group:
        line = anchor(r["diff_hunk"], code)
        if not line:
            matches.append(("hunk", None))
            continue
        row = enclosing(result["rows"], line)
        if not row:
            matches.append(("range", None))
            continue
        start, end, body, *counts = row
        if not body or not counts[3] or GENERATED.search(code.encode()[:1024]):
            matches.append(("empty_or_generated", None))
            continue
        matches.append(
            (
                None,
                {
                    "language": language,
                    "project": r["repo"].lower(),
                    "pr": r["pr"],
                    "review": r["review"],
                    "comment": r["comment"],
                    "submitted_at": r["submitted_at"],
                    "line": line,
                    "start": start,
                    "end": end,
                    "body": body,
                    "counts": counts,
                    "agent": r["agent"],
                },
            )
        )
    return None, matches


def select(cases):
    kept = []
    prs = set()
    bodies = set()
    excluded = Counter()
    for case in sorted(cases, key=lambda c: (c["submitted_at"], c["comment"])):
        key = (case["language"], case["body"])
        if case["pr"] in prs:
            excluded["additional_pr_anchor"] += 1
        elif key in bodies:
            excluded["duplicate_body"] += 1
        else:
            prs.add(case["pr"])
            bodies.add(key)
            kept.append(case)
    return kept, excluded


def collect():
    rows = candidates()
    locked, labels = read_lock(rows)
    sources(rows, locked)
    groups = defaultdict(list)
    for row in rows:
        groups[source_path(source_url(row)).name].append(row)
    cases = []
    excluded = Counter()
    with Engine() as engine:
        for key, group in groups.items():
            error, matches = match_group(engine, group, locked[key])
            if error:
                matches = [(error, None)] * len(group)
            for raw, (reason, case) in zip(group, matches, strict=True):
                label = labels[raw["comment"]]
                if reason:
                    if (
                        label not in {"unaligned", "omit"}
                        and reason != "empty_or_generated"
                    ):
                        raise ValueError("Lost a measured review")
                    excluded[reason] += 1
                elif label == "unaligned":
                    raise ValueError("Unclassified review")
                elif label == "omit":
                    excluded["not_structural_or_uncertain"] += 1
                else:
                    cases.append({**case, "assessment": label})
    kept, dropped = select(cases)
    return {
        "revision": REVISION,
        "tables": TABLES,
        "lock_sha256": sha(LOCK),
        "cargo_lock_sha256": sha(study_lock()),
        "header": engine.header,
        "candidates": len(rows),
        "sources": len(groups),
        "excluded": dict(excluded + dropped),
        "cases": kept,
    }
