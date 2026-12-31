echo GRAPHICS_SESSION_PREPARATION

umask 022

mkdir -p /etc/alternatives
ln -sf /usr/bin/mawk /etc/alternatives/awk

echo AWK_TEST
printf '1\n' | awk '{print $1}'

echo MACHINE_ID_SETUP

if [ ! -s /etc/machine-id ]; then
    dbus-uuidgen > /etc/machine-id
fi

chmod 0444 /etc/machine-id

grep -Eq '^[0-9a-f]{32}$' /etc/machine-id

echo MACHINE_ID_PASS

echo DBUS_CONFIGURATION

test -r /usr/share/dbus-1/session.conf

mkdir -p /etc/dbus-1/session.d

echo WESTON_BACKEND_INVENTORY

find /usr/lib/aarch64-linux-gnu/libweston-14 \
    -maxdepth 1 -type f -print

echo MEMORY_BEFORE_WESTON

free -m

OOM_BEFORE=$(oom_count)

cat > /home/media/graphics-test.sh <<'SESSION'
#!/bin/sh
set -eu

export HOME=/home/media
export USER=media
export LOGNAME=media
export XDG_RUNTIME_DIR=/run/user/1000
export WAYLAND_DISPLAY=repados-wayland

test "$(id -u)" = 1000
test -n "$DBUS_SESSION_BUS_ADDRESS"

echo DBUS_SESSION_PASS

weston \
    --backend=headless \
    --renderer=pixman \
    --shell=kiosk-shell.so \
    --width=1024 \
    --height=768 \
    --socket="$WAYLAND_DISPLAY" \
    --idle-time=0 \
    --no-config \
    --log="$HOME/weston.log" \
    > "$HOME/weston-stdout.log" 2>&1 &

WESTON_PID=$!

cleanup() {
    kill "$WESTON_PID" 2>/dev/null || true
    wait "$WESTON_PID" 2>/dev/null || true

    echo WESTON_LOG
    cat "$HOME/weston.log" 2>/dev/null || true

    echo WESTON_STDOUT
    cat "$HOME/weston-stdout.log" 2>/dev/null || true
}

trap cleanup EXIT
trap 'exit 1' HUP INT TERM

i=0

while [ ! -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]; do
    kill -0 "$WESTON_PID"

    i=$((i + 1))

    if [ "$i" -ge 20 ]; then
        echo WESTON_SOCKET_TIMEOUT
        exit 1
    fi

    sleep 1
done

echo WESTON_SOCKET_READY

timeout 15 wayland-info > "$HOME/wayland-info.log"

echo WAYLAND_PROTOCOLS
cat "$HOME/wayland-info.log"

grep -q wl_compositor "$HOME/wayland-info.log"
grep -q wl_shm "$HOME/wayland-info.log"
grep -q xdg_wm_base "$HOME/wayland-info.log"
grep -q wl_output "$HOME/wayland-info.log"

grep -E 'width: 1024 px, height: 768 px|1024x768' "$HOME/wayland-info.log"
grep -E '^(Uid|VmRSS):' /proc/$WESTON_PID/status
grep '^Pss:' /proc/$WESTON_PID/smaps_rollup
echo WAYLAND_PROTOCOLS_PASS

echo WESTON_STABILITY_TEST

sleep 15

kill -0 "$WESTON_PID"

timeout 15 wayland-info > /dev/null

echo MEMORY_WITH_WESTON

free -m

echo WESTON_RAM_SESSION_PASS
SESSION

chmod 0700 /home/media/graphics-test.sh
chown 1000:1000 /home/media/graphics-test.sh

setpriv \
    --reuid=1000 \
    --regid=1000 \
    --clear-groups \
    env \
    HOME=/home/media \
    USER=media \
    LOGNAME=media \
    XDG_RUNTIME_DIR=/run/user/1000 \
    timeout 90 \
    dbus-run-session -- \
    /bin/sh /home/media/graphics-test.sh

OOM_AFTER=$(oom_count)

echo "OOM_KILLS_DELTA=$((OOM_AFTER - OOM_BEFORE))"

test "$OOM_AFTER" -eq "$OOM_BEFORE"

echo MEMORY_AFTER_WESTON

free -m

echo WESTON_WAYLAND_RAM_PASS
