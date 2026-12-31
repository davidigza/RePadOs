set -eu
[ "$(id -un)" = rmc ]
[ "$(ls /sys/class/net)" = lo ]
cd ~/linux-16d52905a4358a96e1f07d8fab2729418379ee55
export ARCH=arm64 KBUILD_BUILD_TIMESTAMP='1970-01-01 00:00:00 UTC' KBUILD_BUILD_USER=rmc KBUILD_BUILD_HOST=lab
out=$HOME/kram
make -s O="$out" orchard_apple4k_defconfig
scripts/config --file "$out/.config" -d APPLE_ASP -d BLK_DEV_NVME -d NVME_APPLE -d SCSI -d PCI -d MMC -d SWAP -d USB_STORAGE -d MTD -d PSTORE -d EFI -d DEVMEM -d I2C_CHARDEV -d KEXEC -d NVMEM_SYSFS -e USER_NS -e SECCOMP -e SECCOMP_FILTER
make -s O="$out" olddefconfig
cd "$out"
if grep -E '^CONFIG_(APPLE_ASP|NVME_APPLE|BLK_DEV_NVME|SCSI|PCI|MMC|SWAP|USB_STORAGE|MTD|PSTORE|EFI|DEVMEM|I2C_CHARDEV|KEXEC|NVMEM_SYSFS)=' .config; then exit 1; fi
for opt in ARM64_4K_PAGES USER_NS SECCOMP_FILTER DRM_APPLE_ADBE DRM_SIMPLEDRM SND_SOC_APPLE_S8000_MCA SND_SOC_MAX98721 SND_AUDIO_GRAPH_CARD2 APPLE_SIO APPLE_SIO_DMA TOUCHSCREEN_APPLE_Z2; do
    grep -E "^CONFIG_$opt=[ym]" .config
done
objs="sound/soc/apple/s8000-mca.o sound/soc/codecs/max98721.o sound/soc/generic/audio-graph-card2.o drivers/dma/apple-sio-dma.o drivers/soc/apple/apple-sio-core.o drivers/input/touchscreen/apple_z2.o drivers/gpu/drm/adbe/adbe_drv.o"
make -s -j3 $objs >build.log 2>&1 || { tail -20 build.log; exit 1; }
for obj in $objs; do readelf -h "$obj" | grep -q AArch64; done
sha256sum .config $objs
