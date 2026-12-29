#!/usr/bin/env python3

import hashlib
import os
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

SOURCE = (
    ROOT /
    "system/repados-supervisor/repados-supervisor.sh"
)

EXPECTED_HASH = (
    "46620a4d21d532a7c77df447ff4e482b"
    "6afa538ab564d2374dc5d41743ccf094"
)


class SupervisorTests(unittest.TestCase):

    def template(self, original):
        return original.decode()

    def setUp(self):

        self.tmp = tempfile.TemporaryDirectory(
            prefix="repados-supervisor-"
        )

        self.root = Path(self.tmp.name)
        self.addCleanup(self.tmp.cleanup)

        self.logdir = self.root / "logs"
        self.logdir.mkdir()

        self.process = None

        original = SOURCE.read_bytes()

        self.assertEqual(
            hashlib.sha256(original).hexdigest(),
            EXPECTED_HASH
        )

        s = self.template(original)

        replacements = {
            "LOGDIR=/var/log/repados":
                f'LOGDIR="{self.logdir}"',

            "POWER=/usr/bin/repados-power":
                f'POWER="{self.root}/power"',

            "UI=/usr/bin/repados-ui":
                f'UI="{self.root}/ui"',

            "CHARGER=/lib/modules/repados-d2207-readonly.ko":
                f'CHARGER="{self.root}/absent.ko"',

            "[ -c /dev/fb0 ]":
                f'[ -f "{self.root}/display" ]',

            "sleep 5":
                "sleep 0.1",

            "sleep 1":
                "sleep 0.1"
        }

        for old, new in replacements.items():
            self.assertIn(old, s)
            s = s.replace(old, new)

        start = s.index("touch_ready() {")
        end = s.index("\n}", start) + 2

        s = (
            s[:start]
            + 'touch_ready() {\n'
            + f'    [ -f "{self.root}/touch" ]\n'
            + '}\n'
            + s[end:]
        )

        self.assertNotIn(
            "/lib/modules/repados-d2207-readonly.ko",
            s
        )

        self.supervisor = self.root / "supervisor.sh"
        self.supervisor.write_text(s)

        self.supervisor.chmod(0o700)

        self.addCleanup(self.stop)

    def mock(self, name, body):

        p = self.root / name

        p.write_text(
            "#!/bin/sh\n"
            + body
            + "\n"
        )

        p.chmod(0o700)

    def hardware(self):

        (self.root / "display").touch()
        (self.root / "touch").touch()

    def start(self):

        self.process = subprocess.Popen(
            ["/bin/sh", str(self.supervisor)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True
        )

    def stop(self):

        if self.process is None:
            return

        if self.process.poll() is None:
            self.process.terminate()

            try:
                self.process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()

        # Clean up only the isolated mock process group.
        try:
            os.killpg(self.process.pid, 9)
        except ProcessLookupError:
            pass

    def logs(self):

        p = self.logdir / "supervisor.log"

        return p.read_text() if p.exists() else ""

    def wait_for(self, text, timeout=8):

        deadline = time.monotonic() + timeout

        while time.monotonic() < deadline:

            if text in self.logs():
                return

            time.sleep(0.05)

        self.fail(
            f"Missing log: {text}\n{self.logs()}"
        )

    def test_normal_start(self):

        self.hardware()

        self.mock("power", "exec sleep 30")
        self.mock("ui", "exec sleep 30")

        self.start()

        self.wait_for(
            "Starting Power Manager: attempt 1"
        )

        self.wait_for(
            "Starting launcher: attempt 1"
        )

        time.sleep(0.3)

        self.assertIsNone(self.process.poll())

        self.assertNotIn(
            "attempt 2", self.logs()
        )

    def test_launcher_restart_budget(self):

        self.hardware()

        self.mock("power", "exec sleep 30")
        self.mock("ui", "exit 1")

        self.start()

        self.wait_for(
            "Starting launcher: attempt 3"
        )

        time.sleep(0.5)

        self.assertNotIn(
            "Starting launcher: attempt 4",
            self.logs()
        )

        self.assertIsNone(self.process.poll())

    def test_power_restart_budget(self):

        self.hardware()

        self.mock("power", "exit 1")
        self.mock("ui", "exec sleep 30")

        self.start()

        self.wait_for(
            "Starting Power Manager: attempt 3"
        )

        time.sleep(0.5)

        self.assertNotIn(
            "Starting Power Manager: attempt 4",
            self.logs()
        )

        self.assertIsNone(self.process.poll())

    def test_both_services_fail(self):

        self.hardware()

        self.mock("power", "exit 1")
        self.mock("ui", "exit 1")

        self.start()

        self.wait_for(
            "Restart budget exhausted"
        )

        self.assertEqual(
            self.process.wait(timeout=5),
            1
        )

    def test_missing_display(self):

        self.mock("power", "exec sleep 30")
        self.mock("ui", "exec sleep 30")

        self.start()

        self.wait_for(
            "Display, touchscreen or launcher unavailable"
        )

        self.assertNotIn(
            "Starting launcher",
            self.logs()
        )

        self.assertIsNone(self.process.poll())

    def test_missing_charger(self):

        self.hardware()

        self.mock("power", "exec sleep 30")
        self.mock("ui", "exec sleep 30")

        self.start()

        self.wait_for(
            "D2207 module unavailable"
        )

        self.wait_for(
            "Starting launcher: attempt 1"
        )

    def test_graceful_shutdown(self):

        self.hardware()

        self.mock("power", "exec sleep 30")
        self.mock("ui", "exec sleep 30")

        self.start()

        self.wait_for(
            "Starting launcher: attempt 1"
        )

        time.sleep(0.2)

        self.process.terminate()

        self.assertEqual(
            self.process.wait(timeout=5),
            0
        )

        self.assertEqual(
            self.logs().count(
                "Stopping supervisor"
            ),
            1
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)
