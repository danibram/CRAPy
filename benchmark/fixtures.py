"""Small, self-contained tasks with explicit domains and independent oracles."""

# These fixtures preserve the redundant operations the benchmark measures.
# ruff: noqa: PLR1730, SIM102, PLR1716
from collections.abc import Callable
from dataclasses import dataclass
from itertools import product


def nested(active, verified, seats):
    if active:
        if verified:
            if seats > 0:
                return "book"
            return "full"
        return "verify"
    return "locked"


def guarded(active, verified, seats):
    if not active:
        return "locked"
    if not verified:
        return "verify"
    if seats <= 0:
        return "full"
    return "book"


def redundant_region(code):
    if code.startswith("S"):
        return code.strip().upper()
    else:
        return code.strip().upper()


def canonical(code):
    return code.strip().upper()


def region_copy(code):
    if code.startswith("S"):
        tag = code.strip().upper()
        return "south", tag
    tag = code.strip().upper()
    return "other", tag


def region_shared(code):
    tag = code.strip().upper()
    if code.startswith("S"):
        return "south", tag
    return "other", tag


def mutable(subtotal, credit):
    balance = subtotal
    balance -= credit
    if balance < 0:
        balance = 0
    return balance


def clamped(subtotal, credit):
    return max(0, subtotal - credit)


def repeated_guard(size, stock, ready):
    return (ready and stock > 0 and size > 0) or (ready and stock > 0 and size == 0)


def factored_guard(size, stock, ready):
    return ready and stock > 0 and size >= 0


def piped_total(values):
    total = 0
    for value in values:
        if value > 0:
            if value % 2:
                total += value
    return total


def flat_total(values):
    total = 0
    for value in values:
        if value <= 0 or value % 2 == 0:
            continue
        total += value
    return total


def charge_and_route(price, count, pickup):
    if count >= 5:
        cost = price * count * 9 // 10
    else:
        cost = price * count
    if pickup:
        route = "desk"
    elif count > 10:
        route = "freight"
    else:
        route = "parcel"
    return cost, route


def bulk_charge(price, count):
    if count >= 5:
        return price * count * 9 // 10
    return price * count


def route_for(count, pickup):
    if pickup:
        return "desk"
    if count > 10:
        return "freight"
    return "parcel"


def combined(price, count, pickup):
    return bulk_charge(price, count), route_for(count, pickup)


def half(value):
    return value // 2


def relay(value):
    return half(value)


def wrapped(value):
    return relay(value)


def half_branch(value):
    if value % 2:
        return value // 2
    else:
        return value // 2


def compact_range(x, low, high):
    return low <= x and x <= high


# fmt: off
def single_line_range(x, low, high):
    return (low <= x and x <= high)


def expanded_range(x, low, high):
    return (
        low <= x
        and x <= high
    )
# fmt: on


def named_range(candidate, minimum, maximum):
    return minimum <= candidate and candidate <= maximum


def annotated_range(x, low, high):
    # Both endpoints belong to the interval.
    return low <= x and x <= high


def absolute_gap(left, right):
    delta = right - left
    if delta < 0:
        return -delta
    return delta


def sub(left, right):
    return right - left


def positive(delta):
    if delta < 0:
        return -delta
    return delta


def fragmented(left, right):
    return positive(sub(left, right))


def repeated_math(value):
    return ((value * value + 1) * (value * value + 1)) + (value * value + 1)


def named_term(value):
    term = value * value + 1
    return term * term + term


def compressible(price, units):
    subtotal = price * units
    tax = subtotal // 10
    return subtotal + tax


# fmt: off
def compressed(price, units):
    subtotal = price * units; tax = subtotal // 10; return subtotal + tax
# fmt: on


@dataclass(frozen=True)
class Case:
    name: str
    direction: str
    before: Callable
    after: Callable
    inputs: tuple
    oracle: Callable


BOOL = (False, True)
SMALL = (-2, -1, 0, 1, 2)
CODES = (("",), (" S ",), ("S",), ("South ",), ("ß",), ("s",), ("TEMP",))
RANGES = tuple(product(SMALL, repeat=3))
VALUES = tuple(product(range(-10, 11)))


def in_range(x, low, high):
    return x in range(low, high + 1)


def booking(active, verified, seats):
    return next(
        reason
        for expired, reason in [
            (not active, "locked"),
            (not verified, "verify"),
            (seats <= 0, "full"),
            (True, "book"),
        ]
        if expired
    )


def order(price, count, pickup):
    total = price * count
    discount = (total + 9) // 10 if count > 4 else 0
    return total - discount, ("desk" if pickup else ("parcel", "freight")[count > 10])


CASES = (
    Case(
        "guard_clauses",
        "improve",
        nested,
        guarded,
        tuple(product(BOOL, BOOL, SMALL)),
        booking,
    ),
    Case(
        "remove_identical_branches",
        "improve",
        redundant_region,
        canonical,
        CODES,
        lambda s: s.upper().strip(),
    ),
    Case(
        "share_assignment",
        "improve",
        region_copy,
        region_shared,
        CODES,
        lambda s: ("south" if s[:1] == "S" else "other", s.upper().strip()),
    ),
    Case(
        "remove_reassignment",
        "improve",
        mutable,
        clamped,
        tuple(product(SMALL, repeat=2)),
        lambda t, c: t - c if t > c else 0,
    ),
    Case(
        "factor_guard",
        "improve",
        repeated_guard,
        factored_guard,
        tuple(product(SMALL, SMALL, BOOL)),
        lambda x, y, b: all([b, x >= 0, y >= 1]),
    ),
    Case(
        "flatten_loop",
        "improve",
        piped_total,
        flat_total,
        tuple((xs,) for count in range(5) for xs in product(SMALL, repeat=count)),
        lambda xs: sum(x for x in xs if x > 0 and x & 1),
    ),
    Case(
        "name_expression",
        "improve",
        repeated_math,
        named_term,
        VALUES,
        lambda v: v**4 + 3 * v**2 + 2,
    ),
    Case(
        "extract_responsibilities",
        "improve",
        charge_and_route,
        combined,
        tuple(product(range(12), range(15), BOOL)),
        order,
    ),
    Case(
        "forwarding_layers", "worsen", half, wrapped, VALUES, lambda v: divmod(v, 2)[0]
    ),
    Case(
        "fragment_gap",
        "worsen",
        absolute_gap,
        fragmented,
        tuple(product(SMALL, repeat=2)),
        lambda a, b: abs(a - b),
    ),
    Case(
        "add_identical_branches",
        "worsen",
        half,
        half_branch,
        VALUES,
        lambda v: divmod(v, 2)[0],
    ),
    Case("rename", "tie", compact_range, named_range, RANGES, in_range),
    Case("comment", "tie", compact_range, annotated_range, RANGES, in_range),
    Case("relocate", "tie", compact_range, compact_range, RANGES, in_range),
    Case("wrap_expression", "tie", single_line_range, expanded_range, RANGES, in_range),
    Case(
        "pack_statements",
        "tie",
        compressible,
        compressed,
        tuple(product(range(12), repeat=2)),
        lambda p, n: p * n * 11 // 10,
    ),
)
