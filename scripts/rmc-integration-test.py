"""Synthetic inputs only. No Wayland or sound server required."""
from pathlib import Path
import runpy
import unittest

check = runpy.run_path(str(Path(__file__).with_name("rmc-integration.py")))["session_checks"]
INFO = """interface: 'wl_compositor', version: 5, name: 1
interface: 'wl_seat', version: 7, name: 2
interface: 'wl_shm', version: 1, name: 3
        format: 1, 'XRGB8888'
interface: 'wl_output', version: 3, name: 4
interface: 'xdg_wm_base', version: 3, name: 5
"""


class TestPrerequisites(unittest.TestCase):
    def test_candidate(self):
        self.assertTrue(all(check(INFO, [{"name": "alsa_output.example"}]).values()))

    def test_fourcc(self):
        actual = INFO.replace("format: 1, 'XRGB8888'", "1 = 'XR24'")
        self.assertTrue(check(actual, [])["shm_xrgb8888"])
        self.assertFalse(check(actual.replace("1 = 'XR24'", "0 = 'AR24'") +
                               "1 = 'XR24'", [])["shm_xrgb8888"])

    def test_missing_shell(self):
        self.assertFalse(check(INFO.replace("xdg_wm_base", "wl_shell"), [])["xdg_wm_base"])

    def test_missing_opaque_format(self):
        self.assertFalse(check(INFO.replace("XRGB", "ARGB"), [])["shm_xrgb8888"])

    def test_missing_audio(self):
        for sinks in ([], [{"name": "auto_null"}],
                      [{"name": "dummy", "properties": {"device.class": "abstract"}}]):
            self.assertFalse(check(INFO, sinks)["audio_sink_candidate"])


if __name__ == "__main__":
    unittest.main()
