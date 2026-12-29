#!/bin/bash

set -euo pipefail

trap 'echo "ERROR: linea $LINENO, codigo $?"' ERR

ROOT="$HOME/Documents/RePadOS"
EXT="/Volumes/Models/RePadOS"

echo "===== FASE 28L: MIGRACION ESTATICA ====="

echo "===== VALIDAR DISCO EXTERNO ====="

diskutil info -plist /Volumes/Models | python3 -c '
import plistlib, sys
p = plistlib.loads(sys.stdin.buffer.read())
assert p.get("Internal") is False
assert p.get("FilesystemType") == "apfs"
assert p.get("MountPoint") == "/Volumes/Models"
assert p.get("VolumeName") == "Models"
print("EXTERNAL_DISK_OK")
'

test -d "$EXT/firmware"
test -d "$EXT/toolchains"
test -d "$EXT/build-cache"

echo "===== ESPACIO INICIAL ====="

df -h "$EXT" /nix /

migrate() {
    local src="$1"
    local dst="$2"
    local backup="${src}.migration-backup"
    local partial="${dst}.partial"
    local differences

    echo
    echo "===== MIGRANDO ====="
    echo "Origen: $src"
    echo "Destino: $dst"

    if [ -L "$src" ]; then
        echo "ERROR: origen ya es un enlace"
        return 1
    fi

    test -e "$src"
    test ! -e "$dst"
    test ! -L "$dst"
    test ! -e "$partial"
    test ! -e "$backup"

    echo "===== COPIA ====="

    ditto "$src" "$partial"

    echo "===== VERIFICACION DE CONTENIDO ====="

    if [ -d "$src" ]; then
        differences="$(rsync -acni --delete \
            "$src/" "$partial/")"

        if [ -n "$differences" ]; then
            printf '%s\n' "$differences"
            echo "ERROR: diferencias detectadas"
            return 1
        fi
    else
        cmp "$src" "$partial"
        shasum -a 256 "$src" "$partial"
    fi

    echo "COPY_VERIFIED"

    mv "$partial" "$dst"

    echo "===== SUSTITUCION CONTROLADA ====="

    mv "$src" "$backup"

    if ! ln -s "$dst" "$src"; then
        mv "$backup" "$src"
        return 1
    fi

    if [ "$(readlink "$src")" != "$dst" ] || \
       [ ! -e "$src" ]; then
        unlink "$src"
        mv "$backup" "$src"
        echo "ERROR: enlace incorrecto"
        return 1
    fi

    echo "SYMLINK_VERIFIED"

    echo "===== LIBERAR COPIA INTERNA ====="

    rm -rf -- "$backup"

    ls -ld "$src"

    echo "MIGRATION_OK"
}

echo "===== VALIDAR IPSW ORIGINAL ====="

IPSW="$ROOT/build/private-j81/19H422.ipsw"

EXPECTED="4de5c8c453328205b1e741faae218ee0f7848993334ff77f690c5a64a765a623"

ACTUAL="$(shasum -a 256 "$IPSW" | awk '{print $1}')"

test "$ACTUAL" = "$EXPECTED"

echo "IPSW_SHA256_OK"

migrate \
    "$IPSW" \
    "$EXT/firmware/19H422.ipsw"

migrate \
    "$ROOT/build/private-j81/orchard-tools" \
    "$EXT/toolchains/orchard-tools"

migrate \
    "$ROOT/build/linux-bootstrap" \
    "$EXT/build-cache/linux-bootstrap"

echo "===== VALIDACION FINAL IPSW ====="

ACTUAL="$(shasum -a 256 "$IPSW" | awk '{print $1}')"

test "$ACTUAL" = "$EXPECTED"

echo "IPSW_SHA256_OK"

echo "===== VALIDACION FIRMWARE TACTIL ====="

shasum -a 256 \
    "$ROOT/build/private-j81/touch/j81-fwstart.z2fw"

echo "===== VALIDACION ORCHARD CLI ====="

"$ROOT/build/private-j81/orchard-tools/target/release/orchard" \
    --version

echo "===== ESPACIO FINAL ====="

df -h "$EXT" /nix /

echo "===== FASE 28L COMPLETADA ====="

