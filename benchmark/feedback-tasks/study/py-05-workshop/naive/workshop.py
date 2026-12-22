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
            if part.units < 1:
                raise ValueError(part.code)
            if part.kind == "brake":
                if job.emergency:
                    buffer = 0
                else:
                    buffer = 2
            elif part.kind == "tire":
                buffer = 1 if not job.emergency else 0
            else:
                buffer = 0

            for code in (part.code, *part.alternatives):
                if trial.get(code, 0) - buffer >= part.units:
                    trial[code] -= part.units
                    picks.append(code)
                    break
            else:
                if not part.optional:
                    break
        else:
            available = trial
            result.append(_reservation(job, picks))
    return result
