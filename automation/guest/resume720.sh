set -eu
[ "$(hostname)" = rmc-lab ]
[ "$(id -un)" = rmc ]
[ "$(ls /sys/class/net)" = lo ]
grep -m1 Features /proc/cpuinfo
sudo mount -o ro,nosuid,nodev,noexec /dev/sr0 /mnt/rmc
cd /mnt/rmc
sha256sum -c sha256sums
dir=$(mktemp -d)
cp media/fixtures.py media/profile_cleanup.py "$dir/"
sed 's/\[480,720\]/[720]/' media/measure.js > "$dir/measure.js"
sed "s/\[480,720\]/[720]/g;s/'clip','clip'/'clip'/" media/bench.py > "$dir/bench.py"
sed "s|/mnt/rmc/media/bench.py|$dir/bench.py --media /mnt/rmc/media|" run.sh > "$dir/run.sh"
echo RMC_RESUME_720_ONLY
sh "$dir/run.sh" 600
