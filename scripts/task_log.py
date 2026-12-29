"""Log an offline task without a shell pipeline. Never pass secrets as arguments."""
from datetime import datetime, timezone
from pathlib import Path
import os
import re
import shlex
import subprocess
import sys
import time
import uuid

LOGS = Path(__file__).resolve().parents[1] / "logs"
LIMIT = 1024 * 1024


def now():
    return datetime.now(timezone.utc).isoformat()


def run(name, command, directory=LOGS):
    if not re.fullmatch(r"[a-zA-Z0-9._-]{1,80}", name) or not command:
        raise ValueError("invalid task name or missing command")
    directory.mkdir(exist_ok=True, parents=True)
    path = directory / f"{now().replace(':', '-')}-{name}-{uuid.uuid4().hex[:8]}.log"
    start = time.monotonic()
    status = 1
    total = 0
    with os.fdopen(os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "wb") as log:
        print(f"LOG {path}", flush=True)
        log.write(f"START {now()}\nTASK {name}\nCWD {Path.cwd()}\nCOMMAND {shlex.join(command)}\n".encode())
        log.flush()
        try:
            with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as proc:
                while chunk := proc.stdout.read1(65536):
                    log.write(chunk[:max(0, LIMIT - total)])
                    log.flush()
                    total += len(chunk)
                    sys.stdout.buffer.write(chunk)
                    sys.stdout.buffer.flush()
                status = proc.wait()
                if status < 0:
                    status = 128 - status
        except KeyboardInterrupt:
            status = 130
        except OSError as exc:
            status = 127
            log.write(str(exc).encode())
            print(exc, file=sys.stderr)
        finally:
            if total > LIMIT:
                log.write(f"\nTRUNCATED {total-LIMIT} bytes".encode())
            result = "PASS" if status == 0 else "FAIL"
            log.write(f"\nEND {now()} duration_s={time.monotonic()-start:.3f} EXIT={status} {result}\n".encode())
    return status


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit("usage: python3 scripts/task_log.py NAME COMMAND [ARGS...]")
    sys.exit(run(sys.argv[1], sys.argv[2:]))
