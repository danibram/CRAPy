# Purpose: Calculate reminder lead time in minutes.
# Invariants: Units ignore case and outer spaces. Negative amounts and unknown units raise distinct errors.
# Verify: python3 -m unittest

def duration_minutes(amount: int, unit: str) -> int:
    if amount < 0:
        raise ValueError("negative duration")
    label = unit.strip().lower()
    if label == "m":
        return amount
    if label == "min":
        return amount
    if label == "minutes":
        return amount
    if label == "h":
        return amount * 60
    if label == "hr":
        return amount * 60
    if label == "hours":
        return amount * 60
    if label == "d":
        return amount * 1440
    if label == "days":
        return amount * 1440
    if label == "weeks":
        return amount * 10080
    raise ValueError("unknown unit")
