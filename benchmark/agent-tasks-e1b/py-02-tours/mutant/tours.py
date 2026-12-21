# Purpose: Print group badges for museum tours.
# Invariants: Print one badge per confirmed visit with guests, in schedule order.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Visit:
    room: str
    group: str
    start: int
    end: int
    guides: int
    guests: int
    cancelled: bool = False


def _badge(visit: Visit) -> str:
    size = visit.guides + visit.guests
    slot = f"{visit.start:04d}-{visit.end:04d}"
    return f"{visit.room} | {slot} | {visit.group} ({size})"


def badges(days: list[list[Visit]], room: str) -> list[str]:
    result = []
    for day in days:
        for visit in day:
            if visit.room == room and not visit.cancelled and visit.guests + visit.guides > 0:
                result.append(_badge(visit))
    return result
