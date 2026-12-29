"""Measure the fixed host debug producer using only private socket pairs."""
from pathlib import Path
import resource
import socket
import statistics
import struct
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "build/alpha-target/debug/repados-system"
IDENTITY = b"org.repados.system/graphics/1"
SIZE = 1536 * 2048 * 4


def packet(kind, seq, data=b""):
    return struct.pack("<4sHHII", b"RPAD", 1, kind, seq, len(data)) + data


def cycle(frame, count):
    start = time.monotonic()
    end = start + 8

    def remaining():
        budget = end - time.monotonic()
        if budget <= 0:
            raise TimeoutError("session exceeded eight seconds")
        return budget

    def read(buffer):
        view = memoryview(buffer)
        while view:
            parent.settimeout(remaining())
            n = parent.recv_into(view)
            if not n:
                raise EOFError("producer disconnected")
            view = view[n:]

    def expect(data):
        actual = bytearray(len(data))
        read(actual)
        if actual != data:
            raise ValueError("unexpected RPAD response")

    parent, child = socket.socketpair()
    with parent, child:
        proc = subprocess.Popen([APP, "--graphics-v1"], env={}, stdin=child, stdout=child,
                                close_fds=True, start_new_session=True)
        child.close()
        try:
            expect(packet(1, 1, IDENTITY))
            parent.sendall(packet(2, 1, IDENTITY) + packet(6, 1))
            expect(packet(6, 1, b"ready"))
            ready = time.monotonic() - start
            durations = []
            for seq in range(2, count + 2):
                t = time.monotonic()
                parent.sendall(packet(7, seq, b"" if seq == 2 else struct.pack("<II", 768, 1700)))
                expect(packet(6, seq, b"RGBA8888/1536x2048"))
                read(frame)
                durations.append(time.monotonic() - t)
                i = (1700 * 1536 + 300) * 4
                if frame[i:i+4].hex() != ("375cbdff" if seq % 2 == 0 else "28645dff"):
                    raise ValueError("stale frame")
            stop = packet(5, count + 2)
            parent.sendall(stop)
            expect(stop)
            if proc.wait(timeout=remaining()) != 0:
                raise RuntimeError("child failure")
            return ready, durations, time.monotonic() - start
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


def main():
    if APP.is_symlink() or APP.resolve() != APP or not APP.is_file():
        raise ValueError("build the host producer first")
    frame = bytearray(SIZE)
    ready, draws, cycles = [], [], []
    for _ in range(20):
        r, d, c = cycle(frame, 3)
        ready.append(r)
        draws.extend(d)
        cycles.append(c)
    _, sustained, _ = cycle(frame, 60)
    for name, values in (("ready", ready), ("draw+IPC", draws), ("three-frame cycle", cycles),
                         ("single session draw+IPC", sustained)):
        print(name, len(values), "median_ms", round(statistics.median(values)*1000, 3),
              "max_ms", round(max(values)*1000, 3))
    rss = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    print("producer peak RSS KiB", rss // 1024 if sys.platform == "darwin" else rss)
    print("reused receiver bytes", len(frame))


if __name__ == "__main__":
    main()
