"""Read human responses and original code without executing participant code."""

import csv
import hashlib
import html
import io
import json
import re
import subprocess
import tarfile
import tomllib
import zipfile
from collections import defaultdict
from pathlib import Path
from statistics import mean

import openpyxl
from human import ROOT, fetch

LOCK = Path(__file__).with_name("external-lock.json")


def archive(entry):
    ROOT.mkdir(parents=True, exist_ok=True)
    fetch(entry)
    return zipfile.ZipFile(ROOT / entry["file"])


def match_version(code, versions):
    matches = [name for name, text in versions.items() if text == code]
    if len(matches) != 1:
        raise ValueError("Ambiguous or missing TypeScript task match")
    return matches[0]


def typescript(z):
    answers = csv.DictReader(
        io.StringIO(z.read("correctness/data/comprehension.csv").decode("utf-8-sig"))
    )
    ratings = json.loads(
        z.read("correctness/validation/comprehension_validation.json")
    )["rater_3_tiebreak"]
    versions = {}
    groups = defaultdict(list)
    people = set()
    for row in answers:
        task, person, number = (
            row["task_name"],
            row["participant_id"],
            row["task_number"],
        )
        if task not in versions:
            versions[task] = {
                v: z.read(f"tasks/comprehension/{v}/{task}/{task}.ts")
                for v in ("typed", "untyped")
            }
        presented = z.read(
            f"data/participant-{person}/tasks/comprehension-{number}/{task}.ts"
        )
        version = match_version(presented, versions[task])
        grade = ratings.pop(f"{person}_{task}")["result"]
        if not isinstance(grade, bool):
            raise TypeError("Missing comprehension grade")
        groups[task, version].append(grade)
        people.add(person)
    if ratings or len(groups) != 2 * len(versions):
        raise ValueError("Incomplete comprehension study")
    return len(people), [
        (task, v, versions[task][v].decode(), grades)
        for (task, v), grades in sorted(groups.items())
    ]


def python_votes(row):
    meta = row["metadata"]
    if meta["language"] != "python" or meta["human_annotated"] is not True:
        raise ValueError("Expected Python human evaluations")
    votes = row["human_scores"]
    scores = [r["scores"]["readability"] for r in votes]
    if (
        len(votes) != 3
        or len({r["annotator_id"] for r in votes}) != 3
        or not all(1 <= x <= 5 for x in scores)
    ):
        raise ValueError("Expected three independent readability votes")
    return meta["repository_name"].lower(), row["submission"], mean(scores)


def python_samples(z):
    with z.open("codesearchnet/test.jsonl") as stream:
        return [python_votes(json.loads(line)) for line in stream]


def text(fragment):
    return html.unescape(re.sub("<[^>]+>", "", fragment))


def sections(page, level):
    matches = list(re.finditer(f'<h{level} id="([^"]+)">', page))
    return {
        m[1]: page[m.end() : matches[i + 1].start() if i + 1 < len(matches) else None]
        for i, m in enumerate(matches)
    }


def javascript(snippets, results):
    groups = sections(snippets, 2)
    outcomes = sections(results, 3)
    if not groups or groups.keys() != outcomes.keys():
        raise ValueError("JavaScript groups differ")
    data = {}
    for name, section in groups.items():
        labels = re.findall(r"<p>([^<]{2,36})</p>", section)
        code = [
            text(body)
            for body in re.findall(
                r"<pre[^>]*><code>(.*?)</code></pre>", section, re.DOTALL
            )
        ]
        if len(code) != 12 or len(labels) != 12 or labels[:2] * 6 != labels:
            raise ValueError(f"Check JavaScript pairs for {name}")
        table = {}
        for cells in re.findall(r"<tr>(.*?)</tr>", outcomes[name], re.DOTALL):
            values = [
                text(cell) for cell in re.findall("<td>(.*?)</td>", cells, re.DOTALL)
            ]
            if values:
                metric, left, right, _ = values
                if not metric.lower().startswith(("accuracy", "time")):
                    raise ValueError(metric)
                table[metric.split()[0].lower()] = [float(left), float(right)]
        headers = re.findall("<th>(.*?)</th>", outcomes[name])
        data[name] = {
            "labels": labels[:2],
            "headers": headers[1:3],
            "outcomes": table,
            "pairs": list(zip(code[::2], code[1::2], strict=True)),
        }
    return data


def js_digest(data):
    return hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()


def js_pages(entry):
    folder = ROOT / "external"
    folder.mkdir(exist_ok=True, parents=True)
    pages = []
    for page in ("snippets", "results"):
        path = folder / (page + ".html")
        if not path.exists():
            content = subprocess.check_output(
                [
                    "curl",
                    "-fsSL",
                    "--proto",
                    "=https",
                    "--max-filesize",
                    "2000000",
                    "--max-time",
                    "60",
                    entry[page],
                ]
            )
        else:
            content = path.read_bytes()
        pages.append((path, content))
    data = javascript(*(body.decode() for _, body in pages))
    if js_digest(data) != entry["canonical_sha256"]:
        raise ValueError("Published JavaScript code or outcome tables changed")
    for path, body in pages:
        if not path.exists():
            path.write_bytes(body)
    return data


def go_samples(z):
    (workbook,) = [
        name
        for name in z.namelist()
        if name.endswith("/data/Code readability survey results.xlsx")
    ]
    root = workbook.split("/")[0]
    book = openpyxl.load_workbook(
        io.BytesIO(z.read(workbook)), read_only=True, data_only=True
    )
    try:
        rows = book["Raw results"].iter_rows(min_col=5, max_col=27, values_only=True)
        headers = next(rows)[::2]
        if headers != ("How do you rate this code snippet",) * 12:
            raise ValueError("Unexpected Go survey columns")
        votes = []
        for row in rows:
            ratings = row[::2]
            if all(x is None for x in ratings):
                continue
            if any(
                type(x) not in (int, float) or not 1 <= x <= 10 or int(x) != x
                for x in ratings
            ):
                raise ValueError("Incomplete Go survey")
            votes.append(ratings)
    finally:
        book.close()
    published = defaultdict(list)
    with z.open(f"{root}/data/training_data.csv") as f:
        for record in csv.DictReader(io.TextIOWrapper(f, encoding="utf-8")):
            value = int(record["readability_rating"])
            if not 1 <= value <= 10:
                raise ValueError("Invalid published Go rating")
            published[record["filename"]].append(value)
    samples = []
    for index, ratings in enumerate(zip(*votes, strict=True), 1):
        name = f"{index}.go"
        code = z.read(f"{root}/snippets/{name}").decode()
        other = published.pop(name)
        samples.append((name, code, mean(ratings), len(other), mean(other)))
    if published or len(samples) != 12:
        raise ValueError("Missing Go survey results")
    return len(votes), samples


def rust_questions(questions, table):
    ids = table["id"]
    if (
        ids.keys() != table["acc"].keys()
        or ids.keys() != table["N"].keys()
        or len(set(ids.values())) != len(ids)
    ):
        raise ValueError("Ambiguous Rust accuracy table")
    by_id = {qid: i for i, qid in ids.items()}
    seen = set()
    programs = set()
    samples = []
    for q in questions:
        if q["type"] != "Tracing":
            continue
        qid = q["id"]
        code = q["prompt"]["program"]
        compiles = q["answer"]["doesCompile"]
        if (
            qid in seen
            or qid not in by_id
            or code in programs
            or type(compiles) is not bool
        ):
            raise ValueError("Missing or repeated Rust tracing item")
        seen.add(qid)
        programs.add(code)
        i = by_id[qid]
        n, accuracy = table["N"][i], table["acc"][i]
        if (
            type(n) is not int
            or n <= 0
            or not 0 <= accuracy <= 1
            or abs(n * accuracy - round(n * accuracy)) > 1e-4
        ):
            raise ValueError("Invalid Rust response aggregate")
        samples.append((qid, code, compiles, n, accuracy))
    return sorted(samples)


def rust_samples(entry):
    fetch(entry, max_bytes=670000000, timeout=900)
    questions = []
    table = None
    with tarfile.open(ROOT / entry["file"], "r|gz", stream=True) as archive:
        for member in archive:
            if not member.isfile():
                continue
            if re.fullmatch(r"code/rust-book/quizzes/ch[^/]+\.toml", member.name):
                questions.extend(tomllib.load(archive.extractfile(member))["questions"])
            elif member.name == "data/irt_df.json":
                table = json.load(archive.extractfile(member))
    if not table or not questions:
        raise ValueError("Missing Rust quizzes or accuracy table")
    return rust_questions(questions, table)
