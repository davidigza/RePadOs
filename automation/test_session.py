import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import json
import session


class Checkpoint(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(temp.name)
        Path("logs").mkdir()
        self.log = Path("logs/test.log")
        self.log.write_text("test\nEND now EXIT=0 PASS\n")
        self.event = {"result":"PASS","next":"2B","evidence":[str(self.log)]}

    def run_session(self, failure=False):
        with patch("builtins.input",return_value=json.dumps(self.event)), patch.object(
            session,"verify",side_effect=[None,ValueError()] if failure else [None,None]):
            session.session()

    def test_pass_and_change(self):
        self.run_session()
        history = json.loads(session.STATE.read_text())
        self.assertEqual(session.advance(history),"2B")
        self.log.write_text("changed")
        with self.assertRaises(ValueError):
            session.advance(history)

    def test_partial(self):
        self.event["result"] = "PARTIAL"
        self.run_session()
        self.assertEqual(session.advance(json.loads(session.STATE.read_text())),"2A")

    def test_failed_closing_check(self):
        with self.assertRaises(ValueError):
            self.run_session(True)
        self.assertFalse(session.STATE.exists())

    def test_failed_task(self):
        self.log.write_text("END now EXIT=1 FAIL")
        with self.assertRaises(ValueError):
            self.run_session()

    def test_lock(self):
        with Path("logs/rmc.lock").open("a") as f:
            session.fcntl.flock(f,session.fcntl.LOCK_EX)
            with self.assertRaises(BlockingIOError):
                self.run_session()

    def test_outside(self):
        self.event["evidence"].append("../other.log")
        with self.assertRaises(ValueError):
            self.run_session()


if __name__ == "__main__":
    unittest.main()
