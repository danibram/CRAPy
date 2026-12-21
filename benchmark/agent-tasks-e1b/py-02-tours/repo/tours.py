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


def _badge(room, group, start, end, guides, guests):
    return f"{room} | {start:04d}-{end:04d} | {group} ({guides + guests})"


def badges(days: list[list[Visit]], room: str) -> list[str]:
    result = []
    for day in days:
        for visit in day:
            if visit.room == room:
                if not visit.cancelled:
                    if visit.guests > 0:
                        result.append(_badge(
                            visit.room, visit.group, visit.start, visit.end,
                            visit.guides, visit.guests,
                        ))
    return result
