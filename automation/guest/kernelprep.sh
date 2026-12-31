set -eu
[ "$(hostname)" = rmc-lab ]
[ "$(id -un)" = rmc ]
[ "$(dpkg --print-architecture)" = arm64 ]
sudo umount /mnt/rmc
sudo apt-get -o APT::Update::Error-Mode=any update >/tmp/apt-update.log 2>&1 || { tail /tmp/apt-update.log; exit 1; }
sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends build-essential bc flex bison libelf-dev libssl-dev python3 pkg-config curl xz-utils cpio kmod zstd device-tree-compiler > /tmp/tools.log 2>&1 || { tail /tmp/tools.log; exit 1; }
dpkg-query -W gcc make flex bison libelf-dev libssl-dev
rev=16d52905a4358a96e1f07d8fab2729418379ee55
curl -fsSL --retry 2 --max-time 240 "https://codeload.github.com/OrchardLinux/linux/tar.gz/$rev" -o "linux-$rev.tar.gz"
printf "%s  %s\n" 301f4f905d1222aee448449aef2efc55828d4fcd903b76781cf1febc59e87568 "linux-$rev.tar.gz" | sha256sum -c -
tar xzf "linux-$rev.tar.gz" --no-same-owner --no-same-permissions
cd "linux-$rev"
sha256sum arch/arm64/boot/dts/apple/t7001-j81.dts arch/arm64/boot/dts/apple/t7001-air2.dtsi
