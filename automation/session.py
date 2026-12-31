"""One coordinator, immutable baseline, atomic local progress."""
import fcntl
import hashlib
import json
import os
import sys
from pathlib import Path
import tempfile
from datetime import datetime, timezone

PHASES = {
    "2A": "Verified Debian 13 ARM64 new guest, isolated disk, 2048 MiB, 3 CPUs, console, shutdown and repeat boot",
    "2B": "Signed Chrome, non-root sandbox startup and ISA logs on Cortex-A53 TCG and HVF control",
    "2C": "Clear AVC/AAC 480p and 720p ten-minute results, audio, dropped frames and memory",
    "2D": "Official EME access and authorized sample playback without personal credentials",
    "3A": "Repeatable single-tab memory and CPU measurements, pressure and OOM checks",
    "3B": "Isolated Wayland UI and browser focus, input and recovery tests",
    "4A": "Reviewed open driver integration and offline build verification for J81",
    "4B": "Distinct experimental RAM-only image, offline manifest and recovery review. Stop before hardware",
}
LOG = Path("logs")
STATE = LOG / "rmc-checkpoints.json"


def verify():
    pins = json.loads(Path("automation/pins.json").read_text())
    if len(pins) != 16:
        raise ValueError("incomplete pins")
    for name, digest in pins.items():
        with open(name, "rb") as stream:
            h = hashlib.sha256()
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                h.update(chunk)
        if h.hexdigest() != digest:
            raise ValueError("changed artifact " + name)
        print("OK", name, digest)


def advance(history):
    phases = iter(PHASES)
    current = next(phases)
    for event in history:
        if not current or event["phase"] != current or event["result"] not in ("PASS", "PARTIAL", "BLOCKED"):
            raise ValueError("invalid checkpoint")
        if not event["next"].strip() or not event["evidence"]:
            raise ValueError("missing evidence or next action")
        for name, digest in event["evidence"].items():
            p = Path(name)
            if p.resolve().parent != LOG.resolve() or p.suffix != ".log" or p.is_symlink():
                raise ValueError("expected local task log")
            data = p.read_bytes()
            if not data or hashlib.sha256(data).hexdigest() != digest:
                raise ValueError("changed evidence")
            if event["result"] == "PASS" and not data.rstrip().endswith(b"EXIT=0 PASS"):
                raise ValueError("unsuccessful evidence")
        if event["result"] == "PASS":
            current = next(phases, None)
    return current


def session():
    with (LOG / "rmc.lock").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            if sys.argv[1:] == ["--scheduled"]:
                print("BUSY: coordinator already active")
                return
            raise
        history = json.loads(STATE.read_text()) if STATE.exists() else []
        phase = advance(history)
        if not phase:
            print("COMPLETE")
            return
        scheduled = sys.argv[1:] == ["--scheduled"]
        if scheduled and ((LOG/"rmc.pause").exists() or
                          (history and history[-1]["result"] == "BLOCKED")):
            print("PAUSED")
            return
        verify()
        print("READY", phase, PHASES[phase], history[-1]["next"] if history else "")
        try:
            if scheduled:
                from scheduled import work
                event = work(phase, PHASES[phase])
            else:
                event = json.loads(input())
        finally:
            verify()
        if set(event) != {"next", "result", "evidence"} or not isinstance(event["evidence"], list):
            raise ValueError("invalid result format")
        for name in event["evidence"]:
            p = Path(name)
            if p.resolve().parent != LOG.resolve() or p.suffix != ".log" or p.is_symlink():
                raise ValueError("invalid log path")
        event["phase"] = phase
        event["utc"] = datetime.now(timezone.utc).isoformat()
        event["evidence"] = {p: hashlib.sha256(Path(p).read_bytes()).hexdigest() for p in event["evidence"]
                             if Path(p).resolve().parent == LOG.resolve() and Path(p).suffix == ".log"}
        history.append(event)
        upcoming = advance(history)
        with tempfile.NamedTemporaryFile("w", dir=LOG, delete=False) as out:
            json.dump(history, out, indent=2)
            out.flush()
            os.fsync(out.fileno())
        os.replace(out.name, STATE)
        print("NEXT", upcoming or "COMPLETE")


if __name__ == "__main__":
    session()
