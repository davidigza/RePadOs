"""Regression cases for interrupted and split 10-minute runs."""
import json
from pathlib import Path
import tempfile
import unittest
from clip_report import measure


class ClipReport(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name)/'sample.log'
        self.rows = [
            dict(event='launch', chrome='159.0.8154.112', seconds=600),
            dict(event='ready', avc='probably', aac='probably', mse=True),
            dict(event='eme', status='access')]
        for t in range(0,600,5):
            self.rows.append(dict(event='guest', t=t, SwapTotalKiB=0, MemTotalKiB=2014036,
                MemAvailableKiB=1450000, memorySomeUs=0, oomKills=0, cpuTicks=100*t, idleTicks=25*t))
        self.clip = dict(event='clip',height=480,actual=480,mediaTime=600,elapsedMs=600010,
                         total=18000,dropped=180,decoded=18000,audioBytes=1000000,
                         audioRunning=True,peak=0.01,waits=1)
        self.rows.append(self.clip)

    def report(self, height=480, trailer=''):
        self.path.write_text("Features: fp asimd\n"+'\n'.join(map(json.dumps,self.rows))+trailer)
        return measure(self.path,'tcg',height)

    def test_partial_parent(self):
        report=self.report()
        self.assertFalse(report['wholeRunPassed'])
        self.assertEqual(report['droppedPct'],1)
        self.assertEqual(report['cpuBusyPct'],75)
        with self.assertRaises(ValueError):
            self.report(720)

    def test_720_requires_clean_exit(self):
        self.clip.update(height=720,actual=720)
        self.rows.extend([dict(event='done'),dict(event='summary',clearSignal=True)])
        with self.assertRaises(ValueError):
            self.report(720)
        self.assertTrue(self.report(720,'\nEND test EXIT=0 PASS')['wholeRunPassed'])

    def test_no_audio_or_incomplete(self):
        for fault in [dict(mediaTime=500),dict(audioRunning=False),
                      dict(dropped=18000),dict(peak=0),dict(actual=720)]:
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                self.rows[-1]=self.clip|fault
                self.report()


    def test_missing_guest_field(self):
        self.rows[5].pop("t")
        with self.assertRaises(ValueError):
            self.report()

    def test_negative_memory(self):
        self.rows[5]["MemAvailableKiB"] = -1
        with self.assertRaises(ValueError):
            self.report()

    def test_counter_rollback(self):
        self.rows[5]["cpuTicks"] = 0
        with self.assertRaises(ValueError):
            self.report()

    def test_negative_oom_counter(self):
        self.rows[5]["oomKills"] = -1
        with self.assertRaises(ValueError):
            self.report()

    def test_negative_initial_time(self):
        self.rows[3]["t"] = -1
        with self.assertRaises(ValueError):
            self.report()

    def test_boolean_frame_count(self):
        self.clip["decoded"] = True
        with self.assertRaises(ValueError):
            self.report()

    def test_missing_telemetry(self):
        del self.rows[7:70]
        with self.assertRaises(ValueError):
            self.report()


if __name__=='__main__':
    unittest.main()
