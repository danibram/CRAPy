# Purpose: Quote a cinema booking in cents.
# Invariants: Each seat gets one admission rate. The online fee applies once per booking.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Seat:
    age: int
    member: bool = False
    recliner: bool = False


def _check_age(age: int) -> None:
    if age < 0:
        raise ValueError("Age cannot be negative")


def _online_fee(count: int) -> int:
    return min(75 * count, 300)


def quote(seats: list[Seat], *, matinee: bool = False, online: bool = False) -> int:
    total = 0
    adults = 0
    child_prices = []
    for seat in seats:
        _check_age(seat.age)
        if seat.age < 13:
            if matinee:
                price = 450
            else:
                price = 600
        elif seat.age >= 65:
            if matinee:
                price = 550
            else:
                price = 750
        else:
            price = 1200
            if matinee:
                price -= 300

        if seat.member:
            if seat.age >= 13:
                price -= 150
            else:
                price -= 50

        if seat.recliner:
            if matinee:
                price += 200
            else:
                price += 350
        total += price
        if not seat.member:
            if seat.age < 13:
                child_prices.append(price)
            elif seat.age < 65:
                adults += 1

    child_prices.sort()
    total -= sum(child_prices[: adults // 2])

    if online:
        total += _online_fee(len(seats))
    return total
