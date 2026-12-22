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


def _rail_fare(ride: Ride) -> int:
    if 420 <= ride.minute < 540:
        fare = 400
    elif 960 <= ride.minute < 1140:
        fare = 375
    else:
        fare = 275
    return fare + (100 if ride.express else 0)


def _fare(ride: Ride, reduced: bool) -> int:
    if ride.mode == "bus":
        fare = 325 if ride.express else 200
        return fare - 75 if reduced else fare
    if ride.mode == "rail":
        fare = _rail_fare(ride)
        return fare // 2 if reduced else fare
    raise ValueError(ride.mode)


def charges(rides: list[Ride], *, reduced: bool = False) -> list[int]:
    _validate(rides)
    remaining = _cap(reduced)
    result = []
    transfer = None
    for ride in rides:
        fare = _fare(ride, reduced)
        if ride.mode == "bus" and not ride.express:
            if transfer and ride.minute <= transfer.minute + 60 and ride.route != transfer.route:
                fare = 0
                transfer = None
            else:
                transfer = ride

        paid = min(remaining, fare)
        result.append(paid)
        remaining -= paid
    return result
