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


def summarize(attempts: list[Attempt]) -> Record:
    earned = 0
    graded = 0
    points = 0
    counted = set()
    for attempt in attempts:
        if not attempt.audit:
            _validate(attempt)
    for attempt in reversed(attempts):
        if attempt.audit:
            continue
        if attempt.grade in ("W", "I"):
            continue

        if not attempt.transfer and _is_letter(attempt):
            if attempt.course in counted:
                continue
            counted.add(attempt.course)

        if attempt.transfer:
            if attempt.grade in ("A", "B", "C", "P"):
                earned += attempt.credits
            continue

        if attempt.grade in ("P", "NP"):
            if attempt.grade == "P":
                earned += attempt.credits
            continue

        if attempt.grade == "F":
            weight = 0
        else:
            weight = WEIGHTS[attempt.grade]
            if attempt.honors:
                if attempt.grade in ("A", "B"):
                    weight += 1
        if weight > 0:
            earned += attempt.credits
        graded += attempt.credits
        points += weight * attempt.credits

    return Record(earned, graded, points)
