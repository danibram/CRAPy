# Purpose: Charge a transit card for one service day in cents.
# Invariants: Rides arrive in order by minute after midnight.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Ride:
    minute: int
    mode: str
    route: str
    express: bool = False


def _validate(rides: list[Ride]) -> None:
    previous = 0
    for ride in rides:
        if not previous <= ride.minute < 1440:
            raise ValueError(ride.minute)
        previous = ride.minute


def _cap(reduced: bool) -> int:
    return 650 if reduced else 1200


def charges(rides: list[Ride], *, reduced: bool = False) -> list[int]:
    _validate(rides)
    remaining = _cap(reduced)
    result = []
    for ride in rides:
        if ride.mode == "bus":
            if ride.express:
                fare = 325
            else:
                fare = 200
        elif ride.mode == "rail":
            if 420 <= ride.minute < 540:
                fare = 400
            elif 960 <= ride.minute < 1140:
                fare = 375
            else:
                fare = 275
            if ride.express:
                fare += 100
        else:
            raise ValueError(ride.mode)

        if reduced:
            if ride.mode == "rail":
                fare //= 2
            else:
                fare -= 75

        paid = min(remaining, fare)
        result.append(paid)
        remaining -= paid
    return result
