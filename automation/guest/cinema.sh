set -eu
[ "$(id -un)" = rmc ]
[ "$(hostname)" = rmc-lab ]
[ "$(ls /sys/class/net)" = lo ]
sudo mount -o ro,nosuid,nodev,noexec /dev/sr0 /mnt/rmc
cd /mnt/rmc
sha256sum -c sha256sums
cp cinema ~/cinema
chmod 700 ~/cinema
sudo systemctl stop getty@tty1.service
sudo systemd-run --unit=cinema-weston -p User=rmc -p PAMName=login -p TTYPath=/dev/tty1 -p StandardInput=tty-fail -p Environment=XDG_RUNTIME_DIR=/run/user/1000 /usr/bin/weston --backend=drm-backend.so --renderer=pixman --socket=cinema --idle-time=0 --no-config --log=/home/rmc/weston.log
export WAYLAND_DISPLAY=cinema
for n in $(seq 1 50); do
    [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] && break
    sleep .2
done
python3 -IB /mnt/rmc/probe.py guest
nohup ~/cinema </dev/null >~/app.log 2>&1 &
echo $! >~/app.pid
