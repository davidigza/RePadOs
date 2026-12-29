#!/bin/bash

set -euo pipefail

trap 'echo "ERROR: linea $LINENO, codigo $?"' ERR

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"
EXT="/Volumes/Models/RePadOS"

SRC="$REPO/nixos.qcow2"
ACTIVE="$EXT/builder/nixos.qcow2"
BACKUP="$SRC.migration-backup"
DEST="$EXT/backups/nixos-pre-migration.raw"

EXPECTED="f503691a95703a1fd3bb1653f454962602030de5ee564929017c9c73b683ae76"

export BUILDER_DIR="$REPO"

export NIX_CONFIG="${NIX_CONFIG:-}
extra-experimental-features = nix-command flakes"

cd "$REPO"

echo "===== FASE 28O: ORCHARD KERNEL ====="

echo "===== VALIDAR ALMACENAMIENTO EXTERNO ====="

diskutil info -plist /Volumes/Models | python3 -c '
import plistlib, sys
p = plistlib.loads(sys.stdin.buffer.read())
assert p.get("Internal") is False
assert p.get("FilesystemType") == "apfs"
assert p.get("MountPoint") == "/Volumes/Models"
print("EXTERNAL_DISK_OK")
'

echo "===== VALIDAR BUILDER ====="

STATUS="$(sh tools/builder.sh status </dev/null)"
printf '%s\n' "$STATUS"

echo "$STATUS" | grep -q "vzvm: running"
echo "$STATUS" | grep -q "login as builder: ok"
echo "$STATUS" | grep -q "guest userland: ok"
echo "$STATUS" | grep -q "guest boot closure: ok"
echo "$STATUS" | grep -q "build lock: free"

test -L "$SRC"
test "$(readlink "$SRC")" = "$ACTIVE"
test -f "$ACTIVE"
test -f "$BACKUP"
test ! -L "$BACKUP"
test ! -e "$DEST"
test ! -L "$DEST"
test ! -e "$DEST.partial"

lsof "$ACTIVE"

if lsof "$BACKUP"; then
    echo "ERROR: copia interna en uso"
    exit 1
fi

echo "===== VERIFICAR COPIA ORIGINAL ====="

HASH="$(shasum -a 256 "$BACKUP" | awk '{print $1}')"

test "$HASH" = "$EXPECTED"

echo "ORIGINAL_BACKUP_OK"

echo "===== TRASLADAR COPIA DE SEGURIDAD ====="

rsync -aS --progress "$BACKUP" "$DEST.partial"

HASH="$(shasum -a 256 "$DEST.partial" | awk '{print $1}')"

test "$HASH" = "$EXPECTED"

mv "$DEST.partial" "$DEST"

echo "EXTERNAL_BACKUP_VERIFIED"

echo "===== LIBERAR ESPACIO INTERNO ====="

rm -- "$BACKUP"

echo "===== ESPACIO DISPONIBLE ====="

df -h /nix / "$EXT"

echo "===== PRUEBA COMPILADOR REMOTO ====="

sh tools/builder.sh build \
    --wait \
    --who repados-builder-28o \
    --extra-experimental-features "nix-command flakes" \
    --max-jobs 0 \
    --impure \
    --print-build-logs \
    --expr 'let
      flake = builtins.getFlake (toString ./.);
      pkgs = import flake.inputs.nixpkgs {
        system = "x86_64-linux";
      };
    in pkgs.runCommand "repados-remote-test-28o" {}
      "uname -m > $out"' \
    -o "$ROOT/build/remote-builder-test-28o" \
    </dev/null

ARCH="$(cat "$ROOT/build/remote-builder-test-28o")"

echo "Remote architecture: $ARCH"

test "$ARCH" = "x86_64"

echo "REMOTE_BUILDER_OK"

echo "===== COMPILACION KERNEL ORCHARD ====="

date

sh tools/builder.sh build \
    --wait \
    --who repados-touch \
    --extra-experimental-features "nix-command flakes" \
    --max-jobs 0 \
    --print-build-logs \
    .#packages.x86_64-linux.m1n1-orchard-main-touch-demo \
    -o artifacts/live/gcroot-repados-touch \
    </dev/null

echo "===== ARTEFACTOS GENERADOS ====="

ls -lahL artifacts/live/gcroot-repados-touch

echo "===== ESPACIO FINAL ====="

df -h /nix / "$EXT"

date

echo "===== FASE 28O COMPLETADA ====="

