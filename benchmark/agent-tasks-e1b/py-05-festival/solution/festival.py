# Purpose: Direct festival pass holders to check-in desks.
# Invariants: Ignore surrounding whitespace and case. Unknown passes go to general check-in.
# Verify: python3 -m unittest

DESKS = {
    "artist": "stage",
    "crew": "production",
    "press": "media",
    "vendor": "market",
    "volunteer": "welcome",
    "camper": "camp",
    "medic": "clinic",
    "vip": "lounge",
    "security": "control",
    "interpreter": "access",
}


def check_in_desk(pass_type: str) -> str:
    code = pass_type.strip().lower()
    return DESKS.get(code, "general")
