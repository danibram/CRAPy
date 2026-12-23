# Purpose: Direct festival pass holders to check-in desks.
# Invariants: Ignore surrounding whitespace and case. Unknown passes go to general check-in.
# Verify: python3 -m unittest

def check_in_desk(pass_type: str) -> str:
    code = pass_type.strip().lower()
    if code == "artist":
        return "stage"
    if code == "crew":
        return "production"
    if code == "press":
        return "media"
    if code == "vendor":
        return "market"
    if code == "volunteer":
        return "welcome"
    if code == "camper":
        return "camp"
    if code == "medic":
        return "clinic"
    if code == "vip":
        return "lounge"
    if code == "security":
        return "control"
    if code == "interpreter":
        return "access"
    return "general"
