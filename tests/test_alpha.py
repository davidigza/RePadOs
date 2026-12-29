import unittest
from scripts import alpha_candidate as alpha
import test_supervisor


class AlphaSupervisor(test_supervisor.SupervisorTests):
    def template(self, original):
        return alpha.supervisor(original).decode().replace(' -lt 60 ]', ' -lt 15 ]')

    def test_log_rotation(self):
        log = self.logdir / "supervisor.log"
        log.write_bytes(b"x" * 8192)
        self.hardware()
        self.mock("power", "exec sleep 30")
        self.mock("ui", "exec sleep 30")
        self.start()
        self.wait_for("Starting launcher")
        self.assertEqual((self.logdir / "supervisor.previous").stat().st_size, 8192)
        self.assertLess(log.stat().st_size, 8192)


class Assembly(unittest.TestCase):
    def test_pins(self):
        with self.assertRaises(ValueError):
            alpha.supervisor(b"unreviewed")

    def test_hook(self):
        for token in (b"telnet", b"dropbear", b"mount", b"charging", b"setup_usb"):
            self.assertNotIn(token, alpha.HOOK)
