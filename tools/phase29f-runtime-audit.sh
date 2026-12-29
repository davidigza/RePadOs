#!/bin/bash

set -euo pipefail

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"
PUB="$REPO/artifacts/live/gcroot-repados-touch"
PRIVATE="$REPO/artifacts/live/private/repados-touch-ramonly-20261227-190443"

echo "===== FASE 29F: RUNTIME AUDIT ====="

echo "===== INIT EFECTIVO ====="
cat "$PRIVATE/init.audit.sh"

echo "===== HOOK EFECTIVO ====="
cat "$PRIVATE/debug-hook.audit.sh"

echo "===== CONTROLADORES SPI ====="

fdtget -l "$PUB/t7001-j81.dtb" /soc |
    grep -Ei 'spi|flash|nand|nvme|storage|pcie' || true

echo "===== FUENTES M1N1 ====="

find "$ROOT/upstream" "$ROOT/build" \
    -type f \
    \( -name 'kboot.c' \
    -o -name 'kboot.h' \
    -o -name 'adt.c' \
    -o -name 'proxy.c' \) \
    -print 2>/dev/null || true

echo "===== MODIFICACIONES DEVICE TREE ====="

cd "$REPO"

git grep -nEi \
    'fdt_add_subnode|fdt_setprop|phram|spi.nor|apple,ans|nvram|touchscreen0' \
    -- boot kernel m1n1 patches || true

echo "===== REFERENCIAS M1N1 ====="

grep -nEi -C 3 \
    'darwinM1n1|hoolockM1n1|m1n1.*patch' \
    flake.nix || true

echo "===== INTEGRIDAD ====="

shasum -a 256 "$PRIVATE/m1n1-linux.bin"

echo "===== ESPACIO DISPONIBLE ====="

df -h / /nix /Volumes/Models

echo "NO_DEVICE_COMMANDS_EXECUTED"
echo "===== FASE 29F COMPLETADA ====="

