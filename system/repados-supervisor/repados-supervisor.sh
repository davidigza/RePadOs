#!/bin/sh

# RePadOS System Supervisor v0.1.1
# RAM-only / observation-only

export PATH=/usr/bin:/bin:/usr/sbin:/sbin

umask 077

LOGDIR=/var/log/repados
POWER=/usr/bin/repados-power
UI=/usr/bin/repados-ui
CHARGER=/lib/modules/repados-d2207-readonly.ko

POWER_PID=""
UI_PID=""
POWER_ATTEMPTS=0
UI_ATTEMPTS=0
MAX_ATTEMPTS=3

mkdir -p "$LOGDIR" || exit 1

log() {
    printf '[RePadOS] %s\n' "$*" >> "$LOGDIR/supervisor.log"
}

cleanup() {
    log "Stopping supervisor"

    if [ -n "$UI_PID" ]; then
        kill "$UI_PID" 2>/dev/null || true
    fi

    if [ -n "$POWER_PID" ]; then
        kill "$POWER_PID" 2>/dev/null || true
    fi
}

trap 'exit 0' TERM INT
trap cleanup EXIT


touch_ready() {
    for f in /sys/class/input/event*/device/name; do
        [ -r "$f" ] || continue
        if [ "$(cat "$f")" = "iPad5,3 Touchscreen" ]; then
            event="${f%/device/name}"
            event="${event##*/}"
            [ -c "/dev/input/$event" ] && return 0
        fi
    done
    return 1
}

start_power() {
    POWER_ATTEMPTS=$((POWER_ATTEMPTS + 1))

    log "Starting Power Manager: attempt $POWER_ATTEMPTS"

    (
        exec "$POWER" --dry-run --watch
    ) > /dev/null 2>&1 &

    POWER_PID=$!
}

start_ui() {
    UI_ATTEMPTS=$((UI_ATTEMPTS + 1))

    log "Starting launcher: attempt $UI_ATTEMPTS"

    (
        exec "$UI" --launcher
    ) > /dev/null 2>&1 &

    UI_PID=$!
}

log "RePadOS System Supervisor v0.1.1"
log "RAM-only observation mode"
log "Charging writes disabled"

if [ -r "$CHARGER" ]; then
    if [ ! -d /sys/module/j81_d2207_charger ]; then
        if insmod "$CHARGER" > "$LOGDIR/d2207.log" 2>&1; then
            log "Read-only D2207 module loaded"
        else
            log "D2207 module load failed"
        fi
    fi
else
    log "D2207 module unavailable"
fi

if [ -x "$POWER" ]; then
    start_power
else
    log "Power Manager unavailable"
    POWER_ATTEMPTS=$MAX_ATTEMPTS
fi

WAIT=0

while [ "$WAIT" -lt 15 ]; do
    if [ -c /dev/fb0 ] && touch_ready; then
        break
    fi

    sleep 1
    WAIT=$((WAIT + 1))
done

if [ -c /dev/fb0 ] && \
   touch_ready && \
   [ -x "$UI" ]; then

    start_ui
else
    log "Display, touchscreen or launcher unavailable"
    log "USB recovery remains independent"
    UI_ATTEMPTS=$MAX_ATTEMPTS
fi

while true; do

    if [ -n "$POWER_PID" ]; then
        if ! kill -0 "$POWER_PID" 2>/dev/null; then
            wait "$POWER_PID" 2>/dev/null
            POWER_PID=""
            log "Power Manager stopped"
        fi
    fi

    if [ -z "$POWER_PID" ] && \
       [ "$POWER_ATTEMPTS" -lt "$MAX_ATTEMPTS" ]; then
        start_power
    fi

    if [ -n "$UI_PID" ]; then
        if ! kill -0 "$UI_PID" 2>/dev/null; then
            wait "$UI_PID" 2>/dev/null
            UI_PID=""
            log "Launcher stopped"
        fi
    fi

    if [ -z "$UI_PID" ] && \
       [ "$UI_ATTEMPTS" -lt "$MAX_ATTEMPTS" ]; then

        if [ -c /dev/fb0 ] && touch_ready; then
            start_ui
        fi
    fi

    if [ -z "$POWER_PID" ] && \
       [ -z "$UI_PID" ] && \
       [ "$POWER_ATTEMPTS" -ge "$MAX_ATTEMPTS" ] && \
       [ "$UI_ATTEMPTS" -ge "$MAX_ATTEMPTS" ]; then

        log "Restart budget exhausted"
        log "Leaving USB recovery available"
        exit 1
    fi

    sleep 5
done
