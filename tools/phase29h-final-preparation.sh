#!/bin/bash

set -euo pipefail

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"
PUB="$REPO/artifacts/live/gcroot-repados-touch"
SRC="/nix/store/xxhxsyvhl2xgn9a72052ldqzqwd3864d-source"
OUT="$ROOT/build/touch-isolated"

umask 077
mkdir -p "$OUT"

echo "===== FASE 29H: FINAL PREPARATION ====="

echo "===== AUDITORIA M1N1 ====="

grep -nEi -C 8 \
    'fdt_add_subnode|dt_set_nvram|spi.nor|phram|mtd|flash|nvme|storage|dt_set_pcie' \
    "$SRC/src/kboot.c" || true

echo "===== FUNCION KBOOT PREPARE ====="

sed -n '/^int kboot_prepare_dt(/,$p' \
    "$SRC/src/kboot.c"

echo "===== ENSAMBLADOR REPADOS ====="

cat "$ROOT/tools/phase29c-ramonly.py"

echo "===== ENSAMBLADOR TOUCH ====="

cat "$ROOT/tools/phase29b-touch-only.py"

echo "===== CREAR DEVICE TREE AISLADO ====="

cp "$PUB/t7001-j81.dtb" \
    "$OUT/t7001-j81.dtb"

chmod 600 "$OUT/t7001-j81.dtb"

fdtput -t s "$OUT/t7001-j81.dtb" \
    /soc/pcie@610000000 status disabled

echo "===== VERIFICAR PCIE ====="

STATUS="$(fdtget -t s "$OUT/t7001-j81.dtb" \
    /soc/pcie@610000000 status)"

test "$STATUS" = "disabled"

echo "PCIE_DISABLED_OK"

echo "===== VERIFICAR TOUCHSCREEN ====="

TOUCH="$(fdtget -t s "$OUT/t7001-j81.dtb" \
    /aliases touchscreen0)"

echo "Touchscreen: $TOUCH"

fdtget -t s "$OUT/t7001-j81.dtb" \
    "$TOUCH" compatible

fdtget -t s "$OUT/t7001-j81.dtb" \
    "$TOUCH" firmware-name

echo "===== COMPARAR DEVICE TREES ====="

dtc -q -I dtb -O dts \
    -o "$OUT/original.dts" \
    "$PUB/t7001-j81.dtb"

dtc -q -I dtb -O dts \
    -o "$OUT/isolated.dts" \
    "$OUT/t7001-j81.dtb"

diff -u "$OUT/original.dts" \
    "$OUT/isolated.dts" || true

echo "===== CONFIGURACION EFECTIVA ====="

python3 - "$PUB/Image.gz" <<'PY'
import gzip
import pathlib
import sys

data = gzip.decompress(
    pathlib.Path(sys.argv[1]).read_bytes()
)

start = data.find(b"IKCFG_ST")
end = data.find(b"IKCFG_ED", start + 8)

assert start >= 0 and end > start

config = gzip.decompress(
    data[start + 8:end]
).decode()

keys = (
    "MTD", "NAND", "NVME", "APPLE_ASP",
    "APPLE_ANS", "MMC", "SCSI", "SPI_NOR",
    "PHRAM", "EXT4", "APPLE_Z2",
    "CMDLINE", "PSTORE", "EFI"
)

for line in config.splitlines():
    if any(key in line for key in keys):
        print(line)
PY

echo "===== HASHES ====="

shasum -a 256 \
    "$PUB/t7001-j81.dtb" \
    "$OUT/t7001-j81.dtb"

echo "NO_DEVICE_COMMANDS_EXECUTED"
echo "ORIGINAL_PAYLOAD_PRESERVED"
echo "===== FASE 29H COMPLETADA ====="

