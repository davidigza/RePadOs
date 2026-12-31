set -e
uname -m
dpkg --print-architecture
cat /etc/debian_version
getconf GNU_LIBC_VERSION
grep -m1 Features /proc/cpuinfo
grep -E 'MemTotal|SwapTotal|MemAvailable' /proc/meminfo
nproc
id
hostname
cat /proc/swaps
ls /sys/class/net
sudo -n true
