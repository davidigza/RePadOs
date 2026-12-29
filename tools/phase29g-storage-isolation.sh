#!/bin/bash

set -euo pipefail

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"
PUB="$REPO/artifacts/live/gcroot-repados-touch"
PRIVATE="$REPO/artifacts/live/private/repados-touch-ramonly-20261227-190443"

export NIX_CONFIG="${NIX_CONFIG:-}
extra-experimental-features = nix-command flakes"

cd "$REPO"

echo "===== FASE 29G: STORAGE ISOLATION ====="

echo "===== INTEGRIDAD DEL PAYLOAD ====="

EXPECTED="3a65ea2b234420876c27a73b6b9169ae4c2b04874d1d9f8ecb2e2ba5474e4b6f"

ACTUAL="$(shasum -a 256 "$PRIVATE/m1n1-linux.bin" | awk '{print $1}')"

test "$EXPECTED" = "$ACTUAL"

echo "PAYLOAD_HASH_OK"

echo "===== FUENTES M1N1 EN NIX ====="

find /nix/store -maxdepth 4 -type f \
    -name kboot.c -print 2>/dev/null || true

echo "===== DERIVACION M1N1 ====="

cat boot/m1n1/default.nix

echo "===== ORIGEN M1N1 ====="

nix eval --raw \
    .#packages.aarch64-darwin.m1n1.src.outPath || true

echo
echo "===== PARCHES M1N1 ====="

for p in boot/m1n1/patches/*.patch; do
    echo "----- $p -----"
    cat "$p"
done

echo "===== CONFIGURACION KERNEL ====="

cat kernel/orchard-main.nix

echo "===== CONTROLADORES DE ALMACENAMIENTO ====="

grep -nEi \
    'CONFIG_.*(MTD|NAND|NVME|ANS|ASP|MMC|SCSI|ATA|SPI_NOR|EXT4|EFI_PARTITION|APPLE_Z2)' \
    flake.nix kernel/*.nix || true

echo "===== ARTEFACTOS PRIVADOS ====="

ls -lah "$PRIVATE"

echo "===== ARTEFACTOS PUBLICOS ====="

ls -lahL "$PUB"

echo "===== FUNCIONES AUXILIARES INIT ====="

find "$PRIVATE" "$ROOT/build" \
    -type f -name '*init_functions*' \
    -print 2>/dev/null || true

echo "===== SCRIPTS DE ENSAMBLAJE REPADOS ====="

find "$ROOT/tools" -maxdepth 1 -type f \
    -name '*29*' -print

echo "===== DEVICE TREE PCIE ====="

fdtget -p "$PUB/t7001-j81.dtb" \
    /soc/pcie@610000000 || true

fdtget -t s "$PUB/t7001-j81.dtb" \
    /soc/pcie@610000000 status || true

echo "===== ESPACIO DISPONIBLE ====="

df -h / /nix /Volumes/Models

echo "NO_DEVICE_COMMANDS_EXECUTED"
echo "NO_PAYLOAD_MODIFICATIONS"
echo "===== FASE 29G COMPLETADA ====="

