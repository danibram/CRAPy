# Purpose: Compare two ways of splitting each of ten Python functions.
# Invariants: Only local fixture text becomes code. Each oracle specifies the result independently.
# Verify: python3 -m unittest discover -s benchmark -p test_fragmentation.py

import linecache
from collections.abc import Callable
from dataclasses import dataclass
from itertools import product
from textwrap import dedent, indent
from types import CodeType, FunctionType


@dataclass(frozen=True)
class Triple:
    name: str
    pattern: str
    base: Callable
    trivial: Callable
    genuine: Callable
    inputs: tuple
    oracle: Callable
    why_trivial: str
    why_genuine: str
    adapter: str = ""

PATTERNS = ("pass_state", "predicate", "relay", "branch_flag", "per_branch")
TRIPLES: list[Triple] = []
BOOL = (False, True)

def entry(name, variant, source):
    # run.task uses inspect.getsource on the entry and each helper.
    path = f"<fragmentation/{name}/{variant}>"
    linecache.cache[path] = (len(source), None, source.splitlines(True), path)
    namespace: dict = {"__name__": __name__}
    for code in compile(source, path, "exec").co_consts:
        if isinstance(code, CodeType):
            namespace[code.co_name] = FunctionType(code, namespace)
    return namespace[name]

def extract(source, call, first, stop=""):
    """Move consecutive statements into a helper, returning the assigned value if any."""
    def locate(prefix):
        return next(i for i, line in enumerate(lines) if line.lstrip().startswith(prefix))
    lines = source.splitlines(True)
    begin, end = locate(first), locate(stop) if stop else len(lines)
    margin = lines[begin].split(first, 1)[0]
    body = indent(dedent("".join(lines[begin:end])), "    ")
    result, _, signature = call.removeprefix("return ").rpartition(" = ")
    body += f"    return {result}\n" if result else ""
    lines[begin:end] = [f"{margin}{call}\n"]
    return "".join(lines) + f"\n\ndef {signature}:\n{body}"

def relay(source):
    signature = source.splitlines()[0][4:-1]
    args = signature[signature.index("("):]
    chain = f"def {signature}:\n    return dispatch{args}\n\n\ndef dispatch{args}:\n    return handle{args}\n\n\n"
    return chain + source.replace(signature, "handle" + args, 1)

def flag(source, yes, no):
    source = source.replace(f" {yes}\n", " select(True)\n", 1).replace(f" {no}\n", " select(False)\n", 1)
    return source + f"\n\ndef select(first):\n    return {yes} if first else {no}\n"

def branches(source, values):
    return wrap(source, {f"branch_{i}()": f'"{value}"' for i, value in enumerate(values.split())})

def wrap(source, expressions):
    for call, expression in expressions.items():
        source = source.replace(expression, call, 1) + f"\n\ndef {call}:\n    return {expression}\n"
    return source

def add(source, examples, split, extraction, adapter=""):
    name = source[4:source.index("(")]
    inputs, oracle = examples
    pattern, trivial, why_trivial = split
    genuine, why_genuine = extraction
    TRIPLES.append(Triple(name, pattern, entry(name, "base", source), entry(name, "trivial", trivial),
                          entry(name, "genuine", genuine), tuple(inputs), oracle,
                          why_trivial, why_genuine, adapter))

def parking_bill(hours, member, event, lost):
    units = max(0, hours - member)
    hourly = 300 * min(units, 2) + 150 * max(0, units - 2)
    return 3000 if lost else min(hourly, 1800 if event else 1200)

PARKING = """def parking(hours, member, event, lost):
    if lost:
        return 3000
    if member:
        if hours <= 1:
            return 0
        hours -= 1
    if event:
        cap = 1800
    else:
        cap = 1200
    cost = 0
    for hour in range(hours):
        if hour < 2:
            cost += 300
        else:
            cost += 150
        if cost >= cap:
            return cap
    return cost
"""
add(PARKING, (product(range(18), BOOL, BOOL, BOOL), parking_bill),
    ("predicate", wrap(PARKING, {"check_hours(hours)": "hours <= 1"}),
     "The helper hides a comparison without explaining the free hour for members."),
    (extract(PARKING, "return metered_charge(hours, cap)", "cost ="),
     "The meter applies both hourly tiers and stops charging at the daily cap."))

def file_rights(role, owner, frozen, archived):
    grants = {"guest": "read", "editor": "write", "admin": "manage", "auditor": "audit"}
    normal = "manage" if owner else grants.get(role, "none")
    restricted = {"write": "read", "manage": "restore" if archived else "manage"}
    return restricted.get(normal, normal) if archived or frozen else normal

ACCESS = """def access(role, owner, frozen, archived):
    if owner or role == "admin":
        grant = "manage"
    elif role == "auditor":
        grant = "audit"
    elif role == "editor":
        grant = "write"
    elif role == "guest":
        grant = "read"
    else:
        grant = "none"
    if archived:
        if grant == "manage":
            return "restore"
        if grant == "write":
            return "read"
    elif frozen:
        if grant == "write":
            return "read"
    return grant
"""
add(ACCESS, (product(("guest", "editor", "admin", "auditor", "external"), BOOL, BOOL, BOOL), file_rights),
    ("relay", relay(ACCESS),
     "Both dispatch and handle take the same arguments and leave every permission decision together."),
    (extract(ACCESS, "grant = role_grant(role, owner)", "if owner", "if archived"),
     "Role grants can change independently of restrictions on frozen and archived files."))

def rejected_codes(codes):
    errors = {"": "missing", "A1": "letters", "abc": "length", "ab": "letters"}
    return tuple(errors.get(s, "duplicate") for i, s in enumerate(codes) if s in errors or s in codes[:i])

CODES = """def validate_codes(codes):
    seen = set()
    errors = []
    for code in codes:
        if not code.strip():
            error = "missing"
        elif len(code) != 2:
            error = "length"
        elif not code.isalpha() or not code.isupper():
            error = "letters"
        else:
            error = None
        if error:
            errors.append(error)
            continue
        if code in seen:
            errors.append("duplicate")
        else:
            seen.add(code)
    return tuple(errors)
"""
add(CODES, (product(product(("", "AB", "CD", "XY", "abc", "ab", "A1"), repeat=3)), rejected_codes),
    ("predicate", wrap(CODES, {"check_code(code)": "code.isalpha()"}),
     "The wrapper hides isalpha while the caller still combines it with isupper."),
    (extract(CODES, "error = code_error(code)", "if not code", "if error"),
     "A single code has a format error even without a batch or duplicate history."))

def first_free(day, start, duration, busy):
    slots = set(range(max(9, start), {5: 13, 6: 9}.get(day, 17))) - set(busy)
    return next((h for h in sorted(slots) if set(range(h, h + duration)) <= slots), None)

SLOTS = """def appointment(day, start, duration, busy):
    if day == 6:
        return None
    if day == 5:
        close = 13
    else:
        close = 17
    for hour in range(9, close):
        if hour < start:
            continue
        if hour + duration > close:
            break
        available = True
        for slot in range(hour, hour + duration):
            if slot in busy:
                available = False
                break
        if available:
            return hour
    return None
"""
add(SLOTS, (product((0, 4, 5, 6), (8, 10, 12, 16), (1, 2, 4), ((), (10,), (9, 12, 14))), first_free),
    ("relay", relay(SLOTS),
     "Two calls forward every argument before the search even checks the day."),
    (extract(SLOTS, "available = interval_free(hour, duration, busy)", "available = True", "if available"),
     "A caller can test a whole interval for conflicts without searching for appointments."))

def shipment_total(goods, kg, remote, express):
    if remote and kg >= 11 and express:
        return None
    freight = 500 * (goods < 5000) + max(kg - 5, 0) * 80 + remote * (300, 600)[kg > 10]
    return goods + freight + express * max(freight, 700)

SHIPPING = """def checkout(goods, kg, remote, express):
    freight = 0
    if goods < 5000:
        freight = 500
    if kg > 5:
        freight += (kg - 5) * 80
    if remote:
        if kg > 10:
            freight += 600
        else:
            freight += 300
    total = goods + freight
    if express:
        if remote and kg > 10:
            return None
        if freight < 700:
            total += 700
        else:
            total += freight
    return total
"""
add(SHIPPING, (product((4999, 5000, 9000), (1, 5, 6, 10, 14), BOOL, BOOL), shipment_total),
    ("pass_state", extract(SHIPPING, "return finish(goods, kg, remote, express, freight)", "if remote"),
     "The second half needs every input plus a freight charge still missing the remote surcharge."),
    (extract(SHIPPING, "freight = standard_freight(goods, kg, remote)", "freight =", "total ="),
     "Standard freight combines the order threshold, excess weight and remote surcharge."))

def cancellation_amount(paid, days, insured, cancelled):
    covered = 80 if days > 0 else 25 * (days == 0)
    rate = 100 if cancelled or days >= 14 else max(covered * insured, 50 * (days >= 2))
    return paid if rate == 100 else max(0, paid * rate // 100 - 50)

REFUND = """def refund(paid, days, insured, cancelled):
    if paid <= 0:
        return 0
    if cancelled:
        return paid
    rate = 0
    if days >= 14:
        rate = 100
    elif days >= 2:
        rate = 50
    if insured and rate < 80:
        if days == 0:
            rate = 25
        elif days > 0:
            rate = 80
    amount = paid * rate // 100
    if 0 < rate < 100:
        if amount <= 50:
            return 0
        amount -= 50
    return amount
"""
add(REFUND, (product((0, 99, 100, 102, 501), (-1, 0, 1, 2, 13, 14, 30), BOOL, BOOL), cancellation_amount),
    ("pass_state", extract(REFUND, "return finish(paid, days, insured, rate)", "if insured"),
     "Both halves need the notice period. The second mixes insurance adjustments with fee collection."),
    (extract(REFUND, "rate = refund_rate(days, insured)", "rate =", "amount ="),
     "The notice tiers and insurance floor determine a percentage independently of the amount paid."))

QUANTITIES = {"": "missing", "-1": "integer", "0": "zero", "1": "ok", "49": "ok",
              "50": "bulk", "51": "pack", "100": "bulk", "101": "limit"}

def row_result(row, number):
    return number, QUANTITIES[row[1]] if row[0] == "A" else "sku"

ROWS = """def import_row(row, number):
    sku, units = row
    if not sku.strip() or sku.startswith("#"):
        status = "sku"
    elif not units:
        status = "missing"
    elif not units.isdecimal():
        status = "integer"
    else:
        count = int(units)
        if count < 1:
            status = "zero"
        elif count > 100:
            status = "limit"
        elif count >= 50 and count % 10:
            status = "pack"
        elif count >= 50:
            status = "bulk"
        else:
            status = "ok"
    return number, status
"""
add(ROWS, (product(product((" ", "#", "A"), QUANTITIES), (1, 2, 80)), row_result),
    ("per_branch", branches(ROWS, "sku missing integer zero limit pack bulk ok"),
     "Each helper returns a constant while the importer still selects every status."),
    (extract(ROWS, "status = order_status(sku, units)", "if not sku", "return number, status"),
     "Order validation takes two fields. The CSV callback unpacks rows and attaches line numbers."),
    "The CSV reader calls import_row(row, number) and expects (number, status).")

def log_totals(lines):
    tokens = [line.strip().partition(" ")[0] for line in lines]
    return tokens.count("E") + tokens.count("ERROR:"), tokens.count("W") + tokens.count("WARN:")

LOGS = """def count_alerts(lines):
    errors = 0
    warnings = 0
    for line in lines:
        if not line.strip():
            continue
        if line.lstrip().startswith("#"):
            continue
        token = line.split()[0]
        if token in ("E", "ERROR:"):
            level = "error"
        elif token in ("W", "WARN:"):
            level = "warning"
        else:
            level = "info"
        if level == "error":
            errors += 1
        elif level == "warning":
            warnings += 1
    return errors, warnings
"""
LINES = ("", "# E", " E disk ", "I ok", "E disk", "W ram", "ERROR: io", "WARN: cpu")
add(LOGS, (product(product(LINES, repeat=3)), log_totals),
    ("per_branch", branches(LOGS, "error warning info"),
     "One function per string leaves the mapping scattered across the same three branches."),
    (extract(LOGS, "level = severity(token)", "if token", "if level"),
     "Severity translates both log formats into one vocabulary without touching the counters."))

def support_deadline(priority, plan, weekend, outage):
    hours = {"critical": (4, 2), "high": (4, 2), "normal": (24, 8), "low": (48, 24)}[priority][plan]
    return int(priority != "critical") if outage else hours + 48 * (weekend and not plan)

SUPPORT = """def response_hours(priority, plan, weekend, outage):
    if outage:
        return 0 if priority == "critical" else 1
    if priority in ("high", "critical"):
        if plan:
            hours = 2
        else:
            hours = 4
    elif priority == "normal":
        if plan:
            hours = 8
        else:
            hours = 24
    elif plan:
        hours = 24
    else:
        hours = 48
    if weekend and not plan:
        hours += 48
    return hours
"""
add(SUPPORT, (product(("critical", "high", "normal", "low"), BOOL, BOOL, BOOL), support_deadline),
    ("branch_flag", flag(SUPPORT, "2", "4"),
     "The caller selects a literal by flag after checking both priority and coverage."),
    (extract(SUPPORT, "hours = service_window(priority, plan)", "if priority in", "if weekend"),
     "Contract response times depend on priority and plan independently of calendar delays."))

def baggage_due(bags, international, elite, heavy):
    return max(0, bags - 2 * elite - international) * (60 if international else 35) + 75 * heavy

BAGS = """def baggage(bags, international, elite, heavy):
    if elite:
        if international:
            free = 3
        else:
            free = 2
    elif international:
        free = 1
    else:
        free = 0
    total = 0
    for index in range(bags):
        if index >= free:
            if international:
                total += 60
            else:
                total += 35
        if index < heavy:
            total += 75
    return total
"""
add(BAGS, (((n, i, e, h) for n in range(5) for i, e, h in product(BOOL, BOOL, range(n + 1))), baggage_due),
    ("branch_flag", flag(BAGS, "60", "35"),
     "The loop chooses a flag and the helper repeats that choice to select a price."),
    (extract(BAGS, "free = baggage_allowance(elite, international)", "if elite", "total ="),
     "The allowance settles whether elite and international benefits stack before pricing any bag."))
