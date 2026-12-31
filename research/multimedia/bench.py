"""Non-root, disposable, isolated ARM64 guest only. JSONL output contains no profile data."""
import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import math
import os
from pathlib import Path
import platform
import queue
import re
import subprocess
from profile_cleanup import private_profile
import threading
import time
from fixtures import digest

ROOT = Path(__file__).resolve().parent


def emit(**data):
    print(json.dumps(data, sort_keys=True), flush=True)


def byte_range(header, size):
    if header is None:
        return 0, size - 1
    match = re.fullmatch(r'bytes=(\d+)-(\d*)', header)
    if not match:
        raise ValueError()
    first, last = match.groups()
    start, end = int(first), min(int(last), size - 1) if last else size - 1
    if start > end:
        raise ValueError()
    return start, end


def valid_record(data):
    fields = {
        'ready': {'avc', 'aac', 'mse'}, 'eme': {'status'}, 'done': set(),
        'failed': {'errorCode'},
        'clip': {'height','actual','total','dropped','decoded','audioBytes','audioRunning',
                 'peak','waits','elapsedMs','mediaTime'}
    }
    if not isinstance(data, dict) or not isinstance(data.get('event'), str):
        return False
    event = data['event']
    if event not in fields or set(data) != fields[event] | {'event'}:
        return False
    if event == 'ready':
        return all(data[k] in ('', 'maybe', 'probably') for k in ('avc', 'aac')) and type(data['mse']) is bool
    if event == 'eme':
        return data['status'] in ('access', 'unavailable','SecurityError','NotSupportedError','error','timeout')
    return all(isinstance(data[k], (int, float)) and math.isfinite(data[k]) for k in fields[event])


class LocalHandler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.headers.get('Host') != self.server.address:
            return self.send_error(403)
        if self.path in ('/', '/measure.js'):
            if self.path == '/':
                body = (f'<!doctype html><body data-seconds="{self.server.seconds}">'
                        '<video playsinline></video><script src="/measure.js"></script>').encode()
                kind = 'text/html'
            else:
                body = (ROOT / 'measure.js').read_bytes()
                kind = 'text/javascript'
            self.send_response(200)
            self.send_header('Content-Type', kind)
            self.send_header('Content-Security-Policy', "default-src 'self'; frame-ancestors 'none'")
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path not in ('/480.mp4', '/720.mp4'):
            return self.send_error(404)
        path = self.server.media / self.path[1:]
        size = path.stat().st_size
        header = self.headers.get('Range')
        try:
            start, end = byte_range(header, size)
        except ValueError:
            self.send_response(416)
            self.send_header('Content-Range', f'bytes */{size}')
            self.end_headers()
            return
        self.send_response(206 if header else 200)
        if header:
            self.send_header('Content-Range', f'bytes {start}-{end}/{size}')
        remaining = end - start + 1
        self.send_header('Accept-Ranges', 'bytes')
        self.send_header('Content-Type', 'video/mp4')
        self.send_header('Content-Length', str(remaining))
        self.end_headers()
        try:
            with path.open('rb') as f:
                f.seek(start)
                while remaining:
                    chunk = f.read(min(65536, remaining))
                    if not chunk:
                        return
                    self.wfile.write(chunk)
                    remaining -= len(chunk)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def do_POST(self):
        if (self.path != '/result' or self.headers.get('Host') != self.server.address
                or self.headers.get('Origin') != 'http://' + self.server.address
                or self.headers.get('Content-Type') != 'application/json'):
            return self.send_error(403)
        try:
            length = int(self.headers.get('Content-Length','0'))
            if not 0 < length < 2048:
                raise ValueError()
            data = json.loads(self.rfile.read(length))
            if not valid_record(data):
                raise ValueError()
        except (ValueError, OverflowError):
            return self.send_error(400)
        self.send_response(204)
        self.end_headers()
        self.server.records.put(data)


def serve(media, seconds):
    server = ThreadingHTTPServer(('127.0.0.1', 0), LocalHandler)
    server.address = '127.0.0.1:' + str(server.server_port)
    server.seconds, server.media, server.records = seconds, media, queue.Queue()
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def validate(media, seconds):
    manifest = json.loads((media / 'manifest.json').read_text())
    if manifest['seconds'] < seconds:
        raise ValueError('test longer than fixtures')
    for height in [480,720]:
        name = f'{height}.mp4'
        if digest(media / name) != manifest['files'][name]['sha256']:
            raise ValueError('media digest mismatch')


def sample():
    values = {}
    for line in Path('/proc/meminfo').read_text().splitlines():
        key, val = line.split(':')
        if key in ['MemAvailable', 'MemTotal', 'SwapFree', 'SwapTotal']:
            values[key + 'KiB'] = int(val.split()[0])
    cpu = list(map(int, Path('/proc/stat').read_text().splitlines()[0].split()[1:9]))
    values.update(cpuTicks=sum(cpu), idleTicks=cpu[3]+cpu[4])
    for key in ['cpu', 'memory']:
        path = Path('/proc/pressure') / key
        if path.exists():
            values[key+'SomeUs'] = int(path.read_text().splitlines()[0].split('total=')[1])
    for line in Path('/proc/vmstat').read_text().splitlines():
        if line.startswith('oom_kill '):
            values['oomKills'] = int(line.split()[1])
    return values


def assess(records, seconds):
    clips = [d for d in records if d['event'] == 'clip']
    return ([r['event'] for r in records] == ['ready','eme','clip','clip','done']
            and [d['height'] for d in clips] == [480,720]
            and all(d['actual'] == d['height'] and d['mediaTime'] >= seconds - 0.1
                    and d['total'] > d['dropped'] >= 0 and d['peak'] > 0.001
                    and d['audioRunning'] is True for d in clips))


def monitor(server, proc, seconds):
    records = []
    start = time.monotonic()
    next_sample = start
    while time.monotonic() - start < 300 + 4*seconds:
        if time.monotonic() >= next_sample:
            emit(event='guest', t=round(time.monotonic()-start,1), **sample())
            next_sample += 5
        if proc.poll() is not None:
            emit(event='browserExit', code=proc.returncode)
            return 1
        try:
            data = server.records.get(timeout=1)
        except queue.Empty:
            continue
        records.append(data)
        emit(**data)
        if data['event'] in ('done','failed'):
            clear_ok = assess(records, seconds)
            eme_ok = any(d.get('status') == 'access' for d in records)
            emit(event='summary', seconds=seconds, clearSignal=clear_ok,
                 emeAccess=eme_ok, licensedPlayback='untested')
            return 0 if clear_ok and eme_ok else 2
    emit(event='timeout')
    return 1


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--seconds', choices=[8,600], type=int, required=True)
    parser.add_argument('--media', type=Path, default=ROOT)
    args = parser.parse_args()
    if (platform.system() != 'Linux' or platform.machine() != 'aarch64'
            or os.geteuid() == 0 or not os.getenv('WAYLAND_DISPLAY')):
        parser.error('requires a non-root ARM64 Linux Wayland guest')
    validate(args.media, args.seconds)
    binary = '/usr/bin/google-chrome-stable'
    version = subprocess.check_output([binary,'--version'], text=True, timeout=30)
    emit(event='launch', chrome=re.search(r'[0-9.]+', version).group(), seconds=args.seconds)
    with serve(args.media, args.seconds) as server, private_profile() as profile:
        command = [binary, '--user-data-dir='+profile, '--ozone-platform=wayland',
                   '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
                   '--disable-sync', '--autoplay-policy=no-user-gesture-required',
                   'http://' + server.address + '/']
        with subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as proc:
            try:
                return monitor(server, proc, args.seconds)
            finally:
                server.shutdown()
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(timeout=15)
                    except subprocess.TimeoutExpired:
                        proc.kill()


if __name__ == '__main__':
    raise SystemExit(main())
