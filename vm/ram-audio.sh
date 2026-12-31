sleep 3
pactl list short sink-inputs >streams
cat streams
pactl list sink-inputs | grep -E 'Latency|Corked|Sample Specification' || true
timeout 4 pw-top -b -n 2 | tail -10
kill "$rec"
wait "$rec" || true
cat record.log
wc -c signal.raw
test -s streams
od -An -v -td2 signal.raw | awk '{for(i=1;i<=NF;i++)if($i!=0)n++} END{print "NONZERO",n+0;exit !(n>100)}'
