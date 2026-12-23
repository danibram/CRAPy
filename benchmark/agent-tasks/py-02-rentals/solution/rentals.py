# Purpose: Calculate the total charge for a group of bookings.
# Invariants: Discounts apply only to lodging. Each guest pays city tax per night.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Stay:
    nights: int
    nightly_rate: int
    guests: int
    cleaning: int
    city_tax: int
    discount: int


def _stay_total(stay: Stay) -> int:
    room = stay.nights * stay.nightly_rate
    lodging = max(0, room - stay.discount)
    return lodging + stay.cleaning + stay.nights * stay.guests * stay.city_tax


def booking_total(stays: list[Stay]) -> int:
    return sum(_stay_total(stay) for stay in stays)
