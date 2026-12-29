#!/bin/bash

set -euo pipefail

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"
PUB="$REPO/artifacts/live/gcroot-repados-touch"

PRIVATE="$REPO/artifacts/live/private/repados-touch-ramonly-20261227-190443"

echo "===== FASE 29E: STORAGE ISOLATION ====="

echo "===== HERRAMIENTAS DEVICE TREE ====="

command -v dtc
command -v fdtget || true
command -v fdtput || true

echo "===== DEVICE TREE COMPLETO ====="

dtc -I dtb -O dts \
    "$PUB/t7001-j81.dtb"

echo "===== AUDITORIA INITRAMFS ====="

python3 - "$REPO" "$PRIVATE" <<'PY'
import gzip
import importlib.util
import pathlib
import sys

repo = pathlib.Path(sys.argv[1])
private = pathlib.Path(sys.argv[2])

spec = importlib.util.spec_from_file_location(
    "assembler",
    repo / "boot/assemble_private_wifi_payload.py"
)

a = importlib.util.module_from_spec(spec)
spec.loader.exec_module(a)

entries = a.cpio_entries(
    gzip.decompress(
        (private / "initramfs.gz").read_bytes()
    )
)

print("===== INIT FUNCTIONS =====")

print(
    entries["init_functions.sh"][1].decode(
        errors="replace"
    )
)

print("===== MODULE INVENTORY =====")

for name in sorted(entries):
    if name.endswith((".ko", ".ko.gz", ".ko.zst")):
        print(name)

print("===== TOUCHDEMO STARTUP =====")

print(
    entries["usr/bin/touchdemo-screen"][1].decode(
        errors="replace"
    )
)

print("===== MDEV AND MODPROBE =====")

for name in sorted(entries):
    if any(x in name.lower() for x in (
        "mdev", "modprobe", "modules.alias",
        "modules.dep", "modules.load"
    )):
        print(name)

print("INITRAMFS_INSPECTION_OK")
PY

echo "===== STORAGE DRIVER REFERENCES ====="

cd "$REPO"

git grep -nEi \
    'spi.nor|jedec,spi|spi.flash|mtd0|mtd1|initcall_blacklist' \
    -- kernel boot docs || true

echo "===== FASE 29E COMPLETADA ====="

echo "NO_DEVICE_COMMANDS_EXECUTED"

