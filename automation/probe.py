"""Log an offline guest run via the lab console."""
from pathlib import Path
import shlex
import subprocess
import sys
import time

name, seconds = sys.argv[1:]
if not name.isalnum() or seconds not in ("8", "600", "eme", "cinema", "resume720", "kernelprep", "kobjects", "klink"):
    raise SystemExit("use RUN 8|600|eme|cinema|resume720|kernelprep|kobjects|klink")
serial = Path("logs/rmc2a-vm") / name / "serial.log"
for _ in range(240):
    if serial.exists() and b"rmc@rmc-lab" in serial.read_bytes():
        break
    time.sleep(1)
else:
    raise SystemExit("login timed out")
task = "probe" if seconds.isdigit() else seconds
script = Path(f"automation/guest/{task}.sh").read_text()
command = 'printf %b ' + shlex.quote(script.replace('\\','\\\\').replace('\n','\\n')) + ' | sh -s -- ' + seconds
sys.exit(subprocess.call([sys.executable, "scripts/rmc-vm-console.py", name, command, "--timeout", "3100"]))
