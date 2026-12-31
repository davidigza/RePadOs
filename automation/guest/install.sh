#!/bin/sh
# Run only on a fresh RePadOS Debian lab guest.
set -eu
[ "$(id -u)" = 0 ]
[ "$(dpkg --print-architecture)" = arm64 ]
[ "$(cut -d. -f1 /etc/debian_version)" = 13 ]
[ "$(hostname)" = rmc-lab ]
id rmc
cd /mnt/rmc
[ "$(findmnt -n -o FSTYPE --target .)" = iso9660 ]
sha256sum -c sha256sums
echo '532edb79c34742f2c1a474581ac519c0bcb9fa0a9428e69aa581334e52646d5b  stable.deb' | sha256sum -c -
export DEBIAN_FRONTEND=noninteractive
apt-get -o APT::Update::Error-Mode=any update
set -- ./stable.deb weston wayland-utils libgl1-mesa-dri pipewire-audio dbus-user-session python3 pulseaudio-utils procps
apt-get -s --no-remove --no-install-recommends install "$@"
apt-get -y --no-remove --no-install-recommends install "$@"
dpkg-query -W google-chrome-stable libc6 weston pipewire
