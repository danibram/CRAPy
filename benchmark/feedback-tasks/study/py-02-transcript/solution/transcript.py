# Purpose: Total credits and grade points on a student transcript.
# Invariants: The registrar supplies attempts in chronological order.
# Verify: python3 -m unittest

from dataclasses import dataclass

WEIGHTS = {"A": 4, "B": 3, "C": 2, "D": 1, "F": 0}


@dataclass(frozen=True)
class Attempt:
    course: str
    credits: int
    grade: str
    honors: bool = False
    transfer: bool = False
    audit: bool = False


@dataclass(frozen=True)
class Record:
    earned: int
    graded: int
    points: int


def _validate(attempt: Attempt) -> None:
    if attempt.credits <= 0:
        raise ValueError(attempt.course)
    if not _is_letter(attempt) and attempt.grade not in ("P", "NP", "W", "I"):
        raise ValueError(attempt.grade)


def _is_letter(attempt: Attempt) -> bool:
    return attempt.grade in WEIGHTS


def _contribution(attempt: Attempt) -> Record:
    if attempt.transfer:
        passed = attempt.grade in ("A", "B", "C", "P")
        return Record(attempt.credits if passed else 0, 0, 0)
    if attempt.grade in ("P", "NP"):
        return Record(attempt.credits if attempt.grade == "P" else 0, 0, 0)
    if attempt.grade == "F":
        return Record(0, attempt.credits, 0)
    weight = WEIGHTS[attempt.grade]
    if attempt.honors and attempt.grade in ("A", "B"):
        weight += 1
    return Record(attempt.credits, attempt.credits, weight * attempt.credits)


def summarize(attempts: list[Attempt]) -> Record:
    latest = {}
    other = []
    for attempt in attempts:
        if attempt.audit:
            continue
        _validate(attempt)
        if attempt.grade in ("W", "I"):
            continue
        if not attempt.transfer and _is_letter(attempt):
            latest[attempt.course] = attempt
        else:
            other.append(attempt)

    records = [_contribution(a) for a in [*other, *latest.values()]]
    return Record(
        sum(r.earned for r in records),
        sum(r.graded for r in records),
        sum(r.points for r in records),
    )
