"""From repository root, run an offline session in the existing C1 lab."""
import base64
import gzip
import hashlib
from pathlib import Path
import re
import subprocess
import sys

import phase39d_memory_audit as audit

guard = ('set -eu; export PATH=/usr/sbin:/sbin:/usr/bin:/bin; '
         'test "$(id -un)" = rmc; test "$(hostname)" = rmc-lab; '
         'test "$(uname -r)" = 6.12.117+deb13-arm64; '
         'test "$(ls /sys/class/net)" = lo; test "$(wc -l </proc/swaps)" = 1; ')
pins = ('echo "113c6319bb9f9702330402e12a8a7638090c74be7868046e14b19d4cd17487a2  rmc3b7dc1-w082ynav/test.sh" | sha256sum -c -; '
        'echo "0a105cae1e3773b97d6ddb6ee5d76846beb6cfd85154651fee6402e9a1b6e6ea  rmc-rootfs-optimized.1oW7La/userspace.squashfs" | sha256sum -c -; '
        'echo "1df613de49fae62979088bb4978536a3c7a4fb46e04a4b50235cd9fd8a8a4804  rmc-rootfs.SJ51KC/userspace.squashfs" | sha256sum -c -')

import argparse

parser = argparse.ArgumentParser()
parser.add_argument('stage', choices=['C2','C3','C4','480','720'])
parser.add_argument('--seconds',type=int,choices=[12,1800],default=12)
args = parser.parse_args()
video = args.stage.isdigit()
audio = video or args.stage == 'C4'
vm = 'rammedia2'
duration = args.seconds if video else 0
media = 'media/' + (args.stage if video else '720') + '.mp4'
digest = ('ce0038d650ac501071cdcb30fab4a376b40a11fc6bfa13750d9eb6220037f923'
          if args.stage == '480' else
          '82ecccf014cd4cc29f58355df4d438763011ed6d10d41617e592c6d79cf9d6c7')

def prepare():
    session = Path('vm/ram-weston.sh').read_text()
    chrome = Path('vm/ram-chrome.sh').read_text()
    extra = ''
    mount = ''
    if args.stage == 'C3':
        extra = chrome
    if audio:
        mount = ("sed -i '/^pivot_root /i mkdir -p mnt; mount -o ro,nosuid,nodev,noexec /dev/sr0 mnt; "
                 f"echo {digest}  mnt/{media} | sha256sum -c -' test.sh; ")
        session = session.replace('sleep 15', 'sleep 1').replace('timeout 90 ', f'timeout {duration+90} ')
        extra = Path('vm/ram-pipewire.sh').read_text()
        if video:
            session = session.replace('--no-config','--config="$HOME/weston.ini"').replace(
                'weston '+chr(92), "printf '[core]\\nrepaint-window=16\\n' >$HOME/weston.ini\nweston "+chr(92))
            html = Path('vm/ram-video.html').read_text().replace('HEIGHT',args.stage).replace('SECONDS',str(duration))
            extra += "cat >page.html <<'PAGE'\n" + html + "PAGE\n" + Path('vm/ram-video.sh').read_text()
        else:
            extra += (chrome.replace('--kiosk', '--kiosk --autoplay-policy=no-user-gesture-required')
                      .replace('RePadOS C3', f'<audio autoplay src="file:///mnt/{media}"></audio>')
                      .replace('kill "$browser"', Path('vm/ram-audio.sh').read_text() + '\nkill "$browser"'))
    return session.replace('echo WESTON_RAM_SESSION_PASS', 'echo WESTON_RAM_SESSION_PASS\n'+extra).encode(), mount

def guest(cmd, timeout=30):
    proc = subprocess.run([sys.executable, 'scripts/rmc-vm-console.py', vm,
                           guard + cmd, '--timeout', str(timeout)], stdout=subprocess.PIPE)
    out = proc.stdout.decode(errors='replace').partition('\n')[2].replace('\r','')
    print(out, flush=True)
    if proc.returncode:
        raise SystemExit(f'guest exit {proc.returncode}: {cmd[:70]}')
    return out

def run():
    guest(pins)
    out = guest('echo WORK=$(mktemp -d /home/rmc/ram-session.XXXXXXXX)')
    work = re.search(r'WORK=(/home/rmc/ram-session\.[a-zA-Z0-9]{8})', out)[1]
    data, mount = prepare()
    encoded = base64.b64encode(gzip.compress(data)).decode()
    for i in range(0,len(encoded),1100):
        guest(f'printf %s {encoded[i:i+1100]} >>{work}/part')
    guest(f'cd {work}; base64 -d part | gzip -dc >tail.sh; '
          f'echo "{hashlib.sha256(data).hexdigest()}  tail.sh" | sha256sum -c -; '
          'src=$HOME/rmc3b7dc1-w082ynav/test.sh; '
          'test "$(grep -cx "echo GRAPHICS_RUNTIME_INVENTORY" "$src")" = 1; '
          "sed '/^echo GRAPHICS_RUNTIME_INVENTORY$/,$d' \"$src\" >test.sh; "
          + mount +
          'cat tail.sh >>test.sh; sh -n test.sh; sha256sum test.sh')
    result = guest(f'cd {work}; '
          "mem(){ awk '/^MemAvailable:/{print $2}' /proc/meminfo; }; "
          "oom(){ awk '/^oom_kill /{print $2}' /proc/vmstat; }; "
          'processes(){ pgrep -x "weston|chrome|pipewire|pipewire-pulse|wireplumber|dbus-daemon" || test $? = 1; }; '
          'processes >baseline; before=$(mem); kills=$(oom); rc=0; '
          f'sudo -n timeout -k 5 {duration+130} unshare --mount --pid --fork --kill-child --propagation private sh test.sh || rc=$?; '
          'sleep 2; after=$(mem); delta=$(($(oom)-kills)); '
          'echo EXIT=$rc AVAILABLE_KB=$before,$after OOM_DELTA=$delta; '
          'test "$rc" = 0 || exit "$rc"; test "$delta" = 0; '
          'test "$after" -ge "$((before-65536))"; '
          'processes >remaining; diff baseline remaining; echo CLEANUP_PASS', duration+150)

    if video:
        rows = re.findall(r'set_title\("DONE ([0-9. ]+) - Google Chrome', result)
        feedback = re.search(r'FINAL_PRESENTED (\d+)',result)
        if not rows or not feedback:
            raise SystemExit('Missing playback or presentation evidence')
        height,pos,elapsed,frames,total,lost,decoded,aac,waits,delay,gap = map(float,rows[-1].split())
        cpu = [list(map(int, row.split())) for row in re.findall(r'^cpu +([0-9 ]+)',result,re.M)]
        delta = [y-x for x,y in zip(cpu[0][:8],cpu[-1][:8])]
        busy = 100*(1-(delta[3]+delta[4])/sum(delta))
        if (height != int(args.stage) or pos < duration or frames < 1 or decoded < 1
                or aac < 1 or total < 1 or int(feedback[1]) < frames * .9):
            raise SystemExit('Insufficient AV evidence')
        print(f'EXECUTION_OK cpu_busy_pct={busy:.2f} dropped_pct={100*lost/total:.3f}')
        if lost*100 > total*(1 if height==480 else 2) or delay>1000 or gap>1000:
            raise SystemExit('PERFORMANCE_GATE_FAILED')
        print('FRAME_GATE_OK')

audit.verify()
try:
    try:
        run()
    finally:
        guest(pins)
finally:
    audit.verify()
print('RAM_SESSION_PASS')
