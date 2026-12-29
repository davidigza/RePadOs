from scripts import power_candidate as pc
from tempfile import TemporaryDirectory
from pathlib import Path
import unittest


class Archives(unittest.TestCase):
    def test_bad_path_or_truncated(self):
        for raw in [pc.entry("../bad"), pc.entry("a", b"b")[:-2], b"untrusted", pc.entry("/init")]:
            with self.assertRaises(ValueError):
                pc.unpack(raw + pc.entry("TRAILER!!!"))

    def test_overlays(self):
        end = pc.entry("TRAILER!!!")
        raw = pc.entry("init", b"old") + end + pc.entry("init", b"new") + end
        self.assertEqual(pc.unpack(raw)["init"][1], b"new")

    def test_wrong_elf(self):
        with self.assertRaises(ValueError):
            pc.arm64(b"\x7fELF\x02\x01" + bytes(100))

    def test_modified_artifact(self):
        with TemporaryDirectory() as td:
            out=Path(td)
            (out/"kernel").write_bytes(b"bad")
            with self.assertRaises(ValueError):
                pc.verify(out,{"kernel":b"good"})
