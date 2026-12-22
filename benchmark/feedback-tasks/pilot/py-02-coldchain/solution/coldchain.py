# Purpose: Report sustained temperature excursions during refrigerated transport.
# Invariants: Sample positions start at zero. Each alert includes both endpoints.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Alert:
    side: str
    start: int
    end: int
    peak: int


def _side(degrees: int) -> str:
    if degrees < 2:
        return "cold"
    if degrees > 8:
        return "hot"
    return "safe"


def _threshold(side: str) -> int:
    return 2 if side == "cold" else 3


def _excursion(
    readings: list[int | None], start: int, side: str, first: int
) -> tuple[Alert, int]:
    end = start
    peak = first
    count = 1
    for index in range(start + 1, len(readings)):
        value = readings[index]
        if value is None:
            if index > end + 1:
                break
            continue
        if _side(value) != side:
            break
        end = index
        count += 1
        peak = min(peak, value) if side == "cold" else max(peak, value)
    return Alert(side, start, end, peak), count


def alerts(readings: list[int | None]) -> list[Alert]:
    result = []
    index = 0
    while index < len(readings):
        first = readings[index]
        if first is None:
            index += 1
            continue
        side = _side(first)
        if side == "safe":
            index += 1
            continue

        excursion, count = _excursion(readings, index, side, first)
        if count >= _threshold(side):
            result.append(excursion)
        index = excursion.end + 1
    return result
