# Purpose: List backup snapshots eligible for deletion on a given day.
# Invariants: Snapshot names are unique. All dates use the same integer day count.
# Verify: python3 -m unittest

from dataclasses import dataclass


@dataclass(frozen=True)
class Snapshot:
    name: str
    day: int
    schedule: str = "daily"
    status: str = "complete"
    pinned: bool = False
    parent: str | None = None
    retention: int = 30
    offsite: bool = False


def _check_names(snapshots: list[Snapshot]) -> None:
    if len({s.name for s in snapshots}) != len(snapshots):
        raise ValueError("Duplicate snapshot name")


def _manual_lifetime(snapshot: Snapshot) -> int:
    return max(1, snapshot.retention)


def expired(snapshots: list[Snapshot], day: int) -> list[str]:
    _check_names(snapshots)
    result = []
    for snapshot in snapshots:
        if snapshot.pinned:
            continue
        age = day - snapshot.day
        if age < 0:
            continue

        if snapshot.status not in ("failed", "complete"):
            continue
        if snapshot.status == "failed":
            lifetime = 2
        else:
            if snapshot.schedule == "daily":
                if snapshot.offsite:
                    lifetime = 14
                else:
                    lifetime = 7
            elif snapshot.schedule == "weekly":
                if snapshot.offsite:
                    lifetime = 70
                else:
                    lifetime = 35
            elif snapshot.schedule == "monthly":
                lifetime = 365
            else:
                lifetime = _manual_lifetime(snapshot)

        if age >= lifetime:
            result.append(snapshot.name)

    by_name = {s.name: s for s in snapshots}
    protected = set()
    for snapshot in snapshots:
        if snapshot.status == "complete" and snapshot.name not in result:
            parent = snapshot.parent
            while parent is not None and parent not in protected:
                if parent not in by_name or by_name[parent].status != "complete":
                    break
                protected.add(parent)
                parent = by_name[parent].parent
    return [name for name in result if name not in protected]
