from typing import NamedTuple


class Address(NamedTuple):
    street: str
    city: str
    postcode: str


def invoice(customer, amount, currency, address: Address):
    return {
        "customer": customer,
        "payment": (amount, currency),
        "address": address,
    }
