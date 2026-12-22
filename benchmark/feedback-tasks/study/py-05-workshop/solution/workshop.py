# Purpose: Reserve replacement parts for bicycle repairs.
# Invariants: Only jobs with all required parts consume stock.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Part:
    code: str
    units: int
    kind: str
    optional: bool = False
    alternatives: tuple[str, ...] = ()


@dataclass(frozen=True)
class Job:
    ticket: int
    parts: tuple[Part, ...]
    emergency: bool = False
    cancelled: bool = False


@dataclass(frozen=True)
class Reservation:
    ticket: int
    picks: tuple[str, ...]


def _validate(inventory: dict[str, int]) -> None:
    for code, count in inventory.items():
        if count < 0:
            raise ValueError(code)


def _reservation(job: Job, picks: list[str]) -> Reservation:
    return Reservation(job.ticket, tuple(picks))


def _buffer(kind: str, emergency: bool) -> int:
    if emergency:
        return 0
    return {"brake": 2, "tire": 1}.get(kind, 0)


def _pick(part: Part, available: dict[str, int], emergency: bool) -> str | None:
    if part.units < 1:
        raise ValueError(part.code)
    required = part.units + _buffer(part.kind, emergency)
    for code in (part.code, *part.alternatives):
        if available.get(code, 0) >= required:
            return code
    return None


def reserve(jobs: list[Job], inventory: dict[str, int]) -> list[Reservation]:
    _validate(inventory)
    available = inventory.copy()
    result = []
    for job in jobs:
        if job.cancelled:
            continue
        trial = available.copy()
        picks = []
        for part in job.parts:
            code = _pick(part, trial, job.emergency)
            if code is not None:
                trial[code] -= part.units
                picks.append(code)
            elif not part.optional:
                break
        else:
            available = trial
            result.append(_reservation(job, picks))
    return result
