#!/bin/bash

set -euo pipefail

trap 'echo "ERROR: linea $LINENO, codigo $?"' ERR

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"
EXT="/Volumes/Models/RePadOS/builder"

SRC="$REPO/nixos.qcow2"
DST="$EXT/nixos.qcow2"
BACKUP="$SRC.migration-backup"
PARTIAL="$DST.partial"

export BUILDER_DIR="$REPO"

export NIX_CONFIG="${NIX_CONFIG:-}
extra-experimental-features = nix-command flakes"

cd "$REPO"

echo "===== FASE 28N: MIGRACION BUILDER ====="

echo "===== VALIDAR DISCO EXTERNO ====="

diskutil info -plist /Volumes/Models | python3 -c '
import plistlib, sys
p = plistlib.loads(sys.stdin.buffer.read())
assert p.get("Internal") is False
assert p.get("FilesystemType") == "apfs"
assert p.get("MountPoint") == "/Volumes/Models"
print("EXTERNAL_DISK_OK")
'

test -d "$EXT"
test -f "$SRC"
test ! -L "$SRC"
test ! -e "$DST"
test ! -L "$DST"
test ! -e "$BACKUP"
test ! -e "$PARTIAL"
test ! -d "$REPO/.build-lock"

echo "===== ESTADO INICIAL ====="

STATUS="$(sh tools/builder.sh status </dev/null)"
printf '%s\n' "$STATUS"

echo "$STATUS" | grep -q "guest boot closure: ok"
echo "$STATUS" | grep -q "build lock: free"

echo "===== APAGADO CONTROLADO ====="

sh tools/builder.sh stop </dev/null

sleep 5

echo "===== VERIFICAR APAGADO ====="

if pgrep -f "bin/vzvm $REPO/vzvm.json"; then
    echo "ERROR: VM todavia activa"
    exit 1
fi

if lsof "$SRC"; then
    echo "ERROR: disco virtual todavia abierto"
    exit 1
fi

if lsof -nP -iTCP:31022 -sTCP:LISTEN; then
    echo "ERROR: puerto SSH todavia activo"
    exit 1
fi

echo "VM_STOPPED_OK"

echo "===== HASH ORIGINAL ====="

HASH="$(shasum -a 256 "$SRC" | awk '{print $1}')"

echo "$HASH"

echo "===== COPIA DISPERSA ====="

rsync -aS --progress "$SRC" "$PARTIAL"

echo "===== VERIFICACION DE INTEGRIDAD ====="

COPY_HASH="$(shasum -a 256 "$PARTIAL" | awk '{print $1}')"

echo "Original: $HASH"
echo "Copia:    $COPY_HASH"

test "$HASH" = "$COPY_HASH"

echo "DISK_SHA256_OK"

echo "===== TAMANO DE LAS IMAGENES ====="

ls -lh "$SRC" "$PARTIAL"
du -h "$SRC" "$PARTIAL"

mv "$PARTIAL" "$DST"

echo "===== ACTIVAR DISCO EXTERNO ====="

mv "$SRC" "$BACKUP"

if ! ln -s "$DST" "$SRC"; then
    mv "$BACKUP" "$SRC"
    exit 1
fi

test "$(readlink "$SRC")" = "$DST"
test -f "$SRC"

echo "SYMLINK_OK"

echo "===== ARRANCAR BUILDER ====="

sh tools/builder.sh start </dev/null

echo "===== VALIDAR SISTEMA LINUX ====="

STATUS="$(sh tools/builder.sh status </dev/null)"
printf '%s\n' "$STATUS"

echo "$STATUS" | grep -q "vzvm: running"
echo "$STATUS" | grep -q "login as builder: ok"
echo "$STATUS" | grep -q "guest userland: ok"
echo "$STATUS" | grep -q "guest boot closure: ok"

echo "===== VERIFICAR DISCO EXTERNO EN USO ====="

lsof "$DST"

echo "===== VERIFICAR ARQUITECTURAS ====="

ssh -n \
    -i "$REPO/keys/builder_ed25519" \
    -o IdentitiesOnly=yes \
    -o BatchMode=yes \
    -o StrictHostKeyChecking=yes \
    -o UserKnownHostsFile="$REPO/keys/known_hosts_vz" \
    -p 31022 builder@127.0.0.1 \
    'uname -m; cat /proc/sys/fs/binfmt_misc/rosetta; df -h /nix/.rw-store'

echo "===== MIGRACION VALIDADA ====="

echo "Copia interna conservada:"
ls -lh "$BACKUP"

echo "Disco activo:"
ls -ld "$SRC"

echo "===== ESPACIO DISPONIBLE ====="

df -h "$EXT" /nix /

echo "===== FASE 28N COMPLETADA ====="

