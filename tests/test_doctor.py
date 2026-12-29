import plistlib
import unittest
from scripts.doctor import usb


class Inventory(unittest.TestCase):
    def test_denied(self):
        for raw in (None, b"", b"bad", plistlib.dumps({})):
            self.assertEqual(usb(raw)["status"], "unavailable")

    def test_empty(self):
        self.assertEqual(usb(plistlib.dumps([]))["apple"], [])

    def test_ambiguous(self):
        nodes = [{"idVendor": 1452, "idProduct": pid, "USB Serial Number": "PRIVATE"}
                 for pid in (0x1227, 0x4141, 0x1281)]
        nodes.append({"idVendor": 1, "idProduct": 0x1227})
        result = usb(plistlib.dumps(nodes))
        self.assertFalse(result["identity_verified"])
        self.assertNotIn("PRIVATE", str(result))
        self.assertEqual([x["hint"] for x in result["apple"]], ["DFU", "PongoOS", "recovery"])
