#!/bin/sh
# From the disposable VM as rmc, including a serial-only console.
set -eu
[ "$(id -un)" = rmc ]
case ${1:-8} in 8|600) ;; *) exit 2 ;; esac
uname -m
getconf GNU_LIBC_VERSION
grep -m1 Features /proc/cpuinfo
grep -E 'MemTotal|SwapTotal|MemAvailable' /proc/meminfo
google-chrome-stable --version
if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
    export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-$(mktemp -d)}
    exec dbus-run-session -- sh "$0" "${1:-8}"
fi
export WAYLAND_DISPLAY=rmc-wayland
weston --backend=headless-backend.so --renderer=pixman --width=1280 --height=720 --socket="$WAYLAND_DISPLAY" --idle-time=0 --no-config >"$XDG_RUNTIME_DIR/weston.log" 2>&1 &
wpid=$!
trap 'kill "$wpid" 2>/dev/null || true' EXIT
for n in $(seq 1 50); do
    [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] && break
    sleep .2
done
if ! wayland-info >/dev/null; then cat "$XDG_RUNTIME_DIR/weston.log"; exit 1; fi
python3 -IB /mnt/rmc/integration.py guest || echo INTEGRATION_UNVERIFIED
pactl list short sinks || echo 'AUDIO_SINK_UNVERIFIED'
python3 -B /mnt/rmc/media/bench.py --seconds "${1:-8}"
