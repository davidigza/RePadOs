cd "$HOME"
mkfifo debug
awk -W interactive '/set_title\("(VIDEO|DONE|FAILED)/ {print;fflush()}
     /wp_presentation_feedback.*\.presented\(/ {n++; if(n%90==0){print "PRESENTED",n;fflush()}}
     END {print "FINAL_PRESENTED",n}' <debug >feedback &
collector=$!
grep '^cpu ' /proc/stat
WAYLAND_DEBUG=client /opt/google/chrome/chrome --ozone-platform=wayland \
    --disable-gpu --disable-background-networking --disable-sync --no-first-run \
    --no-default-browser-check --user-data-dir="$HOME/profile" --kiosk \
    --autoplay-policy=no-user-gesture-required "file://$HOME/page.html" >debug 2>&1 &
browser=$!
sleep 2
pactl list short sink-inputs >streams
cat streams
timeout 4 pw-top -b -n 2 | tail -9
sleep 4
tail -4 feedback
wc -c signal.raw
kill "$rec"
wait "$rec" || true
od -An -v -td2 signal.raw | awk '{for(i=1;i<=NF;i++)if($i!=0)n++} END{print "NONZERO",n+0;exit !(n>100)}'
test -s streams
while ! grep -q 'set_title("DONE ' feedback; do
    kill -0 "$browser"
    tail -2 feedback
    grep -E '^(MemAvailable|Shmem):' /proc/meminfo
    grep '^cpu ' /proc/stat
    sleep 3
done
grep '^cpu ' /proc/stat
kill "$browser"
wait "$browser" || true
wait "$collector"
tail -5 feedback
grep 'set_title("DONE ' feedback
