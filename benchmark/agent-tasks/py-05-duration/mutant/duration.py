# Purpose: Calculate reminder lead time in minutes.
# Invariants: Units ignore case and outer spaces. Negative amounts and unknown units raise distinct errors.
# Verify: python3 -m unittest

MINUTES_PER_UNIT = {
    "m": 1,
    "min": 1,
    "minutes": 1,
    "h": 60,
    "hr": 60,
    "hours": 60,
    "d": 1440,
    "days": 1440,
    "weeks": 10080,
}


def duration_minutes(amount: int, unit: str) -> int:
    if amount <= 0:
        raise ValueError("negative duration")
    label = unit.strip().lower()
    if label not in MINUTES_PER_UNIT:
        raise ValueError("unknown unit")
    return amount * MINUTES_PER_UNIT[label]
