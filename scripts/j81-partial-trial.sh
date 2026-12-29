#!/bin/sh
# Manual J81 test. Run from the RAM directory containing the verified ./ui.
set -eu
pid=5855
ref=e3c841b427b55f941b1898b28d7f3d7f6eb05cb07da33855ccbd98dab0fde86d
ui=18e144699af4810de67a2948b766b1065d0109221b509dab5faefb6a9e22da84
same() {
    awk '$22==1583 && $1==5855 {ok=1} END{exit !ok}' "/proc/$pid/stat" &&
    [ "$(readlink "/proc/$pid/exe")" = /usr/sbin/msm-fb-refresher ]
}
stopped() { grep -q '^State:[[:space:]]*T' "/proc/$pid/status"; }
resume() {
    if same && stopped; then kill -CONT "$pid"; fi
}
sample() {
    cat /proc/uptime "/proc/$pid/schedstat"
    head -n 1 /proc/stat
    cat /sys/class/power_supply/bq27545-battery/power_avg || :
}
check() {
    same || exit 1
    stopped && exit 1
    [ "$(cat /sys/class/graphics/fb0/name)" = simpledrmdrmfb ] || exit 1
    [ "$(stat -f -c %T .)" = tmpfs ] || exit 1
    printf '%s  %s\n' "$ref" "/proc/$pid/exe" "$ui" ./ui | sha256sum -c - || exit 1
}
check
case ${1:-} in
    '') echo 'Read-only preflight passed'; exit 0 ;;
    --approved-partial) ;;
    *) exit 2 ;;
esac
# Cross a minute boundary so the second image is observably different.
echo 'Waiting for second 42 (up to one minute)'
tries=0
while [ "$(date +%S)" != 42 ]; do
    tries=$((tries+1))
    [ "$tries" -le 65 ] || exit 1
    sleep 1
done
check
echo 'Baseline'
sample
sleep 6
sample
check
./ui --fb &
app=$!
cleanup() {
    resume
    kill -TERM "$app" 2>/dev/null || :
    wait "$app" 2>/dev/null || :
}
trap 'cleanup' EXIT
trap 'exit 1' HUP INT TERM
sleep 3
kill -0 "$app"
case "$(date +%S)" in 5[0-4]) ;; *) exit 1;; esac
check
(
    trap - EXIT
    trap '' HUP INT TERM
    sleep 25
    if stopped; then resume; fi
) </dev/null >/dev/null 2>&1 &
guard=$!
kill -0 "$guard"
same || exit 1
kill -STOP "$pid"
sleep 1
stopped || exit 1
echo 'Paused'
sample
sleep 14
sample
stopped || exit 1
kill -0 "$app"
echo 'Check whether the new minute is visible NOW'
sleep 4
stopped || exit 1
resume
sleep 1
same || exit 1
if stopped; then echo 'Resume failed'; exit 1; fi
echo 'Resumed'
sample
cleanup
trap - EXIT HUP INT TERM
wait "$guard"
