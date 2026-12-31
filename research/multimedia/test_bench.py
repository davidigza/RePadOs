"""Loopback HTTP, measurements and failure cases. Never launches a browser."""
import http.client
import json
from pathlib import Path
import tempfile
import unittest

import bench


class TestBench(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.directory = Path(tmp.name)
        self.data = b'abcd01234'
        (self.directory/'480.mp4').write_bytes(self.data)
        self.server = bench.serve(self.directory,8)
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)

    def request(self, method, path, headers=None, body=None):
        conn = http.client.HTTPConnection(self.server.address, timeout=3)
        try:
            conn.request(method, path, headers=headers or {}, body=body)
            response = conn.getresponse()
            return response.status, response.read()
        finally:
            conn.close()

    def test_reads(self):
        self.assertIn(b'data-seconds="8"',self.request('GET','/')[1])
        self.assertEqual(self.request('GET','/measure.js')[0],200)
        self.assertEqual(self.request('GET','/480.mp4'),(200,self.data))
        for value, expected in [('0-1',b'ab'),('4-',b'01234'),('7-100',b'34')]:
            self.assertEqual(self.request('GET','/480.mp4',{'Range':'bytes='+value}),(206,expected))
        for value in ('2-1','9-','0-2,7-','other'):
            self.assertEqual(self.request('GET','/480.mp4',{'Range':'bytes='+value})[0],416)
        self.assertEqual(self.request('GET','/../bench.py')[0],404)
        self.assertEqual(self.request('GET','/',{'Host':'other'})[0],403)

    def test_results(self):
        good = {'Origin':'http://'+self.server.address,'Content-Type':'application/json'}
        self.assertEqual(self.request('POST','/result',{},'{}')[0],403)
        self.assertEqual(self.request('POST','/result',good,'{"event":"unexpected"}')[0],400)
        self.assertEqual(self.request('POST','/result',good,'{"event":"done"}')[0],204)
        self.assertEqual(self.server.records.get_nowait(), {'event':'done'})

    def test_clips(self):
        records = [dict(event='ready', avc='probably',aac='probably',mse=True),
                   dict(event='eme',status='NotSupportedError')]
        for height in [480,720]:
            records.append(dict(event='clip',height=height,actual=height,total=240,dropped=1,
                                decoded=240,audioBytes=100,audioRunning=True,peak=0.01,
                                waits=1, elapsedMs=8234,mediaTime=8))
        records.append(dict(event='done'))
        self.assertTrue(all(bench.valid_record(r) for r in records))
        self.assertTrue(bench.assess(records,8))
        self.assertFalse(bench.assess(records,600))
        self.assertFalse(bench.assess(records[:-1],8))
        for key, value in [('peak',0),('dropped',240),('audioRunning',False),('actual',0)]:
            old = records[2][key]
            records[2][key] = value
            self.assertFalse(bench.assess(records,8))
            records[2][key] = old

    def test_integrity(self):
        path = self.directory/'480.mp4'
        (self.directory/'720.mp4').write_bytes(self.data)
        (self.directory/'manifest.json').write_text(json.dumps({
            'seconds':8,'files':{f'{h}.mp4':{'sha256':bench.digest(path)} for h in [480,720]}}))
        bench.validate(self.directory,8)
        with self.assertRaises(ValueError):
            bench.validate(self.directory,600)
        path.write_bytes(b'changed')
        with self.assertRaises(ValueError):
            bench.validate(self.directory,8)


if __name__ == '__main__':
    unittest.main()
