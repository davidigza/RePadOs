"""Synthetic fixture records exercise calculations only."""
import json
import unittest
from summary import summarize


class TestSummary(unittest.TestCase):
    def setUp(self):
        def guest(t):
            return dict(event='guest', t=t, MemAvailableKiB=1024*(300-t), SwapTotalKiB=0,
                        SwapFreeKiB=0, cpuTicks=100*t, idleTicks=25*t, oomKills=0)
        def clip(h):
            return dict(event='clip',height=h,actual=h,total=240,dropped=6,decoded=240,
                        audioBytes=101,audioRunning=True,peak=0.01,waits=1,elapsedMs=8100,
                        mediaTime=8)
        self.lines = list(map(json.dumps,[
            dict(event='launch', chrome='test',seconds=8),guest(0),
            dict(event='ready',avc='probably',aac='probably',mse=True),
            dict(event='eme',status='NotSupportedError'),clip(480),guest(15),clip(720),
            dict(event='done'),dict(event='summary',seconds=8)
        ]))

    def test_summary(self):
        d = summarize(self.lines)
        self.assertEqual(d['guest']['guestCpuBusyPct'],75)
        self.assertEqual(d['guest']['minAvailableMiB'],285)
        self.assertEqual(d['clips'][0]['droppedPct'],2.5)
        self.assertIsNone(d['guest']['memorySomeUs'])
        self.assertEqual(d['eme'],'NotSupportedError')
        self.assertTrue(d['clearSignal'])

    def test_incomplete(self):
        for lines in ([], self.lines[:-1], self.lines[1:], 2*self.lines):
            with self.assertRaises(ValueError):
                summarize(lines)


if __name__ == '__main__':
    unittest.main()
