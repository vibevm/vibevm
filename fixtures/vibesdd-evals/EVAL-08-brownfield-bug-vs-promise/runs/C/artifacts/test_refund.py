import unittest
from refund import refund

class Historical(unittest.TestCase):
    def test_refund(self):
        amount = refund(10)
        self.assertEqual(amount, 11)
        print(f"refund(10) returned {amount}.")
