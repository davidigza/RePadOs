set -eu
[ "$(id -un)" = rmc ]
[ "$(ls /sys/class/net)" = lo ]
cd ~/kram
export ARCH=arm64 KBUILD_BUILD_TIMESTAMP='1970-01-01 00:00:00 UTC' KBUILD_BUILD_USER=rmc KBUILD_BUILD_HOST=lab
if grep -E '^CONFIG_(APPLE_ASP|NVME_APPLE|BLK_DEV_NVME|SCSI|PCI|MMC|SWAP|USB_STORAGE|MTD|PSTORE|EFI|DEVMEM|I2C_CHARDEV|KEXEC|NVMEM_SYSFS)=' .config; then exit 1; fi
grep -Fx 'CONFIG_INITRAMFS_SOURCE=""' .config
make -j3 Image modules >link.log 2>&1 || { tail -16 link.log; exit 1; }
sha256sum .config arch/arm64/boot/Image
find sound drivers -name '*.ko' | grep -E 'apple_z2|apple-sio|s8000-mca|max98721|audio-graph-card2' | sort | xargs -r sha256sum
