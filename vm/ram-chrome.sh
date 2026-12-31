cat > "$HOME/page.html" <<'PAGE'
<!doctype html><title>RAM-C3</title>
<style>body {background:linear-gradient(90deg,#ff4400 50%,#0066cc 50%);color:white;font:64px sans-serif}</style>
RePadOS C3
PAGE
cd "$HOME"
read start rest </proc/uptime
WAYLAND_DEBUG=client /opt/google/chrome/chrome --ozone-platform=wayland \
    --disable-gpu --disable-background-networking --disable-sync --no-first-run \
    --no-default-browser-check --user-data-dir="$HOME/profile" --kiosk \
    "file://$HOME/page.html" >chrome.log 2>&1 &
browser=$!
i=0
until grep -q 'wp_presentation_feedback.*\.presented(' chrome.log && grep -q 'set_title("RAM-C3' chrome.log; do
    kill -0 "$browser" || break
    i=$((i+1))
    [ "$i" -lt 15 ] || break
    sleep 1
done
read end rest </proc/uptime
echo START_UPTIME=$start READY_POLL=$end
grep -E 'set_title|\.attach\(|\.commit\(|\.feedback\(|\.presented\(|ERROR:' chrome.log | tail -22 | cut -c1-160
free -m
for f in /proc/[0-9]*/cmdline; do
    grep -aq -- '--type=renderer' "$f" || continue
    echo "$f"
    grep -E '^(Name|Uid|NSpid|Seccomp|NoNewPrivs|VmRSS|CapEff)' "${f%/*}/status"
done
kill "$browser"
wait "$browser" || true
grep -q 'set_title("RAM-C3' chrome.log
grep -q 'wp_presentation_feedback.*\.presented(' chrome.log
