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

        start = index
        count = 1
        peak = first
        index += 1
        while index < len(readings):
            value = readings[index]
            if value is None:
                if index + 1 >= len(readings):
                    break
                value = readings[index + 1]
                if value is None or _side(value) != side:
                    break
                index += 1
            elif _side(value) != side:
                break
            count += 1
            if side == "cold":
                if value < peak:
                    peak = value
            elif value > peak:
                peak = value
            index += 1

        if count >= _threshold(side):
            result.append(Alert(side, start, index - 1, peak))
    return result
