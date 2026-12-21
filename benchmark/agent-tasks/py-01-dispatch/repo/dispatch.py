# Purpose: Calculate the first available dispatch date.
# Invariants: Priority orders can ship today before cutoff. Friday pickup closes at noon at the latest.
# Verify: python3 -m unittest

from datetime import date, timedelta

PICKUP_CUTOFFS = {4: 12}


def dispatch_date(
    placed: date, hour: int, cutoff: int, holidays: set[date], priority: bool
) -> date:
    if priority:
        if hour < cutoff:
            if placed.weekday() < 5:
                if placed not in holidays:
                    last_pickup = PICKUP_CUTOFFS.get(placed.weekday(), cutoff)
                    if hour < last_pickup:
                        return placed
    return next_workday(placed, holidays)


def next_workday(placed: date, holidays: set[date]) -> date:
    day = placed + timedelta(days=1)
    while day.weekday() >= 5 or day in holidays:
        day += timedelta(days=1)
    return day
