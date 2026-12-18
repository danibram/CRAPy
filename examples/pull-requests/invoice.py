def invoice(customer, amount, currency, street, city, postcode):
    return {
        "customer": customer,
        "payment": (amount, currency),
        "address": (street, city, postcode),
    }
