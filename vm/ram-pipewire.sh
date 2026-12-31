cd "$HOME"
export PULSE_SERVER=unix:$XDG_RUNTIME_DIR/pulse/native
pipewire >pw.log 2>&1 &
pw=$!
sleep 1
pipewire-pulse >pulse.log 2>&1 &
pulse=$!
audio_cleanup(){
    kill "$pulse" "$pw" 2>/dev/null || true
    tail -n 6 pw.log pulse.log wp.log 2>/dev/null || true
    cleanup
}
trap audio_cleanup EXIT
sleep 1
wireplumber >wp.log 2>&1 &
sleep 1
pactl load-module module-null-sink sink_name=ram rate=48000 channels=2
pactl set-default-sink ram
pactl list short sinks
parec --device=ram.monitor --format=s16le --rate=48000 --channels=1 >signal.raw 2>record.log &
rec=$!
