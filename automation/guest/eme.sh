set -eu
[ "$(id -un)" = rmc ]
[ "$(hostname)" = rmc-lab ]
grep -m1 Features /proc/cpuinfo
google-chrome-stable --version
export WAYLAND_DISPLAY=eme
weston --backend=headless-backend.so --renderer=pixman --width=1280 --height=720 --socket=eme --idle-time=0 --no-config >/tmp/weston.log 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for n in $(seq 1 50); do
    [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] && break
    sleep .2
done
wayland-info >/dev/null
python3 -IB /mnt/rmc/authorized.py
