#!/bin/bash

set -euo pipefail

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"
PUB="$REPO/artifacts/live/gcroot-repados-touch"

PRIVATE="$REPO/artifacts/live/private/repados-touch-ramonly-20261227-190443"

echo "===== FASE 29D: FINAL SAFETY AUDIT ====="

echo "===== INTEGRIDAD DEL PAYLOAD ====="

python3 - "$PRIVATE" "$PUB" <<'PY'
import hashlib
import pathlib
import json
import sys

p = pathlib.Path(sys.argv[1])
pub = pathlib.Path(sys.argv[2])

m = json.loads(
    (p / "REPADOS_MANIFEST.json").read_text()
)

blob = (p / "m1n1-linux.bin").read_bytes()
digest = hashlib.sha256(blob).hexdigest()

assert digest == m["payload_sha256"]
assert len(blob) == m["payload_size"]

expected = b"".join(
    (pub / n).read_bytes()
    for n in [
        "m1n1.bin",
        "bootargs",
        "t7001-j81.dtb",
        "Image.gz",
    ]
) + (p / "initramfs.gz").read_bytes()

assert blob == expected

print("SHA256:", digest)
print("Bytes:", len(blob))
print("PAYLOAD_VERIFIED")
PY

echo "===== SINTAXIS DE ARRANQUE ====="

/bin/sh -n "$PRIVATE/init.audit.sh"
/bin/sh -n "$PRIVATE/debug-hook.audit.sh"

echo "SHELL_SYNTAX_OK"

echo "===== BOOTARGS ====="

cat "$PRIVATE/bootargs"
echo

echo "===== DEVICE TREE ====="

if command -v dtc >/dev/null 2>&1; then
    dtc -I dtb -O dts \
        -o "$ROOT/logs/phase29d-j81.dts" \
        "$PUB/t7001-j81.dtb"

    grep -nEi -C 6 \
        'nvme|ans|nand|spi-nor|mtd|mmc|storage|touchscreen|apple,z2|charger' \
        "$ROOT/logs/phase29d-j81.dts" || true
else
    echo "DTC_NOT_AVAILABLE"
fi

echo "===== CONFIGURACION KERNEL ====="

cd "$REPO"

grep -nEi -C 4 \
    'CONFIG_.*(NVME|MTD|MMC|NAND|SPI_NOR|APPLE_ANS|APPLE_Z2|BLK_DEV|DEVTMPFS|D2207|BQ27)' \
    flake.nix kernel/*.nix || true

echo "===== DEPENDENCIAS NIX ====="

nix-store -q --references "$(realpath "$PUB")"

echo "===== CONFIGURACION ORCHARD ====="

cat kernel/orchard-main.nix

echo "===== BUSCAR CONFIGURACION EFECTIVA ====="

python3 - "$PUB/Image.gz" <<'PY'
import gzip
import pathlib
import sys

image = gzip.decompress(
    pathlib.Path(sys.argv[1]).read_bytes()
)

start = image.find(b"IKCFG_ST")
end = image.find(b"IKCFG_ED", start + 8)

if start >= 0 and end > start:
    config = gzip.decompress(
        image[start + 8:end]
    ).decode()

    keys = (
        "NVME", "MTD", "MMC", "NAND",
        "SPI_NOR", "APPLE_ANS", "APPLE_Z2",
        "BLK_DEV", "DEVTMPFS", "D2207",
        "BQ27", "IKCONFIG", "USB_CONFIGFS"
    )

    for line in config.splitlines():
        if any(key in line for key in keys):
            print(line)

    print("KERNEL_CONFIG_EXTRACTED")
else:
    print("EMBEDDED_KERNEL_CONFIG_NOT_FOUND")
PY

echo "===== CARGADORES DE ARRANQUE ====="

shasum -a 256 \
    "$PUB/Pongo.bin" \
    "$ROOT/build/linux-v0.1/Pongo.bin" \
    "$PUB/m1n1.bin" \
    "$ROOT/build/linux-v0.1/m1n1.bin"

echo "===== VERSIONES REPOSITORIOS ====="

git rev-parse HEAD
git status --short

echo "===== ESPACIO DISPONIBLE ====="

df -h / /nix /Volumes/Models

echo "NO_DEVICE_COMMANDS_EXECUTED"
echo "===== FASE 29D COMPLETADA ====="

