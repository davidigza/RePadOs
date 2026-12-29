#!/bin/bash

set -euo pipefail

trap 'echo "ERROR: linea $LINENO, codigo $?"' ERR

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"
PUB="$REPO/artifacts/live/gcroot-repados-touch"
FW="$ROOT/build/private-j81/touch/j81-fwstart.z2fw"

echo "===== FASE 29A: TOUCH INTEGRATION ====="

echo "===== VERIFICAR ARTEFACTOS ====="

cd "$PUB"

ls -lah

cat SHA256SUMS

shasum -a 256 -c SHA256SUMS

echo "===== PARAMETROS DE ARRANQUE ====="

cat bootargs
echo

echo "===== VERIFICAR PAYLOAD ====="

cat m1n1.bin bootargs t7001-j81.dtb \
    Image.gz initramfs.gz | cmp - m1n1-linux.bin

echo "PAYLOAD_INTEGRITY_OK"

echo "===== VERIFICAR FIRMWARE MULTITACTIL ====="

python3 - "$FW" <<'PY'
import hashlib
import pathlib
import sys

p = pathlib.Path(sys.argv[1])
data = p.read_bytes()
digest = hashlib.sha256(data).hexdigest()

print("Firmware:", p)
print("Bytes:", len(data))
print("Magic:", data[:4])
print("SHA256:", digest)

assert len(data) == 59376
assert data[:4] == b"Z2FW"
assert digest == (
    "b9b4a072e9498bfac4e6dbb124fa5a758"
    "719ad0edfaf052855c955285369afaf"
)

print("TOUCH_FIRMWARE_OK")
PY

echo "===== INSPECCION INITRAMFS ====="

gzip -t initramfs.gz

gzip -dc initramfs.gz | cpio -it \
    > "$ROOT/logs/phase29a-initramfs-files.txt"

grep -Ei \
    'apple_z2|touchdemo|firmware|modules|init|mount|wifi|battery' \
    "$ROOT/logs/phase29a-initramfs-files.txt" || true

echo "===== COMPARAR CARGADORES ====="

shasum -a 256 \
    "$PUB/m1n1.bin" \
    "$ROOT/build/linux-v0.1/m1n1.bin"

shasum -a 256 \
    "$PUB/Pongo.bin" \
    "$ROOT/build/linux-v0.1/Pongo.bin"

echo "===== ENSAMBLADOR PRIVADO ====="

cd "$REPO"

cat boot/assemble_private_wifi_payload.py

echo "===== DOCUMENTACION TOUCH ====="

cat docs/orchard-j81-touch.md

echo "===== DOCUMENTACION TOUCHDEMO ====="

cat docs/touchdemo.md

echo "===== AUDITORIA DE ARRANQUE ====="

grep -nEi \
    'touchdemo|apple_z2|touchModule|orchardMainKernel|mount|mmcblk|nvme|j81.dashboard' \
    flake.nix || true

echo "===== SCRIPT DE ARRANQUE ====="

cat boot/run_m1n1_debug.sh

echo "===== ESTADO DEL BUILDER ====="

sh tools/builder.sh status </dev/null

echo "===== FASE 29A COMPLETADA ====="

