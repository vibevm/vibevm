import unittest
from receipt import receipt


class ReceiptTest(unittest.TestCase):
    def test_receipt(self):
        self.assertEqual(receipt(4), 4)
