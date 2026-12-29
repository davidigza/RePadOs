#!/bin/bash

set -euo pipefail

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"

SRC="/nix/store/xxhxsyvhl2xgn9a72052ldqzqwd3864d-source"

PRIVATE="$REPO/artifacts/live/private/repados-touch-isolated-20261227-194301"

echo "===== FASE 29J: NVRAM SAFETY ====="

echo "===== FUNCION NVRAM COMPLETA ====="

sed -n '/^static int dt_set_nvram(void)/,/^}/p' \
    "$SRC/src/kboot.c"

echo "===== FUNCION ASP ====="

sed -n '/^static int dt_set_asp_fwdata(/,/^}/p' \
    "$SRC/src/kboot.c"

echo "===== REFERENCIAS A NVRAM Y FLASH ====="

grep -RniE \
    'nvram_write|nvram_set|nvram_save|spinor_write|flash_write|flash_erase' \
    "$SRC/src" || true

echo "===== INICIALIZACION PCIE ====="

grep -Rn -A 80 \
    '^int pcie_init(void)\|^void pcie_init(void)' \
    "$SRC/src" || true

echo "===== DEVICE TREE: ALMACENAMIENTO ====="

dtc -q -I dtb -O dts \
    "$PRIVATE/t7001-j81.dtb" |
    grep -nEi -C 10 \
    'nvram|spinor|spi-nor|jedec|flash@|nand|nvme|apple,asp|apple,ans|ramoops|pstore|efuse' \
    || true

echo "===== CONFIGURACION ASP Y NVRAM ====="

python3 - "$PRIVATE/Image.gz" <<'PY'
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
    "APPLE_ASP",
    "APPLE_ANS",
    "NVRAM",
    "NVMEM",
    "SPI_NOR",
    "PSTORE",
    "MTD_PHRAM",
    "VIRTIO_BLK",
    "ATA",
)

for line in config.splitlines():
    if any(key in line for key in keys):
        print(line)
PY

echo "===== VERIFICACION FINAL ====="

python3 - "$PRIVATE" <<'PY'
import hashlib
import pathlib
import json
import sys

p = pathlib.Path(sys.argv[1])

manifest = json.loads(
    (p / "REPADOS_MANIFEST.json").read_text()
)

blob = (p / "m1n1-linux.bin").read_bytes()

assert hashlib.sha256(blob).hexdigest() == \
    manifest["payload_sha256"]

assert len(blob) == manifest["payload_size"]

print("PAYLOAD_INTEGRITY_OK")
print("STATUS:", manifest["status"])
PY

echo "NO_DEVICE_COMMANDS_EXECUTED"
echo "NO_PAYLOAD_MODIFICATIONS"
echo "===== FASE 29J COMPLETADA ====="

