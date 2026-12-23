import unittest

from invoice import Address, invoice


class InvoiceTest(unittest.TestCase):
    def test_address_keeps_the_same_field_order(self):
        address = Address("Calle Mayor 1", "Madrid", "28013")
        result = invoice("Ana", 25, "EUR", address)
        self.assertEqual(result["address"], ("Calle Mayor 1", "Madrid", "28013"))
        self.assertEqual(result["payment"], (25, "EUR"))
