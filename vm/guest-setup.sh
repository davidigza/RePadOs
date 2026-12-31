# Single command for scripts/rmc-vm-console.py on a fresh provisioning overlay.
set -e
[ "$(id -un)" = rmc ]
[ "$(dpkg --print-architecture)" = arm64 ]
[ "$(hostname)" = rmc-lab ]
sudo mkdir -p /mnt/rmc
sudo mount -o ro,nosuid,nodev,noexec /dev/sr0 /mnt/rmc
nic=$(ls /sys/class/net | grep -v '^lo$')
sudo ip link set "$nic" up
sudo ip address replace 10.0.2.15/24 dev "$nic"
sudo ip route replace default via 10.0.2.2
echo 'nameserver 10.0.2.3' | sudo tee /etc/resolv.conf
printf '%s\n' 'deb https://deb.debian.org/debian trixie main' 'deb https://deb.debian.org/debian trixie-updates main' 'deb https://deb.debian.org/debian-security trixie-security main' | sudo tee /etc/apt/sources.list
getent ahostsv4 deb.debian.org | head -1
ls /mnt/rmc
