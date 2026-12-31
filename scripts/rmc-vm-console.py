"""Execute one reviewed command over the guest-only lab serial connection."""
import argparse
import os
from pathlib import Path
import re
import secrets
import sys
import time

parser = argparse.ArgumentParser()
parser.add_argument('run')
parser.add_argument('command', help='Printable shell command or @probe / @setup / @off')
parser.add_argument('--timeout', type=int, default=900)
args = parser.parse_args()
shutdown = args.command == '@off'
if args.command in ('@probe','@setup'):
    recipe = Path(__file__).resolve().parents[1] / 'vm' / ('guest-' + args.command[1:] + '.sh')
    args.command = '; '.join(x for x in recipe.read_text().splitlines() if x and not x.startswith('#'))
elif args.command == '@off':
    args.command = 'sudo systemctl --no-block poweroff'
if not args.run.isalnum() or not args.command.isprintable() or len(args.command) > 1600:
    parser.error('Invalid run or command')
directory = Path(__file__).resolve().parents[1] / 'logs/rmc2a-vm' / args.run
token = secrets.token_hex(8)
if not (directory / 'input').is_fifo():
    sys.exit('Console unavailable')
with (directory / 'serial.log').open('rb') as serial:
    serial.seek(0, 2)
    command = f" ( {args.command} ); printf '\\nRMC%s=%d\\n' {token} $?\n"
    with os.fdopen(os.open(directory / 'input', os.O_WRONLY | os.O_NONBLOCK), 'wb') as pipe:
        pipe.write(command.encode())
    deadline = time.monotonic() + args.timeout
    tail = b''
    while time.monotonic() < deadline:
        data = serial.read(65536)
        if not data:
            if shutdown and (directory / 'offline').is_file():
                if b'reboot: Power down' not in tail:
                    sys.exit('No clean shutdown marker on guest serial')
                print('Guest powered down and QEMU exited cleanly.')
                sys.exit(0)
            time.sleep(.2)
            continue
        sys.stdout.buffer.write(data)
        sys.stdout.flush()
        tail += data
        code = re.search(rb'RMC' + token.encode() + rb'=(\d+)\r?\n', tail)
        if code and (not shutdown or int(code[1])):
            sys.exit(int(code[1]))
        tail = tail[-4096:]
sys.exit('Serial timeout. Inspect serial.log before retrying.')
