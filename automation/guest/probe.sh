#!/bin/sh
# Serial session in new offline lab overlay, rmc user only.
set -eu
[ "$(hostname)" = rmc-lab ] && [ "$(id -un)" = rmc ] || exit 1
[ "$(ls /sys/class/net)" = lo ]
grep -m1 Features /proc/cpuinfo
if ! mountpoint -q /mnt/rmc; then sudo mount -o ro,nosuid,nodev,noexec /dev/sr0 /mnt/rmc; fi
cd /mnt/rmc
sha256sum -c sha256sums
sh run.sh "${1:-8}" &
pid=$!
while kill -0 "$pid" 2>/dev/null; do
    for p in $(pgrep -u rmc -x chrome || :); do
        if grep -qa -- '--type=renderer' "/proc/$p/cmdline" 2>/dev/null; then
            echo "RENDERER $p"
            grep -E '^(NoNewPrivs|Seccomp|Seccomp_filters):' "/proc/$p/status" || :
            break 2
        fi
    done
    sleep 1
done
wait "$pid"
