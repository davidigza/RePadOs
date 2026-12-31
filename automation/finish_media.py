"""Close a completed disposable media run and validate the ten-minute record."""
from pathlib import Path
import subprocess as sp
import sys
import time

model=sys.argv[1]
if model not in ('hvf','tcg'):
    raise SystemExit('choose hvf or tcg')
log,=Path('logs').glob(f'*-alpha1-720-{model}-*.log')
deadline=time.monotonic()+1450
while not log.read_bytes().rstrip().endswith(b'EXIT=0 PASS'):
    if time.monotonic()>deadline or b'\nEND ' in log.read_bytes():
        raise SystemExit('incomplete run, inspect '+str(log))
    time.sleep(10)
sp.run([sys.executable,'research/multimedia/clip_report.py',model,'720',log],check=True)
sp.run([sys.executable,'scripts/rmc-vm-console.py','resume'+model,'@off','--timeout','120'],check=True)
