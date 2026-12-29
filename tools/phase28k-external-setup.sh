#!/bin/bash

set -euo pipefail

trap 'echo "ERROR: linea $LINENO, codigo $?"' ERR

echo "===== FASE 28K ====="

echo "===== LOCALIZAR VOLUMEN MODELS ====="

DISK_INFO="$(diskutil info -plist Models)"

MOUNT="$(printf '%s' "$DISK_INFO" | python3 -c '
import plistlib, sys
p = plistlib.loads(sys.stdin.buffer.read())
print(p.get("MountPoint", ""))
')"

echo "Mount point: $MOUNT"

if [ -z "$MOUNT" ] || [ ! -d "$MOUNT" ]; then
    echo "ERROR: Models no esta montado"
    exit 1
fi

echo "===== VALIDAR DISCO EXTERNO ====="

printf '%s' "$DISK_INFO" | python3 -c '
import plistlib, sys
p = plistlib.loads(sys.stdin.buffer.read())

print("Volume:", p.get("VolumeName"))
print("Device:", p.get("DeviceIdentifier"))
print("Internal:", p.get("Internal"))
print("Filesystem:", p.get("FilesystemType"))

if p.get("Internal") is not False:
    sys.exit("ERROR: no se confirma disco externo")

if p.get("FilesystemType") != "apfs":
    sys.exit("ERROR: filesystem no es APFS")
'

echo "===== ESPACIO DISPONIBLE ====="

df -h "$MOUNT" /nix /

echo "===== CREAR ESTRUCTURA REPADOS ====="

DEST="$MOUNT/RePadOS"

mkdir -p \
    "$DEST/firmware" \
    "$DEST/builder" \
    "$DEST/toolchains" \
    "$DEST/build-cache" \
    "$DEST/artifacts" \
    "$DEST/backups"

echo "===== PRUEBA DE ESCRITURA ====="

TEST="$(mktemp "$DEST/.write-test.XXXXXX")"

printf 'RePadOS external storage OK\n' > "$TEST"

cat "$TEST"

rm "$TEST"

echo "===== ESTRUCTURA CREADA ====="

ls -lah "$DEST"

echo "===== DISCO DE DESTINO ====="

df -h "$DEST"

echo "===== FASE 28K COMPLETADA ====="

