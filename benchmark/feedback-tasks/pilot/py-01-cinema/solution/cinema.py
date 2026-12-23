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


def _ticket_price(seat: Seat, matinee: bool) -> int:
    _check_age(seat.age)
    if seat.age < 13:
        price = 450 if matinee else 600
    elif seat.age >= 65:
        price = 550 if matinee else 750
    else:
        price = 900 if matinee else 1200

    if seat.member:
        price -= 50 if seat.age < 13 else 150
    if seat.recliner:
        price += 200 if matinee else 350
    return price


def quote(seats: list[Seat], *, matinee: bool = False, online: bool = False) -> int:
    total = 0
    adults = 0
    child_prices = []
    for seat in seats:
        price = _ticket_price(seat, matinee)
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
