"""Exercise the actual watch loop only against the archived host fixture."""
import json
from pathlib import Path
import selectors
import subprocess

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "tests/fixtures/phase33"
POWER = ROOT / "build/alpha-target/debug/repados-power"


def snapshot():
    return {p: (p.stat().st_mtime_ns, p.read_bytes()) for p in FIXTURE.rglob("*") if p.is_file()}


def main():
    before = snapshot()
    with selectors.DefaultSelector() as selector, subprocess.Popen(
            [POWER, "--dry-run", "--mock", FIXTURE, "--watch"], env={},
            stdout=subprocess.PIPE, bufsize=0) as child:
        try:
            selector.register(child.stdout, selectors.EVENT_READ)
            for state in ("Revalidating", "Observing", "Observing"):
                if not selector.select(5):
                    raise TimeoutError("no watch sample")
                record = json.loads(child.stdout.readline(2048))
                if (record["state"] != state or record["authorized_ua"] is not None
                        or record["dry_run"] is not True or record["battery_ua"] != -576000):
                    raise ValueError(record)
                print(record)
        finally:
            child.kill()
            child.wait(timeout=3)
    if snapshot() != before:
        raise ValueError("fixture changed")


if __name__ == "__main__":
    main()
