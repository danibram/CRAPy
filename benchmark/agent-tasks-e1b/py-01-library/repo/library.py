# Purpose: Renew library loans.
# Invariants: Staff may renew overdue items. Reservations stop all renewals.
# Verify: python3 -m unittest

from dataclasses import dataclass
from datetime import date, timedelta


@dataclass(frozen=True)
class Loan:
    due: date
    renewals: int = 0
    reserved: bool = False
    blocked: bool = False
    staff: bool = False


def can_renew(loan: Loan, today: date) -> bool:
    return (
        not loan.blocked
        and not loan.reserved
        and loan.renewals < 2
        and (today <= loan.due or loan.staff)
    )


def loan_period(section: str) -> int:
    if section == "reference":
        return 0
    if section in ("film", "magazine"):
        if section == "film":
            return 7
        else:
            return 7
    return 21


def renew(loan: Loan, section: str, today: date) -> date | None:
    days = loan_period(section)
    if days and can_renew(loan, today):
        return max(today, loan.due) + timedelta(days=days)
    return None
