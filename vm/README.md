# RMC.2A local Debian ARM64 lab

Use only in this repository on the audited Mac. The installer targets /dev/vda
inside a new QEMU VM. Never put this preseed in a physical installer. No host
storage passthrough, SSH keys, port forwards, host directories or iPad required.
The rmc test user has local serial autologin and passwordless guest sudo. Keep
the lab private, never use personal logins and never redistribute the payload.

The signed source is Debian 13.8.0 ARM64 netinst. Place the original ISO,
SHA512SUMS and SHA512SUMS.sign from
https://cdimage.debian.org/debian-cd/current/arm64/iso-cd/ in logs/rmc2a-vm/.
If current has moved use Debian's archive for the same release. Save
https://www.debian.org/CD/key-DA87E80D6294BE9B.txt as cd-key.asc there.
The verifier pins the fingerprint published at https://www.debian.org/CD/verify
and the exact ISO digest. It reuses the audited OpenPGP.js 6.3.0 install in
logs/rmc1b/verify. The lab pins QEMU, qemu-img and firmware. Boot expects the
local build/rmc2a-payload-v2.iso as a read-only data disc.

Run commands from the project root, choosing unused alphanumeric run names.
Keep the boot command open until shutdown. Use a second terminal for commands.
The installer uses HVF for speed. CPU compatibility tests must use TCG.

```sh
python3 scripts/task_log.py rmc2a-create python3 scripts/rmc-vm.py install clean --cpu hvf
python3 scripts/task_log.py rmc2a-hvf python3 scripts/rmc-vm.py boot packages --base clean --cpu hvf --provision
# Wait for the rmc shell prompt in logs/rmc2a-vm/packages/serial.log.
python3 scripts/task_log.py rmc2a-check python3 scripts/rmc-vm-console.py packages @probe
python3 scripts/task_log.py rmc2a-setup python3 scripts/rmc-vm-console.py packages @setup
python3 scripts/task_log.py rmc2b-install python3 scripts/rmc-vm-console.py packages 'sudo sh /mnt/rmc/install.sh'
python3 scripts/task_log.py rmc2a-stop python3 scripts/rmc-vm-console.py packages @off
# Wait for boot command to exit, then boot an offline child.
python3 scripts/task_log.py rmc2b-tcg python3 scripts/rmc-vm.py boot conservative --base packages --cpu tcg
python3 scripts/task_log.py rmc2b-check python3 scripts/rmc-vm-console.py conservative @probe
```

Only --provision enables QEMU user-mode networking. There are no inbound
forwards. NAT permits outbound LAN access so only run reviewed package setup
in that phase. Afterward use offline overlays. Mount the data disc on each
fresh boot with sudo mount -o ro,nosuid,nodev,noexec /dev/sr0 /mnt/rmc.
Virtual HDA output is discarded. This cannot verify audible quality.
An offline marker means only that QEMU exited cleanly. Confirm the guest
probe before relying on any result. Recovery is a new overlay on the last
known-good powered-off parent. Never alter parent images while children exist.
